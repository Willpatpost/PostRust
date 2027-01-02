//! The authored starter scene and its canonical campaign representation.

use std::path::Path;

use engine_core::{Decoder, Encoder, SaveError};
use engine_persist::hash::Hash;
use engine_persist::{AppendOutcome, CanonicalMedium, RevisionRecord, SqliteMedium, StoredObject};

use super::service::DOCUMENT_DECODE_LIMITS;

// The authored scene's idempotency-key family — the prefix every
// scene revision's key carries (`scene::save` mints it; the M4
// journal-as-undo adapter's recovery walk filters the record chain
// by it, the same filter `load` walks).
pub(super) const SCENE_FAMILY: &str = "postrust/editor-scene/";
const SCENE_DOMAIN: &str = "postrust/editor-scene/1";

// M5 §1d (OWNER-RATIFIED): the assets-as-files store + this scene's
// Project-surface methods. `pub(in crate::app)` so the hub's import
// flow (the m5c lane) reaches the store without app.rs gaining a
// second writer.
pub(in crate::app) mod assets;

// R2-D0 (OWNER-RATIFIED 2026-12-04, CD-04): the deterministic
// authored document — the v2 collection form this scene's revisions
// migrate to. Private to the scene module at D1 (no production
// consumer until the D2 service fold); the re-export below is the
// D2 hand-off shape, matching `save_document`/`load_document`'s
// visibility so their signatures stay nameable at the app tier.
mod document;
pub use document::{DocumentDecodeLimits, SceneDocument};

/// The asset-reference section's domain tag — the asset-bearing
/// form's own versioned identity (M5 §1d, subset-scoped). The
/// section rides INSIDE the scene content object AFTER the
/// translation, and is ABSENT for an assetless scene (never
/// empty): the assetless form stays byte-identical to the
/// pre-asset form, and the section's `/1` tag is the version bump
/// that names the asset-bearing form — a reader that does not know
/// the section refuses it typed (the base decoder's own
/// fail-closed `Trailing` error), never guesses across versions.
const ASSETS_SECTION_DOMAIN: &str = "postrust/editor-scene/assets/1";

/// The instance-reference section's domain tag — the object's
/// optional naming of the asset DEFINITION it instantiates (the
/// wave-1a schema ladder, step 1: definitions shared by
/// instances). Rides INSIDE the scene content object AFTER the
/// transform sections and the parent-reference section (the
/// canonical order: the object's transform state first, then its
/// place in the scene graph, then the instance it names, its own
/// art second) and BEFORE the asset-reference section, and is
/// ABSENT for a definition-less object: the pre-ladder object form
/// stays byte-identical, and the section's `/1` tag is the version
/// bump that names the instance-bearing form — a reader that does
/// not know the section refuses it typed, never guesses across
/// versions. At most one instance-reference section per object
/// (a second is not an object tag, so the caller's own gates
/// refuse it — the same law a second asset section already rides).
const DEFINITION_SECTION_DOMAIN: &str = "postrust/editor-scene/definition/1";

/// The document-level definitions collection's domain tag (the
/// wave-1a schema ladder, step 1): the shared asset definitions
/// the document holds, riding AFTER the final object as the
/// document's own trailing section. ABSENT while the definition
/// watermark is virgin (`next_definition_id == 1` — no definition
/// was ever minted), so a definition-less document's bytes are
/// BYTE-IDENTICAL to the pre-ladder form and a reader that does
/// not know the section refuses it typed at its own end-of-stream
/// gate. The section carries the definition id watermark (the
/// never-reuse law survives delete-to-empty: a document that held
/// definitions and removed them all still encodes the section
/// with count 0 and the advanced watermark), the definition count,
/// then each definition's record (id, name, reference set).
const DEFINITIONS_SECTION_DOMAIN: &str = "postrust/editor-scene/definitions/1";

/// The rotation section's domain tag (the wave-1a schema ladder,
/// step 2: transforms beyond translation). The object's optional
/// Euler-angle rotation triple `[x, y, z]` (radians — authored
/// VALUES on the wire, raw `f32` bit patterns with the finiteness
/// gate, no trig and no interpretation baked into the form; the
/// consumer that renders rotation is a later step's). Rides INSIDE
/// the scene content object AFTER the translation and BEFORE the
/// scale section — glTF's own TRS order (translation, rotation,
/// scale), the subset this editor imports — and is ABSENT while
/// the rotation is the no-rotation default BY BITS
/// ([`DEFAULT_ROTATION`]): the pre-step object form stays
/// byte-identical, and the section's `/1` tag is the version bump
/// that names the rotation-bearing form — a reader that does not
/// know the section refuses it typed, never guessing across
/// versions. At most one rotation section per object (a second, or
/// one out of canonical order, is not an object tag the walk
/// admits, so the caller's own gates refuse it — the same law a
/// second asset section already rides).
const ROTATION_SECTION_DOMAIN: &str = "postrust/editor-scene/rotation/1";

/// The scale section's domain tag (the wave-1a schema ladder,
/// step 2: transforms beyond translation). The object's optional
/// per-axis scale triple `[x, y, z]`, riding INSIDE the scene
/// content object AFTER the rotation section and BEFORE the
/// parent-reference section — the TRS order's third slot — and
/// ABSENT while the scale is the identity default BY BITS
/// ([`DEFAULT_SCALE`]): the pre-step object form stays
/// byte-identical, and the section's `/1` tag is the version bump
/// that names the scale-bearing form — a reader that does not know
/// the section refuses it typed, never guessing across versions.
/// At most one scale section per object (the canonical-order law
/// the rotation section rides).
const SCALE_SECTION_DOMAIN: &str = "postrust/editor-scene/scale/1";

/// The parent-reference section's domain tag (the wave-1a schema
/// ladder, step 3: scene hierarchy authoring). The object's
/// optional naming of the object it is parented to — a `u64` object
/// id in this same document — riding INSIDE the scene content
/// object AFTER the scale section and BEFORE the instance-reference
/// section (the canonical section order: the object's transform
/// state first, then its place in the scene graph, then the
/// instance it names, its own art second), and ABSENT for a root
/// object (`parent == None` — the definition section's own
/// Option-law: the section is absent when the value is `None`,
/// never a default-bearing section, and a PRESENT section always
/// carries a real id; this is NOT the transform sections'
/// absent-when-default bits law — `Option<u64>` has no bit
/// pattern). The pre-step object form stays byte-identical, and the
/// section's `/1` tag is the version bump that names the
/// parent-bearing form — a reader that does not know the section
/// refuses it typed, never guessing across versions. At most one
/// parent section per object (the canonical-order law every object
/// section rides). The section is 46 bytes on the wire: the 8-byte
/// length prefix + this 30-char tag + the 8-byte parent id.
const PARENT_SECTION_DOMAIN: &str = "postrust/editor-scene/parent/1";

/// The no-rotation default — the rotation section's ABSENT form:
/// an object that never carried a rotation value holds these bits,
/// and a PRESENT section carrying them is a noncanonical form the
/// encoder never emits (refused typed at the parse, never
/// repaired). Private to the scene module: the object parse seeds
/// it for an absent section, the encode compares against it, and
/// the child document module's admission consumes the same rule
/// through the shared parse — one default, both doors.
const DEFAULT_ROTATION: [f32; 3] = [0.0; 3];

/// The identity-scale default — the scale section's ABSENT form
/// (the same law [`DEFAULT_ROTATION`] rides: compared BY BITS,
/// never equated, so a scale of exactly `[1.0, 1.0, 1.0]` and an
/// absent section are the same canonical bytes while a
/// `[-0.0, 1.0, 1.0]` rotation-class flip is a REAL value the
/// section carries).
const DEFAULT_SCALE: [f32; 3] = [1.0, 1.0, 1.0];

/// The v2 authored-document domain (R2-D0 §2.1 row 1): the wire
/// identity of the deterministic scene document — the versioned,
/// canonically ordered object collection plus the id watermark
/// (see [`document`]). A reader that does not know the form
/// refuses it at this tag, exactly the fail-closed domain law
/// every versioned section carries; the FAMILY prefix
/// `postrust/editor-scene/` is unchanged, so the load/undo family
/// walks match both versions under the one prefix.
const SCENE_DOCUMENT_DOMAIN: &str = "postrust/editor-scene/2";

/// The documented maximum for a scene's asset-reference count (the
/// wire discipline: every collection count carries a documented
/// ceiling, checked before any allocation trusts it). Far above an
/// authored scene's honest art population; the count is
/// additionally bounded by the bytes remaining in the content.
const MAX_SCENE_ASSETS: u64 = 4096;

/// The documented maximum for an object name's byte length — the
/// ONE bound both doors enforce (the stream parse's `read_str` cap
/// and the value admission's `admit_name` check): single-sourced
/// here so the wire door and the value door cannot drift.
pub(super) const MAX_OBJECT_NAME_BYTES: u64 = 256;

/// The reference-section pair rule — the ONE comparison core the
/// stream parse and the value admission both consume (one rule per
/// invariant, the review's SF1 completion): strictly ascending by
/// identity, one comparison enforcing both the no-duplicate and
/// the ascending law, the duplicate naming the offending sequence.
pub(super) fn admit_reference_step(
    previous: Option<Hash>,
    hash: Hash,
    seq: u64,
) -> Result<(), SaveError> {
    if previous == Some(hash) {
        return Err(SaveError::Duplicate {
            section: ASSETS_SECTION_DOMAIN,
            seq,
        });
    }
    if previous.is_some_and(|before| before > hash) {
        return Err(SaveError::Order {
            section: ASSETS_SECTION_DOMAIN,
        });
    }
    Ok(())
}

/// The reference-section count rule — the ONE ceiling the value
/// admission checks and the stream parse's `read_count` enforces
/// before its allocation (the same constant, the same typed
/// refusal; the read-count form is the wire door's inherent
/// pre-allocation bound).
pub(super) fn admit_reference_count(count: u64) -> Result<(), SaveError> {
    if count > MAX_SCENE_ASSETS {
        return Err(SaveError::Limit {
            section: ASSETS_SECTION_DOMAIN,
            kind: "asset-reference count",
            value: count,
            max: MAX_SCENE_ASSETS,
        });
    }
    Ok(())
}

/// Bit-exact f32-triple equality — the ONE "did the value change"
/// law for every authored `[f32; 3]` (translation, rotation,
/// scale), every door's form (born as the #224 hotfix's
/// `translations_bit_identical` over translations alone, unified
/// to this single app-visible seam by the wave-1a lane so the save
/// paths, the edit machine, and the journal pair-diff consume one
/// rule, and carried to every authored transform triple by the
/// ladder's step 2 — the document identity comparison and the
/// transform sections' own canonical-form gates ride the same
/// rule): `f32 ==` equates −0.0 and +0.0, but the wire writes
/// `to_bits()`: a signed-zero flip is a REAL edit — the save bytes
/// differ, the undo history must record it — never an honest
/// "not moved".
pub(in crate::app) fn triples_bit_identical(before: &[f32; 3], after: &[f32; 3]) -> bool {
    before[0].to_bits() == after[0].to_bits()
        && before[1].to_bits() == after[1].to_bits()
        && before[2].to_bits() == after[2].to_bits()
}

/// The object's COMPOSED world translation — the Phase-1
/// parent/child transform composition (the owner's 2026-12-15
/// ratification: TRANSLATION CHAIN-SUM ONLY; TRS matrix composition
/// is Phase-2 transform tooling, to be escalated when it activates).
/// The wire stores each object's LOCAL translation; the world pose
/// an object renders and picks at is the chain-sum up its parent
/// chain, accumulated CHILD-FIRST (`pose = pose + parent.local`,
/// root last) — the ONE fixed association, deterministic on every
/// platform (plain f32 adds, no libm; identical chains compose
/// bit-identically). The parent lookups ride the collection's
/// id-sorted order (partition-point, ⌈log2 n⌉ probes per link; the
/// forest law bounds the chain at the object count). `None` for an
/// id the collection does not hold.
///
/// Saved play uses this form for every durable box.
pub(in crate::app) fn composed_world_translation(
    objects: &[SceneObject],
    id: u64,
) -> Option<[f32; 3]> {
    composed_world_translation_with(objects, id, None)
}

/// The composed world pose over a LOCAL-LOOKUP — the general form
/// every caller with a view of the authored state beyond the
/// durable document drives (P0-EDITOR-2: the reparent's
/// world-preservation recompute and the editing surfaces' visible
/// reads compose over the pending locals, never a rebuilt
/// collection). `local_of` answers an object's EFFECTIVE local
/// translation (the durable one, a working one, a stashed pending
/// one — the caller's view); the child-first accumulation and the
/// forest-law bounds are the single-substitution form's own, ONE
/// fixed association for every caller.
pub(in crate::app) fn composed_world_translation_over(
    objects: &[SceneObject],
    id: u64,
    local_of: &impl Fn(u64) -> Option<[f32; 3]>,
) -> Option<[f32; 3]> {
    let object_at = |id: u64| {
        let at = objects.partition_point(|object| object.id < id);
        objects.get(at).filter(|object| object.id == id)
    };
    let mut pose = local_of(id)?;
    let mut current = id;
    // The forest law (the admission's marking walk) guarantees the
    // chain terminates at a root; the count bound makes the walk
    // finite regardless — reaching the loop's end means a cycle the
    // admission would have refused, and the composition fails
    // closed.
    for _ in 0..objects.len() {
        let Some(parent) = object_at(current).and_then(|object| object.parent) else {
            return Some(pose);
        };
        let parent_local = local_of(parent)?;
        pose = std::array::from_fn(|axis| pose[axis] + parent_local[axis]);
        current = parent;
    }
    None
}

// ═══════════════ P0-EDITOR-2 PHASE 2 — the staged TRS (the owner's
// item-4 authorized shape: world = parent_world × local, column
// vectors, the existing column-major convention; local = T × R × S
// with the existing Euler convention Ry × Rx × Rz; the
// determinant-sign winding; the inverse-unavailable refusal; the
// tolerances MEASURED and PROPOSED for ratification, never
// enforced — see DECISIONS #P0-EDITOR-2-PHASE-2) ═══════════════

/// Whether a triple IS the no-rotation default (the equality form
/// BY DESIGN: a zero rotation of either sign is no rotation — the
/// same form the local-frame boundary uses).
fn rotation_is_identity(rotation: &[f32; 3]) -> bool {
    rotation[0] == 0.0 && rotation[1] == 0.0 && rotation[2] == 0.0
}

/// Whether a scale triple IS the identity (the same equality form;
/// a signed-zero scale axis equals its zero — the identity test is
/// exact at 1.0).
fn scale_is_identity(scale: &[f32; 3]) -> bool {
    scale[0] == 1.0 && scale[1] == 1.0 && scale[2] == 1.0
}

/// One object's LOCAL transform matrix (the staged TRS):
/// local = T × R × S — the rotation `camera_rotation(yaw = ry,
/// pitch = rx, roll = rz)` (the ONE tested composition, the
/// existing Euler convention Ry × Rx × Rz, bit-portable through
/// engine-core's `sin_cos`), the per-axis scale multiplying the
/// rotation's basis columns (the column-vector form), the
/// translation riding the fourth column. Pure f32 arithmetic in a
/// fixed order — deterministic on every platform, no libm beyond
/// the rotation's own `sin_cos`.
///
/// STAGED (DECISIONS P0-EDITOR-2-PHASE-2): the renderer's
/// winding/normals stage and the reparent's matrix-recompute stage
/// consume this seam; the tolerance proposals and the measurement
/// battery ride it today.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the staged TRS core: the renderer's winding stage and the \
                  matrix-recompute stage consume it (DECISIONS P0-EDITOR-2-PHASE-2)"
    )
)]
pub(in crate::app) fn local_transform_matrix(
    translation: &[f32; 3],
    rotation: &[f32; 3],
    scale: &[f32; 3],
) -> crate::math::Mat4 {
    let rotation = crate::math::camera_rotation(rotation[1], rotation[0], rotation[2]);
    let mut local = crate::math::identity();
    for column in 0..3 {
        for row in 0..3 {
            local[column][row] = rotation[column][row] * scale[column];
        }
    }
    local[3] = [translation[0], translation[1], translation[2], 1.0];
    local
}

/// The composed WORLD transform (the staged TRS):
/// world = parent_world × local, composed ROOT-FIRST up the parent
/// chain (the matrix-product definition's own fixed order —
/// deterministic, one multiply per chain link, the forest law
/// bounding the chain at the object count). `effective` answers an
/// object's EFFECTIVE (translation, rotation, scale) — the durable
/// values, a working triple, a stashed pending one (the caller's
/// view); the parent edges and ids ride the durable collection.
///
/// THE TRANSLATION-ONLY BIT-PRESERVATION (the owner's
/// compatibility safeguard, item 4's own words): while every
/// contributor up the chain is translation-only (no rotation, the
/// identity scale) the composed POSE is the existing child-first
/// chain-sum — the matrix built FROM it (bit-identical behavior;
/// the matrix product's root-first adds are a different arithmetic
/// class and would move deep chains' bits). The matrix path
/// composes only when a rotation or scale contributor exists — the
/// disclosed arithmetic change, staged exactly there.
/// `None` for an id the collection does not hold (fail-closed, the
/// chain-sum's own law).
///
/// STAGED (DECISIONS P0-EDITOR-2-PHASE-2): the renderer's
/// winding stage and the reparent's matrix-recompute stage consume
/// this seam; the measurement battery and the tolerance proposals
/// ride it today.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the staged TRS core: the renderer's winding stage and the \
                  matrix-recompute stage consume it (DECISIONS P0-EDITOR-2-PHASE-2)"
    )
)]
pub(in crate::app) fn composed_world_transform_over(
    objects: &[SceneObject],
    id: u64,
    effective: &impl Fn(&SceneObject) -> ([f32; 3], [f32; 3], [f32; 3]),
) -> Option<crate::math::Mat4> {
    let object_at = |id: u64| {
        let at = objects.partition_point(|object| object.id < id);
        objects.get(at).filter(|object| object.id == id)
    };
    // The chain, child-first (the forest law's count bound) — the
    // bound's EXHAUSTION names a parent cycle the admission would
    // have refused: the composition fails closed with `None` (never
    // a partial repeated chain escaping), exactly the chain-sum and
    // winding twins' own law.
    let mut chain = Vec::new();
    let mut current = id;
    let mut rooted = false;
    for _ in 0..objects.len() {
        let object = object_at(current)?;
        chain.push(object);
        match object.parent.and_then(object_at) {
            Some(parent) => current = parent.id,
            None => {
                rooted = true;
                break;
            }
        }
    }
    if !rooted {
        return None;
    }
    // The bit-preservation fast path: a translation-only chain
    // composes through the EXISTING chain-sum (the visible
    // translation seam), the matrix built from its pose.
    let translation_only = chain.iter().all(|object| {
        let (translation, rotation, scale) = effective(object);
        rotation_is_identity(&rotation) && scale_is_identity(&scale) && {
            let _ = translation;
            true
        }
    });
    if translation_only {
        let pose = composed_world_translation_over(objects, id, &|queried| {
            object_at(queried).map(|object| effective(object).0)
        })?;
        let mut world = crate::math::identity();
        world[3] = [pose[0], pose[1], pose[2], 1.0];
        return Some(world);
    }
    // The matrix path: root-first composition (the mathematical
    // definition's own order).
    let mut world = crate::math::identity();
    for object in chain.iter().rev() {
        let (translation, rotation, scale) = effective(object);
        let local = local_transform_matrix(&translation, &rotation, &scale);
        world = crate::math::mul(&world, &local);
    }
    Some(world)
}

/// The composed world transform's WINDING SIGN (the staged TRS's
/// determinant rule): the sign of det(world) = the product of the
/// chain's per-axis scale signs (every Euler rotation is proper —
/// det(R) = +1 — so only the scales sign the determinant; nested
/// reflections compose by multiplication, the mirrored-winding
/// rule the renderer's consumption will read). `0` names the
/// SINGULAR transform (a zero scale axis somewhere up the chain —
/// the inverse-unavailable case every editing door that needs the
/// inverse refuses on). The closed form needs no matrix product:
/// the sign is exact f32 sign arithmetic, deterministic on every
/// platform.
pub(in crate::app) fn composed_winding_sign(
    objects: &[SceneObject],
    id: u64,
    effective: &impl Fn(&SceneObject) -> ([f32; 3], [f32; 3], [f32; 3]),
) -> Option<i8> {
    let object_at = |id: u64| {
        let at = objects.partition_point(|object| object.id < id);
        objects.get(at).filter(|object| object.id == id)
    };
    let mut current = id;
    let mut sign = 1i8;
    for _ in 0..objects.len() {
        let object = object_at(current)?;
        let (_, _, scale) = effective(object);
        for axis in scale {
            if !axis.is_finite() || axis == 0.0 {
                return Some(0);
            }
            if axis < 0.0 {
                sign = -sign;
            }
        }
        match object.parent.and_then(object_at) {
            Some(parent) => current = parent.id,
            None => return Some(sign),
        }
    }
    None
}

/// THE ONE POSE SOURCE (P0-EDITOR-2 stage 2 — the handoff's
/// pending-poses gap): an object's composed world pose over the
/// FULL visible state — the HELD object's working local, every
/// STASHED pending local (the #295 stable-id stash, ascending id),
/// the durable document below. Every visible-pose reader — the
/// viewport's box draw and ray pick, the machine's gizmo pivot and
/// object pick, the composition's current-translation seam, the
/// Play derivation — addresses THIS rule (never the single-pair
/// form, which left the drawn box and the pick at the durable pose
/// while the gizmo and the Play body rode the pending one — the
/// same object showing two different poses). Zero allocation: the
/// pending entries arrive as a borrowed slice.
#[cfg(feature = "presentation")]
pub(in crate::app) fn composed_world_pose(
    objects: &[SceneObject],
    id: u64,
    held: u64,
    working: [f32; 3],
    pending: &[crate::app::edit::PendingEntry],
) -> Option<[f32; 3]> {
    composed_world_translation_over(objects, id, &|queried| {
        if queried == held {
            return Some(working);
        }
        pending
            .iter()
            .find(|entry| entry.0 == queried)
            .map(|entry| entry.1)
            .or_else(|| {
                objects
                    .binary_search_by_key(&queried, |object| object.id)
                    .ok()
                    .map(|index| objects[index].translation)
            })
    })
}

/// The composed world pose with ONE local substitution: the HELD
/// object's WORKING local replaces its durable one in the SAME
/// child-first accumulation. P0-EDITOR-2 stage 2: the production
/// render/pick paths now address [`composed_world_pose`] (the
/// pending stash included — the one-pose-source law). Saved play uses
/// [`composed_world_translation`]. The substitution applies only
/// where the walk passes through the held id (a stale machine
/// target substitutes nothing); the ancestors compose from their
/// durable locals.
pub(in crate::app) fn composed_world_translation_with(
    objects: &[SceneObject],
    id: u64,
    working: Option<(u64, [f32; 3])>,
) -> Option<[f32; 3]> {
    composed_world_translation_over(objects, id, &|queried| match working {
        Some((held, pose)) if held == queried => Some(pose),
        _ => objects
            .binary_search_by_key(&queried, |object| object.id)
            .ok()
            .map(|index| objects[index].translation),
    })
}

/// The admitted pipeline a scene asset reference names — the typed
/// half of the reference (M5 §1c's ratified subset: static meshes
/// onto the lit-textured pipeline). The wire form is a `u64`
/// discriminant, fail-closed on any other value; a second kind
/// earns its variant when a second admitted pipeline exists.
///
/// R4-1b mints the second kind: [`AssetKind::SkinnedMesh`]
/// (discriminant 1) names the SKINNED proxy pipeline — an admitted
/// glTF skin and animation clip whose canonical source bytes
/// (`postrust/skin-source/1`, the `admitted_skin` wiring's form)
/// feed engine-animation's typed boundary and the renderer's
/// skinned path. Readers refuse unknown discriminants.
///
/// The overnight B2+B7 phase 2 mints the third kind:
/// [`AssetKind::CookedTexture`] (discriminant 2) names the
/// COOK-TEXTURE envelope pipeline (the isolated round-trip
/// prototype, owner-gated for any live wire) — a PRCOOK02 artifact
/// and its authoring manifest wrapped in the
/// `postrust/cook-texture/1` domain envelope the asset store
/// publishes (see `assets`). NOT a mesh kind: the bytes feed the
/// renderer's validated-texture boundary
/// (`engine_renderer::cook`'s hardened reader), never a mesh
/// pipeline; the reference's hash is the WHOLE envelope's content
/// identity, DISTINCT from the embedded cook digest the manifest's
/// row carries (two identities, never conflated).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    /// A static mesh (positions/normals/uv + one material) — the
    /// glTF subset §1c ratifies for M5.
    StaticMesh,
    /// A skinned mesh with its animation clip (joints, inverse
    /// binds, weighted vertices, keyframed tracks) — the R4-1b
    /// subset: the bounded skin asset admitted through
    /// engine-animation's typed boundary, evaluated onto the
    /// renderer's pose palette.
    SkinnedMesh,
    /// A cooked texture (PRCOOK02 artifact + manifest in the
    /// tagged envelope) — the overnight B2+B7 prototype's admitted
    /// pipeline: the bytes feed the renderer's validated-texture
    /// boundary, not a mesh pipeline.
    CookedTexture,
    /// Explicit, instance-local collision assignment for artwork.
    Collider,
}

impl AssetKind {
    /// The wire discriminant (`StaticMesh` is 0, `SkinnedMesh` is
    /// 1, `CookedTexture` is 2 and `Collider` is 3).
    pub(crate) const fn discriminant(self) -> u64 {
        match self {
            AssetKind::StaticMesh => 0,
            AssetKind::SkinnedMesh => 1,
            AssetKind::CookedTexture => 2,
            AssetKind::Collider => 3,
        }
    }

    /// Decodes the wire discriminant — fail-closed on every value
    /// this build does not define (never a guess across kinds).
    pub(crate) fn from_discriminant(value: u64) -> Result<Self, SaveError> {
        match value {
            0 => Ok(AssetKind::StaticMesh),
            1 => Ok(AssetKind::SkinnedMesh),
            2 => Ok(AssetKind::CookedTexture),
            3 => Ok(AssetKind::Collider),
            discriminant => Err(SaveError::Enum {
                section: ASSETS_SECTION_DOMAIN,
                discriminant,
            }),
        }
    }
}

/// A derived collision role for one object in the current Play session.
/// Assignment comes from the instance collider asset. Selection chooses the moving box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum PlayCollisionRole {
    /// The session's single dynamic unit crate.
    DynamicBox,
    /// The skin follows the one kinematic player controller.
    Player,
    /// A frozen static unit box in the player and dynamics worlds.
    StaticBox,
    /// Rendered artwork with no collision contribution.
    VisualOnly,
}

/// Geometry relevant to Play before selection and transform validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayGeometry {
    Box,
    StaticMesh,
    SkinnedMesh,
}

impl SceneObject {
    /// Include inherited assets. A skin overrides any static mesh, while
    /// textures alone leave a box eligible for selection.
    pub fn play_geometry(&self, document: &SceneDocument) -> PlayGeometry {
        self.play_assets(document).geometry
    }

    /// Collect facts once, deferring refusals until their original stage
    /// (role, local transform, collider identity, then artwork).
    pub(super) fn play_assets<'a>(&'a self, document: &'a SceneDocument) -> PlayAssets<'a> {
        let shared = self.definition.and_then(|id| document.definition_with(id));
        let mut assets = PlayAssets {
            object: self,
            geometry: PlayGeometry::Box,
            mesh: None,
            conflicting_mesh: false,
            collider: None,
            duplicate_collider: false,
            inherited_collider: false,
        };
        for (inherited, refs) in [
            (false, self.assets.as_slice()),
            (true, shared.map_or(&[][..], |d| d.assets.as_slice())),
        ] {
            for reference in refs {
                match reference.kind {
                    AssetKind::SkinnedMesh | AssetKind::StaticMesh => {
                        if reference.kind == AssetKind::SkinnedMesh {
                            assets.geometry = PlayGeometry::SkinnedMesh;
                        } else if assets.geometry == PlayGeometry::Box {
                            assets.geometry = PlayGeometry::StaticMesh;
                        }
                        if assets
                            .mesh
                            .replace(reference)
                            .is_some_and(|old| old != reference)
                        {
                            assets.conflicting_mesh = true;
                        }
                    }
                    AssetKind::Collider if inherited => assets.inherited_collider = true,
                    AssetKind::Collider => {
                        if assets.collider.replace(reference).is_some() {
                            assets.duplicate_collider = true;
                        }
                    }
                    AssetKind::CookedTexture => {}
                }
            }
        }
        assets
    }
}

pub(super) struct PlayAssets<'a> {
    pub(super) object: &'a SceneObject,
    pub(super) geometry: PlayGeometry,
    mesh: Option<&'a AssetRef>,
    conflicting_mesh: bool,
    collider: Option<&'a AssetRef>,
    duplicate_collider: bool,
    inherited_collider: bool,
}

impl PlayAssets<'_> {
    pub(super) fn mesh(&self) -> Result<&AssetRef, &'static str> {
        if self.conflicting_mesh {
            return Err("a collider requires exactly one mesh");
        }
        self.mesh.ok_or("missing artwork")
    }

    pub(super) fn instance_collider(&self) -> Result<Option<&AssetRef>, String> {
        if self.inherited_collider {
            return Err("assign colliders directly to instances".into());
        }
        if self.duplicate_collider {
            return Err(format!(
                "object {} has an incompatible collider",
                self.object.id
            ));
        }
        Ok(self.collider)
    }

    /// Only a direct collider participates in role selection. The
    /// instance check separately refuses any inherited collider.
    pub(super) fn role(&self, held: u64) -> Result<PlayCollisionRole, String> {
        let object = self.object;
        if self.collider.is_some() {
            if object.id == held {
                return Err("select the crate before Play, not the artwork".into());
            }
            return match self.geometry {
                PlayGeometry::SkinnedMesh => Ok(PlayCollisionRole::Player),
                PlayGeometry::StaticMesh => Ok(PlayCollisionRole::StaticBox),
                PlayGeometry::Box => Err("collider requires artwork".into()),
            };
        }
        match self.geometry {
            PlayGeometry::SkinnedMesh => Err(format!(
                "object {} ({}) uses SkinnedMesh, which has no authored collision shape; assign a player collider or detach it from the Play scene",
                object.id, object.name
            )),
            PlayGeometry::StaticMesh if object.id == held => Err(format!(
                "object {} ({}) is a StaticMesh with no authored collision shape; select an assetless box object before Play",
                object.id, object.name
            )),
            PlayGeometry::StaticMesh => Ok(PlayCollisionRole::VisualOnly),
            PlayGeometry::Box if object.id == held => Ok(PlayCollisionRole::DynamicBox),
            PlayGeometry::Box => Ok(PlayCollisionRole::StaticBox),
        }
    }
}

/// Validate one effective local transform for the NEW checked Play API.
/// Every object, and therefore every ancestor, is checked by the caller.
/// Non-identity rotation or scale is refused with the object's identity rather
/// than being represented by an implied unit AABB. Legacy public derivation is
/// unchanged and its unit-AABB fallback is explicitly unsupported, not full TRS.
pub(in crate::app) fn validate_play_translation_only(
    object: &SceneObject,
    effective: ([f32; 3], [f32; 3], [f32; 3]),
) -> Result<(), String> {
    let (translation, rotation, scale) = effective;
    if translation
        .iter()
        .chain(rotation.iter())
        .chain(scale.iter())
        .any(|value| !value.is_finite())
    {
        return Err(format!(
            "object {} ({}) has a non-finite Play transform",
            object.id, object.name
        ));
    }
    if !rotation_is_identity(&rotation) {
        return Err(format!(
            "object {} ({}) has unsupported rotation {:?}; checked Play supports translation only",
            object.id, object.name, rotation
        ));
    }
    if !scale_is_identity(&scale) {
        return Err(format!(
            "object {} ({}) has unsupported scale {:?}; checked Play supports translation only",
            object.id, object.name, scale
        ));
    }
    Ok(())
}

/// One asset reference the versioned authored scene records: the
/// asset's content identity — the EXISTING content `Hash` the
/// persistence store already mints (SHA-256 over the admitted
/// bytes, REUSED here, never re-derived) — plus the
/// [`AssetKind`] naming the admitted pipeline the bytes feed. The
/// reference names the asset's FILE under the project root's
/// `assets` store (see `assets`); the bytes themselves never
/// enter the scene content (AGENTS.md priority 3: save costs stay
/// flat in art volume).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssetRef {
    /// The admitted pipeline the referenced bytes feed.
    pub kind: AssetKind,
    /// The referenced asset's content identity.
    pub hash: Hash,
}

/// One asset definition the document holds (the wave-1a schema
/// ladder, step 1): a NAMED, shared reference set — the entity
/// [`SceneObject`] instances reference through their optional
/// instance-reference section, so art shared by many objects is
/// recorded once and referenced per instance (the shared-art shape
/// the joint-acceptance corpus already exercises at the wire level
/// through duplicate per-object references, given a first-class
/// entity). Mirrors [`SceneObject`]'s identity law exactly: ids
/// mint from the document's definition watermark (strictly
/// ordered, never reused — a removal never lowers the watermark),
/// the name passes the same bound every name passes
/// (`MAX_OBJECT_NAME_BYTES`), and the reference set is canonical
/// (strictly ascending by identity, at least one reference — a
/// definition exists to share art).
#[derive(Debug, Clone, PartialEq)]
pub struct SceneDefinition {
    pub id: u64,
    pub name: String,
    pub assets: Vec<AssetRef>,
}

/// The first scene format contains a single built-in crate with a stable ID.
///
/// The M5 asset-reference extension (§1d): `assets` holds the
/// scene's asset references, canonically ordered by content hash
/// (ascending, no duplicate identities — `decode` enforces both).
/// An EMPTY list is the assetless form, which encodes BYTE-IDENTICALLY
/// to the pre-asset format (the section is absent, never empty).
///
/// The instance-reference extension (the wave-1a schema ladder,
/// step 1): `definition` optionally names the asset DEFINITION
/// this object instantiates — the definition's id in this
/// document's collection. `None` is the instance-less form, which
/// encodes byte-identically to the pre-ladder form (the section is
/// absent). A held definition id is the only legal value: the
/// document's admission refuses a dangling reference typed (a
/// reference naming a definition this revision does not hold is an
/// authoring pointer nowhere, never partially loaded).
///
/// The transform extensions (the wave-1a schema ladder, step 2):
/// `rotation` (the Euler-angle triple, radians) and `scale` (the
/// per-axis scale triple) carry the object's transform state
/// beside the translation, each ABSENT from the wire while it
/// equals its default BY BITS (`[0.0; 3]` / `[1.0; 1.0; 1.0]` —
/// the pre-step form stays byte-identical), each riding its own
/// optional section in the canonical TRS order after the
/// translation. The values are authored data: raw finite `f32`s
/// admitted by the ONE field-integrity gate every object passes
/// (a non-finite rotation or scale refuses exactly as a
/// non-finite translation does), compared bit-exactly by the
/// no-op law (a signed-zero rotation is a real edit), and left
/// uninterpreted here — the renderer's consumption of a
/// non-translation transform is a later step's question.
///
/// The parent extension (the wave-1a schema ladder, step 3: scene
/// hierarchy authoring): `parent` optionally names the object this
/// one is parented to — a `u64` object id in the same document;
/// `None` is a root. ABSENT from the wire while `None` (the
/// definition section's own Option-law, never a default-bearing
/// section — a present section always carries a real id), riding
/// its own optional section after the scale section and before the
/// instance-reference section. The value is authored scene-graph
/// structure: the document's admission enforces the parent
/// invariants (a dangling parent, a self-parent, and a parent
/// cycle each refuse typed — one rule per invariant, both doors),
/// the service's `set_object_parent` is its value op, and the
/// consumption (the outliner's hierarchy, the inspector's parent
/// field) is a later step's question. No parent<child id relation
/// is implied: re-parenting to a later-minted object is legal
/// editorially (the forest rule alone governs).
#[derive(Debug, Clone, PartialEq)]
pub struct SceneObject {
    pub id: u64,
    pub name: String,
    pub translation: [f32; 3],
    /// The object's Euler-angle rotation (radians) — the rotation
    /// section's value, `[0.0; 3]` when never set (the section's
    /// absent form).
    pub rotation: [f32; 3],
    /// The object's per-axis scale — the scale section's value,
    /// `[1.0; 1.0; 1.0]` when never set (the section's absent
    /// form).
    pub scale: [f32; 3],
    /// The object this one is parented to — the parent section's
    /// value, `None` for a root (the section's absent form). The
    /// id names an object in the same document (the admission's
    /// dangling rule) that is not this object (the self rule), and
    /// the parent graph over the whole document is a forest (the
    /// marking-walk rule).
    pub parent: Option<u64>,
    pub assets: Vec<AssetRef>,
    pub definition: Option<u64>,
}

impl Default for SceneObject {
    fn default() -> Self {
        Self {
            id: 1,
            name: "Crate".to_owned(),
            translation: [0.0; 3],
            rotation: DEFAULT_ROTATION,
            scale: DEFAULT_SCALE,
            parent: None,
            assets: Vec::new(),
            definition: None,
        }
    }
}

impl SceneObject {
    /// The standalone v1 object bytes — the test-tier golden-fixture
    /// surface. Production v2 writes embed `encode_into` output, so
    /// this convenience stays with the old-form witnesses.
    #[cfg(test)]
    fn encode(&self) -> Vec<u8> {
        let mut encoder = Encoder::new();
        self.encode_into(&mut encoder);
        encoder.into_bytes()
    }

    /// Appends this object's canonical v1 bytes to `encoder` —
    /// byte-for-byte the form [`Self::encode`] produces, split out
    /// so the v2 document encoder emits each held object's bytes
    /// VERBATIM (the embed property, R2-D0 §5.3 promise 3: a
    /// document is the v2 header plus the unmodified v1 bytes of
    /// every object it holds — the v1 born/moved pins remain the
    /// object-level witnesses inside it). The transform sections
    /// (the ladder's step 2) ride AFTER the translation in the
    /// canonical TRS order — rotation, then scale — each ABSENT
    /// when the value equals its default BY BITS (the pre-step form
    /// stays byte-identical — the section is absent, never
    /// default-bearing), then the parent-reference section (the
    /// ladder's step 3: the object's place in the scene graph,
    /// ABSENT when `None` — the Option-law, never a
    /// default-bearing section), then the instance-reference
    /// section, then the asset-reference section (the parse
    /// enforces the same order).
    fn encode_into(&self, encoder: &mut Encoder) {
        encoder.write_str(SCENE_DOMAIN);
        encoder.write_u64(self.id);
        encoder.write_str(&self.name);
        for coordinate in self.translation {
            encoder.write_u32(coordinate.to_bits());
        }
        // The rotation section: written ONLY when the rotation
        // differs from the no-rotation default BY BITS (the
        // bit-exact comparison, never `f32 ==` — a signed-zero
        // rotation is a real value the section carries).
        if !triples_bit_identical(&self.rotation, &DEFAULT_ROTATION) {
            encoder.write_str(ROTATION_SECTION_DOMAIN);
            for angle in self.rotation {
                encoder.write_u32(angle.to_bits());
            }
        }
        // The scale section: the same law on the identity default.
        if !triples_bit_identical(&self.scale, &DEFAULT_SCALE) {
            encoder.write_str(SCALE_SECTION_DOMAIN);
            for factor in self.scale {
                encoder.write_u32(factor.to_bits());
            }
        }
        // The parent-reference section (the ladder's step 3):
        // written ONLY when the object is parented (the canonical
        // section order: the object's transform state first, then
        // its place in the scene graph, then the instance it names,
        // its own art second). A root object emits nothing here —
        // the section is absent, never a default-bearing id.
        if let Some(parent) = self.parent {
            encoder.write_str(PARENT_SECTION_DOMAIN);
            encoder.write_u64(parent);
        }
        // The instance-reference section: written ONLY when the
        // object instantiates a definition.
        if let Some(definition) = self.definition {
            encoder.write_str(DEFINITION_SECTION_DOMAIN);
            encoder.write_u64(definition);
        }
        // The asset-reference section: written ONLY when a reference
        // exists (the assetless form emits nothing after the
        // translation — byte-identical to the pre-asset format).
        if !self.assets.is_empty() {
            encoder.write_str(ASSETS_SECTION_DOMAIN);
            encoder.write_count(self.assets.len());
            for reference in &self.assets {
                encoder.write_u64(reference.kind.discriminant());
                encoder.write_bytes(reference.hash.as_bytes());
            }
        }
    }

    /// Decodes one authored-scene content object. `load` walks the
    /// head; the M4 journal-as-undo adapter's recovery walk decodes
    /// the WHOLE scene-family chain through the same seam (one
    /// decoder for one format — never re-derived in two places).
    ///
    /// The trailing asset-reference section (M5 §1d): bytes that
    /// remain after the translation carry the section — its
    /// versioned domain tag, then the count, then per reference the
    /// kind discriminant and the 32 identity bytes. The section's
    /// collection is canonical (strictly ascending by hash — one
    /// comparison enforces both the order and the no-duplicate
    /// rule) and a section carrying zero references is rejected:
    /// the encoder never emits one (assetless is ABSENT), so an
    /// empty section is a noncanonical form, never repaired.
    pub(super) fn decode(bytes: &[u8]) -> Result<Self, SaveError> {
        let mut decoder = Decoder::new(bytes);
        decoder.read_domain(SCENE_DOMAIN)?;
        let (object, section) = Self::parse_fields(&mut decoder)?;
        // A tag that is not the asset section's is a section this
        // reader does not know (a future version, or — in a v2
        // document stream — the next object's leading tag, which a
        // v1 reader equally refuses to interpret): refuse exactly
        // the Domain error the base decoder's own gate produced,
        // the identical error the v1 battery pins.
        if let Some(observed) = section {
            return Err(SaveError::Domain {
                expected: ASSETS_SECTION_DOMAIN,
                observed,
            });
        }
        decoder.finish()?;
        // The field-integrity gate, the v1 reader's own battery-
        // pinned form: every authored f32 triple the object
        // carries — translation, rotation, scale — must be finite
        // (the ladder's step 2 extends the translation-only gate to
        // the transform sections' values; the document reader's
        // shared admit_fields carries the identical rule).
        if object.id == 0
            || object.name.trim().is_empty()
            || !object.translation.iter().all(|v| v.is_finite())
            || !object.rotation.iter().all(|v| v.is_finite())
            || !object.scale.iter().all(|v| v.is_finite())
        {
            return Err(SaveError::Integrity("editor-scene/invalid-object"));
        }
        Ok(object)
    }

    /// Parses one canonical reference collection — the count and
    /// the kind/identity pairs — the ONE pair parse the object's
    /// asset-reference section and a definition's reference set
    /// both consume (the `scene.rs` one-decoder law; SF1's
    /// one-rule-per-invariant shape: the count rule and the pair
    /// rule are the parent's single-sourced forms, the sequence
    /// numbers are the offending element's index, and a collection
    /// carrying zero references is the noncanonical empty section,
    /// never repaired).
    fn parse_reference_section(decoder: &mut Decoder) -> Result<Vec<AssetRef>, SaveError> {
        let count = decoder.read_count(
            MAX_SCENE_ASSETS,
            ASSETS_SECTION_DOMAIN,
            "asset-reference count",
        )?;
        if count == 0 {
            return Err(SaveError::Integrity("editor-scene/empty-asset-section"));
        }
        let mut assets = Vec::with_capacity(count as usize);
        let mut previous: Option<Hash> = None;
        for seq in 0..count {
            let kind = AssetKind::from_discriminant(decoder.read_u64()?)?;
            let identity = decoder.read_bytes(Hash::WIDTH, ASSETS_SECTION_DOMAIN)?;
            let hash = Hash::from_bytes(identity)
                .ok_or(SaveError::Integrity("editor-scene/invalid-asset-identity"))?;
            // The ONE pair rule (SF1): the same comparison core
            // the value admission's admit_references consumes.
            admit_reference_step(previous, hash, seq)?;
            previous = Some(hash);
            assets.push(AssetRef { kind, hash });
        }
        Ok(assets)
    }

    /// Parses one object's fields AFTER its leading domain tag —
    /// the shared parse, one implementation with two callers (the
    /// v1 reader above and the v2 document stream in [`document`],
    /// the `scene.rs` one-decoder law lifted to the collection).
    ///
    /// The section walk (the ladder's step 2, the step-1 handback
    /// generalized; the step-3 parent slot inserted between the
    /// transform sections and the instance-reference section):
    /// bytes that remain after the translation carry this object's
    /// optional sections in the CANONICAL order — rotation, scale,
    /// the parent-reference section, the instance-reference
    /// section, then the asset-reference section — each at most
    /// once, each ABSENT when unused. The house `Decoder` cannot
    /// peek without consuming, so the walk reads a tag to classify
    /// it and hands a tag it does not know — or a section out of
    /// its canonical position (a duplicate, or a mis-ordering) —
    /// back as `Some(observed)`: the v1 caller re-mints the exact
    /// `Domain` refusal above (the v1 error shape is part of the
    /// format's compatibility surface), and the document caller
    /// adopts it as the next object's leading tag. The asset
    /// section is the object's LAST word: the walk STOPS there
    /// (bytes after it belong to the caller, exactly as before).
    /// The eager tag read happens ONLY at a section boundary the
    /// form defines — after the translation, then after each
    /// section the walk admits — and only while bytes remain, so
    /// every pre-step shape parses with exactly the reads, their
    /// order, and every error the v1 decoder's own battery pins
    /// (the assetless object reads no tag; the instance-bearing
    /// form reads its tag then, only when bytes remain, the one tag
    /// that may follow; the asset-bearing form reads its tag and
    /// stops). The reads, their order, and every error below are
    /// the v1 decoder's own, unchanged. The parent section's value
    /// is read here but ADMITTED by the document's cross-collection
    /// rules (a parent names a collection member — the single
    /// object this v1 reader decodes cannot hold one, so the v1
    /// caller's own battery pins that form's refusal through the
    /// migration's admission).
    fn parse_fields(decoder: &mut Decoder) -> Result<(Self, Option<String>), SaveError> {
        let id = decoder.read_u64()?;
        let name = decoder
            .read_str(MAX_OBJECT_NAME_BYTES, SCENE_DOMAIN)?
            .to_owned();
        let translation = [
            f32::from_bits(decoder.read_u32()?),
            f32::from_bits(decoder.read_u32()?),
            f32::from_bits(decoder.read_u32()?),
        ];
        let mut rotation = DEFAULT_ROTATION;
        let mut scale = DEFAULT_SCALE;
        let mut assets = Vec::new();
        let mut parent = None;
        let mut definition = None;
        let mut pending = None;
        // The canonical-order cursor: the earliest section that may
        // still be consumed. A tag wearing a position AT OR AFTER
        // the cursor is admitted and the cursor advances past it; a
        // tag before the cursor (a duplicate, or a section out of
        // order) is not an object tag the walk knows, and hands
        // back to the caller's own gates — the fail-closed law the
        // step-1 handback already rode.
        let mut next_section = Section::Rotation;
        while decoder.remaining() > 0 {
            let observed = decoder.read_str(engine_core::wire::MAX_TAG_LEN, "domain-tag")?;
            let stage = next_section;
            if observed == ROTATION_SECTION_DOMAIN && Section::Rotation >= stage {
                rotation = parse_transform_section(
                    decoder,
                    &DEFAULT_ROTATION,
                    "editor-scene/zero-rotation-section",
                )?;
                next_section = Section::Scale;
            } else if observed == SCALE_SECTION_DOMAIN && Section::Scale >= stage {
                scale = parse_transform_section(
                    decoder,
                    &DEFAULT_SCALE,
                    "editor-scene/identity-scale-section",
                )?;
                next_section = Section::Parent;
            } else if observed == PARENT_SECTION_DOMAIN && Section::Parent >= stage {
                // The parent-reference section (the ladder's step
                // 3): the object this one is parented to. The id's
                // admission is the document's cross-collection
                // rule (post-parse, where the collection exists);
                // the walk's own law here is the canonical slot —
                // after the transforms, before the instance.
                parent = Some(decoder.read_u64()?);
                next_section = Section::Definition;
            } else if observed == DEFINITION_SECTION_DOMAIN && Section::Definition >= stage {
                // The instance-reference section: the definition id
                // this object instantiates. Only in this
                // instance-bearing form may another section follow —
                // the canonical order's next slot, the object's own
                // art.
                definition = Some(decoder.read_u64()?);
                next_section = Section::Assets;
            } else if observed == ASSETS_SECTION_DOMAIN {
                // The object's own art — the LAST word: bytes after
                // the asset section belong to the caller, exactly as
                // before the ladder. The cursor check the siblings
                // carry is VACUOUS here by construction — Assets is
                // the cursor's maximum position, so the tag is at or
                // after every reachable stage — and the walk STOPS
                // at this arm, so no later section can follow it.
                assets = Self::parse_reference_section(decoder)?;
                break;
            } else {
                pending = Some(observed.to_owned());
                break;
            }
        }
        Ok((
            Self {
                id,
                name,
                translation,
                rotation,
                scale,
                parent,
                assets,
                definition,
            },
            pending,
        ))
    }
}

/// The object's optional sections in their canonical wire order
/// (the section walk's cursor, the ladder's step 2 with the step-3
/// parent slot): the position a section occupies, advancing as the
/// walk admits each one. A tag wearing a position at or after the
/// cursor is in order; a tag before it is a duplicate or a
/// mis-ordering, and hands back to the caller's own gates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Section {
    Rotation,
    Scale,
    Parent,
    Definition,
    Assets,
}

/// Parses one transform section's triple — the rotation or scale
/// values — the ONE shared parse both transform sections consume
/// (the `scene.rs` one-decoder law): three `u32` bit patterns read
/// in fixed axis order, then the canonical-form gate. A section
/// carrying the DEFAULT bits is a noncanonical form the encoder
/// never emits (absent-when-default is the wire law, so a
/// present-and-default section would break the decode→encode
/// identity on bytes), refused typed, never repaired — the
/// definitions section's own virgin-watermark discipline.
fn parse_transform_section(
    decoder: &mut Decoder,
    default: &[f32; 3],
    noncanonical: &'static str,
) -> Result<[f32; 3], SaveError> {
    let values = [
        f32::from_bits(decoder.read_u32()?),
        f32::from_bits(decoder.read_u32()?),
        f32::from_bits(decoder.read_u32()?),
    ];
    if triples_bit_identical(&values, default) {
        return Err(SaveError::Integrity(noncanonical));
    }
    Ok(values)
}

/// Frozen v1 single-object walk, retained as the test-tier
/// old-content witness: production reads and migrates v1 heads
/// through `decode_family_head` inside the D2 service.
#[cfg(test)]
pub(super) fn load(medium: &mut impl CanonicalMedium) -> Result<SceneObject, String> {
    let mut next = medium.head().map_err(|error| error.to_string())?;
    while let Some(id) = next {
        let record = medium.read_record(&id).map_err(|error| error.to_string())?;
        if record
            .idempotency_key
            .as_deref()
            .is_some_and(|key| key.starts_with(SCENE_FAMILY.as_bytes()))
        {
            let [hash] = record.content_refs.as_slice() else {
                return Err("authored scene revision must reference one object".to_owned());
            };
            let bytes = medium
                .read_object(hash)
                .map_err(|error| error.to_string())?;
            return SceneObject::decode(&bytes)
                .map_err(|error| format!("read authored scene: {error}"));
        }
        next = record.parent;
    }
    // Projects created by the first terminal scaffold have only a runtime snapshot.
    Ok(SceneObject::default())
}

/// Frozen v1 single-object append, retained as the test-tier
/// old-project fixture/migration witness: every production write
/// now goes through the service's v2 `save_document` seam.
#[cfg(test)]
pub(super) fn save(
    medium: &mut impl CanonicalMedium,
    object: &SceneObject,
    tick: u64,
) -> Result<AppendOutcome, String> {
    let parent = medium
        .head()
        .map_err(|error| error.to_string())?
        .ok_or("the project campaign is unfounded")?;
    let parent_epoch = medium
        .read_record(&parent)
        .map_err(|error| error.to_string())?
        .epoch;
    let content = StoredObject::new(object.encode()).map_err(|error| error.to_string())?;
    let mut key = SCENE_DOMAIN.as_bytes().to_vec();
    key.push(0);
    key.extend_from_slice(parent.as_bytes());
    key.extend_from_slice(content.hash().as_bytes());
    let record = RevisionRecord::try_regular(parent, parent_epoch, tick)
        .ok_or("the project revision counter is exhausted")?
        .with_content_refs(vec![content.hash()])
        .with_idempotency_key(key);

    medium
        .append(&record, &[content], Some(parent))
        .map_err(|error| error.to_string())
}

// The v2 document's journal seams (R2-D0 D1). Production consumes
// them through `ProjectService::save_document`/`append_document`;
// their bodies deliberately MIRROR the frozen v1 pair's transaction
// shape (the revision stamp, the parent epoch, the content object,
// the family idempotency key) rather than refactoring it — the v1
// pair's byte identity is the compatibility surface, while every
// service write is v2.
pub(super) fn save_document(
    medium: &mut SqliteMedium,
    document: &SceneDocument,
    tick: u64,
) -> Result<AppendOutcome, String> {
    let prepared = prepare_document_append(medium, document, tick)?;
    append_prepared_document(medium, prepared)
}

/// One document append after its advisory parent/epoch read: the
/// canonical content object and the regular revision derived from
/// it. The split lets the service's persistence witnesses place a
/// real foreign write between this read and the CAS append — the
/// session can also lose the parent before this read. Production
/// callers use [`save_document`] directly.
struct PreparedDocumentAppend {
    parent: Hash,
    record: RevisionRecord,
    content: StoredObject,
}

fn prepare_document_append(
    medium: &mut SqliteMedium,
    document: &SceneDocument,
    tick: u64,
) -> Result<PreparedDocumentAppend, String> {
    // Use the session's verified snapshot. Refreshing the parent here
    // would let a foreign revision authorize a stale working document.
    // The append checks it again under the write transaction.
    let parent = medium
        .verified_head()
        .ok_or("the project campaign is unfounded")?;
    let parent_epoch = medium
        .read_record(&parent)
        .map_err(|error| error.to_string())?
        .epoch;
    let content = StoredObject::new(document.encode()).map_err(|error| error.to_string())?;
    // The idempotency-key law unchanged in shape (R2-D0 §3.2): the
    // `/2` domain bytes + 0x00 + parent + content hash — the family
    // prefix `postrust/editor-scene/` is identical, so the load and
    // undo family walks match both versions under the one prefix.
    let mut key = SCENE_DOCUMENT_DOMAIN.as_bytes().to_vec();
    key.push(0);
    key.extend_from_slice(parent.as_bytes());
    key.extend_from_slice(content.hash().as_bytes());
    let record = RevisionRecord::try_regular(parent, parent_epoch, tick)
        .ok_or("the project revision counter is exhausted")?
        .with_content_refs(vec![content.hash()])
        .with_idempotency_key(key);
    Ok(PreparedDocumentAppend {
        parent,
        record,
        content,
    })
}

fn append_prepared_document(
    medium: &mut impl CanonicalMedium,
    prepared: PreparedDocumentAppend,
) -> Result<AppendOutcome, String> {
    medium
        .append(&prepared.record, &[prepared.content], Some(prepared.parent))
        .map_err(|error| error.to_string())
}

/// The service battery's CAS-window seam: runs `before_append`
/// after the expected parent has been read and before the real
/// SQLite append. The production `save_document` path never takes a
/// hook; only this `cfg(test)` entry does.
#[cfg(test)]
pub(super) fn save_document_with_before_append(
    medium: &mut SqliteMedium,
    document: &SceneDocument,
    tick: u64,
    before_append: impl FnOnce() -> Result<(), String>,
) -> Result<AppendOutcome, String> {
    let prepared = prepare_document_append(medium, document, tick)?;
    before_append()?;
    append_prepared_document(medium, prepared)
}

// Independent parent-walk oracle for the verified open projection.
#[cfg(test)]
pub(super) fn load_document(
    medium: &mut impl CanonicalMedium,
    limits: &DocumentDecodeLimits,
) -> Result<SceneDocument, String> {
    let mut next = medium.head().map_err(|e| e.to_string())?;
    let mut found = None;
    while let Some(id) = next {
        let record = medium.read_record(&id).map_err(|e| e.to_string())?;
        if record
            .idempotency_key
            .as_deref()
            .is_some_and(|key| key.starts_with(SCENE_FAMILY.as_bytes()))
        {
            found = Some(record);
            break;
        }
        next = record.parent;
    }
    Ok(match decode_document_record(medium, found, limits)? {
        DocumentHead::Document(document) | DocumentHead::Migrated(document) => document,
        DocumentHead::Unfounded(document) => document,
    })
}

/// How the chain's newest scene-family revision carried the
/// authored document — the FA-24 no-op condition's input: a `/2`
/// head already stores the decoded document's exact bytes (an
/// identical re-save appends nothing), while a v1 head or an
/// unfounded chain does not (the first save is the required
/// upgrade / first durable scene event — a REAL revision, never
/// suppressed).
#[derive(Debug, Clone, PartialEq)]
pub(super) enum DocumentHead {
    /// The newest scene revision's content is a `/2` document: the
    /// head stores this value's encoding.
    Document(SceneDocument),
    /// The newest scene revision's content is a v1 object; the
    /// document is its in-memory migration — the head does NOT
    /// store the document's bytes.
    Migrated(SceneDocument),
    /// No scene-family revision exists (the first terminal
    /// scaffold's shape); the document is the recovery default —
    /// nothing is stored.
    Unfounded(SceneDocument),
}

/// Decode the scene selected by SQLite's mandatory verified cold walk.
pub(super) fn decode_document_record(
    medium: &mut impl CanonicalMedium,
    record: Option<RevisionRecord>,
    limits: &DocumentDecodeLimits,
) -> Result<DocumentHead, String> {
    if let Some(record) = record {
        let [hash] = record.content_refs.as_slice() else {
            return Err("authored scene revision must reference one object".to_owned());
        };
        let bytes = medium
            .read_object(hash)
            .map_err(|error| error.to_string())?;
        let (document, form) = decode_family_head(&bytes, limits)
            .map_err(|error| format!("read authored scene: {error}"))?;
        return Ok(match form {
            FamilyHeadForm::Document => DocumentHead::Document(document),
            FamilyHeadForm::MigratedObject => DocumentHead::Migrated(document),
        });
    }
    // Projects created by the first terminal scaffold have only a runtime snapshot.
    SceneDocument::from_v1_object(&SceneObject::default())
        .map(DocumentHead::Unfounded)
        .map_err(|error| format!("read authored scene: {error}"))
}

/// Which wire form a family head's content carried (R2-D0 §5.6: one
/// walk, each revision decoded by ITS OWN domain tag — two formats,
/// two decoders, never a guess across versions): peeks the content
/// object's leading length-prefixed domain tag and hands the bytes
/// to the decoder that owns it — the `/2` document decoder, or the
/// v1 object decoder followed by the explicit migration. Any other
/// tag under the scene family refuses typed naming this walk's
/// newest supported form (the `/1` form is dispatched before the
/// refusal can fire); a family record is never skipped to reach an
/// older one — the head's refusal IS the walk's refusal (§5.2).
/// The returned form serves the service's FA-24 no-op condition (a
/// `/2` head stores the decoded value's bytes; a v1 head does not).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FamilyHeadForm {
    /// The content is a `/2` document.
    Document,
    /// The content is a v1 object (the document is its migration).
    MigratedObject,
}

pub(super) fn decode_family_head(
    bytes: &[u8],
    limits: &DocumentDecodeLimits,
) -> Result<(SceneDocument, FamilyHeadForm), SaveError> {
    let mut peek = Decoder::new(bytes);
    let observed = peek.read_str(engine_core::wire::MAX_TAG_LEN, "domain-tag")?;
    match observed {
        SCENE_DOCUMENT_DOMAIN => Ok((
            SceneDocument::decode(bytes, limits)?,
            FamilyHeadForm::Document,
        )),
        SCENE_DOMAIN => Ok((
            SceneDocument::from_v1_object(&SceneObject::decode(bytes)?)?,
            FamilyHeadForm::MigratedObject,
        )),
        observed => Err(SaveError::Domain {
            expected: SCENE_DOCUMENT_DOMAIN,
            observed: observed.to_owned(),
        }),
    }
}

// ---------------------------------------- the FA-07 session-anchored
// latest-scene lookup (plan §3, the audited 1/17/257 sequence's
// remainder; remediated per the first review's REQUEST-CHANGES):
// the ten-priority ruling moved the latest-document selection onto
// the mandatory verified cold walk and recorded what remained —
// "the cold integrity walk still depends on chain length". This
// lookup serves the audit's isolated measurement ("document lookup,
// isolated from runtime and undo recovery") at a FLAT number of
// record reads, anchored to the ONE proof the system already
// mandates: the open's own verified walk.
//
// **Why the anchor is the session's walk, never a disk row (the
// review's BLOCKER, closed structurally):** a persisted "latest
// scene" row is an unverified auxiliary row by nature — its claims
// (the named record is ON the chain, and is the NEWEST scene
// revision under the head) have no O(1) re-verification, so a
// forged row naming a prior revision or an orphan serves stale
// bytes as latest (the review demonstrated exactly that at this
// lane's pre-remediation head). The sound flat path instead holds
// the facts the open's mandatory walk ITSELF established — the
// walk's own order, head to founding, selecting the newest family
// record and validating the whole chain including the authority
// row — and carries them forward under two invariants the store
// already enforces: the single-writer append contract (the journal
// lock the crossing holds while the service is open; `meta.head`
// moves only inside committed append transactions) and the
// head-equality check every lookup re-runs against the disk (any
// drift — a foreign or uncertain append, a head-row rewrite —
// degrades to the walked fallback, which refuses exactly as the
// verified opens do). The lookup never trusts anything a disk
// writer could forge in isolation: it re-reads and hash-verifies
// the head record, the named scene record, and the content object
// against the session's walk-proven facts, and compares the
// authority row against the copy the walked open validated.
//
// **What the flat path refuses (the review's HIGH, closed):** every
// corruption present at open — the mandatory walk refused it before
// the service could exist; and every corruption it can observe
// mid-session — a missing head row (the lookup degrades to the
// walk, which refuses the store exactly as the verified opens do),
// a corrupt head record or named record (the hash-verified re-read
// fails, degrading to the walk), a tampered authority row (the
// comparison fails, degrading to the walk), a corrupt content
// object or malformed document (the decode propagates — the walked
// fallback refuses the same bytes identically). The disclosed
// residual, precisely: a mid-session corruption of records the flat
// path does not re-read (rows below an unchanged head, written by a
// process that bypasses both the journal lock and SQLite's own
// write serialization) is not observed by THAT lookup — it can
// never yield wrong served bytes (the served record and its content
// are hash-verified against the walk-proven facts, and an unchanged
// head means no newer scene record can legally exist), and the next
// walked boundary refuses the corrupt store. (Review LOW truth-up:
// for an APPEND to the unchanged trusted head that boundary is the
// append's own O(1) cursor validation + the parent record's hash
// (chain_walk.rs) — deep-row corruption is refused at the NEXT
// OPEN/fallback/close, not by that append; the append never
// validates rows it does not touch.) Correctness outranks speed:
// the flat path serves only what the session's own mandatory walk
// proved.
//
// **The unfounded form (the review's MEDIUM, closed by removal —
// and the lesson applied to the anchor itself):** the first
// implementation's absence probe read the denormalized `idem`
// column, not canonical record bytes (the engine's own
// RecordIdemSuppressed corpus shows the column can diverge), and
// its replacement-by-facts would have served the `None` claim
// flat. An absence claim has no bounded sound re-verification at
// all — so the probe is deleted AND the unfounded form never
// serves flat: it always takes the walked fallback, which
// establishes the unfounded document exactly as the pre-locator
// lookup did (correctness outranks speed; the legacy runtime-only
// root keeps the base cost, never an unsound shortcut).
//
// **The bounded history walk (the undo recovery below) NEVER
// consults these facts.** A locator cannot authorize an unverified
// revision: every revision the undo walk recovers is read,
// hash-verified and decoded by that walk itself, under its own
// budgets — the recovery's independence is structural (no code
// path joins the two), not merely conventional.

/// The session's walk-proven latest-scene facts — established by
/// the open's mandatory verified walk (the selection it already
/// performs) and re-established by every accepted append from the
/// append's own receipt. `scene: None` is the walk-proven absence
/// (the runtime-only legacy root).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct LatestSceneFacts {
    /// The chain head the proving walk verified (or the append
    /// accepted). Equality with the store's observed head row is
    /// the facts' entire validity condition — the single-writer
    /// append contract moves `meta.head` only inside committed
    /// transactions, so equality means the chain is exactly the one
    /// the walk verified.
    pub(super) proven_head: Hash,
    /// The newest scene-family revision under that head and its
    /// single content object — `None` when the walk proved no scene
    /// revision exists under the head.
    pub(super) scene: Option<(Hash, Hash)>,
}

/// Which path served one latest-document lookup — the K-slope
/// batteries' measured report (production drops it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LatestLookupPath {
    /// The session's walk-proven facts served the lookup under a
    /// matching observed head (flat reads: the head record, the
    /// named record, and the content object — hash-verified).
    Anchored,
    /// The compatible fallback — the mandatory verified walk (the
    /// facts are missing or stale, or any re-verification failed;
    /// the legacy cost, correct for every chain ever written).
    Walk,
}

/// One latest-document lookup's measured outcome: the serving path
/// and the record reads the medium's own deterministic counters
/// attribute to the lookup (the walk's cold-walk records plus the
/// handle's direct reads — counted, never asserted).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct LatestLookupReport {
    pub(super) path: LatestLookupPath,
    pub(super) record_reads: u64,
}

/// The latest-document lookup (the audit's isolated measurement):
/// serves the newest scene-family document at the store's head
/// through the session's walk-proven facts when they hold, through
/// the mandatory verified walk otherwise. `authority` is the
/// authority-row copy the proving walk validated — a later read
/// that differs (a post-walk tamper) degrades to the walk.
pub(super) fn load_latest_document(
    store: &Path,
    facts: &LatestSceneFacts,
    authority: &[u8],
    limits: &DocumentDecodeLimits,
) -> Result<(SceneDocument, LatestLookupReport), String> {
    let mut medium = SqliteMedium::open_read_only_unwalked(store)
        .map_err(|error| format!("open the store at rest: {error}"))?;
    // The head row is read WITHOUT trust: its only sound use here is
    // the equality check against the head the session's walk proved.
    // A missing row is the at-rest open's own typed error
    // (read_meta_head has no no-rows-as-None arm — an
    // outcome-equivalent refusal to the walk's, by the at-rest
    // mechanism rather than by degrading to it); a corrupt row is
    // likewise the at-rest typed error.
    let observed = medium
        .observed_head_unverified()
        .map_err(|error| format!("read the observed head: {error}"))?;
    let anchored = observed == Some(facts.proven_head)
        && medium
            .authority_row_bytes()
            .map_err(|error| format!("read the authority row: {error}"))?
            .as_deref()
            .is_some_and(|row| row == authority);
    if anchored && let Some((scene_record, scene_content)) = facts.scene {
        // The unfounded form (facts.scene == None) NEVER serves
        // flat: an absence claim has no bounded re-verification
        // (reading every record's canonical bytes is the only sound
        // proof, and the denormalized key column is not truth — the
        // engine's own RecordIdemSuppressed corpus), so it always
        // takes the walked fallback below, which establishes the
        // unfounded document exactly as the pre-locator lookup did.
        // Re-verify the durable bytes the lookup consumes: the head
        // record (hash-verified — a corrupt head degrades to the
        // walk), then the named scene record — its bytes hash-check
        // at its identity, its key carries the family, and its
        // single content reference matches the walk-proven
        // commitment. Any failure degrades to the walk, never a
        // guessed serve.
        let head_record_ok =
            facts.proven_head == scene_record || medium.read_record(&facts.proven_head).is_ok();
        let verified = head_record_ok
            && medium.read_record(&scene_record).is_ok_and(|record| {
                record
                    .idempotency_key
                    .as_deref()
                    .is_some_and(|key| key.starts_with(SCENE_FAMILY.as_bytes()))
                    && record.content_refs.as_slice() == [scene_content]
            });
        if verified {
            // The answer bytes: read and hash-verify the content
            // object, then decode through the family's own domain
            // dispatch (v2 document or v1 migration). A failure here
            // propagates — the walked fallback refuses the same
            // bytes identically, so the flat path never softens a
            // real corruption.
            let bytes = medium
                .read_object(&scene_content)
                .map_err(|error| format!("read the scene content: {error}"))?;
            let (document, _form) = decode_family_head(&bytes, limits)
                .map_err(|error| format!("read authored scene: {error}"))?;
            return Ok((
                document,
                LatestLookupReport {
                    path: LatestLookupPath::Anchored,
                    record_reads: medium.walk_stats().direct_record_reads,
                },
            ));
        }
        // The facts failed re-verification — the walk is the
        // authority.
    }
    // The compatible fallback: the mandatory verified walk, exactly
    // the lookup's pre-locator shape (the selection riding the cold
    // walk — the ten-priority ruling's own form, refusing everything
    // the verified opens refuse).
    let (mut walked, record) =
        SqliteMedium::open_read_only_with_latest(store, SCENE_FAMILY.as_bytes())
            .map_err(|error| format!("open the verified store: {error}"))?;
    let head = decode_document_record(&mut walked, record, limits)?;
    let document = match head {
        DocumentHead::Document(document)
        | DocumentHead::Migrated(document)
        | DocumentHead::Unfounded(document) => document,
    };
    let stats = walked.walk_stats();
    Ok((
        document,
        LatestLookupReport {
            path: LatestLookupPath::Walk,
            record_reads: stats.cold_walk_records + stats.direct_record_reads,
        },
    ))
}

// ------------------------------------------------- the bounded history
// walk core (relocated from the presentation-gated journal module —
// one canonical form, D0 §2.2's law): the undo recovery and the
// referenced-asset inventory consume the SAME walk, so the budgets
// and the loop live here, in a module both compositions compile.
// The presentation module's cross-check test pins the relation to
// its op-stack depth cap (one canonical constant each side of the
// feature gate).

/// The bounded history walk's CONTENT budget: the number of
/// NON-EMPTY scene revisions the window retains — the presentation
/// op-stack's depth cap plus one (the `+1` pairs the deepest
/// retained revision with the state before it, so the oldest
/// retained undo step spans two states that really existed). The
/// relation to [`super::ops::OP_HISTORY_DEPTH`] is pinned by the
/// journal module's cross-check test (the presentation build where
/// both names are visible).
pub(in crate::app) const MAX_HISTORY_WALK_CONTENTS: usize = 129;

/// The bounded history walk's TOTAL record budget. The content
/// budget alone bounds scene revisions, not the non-scene records
/// between them (snapshots, checkpoints, future families): a long
/// unrelated tail would otherwise make an open walk to the chain's
/// end. Four records per retained scene revision covers the
/// ordinary snapshot/checkpoint interleaving while keeping the walk
/// bounded by a constant, never by campaign age. Exhausting the
/// budget keeps the readable scene prefix found so far and stops —
/// the same honest-partial-history posture as an unreadable record.
pub(in crate::app) const MAX_HISTORY_WALK_RECORDS: usize = MAX_HISTORY_WALK_CONTENTS * 4;

/// Why the bounded history walk stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::app) enum WalkStop {
    /// The chain ended: every reachable record was read (an
    /// unfounded chain or one whose scene records simply ran out).
    ChainEnded,
    /// The retained-undo window is FULL (the content budget's worth
    /// of non-empty scene revisions) — the normal full-window stop;
    /// the journal owns everything deeper.
    Window,
    /// The total record budget was consumed before the window
    /// filled or the chain ended — unrelated history crowding the
    /// scene records (the FA-07 shape).
    Budget,
    /// A record failed to read, a family record failed to decode,
    /// or a family record did not reference exactly one content
    /// object — the readable prefix is what the walk holds (the
    /// honest bound; the reason names the first failure).
    Unreadable(String),
}

/// The bounded head→parent walk's result: the decoded scene-family
/// revisions (NEWEST-first — the walk order) and why it stopped.
pub(in crate::app) struct SceneWindow {
    /// The decoded scene-family revisions, newest-first, each
    /// decoded by its own domain tag (v1 object or `/2` document —
    /// the migration included). A valid EMPTY document is a
    /// revision boundary (it carries no translation to diff and no
    /// references to union) and does not count against the content
    /// budget — the journal walk's own recorded semantics.
    pub(in crate::app) documents: Vec<SceneDocument>,
    /// Why the walk stopped.
    pub(in crate::app) stop: WalkStop,
    /// The chain head the walk started from (the inventory's
    /// binding identity — `None` for an unfounded chain).
    pub(in crate::app) chain_head: Option<Hash>,
}

/// The ONE bounded history walk (the relocated journal core): reads
/// the chain head→parent under the scene family, decoding each
/// revision through [`decode_family_head`] under the production
/// decode limits, retaining at most [`MAX_HISTORY_WALK_CONTENTS`]
/// non-empty scene revisions while reading at most
/// [`MAX_HISTORY_WALK_RECORDS`] records in total. A record that
/// fails to read or decode ENDS the walk — the readable prefix is
/// the recoverable history (the journal's own honest bound, held
/// unchanged).
pub(in crate::app) fn walk_scene_window(medium: &mut impl CanonicalMedium) -> SceneWindow {
    let mut documents = Vec::new();
    let mut contents = 0usize;
    let mut walked_records = 0usize;
    let chain_head = match medium.head() {
        Ok(head) => head,
        Err(error) => {
            return SceneWindow {
                documents,
                stop: WalkStop::Unreadable(error.to_string()),
                chain_head: None,
            };
        }
    };
    let mut next = chain_head;
    while let Some(id) = next {
        if walked_records >= MAX_HISTORY_WALK_RECORDS {
            return SceneWindow {
                documents,
                stop: WalkStop::Budget,
                chain_head,
            };
        }
        walked_records += 1;
        // The honest bound: a record that fails to read, decode, or
        // match the scene shape ends the walk — the readable prefix
        // is the recoverable history, and the stop reason names the
        // first failure (the inventory's refusal teeth).
        let Ok(record) = medium.read_record(&id) else {
            return SceneWindow {
                documents,
                stop: WalkStop::Unreadable(format!("read the record {id}")),
                chain_head,
            };
        };
        if record
            .idempotency_key
            .as_deref()
            .is_some_and(|key| key.starts_with(SCENE_FAMILY.as_bytes()))
        {
            let [hash] = record.content_refs.as_slice() else {
                return SceneWindow {
                    documents,
                    stop: WalkStop::Unreadable(
                        "an authored scene revision must reference one object".to_owned(),
                    ),
                    chain_head,
                };
            };
            let Ok(bytes) = medium.read_object(hash) else {
                return SceneWindow {
                    documents,
                    stop: WalkStop::Unreadable(format!("read the scene content {hash}")),
                    chain_head,
                };
            };
            // One walk, each revision decoded by its own domain tag:
            // v1 object, or the v2 document (which includes the
            // explicit v1→v2 migration). A malformed/future family
            // record ends the recoverable prefix exactly as before.
            // The head-form half of the return is the service's
            // FA-24 concern; the history walk needs only the
            // document.
            let Ok((document, _form)) = decode_family_head(&bytes, &DOCUMENT_DECODE_LIMITS) else {
                return SceneWindow {
                    documents,
                    stop: WalkStop::Unreadable(format!("decode the authored scene {hash}")),
                    chain_head,
                };
            };
            documents.push(document);
            if documents
                .last()
                .is_some_and(|document| !document.objects().is_empty())
            {
                contents += 1;
                if contents == MAX_HISTORY_WALK_CONTENTS {
                    return SceneWindow {
                        documents,
                        stop: WalkStop::Window,
                        chain_head,
                    };
                }
            }
        }
        next = record.parent;
    }
    SceneWindow {
        documents,
        stop: WalkStop::ChainEnded,
        chain_head,
    }
}

/// The recoverable-scope selector for a referenced-asset inventory
/// (the ratified scene/backup contract): which revisions' derived
/// asset tables the inventory unioned. The RATIFIED Option B scope
/// is the retained-undo window; a head-only scope has no consumer
/// (the review's note) and earns its variant back only when one
/// exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetInventoryScope {
    /// The head plus the bounded retained-undo window — the
    /// revisions an undo-after-reopen could still reach (RATIFIED
    /// Option B: a retained undo revision CAN reach art beyond the
    /// head, so the recoverable scope is the window, and
    /// `revisions_walked` reports how many scene revisions the walk
    /// actually covered).
    HeadAndRetainedUndo { revisions_walked: u64 },
}

/// The canonical enumeration of referenced asset identities for the
/// agreed recoverable scope (the scene/backup contract the backup
/// lane consumes): the deduplicated union of every walked scene
/// revision's derived asset table, in the table's own canonical
/// (identity, pipeline) order, bound to the chain head the walk
/// started from — the backup's completeness oracle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferencedAssetInventory {
    /// The referenced assets, ascending by (identity, pipeline),
    /// deduplicated — [`SceneDocument::asset_table`]'s own order
    /// and total order, unioned across the window.
    pub references: Vec<AssetRef>,
    /// Which revisions the union covers.
    pub scope: AssetInventoryScope,
    /// The chain head the inventory is bound to (the revision
    /// identity a backup must match to trust this inventory;
    /// `None` for an unfounded chain).
    pub head: Option<Hash>,
}

/// The referenced-asset inventory for a CLOSED project root —
/// read-only over the journal (the undo recovery walk's own
/// discipline: no lock, no write, the medium opened read-only).
/// Failures are typed refusals, never an empty-but-authoritative
/// inventory: an unreadable authored head or a record budget
/// consumed before any scene revision refuses, so a backup can
/// never mistake an incomplete window for a complete one.
pub fn referenced_assets_root(root: &Path) -> Result<ReferencedAssetInventory, String> {
    let mut medium = SqliteMedium::open_read_only(root.join("store.db"))
        .map_err(|error| format!("read project {}: {error}", root.display()))?;
    inventory_from_window(walk_scene_window(&mut medium))
}

/// The same inventory bound to a CAPTURED database's chain head —
/// the backup lane's captured-set verification entry: the captured
/// store's own head, the same bounded walk, the same refusal
/// discipline.
pub fn referenced_assets_in_captured_db(db: &Path) -> Result<ReferencedAssetInventory, String> {
    let mut medium = SqliteMedium::open_read_only(db)
        .map_err(|error| format!("read the captured database {}: {error}", db.display()))?;
    inventory_from_window(walk_scene_window(&mut medium))
}

/// The inventory over one walked window: the union of every walked
/// revision's per-object references, sorted and deduplicated under
/// the derived table's own total order. The empty-window policy is
/// the contract's teeth: a chain that simply has no scene revisions
/// yields the honest empty inventory, while a window that never
/// reached the authored head (budget) or could not read it
/// (unreadable) refuses — never an empty inventory a backup would
/// mistake for "no art needed".
fn inventory_from_window(window: SceneWindow) -> Result<ReferencedAssetInventory, String> {
    if window.documents.is_empty() {
        return match window.stop {
            WalkStop::ChainEnded => Ok(ReferencedAssetInventory {
                references: Vec::new(),
                scope: AssetInventoryScope::HeadAndRetainedUndo {
                    revisions_walked: 0,
                },
                head: window.chain_head,
            }),
            WalkStop::Window => unreachable!("a full window holds at least one revision"),
            WalkStop::Budget => Err(
                "the referenced-asset window's record budget was consumed before any \
                 scene revision (unrelated history atop the authored head)"
                    .to_owned(),
            ),
            WalkStop::Unreadable(reason) => Err(format!("read the authored scene head: {reason}")),
        };
    }
    // The union: every walked revision's per-object references AND
    // the held definitions' reference sets (the ladder's step 1: a
    // definition's art is referenced art — the conservative union
    // an undo window can always reach, exactly the derived table's
    // own extension) — the same flat extension the derived table
    // computes, sorted and deduplicated under its own (identity,
    // pipeline) total order (asset_table's order, one canonical
    // form).
    let mut references: Vec<AssetRef> = window
        .documents
        .iter()
        .flat_map(|document| {
            document
                .objects()
                .iter()
                .flat_map(|object| object.assets.iter().copied())
                .chain(
                    document
                        .definitions()
                        .iter()
                        .flat_map(|definition| definition.assets.iter().copied()),
                )
        })
        .collect();
    references.sort_unstable_by_key(|reference| (reference.hash, reference.kind.discriminant()));
    references.dedup();
    Ok(ReferencedAssetInventory {
        references,
        scope: AssetInventoryScope::HeadAndRetainedUndo {
            revisions_walked: window.documents.len() as u64,
        },
        head: window.chain_head,
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::SceneObject;
    use engine_core::Encoder;
    use engine_persist::CanonicalMedium;
    use engine_persist::{RevisionRecord, StoredObject};

    use super::super::ProjectRuntime;
    use super::super::service::ProjectService;
    use super::super::{AssetKind, AssetRef};

    /// The monotonic per-process scratch counter — the batteries'
    /// own nonce discipline (parallel threads can draw the same
    /// nanosecond on coarse clocks; the counter + pid cannot
    /// collide).
    static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

    fn scratch_root() -> PathBuf {
        let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "postrust-scene-inventory-{}-{seq}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        root
    }

    /// Hand-constructs admitted asset bytes (the assets battery's
    /// own `admitted_bytes` shape — a well-formed leading domain
    /// tag plus a marker payload).
    fn admitted_bytes(marker: &[u8], payload_len: usize) -> Vec<u8> {
        let mut payload = Vec::with_capacity(payload_len);
        while payload.len() < payload_len {
            payload.extend_from_slice(marker);
        }
        payload.truncate(payload_len);
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/admitted-mesh/1");
        encoder.write_bytes(&payload);
        encoder.into_bytes()
    }

    /// Registers and attaches one asset to the project's single
    /// object (the reference-recording path the inventory unions).
    fn attach_fresh(project: &mut ProjectService, marker: &[u8]) -> AssetRef {
        let registered = project
            .register_asset(AssetKind::StaticMesh, admitted_bytes(marker, 256))
            .unwrap();
        project
            .attach_asset(project.object().id, registered.reference)
            .unwrap();
        registered.reference
    }

    /// Appends records from an unrelated family directly to a closed
    /// project's chain (the journal battery's own helper shape).
    fn append_unrelated_records(dir: &Path, count: usize) {
        let mut medium = engine_persist::SqliteMedium::open_existing(dir.join("store.db")).unwrap();
        let mut head = medium
            .head()
            .unwrap()
            .expect("a created project has a head");
        for step in 0..count {
            let epoch = medium.read_record(&head).unwrap().epoch;
            let record = engine_persist::RevisionRecord::regular(head, epoch, 20_000 + step as u64)
                .with_idempotency_key(format!("postrust/test-inventory-noise/{step}").into_bytes());
            head = match medium.append(&record, &[], Some(head)).unwrap() {
                engine_persist::AppendOutcome::Accepted { id, .. } => id,
                other => panic!("the unrelated append must be accepted: {other:?}"),
            };
        }
    }

    /// WITNESS (the scene/backup contract, RATIFIED Option B): the
    /// inventory unions every walked revision's derived table — the
    /// head's references AND the references only a retained undo
    /// revision still holds (an asset removed from the head stays in
    /// the recoverable scope: an undo-after-reopen can still reach
    /// it, so a backup that omitted it would strand that undo). The
    /// union is canonical (identity, pipeline) order, deduplicated,
    /// and bound to the chain head the walk started from.
    #[test]
    fn the_inventory_unions_the_retained_window_in_canonical_order() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let shared = attach_fresh(&mut project, b"inventory-shared");
        let removed = attach_fresh(&mut project, b"inventory-removed");
        let head_only = attach_fresh(&mut project, b"inventory-head-only");
        // Remove `removed` from the head through the raw value seam
        // (a value edit: the same object with a smaller reference
        // set) — the reference survives only in the retained
        // revisions below the head.
        let mut object = project.object().clone();
        object
            .assets
            .retain(|recorded| recorded.hash != removed.hash);
        let edited = project.document().with_object(object).unwrap();
        let saved = project.save_document(&edited).unwrap();
        assert!(saved.changed);
        project.close().unwrap();

        let inventory = super::referenced_assets_root(&dir).unwrap();
        let mut expected = vec![shared, removed, head_only];
        expected.sort_by_key(|reference| reference.hash);
        assert_eq!(inventory.references, expected);
        assert_eq!(
            inventory.scope,
            super::AssetInventoryScope::HeadAndRetainedUndo {
                // The born document plus the three attaches plus the
                // removal revision (the head included).
                revisions_walked: 5,
            }
        );
        // Bound to the chain head: a further edit makes this
        // inventory stale (the head identity moves).
        let mut medium =
            engine_persist::SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let head = medium.head().unwrap();
        drop(medium);
        assert_eq!(inventory.head, head);
        let mut project = ProjectService::open(&dir).unwrap();
        attach_fresh(&mut project, b"inventory-after");
        project.close().unwrap();
        let moved_on = super::referenced_assets_root(&dir).unwrap();
        assert_ne!(moved_on.head, head, "the new inventory binds the new head");
        assert!(moved_on.references.len() > expected.len());
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the refusal teeth): an unreadable authored head
    /// refuses — never an empty-but-authoritative inventory a
    /// backup would mistake for "no art needed". The fixture is the
    /// FA-05 corpus's own shape: a synthetic future-domain family
    /// record at the head (the project itself would refuse to open).
    #[test]
    fn the_inventory_refuses_an_unreadable_head() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        attach_fresh(&mut project, b"inventory-unreadable");
        project.close().unwrap();
        let mut medium = engine_persist::SqliteMedium::open_existing(dir.join("store.db")).unwrap();
        let parent = medium.head().unwrap().unwrap();
        let parent_epoch = medium.read_record(&parent).unwrap().epoch;
        let mut garbage = Encoder::new();
        garbage.write_str("postrust/editor-scene/9");
        garbage.write_u64(0);
        let content = StoredObject::new(garbage.into_bytes()).unwrap();
        let mut key = b"postrust/editor-scene/9".to_vec();
        key.push(0);
        key.extend_from_slice(parent.as_bytes());
        key.extend_from_slice(content.hash().as_bytes());
        let record = RevisionRecord::try_regular(parent, parent_epoch, 11)
            .unwrap()
            .with_content_refs(vec![content.hash()])
            .with_idempotency_key(key);
        use engine_persist::AppendOutcome as Outcome;
        match medium.append(&record, &[content], Some(parent)).unwrap() {
            Outcome::Accepted { .. } => {}
            other => panic!("the synthetic family record must install: {other:?}"),
        }
        drop(medium);
        let refusal = super::referenced_assets_root(&dir).unwrap_err();
        assert!(
            refusal.contains("read the authored scene head"),
            "the refusal names the unreadable head: {refusal}"
        );
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the refusal teeth, the FA-07 shape): a record budget
    /// consumed before any scene revision refuses — the inventory
    /// never reports an empty window over an authored head it could
    /// not reach.
    #[test]
    fn the_inventory_refuses_a_budget_exhausted_window() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        attach_fresh(&mut project, b"inventory-budget");
        project.close().unwrap();
        append_unrelated_records(&dir, super::MAX_HISTORY_WALK_RECORDS);
        let refusal = super::referenced_assets_root(&dir).unwrap_err();
        assert!(
            refusal.contains("record budget was consumed before any scene revision"),
            "the refusal names the exhausted window: {refusal}"
        );
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the honest empty): a founded campaign with NO
    /// scene-family revision (the first terminal scaffold's shape)
    /// yields the honest EMPTY inventory — head bound, zero
    /// revisions walked, no references — never a refusal and never a
    /// guessed default document's table.
    #[test]
    fn the_inventory_of_a_sceneless_chain_is_empty_and_honest() {
        let root = scratch_root();
        let dir = root.join("project");
        ProjectRuntime::create(&dir).unwrap().close().unwrap();
        let mut medium =
            engine_persist::SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let head = medium.head().unwrap();
        drop(medium);
        let inventory = super::referenced_assets_root(&dir).unwrap();
        assert_eq!(inventory.head, head);
        assert!(inventory.references.is_empty());
        assert_eq!(
            inventory.scope,
            super::AssetInventoryScope::HeadAndRetainedUndo {
                revisions_walked: 0,
            }
        );
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the captured-db entry): the captured-database
    /// variant binds to the CAPTURED set's own chain head and
    /// produces the same inventory the project root does — the
    /// backup lane's captured-set verification consumes exactly this
    /// shape (a closed, checkpointed store.db copied aside).
    #[test]
    fn the_captured_db_variant_binds_to_the_captured_head() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let first = attach_fresh(&mut project, b"inventory-captured-a");
        let second = attach_fresh(&mut project, b"inventory-captured-b");
        project.close().unwrap();

        let from_root = super::referenced_assets_root(&dir).unwrap();
        let captured = root.join("captured.db");
        fs::copy(dir.join("store.db"), &captured).unwrap();
        let from_captured = super::referenced_assets_in_captured_db(&captured).unwrap();
        assert_eq!(from_captured, from_root);
        let mut expected = vec![first, second];
        expected.sort_by_key(|reference| reference.hash);
        assert_eq!(from_captured.references, expected);
        assert_eq!(from_captured.head, from_root.head);
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the definitions half of the scene/backup contract,
    /// the ladder's step 1): the inventory unions the held
    /// definitions' reference sets beside the objects' own — a
    /// definition's art is referenced art whether or not an
    /// instance currently names it (the conservative union: a
    /// backup that omitted it would strand the undo that re-mounts
    /// the instances), the shared identity appears ONCE (the
    /// deduped union — the joint-acceptance shape one level up),
    /// and an instance's mounting adds nothing the definition has
    /// not already named.
    #[test]
    fn the_inventory_counts_definition_art() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let shared = attach_fresh(&mut project, b"definition-shared");
        let distinct = attach_fresh(&mut project, b"definition-distinct");
        // A definition holding both references (canonically
        // ordered — the reference-section pair law), mounted on no
        // object: its art still counts (the conservative union).
        let mut kit = vec![shared, distinct];
        kit.sort_by_key(|reference| reference.hash);
        let definition = project.create_definition("Kit".to_owned(), kit).unwrap();
        project.close().unwrap();

        let inventory = super::referenced_assets_root(&dir).unwrap();
        let mut expected = vec![shared, distinct];
        expected.sort_by_key(|reference| reference.hash);
        assert_eq!(
            inventory.references, expected,
            "a held definition's art counts whether or not an instance names it"
        );

        // Mounting the definition's instances adds NOTHING the
        // definition has not already named (the deduped union).
        let mut project = ProjectService::open(&dir).unwrap();
        project.set_object_definition(1, Some(definition)).unwrap();
        let second = project
            .create_object("Pallet".to_owned(), [1.0, 0.0, 0.0])
            .unwrap();
        project
            .set_object_definition(second, Some(definition))
            .unwrap();
        project.close().unwrap();
        let mounted = super::referenced_assets_root(&dir).unwrap();
        assert_eq!(
            mounted.references, expected,
            "instances of the definition add nothing to the union"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn verified_projection_matches_the_parent_walk_with_unrelated_history() {
        for n in [0, 16, 256] {
            let root = scratch_root();
            let dir = root.join("project");
            let service = ProjectService::create(&dir).unwrap();
            let doc = service.document().encode();
            service.close().unwrap();
            append_unrelated_records(&dir, n);
            let (mut medium, record) = engine_persist::SqliteMedium::open_read_only_with_latest(
                dir.join("store.db"),
                super::SCENE_FAMILY.as_bytes(),
            )
            .unwrap();
            // A fresh connection must re-establish authority, even when
            // the newest scene is unchanged. Compare every selected record
            // and verified head with the independent handle above.
            let mut cold = [0; 101];
            for sample in &mut cold {
                let now = std::time::Instant::now();
                let (reader, selected) = engine_persist::SqliteMedium::open_read_only_with_latest(
                    dir.join("store.db"),
                    super::SCENE_FAMILY.as_bytes(),
                )
                .unwrap();
                *sample = now.elapsed().as_nanos();
                assert_eq!(reader.verified_head(), medium.verified_head());
                assert_eq!(selected, record);
                assert_eq!(
                    reader.walk_stats().cold_walk_records,
                    medium.walk_stats().cold_walk_records
                );
            }
            cold.sort_unstable();
            println!(
                "unrelated={n} fresh_open median_ns={} p99_ns={}",
                cold[50], cold[99]
            );
            let mut projected = [0; 101];
            let mut reference = [0; 101];
            for (a, b) in projected.iter_mut().zip(&mut reference) {
                let now = std::time::Instant::now();
                let super::DocumentHead::Document(loaded) = super::decode_document_record(
                    &mut medium,
                    record.clone(),
                    &super::DOCUMENT_DECODE_LIMITS,
                )
                .unwrap() else {
                    panic!()
                };
                *a = now.elapsed().as_nanos();
                let now = std::time::Instant::now();
                let walked =
                    super::load_document(&mut medium, &super::DOCUMENT_DECODE_LIMITS).unwrap();
                *b = now.elapsed().as_nanos();
                assert_eq!(loaded.encode(), doc);
                assert_eq!(loaded.encode(), walked.encode());
            }
            projected.sort_unstable();
            reference.sort_unstable();
            println!(
                "unrelated={n} cold_validation_records={} projected median_ns={} p99_ns={} parent_walk median_ns={} p99_ns={}",
                medium.walk_stats().cold_walk_records,
                projected[50],
                projected[99],
                reference[50],
                reference[99]
            );
            drop(medium);

            // Two identical closed databases. Reopen the reference on
            // every edit and compare the complete durable revision IDs.
            let db = dir.join("store.db");
            let twin = root.join("reference.db");
            engine_persist::SqliteMedium::open_existing(&db)
                .unwrap()
                .checkpoint_truncate()
                .unwrap();
            fs::copy(&db, &twin).unwrap();
            let mut project = ProjectService::open(&dir).unwrap();
            let mut retained = [0; 101];
            let mut reopened = [0; 101];
            for (i, (a, b)) in retained.iter_mut().zip(&mut reopened).enumerate() {
                let mut object = project.object().clone();
                object.translation = [i as f32 + 1.0, 0.0, 0.0];
                let next = project.document().with_object(object).unwrap();
                let now = std::time::Instant::now();
                let receipt = project.save_document(&next).unwrap();
                *a = now.elapsed().as_nanos();
                let now = std::time::Instant::now();
                let mut slow = engine_persist::SqliteMedium::open_existing(&twin).unwrap();
                let expected =
                    super::save_document(&mut slow, &next, project.clock_tick()).unwrap();
                drop(slow);
                *b = now.elapsed().as_nanos();
                assert!(matches!(
                    expected,
                    engine_persist::AppendOutcome::Accepted { .. }
                ));
                assert_eq!(receipt.durability, Some(expected));
                assert_eq!(project.document().encode(), next.encode());
            }
            assert_eq!(
                project.load_document().unwrap().encode(),
                project.document().encode()
            );
            project.close().unwrap();
            retained.sort_unstable();
            reopened.sort_unstable();
            println!(
                "unrelated={n} retained median_ns={} p99_ns={} reopen median_ns={} p99_ns={}",
                retained[50], retained[99], reopened[50], reopened[99]
            );
            fs::remove_dir_all(root).unwrap();
        }
    }

    // ═══════════════ the P0-EDITOR-2 PHASE-2 battery (the staged
    // TRS: the composition core's laws + the MEASURED tolerance
    // proposals and compose costs — PROPOSED for ratification,
    // never enforced here) ═══════════════

    /// A chain fixture: `id_offset`'s objects, each parenting to
    /// the previous (the root first), with the given triples.
    fn trs_chain(triples: &[([f32; 3], [f32; 3], [f32; 3])]) -> Vec<SceneObject> {
        triples
            .iter()
            .enumerate()
            .map(|(index, (translation, rotation, scale))| SceneObject {
                id: 1 + index as u64,
                name: format!("Link {index}"),
                translation: *translation,
                rotation: *rotation,
                scale: *scale,
                parent: if index == 0 { None } else { Some(index as u64) },
                ..SceneObject::default()
            })
            .collect()
    }

    /// The durable-effective closure (no working substitution).
    fn trs_durable(object: &SceneObject) -> ([f32; 3], [f32; 3], [f32; 3]) {
        (object.translation, object.rotation, object.scale)
    }

    /// The analytic inverse of one T·R·S local (the reparent
    /// experiment's own arithmetic — the world-preserving local's
    /// derivation): the linear part (1/s)·Rᵀ per axis, the
    /// translation −(1/s)·Rᵀ·t. The matrix-recompute stage's
    /// candidate shape (STAGED — the production reparent recomputes
    /// the translation alone today; this is the experiment's
    /// arithmetic, never a production path).
    fn trs_inverse(
        translation: &[f32; 3],
        rotation: &[f32; 3],
        scale: &[f32; 3],
    ) -> crate::math::Mat4 {
        let rotation = crate::math::camera_rotation(rotation[1], rotation[0], rotation[2]);
        let mut inverse = crate::math::identity();
        for column in 0..3 {
            for row in 0..3 {
                inverse[column][row] = rotation[row][column] / scale[row];
            }
        }
        for row in 0..3usize {
            let mut back = 0.0;
            for (column, axis) in inverse.iter().zip(translation) {
                back += column[row] * axis;
            }
            inverse[3][row] = -back;
        }
        inverse
    }

    /// The max-abs entry of one column — the factor that brings the
    /// column's entries into [-1, 1], cancelling the units. The
    /// scale-safe arithmetic's own divisor (the experiments'
    /// diagnostic metric core, never a production path).
    fn column_max_abs(column: &[f32; 3]) -> f32 {
        column
            .iter()
            .fold(0.0f32, |worst, value| worst.max(value.abs()))
    }

    /// The SCALE-SAFE column norm: `max_abs·‖column/max_abs‖` with
    /// the squared sum formed on entries in [-1, 1] (the sum lives
    /// in [1, 3], so no intermediate can over- or underflow at any
    /// units — the product with `max_abs` overflows only when the
    /// norm itself genuinely does). The prior form summed the raw
    /// squares first: under a parent scaled (2k, k, k) the products
    /// of two such sums overflow at k = 2⁻³⁴ and underflow at
    /// 2⁴⁰ — the desktop's retained 0/∞ shear failure (both
    /// profiles). Panics on a non-finite entry or an all-zero
    /// (degenerate) column — the experiment's explicit intermediate
    /// checks: a diagnostic must never launder a corrupt or
    /// singular matrix into figures.
    fn scale_safe_norm(column: &[f32; 3]) -> f32 {
        for value in column {
            assert!(
                value.is_finite(),
                "a non-finite entry reached the norm: {column:?}"
            );
        }
        let max_abs = column_max_abs(column);
        assert!(
            max_abs > 0.0,
            "a degenerate all-zero column reached the norm"
        );
        let mut squared_sum = 0.0f32;
        for value in column {
            let scaled = value / max_abs;
            squared_sum += scaled * scaled;
        }
        max_abs * squared_sum.sqrt()
    }

    /// The SCALE-SAFE pair cosine (the shear metric's own form):
    /// both columns divided by their own max-abs first — the dot
    /// lives in [-3, 3], each squared sum in [1, 3], their product
    /// in [1, 9] — no intermediate can over- or underflow at any
    /// units, and the cosine itself is exactly units-INVARIANT (the
    /// units sweep's own law: 0.6 for every k). The prior form
    /// multiplied the two raw squared sums before the square root —
    /// the desktop's retained failure at k = 2⁻³⁴/2⁴⁰. Same
    /// intermediate checks as [`scale_safe_norm`].
    fn scale_safe_cosine(a: &[f32; 3], b: &[f32; 3]) -> f32 {
        for value in a.iter().chain(b) {
            assert!(
                value.is_finite(),
                "a non-finite entry reached the shear metric: {a:?} vs {b:?}"
            );
        }
        let max_a = column_max_abs(a);
        let max_b = column_max_abs(b);
        assert!(
            max_a > 0.0 && max_b > 0.0,
            "a degenerate all-zero column reached the shear metric: {a:?} vs {b:?}"
        );
        let mut dot = 0.0f32;
        let mut na = 0.0f32;
        let mut nb = 0.0f32;
        for (ca, cb) in a.iter().zip(b) {
            let ca = ca / max_a;
            let cb = cb / max_b;
            dot += ca * cb;
            na += ca * ca;
            nb += cb * cb;
        }
        dot / (na * nb).sqrt()
    }

    /// The SCALE-SAFE winding determinant: the determinant of the
    /// max-abs-NORMALIZED linear columns — entries in [-1, 1],
    /// every cofactor product bounded by 2, so the SIGN survives
    /// at units whose raw determinant would underflow to ±0 (a
    /// reflected (−2⁻⁵⁵, 2⁻⁵⁵, 2⁻⁵⁵): the raw −(2⁻⁵⁵)³ rounds to
    /// −0.0 and −0.0 < 0.0 is false — the negative axis was LOST)
    /// or overflow to ±∞ (at 2⁵⁵ the raw sign survives only by
    /// accident). Exactly 0.0 here means the normalized columns
    /// are genuinely singular — the caller's explicit degenerate
    /// check (the singular-parent refusal door is the production
    /// boundary; this is the experiment's own arithmetic).
    fn scale_safe_winding(local: &crate::math::Mat4) -> f32 {
        let mut normalized = [[0.0f32; 3]; 3];
        for column in 0..3 {
            let entries = [local[column][0], local[column][1], local[column][2]];
            for value in entries {
                assert!(
                    value.is_finite(),
                    "a non-finite entry reached the winding rule: {entries:?}"
                );
            }
            let max_abs = column_max_abs(&entries);
            assert!(
                max_abs > 0.0,
                "a degenerate all-zero column reached the winding rule: {entries:?}"
            );
            for row in 0..3 {
                normalized[column][row] = entries[row] / max_abs;
            }
        }
        normalized[0][0]
            * (normalized[1][1] * normalized[2][2] - normalized[2][1] * normalized[1][2])
            - normalized[1][0]
                * (normalized[0][1] * normalized[2][2] - normalized[2][1] * normalized[0][2])
            + normalized[2][0]
                * (normalized[0][1] * normalized[1][2] - normalized[1][1] * normalized[0][2])
    }

    /// The ACTUAL saved-form decomposition (the reparent-experiment
    /// redo's core, replacing the prior experiment's discarded
    /// identity-Euler rebuild): one candidate local matrix L′
    /// decomposed into the STORAGE form — translation (column 3),
    /// SIGNED scales (the column norms, signed by the linear part's
    /// DETERMINANT — the local winding: a reflected local carries
    /// exactly one negative axis [convention: axis 0] with its
    /// rotation column flipped, so the stored rotation stays proper
    /// and the rebuild reproduces the reflection; the prior
    /// experiment's per-column dominant-entry rule is SUPERSEDED —
    /// it mints spurious negatives on proper rotations, which a
    /// quarter-turn parent produces), and the EULER rotation
    /// triple [pitch, yaw, roll] EXTRACTED from the normalized
    /// columns by the house's deterministic pair
    /// ([`engine_core::atan2`] + [`engine_core::hypot`], never host
    /// libm — the extraction is platform-uniform by construction).
    ///
    /// The extraction is R = Ry(yaw)·Rx(pitch)·Rz(roll) read through
    /// its entry image: sin(pitch) = −m[2][1] with the non-negative
    /// cosine hypot(m[2][0], m[2][2]) (the PRINCIPAL branch,
    /// |pitch| ≤ π/2 — the branch every YXZ triple with a
    /// non-negative pitch cosine lives on, so an in-range original
    /// round-trips exactly); yaw = atan2(m[2][0], m[2][2]), roll =
    /// atan2(m[0][1], m[1][1]). At the ACTUAL pitch singularities
    /// (the child's pitch exactly ±FRAC_PI_2) the branch reads its
    /// yaw/roll from the collapsed entries and lands on the WRONG
    /// branch — but the wrong-branch values CANCEL in the rebuild:
    /// the gimbal-lock invariant (yaw − roll at +π/2, yaw + roll at
    /// −π/2) is what the rotation carries there, and the f32
    /// FRAC_PI_2's own cosine (−4.37e-8, never exactly zero) keeps
    /// the branch pair consistent — the measured round trip stays
    /// within f32 noise (~2e-7, the experiment's singularity arm).
    /// An exactly-zero pitch cosine — unreachable through f32
    /// FRAC_PI_2 — would strand the invariant; that idealization is
    /// not the storage's actual behavior. A SHEARED local
    /// (non-orthogonal columns — the storage form's own
    /// representability boundary) extracts the closest in-form
    /// triple; the rebuild's divergence is the experiment's
    /// shear-loses-world measurement. Returns the translation,
    /// the Euler triple, the signed scale, AND the normalized
    /// signed-column rotation matrix the Euler was extracted
    /// from (the branch-fidelity metric compares the two).
    ///
    /// SCALE-SAFE BY CONSTRUCTION (the B3 repair): every
    /// intermediate is formed on max-abs-normalized columns — the
    /// winding sign from [`scale_safe_winding`] (the normalized
    /// determinant's sign is units-invariant: a reflected
    /// (−2⁻⁵⁵, 2⁻⁵⁵, 2⁻⁵⁵) reads −1 there where the raw determinant
    /// underflowed to −0.0 and lost the axis), the column norms
    /// from [`scale_safe_norm`], and every entry checked finite +
    /// non-degenerate EXPLICITLY before use (a corrupt or singular
    /// matrix panics with a named message — the diagnostic never
    /// launders it into figures).
    fn trs_decompose_to_stored(
        local: &crate::math::Mat4,
    ) -> ([f32; 3], [f32; 3], [f32; 3], crate::math::Mat4) {
        // The reflection sign: the DETERMINANT of the linear part
        // (the local winding), NEVER the per-column dominant entry
        // — a PROPER rotation can hold a negative-dominant column
        // (a quarter-turn parent produces them), and the prior
        // experiment's dominant rule mints a spurious −1 there that
        // flips the rebuilt axis (the redo's quarter-turn control
        // catches exactly this: the world-preservation fact fails
        // under the dominant rule with a ~1.9 orientation error on
        // a legitimate reparent). det < 0 → exactly ONE axis
        // (convention: axis 0) carries the −1 and its rotation
        // column flips, keeping the stored rotation proper and the
        // rebuild faithful: R·diag(−n₀, n₁, n₂) reproduces the
        // reflected column bit-for-bit. The sign reads the
        // SCALE-SAFE normalized determinant — the raw determinant
        // underflowed to −0.0 at s = 2⁻⁵⁵ (−0.0 < 0.0 is false —
        // the axis lost) and overflowed to −∞ at 2⁵⁵ (the sign an
        // accident); the normalized form's sign is units-invariant.
        // A zero normalized determinant is a genuinely singular
        // local — the explicit degenerate check (the production
        // singular-parent refusal door is the boundary; the
        // experiment refuses to invent a winding for one).
        for (column_index, column) in local.iter().enumerate() {
            for (row_index, value) in column.iter().enumerate() {
                assert!(
                    value.is_finite(),
                    "a non-finite entry reached the saved-form decomposition: column \
                     {column_index} row {row_index}"
                );
            }
        }
        let det = scale_safe_winding(local);
        assert!(
            det != 0.0,
            "a singular local reached the saved-form decomposition — the winding is \
             undefined (the normalized determinant is exactly zero)"
        );
        let reflected = det < 0.0;
        let mut scale = [1.0f32; 3];
        let mut rotation = crate::math::identity();
        for column in 0..3 {
            let norm = scale_safe_norm(&[local[column][0], local[column][1], local[column][2]]);
            let sign = if column == 0 && reflected { -1.0 } else { 1.0 };
            scale[column] = norm * sign;
            for row in 0..3 {
                rotation[column][row] = local[column][row] * sign / norm;
            }
        }
        // The Euler extraction (the YXZ principal branch, the
        // deterministic pair — never host asin/atan2).
        let sin_pitch = -rotation[2][1];
        let cos_pitch = engine_core::hypot(rotation[2][0], rotation[2][2]);
        let euler = [
            engine_core::atan2(sin_pitch, cos_pitch),
            engine_core::atan2(rotation[2][0], rotation[2][2]),
            engine_core::atan2(rotation[0][1], rotation[1][1]),
        ];
        (
            [local[3][0], local[3][1], local[3][2]],
            euler,
            scale,
            rotation,
        )
    }

    /// The cell-max over two matrices (the orientation metric's own
    /// form — the redo batteries' local closure, hoisted to the helper
    /// level so the D3 lane's batteries measure through the SAME
    /// methodology as the trsexp batteries' inline closures (one
    /// methodology, no divergent twins; the fold order is the redo
    /// closure's own: columns outer, rows inner — the hoisted form is
    /// bit-identical to it, pinned by the boundary integrity check in
    /// the D3 grid battery).
    fn trs_cell_max(a: &crate::math::Mat4, b: &crate::math::Mat4) -> f32 {
        let mut worst = 0.0f32;
        for column in 0..4 {
            for row in 0..4 {
                worst = worst.max((a[column][row] - b[column][row]).abs());
            }
        }
        worst
    }

    /// The linear part's per-pair normalized column-dot (the shear
    /// metric's own form, SCALE-SAFE through `scale_safe_cosine`; the
    /// hoisted redo closure's exact fold — the affine w row
    /// contributes zeros and is excluded).
    fn trs_shear_of(m: &crate::math::Mat4) -> f32 {
        let column = |index: usize| [m[index][0], m[index][1], m[index][2]];
        [(0, 1), (0, 2), (1, 2)]
            .iter()
            .fold(0.0f32, |worst, (a, b)| {
                worst.max(scale_safe_cosine(&column(*a), &column(*b)).abs())
            })
    }

    /// The linear part's normalized-column matrix (the orientation
    /// metric's world-frame form, SCALE-SAFE norms — the hoisted redo
    /// closure's own construction; the translation column stays the
    /// identity's, so the cell-max over the normalized pair carries
    /// the LINEAR part's orientation exactly — the redo closures'
    /// own linear-only loop and this form read the same nine values).
    fn trs_normalize_columns(m: &crate::math::Mat4) -> crate::math::Mat4 {
        let mut normalized = crate::math::identity();
        for column in 0..3 {
            let norm = scale_safe_norm(&[m[column][0], m[column][1], m[column][2]]);
            for row in 0..3 {
                normalized[column][row] = m[column][row] / norm;
            }
        }
        normalized
    }

    /// The same-frame shear divergence between two matrices — the
    /// per-pair absolute difference, max over the three column pairs
    /// (the controls closure's own form: the un-holdable shear
    /// REAPPEARS in the world per pair, never cancelling across
    /// pairs; the i2 battery's max-then-difference form —
    /// `|shear(a) − shear(b)|` — stays in its own closure, the two
    /// forms differing exactly when the pairs' cosines diverge
    /// non-uniformly).
    fn trs_world_shear_between(a: &crate::math::Mat4, b: &crate::math::Mat4) -> f32 {
        let column = |m: &crate::math::Mat4, index: usize| [m[index][0], m[index][1], m[index][2]];
        let mut worst = 0.0f32;
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            worst = worst.max(
                (scale_safe_cosine(&column(a, i), &column(a, j))
                    - scale_safe_cosine(&column(b, i), &column(b, j)))
                .abs(),
            );
        }
        worst
    }

    /// The same-frame saved-form reconstruction figures for ONE
    /// reparent case (the D3 lane's measurement unit — the redo
    /// batteries' calculation, hoisted): the old world W = P_p·L, the
    /// candidate local L′ = P_q⁻¹·W under the analytic inverse (the
    /// matrix-recompute stage's own arithmetic), the ACTUAL saved-form
    /// decomposition + rebuild through `local_transform_matrix`, and
    /// the rebuilt world P_q·rebuilt against the original — position
    /// (∞-norm), orientation (normalized-column cell-max), scale
    /// (per-axis column-norm, absolute and relative), shear
    /// (the per-pair normalized column-dot divergence —
    /// [`trs_world_shear_between`]). The matrices ride along so a
    /// DESCENDANT measurement can compose through the same rebuilt
    /// chord without recomputation. All diagnostic-only; NOTHING
    /// enforced.
    struct TrsRebuildFigures {
        local_shear: f32,
        world_position: f32,
        world_orientation: f32,
        world_scale: f32,
        world_scale_relative: f32,
        world_shear: f32,
        world: crate::math::Mat4,
        rebuilt: crate::math::Mat4,
        parent_q: crate::math::Mat4,
    }

    /// One parent's authored TRS — the three fields in the storage's
    /// own order (the saved-form measurement's parent-pair unit: the
    /// pair is the argument, the bundle keeps every call site legible
    /// and a swapped axis triple impossible to typo silently past the
    /// compiler).
    struct TrsParent {
        translation: [f32; 3],
        rotation: [f32; 3],
        scale: [f32; 3],
    }

    /// The parent-pair constructor (the call sites' own shorthand).
    fn trs_parent(translation: [f32; 3], rotation: [f32; 3], scale: [f32; 3]) -> TrsParent {
        TrsParent {
            translation,
            rotation,
            scale,
        }
    }

    /// One saved-form reconstruction measurement. Both parents ride as
    /// [`TrsParent`] units; the child carries unit scale (the
    /// correction-local convention the redo batteries use — the local
    /// scale the rule cares about lives in the candidate local, not
    /// the child's).
    fn trs_saved_form_rebuild(
        parent_p: &TrsParent,
        parent_q: &TrsParent,
        child_t: &[f32; 3],
        child_r: &[f32; 3],
    ) -> TrsRebuildFigures {
        // The inverse first — the parameter bindings it reads are
        // shadowed by the matrix bindings below.
        let inverse = trs_inverse(&parent_q.translation, &parent_q.rotation, &parent_q.scale);
        let parent_p = super::local_transform_matrix(
            &parent_p.translation,
            &parent_p.rotation,
            &parent_p.scale,
        );
        let parent_q = super::local_transform_matrix(
            &parent_q.translation,
            &parent_q.rotation,
            &parent_q.scale,
        );
        let child = super::local_transform_matrix(child_t, child_r, &[1.0; 3]);
        let world = crate::math::mul(&parent_p, &child);
        let local_prime = crate::math::mul(&inverse, &world);
        let local_shear = trs_shear_of(&local_prime);
        let (stored_t, stored_euler, stored_scale, _) = trs_decompose_to_stored(&local_prime);
        let rebuilt = super::local_transform_matrix(&stored_t, &stored_euler, &stored_scale);
        let rebuilt_world = crate::math::mul(&parent_q, &rebuilt);
        let world_position = (rebuilt_world[3][0] - world[3][0])
            .abs()
            .max((rebuilt_world[3][1] - world[3][1]).abs())
            .max((rebuilt_world[3][2] - world[3][2]).abs());
        let world_orientation = trs_cell_max(
            &trs_normalize_columns(&rebuilt_world),
            &trs_normalize_columns(&world),
        );
        let column = |m: &crate::math::Mat4, index: usize| [m[index][0], m[index][1], m[index][2]];
        let mut world_scale = 0.0f32;
        let mut world_scale_relative = 0.0f32;
        for index in 0..3 {
            let rebuilt_norm = scale_safe_norm(&column(&rebuilt_world, index));
            let world_norm = scale_safe_norm(&column(&world, index));
            let difference = (rebuilt_norm - world_norm).abs();
            world_scale = world_scale.max(difference);
            world_scale_relative =
                world_scale_relative.max(difference / world_norm.max(f32::MIN_POSITIVE));
        }
        let world_shear = trs_world_shear_between(&rebuilt_world, &world);
        TrsRebuildFigures {
            local_shear,
            world_position,
            world_orientation,
            world_scale,
            world_scale_relative,
            world_shear,
            world,
            rebuilt,
            parent_q,
        }
    }

    /// WITNESS (the staged TRS core — the local matrix form):
    /// local = T × R × S — the rotation's basis columns scaled by
    /// their per-axis factors, the translation in the fourth
    /// column, the affine bottom row.
    #[test]
    fn p0e2_trs_the_local_matrix_is_t_times_r_times_s() {
        let translation = [1.0, 2.0, 3.0];
        let rotation = [0.1, 0.2, 0.3];
        let scale = [2.0, 3.0, 4.0];
        let local = super::local_transform_matrix(&translation, &rotation, &scale);
        let basis = crate::math::camera_rotation(rotation[1], rotation[0], rotation[2]);
        for column in 0..3 {
            for row in 0..3 {
                assert_eq!(
                    local[column][row].to_bits(),
                    (basis[column][row] * scale[column]).to_bits(),
                    "column {column} row {row}: the rotation column scaled by its axis"
                );
            }
        }
        assert_eq!(local[3], [1.0, 2.0, 3.0, 1.0]);
        assert_eq!([local[0][3], local[1][3], local[2][3]], [0.0, 0.0, 0.0]);
        assert_eq!(local[3][3], 1.0);
    }

    /// WITNESS (the staged TRS core — the owner's compatibility
    /// safeguard): a TRANSLATION-ONLY chain composes through the
    /// EXISTING child-first chain-sum — the world transform's
    /// translation column is the chain-sum's pose BIT-EXACT (the
    /// matrix product's root-first adds never touch a
    /// translation-only chain's bits; the disclosed arithmetic
    /// change stages exactly at the first rotation or scale
    /// contributor).
    #[test]
    fn p0e2_trs_the_translation_only_chain_preserves_the_chain_sum_bits() {
        let chain = trs_chain(&[
            ([100.25, 0.0, -3.5], [0.0; 3], [1.0; 3]),
            ([0.75, 1.5, 2.25], [0.0; 3], [1.0; 3]),
            ([-4.5, 0.125, 0.5], [0.0; 3], [1.0; 3]),
            ([1.0, -2.0, 3.0], [0.0; 3], [1.0; 3]),
        ]);
        let world =
            super::composed_world_transform_over(&chain, 4, &trs_durable).expect("the chain holds");
        let sum = super::composed_world_translation_over(&chain, 4, &|id| {
            chain
                .iter()
                .find(|object| object.id == id)
                .map(|object| object.translation)
        })
        .expect("the chain-sum holds");
        assert_eq!(
            [world[3][0], world[3][1], world[3][2]].map(f32::to_bits),
            sum.map(f32::to_bits),
            "the translation-only fast path preserves the chain-sum's exact bits"
        );
        for (column, world_column) in world.iter().enumerate().take(3) {
            assert_eq!(
                world_column[column], 1.0,
                "the translation-only fast path keeps the identity linear part"
            );
        }
    }

    /// WITNESS (the staged TRS core — the matrix path): a ROTATED
    /// ancestor composes the child's local through the rotation —
    /// a quarter-yaw parent maps the child's local +Z offset onto
    /// the world +X axis (the same quarter-turn fact the local-
    /// frame drag witness pins), where the translation-only
    /// chain-sum would have summed the raw local (the disclosed
    /// arithmetic change, staged exactly here).
    #[test]
    fn p0e2_trs_a_rotated_ancestor_composes_through_the_matrix() {
        let chain = trs_chain(&[
            (
                [1.0, 0.0, 0.0],
                [0.0, std::f32::consts::FRAC_PI_2, 0.0],
                [1.0; 3],
            ),
            ([0.0, 0.0, 1.0], [0.0; 3], [1.0; 3]),
        ]);
        let world =
            super::composed_world_transform_over(&chain, 2, &trs_durable).expect("the chain holds");
        // R_y(π/2) maps the local [0, 0, 1] to the world [1, 0, 0]:
        // the child's world pose is the parent's translation plus
        // the rotated offset — [2, 0, 0], never the chain-sum's raw
        // [1, 0, 1]. The perpendicular axes carry the bit-portable
        // sin_cos's own ulp residue (cos(π/2) ≈ −4.4e-8 — the same
        // residue the local-frame drag witness documents).
        assert_eq!(world[3][0], 2.0);
        assert!(world[3][1].abs() < 1e-6 && world[3][2].abs() < 1e-6);
        let sum = super::composed_world_translation_over(&chain, 2, &|id| {
            chain
                .iter()
                .find(|object| object.id == id)
                .map(|object| object.translation)
        })
        .unwrap();
        assert_eq!(
            sum,
            [1.0, 0.0, 1.0],
            "the chain-sum's raw form (the superseded path)"
        );
    }

    /// WITNESS (the staged TRS core — the fail-closed seal): a
    /// parent CYCLE (unreachable through the admission, but
    /// structurally reachable in the staged seam through a
    /// hand-built collection) fails closed with `None` at the
    /// forest-law count bound — the partial repeated chain never
    /// escapes as a composed transform, exactly the chain-sum and
    /// winding twins' own law (the #296 review's staged-seam seal).
    #[test]
    fn p0e2_trs_a_parent_cycle_fails_closed_at_the_count_bound() {
        let mut cycle = trs_chain(&[
            ([1.0, 0.0, 0.0], [0.0; 3], [1.0; 3]),
            ([2.0, 0.0, 0.0], [0.0; 3], [1.0; 3]),
        ]);
        // Close the ring: the root parents to its own child.
        cycle[0].parent = Some(2);
        assert_eq!(
            super::composed_world_transform_over(&cycle, 2, &trs_durable),
            None,
            "the cycle fails closed (never a partial repeated chain)"
        );
        assert_eq!(
            super::composed_world_translation_over(&cycle, 2, &|id| {
                cycle
                    .iter()
                    .find(|object| object.id == id)
                    .map(|object| object.translation)
            }),
            None,
            "the chain-sum twin's own fail-closed form"
        );
        assert_eq!(
            super::composed_winding_sign(&cycle, 2, &trs_durable),
            None,
            "the winding twin's own fail-closed form"
        );
    }

    /// MEASUREMENT (the reparent-experiment REDO — the owner's
    /// 2026-12-18 methodology ruling replacing the prior
    /// experiment's discarded-rebuild and mixed-frame forms;
    /// behind this test boundary; NO live semantics change,
    /// NOTHING enforced): the reparent's own calculation — the old
    /// world W = P_p·L under the old parent, the world-preserving
    /// candidate local L′ = P_q⁻¹·W under the new parent — then:
    /// (1) the CANDIDATE-LOCAL SHEAR measured on L′ BEFORE any
    /// recomposition (the frame the owner's 0.6 control lives in;
    /// the prior experiment read the world frame after the
    /// parent's scale re-applied, cancelling the shear exactly);
    /// (2) the ACTUAL SAVED-FORM DECOMPOSITION — L′ decomposed to
    /// translation + EXTRACTED Euler [pitch, yaw, roll] + signed
    /// scale (`trs_decompose_to_stored`), REBUILT through the same
    /// `local_transform_matrix` the storage reads (the discarded
    /// `let _ = rebuilt;` identity-Euler bypass is GONE);
    /// (3) the SAME-FRAME comparison — the rebuilt world P_q·rebuilt
    /// against the original world W, both in the world frame, on
    /// position (∞-norm), orientation (normalized-column cell-max),
    /// scale (per-axis column-norm) and shear (normalized
    /// column-dot);
    /// (4) the Euler branch's own fidelity — the extracted triple's
    /// rotation against the decomposed rotation matrix (material
    /// only at the sheared locals' representability boundary; the
    /// ACTUAL pitch singularities round-trip within f32 noise — the
    /// wrong-branch yaw/roll cancel in the rebuild through the
    /// gimbal-lock invariant, MEASURED by the singularity arm).
    /// The case grid: a clean reflection (the sign must SURVIVE the
    /// signed scale and the world must survive the storage round
    /// trip), a reflected×rotated combination (the boundary), an
    /// exact quarter-turn parent (representable), the sheared
    /// ancestry, real scene magnitudes, AND the actual pitch
    /// singularities (the child's pitch exactly ±π/2 with live
    /// yaw/roll, plus the (π/2 − 1e-3) neighbors). The compose
    /// costs ride BOTH ladders — DEPTH (1..64 chain) and WIDTH
    /// (1..64 fan under one root, the per-compose cost the
    /// scalability law wants flat in population) — with p50/p99,
    /// and the allocation census measures the compose walk and the
    /// service reparent op. The ratio stays DIAGNOSTIC-ONLY
    /// (printed, never a refusal — the owner's controls falsified
    /// it as a rule; it even goes negative under reflection). The
    /// retained refusal checks (sign-winding, finite, singular,
    /// translation-only, the 1e-3 descendant tolerance) live in
    /// their own witnesses and the production doors, untouched by
    /// this experiment.
    #[test]
    fn trsexp_i2_the_actual_reparent_experiment() {
        use std::time::Instant;
        // The cell-max over two matrices (the orientation metric's
        // own form).
        let cell_max = |a: &crate::math::Mat4, b: &crate::math::Mat4| -> f32 {
            let mut worst = 0.0f32;
            for column in 0..4 {
                for row in 0..4 {
                    worst = worst.max((a[column][row] - b[column][row]).abs());
                }
            }
            worst
        };
        // The linear part's per-pair normalized column-dot (the
        // shear metric's own form, SCALE-SAFE through
        // [`scale_safe_cosine`]; the affine w row contributes
        // zeros to both columns and is excluded).
        let shear_of = |m: &crate::math::Mat4| -> f32 {
            let column = |index: usize| [m[index][0], m[index][1], m[index][2]];
            [(0, 1), (0, 2), (1, 2)]
                .iter()
                .fold(0.0f32, |worst, (a, b)| {
                    worst.max(scale_safe_cosine(&column(*a), &column(*b)).abs())
                })
        };
        // The linear part's normalized-column matrix (the
        // orientation metric's world-frame form, SCALE-SAFE norms).
        let normalize = |m: &crate::math::Mat4| -> crate::math::Mat4 {
            let mut normalized = crate::math::identity();
            for column in 0..3 {
                let norm = scale_safe_norm(&[m[column][0], m[column][1], m[column][2]]);
                for row in 0..3 {
                    normalized[column][row] = m[column][row] / norm;
                }
            }
            normalized
        };
        // The redo's measured figures for one reparent case (all
        // diagnostic-only; NOTHING enforced).
        struct RedoFigures {
            local_shear: f32,
            local_scale_error: f32,
            local_orientation_error: f32,
            euler_branch_error: f32,
            world_position: f32,
            world_orientation: f32,
            world_scale: f32,
            world_shear: f32,
            ratio: f32,
        }
        // One experiment: parent_p (the old parent's TRS) → parent_q
        // (the new), the child's local L (unit scale) — the
        // candidate local derived, its shear measured BEFORE
        // recomposition, the ACTUAL saved-form decomposition REBUILT
        // through local_transform_matrix, and the rebuilt world
        // compared against the original IN THE SAME FRAME.
        let experiment = |p_p: [f32; 3],
                          r_p: [f32; 3],
                          s_p: [f32; 3],
                          p_q: [f32; 3],
                          r_q: [f32; 3],
                          s_q: [f32; 3],
                          child_t: [f32; 3],
                          child_r: [f32; 3]|
         -> RedoFigures {
            let parent_p = super::local_transform_matrix(&p_p, &r_p, &s_p);
            let parent_q = super::local_transform_matrix(&p_q, &r_q, &s_q);
            let child = super::local_transform_matrix(&child_t, &child_r, &[1.0; 3]);
            let world = crate::math::mul(&parent_p, &child);
            // The world-preserving candidate local under the new
            // parent (the analytic inverse — the matrix-recompute
            // stage's own arithmetic).
            let inverse = trs_inverse(&p_q, &r_q, &s_q);
            let local_prime = crate::math::mul(&inverse, &world);
            // (1) THE CANDIDATE-LOCAL SHEAR, BEFORE recomposition.
            let local_shear = shear_of(&local_prime);
            // (2) THE ACTUAL SAVED-FORM DECOMPOSITION + REBUILD.
            let (stored_t, stored_euler, stored_scale, decomposed_rotation) =
                trs_decompose_to_stored(&local_prime);
            let rebuilt = super::local_transform_matrix(&stored_t, &stored_euler, &stored_scale);
            let stored_rotation =
                crate::math::camera_rotation(stored_euler[1], stored_euler[0], stored_euler[2]);
            // (4) The Euler branch's own fidelity (the extracted
            // triple against the matrix it was extracted from).
            let euler_branch_error = cell_max(&stored_rotation, &decomposed_rotation);
            // The LOCAL-frame errors (the stored form against the
            // ORIGINAL local — the owner's 0.5 / 1 controls' own
            // forms; a LEGITIMATE reparent reads material here,
            // which is exactly why the figures cannot set
            // thresholds).
            let child_rotation = crate::math::camera_rotation(child_r[1], child_r[0], child_r[2]);
            let local_orientation_error = cell_max(&stored_rotation, &child_rotation);
            let mut local_scale_error = 0.0f32;
            for value in stored_scale {
                local_scale_error = local_scale_error.max((value - 1.0).abs());
            }
            // (3) THE SAME-FRAME WORLD COMPARISON (the rebuilt
            // storage world vs the original world).
            let rebuilt_world = crate::math::mul(&parent_q, &rebuilt);
            let world_position = (rebuilt_world[3][0] - world[3][0])
                .abs()
                .max((rebuilt_world[3][1] - world[3][1]).abs())
                .max((rebuilt_world[3][2] - world[3][2]).abs());
            let world_orientation = cell_max(&normalize(&rebuilt_world), &normalize(&world));
            let mut world_scale = 0.0f32;
            for column in 0..3 {
                let rebuilt_norm = scale_safe_norm(&[
                    rebuilt_world[column][0],
                    rebuilt_world[column][1],
                    rebuilt_world[column][2],
                ]);
                let world_norm =
                    scale_safe_norm(&[world[column][0], world[column][1], world[column][2]]);
                world_scale = world_scale.max((rebuilt_norm - world_norm).abs());
            }
            let world_shear = (shear_of(&rebuilt_world) - shear_of(&world)).abs();
            // The ratio (DIAGNOSTIC-ONLY — printed, never a
            // refusal; the owner's controls falsified it as a
            // rule).
            let ratio = s_q[0].max(s_q[1]).max(s_q[2]) / s_q[0].min(s_q[1]).min(s_q[2]);
            RedoFigures {
                local_shear,
                local_scale_error,
                local_orientation_error,
                euler_branch_error,
                world_position,
                world_orientation,
                world_scale,
                world_shear,
                ratio,
            }
        };
        // THE CASE GRID (all figures diagnostic-only — printed,
        // never a refusal): the clean reflection (the sign SURVIVES
        // the signed scale, the world SURVIVES the storage round
        // trip — a reflection is representable), the
        // reflected×rotated combination (the boundary), the exact
        // quarter-turn parent (representable), the sheared
        // ancestry, and real scene magnitudes.
        let mut worst = [0.0f32; 8];
        for (name, s_q, r_q, r_p, child_r, representable) in [
            (
                "reflection-clean",
                [-2.0, 1.0, 1.0],
                [0.0; 3],
                [0.0; 3],
                [0.0; 3],
                true,
            ),
            (
                "reflection-rotated",
                [-2.0, 1.0, 1.0],
                [0.0; 3],
                [0.0; 3],
                [0.2, 0.3, 0.4],
                false,
            ),
            (
                "quarter-turn",
                [1.0; 3],
                [0.0, std::f32::consts::FRAC_PI_2, 0.0],
                [0.0; 3],
                [0.2, 0.3, 0.4],
                true,
            ),
            (
                "sheared-ancestry",
                [2.0, 1.0, 1.0],
                [0.0; 3],
                [0.0, 0.0, std::f32::consts::FRAC_PI_4],
                [0.2, 0.3, 0.4],
                false,
            ),
            (
                "real-magnitudes",
                [100.0, 0.01, 1.0],
                [0.0; 3],
                [0.0; 3],
                [0.2, 0.3, 0.4],
                false,
            ),
        ] {
            let figures = experiment(
                [1.0, 2.0, 3.0],
                r_p,
                [1.0; 3],
                [-1.0, 0.5, 2.0],
                r_q,
                s_q,
                [1.25, 0.5, -1.5],
                child_r,
            );
            println!(
                "TRSEXP-REDO CASE {name}: local shear={:e} scale={:e} orientation={:e} \
                 euler-branch={:e} | world pos={:e} ori={:e} scale={:e} shear={:e} | ratio={:e}",
                figures.local_shear,
                figures.local_scale_error,
                figures.local_orientation_error,
                figures.euler_branch_error,
                figures.world_position,
                figures.world_orientation,
                figures.world_scale,
                figures.world_shear,
                figures.ratio
            );
            worst[0] = worst[0].max(figures.local_shear);
            worst[1] = worst[1].max(figures.local_scale_error);
            worst[2] = worst[2].max(figures.local_orientation_error);
            worst[3] = worst[3].max(figures.euler_branch_error);
            worst[4] = worst[4].max(figures.world_position);
            worst[5] = worst[5].max(figures.world_orientation);
            worst[6] = worst[6].max(figures.world_scale);
            worst[7] = worst[7].max(figures.world_shear);
            if representable {
                // The representable cases (a clean reflection, a
                // pure rotation change) MUST survive the storage
                // round trip — the world-preservation fact the
                // decomposition owes (the measurement's own teeth,
                // never a production refusal).
                assert!(
                    figures.world_position < 1e-3
                        && figures.world_orientation < 1e-3
                        && figures.world_scale < 1e-3
                        && figures.world_shear < 1e-3,
                    "the representable case {name} must preserve the world through \
                     the actual storage form: {:?}",
                    [
                        figures.world_position,
                        figures.world_orientation,
                        figures.world_scale,
                        figures.world_shear
                    ]
                );
            }
        }
        // THE CLEAN REFLECTION'S SIGN (the retained winding law's
        // own frame): the reflected parent's chain winds NEGATIVE
        // and the signed scale carries the sign into the storage.
        let reflected_chain = trs_chain(&[
            ([0.0; 3], [0.0; 3], [-2.0, 1.0, 1.0]),
            ([1.0, 0.0, 0.0], [0.0; 3], [1.0; 3]),
        ]);
        assert_eq!(
            super::composed_winding_sign(&reflected_chain, 2, &trs_durable),
            Some(-1),
            "the reflected parent's chain winds negative (the sign-winding law retained)"
        );
        println!("TRSEXP-REDO WORST: {worst:?}");
        assert!(worst.iter().all(|value| value.is_finite()));
        // THE ACTUAL PITCH SINGULARITIES: the child's pitch exactly
        // ±π/2 with live yaw/roll — the branch reads its yaw/roll
        // from the collapsed entries and lands on the WRONG branch,
        // but the wrong-branch pair CANCELS in the rebuild (the
        // gimbal-lock invariant: yaw − roll at +π/2, yaw + roll at
        // −π/2; the f32 FRAC_PI_2's own cosine −4.37e-8 keeps the
        // pair consistent), so the measured round trip stays at f32
        // noise — the ACTUAL behavior, never the idealized
        // exactly-zero-cosine divergence. The (π/2 − 1e-3) neighbors
        // show the same noise floor with the cosine recovered.
        for (name, child_pitch) in [
            ("pitch+pi/2", std::f32::consts::FRAC_PI_2),
            ("pitch-pi/2", -std::f32::consts::FRAC_PI_2),
            ("pitch+pi/2-1e-3", std::f32::consts::FRAC_PI_2 - 1e-3),
            ("pitch-pi/2+1e-3", -std::f32::consts::FRAC_PI_2 + 1e-3),
        ] {
            let figures = experiment(
                [1.0, 2.0, 3.0],
                [0.0; 3],
                [1.0; 3],
                [-1.0, 0.5, 2.0],
                [0.0; 3],
                [1.0; 3],
                [1.25, 0.5, -1.5],
                [child_pitch, 0.3, 0.4],
            );
            println!(
                "TRSEXP-REDO SINGULARITY {name}: euler-branch={:e} | world pos={:e} \
                 ori={:e} scale={:e} shear={:e}",
                figures.euler_branch_error,
                figures.world_position,
                figures.world_orientation,
                figures.world_scale,
                figures.world_shear
            );
            assert!(figures.euler_branch_error.is_finite());
        }
        // THE DEPTH LADDER (the matrix path's per-compose cost in
        // chain depth, p50/p99 over 256 samples each).
        let mut depth_costs = Vec::new();
        for depth in [1usize, 4, 16, 64] {
            let triples: Vec<([f32; 3], [f32; 3], [f32; 3])> = (0..depth)
                .map(|index| {
                    (
                        [index as f32 * 0.25, 0.0, 0.0],
                        if index == 0 {
                            [0.0, 0.1, 0.0]
                        } else {
                            [0.0; 3]
                        },
                        [1.0; 3],
                    )
                })
                .collect();
            let chain = trs_chain(&triples);
            let mut times = Vec::with_capacity(256);
            for _ in 0..256 {
                let sample = Instant::now();
                let _ = super::composed_world_transform_over(&chain, depth as u64, &trs_durable);
                times.push(sample.elapsed().as_nanos() as f32);
            }
            times.sort_by(|a, b| a.partial_cmp(b).unwrap());
            depth_costs.push((depth, times[128], times[(256usize * 99).div_ceil(100) - 1]));
        }
        println!("TRSEXP-REDO DEPTH (p50/p99 ns): {depth_costs:?}");
        // THE WIDTH LADDER (the scalability law's own axis): a fan
        // of W leaves under one rotated root — the PER-COMPOSE cost
        // must stay flat in population (no O(unrelated) work).
        let fan = |width: usize| -> Vec<SceneObject> {
            let mut objects = Vec::with_capacity(width + 1);
            objects.push(SceneObject {
                id: 1,
                name: "Root".to_owned(),
                translation: [0.0; 3],
                rotation: [0.0, 0.1, 0.0],
                scale: [1.0; 3],
                parent: None,
                ..SceneObject::default()
            });
            for index in 0..width {
                objects.push(SceneObject {
                    id: 2 + index as u64,
                    name: format!("Leaf {index}"),
                    translation: [index as f32 * 0.25, 0.0, 0.0],
                    rotation: [0.0; 3],
                    scale: [1.0; 3],
                    parent: Some(1),
                    ..SceneObject::default()
                });
            }
            objects
        };
        let mut width_costs = Vec::new();
        for width in [1usize, 4, 16, 64] {
            let objects = fan(width);
            let mut times = Vec::with_capacity(256);
            for _ in 0..256 {
                let sample = Instant::now();
                for leaf in 2..=width as u64 + 1 {
                    let _ = super::composed_world_transform_over(&objects, leaf, &trs_durable);
                }
                times.push(sample.elapsed().as_nanos() as f32 / width as f32);
            }
            times.sort_by(|a, b| a.partial_cmp(b).unwrap());
            width_costs.push((width, times[128], times[(256usize * 99).div_ceil(100) - 1]));
        }
        println!("TRSEXP-REDO WIDTH (per-compose p50/p99 ns): {width_costs:?}");
        assert!(
            depth_costs
                .iter()
                .chain(&width_costs)
                .all(|(_, p50, p99)| { p50.is_finite() && p99.is_finite() && *p99 >= *p50 })
        );
        // The width flatness (measured, then pinned): the
        // per-compose p50 at width 64 stays within 3× the width-1
        // figure (an O(population) coupling would blow far past it;
        // 3× absorbs the debug-profile timing noise alone).
        assert!(
            width_costs[3].1 <= 3.0 * width_costs[0].1,
            "the per-compose cost must stay flat in width: width-1 p50 {} vs width-64 \
             p50 {}",
            width_costs[0].1,
            width_costs[3].1
        );
        // THE ALLOCATION CENSUS (the experiment's own paths): the
        // compose walk's per-call events/bytes (the chain Vec) and
        // the service reparent op's (the whole revision machinery —
        // this thread's census, the counting allocator's own thread
        // attribution).
        let triples: Vec<([f32; 3], [f32; 3], [f32; 3])> = (0..64)
            .map(|index| {
                (
                    [index as f32 * 0.25, 0.0, 0.0],
                    if index == 0 {
                        [0.0, 0.1, 0.0]
                    } else {
                        [0.0; 3]
                    },
                    [1.0; 3],
                )
            })
            .collect();
        let chain = trs_chain(&triples);
        let (compose_events, compose_bytes, _) = crate::test_allocations::measure(256, || {
            super::composed_world_transform_over(&chain, 64, &trs_durable)
        });
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let anchor = service
            .create_object("Anchor".to_owned(), [10.0, 0.0, 0.0])
            .unwrap();
        let mover = service
            .create_object("Mover".to_owned(), [1.0, 0.0, 0.0])
            .unwrap();
        // Alternating targets: every repetition is a REAL reparent
        // (a revision append), never the same-parent no-op.
        let mut attach = true;
        let (op_events, op_bytes, _) = crate::test_allocations::measure(8, || {
            let target = if attach { Some(anchor) } else { None };
            attach = !attach;
            service.set_object_parent(mover, target).unwrap();
        });
        service.close().unwrap();
        fs::remove_dir_all(&root).unwrap();
        println!(
            "TRSEXP-REDO ALLOCATIONS: compose {} events / {} B over 256 calls; the reparent \
             op {} events / {} B over 8 ops",
            compose_events, compose_bytes, op_events, op_bytes
        );
    }

    /// WITNESS (the reparent-experiment REDO — the owner's three
    /// analytic controls, reproduced EXACTLY through the corrected
    /// methodology; the RED form this test carried at the lane's
    /// first commit read the shear through the PRIOR world-frame
    /// metric and FAILED at 0.0 — the mixed-frame defect the
    /// owner-adopted brief ruled wrong, the failing log retained
    /// at reparent-redo-evidence/red-at-40c77918.log): (1) an
    /// EXACT uniform scale change on the parent reads the 0.5
    /// LOCAL scale error — a legitimate reparent no local-scale
    /// threshold can sit below; (2) an EXACT quarter-turn rotation
    /// change reads the 1 LOCAL orientation error — the same
    /// legitimacy for orientation; (3) the 45°-rolled child under
    /// the (2,1,1)-scaled parent reads the 0.6 CANDIDATE-LOCAL
    /// shear, measured BEFORE recomposition — the storage form's
    /// own representability boundary (T·R·S cannot hold a sheared
    /// local), so the world through the ACTUAL storage rebuild is
    /// NOT preserved (measured here, never enforced). The
    /// representable controls' worlds ARE preserved through the
    /// storage round trip — the decomposition's own teeth. These
    /// three figures are WHY the experiment's error figures cannot
    /// set thresholds: the legitimate range reaches 0.5 and 1, and
    /// the boundary is shear, not magnitude.
    ///
    /// B3 (the scale-dependence repair, 2026-12-19): the same three
    /// controls extended by the UNITS SWEEP (control 4 — the
    /// 45°-child-under-(2k,k,k) at k = 2⁻³⁴/2²⁰/2⁴⁰: the normalized
    /// shear must stay 0.6 at EVERY k, and the world residue must
    /// stay the boundary's own k=1 figures — the prior metric's f32
    /// squared-norm product read 0/∞ at the extremes; RED at
    /// 1bd9fd6f, num-evidence/red-at-*), the REFLECTION SWEEP
    /// (control 5 — the (−s,s,s) decomposition at s =
    /// 1/2⁻⁵⁵/2⁵⁵: exactly one negative stored axis and an exact
    /// rebuild at every s; the prior raw determinant underflowed to
    /// −0.0 at 2⁻⁵⁵ and lost the axis), and the FULL-PATH reflected
    /// parent at s = 2⁻⁵⁵ (control 6 — the world preserved through
    /// the whole derivation at the extreme unit). The whole
    /// calculation is SCALE-SAFE (max-abs-normalized columns —
    /// [`scale_safe_norm`], [`scale_safe_cosine`],
    /// [`scale_safe_winding`]) with explicit non-finite and
    /// degenerate intermediate checks; still DIAGNOSTIC-ONLY — no
    /// threshold, no live hierarchy rule, no storage change.
    #[test]
    fn trsexp_redo_the_owners_three_analytic_controls() {
        // The REDO methodology (the corrected calculation): the
        // candidate local L′ = P_q⁻¹·W, its shear measured BEFORE
        // recomposition, the ACTUAL saved-form decomposition +
        // rebuild, and the SAME-FRAME world comparison.
        struct ControlFigures {
            local_shear: f32,
            local_scale_error: f32,
            local_orientation_error: f32,
            world_position: f32,
            world_orientation: f32,
            world_scale: f32,
            world_shear: f32,
        }
        let control = |rotation_p: [f32; 3],
                       rotation_q: [f32; 3],
                       scale_q: [f32; 3],
                       child_rotation: [f32; 3]|
         -> ControlFigures {
            let parent_p =
                super::local_transform_matrix(&[10.0, -5.0, 3.0], &rotation_p, &[1.0; 3]);
            let parent_q = super::local_transform_matrix(&[10.0, -5.0, 3.0], &rotation_q, &scale_q);
            let child =
                super::local_transform_matrix(&[1.25, 0.5, -1.5], &child_rotation, &[1.0; 3]);
            let world = crate::math::mul(&parent_p, &child);
            let inverse = trs_inverse(&[10.0, -5.0, 3.0], &rotation_q, &scale_q);
            let local_prime = crate::math::mul(&inverse, &world);
            // (1) The candidate-local shear BEFORE recomposition
            // (the owner's 0.6 control's own frame), SCALE-SAFE:
            // the max-abs-normalized [`scale_safe_cosine`] — the
            // prior form multiplied the two raw squared sums in f32
            // before the square root and read 0 at k = 2⁻³⁴ / ∞ at
            // 2⁴⁰ (the desktop's retained failure, both profiles).
            let column = |index: usize| {
                [
                    local_prime[index][0],
                    local_prime[index][1],
                    local_prime[index][2],
                ]
            };
            let mut local_shear = 0.0f32;
            for (a, b) in [(0, 1), (0, 2), (1, 2)] {
                local_shear = local_shear.max(scale_safe_cosine(&column(a), &column(b)).abs());
            }
            // (2) The ACTUAL saved-form decomposition + rebuild.
            let (stored_t, stored_euler, stored_scale, _) = trs_decompose_to_stored(&local_prime);
            let rebuilt = super::local_transform_matrix(&stored_t, &stored_euler, &stored_scale);
            let stored_rotation =
                crate::math::camera_rotation(stored_euler[1], stored_euler[0], stored_euler[2]);
            // The LOCAL scale error (the owner's 0.5 control's own
            // form): the stored signed scale against the original
            // local's unit scale.
            let mut local_scale_error = 0.0f32;
            for value in stored_scale {
                local_scale_error = local_scale_error.max((value - 1.0).abs());
            }
            // The LOCAL orientation error (the owner's 1 control's
            // own form): the stored rotation against the child's
            // original rotation, cell-max.
            let child_rotation_matrix = crate::math::camera_rotation(
                child_rotation[1],
                child_rotation[0],
                child_rotation[2],
            );
            let mut local_orientation_error = 0.0f32;
            for column in 0..4 {
                for row in 0..4 {
                    local_orientation_error = local_orientation_error.max(
                        (stored_rotation[column][row] - child_rotation_matrix[column][row]).abs(),
                    );
                }
            }
            // (3) The SAME-FRAME world comparison (the rebuilt
            // storage world vs the original world), SCALE-SAFE
            // norms throughout, and the SHEAR compared in the same
            // frame: under a NON-UNIFORM parent scale the local
            // shear the storage cannot hold REAPPEARS in the
            // rebuilt world (the 0.6 control reads ~0.6 here too)
            // while the original world keeps its own — the
            // difference is the representability boundary's third
            // face, beside orientation and scale.
            let rebuilt_world = crate::math::mul(&parent_q, &rebuilt);
            let world_position = (rebuilt_world[3][0] - world[3][0])
                .abs()
                .max((rebuilt_world[3][1] - world[3][1]).abs())
                .max((rebuilt_world[3][2] - world[3][2]).abs());
            let world_column =
                |m: &crate::math::Mat4, index: usize| [m[index][0], m[index][1], m[index][2]];
            let mut world_scale = 0.0f32;
            for column in 0..3 {
                let rebuilt_norm = scale_safe_norm(&world_column(&rebuilt_world, column));
                let world_norm = scale_safe_norm(&world_column(&world, column));
                world_scale = world_scale.max((rebuilt_norm - world_norm).abs());
            }
            let mut world_orientation = 0.0f32;
            for column in 0..3 {
                let rebuilt_norm = scale_safe_norm(&world_column(&rebuilt_world, column));
                let world_norm = scale_safe_norm(&world_column(&world, column));
                for row in 0..3 {
                    world_orientation = world_orientation.max(
                        (rebuilt_world[column][row] / rebuilt_norm
                            - world[column][row] / world_norm)
                            .abs(),
                    );
                }
            }
            let mut world_shear = 0.0f32;
            for (a, b) in [(0, 1), (0, 2), (1, 2)] {
                world_shear = world_shear.max(
                    (scale_safe_cosine(
                        &world_column(&rebuilt_world, a),
                        &world_column(&rebuilt_world, b),
                    ) - scale_safe_cosine(&world_column(&world, a), &world_column(&world, b)))
                    .abs(),
                );
            }
            ControlFigures {
                local_shear,
                local_scale_error,
                local_orientation_error,
                world_position,
                world_orientation,
                world_scale,
                world_shear,
            }
        };
        // CONTROL 1 (the owner's uniform control): an EXACT uniform
        // scale change on the parent (1 → 2, the rotation held)
        // reads the 0.5 local scale error, and the world IS
        // preserved through the actual storage form (a uniform
        // change is representable).
        let uniform = control([0.3, 0.4, 0.5], [0.3, 0.4, 0.5], [2.0; 3], [0.2, 0.3, 0.4]);
        assert!(
            (uniform.local_scale_error - 0.5).abs() < 1e-5,
            "the owner's uniform control: the local scale error reads {} \
             (the constructed 0.5)",
            uniform.local_scale_error
        );
        assert!(
            uniform.local_shear < 1e-5
                && uniform.world_position < 1e-4
                && uniform.world_orientation < 1e-4
                && uniform.world_scale < 1e-4
                && uniform.world_shear < 1e-5,
            "the uniform control's world is preserved through the actual storage form: \
             shear {}, pos {}, ori {}, scale {}, world shear {}",
            uniform.local_shear,
            uniform.world_position,
            uniform.world_orientation,
            uniform.world_scale,
            uniform.world_shear
        );
        // CONTROL 2 (the owner's quarter-turn control): an EXACT
        // quarter-turn rotation change on the parent reads the 1
        // local orientation error, and the world IS preserved
        // through the actual storage form (a rotation change is
        // representable away from the pitch singularity).
        let quarter = control(
            [0.0; 3],
            [0.0, std::f32::consts::FRAC_PI_2, 0.0],
            [1.0; 3],
            [0.0; 3],
        );
        assert!(
            (quarter.local_orientation_error - 1.0).abs() < 1e-6,
            "the owner's quarter-turn control: the local orientation error reads {} \
             (the constructed 1)",
            quarter.local_orientation_error
        );
        assert!(
            quarter.local_shear < 1e-5
                && quarter.world_position < 1e-4
                && quarter.world_orientation < 1e-4
                && quarter.world_scale < 1e-4
                && quarter.world_shear < 1e-5,
            "the quarter-turn control's world is preserved through the actual storage \
             form: shear {}, pos {}, ori {}, scale {}, world shear {}",
            quarter.local_shear,
            quarter.world_position,
            quarter.world_orientation,
            quarter.world_scale,
            quarter.world_shear
        );
        // CONTROL 3 (the owner's shear control — the RED arm, now
        // through the corrected methodology): the 45°-rolled child
        // under the (2,1,1)-scaled parent reads the 0.6
        // CANDIDATE-LOCAL shear (measured BEFORE recomposition),
        // and the world through the actual storage rebuild is NOT
        // preserved — the representability boundary, MEASURED here
        // (never enforced: no threshold, no live hierarchy change).
        let sheared = control(
            [0.0; 3],
            [0.0; 3],
            [2.0, 1.0, 1.0],
            [0.0, 0.0, std::f32::consts::FRAC_PI_4],
        );
        assert!(
            (sheared.local_shear - 0.6).abs() < 1e-5,
            "the owner's shear control: the candidate-local shear reads {} (the \
             constructed 3/5 = 0.6)",
            sheared.local_shear
        );
        assert!(
            sheared.world_scale > 0.05
                || sheared.world_orientation > 0.05
                || sheared.world_shear > 0.05,
            "the shear control's world through the actual storage rebuild is NOT preserved \
             (the representability boundary — the un-holdable shear REAPPEARS in the \
             world through the parent's non-uniform scale): pos {}, ori {}, scale {}, \
             shear {}",
            sheared.world_position,
            sheared.world_orientation,
            sheared.world_scale,
            sheared.world_shear
        );
        // CONTROL 4 (the units sweep — the scale-dependence defect's
        // own teeth): the SAME 45°-child-under-(2k,k,k) construction
        // at k powers spanning the f32 exponent range. The
        // normalized shear is DIMENSIONLESS — a change of units
        // (k = 2⁻³⁴ or 2⁴⁰) must not move it. The PRIOR metric
        // multiplied the two squared norms in f32 BEFORE the square
        // root: at k = 2⁻³⁴ the product overflows to ∞ (the shear
        // read 0) and at k = 2⁴⁰ it underflows to 0 (the shear read
        // ∞) — the desktop's retained failure, reproduced RED in
        // both profiles at 1bd9fd6f (num-evidence/red-at-*). The
        // world residue through the ACTUAL storage rebuild stays
        // the representability boundary's own figures at EVERY k —
        // the boundary is shear, never magnitude.
        for k in [2.0f32.powi(-34), 2.0f32.powi(20), 2.0f32.powi(40)] {
            let figures = control(
                [0.0; 3],
                [0.0; 3],
                [2.0 * k, k, k],
                [0.0, 0.0, std::f32::consts::FRAC_PI_4],
            );
            println!(
                "TRSEXP-REDO UNITS k={k:e}: local shear={:e} | world pos={:e} ori={:e} \
                 scale={:e} shear={:e}",
                figures.local_shear,
                figures.world_position,
                figures.world_orientation,
                figures.world_scale,
                figures.world_shear
            );
            assert!(
                figures.local_shear.is_finite(),
                "the units sweep at k={k:e}: the normalized shear must be finite (the \
                 prior squared-norm product over/underflowed at the range extremes)"
            );
            assert!(
                (figures.local_shear - 0.6).abs() < 1e-5,
                "the units sweep at k={k:e}: the normalized shear reads {} (the \
                 constructed 3/5 = 0.6 — a change of units must preserve a dimensionless \
                 quantity)",
                figures.local_shear
            );
            assert!(
                figures.world_orientation > 0.05 || figures.world_scale > 0.05,
                "the units sweep at k={k:e}: the world through the actual storage rebuild \
                 is NOT preserved at every k (the boundary is scale-invariant)"
            );
            assert!(
                (figures.world_orientation - sheared.world_orientation).abs() < 1e-3
                    && (figures.world_scale - sheared.world_scale).abs() < 1e-3
                    && (figures.world_shear - sheared.world_shear).abs() < 1e-3
                    && figures.world_position < 1e-4,
                "the units sweep at k={k:e}: the world residue must stay the boundary's \
                 own k=1 figures: pos {}, ori {}, scale {}, shear {} (the k=1 anchor \
                 {}, {}, {}, {})",
                figures.world_position,
                figures.world_orientation,
                figures.world_scale,
                figures.world_shear,
                sheared.world_position,
                sheared.world_orientation,
                sheared.world_scale,
                sheared.world_shear
            );
        }
        // CONTROL 5 (the reflection sweep — the winding defect's own
        // teeth): a reflected scale (−s, s, s) through the ACTUAL
        // saved-form decomposition at s powers spanning the f32
        // exponent range. The winding sign is a property of the
        // local's ORIENTATION, never its magnitude. The PRIOR raw
        // determinant underflowed at s = 2⁻⁵⁵ (−(2⁻⁵⁵)³ = −2⁻¹⁶⁵
        // rounds to −0.0, and −0.0 < 0.0 is false) so the negative
        // axis was LOST — stored [s, s, s], the rebuild silently
        // un-reflecting the world (the desktop's retained failure,
        // RED in both profiles); at s = 2⁵⁵ the raw determinant
        // overflowed to −∞ and the sign survived only by accident.
        // A pure reflection is representable: Euler 0 and the
        // signed scale carrying the −1, so the rebuild reproduces
        // the input EXACTLY.
        for s in [1.0f32, 2.0f32.powi(-55), 2.0f32.powi(55)] {
            let reflected_input = super::local_transform_matrix(&[0.0; 3], &[0.0; 3], &[-s, s, s]);
            let (stored_t, stored_euler, stored_scale, _) =
                trs_decompose_to_stored(&reflected_input);
            println!(
                "TRSEXP-REDO REFLECTION s={s:e}: stored scale={:?} (negative axes {}), \
                 euler {:?}",
                stored_scale,
                stored_scale.iter().filter(|value| **value < 0.0).count(),
                stored_euler
            );
            assert_eq!(
                stored_scale.iter().filter(|value| **value < 0.0).count(),
                1,
                "the reflection sweep at s={s:e}: exactly one stored axis carries the \
                 reflection (the winding sign is orientation, never magnitude)"
            );
            let rebuilt = super::local_transform_matrix(&stored_t, &stored_euler, &stored_scale);
            let mut rebuild_error = 0.0f32;
            for column in 0..4 {
                for row in 0..4 {
                    rebuild_error = rebuild_error
                        .max((rebuilt[column][row] - reflected_input[column][row]).abs());
                }
            }
            assert!(
                rebuild_error == 0.0,
                "the reflection sweep at s={s:e}: a pure reflection is representable — \
                 the rebuild reproduces it exactly (measured divergence {rebuild_error:e})"
            );
        }
        // CONTROL 6 (the full-path reflection at the underflow
        // extreme): the reflected parent at s = 2⁻⁵⁵ through the
        // whole reparent derivation — the analytic inverse, the
        // candidate local at 2⁵⁵ magnitudes, the ACTUAL saved-form
        // decomposition, the rebuild and the same-frame world
        // comparison. A reflection is representable, so the world
        // must survive the storage round trip at the extreme unit
        // (the 2⁻⁵⁵ cancellation compounds only the mantissa's own
        // 2⁻²⁴ relative precision — the figures return at f32
        // noise).
        let extreme_reflection = control(
            [0.0; 3],
            [0.0; 3],
            [-2.0f32.powi(-55), 2.0f32.powi(-55), 2.0f32.powi(-55)],
            [0.0; 3],
        );
        println!(
            "TRSEXP-REDO REFLECTED PARENT s=2⁻⁵⁵: world pos={:e} ori={:e} scale={:e} \
             shear={:e}",
            extreme_reflection.world_position,
            extreme_reflection.world_orientation,
            extreme_reflection.world_scale,
            extreme_reflection.world_shear
        );
        assert!(
            extreme_reflection.world_position < 1e-3
                && extreme_reflection.world_orientation < 1e-3
                && extreme_reflection.world_scale < 1e-3
                && extreme_reflection.world_shear < 1e-5,
            "the reflected parent at s=2⁻⁵⁵ preserves the world through the actual \
             storage form: pos {}, ori {}, scale {}, shear {}",
            extreme_reflection.world_position,
            extreme_reflection.world_orientation,
            extreme_reflection.world_scale,
            extreme_reflection.world_shear
        );
        println!(
            "TRSEXP-REDO CONTROLS (the corrected methodology): uniform → local scale error \
             {:e} (world preserved: pos {:e} ori {:e} scale {:e} shear {:e}); quarter-turn \
             → local orientation {:e} (world preserved: pos {:e} ori {:e} scale {:e} \
             shear {:e}); 45°-under-(2,1,1) → candidate-local shear {:e} (world through \
             storage NOT preserved: pos {:e} ori {:e} scale {:e} shear {:e})",
            uniform.local_scale_error,
            uniform.world_position,
            uniform.world_orientation,
            uniform.world_scale,
            uniform.world_shear,
            quarter.local_orientation_error,
            quarter.world_position,
            quarter.world_orientation,
            quarter.world_scale,
            quarter.world_shear,
            sheared.local_shear,
            sheared.world_position,
            sheared.world_orientation,
            sheared.world_scale,
            sheared.world_shear
        );
    }

    /// WITNESS (the reparent-experiment REDO — the production
    /// service doors the future matrix-recompute stage will sit
    /// behind, exercised end-to-end; NOTHING here enforces a new
    /// rule, every door is the EXISTING production law): a pending
    /// DRAFT (the visible local the author entered, the
    /// P0-EDITOR-2 B law) survives the reparent with its world
    /// pose intact — the recompute addresses the VISIBLE state,
    /// and a descendant's own draft rides the same preservation
    /// (the 1e-3 subtree tolerance composing over the visible
    /// locals), the descendant's durable local untouched.
    #[test]
    fn trsexp_redo_drafts_survive_the_reparent_over_the_visible_state() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let parent = service
            .create_object("Parent".to_owned(), [10.0, 0.0, 0.0])
            .unwrap();
        let child = service
            .create_object("Child".to_owned(), [1.0, 0.0, 0.0])
            .unwrap();
        let grandchild = service
            .create_object("Grandchild".to_owned(), [2.0, 0.0, 0.0])
            .unwrap();
        // The grandchild under the child (local [1,0,0]).
        service.set_object_parent(grandchild, Some(child)).unwrap();
        assert_eq!(
            service.object_with(grandchild).unwrap().translation,
            [1.0, 0.0, 0.0],
            "the grandchild's local under the child"
        );
        // THE DRAFTS: the child's pending local [5,0,0] (the
        // visible world 5) and the grandchild's pending local
        // [2,0,0] (the visible world 1 + 2 = 3 under the child's
        // DURABLE pose, 5 under the drafted one).
        let outcome = service
            .set_object_parent_over(
                child,
                Some(parent),
                &[(child, [5.0, 0.0, 0.0]), (grandchild, [2.0, 0.0, 0.0])],
            )
            .unwrap();
        assert!(outcome.changed, "the drafted reparent commits");
        // The recomputed local preserves the VISIBLE world (the
        // draft's 5, not the durable 1): 5 − 10 = −5 exactly.
        assert_eq!(
            service.object_with(child).unwrap().translation,
            [-5.0, 0.0, 0.0],
            "the recompute addressed the drafted (visible) pose, never the durable one"
        );
        // The descendant's durable local is untouched (the ruling's
        // requirement 5) — the acceptance itself proves the
        // grandchild's VISIBLE world survived the 1e-3 subtree
        // tolerance over the visible locals (5 + 2 = 7 on both
        // sides of the move).
        assert_eq!(
            service.object_with(grandchild).unwrap().translation,
            [1.0, 0.0, 0.0],
            "the descendant's durable local is untouched by the parent's reparent"
        );
        service.close().unwrap();
        fs::remove_dir_all(&root).unwrap();
    }

    /// WITNESS (the reparent-experiment REDO — the production
    /// refusal doors are ATOMIC, the existing laws exercised
    /// end-to-end; NOTHING here enforces a new rule): the 1e-3
    /// world-preservation tolerance across the affected subtree
    /// (the far-anchor cancellation the edits.rs doc itself
    /// narrates — a child at world 1 under a 1e8 anchor snaps by
    /// 1.0), the SINGULAR new parent (a zero scale axis up its
    /// chain — the inverse-unavailable door), and the NON-FINITE
    /// local (the 3e38 + 3e38 overflow) each refuse TYPED with
    /// NOTHING installed — the document bit-identical, no history
    /// step minted.
    #[test]
    fn trsexp_redo_the_refusal_doors_are_atomic() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let child = service
            .create_object("Child".to_owned(), [1.0, 0.0, 0.0])
            .unwrap();
        // THE 1e-3 SUBTREE TOLERANCE: the far anchor at 1e8.
        let far_anchor = service
            .create_object("FarAnchor".to_owned(), [1e8, 0.0, 0.0])
            .unwrap();
        let before = service.document().clone();
        let refusal = service
            .set_object_parent(child, Some(far_anchor))
            .unwrap_err();
        assert!(
            refusal
                .to_string()
                .contains("cannot preserve the world position within the 0.001 tolerance"),
            "the far-anchor reparent refuses on the 1e-3 subtree tolerance: {refusal}"
        );
        assert_eq!(
            service.document(),
            &before,
            "the refused op installed NOTHING (the document bit-identical)"
        );
        // THE SINGULAR NEW PARENT: a zero scale axis installed
        // through the permissive raw document door (the legacy
        // shape the value door refuses for NEW edits).
        let singular = service
            .create_object("Singular".to_owned(), [20.0, 0.0, 0.0])
            .unwrap();
        let mut edited = service.document().clone();
        let mut object = edited
            .objects()
            .iter()
            .find(|object| object.id == singular)
            .unwrap()
            .clone();
        object.scale = [1.0, 0.0, 1.0];
        edited = edited.with_object(object).unwrap();
        service.save_document(&edited).unwrap();
        let before = service.document().clone();
        let refusal = service
            .set_object_parent(child, Some(singular))
            .unwrap_err();
        assert!(
            refusal.to_string().contains("singular"),
            "the singular-parent reparent refuses on the inverse-unavailable door: {refusal}"
        );
        assert_eq!(
            service.document(),
            &before,
            "the refused op installed NOTHING (the document bit-identical)"
        );
        // THE NON-FINITE LOCAL: the child at world 3e38 under an
        // anchor at −3e38 — the subtraction overflows f32.
        let deep = service
            .create_object("Deep".to_owned(), [3e38, 0.0, 0.0])
            .unwrap();
        let negative = service
            .create_object("Negative".to_owned(), [-3e38, 0.0, 0.0])
            .unwrap();
        let before = service.document().clone();
        let refusal = service.set_object_parent(deep, Some(negative)).unwrap_err();
        assert!(
            refusal.to_string().contains("non-finite local translation"),
            "the overflowing reparent refuses on the finiteness door: {refusal}"
        );
        assert_eq!(
            service.document(),
            &before,
            "the refused op installed NOTHING (the document bit-identical)"
        );
        service.close().unwrap();
        fs::remove_dir_all(&root).unwrap();
    }

    /// WITNESS (the reparent-experiment REDO — the full reversible
    /// parent + local data through reopen; the presentation
    /// composition's history surface, the p0e2_c pattern): a child
    /// carrying a FULL local triple (translation, rotation, scale)
    /// reparented under a parent — the recompute rewrites the
    /// translation alone — then closed, REOPENED (the parent edge
    /// and the whole local triple durable), UNDONE (the recorded
    /// parent + local restored BIT-EXACTLY, never recomputed) and
    /// REDONE (the reparent's forward pair re-applied verbatim).
    #[cfg(feature = "presentation")]
    #[test]
    fn trsexp_redo_parent_and_local_reverse_through_reopen() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let parent = service
            .create_object("Parent".to_owned(), [10.0, 0.0, 0.0])
            .unwrap();
        let child = service
            .create_object("Child".to_owned(), [1.0, 0.0, 0.0])
            .unwrap();
        // The child's FULL local data: rotation + scale authored
        // before the reparent (the reparent must carry them
        // through untouched).
        service.set_object_rotation(child, [0.2, 0.3, 0.4]).unwrap();
        service.set_object_scale(child, [1.5, 1.0, 0.75]).unwrap();
        let local_before = service.object_with(child).unwrap().translation;
        assert_eq!(local_before, [1.0, 0.0, 0.0]);
        service.set_object_parent(child, Some(parent)).unwrap();
        // The recompute rewrote the translation alone (1 − 10).
        let reparented = service.object_with(child).unwrap();
        assert_eq!(reparented.parent, Some(parent));
        assert_eq!(reparented.translation, [-9.0, 0.0, 0.0]);
        assert_eq!(reparented.rotation, [0.2, 0.3, 0.4]);
        assert_eq!(reparented.scale, [1.5, 1.0, 0.75]);
        service.close().unwrap();
        // THE REOPEN: the parent edge and the full local triple
        // durable, bit-identical.
        let mut service = ProjectService::open(&dir).unwrap();
        let reopened = service.object_with(child).unwrap();
        assert_eq!(reopened.parent, Some(parent));
        assert_eq!(reopened.translation, [-9.0, 0.0, 0.0]);
        assert_eq!(reopened.rotation, [0.2, 0.3, 0.4]);
        assert_eq!(reopened.scale, [1.5, 1.0, 0.75]);
        // THE UNDO: the recorded parent + local restored
        // BIT-EXACTLY (the exact-inverse law — never recomputed).
        let step = service.undo().unwrap();
        assert!(step.applied);
        assert_eq!(step.object, Some(child));
        let restored = service.object_with(child).unwrap();
        assert_eq!(
            restored.parent, None,
            "the recorded parent ref restored verbatim"
        );
        assert_eq!(
            restored.translation, local_before,
            "the recorded local translation restored verbatim"
        );
        assert_eq!(
            restored.rotation,
            [0.2, 0.3, 0.4],
            "the rotation the reparent never touched is still verbatim"
        );
        assert_eq!(
            restored.scale,
            [1.5, 1.0, 0.75],
            "the scale the reparent never touched is still verbatim"
        );
        // THE REDO: the reparent's forward pair re-applied verbatim.
        let step = service.redo().unwrap();
        assert!(step.applied);
        assert_eq!(step.object, Some(child));
        let reapply = service.object_with(child).unwrap();
        assert_eq!(reapply.parent, Some(parent));
        assert_eq!(reapply.translation, [-9.0, 0.0, 0.0]);
        service.close().unwrap();
        fs::remove_dir_all(&root).unwrap();
    }

    /// WITNESS (the D3 lane — the owner's 2026-12-19 desktop
    /// falsification reproduced as executable measurement; the
    /// handoff's D3 record verbatim: "Add the scale-1,000 parent with
    /// child roll 0.00001 rad to diagnostics. Local shear near 0.01
    /// produced orientation component error 0.995 and scale error 9.05
    /// despite zero translation error. Reject the proposed 0.1–0.3 and
    /// ratio guards."). The proposed shear window is FALSIFIED at its
    /// own lower bound — the breakage lives at shear ≈ 0.01, ten times
    /// below the window's 0.1 floor — and the amplification (the world
    /// error ≈ the local shear × the parent's own axis ratio R) kills
    /// the window AND the ratio predicate together: at fixed shear the
    /// error grows ×10 per ×10 of R (the amplification grid in
    /// `trsexp_d3_the_amplification_grid_bounds_and_descendants`
    /// measures it), so no (shear, ratio) magnitude pair is safe.
    ///
    /// THE MECHANISM the witness pins (the analytic derivation; every
    /// figure below is measured, never quoted): θ = 1e-5 (the child's
    /// roll), R = 1000 (the new parent's X axis). The candidate local
    /// L′ = P_q⁻¹·W carries the roll SHEARED by the non-uniform scale
    /// — the columns (cosθ/R, sinθ) and (−sinθ/R, cosθ); the
    /// normalized column-dot reads θR = 0.01 (the local shear). The
    /// YXZ Euler extraction reads that shear as a ROLL of ≈ 0.01 rad
    /// (the atan2 on the shear-contaminated column-0 y entry); the
    /// rebuild re-amplifies the roll through the
    /// parent's 1000× axis — the world's column 1 becomes
    /// (−R·sin ρ, cos ρ) ≈ (−9.9998, 0.99995) where the original world
    /// carried (−θ, 1): the normalized orientation error
    /// 9.9998/√(9.9998² + 0.99995²) ≈ 0.995, the per-axis scale error
    /// √(9.9998² + 0.99995²) − 1 ≈ 9.05, and the translation column
    /// EXACT (S·S⁻¹ = I on the translation path — the owner's "zero
    /// translation error"). A window predicate at 0.1 ADMITS this
    /// reparent with its world three orders past the ratified 1e-3
    /// tolerance.
    #[test]
    fn trsexp_d3_the_owner_scale_1000_witness_falsifies_the_window() {
        let figures = trs_saved_form_rebuild(
            &trs_parent([10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
            &trs_parent([10.0, -5.0, 3.0], [0.0; 3], [1000.0, 1.0, 1.0]),
            &[1.25, 0.5, -1.5],
            &[0.0, 0.0, 1e-5],
        );
        println!(
            "TRSEXP-D3 OWNER WITNESS (scale-1000 parent, roll 1e-5): local shear={:e} \
             | world pos={:e} ori={:e} scale={:e} (rel {:e}) shear={:e}",
            figures.local_shear,
            figures.world_position,
            figures.world_orientation,
            figures.world_scale,
            figures.world_scale_relative,
            figures.world_shear
        );
        // The owner's digits, reproduced. The pins carry a
        // half-unit-at-the-reported-digit margin: the owner's figures
        // are three significant digits (0.01 / 0.995 / 9.05); the
        // battery measures theirs and pins within the reported
        // precision — the derivation above predicts each to the last
        // reported digit, and the run either confirms or corrects.
        assert!(
            (figures.local_shear - 0.01).abs() < 1e-6,
            "the owner's witness: the candidate-local shear reads {} (θR = 1e-5 × 1000 = \
             0.01 — the construction's own figure)",
            figures.local_shear
        );
        assert!(
            (figures.world_orientation - 0.995).abs() < 5e-4,
            "the owner's witness: the orientation component error reads {} (the reported \
             0.995 — the derivation's 9.9998/√100.996)",
            figures.world_orientation
        );
        assert!(
            (figures.world_scale - 9.05).abs() < 5e-3,
            "the owner's witness: the per-axis scale error reads {} (the reported 9.05 — \
             the derivation's √100.996 − 1)",
            figures.world_scale
        );
        assert!(
            figures.world_position < 1e-5,
            "the owner's witness: the translation column survives (S·S⁻¹ = I; measured \
             f32-noise {} — the owner's \"zero translation error\")",
            figures.world_position
        );
        // THE FALSIFICATION ITSELF (the owner's rejection, made
        // executable): the breakage lives BELOW the proposed 0.1–0.3
        // window's own lower bound — the shear 0.01 is a tenth of the
        // floor, yet the rebuilt world diverges at least a hundredfold
        // past the ratified 1e-3 per-axis class. The window predicate
        // at 0.1 admits this reparent.
        assert!(
            figures.local_shear < 0.1,
            "the falsified window: the shear {} sits BELOW the proposed 0.1 lower bound — \
             the window's exclusion zone misses the breakage entirely",
            figures.local_shear
        );
        assert!(
            figures.world_orientation.max(figures.world_scale) > 100.0e-3,
            "the falsified window: the rebuilt world diverges at least 100× the ratified \
             1e-3 per-axis class (ori {}, scale {}) despite the shear sitting below the \
             window's floor",
            figures.world_orientation,
            figures.world_scale
        );
    }

    /// MEASUREMENT (the D3 lane — the rule inputs the owner's charter
    /// demands BEFORE any enforcement: "Measure saved-form
    /// reconstruction at bounds and descendants. Return a measured
    /// rule before enforcement."). Four arms, all diagnostic-only,
    /// NOTHING enforced — the DECISIONS record names the measured rule
    /// for the owner's ratification:
    ///
    /// (A) THE AMPLIFICATION GRID — the falsification of BOTH rejected
    ///     predicates as ONE law: the world reconstruction error
    ///     tracks x = shear × R (the parent's own axis ratio),
    ///     saturating at orientation x/√(1+x²) and scale √(1+x²)−1. At
    ///     FIXED shear the error grows with R (no ratio predicate
    ///     carries signal — the owner's falsified axis); the owner's
    ///     own cell (R = 1000, shear 0.01) gates the top corner
    ///     digit-exact against the witness battery's pins, and the
    ///     construction re-measured at k = 2⁻³⁴ and 2⁴⁰ pins the
    ///     UNITS-INVARIANCE of the breakage (the B3 units law extended
    ///     to the owner's witness — a magnitude predicate of any kind
    ///     misses it).
    ///
    /// (B) THE DESCENDANTS — the production door's 1e-3 subtree
    ///     tolerance covers the members' TRANSLATION today; the
    ///     saved-form measurement extends to the full linear part: the
    ///     grandchild's world through the rebuilt chord
    ///     (P_q·rebuilt·G) against the original (world·G), at BOTH
    ///     offsets — an X-offset grandchild (reading column 0, the
    ///     column the spurious roll leaves intact: the position stays
    ///     exact while the linear breakage compounds verbatim) and a
    ///     Y-offset grandchild (reading column 1, the broken column:
    ///     the position swings by radius × error — the breakage the
    ///     translation-only door measures as ZERO reaches the
    ///     descendants as macroscopic displacement). The legitimate
    ///     descendant control (a uniform (2,2,2) parent, the rotated
    ///     child, translation-only grandchildren at both offsets): the
    ///     child AND both descendants' worlds preserved through the
    ///     saved form under the anchor 1e-3.
    ///
    /// (C) THE CORRIDOR — the legitimate classes re-measured through
    ///     the SAME saved-form comparison (the bounds the measured
    ///     rule will bound): the uniform change (the B3 control's own
    ///     construction at k = 1 — digit-pinned against the recorded
    ///     figures, the hoisted helper's integrity check — and at the
    ///     mm↔m extremes 2⁻³⁴/2⁴⁰, the ratio-guard falsification's
    ///     legitimate side), the quarter-turn, the pitch singularities
    ///     ±π/2 and their 1e-3 neighbours, the clean reflection. Every
    ///     legitimate cell must read under the anchor 1e-3 on the
    ///     DIMENSIONLESS figures — the proposed rule's teeth: it
    ///     refuses NOTHING measured legitimate, at every unit. The
    ///     mm↔m arm additionally pins the bounds' own FINDING: the
    ///     absolute POSITION class is NOT units-invariant (at
    ///     k = 2⁴⁰ the coordinate magnitudes carry ~ulp(coord) ≈ 1e6
    ///     into the position difference while the dimensionless figures
    ///     stay at the noise floor) — a future rule's position bound
    ///     must be relative or scoped to the ratified coordinate class.
    ///
    /// (D) THE BROKEN SIDE — the (2,1,1)×45° boundary class through
    ///     the hoisted helper (digit-pinned against the baseline's own
    ///     figures — the second integrity check), and the owner's
    ///     witness beside it: both read orders past the anchor.
    #[test]
    fn trsexp_d3_the_amplification_grid_bounds_and_descendants() {
        // (A) THE AMPLIFICATION GRID.
        for ratio in [10.0f32, 100.0, 1000.0] {
            let mut previous_orientation = None;
            for shear in [1e-4f32, 1e-3, 1e-2] {
                let theta = shear / ratio;
                let figures = trs_saved_form_rebuild(
                    &trs_parent([10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    &trs_parent([10.0, -5.0, 3.0], [0.0; 3], [ratio, 1.0, 1.0]),
                    &[1.25, 0.5, -1.5],
                    &[0.0, 0.0, theta],
                );
                let amplification = shear * ratio;
                println!(
                    "TRSEXP-D3 GRID ratio={ratio:e} shear={shear:e} (theta={theta:e}, \
                     shear×ratio={amplification:e}): world pos={:e} ori={:e} scale={:e} \
                     (rel {:e}) shear={:e}",
                    figures.world_position,
                    figures.world_orientation,
                    figures.world_scale,
                    figures.world_scale_relative,
                    figures.world_shear
                );
                assert!(
                    figures.world_orientation.is_finite() && figures.world_scale.is_finite(),
                    "the grid cell ratio={ratio:e} shear={shear:e} produced non-finite \
                     figures (the scale-safe helpers' own contract)"
                );
                // The owner's top corner: the (ratio 1000, shear 0.01)
                // cell IS the witness battery's construction — gated
                // digit-exact against the same pins (the two batteries
                // measure ONE witness).
                if ratio == 1000.0 && (shear - 1e-2).abs() < 1e-12 {
                    assert!(
                        (figures.world_orientation - 0.995).abs() < 5e-4
                            && (figures.world_scale - 9.05).abs() < 5e-3,
                        "the grid's top corner is the owner's witness cell: ori {}, scale {}",
                        figures.world_orientation,
                        figures.world_scale
                    );
                }
                // Monotonicity along the RATIO axis at fixed shear: the
                // error grows with the parent's own axis ratio — no
                // ratio predicate carries signal (the owner's
                // falsified axis, measured).
                if let Some(previous) = previous_orientation {
                    assert!(
                        figures.world_orientation > previous,
                        "the grid at shear={shear:e}: the orientation error must grow with \
                         the ratio ({} after {previous:e})",
                        figures.world_orientation
                    );
                }
                previous_orientation = Some(figures.world_orientation);
            }
        }
        // THE UNITS-INVARIANCE OF THE FALSIFICATION: the owner's
        // construction with the whole configuration scaled by k — the
        // shear, the orientation and the scale errors are
        // dimensionless; a change of units must not move them (the B3
        // units law extended to the owner's witness: the breakage is
        // the boundary's own at EVERY unit). The position figure is
        // deliberately NOT pinned here (world units scale with k by
        // construction — the dimensionless figures are the law).
        for k in [2.0f32.powi(-34), 2.0f32.powi(40)] {
            let figures = trs_saved_form_rebuild(
                &trs_parent([10.0 * k, -5.0 * k, 3.0 * k], [0.0; 3], [1.0; 3]),
                &trs_parent([10.0 * k, -5.0 * k, 3.0 * k], [0.0; 3], [1000.0 * k, k, k]),
                &[1.25 * k, 0.5 * k, -1.5 * k],
                &[0.0, 0.0, 1e-5],
            );
            println!(
                "TRSEXP-D3 OWNER WITNESS k={k:e}: local shear={:e} | world ori={:e} \
                 scale={:e} (rel {:e}) shear={:e}",
                figures.local_shear,
                figures.world_orientation,
                figures.world_scale,
                figures.world_scale_relative,
                figures.world_shear
            );
            assert!(
                (figures.local_shear - 0.01).abs() < 1e-6
                    && (figures.world_orientation - 0.995).abs() < 5e-4
                    && (figures.world_scale - 9.05).abs() < 5e-3,
                "the owner's witness at k={k:e} must reproduce the boundary's own figures \
                 (shear {}, ori {}, scale {}) — the breakage is units-invariant",
                figures.local_shear,
                figures.world_orientation,
                figures.world_scale
            );
        }
        // (B) THE DESCENDANTS — the owner's construction with a
        // grandchild under the reparented child: the saved-form
        // measurement of the descendant's composed world through the
        // rebuilt chord (P_q·rebuilt·G) against the original
        // (world·G) — the shape the parent edge's breakage reaches the
        // rest of the subtree in. TWO cells: an X-offset grandchild
        // (its offset reads column 0 — the column the spurious roll
        // leaves intact) and a Y-offset grandchild (its offset reads
        // column 1 — the broken column): the first shows the
        // linear-part breakage compounding verbatim, the second the
        // POSITION compounding (radius × error) the translation-only
        // door measures as zero.
        let owner = trs_saved_form_rebuild(
            &trs_parent([10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
            &trs_parent([10.0, -5.0, 3.0], [0.0; 3], [1000.0, 1.0, 1.0]),
            &[1.25, 0.5, -1.5],
            &[0.0, 0.0, 1e-5],
        );
        // The same-frame descendant figures between a rebuilt chord
        // and the original chord — the child cell's four-figure suite
        // applied to the chord pair.
        let chord_figures = |rebuilt_chord: &crate::math::Mat4,
                             original_chord: &crate::math::Mat4| {
            let position = (rebuilt_chord[3][0] - original_chord[3][0])
                .abs()
                .max((rebuilt_chord[3][1] - original_chord[3][1]).abs())
                .max((rebuilt_chord[3][2] - original_chord[3][2]).abs());
            let orientation = trs_cell_max(
                &trs_normalize_columns(rebuilt_chord),
                &trs_normalize_columns(original_chord),
            );
            let column =
                |m: &crate::math::Mat4, index: usize| [m[index][0], m[index][1], m[index][2]];
            let mut scale = 0.0f32;
            for index in 0..3 {
                scale = scale.max(
                    (scale_safe_norm(&column(rebuilt_chord, index))
                        - scale_safe_norm(&column(original_chord, index)))
                    .abs(),
                );
            }
            let shear = trs_world_shear_between(rebuilt_chord, original_chord);
            (position, orientation, scale, shear)
        };
        let descendant_rebuilt = |g: &crate::math::Mat4, owner: &TrsRebuildFigures| {
            crate::math::mul(&crate::math::mul(&owner.parent_q, &owner.rebuilt), g)
        };
        // CELL 1: the X offset (column 0 — intact under the spurious
        // roll). The column-0 law: the child's position is exact and
        // the spurious roll's sin·s reproduces the original sin θ to
        // the ulp in column 0 — the X-offset descendant's position
        // stays exact while the linear-part breakage compounds
        // verbatim through the chord.
        let grandchild_x = super::local_transform_matrix(&[0.5, 0.0, 0.0], &[0.0; 3], &[1.0; 3]);
        let (
            descendant_x_position,
            descendant_x_orientation,
            descendant_x_scale,
            descendant_x_shear,
        ) = chord_figures(
            &descendant_rebuilt(&grandchild_x, &owner),
            &crate::math::mul(&owner.world, &grandchild_x),
        );
        println!(
            "TRSEXP-D3 DESCENDANT X-OFFSET (grandchild [0.5,0,0] — the offset reads \
             column 0, the column the spurious roll leaves intact): pos={:e} ori={:e} \
             scale={:e} shear={:e} (the child's own pos={:e} ori={:e} scale={:e} \
             shear={:e})",
            descendant_x_position,
            descendant_x_orientation,
            descendant_x_scale,
            descendant_x_shear,
            owner.world_position,
            owner.world_orientation,
            owner.world_scale,
            owner.world_shear
        );
        assert!(
            descendant_x_position < 1e-5
                && (descendant_x_orientation - owner.world_orientation).abs() < 1e-6
                && (descendant_x_scale - owner.world_scale).abs() < 1e-6
                && (descendant_x_shear - owner.world_shear).abs() < 1e-6,
            "the X-offset descendant: the position stays exact ({}) while the linear \
             breakage compounds verbatim (ori {} vs {}, scale {} vs {}, shear {} vs {})",
            descendant_x_position,
            descendant_x_orientation,
            owner.world_orientation,
            descendant_x_scale,
            owner.world_scale,
            descendant_x_shear,
            owner.world_shear
        );
        // CELL 2: the Y offset (column 1 — the broken column). The
        // descendant's world position swings by radius × error: the
        // breakage the translation-only door measures as ZERO reaches
        // the descendants as macroscopic displacement (the handoff's
        // "descendants" item, measured in its strongest form).
        let grandchild_y = super::local_transform_matrix(&[0.0, 0.5, 0.0], &[0.0; 3], &[1.0; 3]);
        let (
            descendant_y_position,
            descendant_y_orientation,
            descendant_y_scale,
            descendant_y_shear,
        ) = chord_figures(
            &descendant_rebuilt(&grandchild_y, &owner),
            &crate::math::mul(&owner.world, &grandchild_y),
        );
        println!(
            "TRSEXP-D3 DESCENDANT Y-OFFSET (grandchild [0,0.5,0] — the offset reads \
             column 1, the broken column): pos={:e} ori={:e} scale={:e} shear={:e} (the \
             child's own pos={:e})",
            descendant_y_position,
            descendant_y_orientation,
            descendant_y_scale,
            descendant_y_shear,
            owner.world_position
        );
        assert!(
            descendant_y_position > 1.0
                && (descendant_y_orientation - owner.world_orientation).abs() < 1e-6,
            "the Y-offset descendant's position swings by radius × error ({}) — the \
             breakage the translation-only door sees as ZERO (the child's own pos {}) \
             reaches the descendants as macroscopic displacement; the orientation \
             carries verbatim ({})",
            descendant_y_position,
            owner.world_position,
            descendant_y_orientation
        );
        // THE LEGITIMATE DESCENDANT CONTROL: a uniform (2,2,2) parent,
        // the rotated child [0.3,0.4,0.5], translation-only grandchildren
        // at BOTH offsets — the child AND both descendants' worlds
        // preserved through the saved form under the anchor 1e-3 (the
        // proposed rule refuses nothing legitimate, descendants
        // included, at every offset).
        let uniform = trs_saved_form_rebuild(
            &trs_parent([10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
            &trs_parent([10.0, -5.0, 3.0], [0.0; 3], [2.0; 3]),
            &[1.25, 0.5, -1.5],
            &[0.3, 0.4, 0.5],
        );
        let uniform_grandchild_x =
            super::local_transform_matrix(&[0.5, 0.0, 0.0], &[0.0; 3], &[1.0; 3]);
        let uniform_grandchild_y =
            super::local_transform_matrix(&[0.0, 0.5, 0.0], &[0.0; 3], &[1.0; 3]);
        let (
            uniform_descendant_x_position,
            uniform_descendant_x_orientation,
            uniform_descendant_x_scale,
            uniform_descendant_x_shear,
        ) = chord_figures(
            &descendant_rebuilt(&uniform_grandchild_x, &uniform),
            &crate::math::mul(&uniform.world, &uniform_grandchild_x),
        );
        let (
            uniform_descendant_y_position,
            uniform_descendant_y_orientation,
            uniform_descendant_y_scale,
            uniform_descendant_y_shear,
        ) = chord_figures(
            &descendant_rebuilt(&uniform_grandchild_y, &uniform),
            &crate::math::mul(&uniform.world, &uniform_grandchild_y),
        );
        println!(
            "TRSEXP-D3 LEGITIMATE DESCENDANT CONTROL (uniform (2,2,2), rotated child, \
             translation-only grandchildren at both offsets): child pos={:e} ori={:e} | \
             X-descendant pos={:e} ori={:e} | Y-descendant pos={:e} ori={:e}",
            uniform.world_position,
            uniform.world_orientation,
            uniform_descendant_x_position,
            uniform_descendant_x_orientation,
            uniform_descendant_y_position,
            uniform_descendant_y_orientation
        );
        assert!(
            uniform.world_position < 1e-3
                && uniform.world_orientation < 1e-3
                && uniform.world_scale < 1e-3
                && uniform.world_shear < 1e-3
                && uniform_descendant_x_position < 1e-3
                && uniform_descendant_x_orientation < 1e-3
                && uniform_descendant_x_scale < 1e-3
                && uniform_descendant_x_shear < 1e-3
                && uniform_descendant_y_position < 1e-3
                && uniform_descendant_y_orientation < 1e-3
                && uniform_descendant_y_scale < 1e-3
                && uniform_descendant_y_shear < 1e-3,
            "the legitimate descendant control must preserve the child AND both \
             descendants' worlds through the saved form under the anchor 1e-3: child \
             ({}, {}, {}, {}), X-descendant ({}, {}, {}, {}), Y-descendant ({}, {}, {}, \
             {})",
            uniform.world_position,
            uniform.world_orientation,
            uniform.world_scale,
            uniform.world_shear,
            uniform_descendant_x_position,
            uniform_descendant_x_orientation,
            uniform_descendant_x_scale,
            uniform_descendant_x_shear,
            uniform_descendant_y_position,
            uniform_descendant_y_orientation,
            uniform_descendant_y_scale,
            uniform_descendant_y_shear
        );
        // (C) THE CORRIDOR — the legitimate classes through the SAME
        // saved-form comparison. The corridor's assertion is on the
        // DIMENSIONLESS figures (orientation, per-axis absolute scale,
        // shear) at EVERY unit — the units-invariant law; the POSITION
        // component's unit-dependence is its own measured arm below
        // (the bounds' own finding).
        let mut legitimate_worst = 0.0f32;
        let mut note = |name: &str, figures: &TrsRebuildFigures| {
            let dimensionless = figures
                .world_orientation
                .max(figures.world_scale)
                .max(figures.world_shear);
            println!(
                "TRSEXP-D3 LEGITIMATE {name}: dimensionless worst={dimensionless:e} (pos \
                 {:e} ori {:e} scale {:e} shear {:e})",
                figures.world_position,
                figures.world_orientation,
                figures.world_scale,
                figures.world_shear
            );
            assert!(
                dimensionless < 1e-3,
                "the legitimate class {name} must stay under the anchor 1e-3 on the \
                 dimensionless figures — the proposed rule refuses nothing measured \
                 legitimate, at every unit: worst {dimensionless:e}",
            );
            legitimate_worst = legitimate_worst.max(dimensionless);
        };
        let uniform_control = trs_saved_form_rebuild(
            &trs_parent([10.0, -5.0, 3.0], [0.3, 0.4, 0.5], [1.0; 3]),
            &trs_parent([10.0, -5.0, 3.0], [0.3, 0.4, 0.5], [2.0; 3]),
            &[1.25, 0.5, -1.5],
            &[0.2, 0.3, 0.4],
        );
        note(
            "uniform-2 (the B3 control's own construction)",
            &uniform_control,
        );
        // The hoisted helper's INTEGRITY CHECK (first): the uniform
        // control's recorded figures (the B3 repair's measured set —
        // "world pos 9.536743e-7, ori/scale 1.7881393e-7, shear
        // 3.3350048e-8") must reproduce through the helper to the
        // ulp — the helper IS the closure's methodology, pinned.
        assert!(
            (uniform_control.world_position - 9.536743e-7).abs() < 1e-9
                && (uniform_control.world_orientation - 1.7881393e-7).abs() < 1e-9
                && (uniform_control.world_scale - 1.7881393e-7).abs() < 1e-9
                && (uniform_control.world_shear - 3.3350048e-8).abs() < 1e-9,
            "the hoisted helper must reproduce the recorded uniform-control figures to \
             the ulp (pos {}, ori {}, scale {}, shear {} — the recorded 9.536743e-7 / \
             1.7881393e-7 / 1.7881393e-7 / 3.3350048e-8)",
            uniform_control.world_position,
            uniform_control.world_orientation,
            uniform_control.world_scale,
            uniform_control.world_shear
        );
        // THE mm↔m PAIR at the two unit extremes: the dimensionless
        // figures carry the corridor (the note's own assertion); the
        // POSITION component is the bounds' own FINDING — measured per
        // cell below (the absolute class is NOT units-invariant).
        for k in [2.0f32.powi(-34), 2.0f32.powi(40)] {
            let figures = trs_saved_form_rebuild(
                &trs_parent([10.0 * k, -5.0 * k, 3.0 * k], [0.3, 0.4, 0.5], [1.0; 3]),
                &trs_parent(
                    [10.0 * k, -5.0 * k, 3.0 * k],
                    [0.3, 0.4, 0.5],
                    [2.0 * k, 2.0 * k, 2.0 * k],
                ),
                &[1.25 * k, 0.5 * k, -1.5 * k],
                &[0.2, 0.3, 0.4],
            );
            note(
                &format!(
                    "uniform-2k={k:e} (the mm↔m unit change — the ratio guard's \
                     legitimate side)"
                ),
                &figures,
            );
            if k < 1.0 {
                // The small-unit extreme: the absolute position class
                // holds (coordinates ~1e-10 — the rounded difference is
                // sub-normal-scale noise).
                assert!(
                    figures.world_position < 1e-3,
                    "the mm↔m cell at k={k:e}: the unit-scale absolute position class \
                     holds (pos {})",
                    figures.world_position
                );
            } else {
                // THE BOUNDS' OWN FINDING (recorded for the rule): the
                // absolute position class is NOT units-invariant — at
                // k = 2⁴⁰ the coordinate magnitudes (~1.2e13) carry
                // f32 rounding of ~ulp(coord) ≈ 1.4e6 into the absolute
                // position difference even though every DIMENSIONLESS
                // figure stays at the noise floor (1.7881393e-7). The
                // measured class is pinned (the arithmetic is fixed-order
                // pure f32 + the bit-portable sin_cos pair — identical on
                // every platform): the position error of a LEGITIMATE
                // reparent at huge units reaches the ulp-of-coordinates
                // scale. Any future rule's POSITION bound must therefore
                // be relative (or scoped to the ratified coordinate
                // class); the dimensionless trio is the units-invariant
                // law.
                assert!(
                    figures.world_position > 1e5 && figures.world_position < 1e7,
                    "the mm↔m cell at k={k:e} pins the measured unit-dependence of the \
                     absolute position class: the legitimate reparent's position error \
                     reads {e} (the coordinate-magnitude ulp class, ~1.4e6 — the \
                     dimensionless figures beside it stay at 1.7881393e-7)",
                    e = figures.world_position
                );
            }
        }
        note(
            "quarter-turn",
            &trs_saved_form_rebuild(
                &trs_parent([10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                &trs_parent(
                    [10.0, -5.0, 3.0],
                    [0.0, std::f32::consts::FRAC_PI_2, 0.0],
                    [1.0; 3],
                ),
                &[1.25, 0.5, -1.5],
                &[0.0; 3],
            ),
        );
        for (name, child_pitch) in [
            ("pitch+pi/2", std::f32::consts::FRAC_PI_2),
            ("pitch-pi/2", -std::f32::consts::FRAC_PI_2),
            ("pitch+pi/2-1e-3", std::f32::consts::FRAC_PI_2 - 1e-3),
            ("pitch-pi/2+1e-3", -std::f32::consts::FRAC_PI_2 + 1e-3),
        ] {
            note(
                &format!("the actual pitch singularity {name}"),
                &trs_saved_form_rebuild(
                    &trs_parent([10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    &trs_parent([10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    &[1.25, 0.5, -1.5],
                    &[child_pitch, 0.3, 0.4],
                ),
            );
        }
        note(
            "reflection-clean",
            &trs_saved_form_rebuild(
                &trs_parent([10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                &trs_parent([10.0, -5.0, 3.0], [0.0; 3], [-2.0, 1.0, 1.0]),
                &[1.25, 0.5, -1.5],
                &[0.0; 3],
            ),
        );
        println!("TRSEXP-D3 LEGITIMATE CORRIDOR worst across every cell: {legitimate_worst:e}");
        // (D) THE BROKEN SIDE — the B3 boundary class through the
        // hoisted helper (the pin against the recorded figures is the
        // helper's first integrity check) and the owner's witness
        // beside it.
        let boundary = trs_saved_form_rebuild(
            &trs_parent([10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
            &trs_parent([10.0, -5.0, 3.0], [0.0; 3], [2.0, 1.0, 1.0]),
            &[1.25, 0.5, -1.5],
            &[0.0, 0.0, std::f32::consts::FRAC_PI_4],
        );
        println!(
            "TRSEXP-D3 BOUNDARY (2,1,1)×45°: world pos={:e} ori={:e} scale={:e} shear={:e} \
             (the recorded figures: ori 2.5989324e-1, scale 2.5000006e-1)",
            boundary.world_position,
            boundary.world_orientation,
            boundary.world_scale,
            boundary.world_shear
        );
        assert!(
            (boundary.world_orientation - 2.5989324e-1).abs() < 1e-6
                && (boundary.world_scale - 2.5000006e-1).abs() < 1e-6,
            "the (2,1,1)×45° boundary must reproduce the recorded figures through the \
             hoisted helper (ori {}, scale {} — the recorded 2.5989324e-1 / 2.5000006e-1; \
             the helper's integrity check)",
            boundary.world_orientation,
            boundary.world_scale
        );
        assert!(
            owner.world_orientation > 100.0e-3 && owner.world_scale > 100.0e-3,
            "the owner's witness must read orders past the anchor on the broken side \
             (ori {}, scale {})",
            owner.world_orientation,
            owner.world_scale
        );
        assert!(legitimate_worst < 1e-3 && boundary.world_orientation > 100.0e-3);
    }

    /// WITNESS (the staged TRS core — the determinant-sign winding
    /// rule): the winding sign is the product of the chain's
    /// per-axis scale signs — nested reflections compose by
    /// multiplication, and a zero scale axis (the singular
    /// transform) names `0` (the inverse-unavailable case the
    /// editing doors refuse on).
    #[test]
    fn p0e2_trs_the_winding_sign_composes_nested_reflections() {
        let chain = trs_chain(&[
            ([0.0; 3], [0.0; 3], [-1.0, 1.0, 1.0]),
            ([0.0; 3], [0.0; 3], [1.0, 1.0, 1.0]),
            ([0.0; 3], [0.0; 3], [-1.0, -1.0, 1.0]),
        ]);
        // Three reflections up the chain (the root's one, the
        // leaf's two): the winding composes by multiplication.
        assert_eq!(
            super::composed_winding_sign(&chain, 3, &trs_durable),
            Some(-1),
            "three reflections compose to a negative winding"
        );
        assert_eq!(
            super::composed_winding_sign(&chain, 2, &trs_durable),
            Some(-1),
            "one reflection flips the winding"
        );
        let singular = trs_chain(&[
            ([0.0; 3], [0.0; 3], [1.0; 3]),
            ([0.0; 3], [0.0; 3], [1.0, 0.0, 1.0]),
        ]);
        assert_eq!(
            super::composed_winding_sign(&singular, 2, &trs_durable),
            Some(0),
            "a zero scale axis names the singular (inverse-unavailable) transform"
        );
    }

    /// MEASUREMENT (P0-EDITOR-2 stage 2 — the CORRECTED TRS
    /// decomposition measurements, the choose-C remeasure): the
    /// reparent→decompose→recompose round trip with INDEPENDENT
    /// orientation, scale and world error metrics; the ANALYTIC
    /// shear control (a scaled parent × a rotated child — nonzero
    /// by construction, where the original battery's grid was
    /// noise on an unsheared transform); the CONDITION table that
    /// falsifies the proposed determinant floor (a well-conditioned
    /// uniform 0.2 scale — det 0.008, condition 1 — the floor
    /// FALSELY REFUSES; a badly-conditioned (1e-6, 1e6, 1) — det 1,
    /// condition 1e12 — the floor FALSELY ADMITS); and the deep
    /// compose costs with p50/p99. NO atan2 anywhere in this
    /// battery: the orientation metric compares the recovered
    /// rotation MATRIX directly (the cell-max against the child's
    /// composed rotation — pure f32, deterministic on every
    /// platform). PROPOSED for the owner's ratification; never
    /// enforced here.
    #[test]
    fn p0e2_s2_the_corrected_trs_decomposition_measurements() {
        use std::time::Instant;
        // The decomposition: a world linear part M = R·S extracted
        // by column norms (the scale) + normalized columns (the
        // rotation MATRIX — the orientation metric compares it
        // directly against the child's composed rotation; no Euler
        // extraction, no atan2).
        let decompose = |world: &crate::math::Mat4| {
            let mut scale = [1.0f32; 3];
            let mut rotation = crate::math::identity();
            for column in 0..3 {
                let norm = (world[column][0] * world[column][0]
                    + world[column][1] * world[column][1]
                    + world[column][2] * world[column][2])
                    .sqrt();
                scale[column] = norm;
                for row in 0..3 {
                    rotation[column][row] = world[column][row] / norm;
                }
            }
            // The rotation MATRIX is the orientation metric's own
            // form (compared directly against the child's composed
            // rotation — no Euler extraction, no atan2:
            // deterministic on every platform).
            ([world[3][0], world[3][1], world[3][2]], rotation, scale)
        };
        // THE ANALYTIC SHEAR CONTROL: parent scaled (2, 1, 1) ×
        // child rotated 45° about Z — the composed columns' absolute
        // normalized dot is 3/5 = 0.6 BY CONSTRUCTION (the handoff's
        // analytic control; the original battery measured 2.31e-7
        // on an unsheared transform).
        let parent = super::local_transform_matrix(&[0.0; 3], &[0.0; 3], &[2.0, 1.0, 1.0]);
        let child = super::local_transform_matrix(
            &[0.0; 3],
            &[0.0, 0.0, std::f32::consts::FRAC_PI_4],
            &[1.0; 3],
        );
        let sheared = crate::math::mul(&parent, &child);
        let mut dot = 0.0;
        for (a, b) in sheared[0].iter().zip(&sheared[1]) {
            dot += a * b;
        }
        let norms = (sheared[0][0] * sheared[0][0]
            + sheared[0][1] * sheared[0][1]
            + sheared[0][2] * sheared[0][2])
            .sqrt()
            * (sheared[1][0] * sheared[1][0]
                + sheared[1][1] * sheared[1][1]
                + sheared[1][2] * sheared[1][2])
                .sqrt();
        let shear = (dot / norms).abs();
        assert!(
            (shear - 0.6).abs() < 1e-5,
            "the analytic shear control reads its constructed 0.6: {shear}"
        );
        // THE CONDITION TABLE (the determinant floor falsified): a
        // uniform 0.2 scale (det 0.008, condition 1) reconstructs
        // EXACTLY — the proposed 1e-2 floor would FALSELY REFUSE it;
        // a (1e-6, 1e6, 1) scale (det 1, condition 1e12) breaks the
        // reconstruction — the floor would FALSELY ADMIT it.
        let reconstruction = |parent_scale: [f32; 3]| -> (f32, f32) {
            let parent =
                super::local_transform_matrix(&[10.0, -5.0, 3.0], &[0.3, 0.4, 0.5], &parent_scale);
            let child =
                super::local_transform_matrix(&[1.25, 0.5, -1.5], &[0.2, 0.3, 0.4], &[1.0; 3]);
            let world = crate::math::mul(&parent, &child);
            // The reparent's arithmetic: local' = inverse(parent) ×
            // world — the analytic inverse of T·R·S.
            let rotation = crate::math::camera_rotation(0.4, 0.3, 0.5);
            let mut inverse = crate::math::identity();
            for column in 0..3 {
                for row in 0..3 {
                    inverse[column][row] = rotation[row][column] / parent_scale[row];
                }
            }
            let offset = [parent[3][0], parent[3][1], parent[3][2]];
            for row in 0..3usize {
                let mut back = 0.0;
                for (column, offset_axis) in inverse.iter().zip(offset) {
                    back += column[row] * offset_axis;
                }
                inverse[3][row] = -back;
            }
            let recovered = crate::math::mul(&inverse, &world);
            let (t, r, s) = decompose(&recovered);
            let world_error = (t[0] - 1.25)
                .abs()
                .max((t[1] - 0.5).abs())
                .max((t[2] + 1.5).abs());
            let scale_error = (s[0] - 1.0)
                .abs()
                .max((s[1] - 1.0).abs())
                .max((s[2] - 1.0).abs());
            // The ORIENTATION metric: the recovered rotation matrix
            // against the child's own (camera_rotation of its
            // [pitch, yaw, roll]), cell-max — independent of the
            // translation and scale metrics.
            let expected_rotation = crate::math::camera_rotation(0.3, 0.2, 0.4);
            let mut rotation_error = 0.0f32;
            for column in 0..3 {
                for row in 0..3 {
                    rotation_error =
                        rotation_error.max((r[column][row] - expected_rotation[column][row]).abs());
                }
            }
            (world_error.max(scale_error), rotation_error)
        };
        let (well_conditioned, well_rotation) = reconstruction([0.2, 0.2, 0.2]);
        assert!(
            well_conditioned < 1e-3 && well_rotation < 1e-2,
            "the well-conditioned uniform 0.2 (det 0.008, cond 1) reconstructs — the \
             1e-2 determinant floor FALSELY REFUSES it: {well_conditioned}, {well_rotation}"
        );
        let (badly_conditioned, badly_rotation) = reconstruction([1e-6, 1e6, 1.0]);
        println!(
            "TRS CONDITION TABLE: uniform-0.2 (det 0.008, cond 1) error \
             {well_conditioned:e} / rotation {well_rotation:e}; (1e-6, 1e6, 1) (det 1, \
             cond 1e12) error {badly_conditioned:e} / rotation {badly_rotation:e}"
        );
        // THE DEEP COMPOSE COSTS (p50 / p99): the matrix path at
        // depth 1..64, 256 samples each (the depth axis alone — no
        // width sweep in this battery).
        let mut costs = Vec::new();
        for depth in [1usize, 4, 16, 64] {
            let triples: Vec<([f32; 3], [f32; 3], [f32; 3])> = (0..depth)
                .map(|index| {
                    (
                        [index as f32 * 0.25, 0.0, 0.0],
                        if index == 0 {
                            [0.0, 0.1, 0.0]
                        } else {
                            [0.0; 3]
                        },
                        [1.0; 3],
                    )
                })
                .collect();
            let chain = trs_chain(&triples);
            let mut times = Vec::with_capacity(256);
            for _ in 0..256 {
                let sample = Instant::now();
                let _ = super::composed_world_transform_over(&chain, depth as u64, &trs_durable);
                times.push(sample.elapsed().as_nanos() as f32);
            }
            times.sort_by(|a, b| a.partial_cmp(b).unwrap());
            costs.push((depth, times[128], times[(256usize * 99).div_ceil(100) - 1]));
        }
        println!("TRS DEEP COSTS (p50/p99 ns): {costs:?}");
        assert!(
            costs
                .iter()
                .all(|(_, p50, p99)| { p50.is_finite() && p99.is_finite() && *p99 >= *p50 })
        );
    }

    /// MEASUREMENT (the staged TRS — CONTROLS, correctly named at
    /// the stage-2 remeasure): this battery's two original figures
    /// were flaws the handoff analysis confirmed — the "rotation"
    /// figure read the TRANSLATION column (an identity-rotation
    /// child: purely translation reconstruction) and the "shear"
    /// grid was an UNSHEARED control (two rotations + one diagonal
    /// scale retain orthogonal columns; the measured 2.31e-7 was
    /// numerical noise on a clean transform). Both are retained
    /// here AS CONTROLS under their true names; the CORRECTED
    /// decomposition measurements (independent orientation, scale
    /// and world errors; the analytic shear control; the
    /// condition-number table that falsifies the determinant floor)
    /// live in `p0e2_s2_the_corrected_trs_decomposition_measurements`
    /// below — the owner-decision package's evidence.
    #[test]
    fn p0e2_trs_the_measured_tolerance_proposals_and_compose_costs() {
        use std::time::Instant;
        let grid = |steps: usize| -> Vec<f32> {
            (0..steps)
                .map(|step| (step as f32) * (std::f32::consts::PI / 6.0) - std::f32::consts::PI)
                .collect()
        };
        // THE TRANSLATION-COLUMN CONTROL (renamed at the drift-check
        // landing, the DOCS-RECON residual the owner routed here):
        // parent rotations over the 30°-step grid (every axis), an
        // identity-rotation unit-scale child local; the world
        // composes, the analytic inverse (Rᵀ, −Rᵀ·t) returns it —
        // the residual reads only the TRANSLATION column
        // (recovered[3][axis]), the composition arithmetic's own
        // translation-reconstruction error (the rotation itself
        // returns by the exact transpose: zero rotation error by
        // construction; the independent orientation metric lives in
        // the stage-2 remeasure battery above).
        let mut round_trip_max = 0.0f32;
        let mut shear_max = 0.0f32;
        for yaw in grid(13) {
            for pitch in grid(13) {
                for roll in grid(13) {
                    let parent = super::local_transform_matrix(
                        &[10.0, -5.0, 3.0],
                        &[pitch, yaw, roll],
                        &[1.0; 3],
                    );
                    let child =
                        super::local_transform_matrix(&[1.25, 0.5, -1.5], &[0.0; 3], &[1.0; 3]);
                    let world = crate::math::mul(&parent, &child);
                    // The analytic inverse of the parent (a proper
                    // rotation + translation): Rᵀ, −Rᵀ·t.
                    let mut inverse = crate::math::identity();
                    for column in 0..3 {
                        for row in 0..3 {
                            inverse[column][row] = parent[row][column];
                        }
                    }
                    for row in 0..3 {
                        inverse[3][row] = -(parent[row][0] * parent[3][0]
                            + parent[row][1] * parent[3][1]
                            + parent[row][2] * parent[3][2]);
                    }
                    let recovered = crate::math::mul(&inverse, &world);
                    for axis in 0..3 {
                        let error = (recovered[3][axis] - child[3][axis]).abs();
                        round_trip_max = round_trip_max.max(error);
                    }
                    // THE UNSHEARED CONTROL (renamed at the
                    // drift-check landing, the DOCS-RECON residual
                    // the owner routed here): a parent rotation at
                    // unit scale × a rotated diagonal-scaled child —
                    // two rotations and one diagonal scale retain
                    // orthogonal columns in exact arithmetic, so the
                    // measured column-pair cosines are the
                    // orthogonality meter's floating-point noise on
                    // a clean transform, never shear (a true shear
                    // case is witnessed only in the stage-2
                    // remeasure battery above).
                    let scaled_child = super::local_transform_matrix(
                        &[0.0; 3],
                        &[pitch, yaw, roll],
                        &[2.0, 1.0, 0.5],
                    );
                    let sheared = crate::math::mul(&parent, &scaled_child);
                    for (a, b) in [(0, 1), (0, 2), (1, 2)] {
                        // The inner product over the two columns'
                        // paired rows (the affine w row contributes
                        // zeros to both — the linear part's own
                        // shape).
                        let mut dot = 0.0;
                        let mut na = 0.0;
                        let mut nb = 0.0;
                        for (ca, cb) in sheared[a].iter().zip(&sheared[b]) {
                            dot += ca * cb;
                            na += ca * ca;
                            nb += cb * cb;
                        }
                        let cosine = dot / (na * nb).sqrt();
                        shear_max = shear_max.max(cosine.abs());
                    }
                }
            }
        }
        // THE NEAR-SINGULARITY RECONSTRUCTION: a child scale product
        // approaching zero — the analytic inverse's reconstruction
        // error against the exact local, measured per power of two
        // (the PROPOSED near-singularity threshold is the product
        // where the error passes 1e-3).
        let mut near_singularity = Vec::new();
        for power in 0..24 {
            let factor = (0.5f32).powi(power);
            let parent = super::local_transform_matrix(
                &[1.0, 2.0, 3.0],
                &[0.3, 0.4, 0.5],
                &[factor, 1.0, 1.0],
            );
            let child = super::local_transform_matrix(&[0.5, 0.5, 0.5], &[0.0; 3], &[1.0; 3]);
            let world = crate::math::mul(&parent, &child);
            // The analytic inverse of T·R·S: (R S)⁻¹ = (1/s)·Rᵀ per
            // axis; the reconstruction error is the translation
            // residual.
            let rotation = crate::math::camera_rotation(0.4, 0.3, 0.5);
            let scale = [factor, 1.0, 1.0];
            let mut inverse = crate::math::identity();
            for column in 0..3 {
                for row in 0..3 {
                    inverse[column][row] = rotation[row][column] / scale[row];
                }
            }
            let offset = [parent[3][0], parent[3][1], parent[3][2]];
            let mut inverse_t = inverse;
            for row in 0..3 {
                let mut back = 0.0;
                for column in 0..3 {
                    back += inverse[column][row] * offset[column];
                }
                inverse_t[3][row] = -back;
            }
            let recovered = crate::math::mul(&inverse_t, &world);
            let mut error = 0.0f32;
            for axis in 0..3 {
                error = error.max((recovered[3][axis] - child[3][axis]).abs());
            }
            near_singularity.push((factor, error));
        }
        // THE DEEP/WIDE COMPOSE COSTS: the matrix path's per-compose
        // cost in chain depth (1..64) and the chain-sum's (the
        // fast path), medians over 256 samples each.
        let deep: Vec<usize> = vec![1, 4, 16, 64];
        let mut costs = Vec::new();
        for depth in deep {
            let triples: Vec<([f32; 3], [f32; 3], [f32; 3])> = (0..depth)
                .map(|index| {
                    (
                        [index as f32 * 0.25, 0.0, 0.0],
                        if index == 0 {
                            [0.0, 0.1, 0.0]
                        } else {
                            [0.0; 3]
                        },
                        [1.0; 3],
                    )
                })
                .collect();
            let chain = trs_chain(&triples);
            let samples = 256;
            let mut times = Vec::with_capacity(samples);
            for _ in 0..samples {
                let sample = Instant::now();
                let _ = super::composed_world_transform_over(&chain, depth as u64, &trs_durable);
                times.push(sample.elapsed().as_nanos() as f32);
            }
            times.sort_by(|a, b| a.partial_cmp(b).unwrap());
            costs.push((depth, times[samples / 2]));
        }
        println!(
            "TRS CONTROLS (correctly named at the drift-check landing; PROPOSED \
             tolerances never enforced here): translation-column residual \
             (identity-rotation control) max = {round_trip_max:e}, \
             unsheared-control orthogonality noise max = {shear_max:e}, \
             near-singularity (scale product, reconstruction error) = {near_singularity:?}, \
             deep compose medians_ns = {costs:?}"
        );
        assert!(
            round_trip_max.is_finite() && round_trip_max < 1.0,
            "the translation-column control stayed bounded: {round_trip_max}"
        );
        assert!(
            shear_max.is_finite() && shear_max < 1.0,
            "the unsheared control's orthogonality noise stayed bounded: {shear_max}"
        );
        assert!(costs.iter().all(|(_, cost)| cost.is_finite()));
    }

    // ═══════════════ D3 WAVE-2 (ee/d3-reconstruction) — the SCOPED
    // SAVED-TRANSFORM RECONSTRUCTION trial: the #327 measured rule's
    // matrix-recompute grammar executed in ISOLATION with an
    // INDEPENDENT COMPARATOR, over the owner's falsified-ratio case
    // list, against the LIVE doors WITHOUT touching them. The whole
    // block is diagnostic: it enforces NOTHING, changes no live
    // semantics (the production reparent in service/edits.rs stays
    // byte-identical at this head — diff-proven), and introduces no
    // new cutoff (the 1e-3 anchor is #327's measured corridor's own
    // continuity — the ratified per-axis class's magnitude, DECISIONS
    // D3-REPARENT-DIAGNOSTICS lines 9495-9523). ═══════════════

    /// The trial anchor: 1e-3 on the three DIMENSIONLESS legs
    /// (normalized-column orientation cell-max, per-axis RELATIVE
    /// column-norm scale error, per-pair normalized column-dot shear
    /// divergence) + the ratified per-axis 1e-3 position class for
    /// the fourth leg. #327's measured support: every legitimate
    /// class reads ≤ 1.7881393e-7, the broken class ≥ 9.85e-2 — the
    /// corridor [1.79e-7, 9.85e-2] carries ANY anchor inside it; 1e-3
    /// introduces no new number. DIAGNOSTIC ONLY — nothing enforced.
    const D3REC_ANCHOR: f32 = 1e-3;

    /// The work-vs-population tally: which ids had their TRANSFORM
    /// composed (the effective closure's own calls — the reconstruction
    ///'s actual arithmetic scope), how many enumeration passes and
    /// parent-field reads the member scan cost (the production door's
    /// own `subtree_members` shape — a scan touches parent EDGES,
    /// never transforms), and the touched set itself for the
    /// membership assertions.
    #[derive(Default)]
    struct D3RecTally {
        touched_order: Vec<u64>,
        unique_touched: Vec<u64>,
        scan_passes: usize,
        parent_field_reads: usize,
    }

    impl D3RecTally {
        fn touch(&mut self, id: u64) {
            self.touched_order.push(id);
            if !self.unique_touched.contains(&id) {
                self.unique_touched.push(id);
            }
        }

        fn unique_touched(&self) -> &[u64] {
            &self.unique_touched
        }
    }

    /// One subtree member's saved-form reconstruction figures — the
    /// measured rule's comparison unit: the rebuilt chord
    /// P_q·rebuilt·D(m) against the original W·D(m), SAME-FRAME.
    /// `position_rel` divides each axis by max(|orig|, |rebuilt|) —
    /// the TRIAL's measurement of the relative position shape (#327
    /// left the rule's position bound open: relative vs
    /// coordinate-scoped absolute; both forms ride here, neither is
    /// proposed for enforcement).
    struct D3RecMember {
        member: u64,
        position_abs: f32,
        position_rel: f32,
        orientation: f32,
        scale_abs: f32,
        scale_rel: f32,
        shear: f32,
        winding_ok: bool,
        rebuilt_chord: crate::math::Mat4,
        original_chord: crate::math::Mat4,
    }

    /// The reconstruction outcome: the whole trial unit for one case —
    /// the original world, the new parent's world, the saved-form
    /// rebuilt local, the candidate local's own shear, the winding
    /// check, and one figure set per subtree member.
    struct D3RecOutcome {
        world: crate::math::Mat4,
        parent_q: crate::math::Mat4,
        rebuilt: crate::math::Mat4,
        local_shear: f32,
        winding_ok: bool,
        members: Vec<D3RecMember>,
    }

    /// One spec row: (name, parent spec index or None for a root,
    /// translation, rotation, scale) — the scene-row unit every trial
    /// builder and the verdict matrix share (the alias keeps the row
    /// shape in ONE place).
    type D3RecSpecRow = (&'static str, Option<usize>, [f32; 3], [f32; 3], [f32; 3]);

    /// A hand-built trial scene: ids 1..n in spec order, explicit
    /// parent edges (the trial rows parent the reparented child under
    /// a SECOND root, which the linear chain form cannot express).
    fn d3rec_scene(spec: &[D3RecSpecRow]) -> Vec<SceneObject> {
        spec.iter()
            .enumerate()
            .map(
                |(index, (name, parent, translation, rotation, scale))| SceneObject {
                    id: 1 + index as u64,
                    name: (*name).to_owned(),
                    translation: *translation,
                    rotation: *rotation,
                    scale: *scale,
                    parent: parent.map(|parent| parent as u64 + 1),
                    ..SceneObject::default()
                },
            )
            .collect()
    }

    /// THE ISOLATED SAVED-FORM RECONSTRUCTION (the measured rule's own
    /// grammar, DECISIONS #327 lines 9495-9523, executed over a scene
    /// collection): W = the reparented object's composed old world
    /// (the staged matrix seam, root-first — the old chain may itself
    /// be a root chain), the candidate local L′ = P_q⁻¹·W under the
    /// analytic inverse, the ACTUAL saved-form decomposition
    /// (`trs_decompose_to_stored` — signed column-norm scales under
    /// the determinant-sign winding, the YXZ-principal Euler pair)
    /// rebuilt through `local_transform_matrix`, the rebuilt chord
    /// P_q·rebuilt·D(m) against W·D(m) for EVERY member of the
    /// affected subtree (the production door's own member set — the
    /// descendant chord D(m) is the product of the members' ORIGINAL
    /// locals below the reparented child, fixed-order
    /// left-associative). The new parent is a ROOT (the study's
    /// single-link P_q grammar — a chained new parent would need the
    /// composed world's own inverse, a different seam). Returns
    /// `None` when a DOOR parity precondition fails (a zero scale
    /// axis up the reparented object's or the new parent's chain —
    /// the production singular-parent refusal fires UPSTREAM of any
    /// matrix recompute, so the harness never invents a winding for a
    /// singular chain); panics with a named message on a corrupt
    /// trial scene (the study's diagnostic law — never launders a
    /// broken input into figures). The tally instruments every
    /// transform composition: the reconstruction's arithmetic scope is
    /// exactly the two parent chains plus the subtree — unrelated
    /// scene data is enumerated (parent edges only, the door's own
    /// scan shape), never composed.
    fn d3rec_reconstruct(
        objects: &[SceneObject],
        id: u64,
        new_parent: Option<u64>,
        tally: &mut D3RecTally,
    ) -> Option<D3RecOutcome> {
        objects
            .iter()
            .find(|object| object.id == id)
            .expect("the trial scene holds the reparented object");
        // The door-parity precondition: BOTH composed winding signs
        // must be non-zero (the singular-parent refusal door's own
        // condition) — the production singular refusal fires before
        // any matrix recompute could run, so a singular chain here
        // names a door ordering fact, never a reconstruction input.
        for chain_id in [id, new_parent?].into_iter() {
            match super::composed_winding_sign(objects, chain_id, &trs_durable) {
                Some(0) => return None,
                Some(_) => {}
                None => panic!("the trial chain composes (the forest law)"),
            }
        }
        let parent_object = match new_parent {
            None => unreachable!("the parity walk above returned for None"),
            Some(new_parent) => objects
                .iter()
                .find(|object| object.id == new_parent)
                .expect("the trial scene holds the new parent"),
        };
        d3rec_requires(
            parent_object.parent.is_none(),
            "the trial rows keep the new parent a root — the study's \
             single-link P_q grammar (a chained new parent would need the \
             composed world's own inverse, a different seam)",
        );
        {
            // The seam's effective hook is an `Fn` bound — the
            // recording goes through a RefCell (the closure stays
            // Fn; the tally folds the recorded ids in after the
            // walk, fixed order).
            let recorded = std::cell::RefCell::new(Vec::new());
            let eff = |queried: &SceneObject| {
                recorded.borrow_mut().push(queried.id);
                trs_durable(queried)
            };
            // The original world W over the staged matrix seam
            // (the translation-only fast path and the root-first
            // matrix path are the seam's own — one arithmetic
            // class with every future consumer).
            let world = super::composed_world_transform_over(objects, id, &eff)
                .expect("the forest law composes the old world");
            for recorded_id in recorded.borrow().iter() {
                tally.touch(*recorded_id);
            }
            tally.touch(parent_object.id);
            let (pq_t, pq_r, pq_s) = trs_durable(parent_object);
            let parent_q = super::local_transform_matrix(&pq_t, &pq_r, &pq_s);
            // The candidate: L′ = P_q⁻¹·W (the matrix-recompute
            // stage's own arithmetic — the study's analytic
            // inverse of one T·R·S).
            let inverse = trs_inverse(&pq_t, &pq_r, &pq_s);
            let local_prime = crate::math::mul(&inverse, &world);
            let local_shear = trs_shear_of(&local_prime);
            let (stored_t, stored_euler, stored_scale, _) = trs_decompose_to_stored(&local_prime);
            let rebuilt = super::local_transform_matrix(&stored_t, &stored_euler, &stored_scale);
            // The sign-winding re-proof THROUGH the reconstruction:
            // the saved-form's winding rule (exactly one negative
            // axis on a reflected local) must preserve the
            // candidate's determinant sign bit-for-bit.
            let winding_ok =
                scale_safe_winding(&local_prime).signum() == scale_safe_winding(&rebuilt).signum();
            // The member set: the production door's own adoption
            // shape (each pass adopts the children of the adopted;
            // id-sorted document order — deterministic), tallied.
            let mut members = vec![id];
            loop {
                tally.scan_passes += 1;
                let mut adopted = false;
                for scanned in objects {
                    tally.parent_field_reads += 1;
                    if let Some(parent) = scanned.parent
                        && members.contains(&parent)
                        && !members.contains(&scanned.id)
                    {
                        members.push(scanned.id);
                        adopted = true;
                    }
                }
                if !adopted {
                    break;
                }
            }
            // Per member: the descendant chord D(m) (the original
            // locals below the reparented child, child-first
            // product), both chords, and the four figures plus the
            // position forms.
            let mut figure_sets = Vec::with_capacity(members.len());
            for member in &members {
                // The path child→member, collected member-first,
                // then reversed to the child-first product order.
                let mut path = Vec::new();
                let mut current = *member;
                while current != id {
                    let link = objects
                        .iter()
                        .find(|object| object.id == current)
                        .expect("the subtree member composes");
                    path.push(link);
                    current = link.parent.expect("the member's chain reaches the child");
                }
                path.reverse();
                let mut descendant = crate::math::identity();
                for link in &path {
                    tally.touch(link.id);
                    let local = super::local_transform_matrix(
                        &link.translation,
                        &link.rotation,
                        &link.scale,
                    );
                    descendant = crate::math::mul(&descendant, &local);
                }
                let original_chord = crate::math::mul(&world, &descendant);
                let rebuilt_chord =
                    crate::math::mul(&crate::math::mul(&parent_q, &rebuilt), &descendant);
                let column =
                    |m: &crate::math::Mat4, index: usize| [m[index][0], m[index][1], m[index][2]];
                let position_abs = (0..3)
                    .map(|axis| (rebuilt_chord[3][axis] - original_chord[3][axis]).abs())
                    .fold(0.0f32, f32::max);
                let position_rel = (0..3)
                    .map(|axis| {
                        let delta = (rebuilt_chord[3][axis] - original_chord[3][axis]).abs();
                        let magnitude = original_chord[3][axis]
                            .abs()
                            .max(rebuilt_chord[3][axis].abs())
                            .max(f32::MIN_POSITIVE);
                        delta / magnitude
                    })
                    .fold(0.0f32, f32::max);
                let mut scale_abs = 0.0f32;
                let mut scale_rel = 0.0f32;
                for index in 0..3 {
                    let rebuilt_norm = scale_safe_norm(&column(&rebuilt_chord, index));
                    let world_norm = scale_safe_norm(&column(&original_chord, index));
                    let delta = (rebuilt_norm - world_norm).abs();
                    scale_abs = scale_abs.max(delta);
                    scale_rel = scale_rel.max(delta / world_norm.max(f32::MIN_POSITIVE));
                }
                figure_sets.push(D3RecMember {
                    member: *member,
                    position_abs,
                    position_rel,
                    orientation: trs_cell_max(
                        &trs_normalize_columns(&rebuilt_chord),
                        &trs_normalize_columns(&original_chord),
                    ),
                    scale_abs,
                    scale_rel,
                    shear: trs_world_shear_between(&rebuilt_chord, &original_chord),
                    winding_ok,
                    rebuilt_chord,
                    original_chord,
                });
            }
            Some(D3RecOutcome {
                world,
                parent_q,
                rebuilt,
                local_shear,
                winding_ok,
                members: figure_sets,
            })
        }
    }

    /// Small local assert (the message names the trial precondition).
    fn d3rec_requires(condition: bool, message: &str) {
        assert!(condition, "D3REC precondition: {message}");
    }

    /// The bound verdict for one member under the trial anchor: each
    /// dimensionless leg against 1e-3, the position leg in BOTH forms
    /// (the ratified per-axis absolute class and the trial's relative
    /// measurement). Returns the failing legs (empty = under the
    /// anchor on every leg) — the false-refusal analysis reads this
    /// against the door's own verdict, never instead of it.
    fn d3rec_bound_verdict(member: &D3RecMember) -> Vec<&'static str> {
        let mut failing = Vec::new();
        if member.orientation > D3REC_ANCHOR {
            failing.push("orientation");
        }
        if member.scale_rel > D3REC_ANCHOR {
            failing.push("scale");
        }
        if member.shear > D3REC_ANCHOR {
            failing.push("shear");
        }
        if member.position_abs > D3REC_ANCHOR {
            failing.push("position-absolute");
        }
        if member.position_rel > D3REC_ANCHOR {
            failing.push("position-relative");
        }
        failing
    }

    /// THE INDEPENDENT COMPARATOR (leg one): a SECOND implementation of
    /// the same four figures by DIFFERENT arithmetic — orientation by
    /// the FROBENIUS norm of the normalized-column difference (an
    /// ℓ2 aggregation against the primary's ℓ∞ cell-max, bounded by
    /// the two norms' own inequality cellmax ≤ fro ≤ 3·cellmax), scale
    /// by the raw-dot column norms (the primary's max-abs-first form
    /// against this direct form — the safe-range assertion below names
    /// the bound where the direct squares cannot overflow: entries up
    /// to 1e18 square to 1e36 against f32's 3.4e38 range), and shear
    /// by the unit-vector DISTANCE identity cos = 1 − ‖u−v‖²/2 (the
    /// primary's dot-product cosine against this distance route — two
    /// independent trigonometric-free paths to the same cosine). The
    /// comparator exists to catch a methodology fork in the primary
    /// path (the #327 record's own cautionary tale: the tree carried
    /// TWO shear forms and the pin caught the divergence) — agreement
    /// within the stated tolerances is the leg's contract.
    fn d3rec_second_pass(rebuilt: &crate::math::Mat4, original: &crate::math::Mat4) -> [f32; 4] {
        let column = |m: &crate::math::Mat4, index: usize| [m[index][0], m[index][1], m[index][2]];
        let raw_norm = |vector: &[f32; 3]| {
            for value in vector {
                d3rec_requires(
                    value.is_finite() && value.abs() <= 1e18,
                    "the second pass's raw-dot norms are range-guarded (squares up to \
                     1e36 against f32's range)",
                );
            }
            (vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]).sqrt()
        };
        // The orientation: Frobenius over the normalized-column pair.
        let normalized = |m: &crate::math::Mat4| {
            let mut normalized = crate::math::identity();
            for (index, normalized_column) in normalized.iter_mut().enumerate().take(3) {
                let vector = column(m, index);
                let norm = raw_norm(&vector);
                d3rec_requires(norm > 0.0, "the trial columns are non-degenerate");
                for row in 0..3 {
                    normalized_column[row] = vector[row] / norm;
                }
            }
            normalized
        };
        let rebuilt_normalized = normalized(rebuilt);
        let original_normalized = normalized(original);
        let mut frobenius = 0.0f32;
        for index in 0..3 {
            for row in 0..3 {
                let delta = rebuilt_normalized[index][row] - original_normalized[index][row];
                frobenius += delta * delta;
            }
        }
        let orientation = frobenius.sqrt();
        // The position: the per-axis loop (the primary's own semantics,
        // this module's own code).
        let mut position = 0.0f32;
        for axis in 0..3 {
            position = position.max((rebuilt[3][axis] - original[3][axis]).abs());
        }
        // The scale: the raw-dot relative norms.
        let mut scale_rel = 0.0f32;
        for index in 0..3 {
            let rebuilt_norm = raw_norm(&column(rebuilt, index));
            let original_norm = raw_norm(&column(original, index));
            let delta = (rebuilt_norm - original_norm).abs();
            scale_rel = scale_rel.max(delta / original_norm.max(f32::MIN_POSITIVE));
        }
        // The shear: the distance-identity cosines, per pair.
        let unit = |m: &crate::math::Mat4, index: usize| {
            let vector = column(m, index);
            let norm = raw_norm(&vector);
            [vector[0] / norm, vector[1] / norm, vector[2] / norm]
        };
        let cosine_distance = |a: &[f32; 3], b: &[f32; 3]| {
            let mut squared = 0.0f32;
            for axis in 0..3 {
                let delta = a[axis] - b[axis];
                squared += delta * delta;
            }
            1.0 - 0.5 * squared
        };
        let mut shear = 0.0f32;
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            let rebuilt_cos = cosine_distance(&unit(rebuilt, i), &unit(rebuilt, j));
            let original_cos = cosine_distance(&unit(original, i), &unit(original, j));
            shear = shear.max((rebuilt_cos - original_cos).abs());
        }
        [position, orientation, scale_rel, shear]
    }

    /// THE INDEPENDENT COMPARATOR (leg two): the CLOSED-FORM WORLD
    /// chain of the sheared class — every figure derived from the
    /// construction's own parameters through the house's bit-portable
    /// pair, sharing NO matrix arithmetic with the measured path. The
    /// chain, exact for this family (old parent unit, new parent
    /// (R,1,1), child roll θ): the candidate's columns
    /// col0 = (cosθ/R, sinθ), col1 = (−sinθ/R, cosθ) with norms
    /// n0, n1; the YXZ extraction of the stored rotation reads
    /// pitch = yaw = 0 exactly (the z column is untouched) and the
    /// roll ρ = atan2(sinθ/n0, cosθ/n1) — the EXTRACTION's own
    /// formula, NOT the local shear s (the shear carries the
    /// (1 − 1/R²) column-dot factor the Euler roll does not — the two
    /// differ by 1% at ratio 10, measured); the rebuilt world's
    /// columns are then (R·cosρ·n0, sinρ·n0) and (−R·sinρ·n1,
    /// cosρ·n1), against the original (cosθ, sinθ) and (−sinθ, cosθ)
    /// — orientation = the normalized-column cell-max, scale = the
    /// per-axis column-norm error, swing(r) = r·‖rebuilt col1 −
    /// original col1‖. The measured path and this chain differ only
    /// by accumulation order (~1e-7 at these cells); the call sites'
    /// tolerances carry 100× room — enough to catch any methodology
    /// fork (the wrong variable, the wrong frame, an order of
    /// magnitude wrong: this lane's own first misread of the law
    /// measured exactly such a fork, three orders off), never an ulp
    /// chase.
    fn d3rec_analytic_roll_law(ratio: f32, theta: f32, radius: Option<f32>) -> [f32; 3] {
        let (sin_theta, cos_theta) = engine_core::sin_cos(theta);
        // The candidate's columns and norms (the det = 1/R > 0: no
        // reflection in this family — the signed-scale winding never
        // fires).
        let col0 = [cos_theta / ratio, sin_theta];
        let col1 = [-sin_theta / ratio, cos_theta];
        let norm0 = engine_core::hypot(col0[0], col0[1]);
        let norm1 = engine_core::hypot(col1[0], col1[1]);
        // The extraction's roll (the family's exact pitch = yaw = 0).
        let (sin_rho, cos_rho) =
            engine_core::sin_cos(engine_core::atan2(sin_theta / norm0, cos_theta / norm1));
        // The rebuilt world's columns (P_q = diag(R,1,1) over the
        // saved form (n0, n1, 1) at roll ρ) and the original's.
        let rebuilt_col0 = [ratio * cos_rho * norm0, sin_rho * norm0];
        let rebuilt_col1 = [-ratio * sin_rho * norm1, cos_rho * norm1];
        let original_col0 = [cos_theta, sin_theta];
        let original_col1 = [-sin_theta, cos_theta];
        // The orientation: the normalized-column cell-max over both
        // columns (the z column is ẑ on both sides — zero delta).
        let rebuilt_col0_norm = engine_core::hypot(rebuilt_col0[0], rebuilt_col0[1]);
        let rebuilt_col1_norm = engine_core::hypot(rebuilt_col1[0], rebuilt_col1[1]);
        let original_col0_norm = engine_core::hypot(original_col0[0], original_col0[1]);
        let original_col1_norm = engine_core::hypot(original_col1[0], original_col1[1]);
        let mut orientation = 0.0f32;
        for (rebuilt_column, original_column, rebuilt_norm, original_norm) in [
            (
                rebuilt_col0,
                original_col0,
                rebuilt_col0_norm,
                original_col0_norm,
            ),
            (
                rebuilt_col1,
                original_col1,
                rebuilt_col1_norm,
                original_col1_norm,
            ),
        ] {
            for axis in 0..2 {
                let delta = (rebuilt_column[axis] / rebuilt_norm
                    - original_column[axis] / original_norm)
                    .abs();
                orientation = orientation.max(delta);
            }
        }
        // The scale: the per-axis column-norm error (the z axis reads
        // 1 against 1 — zero).
        let scale_abs = (rebuilt_col0_norm - original_col0_norm)
            .abs()
            .max((rebuilt_col1_norm - original_col1_norm).abs());
        // The swing: the Y-offset chord's translation delta.
        let swing = match radius {
            None => 0.0,
            Some(radius) => {
                let dx = rebuilt_col1[0] - original_col1[0];
                let dy = rebuilt_col1[1] - original_col1[1];
                radius * engine_core::hypot(dx, dy)
            }
        };
        [orientation, scale_abs, swing]
    }

    /// The EXACT closed-form local shear of the sheared class's
    /// candidate — the stronger form of the θR idealization (the
    /// idealization carries a systematic (1 − 1/R²) correction that
    /// reads −1% at ratio 10, the study's own grid rows showing it:
    /// "x = 1e-3 → ori 9.9e-4", not 1.0e-3). L′ = diag(1/R, 1, 1)·
    /// Rz(θ): col0 = (cosθ/R, sinθ, 0), col1 = (−sinθ/R, cosθ, 0),
    /// col2 = ẑ — the (0,2) and (1,2) pairs read exactly 0 and the
    /// (0,1) pair reads sinθ·cosθ·(1 − 1/R²) over the two column
    /// norms. The comparator's own derivation — sharing no arithmetic
    /// with the matrix path.
    fn d3rec_analytic_local_shear(ratio: f32, theta: f32) -> f32 {
        let (sin_theta, cos_theta) = engine_core::sin_cos(theta);
        let inverse_ratio_squared = 1.0 / (ratio * ratio);
        let numerator = (sin_theta * cos_theta * (1.0 - inverse_ratio_squared)).abs();
        let col0 = (cos_theta / ratio * (cos_theta / ratio) + sin_theta * sin_theta).sqrt();
        let col1 = (sin_theta / ratio * (sin_theta / ratio) + cos_theta * cos_theta).sqrt();
        numerator / (col0 * col1)
    }

    /// The verdict matrix's row: one case of the owner's list — the
    /// scenes, the op under test, and the EXPECTED classification the
    /// battery pins (the trial's return-for-review contract: a future
    /// head that moves a verdict fails here by name).
    struct D3RecRow {
        name: &'static str,
        /// The scene: one [`D3RecSpecRow`] per object.
        spec: Vec<D3RecSpecRow>,
        /// The reparented object's spec index and the new parent's.
        reparent: (usize, usize),
        /// The grandchild's spec index when the row carries one (the
        /// member-set leg reads it by id).
        grandchild: Option<usize>,
        /// The expected door verdict (the LIVE op's acceptance — the
        /// translation-only world model's own verdict, never the
        /// reconstruction's).
        door_accepts: bool,
        /// The expected reconstruction verdict under the anchor on the
        /// DIMENSIONLESS legs (orientation/scale/shear) — the
        /// position legs are classified separately (the absolute class
        /// is #327's recorded units-dependent finding, measured below).
        dimensionless_ok: bool,
        /// The expected position-class reading: "exact" (within the
        /// ratified absolute class), "artifact" (the absolute class
        /// fires on a dimensionless-clean construction — the recorded
        /// ulp-of-coordinates finding; the relative form must pass),
        /// or "macro" (a real displacement the translation-only door
        /// cannot see — the descendant-scope leg's teeth).
        position_class: &'static str,
        /// The analytic x-law confirmation for the sheared class
        /// (θ·R), when the row carries one.
        analytic: Option<(f32, f32, Option<f32>)>,
    }

    /// The case-list rows (the owner's charter list, digit-for-digit
    /// where the #327 record pins them): scale-1000; the offset
    /// grandchild (the 0.5-on-Y case); clean reflections (plain and
    /// nested); quarter turns (plain and anisotropic); gimbal
    /// configurations; large translations (the k = 2⁴⁰ unit arm and
    /// the author1-d cancellation class); near-threshold cells
    /// straddling x = 1e-3; deeply nested mixed scales.
    fn d3rec_case_rows() -> Vec<D3RecRow> {
        let mut rows: Vec<D3RecRow> = Vec::with_capacity(21);
        // Row 1 — the owner's witness: scale-1000 parent, child roll
        // 1e-5. The translation-only door sees ZERO position error and
        // accepts; the reconstruction sees ori 0.995 / scale 9.05 and
        // refuses — the true catch (the damage is real: the x-law
        // confirms), the door's blindness is the wave-2 lane's reason
        // to exist.
        rows.push(D3RecRow {
            name: "scale-1000-owner-witness",
            spec: vec![
                ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "NewParent",
                    None,
                    [10.0, -5.0, 3.0],
                    [0.0; 3],
                    [1000.0, 1.0, 1.0],
                ),
                (
                    "Child",
                    Some(0),
                    [1.25, 0.5, -1.5],
                    [0.0, 0.0, 1e-5],
                    [1.0; 3],
                ),
            ],
            reparent: (2, 1),
            grandchild: None,
            door_accepts: true,
            dimensionless_ok: false,
            position_class: "exact",
            analytic: Some((1000.0, 1e-5, None)),
        });
        // Row 2 — the offset grandchild, 0.5 on Y (the owner's Windows
        // rerun cell): the child's own position error is ZERO; the
        // Y-offset member swings 4.999495 world-units through the
        // rebuilt chord — the translation-only door measures ZERO for
        // every member and accepts; the reconstruction's member set
        // catches the macro displacement.
        rows.push(D3RecRow {
            name: "offset-grandchild-Y",
            spec: vec![
                ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "NewParent",
                    None,
                    [10.0, -5.0, 3.0],
                    [0.0; 3],
                    [1000.0, 1.0, 1.0],
                ),
                (
                    "Child",
                    Some(0),
                    [1.25, 0.5, -1.5],
                    [0.0, 0.0, 1e-5],
                    [1.0; 3],
                ),
                ("Grandchild", Some(2), [0.0, 0.5, 0.0], [0.0; 3], [1.0; 3]),
            ],
            reparent: (2, 1),
            grandchild: Some(3),
            door_accepts: true,
            dimensionless_ok: false,
            position_class: "macro",
            analytic: Some((1000.0, 1e-5, Some(0.5))),
        });
        // Row 3 — the X-offset grandchild (the column-0 law's control):
        // the position stays exact while the linear breakage compounds
        // verbatim — the dimensionless legs catch what the position
        // leg would miss.
        rows.push(D3RecRow {
            name: "offset-grandchild-X",
            spec: vec![
                ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "NewParent",
                    None,
                    [10.0, -5.0, 3.0],
                    [0.0; 3],
                    [1000.0, 1.0, 1.0],
                ),
                (
                    "Child",
                    Some(0),
                    [1.25, 0.5, -1.5],
                    [0.0, 0.0, 1e-5],
                    [1.0; 3],
                ),
                ("Grandchild", Some(2), [0.5, 0.0, 0.0], [0.0; 3], [1.0; 3]),
            ],
            reparent: (2, 1),
            grandchild: Some(3),
            door_accepts: true,
            dimensionless_ok: false,
            position_class: "exact",
            analytic: Some((1000.0, 1e-5, None)),
        });
        // Row 4 — the clean reflection: the sign must SURVIVE the
        // signed scale and the world survive the storage round trip
        // (measured EXACTLY 0 on the dimensionless legs — #327's
        // corridor). Not a false refusal: both verdicts accept.
        rows.push(D3RecRow {
            name: "clean-reflection",
            spec: vec![
                ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "NewParent",
                    None,
                    [10.0, -5.0, 3.0],
                    [0.0; 3],
                    [-2.0, 1.0, 1.0],
                ),
                ("Child", Some(0), [1.25, 0.5, -1.5], [0.0; 3], [1.0; 3]),
            ],
            reparent: (2, 1),
            grandchild: None,
            door_accepts: true,
            dimensionless_ok: true,
            position_class: "exact",
            analytic: None,
        });
        // Row 5 — the nested reflection: a mirrored grandchild under
        // the reparented child (the winding composes to +1 — the door's
        // sign rule and the reconstruction's winding check must agree;
        // the descendant keeps its own locals verbatim).
        rows.push(D3RecRow {
            name: "nested-reflection",
            spec: vec![
                ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "NewParent",
                    None,
                    [10.0, -5.0, 3.0],
                    [0.0; 3],
                    [-2.0, 1.0, 1.0],
                ),
                ("Child", Some(0), [1.25, 0.5, -1.5], [0.0; 3], [1.0; 3]),
                (
                    "Mirror",
                    Some(2),
                    [0.5, 0.0, 0.0],
                    [0.0; 3],
                    [-1.0, 1.0, 1.0],
                ),
            ],
            reparent: (2, 1),
            grandchild: Some(3),
            door_accepts: true,
            dimensionless_ok: true,
            position_class: "exact",
            analytic: None,
        });
        // Row 6 — the quarter turn: exactly representable, measured
        // EXACTLY 0 (#327's corridor).
        rows.push(D3RecRow {
            name: "quarter-turn",
            spec: vec![
                ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "NewParent",
                    None,
                    [10.0, -5.0, 3.0],
                    [0.0, std::f32::consts::FRAC_PI_2, 0.0],
                    [1.0; 3],
                ),
                ("Child", Some(0), [1.25, 0.5, -1.5], [0.0; 3], [1.0; 3]),
            ],
            reparent: (2, 1),
            grandchild: None,
            door_accepts: true,
            dimensionless_ok: true,
            position_class: "exact",
            analytic: None,
        });
        // Row 7 — the quarter turn under an anisotropic (2,1,1) parent:
        // the representability probe at the corridor's edge — the
        // candidate stays exactly decomposable (the column norms are
        // the axis scales, the rotation proper), expected at the noise
        // floor. (The (2,1,1)×45° BROKEN boundary stays pinned by the
        // #327 battery itself; this row measures the legitimate side of
        // the same family.)
        rows.push(D3RecRow {
            name: "quarter-turn-anisotropic",
            spec: vec![
                ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "NewParent",
                    None,
                    [10.0, -5.0, 3.0],
                    [0.0, std::f32::consts::FRAC_PI_2, 0.0],
                    [2.0, 1.0, 1.0],
                ),
                ("Child", Some(0), [1.25, 0.5, -1.5], [0.0; 3], [1.0; 3]),
            ],
            reparent: (2, 1),
            grandchild: None,
            door_accepts: true,
            dimensionless_ok: true,
            position_class: "exact",
            analytic: None,
        });
        // Rows 8-13 — the gimbal configurations: the child's pitch at
        // the actual singularities ±π/2 and their 1e-3 and 2e-3
        // neighbours on BOTH sides (the pole CROSSINGS are the wave-2
        // extension — #327 measured the inside neighbours only; the
        // antipodal Euler identity (yaw, pitch, roll) ≡ (yaw+π, π−pitch,
        // roll+π) must carry the reconstruction through the pole at the
        // same noise floor).
        for (name, pitch) in [
            ("gimbal-pitch-plus-half-pi", std::f32::consts::FRAC_PI_2),
            ("gimbal-pitch-minus-half-pi", -std::f32::consts::FRAC_PI_2),
            (
                "gimbal-pitch-plus-half-pi-minus-1e-3",
                std::f32::consts::FRAC_PI_2 - 1e-3,
            ),
            (
                "gimbal-pitch-minus-half-pi-plus-1e-3",
                -std::f32::consts::FRAC_PI_2 + 1e-3,
            ),
            (
                "gimbal-pitch-plus-half-pi-plus-1e-3",
                std::f32::consts::FRAC_PI_2 + 1e-3,
            ),
            (
                "gimbal-pitch-plus-half-pi-plus-2e-3",
                std::f32::consts::FRAC_PI_2 + 2e-3,
            ),
        ] {
            rows.push(D3RecRow {
                name,
                spec: vec![
                    ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    ("NewParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    (
                        "Child",
                        Some(0),
                        [1.25, 0.5, -1.5],
                        [pitch, 0.3, 0.4],
                        [1.0; 3],
                    ),
                ],
                reparent: (2, 1),
                grandchild: None,
                door_accepts: true,
                dimensionless_ok: true,
                position_class: "exact",
                analytic: None,
            });
        }
        // Row 14 — the near-threshold cells straddling x = 1e-3 at
        // three ratios (the study's grid row x = 1e-3 IS the admitted
        // damage ceiling: ori 9.9e-4 sits BELOW the anchor); the
        // 1.1e-3 and 2e-3 cells sit ABOVE it and refuse. The x-law
        // confirms each cell's reading — the anchor's own positioning,
        // measured, never proposed.
        for (name, ratio, theta) in [
            ("near-x-1e-3-ratio-10", 10.0f32, 1e-5),
            ("near-x-1e-3-ratio-100", 100.0, 1e-7),
            ("near-x-1e-3-ratio-1000", 1000.0, 1e-9),
            ("near-x-1.1e-3-ratio-1000", 1000.0, 1.1e-9),
            ("near-x-2e-3-ratio-1000", 1000.0, 2e-9),
        ] {
            // The expected dimensionless verdict comes from the SAME
            // closed-form law the comparator leg rides (the measured
            // reading is confirmed against it separately — the row's
            // own classification contract).
            let predicted_orientation = d3rec_analytic_roll_law(ratio, theta, None)[0];
            rows.push(D3RecRow {
                name,
                spec: vec![
                    ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    (
                        "NewParent",
                        None,
                        [10.0, -5.0, 3.0],
                        [0.0; 3],
                        [ratio, 1.0, 1.0],
                    ),
                    (
                        "Child",
                        Some(0),
                        [1.25, 0.5, -1.5],
                        [0.0, 0.0, theta],
                        [1.0; 3],
                    ),
                ],
                reparent: (2, 1),
                grandchild: None,
                door_accepts: true,
                dimensionless_ok: predicted_orientation <= D3REC_ANCHOR,
                position_class: "exact",
                analytic: Some((ratio, theta, None)),
            });
        }
        // Row 15 — the deeply nested mixed scales: the reparented
        // child carries a four-link forked ladder below it (LinkX and
        // LinkY branches, each one link deep past the fork; mixed
        // non-uniform scales, rotations, translation offsets — the
        // member set's depth legs) — the X-offset leaves stay
        // position-exact (the column-0 law), the Y-offset leaves swing
        // macroscopically, and the linear legs compound.
        rows.push(D3RecRow {
            name: "deep-nested-mixed-scales",
            spec: vec![
                ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "NewParent",
                    None,
                    [10.0, -5.0, 3.0],
                    [0.0; 3],
                    [1000.0, 1.0, 1.0],
                ),
                (
                    "Child",
                    Some(0),
                    [1.25, 0.5, -1.5],
                    [0.0, 0.0, 1e-5],
                    [1.0; 3],
                ),
                (
                    "LinkA",
                    Some(2),
                    [0.5, 0.0, 0.0],
                    [0.1, 0.0, 0.0],
                    [2.0, 1.0, 1.0],
                ),
                (
                    "LinkB",
                    Some(3),
                    [0.25, 0.0, 0.0],
                    [0.0, -0.2, 0.0],
                    [1.0, 2.0, 1.0],
                ),
                (
                    "LeafY",
                    Some(4),
                    [0.0, 0.5, 0.0],
                    [0.0, 0.0, 0.0],
                    [1.0, 1.0, 2.0],
                ),
            ],
            reparent: (2, 1),
            grandchild: Some(5),
            door_accepts: true,
            dimensionless_ok: false,
            position_class: "macro",
            analytic: Some((1000.0, 1e-5, None)),
        });
        // Row 16 — the large-translation grid arm (k = 2⁴⁰): the
        // door's chain-sum is grid-exact and accepts; the
        // reconstruction's DIMENSIONLESS legs stay at the noise floor
        // while its ABSOLUTE position leg reads the recorded
        // ulp-of-coordinates class (~1e6) on a dimensionless-clean
        // construction — the trial's one expects false refusal under
        // the absolute position class, and the relative form (measured
        // here) is the remedy shape #327 recorded. The classification
        // is pinned, never proposed.
        let k40 = 2.0f32.powi(40);
        rows.push(D3RecRow {
            name: "large-translations-2p40",
            spec: vec![
                (
                    "OldParent",
                    None,
                    [10.0 * k40, -5.0 * k40, 3.0 * k40],
                    [0.3, 0.4, 0.5],
                    [1.0; 3],
                ),
                (
                    "NewParent",
                    None,
                    [10.0 * k40, -5.0 * k40, 3.0 * k40],
                    [0.3, 0.4, 0.5],
                    [2.0 * k40, 2.0 * k40, 2.0 * k40],
                ),
                (
                    "Child",
                    Some(0),
                    [1.25 * k40, 0.5 * k40, -1.5 * k40],
                    [0.2, 0.3, 0.4],
                    [1.0; 3],
                ),
            ],
            reparent: (2, 1),
            grandchild: None,
            door_accepts: true,
            dimensionless_ok: true,
            position_class: "artifact",
            analytic: None,
        });
        // Row 17 — the author1-d cancellation class (the witness's own
        // coordinates): the door's f32 cancellation at the 1e5–1e6
        // magnitudes crosses the ratified tolerance and REFUSES
        // (installing nothing); the reconstruction's dimensionless
        // legs stay clean (no rotation, no shear — a pure translation
        // geometry). The door binds; the reconstruction adds nothing —
        // the ratified behavior, re-proven at this head, never relaxed.
        rows.push(D3RecRow {
            name: "large-translations-cancellation",
            spec: vec![
                (
                    "NewParent",
                    None,
                    [-424_124.5, 0.0, 0.0],
                    [0.0; 3],
                    [1.0; 3],
                ),
                ("Child", None, [458_890.6, 0.0, 0.0], [0.0; 3], [1.0; 3]),
            ],
            reparent: (1, 0),
            grandchild: None,
            door_accepts: false,
            dimensionless_ok: true,
            position_class: "door-parity",
            analytic: None,
        });
        rows
    }

    /// The service-built scene for one verdict-matrix row: every
    /// object created, the non-target edges attached (the setup
    /// attaches asserted accepted), rotation/scale authored, and the
    /// post-setup readable state (the model side composes over the
    /// READ-BACK locals — the alignment is by construction, never by
    /// hand-computed offsets). The op under test is NOT run here — the
    /// caller runs it and reads the verdict (the door's own).
    struct D3RecDoorScene {
        service: ProjectService,
        root: std::path::PathBuf,
        ids: Vec<u64>,
    }

    impl D3RecDoorScene {
        fn new(row: &D3RecRow) -> Self {
            let root = scratch_root();
            let dir = root.join("project");
            let mut service = ProjectService::create(&dir).unwrap();
            let mut ids = Vec::with_capacity(row.spec.len());
            for (name, _, translation, _, _) in &row.spec {
                ids.push(
                    service
                        .create_object((*name).to_owned(), *translation)
                        .unwrap(),
                );
            }
            for (index, (_, _, _, rotation, scale)) in row.spec.iter().enumerate() {
                service.set_object_rotation(ids[index], *rotation).unwrap();
                service.set_object_scale(ids[index], *scale).unwrap();
            }
            // The setup attaches: every edge EXCEPT the op under test
            // (the reparented child's own spec edge is p_old — the
            // setup attach that brings the row to its pre-op state).
            for (index, (_, parent, _, _, _)) in row.spec.iter().enumerate() {
                if let Some(parent) = parent {
                    service
                        .set_object_parent(ids[index], Some(ids[*parent]))
                        .unwrap_or_else(|error| {
                            panic!("row {} setup attach {index}: {error}", row.name)
                        });
                }
            }
            // The local normalization: the setup attaches preserve
            // WORLD (the door's own law — an attached object's current
            // world becomes its new local by recompute), so the tree's
            // locals would ride the attach order, not the spec. The
            // value door rewrites each LOCAL to the spec triple — the
            // row's construction becomes IDENTICAL to the hand-built
            // scene the study pins (structure from the attaches,
            // locals from the value operation). The read-back assert
            // is the alignment's own proof.
            for (index, (_, _, translation, _, _)) in row.spec.iter().enumerate() {
                service
                    .move_object(ids[index], *translation)
                    .unwrap_or_else(|error| {
                        panic!("row {} local normalize {index}: {error}", row.name)
                    });
                assert_eq!(
                    service.object_with(ids[index]).unwrap().translation,
                    *translation,
                    "row {} object {index}: the spec local is durable",
                    row.name
                );
            }
            Self { service, root, ids }
        }

        fn objects(&self) -> &[SceneObject] {
            self.service.objects()
        }

        fn id(&self, spec_index: usize) -> u64 {
            self.ids[spec_index]
        }

        fn finish(self) {
            self.service.close().unwrap();
            fs::remove_dir_all(&self.root).unwrap();
        }
    }

    /// WITNESS (the D3 wave-2 lane — TRIAL leg three: the study's
    /// digits through THIS lane's harness): the isolated
    /// reconstruction must reproduce every figure #327 RECORDED
    /// (DECISIONS D3-REPARENT-DIAGNOSTICS) — the owner's witness
    /// (local shear 0.01, ori 0.995, scale 9.05, position ~0), the
    /// uniform corridor's recorded set (pos 9.536743e-7, ori/scale
    /// 1.7881393e-7, shear 3.3350048e-8), the (2,1,1)×45° boundary
    /// (ori 2.5989324e-1, scale 2.5000006e-1), and both descendant
    /// cells (X exact position with the linear breakage verbatim; Y
    /// 4.999495). The recorded figures are the study's own methodology
    /// pins; this harness re-derives them through the scene-object
    /// entry (the reader's shape) with the SAME hoisted metric helpers
    /// — a fork between the two entries fails here by digit.
    #[test]
    fn trsexp_d3rec_harness_pins_the_study_figures() {
        // The owner's witness through the scene entry.
        let objects = d3rec_scene(&[
            ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
            (
                "NewParent",
                None,
                [10.0, -5.0, 3.0],
                [0.0; 3],
                [1000.0, 1.0, 1.0],
            ),
            (
                "Child",
                Some(0),
                [1.25, 0.5, -1.5],
                [0.0, 0.0, 1e-5],
                [1.0; 3],
            ),
        ]);
        let mut tally = D3RecTally::default();
        let outcome =
            d3rec_reconstruct(&objects, 3, Some(2), &mut tally).expect("the witness composes");
        let child = &outcome.members[0];
        println!(
            "TRSEXP-D3REC OWNER (scene entry): local shear={:e} | pos={:e} ori={:e} \
             scale-abs={:e} scale-rel={:e} shear={:e} winding-ok={}",
            outcome.local_shear,
            child.position_abs,
            child.orientation,
            child.scale_abs,
            child.scale_rel,
            child.shear,
            outcome.winding_ok
        );
        assert!(
            (outcome.local_shear - 0.01).abs() < 1e-6
                && (child.orientation - 0.995).abs() < 5e-4
                && (child.scale_abs - 9.05).abs() < 5e-3
                && child.position_abs < 1e-5
                && outcome.winding_ok,
            "the owner's witness must reproduce through the scene entry: shear {}, ori {}, \
             scale {}, pos {}",
            outcome.local_shear,
            child.orientation,
            child.scale_abs,
            child.position_abs
        );
        // The outcome's own matrices compose consistently: the rebuilt
        // chord's translation against the original world (the owner
        // cell's translation preservation — S·S⁻¹ = I on the
        // translation path — read through the stored outcome).
        let chord_translation = crate::math::mul(&outcome.parent_q, &outcome.rebuilt)[3];
        assert!(
            (0..3).all(|axis| (chord_translation[axis] - outcome.world[3][axis]).abs() < 1e-3),
            "the stored outcome's rebuilt chord must carry the original translation (the \
             owner cell: reconstructed {:?} vs original {:?})",
            chord_translation,
            outcome.world[3]
        );
        // The uniform corridor's recorded set (the study's own
        // integrity pin — the hoisted-helper figures through THIS
        // entry).
        let objects = d3rec_scene(&[
            (
                "OldParent",
                None,
                [10.0, -5.0, 3.0],
                [0.3, 0.4, 0.5],
                [1.0; 3],
            ),
            (
                "NewParent",
                None,
                [10.0, -5.0, 3.0],
                [0.3, 0.4, 0.5],
                [2.0; 3],
            ),
            (
                "Child",
                Some(0),
                [1.25, 0.5, -1.5],
                [0.2, 0.3, 0.4],
                [1.0; 3],
            ),
        ]);
        let mut tally = D3RecTally::default();
        let outcome =
            d3rec_reconstruct(&objects, 3, Some(2), &mut tally).expect("the corridor composes");
        let child = &outcome.members[0];
        println!(
            "TRSEXP-D3REC UNIFORM CORRIDOR (scene entry): pos={:e} ori={:e} scale-abs={:e} \
             scale-rel={:e} shear={:e}",
            child.position_abs, child.orientation, child.scale_abs, child.scale_rel, child.shear
        );
        assert!(
            (child.position_abs - 9.536743e-7).abs() < 1e-9
                && (child.orientation - 1.7881393e-7).abs() < 1e-9
                && (child.scale_abs - 1.7881393e-7).abs() < 1e-9
                && (child.shear - 3.3350048e-8).abs() < 1e-9,
            "the uniform corridor's recorded figures must reproduce through the scene \
             entry to the ulp (pos {}, ori {}, scale {}, shear {})",
            child.position_abs,
            child.orientation,
            child.scale_abs,
            child.shear
        );
        // The (2,1,1)×45° boundary (the study's second integrity pin).
        let objects = d3rec_scene(&[
            ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
            (
                "NewParent",
                None,
                [10.0, -5.0, 3.0],
                [0.0; 3],
                [2.0, 1.0, 1.0],
            ),
            (
                "Child",
                Some(0),
                [1.25, 0.5, -1.5],
                [0.0, 0.0, std::f32::consts::FRAC_PI_4],
                [1.0; 3],
            ),
        ]);
        let mut tally = D3RecTally::default();
        let outcome =
            d3rec_reconstruct(&objects, 3, Some(2), &mut tally).expect("the boundary composes");
        let child = &outcome.members[0];
        assert!(
            (child.orientation - 2.5989324e-1).abs() < 1e-6
                && (child.scale_abs - 2.5000006e-1).abs() < 1e-6,
            "the (2,1,1)×45° boundary must reproduce the recorded figures (ori {}, scale {})",
            child.orientation,
            child.scale_abs
        );
        // Both descendant cells (the owner's construction with the
        // grandchild): X exact position with the linear verbatim; Y
        // the 4.999495 swing (the owner's rerun digit, tolerance the
        // derivation slack — the study's own pin was the >1.0
        // inequality; the lane pins the digit with the record's own
        // 2e-3 documented slack).
        for (offset, expected_position, macroscopic) in [
            ([0.5, 0.0, 0.0], 0.0f32, false),
            ([0.0, 0.5, 0.0], 4.999_495f32, true),
        ] {
            let objects = d3rec_scene(&[
                ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "NewParent",
                    None,
                    [10.0, -5.0, 3.0],
                    [0.0; 3],
                    [1000.0, 1.0, 1.0],
                ),
                (
                    "Child",
                    Some(0),
                    [1.25, 0.5, -1.5],
                    [0.0, 0.0, 1e-5],
                    [1.0; 3],
                ),
                ("Grandchild", Some(2), offset, [0.0; 3], [1.0; 3]),
            ]);
            let mut tally = D3RecTally::default();
            let outcome = d3rec_reconstruct(&objects, 3, Some(2), &mut tally)
                .expect("the descendants compose");
            let grandchild = &outcome.members[1];
            let child = &outcome.members[0];
            println!(
                "TRSEXP-D3REC DESCENDANT {offset:?} (scene entry): pos={:e} ori={:e} \
                 scale-abs={:e} (child pos={:e} ori={:e})",
                grandchild.position_abs,
                grandchild.orientation,
                grandchild.scale_abs,
                child.position_abs,
                child.orientation
            );
            if macroscopic {
                assert!(
                    (grandchild.position_abs - expected_position).abs() < 2e-3
                        && (grandchild.orientation - child.orientation).abs() < 1e-6,
                    "the Y-offset descendant must read the recorded {} within the \
                     derivation slack (measured {}, the child's own ori {})",
                    expected_position,
                    grandchild.position_abs,
                    child.orientation
                );
            } else {
                assert!(
                    grandchild.position_abs < 1e-5
                        && (grandchild.orientation - child.orientation).abs() < 1e-6
                        && (grandchild.scale_abs - child.scale_abs).abs() < 1e-6,
                    "the X-offset descendant: the position stays exact ({}) while the \
                     linear breakage compounds verbatim (ori {} vs {})",
                    grandchild.position_abs,
                    grandchild.orientation,
                    child.orientation
                );
            }
        }
        // The exactly-zero classes: the quarter turn and the clean
        // reflection read EXACTLY 0 on the dimensionless legs (the
        // study's own recorded fact, re-proven through this entry).
        for (name, new_parent_scale, child_rotation) in [
            ("quarter-turn", [1.0f32; 3], [0.0f32; 3]),
            ("reflection", [-2.0f32, 1.0, 1.0], [0.0f32; 3]),
        ] {
            let rotation = if name == "quarter-turn" {
                [0.0, std::f32::consts::FRAC_PI_2, 0.0]
            } else {
                child_rotation
            };
            let objects = d3rec_scene(&[
                ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "NewParent",
                    None,
                    [10.0, -5.0, 3.0],
                    rotation,
                    new_parent_scale,
                ),
                ("Child", Some(0), [1.25, 0.5, -1.5], [0.0; 3], [1.0; 3]),
            ]);
            let mut tally = D3RecTally::default();
            let outcome =
                d3rec_reconstruct(&objects, 3, Some(2), &mut tally).expect("the class composes");
            let child = &outcome.members[0];
            println!(
                "TRSEXP-D3REC {name} (scene entry): ori={:e} scale-abs={:e} shear={:e} \
                 pos={:e}",
                child.orientation, child.scale_abs, child.shear, child.position_abs
            );
            assert!(
                child.orientation == 0.0 && child.scale_abs == 0.0 && child.shear == 0.0,
                "the {name} must read EXACTLY 0 on the dimensionless legs (the recorded \
                 fact): ori {}, scale {}, shear {}",
                child.orientation,
                child.scale_abs,
                child.shear
            );
            assert!(child.position_abs < 1e-3);
        }
    }

    /// MEASUREMENT (the D3 wave-2 lane — TRIAL leg one: the SECOND
    /// implementation): every case family's rebuilt/original chord pair
    /// read through the independent comparator (Frobenius orientation,
    /// raw-dot scale norms, distance-identity shear cosines) must agree
    /// with the primary path within the stated tolerances, and the two
    /// norms' own inequality (cellmax ≤ fro ≤ 3·cellmax) must hold —
    /// the methodology-fork catcher (the #327 record's two-shear-forms
    /// cautionary tale). The families: the owner's witness, the clean
    /// reflection, the quarter turn, the anisotropic quarter turn, the
    /// gimbal poles and crossings, the near-threshold cells, the
    /// k = 2⁴⁰ unit arm, and the deep mixed ladder.
    #[test]
    fn trsexp_d3rec_second_pass_agrees_on_every_family() {
        let agree = |name: &str, rebuilt: &crate::math::Mat4, original: &crate::math::Mat4| {
            let second = d3rec_second_pass(rebuilt, original);
            let cellmax = trs_cell_max(
                &trs_normalize_columns(rebuilt),
                &trs_normalize_columns(original),
            );
            let position = (0..3)
                .map(|axis| (rebuilt[3][axis] - original[3][axis]).abs())
                .fold(0.0f32, f32::max);
            let column =
                |m: &crate::math::Mat4, index: usize| [m[index][0], m[index][1], m[index][2]];
            let mut scale_rel = 0.0f32;
            for index in 0..3 {
                let rebuilt_norm = scale_safe_norm(&column(rebuilt, index));
                let world_norm = scale_safe_norm(&column(original, index));
                scale_rel = scale_rel
                    .max((rebuilt_norm - world_norm).abs() / world_norm.max(f32::MIN_POSITIVE));
            }
            let shear = trs_world_shear_between(rebuilt, original);
            println!(
                "TRSEXP-D3REC SECOND-PASS {name}: pos {position:e} vs {:e} | ori(fro) {:e} \
                 vs cellmax {:e} | scale-rel {:e} vs {:e} | shear(dist) {:e} vs {:e}",
                second[0], second[1], cellmax, second[2], scale_rel, second[3], shear
            );
            // The norms' own inequality: cellmax ≤ fro ≤ 3·cellmax —
            // asserted per normalization route whenever the signal
            // clears the cross-route noise. The 2⁴⁰ arm MEASURED the
            // fork: at the noise floor the ulp-of-coordinates enters
            // EACH route's own normalization (~1e-7 at these units —
            // the study's units finding), and the ℓ2-vs-ℓ∞ comparison
            // is noise-vs-noise (fro 1.07e-7 vs cellmax 1.79e-7 —
            // both clean); below the floor the contract is that both
            // readings stay under the anchor, which is the property
            // the bounds read.
            if cellmax >= 1e-6 {
                assert!(
                    second[1] >= cellmax * (1.0 - 1e-6) && second[1] <= 3.0 * cellmax + 1e-6,
                    "the {name}: the Frobenius orientation {:e} must sit within the two \
                     norms' inequality against the cell-max {:e}",
                    second[1],
                    cellmax
                );
            } else {
                assert!(
                    second[1] < 1e-3 && cellmax < 1e-3,
                    "the {name}: below the cross-route noise floor both orientation \
                     readings must stay clean (fro {:e} vs cellmax {:e})",
                    second[1],
                    cellmax
                );
            }
            assert!(
                (second[0] - position).abs() < 1e-6 + 1e-6 * position,
                "the {name}: the position legs diverge ({} vs {})",
                second[0],
                position
            );
            assert!(
                (second[2] - scale_rel).abs() < 1e-5 + 1e-5 * scale_rel,
                "the {name}: the scale legs diverge beyond the raw-dot vs max-abs ulp slack \
                 ({} vs {})",
                second[2],
                scale_rel
            );
            assert!(
                (second[3] - shear).abs() < 1e-5,
                "the {name}: the shear legs diverge beyond the distance-vs-dot cosine slack \
                 ({} vs {})",
                second[3],
                shear
            );
        };
        // The trial scene families (the same constructions the matrix
        // battery and the verdict rows read).
        let families: Vec<(&'static str, Vec<D3RecSpecRow>)> = vec![
            (
                "owner-witness",
                vec![
                    ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    (
                        "NewParent",
                        None,
                        [10.0, -5.0, 3.0],
                        [0.0; 3],
                        [1000.0, 1.0, 1.0],
                    ),
                    (
                        "Child",
                        Some(0),
                        [1.25, 0.5, -1.5],
                        [0.0, 0.0, 1e-5],
                        [1.0; 3],
                    ),
                    ("Grandchild", Some(2), [0.0, 0.5, 0.0], [0.0; 3], [1.0; 3]),
                ],
            ),
            (
                "clean-reflection",
                vec![
                    ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    (
                        "NewParent",
                        None,
                        [10.0, -5.0, 3.0],
                        [0.0; 3],
                        [-2.0, 1.0, 1.0],
                    ),
                    ("Child", Some(0), [1.25, 0.5, -1.5], [0.0; 3], [1.0; 3]),
                ],
            ),
            (
                "quarter-turn-anisotropic",
                vec![
                    ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    (
                        "NewParent",
                        None,
                        [10.0, -5.0, 3.0],
                        [0.0, std::f32::consts::FRAC_PI_2, 0.0],
                        [2.0, 1.0, 1.0],
                    ),
                    ("Child", Some(0), [1.25, 0.5, -1.5], [0.0; 3], [1.0; 3]),
                ],
            ),
            (
                "gimbal-pole-crossing",
                vec![
                    ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    ("NewParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    (
                        "Child",
                        Some(0),
                        [1.25, 0.5, -1.5],
                        [std::f32::consts::FRAC_PI_2 + 1e-3, 0.3, 0.4],
                        [1.0; 3],
                    ),
                ],
            ),
            (
                "near-threshold-x-1.1e-3",
                vec![
                    ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    (
                        "NewParent",
                        None,
                        [10.0, -5.0, 3.0],
                        [0.0; 3],
                        [1000.0, 1.0, 1.0],
                    ),
                    (
                        "Child",
                        Some(0),
                        [1.25, 0.5, -1.5],
                        [0.0, 0.0, 1.1e-6],
                        [1.0; 3],
                    ),
                ],
            ),
            ("units-2p40", {
                let k = 2.0f32.powi(40);
                vec![
                    (
                        "OldParent",
                        None,
                        [10.0 * k, -5.0 * k, 3.0 * k],
                        [0.3, 0.4, 0.5],
                        [1.0; 3],
                    ),
                    (
                        "NewParent",
                        None,
                        [10.0 * k, -5.0 * k, 3.0 * k],
                        [0.3, 0.4, 0.5],
                        [2.0 * k, 2.0 * k, 2.0 * k],
                    ),
                    (
                        "Child",
                        Some(0),
                        [1.25 * k, 0.5 * k, -1.5 * k],
                        [0.2, 0.3, 0.4],
                        [1.0; 3],
                    ),
                ]
            }),
            (
                "deep-mixed-ladder",
                vec![
                    ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    (
                        "NewParent",
                        None,
                        [10.0, -5.0, 3.0],
                        [0.0; 3],
                        [1000.0, 1.0, 1.0],
                    ),
                    (
                        "Child",
                        Some(0),
                        [1.25, 0.5, -1.5],
                        [0.0, 0.0, 1e-5],
                        [1.0; 3],
                    ),
                    (
                        "LinkA",
                        Some(2),
                        [0.5, 0.0, 0.0],
                        [0.1, 0.0, 0.0],
                        [2.0, 1.0, 1.0],
                    ),
                    (
                        "LinkB",
                        Some(3),
                        [0.25, 0.0, 0.0],
                        [0.0, -0.2, 0.0],
                        [1.0, 2.0, 1.0],
                    ),
                    (
                        "LeafY",
                        Some(4),
                        [0.0, 0.5, 0.0],
                        [0.0, 0.0, 0.0],
                        [1.0, 1.0, 2.0],
                    ),
                ],
            ),
        ];
        for (name, spec) in &families {
            let objects = d3rec_scene(spec);
            let mut tally = D3RecTally::default();
            let outcome = d3rec_reconstruct(&objects, 3, Some(2), &mut tally)
                .unwrap_or_else(|| panic!("the {name} family composes"));
            for member in &outcome.members {
                agree(
                    &format!("{name}/member-{}", member.member),
                    &member.rebuilt_chord,
                    &member.original_chord,
                );
            }
        }
    }

    /// MEASUREMENT (the D3 wave-2 lane — TRIAL leg two: the CLOSED
    /// FORM): the sheared class's readings must match the analytic
    /// amplification law derived from the construction's own
    /// parameters — the owner's cell digit-for-digit within the
    /// derivation slack, the whole near-threshold x-grid, and the
    /// Y-offset grandchild's swing law. A methodology fork (the wrong
    /// shear form, a mis-scoped member set, a wrong frame) moves the
    /// readings off the law and fails here by row — the comparator is
    /// CLOSED-FORM, sharing no arithmetic with the matrix path.
    #[test]
    fn trsexp_d3rec_the_analytic_law_gates_the_sheared_class() {
        // The near-threshold x-grid at three ratios (the study's grid
        // law extended across the anchor): x = θ·R; the orientation
        // saturates at x/√(1+x²), the scale at √(1+x²) − 1.
        for (ratio, theta) in [
            (10.0f32, 1e-4),
            (100.0, 1e-5),
            (1000.0, 1e-6),
            (1000.0, 1.1e-6),
            (1000.0, 2e-6),
        ] {
            let objects = d3rec_scene(&[
                ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "NewParent",
                    None,
                    [10.0, -5.0, 3.0],
                    [0.0; 3],
                    [ratio, 1.0, 1.0],
                ),
                (
                    "Child",
                    Some(0),
                    [1.25, 0.5, -1.5],
                    [0.0, 0.0, theta],
                    [1.0; 3],
                ),
            ]);
            let mut tally = D3RecTally::default();
            let outcome =
                d3rec_reconstruct(&objects, 3, Some(2), &mut tally).expect("the law cell composes");
            let child = &outcome.members[0];
            let law = d3rec_analytic_roll_law(ratio, theta, None);
            let shear_law = d3rec_analytic_local_shear(ratio, theta);
            let x = theta * ratio;
            println!(
                "TRSEXP-D3REC LAW ratio={ratio:e} theta={theta:e} (x={x:e}): measured ori={:e} \
                 scale-abs={:e} vs analytic {} / {} | measured local shear={:e} vs exact \
                 shear-law {shear_law:e} (the θR idealization {x:e})",
                child.orientation, child.scale_abs, law[0], law[1], outcome.local_shear
            );
            // The exact chain and the measured path differ only by
            // accumulation order (~1e-7 at these cells): the tolerance
            // is 1e-5 absolute + 1e-5 relative — 100× room, four orders
            // below the smallest measured signal (9.9e-4).
            assert!(
                (child.orientation - law[0]).abs() < 1e-5 + 1e-5 * law[0]
                    && (child.scale_abs - law[1]).abs() < 1e-5 + 1e-5 * law[1],
                "the law cell ratio={ratio:e} θ={theta:e}: the measured ori {} / scale {} \
                 must sit on the analytic {} / {} within the derivation slack",
                child.orientation,
                child.scale_abs,
                law[0],
                law[1]
            );
            // The local shear reads the EXACT closed-form law (the
            // θR idealization's own (1 − 1/R²) correction included —
            // measured −1% at ratio 10, the study's own grid row
            // "x = 1e-3 → ori 9.9e-4" carrying it); the slack names
            // the f32 composition noise at these magnitudes (≤ 1e-6
            // measured at the witness cell) with 4x room — still four
            // orders below the smallest cell signal.
            assert!(
                (outcome.local_shear - shear_law).abs() < 4e-6 + 1e-5 * x,
                "the local shear at ratio={ratio:e} θ={theta:e} must read the exact law \
                 {shear_law:e} (the θR idealization {x:e} corrected) — measured {}",
                outcome.local_shear
            );
        }
        // The Y-offset grandchild's swing law (the owner's rerun cell):
        // radius × ‖(R sin ρ − θ, cos ρ − 1, 0)‖ with ρ ≈ θR.
        let objects = d3rec_scene(&[
            ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
            (
                "NewParent",
                None,
                [10.0, -5.0, 3.0],
                [0.0; 3],
                [1000.0, 1.0, 1.0],
            ),
            (
                "Child",
                Some(0),
                [1.25, 0.5, -1.5],
                [0.0, 0.0, 1e-5],
                [1.0; 3],
            ),
            ("Grandchild", Some(2), [0.0, 0.5, 0.0], [0.0; 3], [1.0; 3]),
        ]);
        let mut tally = D3RecTally::default();
        let outcome =
            d3rec_reconstruct(&objects, 3, Some(2), &mut tally).expect("the swing composes");
        let grandchild = &outcome.members[1];
        let law = d3rec_analytic_roll_law(1000.0, 1e-5, Some(0.5));
        println!(
            "TRSEXP-D3REC LAW Y-SWING: measured {:e} vs analytic {:e} (the recorded \
             4.999495e0)",
            grandchild.position_abs, law[2]
        );
        // The exact chain and the measured path differ only by
        // accumulation order (~1e-7 at the owner cell); the 2e-3
        // documented slack carries 20× room and still catches any fork
        // (a wrong variable reads 0.005 or ≥ 10 — this lane's own first
        // misread of the law measured exactly that fork, three orders
        // off).
        assert!(
            (grandchild.position_abs - law[2]).abs() < 2e-3
                && (grandchild.position_abs - 4.999_495).abs() < 2e-3,
            "the Y-swing must sit on the analytic law ({}) AND the recorded 4.999495 \
             (measured {})",
            law[2],
            grandchild.position_abs
        );
        // The x_w = 1e-3 cell IS the admitted damage ceiling (the
        // study's corridor property): the orientation reads
        // 9.999995e-4 — BELOW the anchor, the harm class the ratified
        // tolerance itself admits.
        let objects = d3rec_scene(&[
            ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
            (
                "NewParent",
                None,
                [10.0, -5.0, 3.0],
                [0.0; 3],
                [1000.0, 1.0, 1.0],
            ),
            (
                "Child",
                Some(0),
                [1.25, 0.5, -1.5],
                [0.0, 0.0, 1e-9],
                [1.0; 3],
            ),
        ]);
        let mut tally = D3RecTally::default();
        let outcome =
            d3rec_reconstruct(&objects, 3, Some(2), &mut tally).expect("the ceiling composes");
        let child = &outcome.members[0];
        println!(
            "TRSEXP-D3REC ADMITTED-CEILING x_w=1e-3: ori={:e} (< the 1e-3 anchor by {})",
            child.orientation,
            D3REC_ANCHOR - child.orientation
        );
        assert!(
            child.orientation < D3REC_ANCHOR && child.orientation > 0.9e-3,
            "the x_w = 1e-3 cell must read just under the anchor (the study's first admitted \
             damaged cell: measured {})",
            child.orientation
        );
    }

    /// MEASUREMENT (the D3 wave-2 lane — THE VERDICT MATRIX): every
    /// case-list row run through BOTH the LIVE op (the real
    /// `set_object_parent` on a real service — the doors' own verdicts,
    /// their own atomicity, never re-implemented) and the isolated
    /// reconstruction (the same scene read back, the same members).
    /// The classification per row: CATCH (the reconstruction refuses a
    /// real damage the translation-only door cannot see — the x-law
    /// or the descendant geometry confirms), BOTH-ACCEPT (legitimate,
    /// both verdicts clean), DOOR-BINDING (the door's ratified absolute
    /// position class refuses at the cancellation magnitudes; the
    /// reconstruction's dimensionless legs stay clean), POSITION-
    /// ARTIFACT (the absolute position leg fires on a dimensionless-
    /// clean construction — #327's recorded ulp-of-coordinates finding;
    /// the relative form passes). A FALSE REFUSAL is any row where the
    /// reconstruction refuses while the door accepts AND no real damage
    /// exists — the matrix pins the expected verdicts so any head that
    /// moves one fails HERE by name (the return-for-review contract:
    /// nothing here changes the live path).
    #[test]
    fn trsexp_d3rec_case_list_verdict_matrix() {
        for row in d3rec_case_rows() {
            let mut scene = D3RecDoorScene::new(&row);
            let (child_index, new_parent_index) = row.reparent;
            let child_id = scene.id(child_index);
            let new_parent_id = scene.id(new_parent_index);
            // The pre-op state: the model side composes over the
            // READ-BACK locals (the alignment by construction).
            let pre_op = scene.objects().to_vec();
            let mut tally = D3RecTally::default();
            let reconstruction =
                d3rec_reconstruct(&pre_op, child_id, Some(new_parent_id), &mut tally);
            // The op under test — the LIVE door, the real seams.
            let door = scene
                .service
                .set_object_parent(child_id, Some(new_parent_id));
            let door_accepts = door.is_ok();
            let refusal = door.err().map(|error| error.to_string());
            // The door's atomicity, re-proven on the refusal rows: a
            // refused op installs NEITHER field, bit-exact.
            if !door_accepts {
                let after = scene
                    .service
                    .object_with(child_id)
                    .expect("the object survives the refusal");
                assert_eq!(
                    after.parent,
                    pre_op
                        .iter()
                        .find(|object| object.id == child_id)
                        .and_then(|object| object.parent),
                    "row {}: the refused op installed nothing (the parent)",
                    row.name
                );
                assert_eq!(
                    after.translation.map(f32::to_bits),
                    pre_op
                        .iter()
                        .find(|object| object.id == child_id)
                        .map(|object| object.translation.map(f32::to_bits))
                        .expect("the pre-op object"),
                    "row {}: the refused op installed nothing (the local)",
                    row.name
                );
            }
            // The reconstruction's verdict under the anchor.
            let dimensionless_failing = |member: &D3RecMember| {
                member.orientation > D3REC_ANCHOR
                    || member.scale_rel > D3REC_ANCHOR
                    || member.shear > D3REC_ANCHOR
            };
            let outcome = reconstruction.expect("the trial row composes (non-singular chains)");
            let dimensionless_ok = outcome
                .members
                .iter()
                .all(|member| !dimensionless_failing(member));
            let position_verdicts: Vec<(&u64, f32, f32)> = outcome
                .members
                .iter()
                .map(|member| (&member.member, member.position_abs, member.position_rel))
                .collect();
            let absolute_position_ok = position_verdicts
                .iter()
                .all(|(_, absolute, _)| *absolute <= D3REC_ANCHOR);
            let relative_position_ok = position_verdicts
                .iter()
                .all(|(_, _, relative)| *relative <= D3REC_ANCHOR);
            // The grandchild's cell when the row carries one.
            if let Some(grandchild_index) = row.grandchild {
                let grandchild_id = scene.id(grandchild_index);
                let member = outcome
                    .members
                    .iter()
                    .find(|member| member.member == grandchild_id)
                    .expect("the member set covers the grandchild (the door's own scope)");
                match row.position_class {
                    "macro" => assert!(
                        member.position_abs > 1.0,
                        "row {}: the member must swing macroscopically (measured {})",
                        row.name,
                        member.position_abs
                    ),
                    "exact" => assert!(
                        member.position_abs < 1e-3,
                        "row {}: the grandchild's position must stay exact (measured {})",
                        row.name,
                        member.position_abs
                    ),
                    _ => {}
                }
            }
            // The analytic confirmation (the CATCH class's teeth).
            if let Some((ratio, theta, radius)) = row.analytic {
                let law = d3rec_analytic_roll_law(ratio, theta, radius);
                let child = &outcome.members[0];
                assert!(
                    (child.orientation - law[0]).abs() < 1e-4 + 1e-4 * law[0],
                    "row {}: the child's orientation {} must sit on the analytic law {} \
                     (x = θR = {})",
                    row.name,
                    child.orientation,
                    law[0],
                    theta * ratio
                );
            }
            // THE CLASSIFICATION (pinned per row — the trial's return).
            let classification = if !door_accepts {
                assert!(
                    row.dimensionless_ok,
                    "row {}: a door-binding row must leave the dimensionless legs clean",
                    row.name
                );
                "DOOR-BINDING"
            } else if !dimensionless_ok {
                "CATCH"
            } else if !absolute_position_ok && relative_position_ok {
                "POSITION-ARTIFACT"
            } else {
                "BOTH-ACCEPT"
            };
            println!(
                "TRSEXP-D3REC MATRIX {}: door={} reconstruction-dimensionless-ok={} \
                 position(abs/rel ok)={}/{} class={}",
                row.name,
                door_accepts,
                dimensionless_ok,
                absolute_position_ok,
                relative_position_ok,
                classification
            );
            for member in &outcome.members {
                println!(
                    "TRSEXP-D3REC MATRIX {} member {}: pos-abs={:e} pos-rel={:e} \
                     ori={:e} scale-rel={:e} shear={:e} failing={:?}",
                    row.name,
                    member.member,
                    member.position_abs,
                    member.position_rel,
                    member.orientation,
                    member.scale_rel,
                    member.shear,
                    d3rec_bound_verdict(member)
                );
            }
            assert_eq!(
                door_accepts, row.door_accepts,
                "row {}: the LIVE door's verdict moved ({} — {:?})",
                row.name, door_accepts, refusal
            );
            assert_eq!(
                dimensionless_ok, row.dimensionless_ok,
                "row {}: the reconstruction's dimensionless verdict moved",
                row.name
            );
            match row.position_class {
                "artifact" => assert!(
                    !absolute_position_ok && relative_position_ok,
                    "row {}: the absolute position class must fire on a dimensionless-clean \
                     construction while the relative form passes (abs ok {}, rel ok {})",
                    row.name,
                    absolute_position_ok,
                    relative_position_ok
                ),
                "macro" => assert!(
                    !absolute_position_ok,
                    "row {}: the macro displacement must fire the absolute position class",
                    row.name
                ),
                "door-parity" => assert!(
                    !absolute_position_ok && relative_position_ok,
                    "row {}: the reconstruction's absolute position leg must fire in the \
                     door's own cancellation class (the recompute and the rebuild carry \
                     the same f32 rounding at these magnitudes) while the relative form \
                     passes (abs ok {}, rel ok {})",
                    row.name,
                    absolute_position_ok,
                    relative_position_ok
                ),
                _ => assert!(
                    absolute_position_ok,
                    "row {}: the position must stay within the ratified absolute class",
                    row.name
                ),
            }
            assert!(
                outcome.members.iter().all(|member| member.winding_ok),
                "row {}: the sign-winding rule must survive the saved form on every member",
                row.name
            );
            scene.finish();
        }
        // The false-refusal census (the charter's item 4, answered):
        // across the whole matrix the ONLY reconstruction refusal the
        // door accepts WITHOUT real damage is the POSITION-ARTIFACT
        // class — #327's recorded units finding, re-measured; the
        // relay names it. Every other refused row carries analytic
        // confirmation (the x-law or the macro swing geometry).
        let rows = d3rec_case_rows();
        let artifacts = rows
            .iter()
            .filter(|row| row.position_class == "artifact")
            .count();
        assert_eq!(
            artifacts, 1,
            "the false-refusal census: exactly one artifact row (the k = 2⁴⁰ arm)"
        );
    }

    /// MEASUREMENT (the D3 wave-2 lane — the gimbal pole crossings):
    /// #327 measured the singularities' INSIDE neighbours; the wave-2
    /// extension crosses the poles themselves (π/2 ± 1e-3 and ±2e-3 —
    /// the antipodal Euler identity must carry the reconstruction
    /// through). Every row must read the same noise floor as the
    /// study's recorded singularity cells (~2e-7 class) — a pole
    /// crossing that reads above the anchor is a FALSE-REFUSAL class
    /// the relay must name (the trial's own boundary: this battery is
    /// where such a class would first surface, red, by name).
    #[test]
    fn trsexp_d3rec_gimbal_pole_crossings_hold_the_noise_floor() {
        let mut worst = 0.0f32;
        for (name, pitch) in [
            ("+pi/2", std::f32::consts::FRAC_PI_2),
            ("-pi/2", -std::f32::consts::FRAC_PI_2),
            ("+pi/2-1e-3", std::f32::consts::FRAC_PI_2 - 1e-3),
            ("-pi/2+1e-3", -std::f32::consts::FRAC_PI_2 + 1e-3),
            ("+pi/2+1e-3", std::f32::consts::FRAC_PI_2 + 1e-3),
            ("+pi/2+2e-3", std::f32::consts::FRAC_PI_2 + 2e-3),
            ("-pi/2-2e-3", -std::f32::consts::FRAC_PI_2 - 2e-3),
        ] {
            let objects = d3rec_scene(&[
                ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                ("NewParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "Child",
                    Some(0),
                    [1.25, 0.5, -1.5],
                    [pitch, 0.3, 0.4],
                    [1.0; 3],
                ),
            ]);
            let mut tally = D3RecTally::default();
            let outcome = d3rec_reconstruct(&objects, 3, Some(2), &mut tally)
                .unwrap_or_else(|| panic!("the {name} cell composes"));
            let child = &outcome.members[0];
            let dimensionless = child.orientation.max(child.scale_rel).max(child.shear);
            // The second implementation must agree at the pole too.
            let second = d3rec_second_pass(&child.rebuilt_chord, &child.original_chord);
            println!(
                "TRSEXP-D3REC GIMBAL {name} (pitch={pitch:e}, yaw 0.3, roll 0.4): \
                 dimensionless worst={dimensionless:e} (ori {:e} scale-rel {:e} shear {:e}) \
                 | second-pass ori(fro)={:e} pos={:e}",
                child.orientation, child.scale_rel, child.shear, second[1], second[0]
            );
            assert!(
                dimensionless < 1e-3,
                "the gimbal cell {name} must stay under the anchor — a pole crossing above \
                 it is a false-refusal class (measured worst {dimensionless:e})",
            );
            assert!(
                (second[3] - child.shear).abs() < 1e-5,
                "the {name} cell's shear legs must agree across implementations ({} vs {})",
                second[3],
                child.shear
            );
            worst = worst.max(dimensionless);
        }
        println!("TRSEXP-D3REC GIMBAL worst across every pole cell: {worst:e}");
        assert!(worst < 1e-3);
    }

    /// MEASUREMENT (the D3 wave-2 lane — the large translations): the
    /// position class's unit-dependence measured through the scene
    /// entry at both unit extremes — the dimensionless trio at the
    /// noise floor everywhere (the units-invariant law), the ABSOLUTE
    /// position class failing at k = 2⁴⁰ on the ulp-of-coordinates
    /// reading (~1e6, #327's recorded finding) while the RELATIVE form
    /// passes (~1e-7). The classification is the trial's headline
    /// false-refusal finding: under an absolute position bound, a
    /// dimensionless-clean legitimate reparent at huge units IS
    /// refused; the remedy shape (#327 recorded it, the owner gates
    /// it) is the relative or coordinate-scoped form — measured here,
    /// never proposed for enforcement.
    #[test]
    fn trsexp_d3rec_large_translations_measure_the_position_class() {
        for k in [2.0f32.powi(-34), 2.0f32.powi(40)] {
            let objects = d3rec_scene(&[
                (
                    "OldParent",
                    None,
                    [10.0 * k, -5.0 * k, 3.0 * k],
                    [0.3, 0.4, 0.5],
                    [1.0; 3],
                ),
                (
                    "NewParent",
                    None,
                    [10.0 * k, -5.0 * k, 3.0 * k],
                    [0.3, 0.4, 0.5],
                    [2.0 * k, 2.0 * k, 2.0 * k],
                ),
                (
                    "Child",
                    Some(0),
                    [1.25 * k, 0.5 * k, -1.5 * k],
                    [0.2, 0.3, 0.4],
                    [1.0; 3],
                ),
            ]);
            let mut tally = D3RecTally::default();
            let outcome = d3rec_reconstruct(&objects, 3, Some(2), &mut tally)
                .expect("the unit cell composes");
            let child = &outcome.members[0];
            let dimensionless = child.orientation.max(child.scale_rel).max(child.shear);
            println!(
                "TRSEXP-D3REC UNITS k={k:e}: dimensionless={dimensionless:e} pos-abs={:e} \
                 pos-rel={:e}",
                child.position_abs, child.position_rel
            );
            // The dimensionless trio: the units-invariant law at every
            // unit (the study's corridor figure re-measured).
            assert!(
                dimensionless < 1e-3,
                "the k={k:e} cell: the dimensionless figures must stay at the noise floor \
                 (measured {dimensionless:e})"
            );
            if k < 1.0 {
                assert!(
                    child.position_abs < 1e-3 && child.position_rel < 1e-3,
                    "the k={k:e} cell: both position forms hold at small units (abs {}, rel {})",
                    child.position_abs,
                    child.position_rel
                );
            } else {
                // The recorded finding, re-measured: the absolute class
                // reads the coordinate-magnitude ulp (~1.4e6 at these
                // coordinates) while the relative form stays at ~1e-7.
                assert!(
                    child.position_abs > 1e5 && child.position_abs < 1e7,
                    "the k={k:e} cell must reproduce the recorded ulp-of-coordinates class \
                     (measured {} — the recorded 1.048576e6)",
                    child.position_abs
                );
                assert!(
                    child.position_rel < 1e-3,
                    "the k={k:e} cell: the RELATIVE position form must pass (measured {}) — \
                     the remedy shape #327 recorded",
                    child.position_rel
                );
            }
        }
    }

    /// MEASUREMENT (the D3 wave-2 lane — the deep nested mixed-scale
    /// ladder): the member set's depth legs. The reparented child
    /// carries a four-link forked ladder (mixed non-uniform scales, rotations,
    /// translation offsets) below it; the reconstruction must (a) reach
    /// EVERY leaf (the door's own scope), (b) keep the X-direction leaf
    /// position-exact through the mixed chain (the column-0 law is
    /// issuer-invariant — the spurious roll leaves column 0 intact),
    /// (c) swing the Y-direction leaf macroscopically (the broken
    /// column × the offsets × the issuer scales), and (d) carry finite,
    /// bounded figures at every link (the compounding is the owner-law,
    /// never an explosion — the figures stay under the ≤-10 class the
    /// amplification law bounds).
    #[test]
    fn trsexp_d3rec_deep_nest_member_ladder() {
        let objects = d3rec_scene(&[
            ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
            (
                "NewParent",
                None,
                [10.0, -5.0, 3.0],
                [0.0; 3],
                [1000.0, 1.0, 1.0],
            ),
            (
                "Child",
                Some(0),
                [1.25, 0.5, -1.5],
                [0.0, 0.0, 1e-5],
                [1.0; 3],
            ),
            (
                "LinkX",
                Some(2),
                [0.5, 0.0, 0.0],
                [0.1, 0.0, 0.0],
                [2.0, 1.0, 1.0],
            ),
            (
                "LinkY",
                Some(2),
                [0.0, 0.5, 0.0],
                [0.0, 0.0, 0.05],
                [1.0, 2.0, 1.0],
            ),
            (
                "DeepA",
                Some(3),
                [0.25, 0.0, 0.0],
                [0.0, -0.2, 0.0],
                [1.0, 1.0, 2.0],
            ),
            (
                "DeepB",
                Some(4),
                [0.0, 0.25, 0.0],
                [0.3, 0.0, 0.0],
                [1.0, 1.0, 0.5],
            ),
        ]);
        let mut tally = D3RecTally::default();
        let outcome =
            d3rec_reconstruct(&objects, 3, Some(2), &mut tally).expect("the ladder composes");
        // (a) The member set: child + the four links (the forked
        // ladder: LinkX→DeepA and LinkY→DeepB), every leaf reached.
        assert_eq!(
            outcome.members.len(),
            5,
            "the member set must cover the whole subtree (the door's own scope): {}",
            outcome.members.len()
        );
        let by_member: Vec<u64> = outcome.members.iter().map(|member| member.member).collect();
        assert_eq!(
            by_member,
            vec![3, 4, 5, 6, 7],
            "the adoption order is the document's own"
        );
        for member in &outcome.members {
            println!(
                "TRSEXP-D3REC LADDER member {}: pos-abs={:e} pos-rel={:e} ori={:e} \
                 scale-rel={:e} shear={:e} winding-ok={}",
                member.member,
                member.position_abs,
                member.position_rel,
                member.orientation,
                member.scale_rel,
                member.shear,
                member.winding_ok
            );
            assert!(
                member.position_abs.is_finite()
                    && member.orientation.is_finite()
                    && member.scale_rel.is_finite()
                    && member.shear.is_finite()
                    && member.winding_ok,
                "the ladder keeps finite figures and the winding at every link (member {})",
                member.member
            );
            // (d) The compounding stays on the owner-law class.
            assert!(
                member.orientation < 10.0 && member.scale_rel < 10.0 && member.shear < 10.0,
                "the ladder's figures stay bounded by the amplification law's class \
                 (member {}: ori {} scale {} shear {})",
                member.member,
                member.orientation,
                member.scale_rel,
                member.shear
            );
        }
        // (b) The X-direction leaves stay position-exact through the
        // mixed chain (column 0 untouched by the spurious roll).
        let link_x = outcome
            .members
            .iter()
            .find(|member| member.member == 4)
            .expect("LinkX");
        let deep_a = outcome
            .members
            .iter()
            .find(|member| member.member == 6)
            .expect("DeepA");
        assert!(
            link_x.position_abs < 1e-3 && deep_a.position_abs < 1e-3,
            "the X-direction leaves must stay position-exact through the mixed chain \
             (LinkX {}, DeepA {})",
            link_x.position_abs,
            deep_a.position_abs
        );
        // (c) The Y-direction leaves swing macroscopically (the broken
        // column × the offsets — the member set's teeth).
        let link_y = outcome
            .members
            .iter()
            .find(|member| member.member == 5)
            .expect("LinkY");
        let deep_b = outcome
            .members
            .iter()
            .find(|member| member.member == 7)
            .expect("DeepB");
        assert!(
            link_y.position_abs > 0.5 && deep_b.position_abs > 0.5,
            "the Y-direction leaves must swing macroscopically (LinkY {}, DeepB {}) — the \
             translation-only door sees ZERO for every one of them",
            link_y.position_abs,
            deep_b.position_abs
        );
        // The member set's teeth: the damage reaches EVERY member — a
        // rule bounding only the reparented object would miss the whole
        // ladder (the study's own descendant finding, generalized: the
        // linear breakage rides the chord into every link below).
        for member in &outcome.members {
            assert!(
                member.orientation > D3REC_ANCHOR
                    || member.scale_rel > D3REC_ANCHOR
                    || member.shear > D3REC_ANCHOR,
                "the ladder's damage must reach every member (member {}: ori {} scale-rel {} \
                 shear {} — all under the anchor: the member set would miss it)",
                member.member,
                member.orientation,
                member.scale_rel,
                member.shear
            );
        }
    }

    /// MEASUREMENT (the D3 wave-2 lane — WORK VS UNRELATED POPULATION):
    /// the reconstruction must not touch unrelated scene data. Proof by
    /// three instruments over the same fixed affected configuration:
    /// (1) the TALLY — the ids whose transforms were composed are
    /// exactly the two parent chains plus the subtree (the affected
    /// set), unrelated ids NEVER composed, and the composition count is
    /// flat in the population; (2) the BIT-IDENTITY of every figure
    /// across unrelated populations N ∈ {0, 16, 256, 2048} with the
    /// unrelated objects carrying POISONED transforms (sentinel values
    /// a real read would surface — 1e30 translations, wild rotations,
    /// mirrored scales): bit-identical panels prove the unrelated data
    /// never entered the arithmetic; (3) the ENUMERATION cost is
    /// reported honestly — the member scan passes over parent EDGES
    /// (the production door's own `subtree_members` shape), O(N) edge
    /// reads, ZERO transform reads — the timing ladder prints the
    /// medians/p99 for the record (no timing ASSERT: the environment's
    /// noise is not the measurement's subject; the structural
    /// instruments above are).
    #[test]
    fn trsexp_d3rec_work_vs_unrelated_population_is_flat_and_blind() {
        // The affected configuration (fixed across every N): the old
        // root, the reparented child with two grandchildren, the new
        // (1000,1,1) parent — the affected set is ids 1..5.
        let affected = |unrelated_count: usize| {
            let mut spec: Vec<D3RecSpecRow> = vec![
                ("OldRoot", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "NewRoot",
                    None,
                    [10.0, -5.0, 3.0],
                    [0.0; 3],
                    [1000.0, 1.0, 1.0],
                ),
                (
                    "Child",
                    Some(0),
                    [1.25, 0.5, -1.5],
                    [0.0, 0.0, 1e-5],
                    [1.0; 3],
                ),
                ("GrandchildX", Some(2), [0.5, 0.0, 0.0], [0.0; 3], [1.0; 3]),
                ("GrandchildY", Some(2), [0.0, 0.5, 0.0], [0.0; 3], [1.0; 3]),
            ];
            // The unrelated population: a separate root plus the fan,
            // every transform POISONED (a real read would surface in
            // the figures — sentinels, not NaN: f32's max-family
            // comparisons swallow NaN silently, sentinels cannot hide).
            if unrelated_count > 0 {
                spec.push((
                    "UnrelatedRoot",
                    None,
                    [1e30, -1e30, 1e30],
                    [1234.5, -5678.9, 9012.3],
                    [-1e30, 1e30, -1e29],
                ));
                for index in 0..unrelated_count - 1 {
                    spec.push((
                        "Unrelated",
                        Some(5),
                        [1e29 + index as f32, 0.0, 0.0],
                        [0.0, index as f32, 0.0],
                        [-(index as f32 + 1.0), 1.0, 1.0],
                    ));
                }
            }
            spec
        };
        let mut baseline: Option<Vec<(u64, [u32; 7])>> = None;
        for unrelated_count in [0usize, 16, 256, 2048] {
            let objects = d3rec_scene(&affected(unrelated_count));
            let mut tally = D3RecTally::default();
            let outcome = d3rec_reconstruct(&objects, 3, Some(2), &mut tally)
                .expect("the affected configuration composes");
            // (1) The tally: exactly the affected set's transforms were
            // composed — the old chain (OldRoot, Child), the new chain
            // (NewRoot), the subtree (Child, GrandchildX, GrandchildY).
            let allowed = [1u64, 2, 3, 4, 5];
            for touched in tally.unique_touched() {
                assert!(
                    allowed.contains(touched),
                    "population N={unrelated_count}: the reconstruction composed the \
                     transform of unrelated id {touched} — the scope leaked"
                );
            }
            assert_eq!(
                tally.unique_touched().len(),
                allowed.len(),
                "population N={unrelated_count}: the transform work is flat in the \
                 population ({} unique ids composed — the affected set exactly)",
                tally.unique_touched().len()
            );
            // The enumeration cost: the scan passes are depth-bounded
            // (the adoption law), the edge reads O(N) — REPORTED, never
            // transform work.
            println!(
                "TRSEXP-D3REC POPULATION N={unrelated_count}: unique-transform-composed={:?} \
                 transform-composition-calls={} scan-passes={} parent-edge-reads={} (the \
                 enumeration is the door's own shape — edges, never transforms)",
                tally.unique_touched(),
                tally.touched_order.len(),
                tally.scan_passes,
                tally.parent_field_reads
            );
            // (2) The BIT-IDENTITY of every figure across populations.
            let panel: Vec<(u64, [u32; 7])> = outcome
                .members
                .iter()
                .map(|member| {
                    (
                        member.member,
                        [
                            member.position_abs.to_bits(),
                            member.position_rel.to_bits(),
                            member.orientation.to_bits(),
                            member.scale_abs.to_bits(),
                            member.scale_rel.to_bits(),
                            member.shear.to_bits(),
                            member.winding_ok as u32,
                        ],
                    )
                })
                .collect();
            match &baseline {
                None => baseline = Some(panel),
                Some(baseline) => assert_eq!(
                    panel, *baseline,
                    "population N={unrelated_count}: the figure panel moved against the \
                     N=0 baseline — the unrelated data entered the arithmetic (the poison \
                     would surface here)"
                ),
            }
            // Every figure finite (the poison never entered).
            for member in &outcome.members {
                assert!(
                    member.position_abs.is_finite()
                        && member.orientation.is_finite()
                        && member.scale_rel.is_finite()
                        && member.shear.is_finite(),
                    "population N={unrelated_count}: a figure went non-finite"
                );
            }
        }
        // (3) The timing ladder — printed for the record only (the
        // structural instruments above carry the assertion; a timing
        // assert in a shared test binary is flake, not evidence).
        use std::time::Instant;
        for unrelated_count in [0usize, 64, 512, 2048] {
            let objects = d3rec_scene(&affected(unrelated_count));
            let mut samples = Vec::with_capacity(32);
            for _ in 0..32 {
                let mut tally = D3RecTally::default();
                let started = Instant::now();
                let outcome = d3rec_reconstruct(&objects, 3, Some(2), &mut tally)
                    .expect("the timing cell composes");
                samples.push(started.elapsed().as_secs_f64() * 1e3);
                std::hint::black_box(&outcome);
            }
            samples.sort_by(|a, b| a.total_cmp(b));
            let median = samples[16];
            let p99 = samples[(samples.len() - 1) * 99 / 100];
            println!(
                "TRSEXP-D3REC POPULATION TIMING N={unrelated_count}: median={median:.6}ms \
                 p99={p99:.6}ms (32 samples; the slope across the ladder is the record — \
                 no assertion: environment noise is not the subject)"
            );
        }
    }

    /// WITNESS (the D3 wave-2 lane — the door ordering, re-proven at
    /// this head): the SINGULAR-parent refusal fires UPSTREAM of any
    /// matrix recompute (the edit door itself refuses zero-scale
    /// authoring; a legacy save carrying a zero scale chain still
    /// reaches the reparent door, which refuses typed — the raw-save
    /// shape of the P0-EDITOR-2 witness), and the isolated harness
    /// subscribes to the same ordering: given a singular new parent
    /// chain the harness returns `None` (the door-parity precondition)
    /// — it never invents a winding for a singular chain, never
    /// computes a candidate the production path would have refused
    /// before the recompute could run. The door's atomicity re-proves
    /// with it (nothing installed, both fields bit-exact), and the
    /// repaired chain clears the precondition and composes clean
    /// (a translation-only repair reads the noise floor).
    #[test]
    fn trsexp_d3rec_singular_parent_door_precedes_the_harness() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let parent = service.object().id;
        let child = service
            .create_object("Child".to_owned(), [1.0, 0.0, 0.0])
            .unwrap();
        // The singular parent: a raw-saved zero scale axis (the edit
        // doors refuse authoring it — the raw save door is the
        // existing-save form).
        let singular = {
            let mut object = service.object_with(parent).unwrap().clone();
            object.scale = [1.0, 0.0, 1.0];
            object
        };
        let edited = service.document().with_object(singular).unwrap();
        service.save_document(&edited).unwrap();
        let refusal = service
            .set_object_parent(child, Some(parent))
            .expect_err("the singular parent chain refuses the reparent");
        assert!(
            refusal.to_string().contains("singular"),
            "the refusal names the inverse-unavailable rule: {refusal}"
        );
        assert_eq!(
            service.object_with(child).unwrap().parent,
            None,
            "the refused op installed nothing"
        );
        assert_eq!(
            service.object_with(child).unwrap().translation,
            [1.0, 0.0, 0.0],
            "the refused op installed NEITHER field"
        );
        // The harness subscribes to the same ordering: the singular
        // chain names the door-parity precondition — `None`, never an
        // invented winding.
        let objects = service.objects().to_vec();
        let mut tally = D3RecTally::default();
        assert!(
            d3rec_reconstruct(&objects, child, Some(parent), &mut tally).is_none(),
            "the harness must refuse the singular chain (the door fires upstream)"
        );
        // The repaired chain: a nonzero scale through the edit door,
        // the same reparent accepted, and the harness composes clean
        // (a translation-only geometry reads the noise floor on every
        // dimensionless leg).
        service.set_object_scale(parent, [1.0, 1.0, 1.0]).unwrap();
        service.set_object_parent(child, Some(parent)).unwrap();
        let objects = service.objects().to_vec();
        let mut tally = D3RecTally::default();
        let outcome = d3rec_reconstruct(&objects, child, Some(parent), &mut tally)
            .expect("the repaired chain composes");
        let child_member = &outcome.members[0];
        println!(
            "TRSEXP-D3REC SINGULAR-DOOR repaired chain: ori={:e} scale-rel={:e} \
             shear={:e} pos={:e} winding-ok={}",
            child_member.orientation,
            child_member.scale_rel,
            child_member.shear,
            child_member.position_abs,
            outcome.winding_ok
        );
        assert!(
            outcome.winding_ok
                && child_member.orientation < 1e-3
                && child_member.scale_rel < 1e-3
                && child_member.shear < 1e-3
                && child_member.position_abs < 1e-3,
            "the repaired translation-only chain must read clean under the anchor \
             (ori {}, scale-rel {}, shear {}, pos {})",
            child_member.orientation,
            child_member.scale_rel,
            child_member.shear,
            child_member.position_abs
        );
        service.close().unwrap();
        fs::remove_dir_all(&root).unwrap();
    }

    // ═══════════════ LANE-C2 (ee/reparent-evidence) — BATCH C: THE
    // REPARENT EVIDENCE GAP: matched PRESERVABLE and GENUINELY-DAMAGING
    // family pairs at the origin and at large offsets INCLUDING 2⁴⁰,
    // WHOLE-SCENE translation CONTRASTED with large-LOCAL offsets, THREE
    // candidate position rules (the ratified per-axis absolute / the
    // relative / the coordinate-aware) scored against the ISOLATED
    // saved-form reconstruction with independent comparator legs, FALSE
    // ACCEPT and FALSE REFUSAL counted SEPARATELY per rule per family,
    // the undo/redo transitions and the one-ULP neighbourhoods probed,
    // and the enumeration scan audited — parent-edge reads counted
    // ALONGSIDE transform calls as the unrelated population grows (the
    // bounded-composition claim's full evidence, AGENTS priority 3).
    // DIAGNOSTIC ONLY: the LIVE matrix semantics, the 1e-3 position
    // rule and every existing door stay byte-identical at this head —
    // production surfaces untouched, the whole block is cfg(test), and
    // every enforcement question is RETURNED for the owner, never
    // decided. ═══════════════

    /// The lane-C2 candidate position rules — the THREE shapes the
    /// measured record's open position question carries (#327, DECISIONS
    /// lines 9570-9572: the future rule's position bound "in RELATIVE
    /// form (or scoped to the ratified coordinate class; the measured
    /// necessity above — the absolute class is not units-invariant)").
    /// The dimensionless trio (orientation / scale / shear) is CONSTANT
    /// across candidates — the candidates answer the POSITION leg's
    /// shape only. ANCHOR CONTINUITY: the 1e-3 anchor IS
    /// [`D3REC_ANCHOR`] (no new number); the coordinate-aware floor
    /// `1.0` keeps the ratified per-axis absolute class verbatim below
    /// |coordinate| = 1 and relaxes only above it — the record's own
    /// "scoped" remedy form. Nothing here is proposed for enforcement.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum C2Rule {
        Absolute,
        Relative,
        CoordinateAware,
    }

    impl C2Rule {
        fn label(&self) -> &'static str {
            match self {
                Self::Absolute => "absolute",
                Self::Relative => "relative",
                Self::CoordinateAware => "coordinate-aware",
            }
        }
    }

    /// The per-axis position reading under one candidate rule, RAW
    /// (no threshold applied): the max over the three axes of
    /// |rebuilt − original| under the rule's own normalization. The
    /// absolute and relative readings re-derive the frozen
    /// [`D3RecMember`] figures bit-for-bit (the same arithmetic in the
    /// same order — `c2_score_cell` self-checks the equality at every
    /// call); the coordinate-aware reading is the candidate's own
    /// arithmetic.
    fn c2_position_under(rule: C2Rule, member: &D3RecMember) -> f32 {
        (0..3)
            .map(|axis| {
                let delta = (member.rebuilt_chord[3][axis] - member.original_chord[3][axis]).abs();
                let magnitude = match rule {
                    C2Rule::Absolute => 1.0,
                    C2Rule::Relative => member.original_chord[3][axis]
                        .abs()
                        .max(member.rebuilt_chord[3][axis].abs())
                        .max(f32::MIN_POSITIVE),
                    C2Rule::CoordinateAware => 1.0f32
                        .max(member.original_chord[3][axis].abs())
                        .max(member.rebuilt_chord[3][axis].abs()),
                };
                delta / magnitude
            })
            .fold(0.0f32, f32::max)
    }

    /// The pre-registered ground-truth classes: PRESERVABLE (a
    /// legitimate reparent — no real damage), ADMITTED-CEILING (a real
    /// sub-ceiling damage inside the ratified tolerance's own admitted
    /// class — the corridor's first damaged cell, neither a false
    /// refusal nor a false accept), GENUINE-DAMAGE (the owner-ordered
    /// first class: real damage confirmed by a CLOSED-FORM analysis leg
    /// or a pinned study figure — the 2⁴⁰ counterpart of the record's
    /// one dimensionless-clean construction).
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum C2Truth {
        Preservable,
        AdmittedCeiling,
        GenuineDamage,
    }

    impl C2Truth {
        fn label(&self) -> &'static str {
            match self {
                Self::Preservable => "PRESERVABLE",
                Self::AdmittedCeiling => "ADMITTED-CEILING",
                Self::GenuineDamage => "GENUINE-DAMAGE",
            }
        }
    }

    /// The offset shape a cell's scene rides: the origin base, or the
    /// WHOLE-SCENE translation at 2⁴⁰ (every object's local translated
    /// by the same dyadic offset — the frame slide). The offset is
    /// dyadic so the translation-only door's arithmetic stays EXACT at
    /// the class: the whole-scene arm isolates the reconstruction
    /// path's own ulp-of-coordinates reading instead of borrowing a
    /// rounding step from the offset itself.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum C2Offset {
        Origin,
        SceneShiftP40,
        RootShiftP20,
        RootShiftP40,
    }

    impl C2Offset {
        fn label(&self) -> &'static str {
            match self {
                Self::Origin => "origin",
                Self::SceneShiftP40 => "scene-shift-2p40",
                Self::RootShiftP20 => "root-shift-2p20",
                Self::RootShiftP40 => "root-shift-2p40",
            }
        }
    }

    /// The 2⁴⁰ unit and the lane's dyadic shift vector (exact at the
    /// class: every coordinate below lands on an exact grid point).
    const C2_UNIT_K: f32 = 1_099_511_627_776.0f32; // 2^40
    const C2_ROOT_UNIT_K: f32 = 1_048_576.0f32; // 2^20: large, but not input-rounding-erased
    const C2_SHIFT: [f32; 3] = [1.0, -0.5, 0.25];

    /// The confirmation leg one cell carries: the analysis or pinned
    /// figure that grounds its PRE-REGISTERED truth class — a cell's
    /// classification is never read from its own verdict alone (the
    /// CATCH-class analytic-confirmation contract, frozen-leg slacks
    /// reused).
    #[derive(Clone)]
    enum C2Confirm {
        None,
        /// The study's uniform-corridor recorded set, re-pinned through
        /// this battery's entry (leg three's digit-exact pattern).
        CorridorEntryPin,
        /// The parent-axis amplification law: the construction's own
        /// (ratio, theta, radius) through the closed-form chain.
        RollLaw(f32, f32, Option<f32>),
        /// The (2,1,1)×45° broken boundary's recorded figures.
        BoundaryFigures,
        /// The gimbal pole cell's noise-floor contract.
        PoleNoiseFloor,
        /// The admitted-ceiling band gate (0.9e-3, anchor).
        AdmittedCeiling,
    }

    /// One cell of the lane-C2 evidence table.
    #[derive(Clone)]
    struct C2Cell {
        name: &'static str,
        family: &'static str,
        truth: C2Truth,
        offset: C2Offset,
        sign: f32,
        spec: Vec<D3RecSpecRow>,
        reparent: (usize, usize),
        grandchild: Option<usize>,
        confirm: C2Confirm,
    }

    impl C2Cell {
        /// The same cell under the whole-scene 2⁴⁰ shift (the name
        /// carries the offset; the corridor entry-pin does not
        /// re-apply at the shifted frame — the pin belongs to the
        /// study's unit-scale record).
        fn with_scene_shift(mut self) -> Self {
            self.offset = C2Offset::SceneShiftP40;
            self.name = leaked(&format!("{}-at-scene2p40", self.name));
            self.spec = self
                .spec
                .iter()
                .map(|(name, parent, translation, rotation, scale)| {
                    (
                        *name,
                        *parent,
                        [
                            translation[0] + C2_UNIT_K * C2_SHIFT[0],
                            translation[1] + C2_UNIT_K * C2_SHIFT[1],
                            translation[2] + C2_UNIT_K * C2_SHIFT[2],
                        ],
                        *rotation,
                        *scale,
                    )
                })
                .collect();
            if let C2Confirm::CorridorEntryPin = self.confirm {
                self.confirm = C2Confirm::None;
            }
            self
        }

        /// Translate only root rows. Child and grandchild locals stay
        /// invariant, isolating root-frame motion from whole-scene motion.
        fn with_root_shift(self) -> Self {
            self.with_root_shift_unit(C2_ROOT_UNIT_K, C2Offset::RootShiftP20, "root2p20")
        }

        /// The separate 2⁴⁰ input-rounding diagnostic. It is not a rule
        /// census cell: large root coordinates can erase the source damage
        /// before reconstruction, which must be reported as input rounding.
        fn with_root_shift_p40(self) -> Self {
            self.with_root_shift_unit(C2_UNIT_K, C2Offset::RootShiftP40, "root2p40")
        }

        fn with_root_shift_unit(mut self, unit: f32, offset: C2Offset, suffix: &str) -> Self {
            self.offset = offset;
            self.name = leaked(&format!("{}-at-{}", self.name, suffix));
            self.spec = self
                .spec
                .iter()
                .map(|(name, parent, translation, rotation, scale)| {
                    let translation = if parent.is_none() {
                        [
                            translation[0] + unit * C2_SHIFT[0],
                            translation[1] + unit * C2_SHIFT[1],
                            translation[2] + unit * C2_SHIFT[2],
                        ]
                    } else {
                        *translation
                    };
                    (*name, *parent, translation, *rotation, *scale)
                })
                .collect();
            if let C2Confirm::CorridorEntryPin = self.confirm {
                self.confirm = C2Confirm::None;
            }
            self
        }
    }

    /// A table name living for the panel's whole run (the shifted and
    /// perturbed cells' labels are built at runtime; ONE allocation
    /// per label inside a cfg(test) table — the leak is the lifetime
    /// the &'static str panel format needs).
    fn leaked(label: &str) -> &'static str {
        Box::leak(label.to_owned().into_boxed_str())
    }

    /// One rule's census over the table run: FALSE-REFUSALS (a
    /// preservable/ceiling cell a rule catches) and FALSE-ACCEPTS (a
    /// genuine-damage cell a rule passes) counted SEPARATELY per rule —
    /// the two error classes carry different costs and the table must
    /// let the owner see both.
    #[derive(Default)]
    struct C2Census {
        false_refusals: [Vec<(&'static str, f32, bool)>; 3],
        false_accepts: [Vec<&'static str>; 3],
    }

    /// One member's scored reading under the rule space.
    struct C2Reading {
        member: u64,
        position_abs: f32,
        position_rel: f32,
        position_ca: f32,
        dimless_worst: f32,
        winding_ok: bool,
        raws: [f32; 3],
        catch_under: [bool; 3],
    }

    /// The cell runner: the isolated reconstruction on the cell's
    /// scene, the rule-space scoring on the read-back figures, the
    /// confirmation legs, and the census events. Structural violations
    /// panic with the cell's name (never launders a broken input);
    /// TRUTH-vs-verdict events are TALLIED for the census, never fatal
    /// here — the battery's contract assertions run after every panel
    /// has printed, so a finding lands as evidence first.
    fn c2_score_cell(cell: &C2Cell, census: &mut C2Census) -> Vec<C2Reading> {
        let objects = d3rec_scene(&cell.spec);
        let child_id = cell.reparent.0 as u64 + 1;
        let new_parent_id = cell.reparent.1 as u64 + 1;
        let mut tally = D3RecTally::default();
        let outcome = d3rec_reconstruct(&objects, child_id, Some(new_parent_id), &mut tally)
            .unwrap_or_else(|| panic!("cell {}: the trial scene composes", cell.name));
        assert!(
            outcome.winding_ok,
            "cell {}: the sign-winding rule must survive the saved form",
            cell.name
        );
        // The confirmation legs (the analysis teeth — no arithmetic
        // shared with the measured path).
        match &cell.confirm {
            C2Confirm::CorridorEntryPin => {
                let child = &outcome.members[0];
                assert!(
                    (child.position_abs - 9.536743e-7).abs() < 1e-9
                        && (child.orientation - 1.7881393e-7).abs() < 1e-9
                        && (child.scale_abs - 1.7881393e-7).abs() < 1e-9
                        && (child.shear - 3.3350048e-8).abs() < 1e-9,
                    "cell {}: the uniform corridor's recorded set must reproduce \
                     through the lane-C2 entry (pos {} ori {} scale {} shear {})",
                    cell.name,
                    child.position_abs,
                    child.orientation,
                    child.scale_abs,
                    child.shear
                );
            }
            C2Confirm::RollLaw(ratio, theta, radius) => {
                let law = d3rec_analytic_roll_law(*ratio, *theta, *radius);
                let child = &outcome.members[0];
                assert!(
                    (child.orientation - law[0]).abs() < 1e-5 + 1e-5 * law[0]
                        && (child.scale_abs - law[1]).abs() < 1e-5 + 1e-5 * law[1],
                    "cell {}: the measured ori/scale ({}/{}) must sit on the analytic \
                     law ({}/{}) within the derivation slack",
                    cell.name,
                    child.orientation,
                    child.scale_abs,
                    law[0],
                    law[1]
                );
                if radius.is_some()
                    && let Some(member) = outcome.members.get(1)
                {
                    // The origin arm carries the study's recorded swing
                    // digit band; the whole-scene-shifted arm carries the
                    // SAME swing through the frame-scaled chord — the
                    // unit-invariance law's coordinate-side counterpart
                    // (the record's "bit-identical at every unit"
                    // finding: the swing scales with the frame's unit —
                    // measured law·2⁴⁰ to 7 digits at the shifted frame).
                    let (target, slack) = match cell.offset {
                        C2Offset::Origin | C2Offset::RootShiftP20 => (law[2], 2e-3),
                        C2Offset::SceneShiftP40 | C2Offset::RootShiftP40 => {
                            (law[2] * C2_UNIT_K, 1e-5 * law[2] * C2_UNIT_K)
                        }
                    };
                    assert!(
                        (member.position_abs - target).abs() < slack,
                        "cell {}: the member's position swing {} must sit on the {} \
                         swing-law target {target:e} (the {} frame's own scale)",
                        cell.name,
                        member.position_abs,
                        if matches!(cell.offset, C2Offset::Origin | C2Offset::RootShiftP20) {
                            "recorded"
                        } else {
                            "frame-scaled"
                        },
                        cell.offset.label(),
                    );
                }
            }
            C2Confirm::BoundaryFigures => {
                let child = &outcome.members[0];
                assert!(
                    (child.orientation - 2.5989324e-1).abs() < 1e-6
                        && (child.scale_abs - 2.5000006e-1).abs() < 1e-6,
                    "cell {}: the (2,1,1)×45° boundary's recorded figures must \
                     re-measure (ori {} scale {})",
                    cell.name,
                    child.orientation,
                    child.scale_abs
                );
            }
            C2Confirm::PoleNoiseFloor => {
                let worst = outcome
                    .members
                    .iter()
                    .map(|member| member.orientation.max(member.scale_rel).max(member.shear))
                    .fold(0.0f32, f32::max);
                assert!(
                    worst < D3REC_ANCHOR,
                    "cell {}: the pole cell's dimensionless worst must hold the \
                     noise floor (measured {worst:e})",
                    cell.name
                );
            }
            C2Confirm::AdmittedCeiling => {
                let child = &outcome.members[0];
                assert!(
                    child.orientation < D3REC_ANCHOR && child.orientation > 0.9e-3,
                    "cell {}: the admitted-ceiling arm must read inside the \
                     study's band (0.9e-3, 1e-3): orientation {}",
                    cell.name,
                    child.orientation
                );
            }
            C2Confirm::None => {}
        }
        // The rule-space scoring on every member.
        let mut readings = Vec::with_capacity(outcome.members.len());
        for member in &outcome.members {
            let raws = [
                c2_position_under(C2Rule::Absolute, member),
                c2_position_under(C2Rule::Relative, member),
                c2_position_under(C2Rule::CoordinateAware, member),
            ];
            // The self-check: the re-derived readings equal the frozen
            // figures bit-for-bit (a rule/carrier fork fails HERE).
            assert_eq!(
                raws[0].to_bits(),
                member.position_abs.to_bits(),
                "cell {}: the rule's absolute reading must re-derive the frozen figure",
                cell.name
            );
            assert_eq!(
                raws[1].to_bits(),
                member.position_rel.to_bits(),
                "cell {}: the rule's relative reading must re-derive the frozen figure",
                cell.name
            );
            let dimless_worst = member.orientation.max(member.scale_rel).max(member.shear);
            let dimensionless_fires = dimless_worst > D3REC_ANCHOR;
            let catch_under = [
                raws[0] > D3REC_ANCHOR || dimensionless_fires,
                raws[1] > D3REC_ANCHOR || dimensionless_fires,
                raws[2] > D3REC_ANCHOR || dimensionless_fires,
            ];
            readings.push(C2Reading {
                member: member.member,
                position_abs: member.position_abs,
                position_rel: member.position_rel,
                position_ca: raws[2],
                dimless_worst,
                winding_ok: member.winding_ok,
                raws,
                catch_under,
            });
        }
        // The census events (SEPARATE per rule — the table's headline).
        let dimensionless_clean = readings
            .iter()
            .all(|reading| reading.dimless_worst <= D3REC_ANCHOR);
        for index in 0..3 {
            match (cell.truth, readings.iter().any(|r| r.catch_under[index])) {
                (C2Truth::Preservable | C2Truth::AdmittedCeiling, true) => {
                    let fired = readings
                        .iter()
                        .find(|reading| reading.catch_under[index])
                        .map_or(0.0, |reading| reading.raws[index]);
                    census.false_refusals[index].push((cell.name, fired, dimensionless_clean));
                }
                (C2Truth::GenuineDamage, false) => census.false_accepts[index].push(cell.name),
                _ => {}
            }
        }
        readings
    }

    /// The lane-C2 cell list: the family constructors. The BASE shapes
    /// reuse the study's own constructions digit-for-digit (the
    /// corridor trio, the owner's amplifier, the offset grandchildren,
    /// the reflection and quarter-turn classes, the established
    /// pole-cell list, the (2,1,1)×45° boundary) so every figure stays
    /// comparable against the frozen record. The origin band carries the
    /// 23 base cells; the root-only and whole-scene bands each mirror every
    /// cell at their respective large-coordinate frame.
    fn c2_case_cells() -> Vec<C2Cell> {
        let mut cells: Vec<C2Cell> = Vec::new();
        // F1 — the uniform-power corridor (P): the study's uniform
        // class + the pivot-offset arm (the child's own local pivot at
        // a distinct quadrant — the pivot-offset item's origin side).
        for (name, child_translation) in [
            ("uniform-power-origin", [1.25, 0.5, -1.5f32]),
            (
                "uniform-power-pivot-neg-quadrant-origin",
                [-3.5, 2.25, 0.75],
            ),
        ] {
            cells.push(C2Cell {
                name,
                family: "uniform-power",
                truth: C2Truth::Preservable,
                offset: C2Offset::Origin,
                sign: 1.0,
                spec: vec![
                    (
                        "OldParent",
                        None,
                        [10.0, -5.0, 3.0],
                        [0.3, 0.4, 0.5],
                        [1.0; 3],
                    ),
                    (
                        "NewParent",
                        None,
                        [10.0, -5.0, 3.0],
                        [0.3, 0.4, 0.5],
                        [2.0; 3],
                    ),
                    (
                        "Child",
                        Some(0),
                        child_translation,
                        [0.2, 0.3, 0.4],
                        [1.0; 3],
                    ),
                ],
                reparent: (2, 1),
                grandchild: None,
                confirm: if child_translation[0] == 1.25 {
                    C2Confirm::CorridorEntryPin
                } else {
                    C2Confirm::None
                },
            });
        }
        // F2 — the shear lattice: the admitted-ceiling P arms (+/-)
        // and the anchor-crossing D arms at BOTH signs (the owner's
        // amplifier class, the closed-form law's own gates).
        for (name, theta, truth) in [
            (
                "shear-lattice-ceiling-plus-origin",
                1e-9f32,
                C2Truth::AdmittedCeiling,
            ),
            (
                "shear-lattice-ceiling-minus-origin",
                -1e-9f32,
                C2Truth::AdmittedCeiling,
            ),
            (
                "shear-lattice-damage-plus-origin",
                1e-5f32,
                C2Truth::GenuineDamage,
            ),
            (
                "shear-lattice-damage-minus-origin",
                -1e-5f32,
                C2Truth::GenuineDamage,
            ),
        ] {
            let confirm = match truth {
                C2Truth::AdmittedCeiling => C2Confirm::AdmittedCeiling,
                C2Truth::GenuineDamage => C2Confirm::RollLaw(1000.0, theta, None),
                C2Truth::Preservable => C2Confirm::None,
            };
            cells.push(C2Cell {
                name,
                family: "shear-lattice",
                truth,
                offset: C2Offset::Origin,
                sign: if theta > 0.0 { 1.0 } else { -1.0 },
                spec: vec![
                    ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    (
                        "NewParent",
                        None,
                        [10.0, -5.0, 3.0],
                        [0.0; 3],
                        [1000.0, 1.0, 1.0],
                    ),
                    (
                        "Child",
                        Some(0),
                        [1.25, 0.5, -1.5],
                        [0.0, 0.0, theta],
                        [1.0; 3],
                    ),
                ],
                reparent: (2, 1),
                grandchild: None,
                confirm,
            });
        }
        // F3 — the descendant swing: the P corridor (three offset
        // grandchildren — the legitimate descendant control) and the
        // owner D cell at BOTH offset signs (the swing law's gate; the
        // X-offset column-0 law rides by construction).
        for (name, offset) in [
            ("descendant-corridor-x-origin", [0.5, 0.0, 0.0f32]),
            ("descendant-corridor-y-origin", [0.0, 0.5, 0.0f32]),
            ("descendant-corridor-z-origin", [0.0, 0.0, 0.5f32]),
        ] {
            cells.push(C2Cell {
                name,
                family: "descendant-swing",
                truth: C2Truth::Preservable,
                offset: C2Offset::Origin,
                sign: 1.0,
                spec: vec![
                    ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    (
                        "NewParent",
                        None,
                        [10.0, -5.0, 3.0],
                        [0.3, 0.4, 0.5],
                        [2.0; 3],
                    ),
                    (
                        "Child",
                        Some(0),
                        [1.25, 0.5, -1.5],
                        [0.1, 0.2, 0.3],
                        [1.0; 3],
                    ),
                    ("Grandchild", Some(2), offset, [0.0; 3], [1.0; 3]),
                ],
                reparent: (2, 1),
                grandchild: Some(3),
                confirm: C2Confirm::None,
            });
        }
        for sign in [1.0f32, -1.0] {
            let theta = sign * 1e-5;
            cells.push(C2Cell {
                name: if sign > 0.0 {
                    "descendant-swing-plus-origin"
                } else {
                    "descendant-swing-minus-origin"
                },
                family: "descendant-swing",
                truth: C2Truth::GenuineDamage,
                offset: C2Offset::Origin,
                sign,
                spec: vec![
                    ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    (
                        "NewParent",
                        None,
                        [10.0, -5.0, 3.0],
                        [0.0; 3],
                        [1000.0, 1.0, 1.0],
                    ),
                    (
                        "Child",
                        Some(0),
                        [1.25, 0.5, -1.5],
                        [0.0, 0.0, theta],
                        [1.0; 3],
                    ),
                    (
                        "Grandchild",
                        Some(2),
                        [0.0, sign * 0.5, 0.0],
                        [0.0; 3],
                        [1.0; 3],
                    ),
                ],
                reparent: (2, 1),
                grandchild: Some(3),
                confirm: C2Confirm::RollLaw(1000.0, theta, Some(0.5)),
            });
        }
        // F4 — the reflection class: the clean P arm (the exactly-zero
        // dimensionless leg) and the mirror-attacker D arms at both
        // rolls (the winding's signed scale carries the sign through;
        // the law's unit-column normalization gates the figures at both
        // signs).
        cells.push(C2Cell {
            name: "reflection-clean-origin",
            family: "reflection",
            truth: C2Truth::Preservable,
            offset: C2Offset::Origin,
            sign: 1.0,
            spec: vec![
                ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "NewParent",
                    None,
                    [10.0, -5.0, 3.0],
                    [0.0; 3],
                    [-2.0, 1.0, 1.0],
                ),
                ("Child", Some(0), [1.25, 0.5, -1.5], [0.0; 3], [1.0; 3]),
            ],
            reparent: (2, 1),
            grandchild: None,
            confirm: C2Confirm::None,
        });
        for sign in [1.0f32, -1.0] {
            let theta = sign * 1e-5;
            cells.push(C2Cell {
                name: if sign > 0.0 {
                    "reflection-mirror-damage-plus-origin"
                } else {
                    "reflection-mirror-damage-minus-origin"
                },
                family: "reflection",
                truth: C2Truth::GenuineDamage,
                offset: C2Offset::Origin,
                sign,
                spec: vec![
                    ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    (
                        "NewParent",
                        None,
                        [10.0, -5.0, 3.0],
                        [0.0; 3],
                        [-1000.0, 1.0, 1.0],
                    ),
                    (
                        "Child",
                        Some(0),
                        [1.25, 0.5, -1.5],
                        [0.0, 0.0, theta],
                        [1.0; 3],
                    ),
                ],
                reparent: (2, 1),
                grandchild: None,
                confirm: C2Confirm::RollLaw(1000.0, theta, None),
            });
        }
        // F5 — the established pole-crossing cells (the case matrix's
        // named item): all seven at the origin — the noise-floor
        // contract re-proven through this battery's entries; BOTH
        // signs ride the cell list's own pitch signs.
        for (name, pitch) in [
            (
                "pole-crossing-plus-half-pi-origin",
                std::f32::consts::FRAC_PI_2,
            ),
            (
                "pole-crossing-minus-half-pi-origin",
                -std::f32::consts::FRAC_PI_2,
            ),
            (
                "pole-crossing-plus-half-pi-minus-1e-3-origin",
                std::f32::consts::FRAC_PI_2 - 1e-3,
            ),
            (
                "pole-crossing-minus-half-pi-plus-1e-3-origin",
                -std::f32::consts::FRAC_PI_2 + 1e-3,
            ),
            (
                "pole-crossing-plus-half-pi-plus-1e-3-origin",
                std::f32::consts::FRAC_PI_2 + 1e-3,
            ),
            (
                "pole-crossing-plus-half-pi-plus-2e-3-origin",
                std::f32::consts::FRAC_PI_2 + 2e-3,
            ),
            (
                "pole-crossing-minus-half-pi-minus-2e-3-origin",
                -std::f32::consts::FRAC_PI_2 - 2e-3,
            ),
        ] {
            cells.push(C2Cell {
                name,
                family: "pole-crossing",
                truth: C2Truth::Preservable,
                offset: C2Offset::Origin,
                sign: if pitch > 0.0 { 1.0 } else { -1.0 },
                spec: vec![
                    ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    ("NewParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    (
                        "Child",
                        Some(0),
                        [1.25, 0.5, -1.5],
                        [pitch, 0.3, 0.4],
                        [1.0; 3],
                    ),
                ],
                reparent: (2, 1),
                grandchild: None,
                confirm: C2Confirm::PoleNoiseFloor,
            });
        }
        // F6 — the representability pair: the exactly-representable
        // quarter turn (P, the exactly-zero class) and the broken
        // (2,1,1)×45° boundary (D by the study's pinned figures — the
        // dimensionless legs' own teeth at unit attacker scale).
        cells.push(C2Cell {
            name: "quarter-turn-origin",
            family: "representability",
            truth: C2Truth::Preservable,
            offset: C2Offset::Origin,
            sign: 1.0,
            spec: vec![
                ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "NewParent",
                    None,
                    [10.0, -5.0, 3.0],
                    [0.0, std::f32::consts::FRAC_PI_2, 0.0],
                    [1.0; 3],
                ),
                ("Child", Some(0), [1.25, 0.5, -1.5], [0.0; 3], [1.0; 3]),
            ],
            reparent: (2, 1),
            grandchild: None,
            confirm: C2Confirm::None,
        });
        cells.push(C2Cell {
            name: "boundary-45deg-origin",
            family: "representability",
            truth: C2Truth::GenuineDamage,
            offset: C2Offset::Origin,
            sign: 1.0,
            spec: vec![
                ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "NewParent",
                    None,
                    [10.0, -5.0, 3.0],
                    [0.0; 3],
                    [2.0, 1.0, 1.0],
                ),
                (
                    "Child",
                    Some(0),
                    [1.25, 0.5, -1.5],
                    [0.0, 0.0, std::f32::consts::FRAC_PI_4],
                    [1.0; 3],
                ),
            ],
            reparent: (2, 1),
            grandchild: None,
            confirm: C2Confirm::BoundaryFigures,
        });
        // The ROOT-ONLY and WHOLE-SCENE 2⁴⁰ shifts of every cell. Root-only
        // moves root rows while child locals stay invariant; the whole-scene
        // arm moves every local and remains the separate frame-slide control.
        let root_shifted: Vec<C2Cell> =
            cells.iter().cloned().map(C2Cell::with_root_shift).collect();
        let shifted: Vec<C2Cell> = cells
            .iter()
            .cloned()
            .map(C2Cell::with_scene_shift)
            .collect();
        cells.extend(root_shifted);
        cells.extend(shifted);
        cells
    }

    /// MEASUREMENT (LANE-C2 BATCH C — THE EVIDENCE TABLE): every cell
    /// scored under the three candidate position rules against the
    /// isolated reconstruction; FALSE-REFUSALS and FALSE-ACCEPTS counted
    /// SEPARATELY per rule; the origin band holds the ratified window on
    /// every leg and the large-offset band carries the recorded artifact
    /// class (position-alone, absolute-rule-only).
    #[test]
    fn trsexp_c2_matched_pairs_score_three_position_rules() {
        let cells = c2_case_cells();
        let mut census = C2Census::default();
        let mut origin_cells = 0usize;
        let mut shifted_cells = 0usize;
        let mut root_shifted_cells = 0usize;
        for cell in &cells {
            match cell.offset {
                C2Offset::Origin => origin_cells += 1,
                C2Offset::SceneShiftP40 => shifted_cells += 1,
                C2Offset::RootShiftP20 => root_shifted_cells += 1,
                // The 2⁴⁰ root diagnostic is deliberately outside this census.
                C2Offset::RootShiftP40 => {}
            }
            let readings = c2_score_cell(cell, &mut census);
            println!(
                "TRSEXP-C2 TABLE cell={} family={} truth={} offset={} sign={:+.0} \
                 members={}",
                cell.name,
                cell.family,
                cell.truth.label(),
                cell.offset.label(),
                cell.sign,
                readings.len()
            );
            for reading in &readings {
                println!(
                    "TRSEXP-C2 TABLE   member {}: pos-abs={:e} pos-rel={:e} pos-ca={:e} \
                     dimless={:e} winding-ok={} | absolute={}{} relative={}{} \
                     coord-aware={}{}",
                    reading.member,
                    reading.position_abs,
                    reading.position_rel,
                    reading.position_ca,
                    reading.dimless_worst,
                    reading.winding_ok,
                    reading.raws[0],
                    if reading.catch_under[0] {
                        " CATCH"
                    } else {
                        " PASS"
                    },
                    reading.raws[1],
                    if reading.catch_under[1] {
                        " CATCH"
                    } else {
                        " PASS"
                    },
                    reading.raws[2],
                    if reading.catch_under[2] {
                        " CATCH"
                    } else {
                        " PASS"
                    },
                );
            }
        }
        // The census: per rule, the two error classes SEPARATE.
        let rules = [C2Rule::Absolute, C2Rule::Relative, C2Rule::CoordinateAware];
        for (index, rule) in rules.into_iter().enumerate() {
            println!(
                "TRSEXP-C2 CENSUS rule={}: false-refusals={} {:?} false-accepts={} {:?}",
                rule.label(),
                census.false_refusals[index].len(),
                census.false_refusals[index],
                census.false_accepts[index].len(),
                census.false_accepts[index],
            );
        }
        println!(
            "TRSEXP-C2 TABLE cells: origin={origin_cells} scene-shift-2p40={shifted_cells} root-shift-2p20={root_shifted_cells}"
        );
        // (a) The measurement's headline: NO rule passes genuine damage
        // (the owner-ordered same-scale damage must CATCH on every
        // candidate — a false accept is a stop-and-report finding, and
        // the census carries its names).
        for (index, rule) in rules.into_iter().enumerate() {
            assert!(
                census.false_accepts[index].is_empty(),
                "the false-accept census: a genuine-damage cell passed {} — {:?} \
                 (the same-scale damage must CATCH on every candidate)",
                rule.label(),
                census.false_accepts[index],
            );
        }
        // (b) The relative and coordinate-aware forms hold the ratified
        // window at EVERY offset (their measured claim).
        for index in [1usize, 2] {
            assert!(
                census.false_refusals[index].is_empty(),
                "the {:?} form refused a legitimate cell at every offset — {:?} \
                 (its measured claim is the clean window)",
                rules[index].label(),
                census.false_refusals[index],
            );
        }
        // (c) The absolute form's false refusals exist ONLY in the
        // large-offset band and ONLY as position-alone artifacts (the
        // recorded units finding — the census entries carry the
        // evidence).
        for (name, _fired, dimensionless_clean) in census.false_refusals[0].clone() {
            let cell = cells
                .iter()
                .find(|cell| cell.name == name)
                .unwrap_or_else(|| panic!("the census names cell {name} — it exists"));
            assert!(
                matches!(
                    cell.offset,
                    C2Offset::SceneShiftP40 | C2Offset::RootShiftP20
                ),
                "absolute-rule false refusal {name} sits at {} — the origin band must \
                 hold on every leg",
                cell.offset.label()
            );
            assert!(
                dimensionless_clean,
                "absolute-rule false refusal {name} fired a DIMENSIONLESS leg — the \
                 artifact class is position-alone (the study's units finding)",
            );
        }
        println!(
            "TRSEXP-C2 TABLE DONE: {} cells ({origin_cells}+{shifted_cells}+{root_shifted_cells}); \
             false-accepts=0 (contract); absolute false-refusals confined to the \
             large-offset artifact band",
            cells.len()
        );

        // Separate input-rounding diagnostic, outside the rule census. At
        // 2⁴⁰ the root translation changes the source chord and can erase
        // the original damage before reconstruction; that is input rounding,
        // not a candidate rule falsely accepting a valid geometry.
        let origin = cells
            .iter()
            .find(|cell| cell.name == "descendant-swing-plus-origin")
            .expect("the genuine-damage origin cell exists")
            .clone();
        let rounded = origin.clone().with_root_shift_p40();
        let reconstruct = |cell: &C2Cell| {
            let objects = d3rec_scene(&cell.spec);
            let mut tally = D3RecTally::default();
            d3rec_reconstruct(
                &objects,
                (cell.reparent.0 + 1) as u64,
                Some((cell.reparent.1 + 1) as u64),
                &mut tally,
            )
            .expect("the diagnostic scene composes")
        };
        let before = reconstruct(&origin);
        let after = reconstruct(&rounded);
        let before_member = &before.members[1];
        let after_member = &after.members[1];
        assert!(before_member.position_abs > D3REC_ANCHOR);
        assert_eq!(after_member.position_abs, 0.0);
        assert_ne!(before_member.original_chord, after_member.original_chord);
        println!(
            "TRSEXP-C2 INPUT-ROUNDING origin-position={:e} root2p40-position={:e} source-chord-changed={}",
            before_member.position_abs,
            after_member.position_abs,
            before_member.original_chord != after_member.original_chord
        );
    }

    /// MEASUREMENT (LANE-C2 BATCH C — THE LARGE-OFFSET CONTRAST AT THE
    /// LIVE DOOR): the translation-only door's verdicts on the offset
    /// arms THROUGH THE REAL OP (the frozen row shape's own builder),
    /// the whole-scene 2⁴⁰ contrast (frame slide: the door rides exact
    /// dyadic arithmetic; the reconstruction alone carries the
    /// ulp-of-coordinates artifact) versus the author1-d cancellation
    /// class at both the canonical and the 2⁴⁰-scaled local magnitudes
    /// (door-binding: both doors recompute the SAME rounding — the
    /// parity re-proven, the absolute leg the only candidate that tracks
    /// the door's own refusal).
    #[test]
    fn trsexp_c2_large_offsets_confront_the_live_door() {
        let shifted_spec = |spec: Vec<D3RecSpecRow>| -> Vec<D3RecSpecRow> {
            spec.iter()
                .map(|(name, parent, translation, rotation, scale)| {
                    (
                        *name,
                        *parent,
                        [
                            translation[0] + C2_UNIT_K * C2_SHIFT[0],
                            translation[1] + C2_UNIT_K * C2_SHIFT[1],
                            translation[2] + C2_UNIT_K * C2_SHIFT[2],
                        ],
                        *rotation,
                        *scale,
                    )
                })
                .collect()
        };
        // (a) The whole-scene 2⁴⁰ P arm: the door accepts (the
        // translation-only arithmetic is exact at the dyadic class); the
        // reconstruction's ABSOLUTE leg reads the ulp-of-coordinates
        // artifact (the recorded (1e5, 1e7) band) while the dimensionless
        // trio stays clean and the relative / coordinate-aware forms
        // pass.
        let arm_a = D3RecRow {
            name: "door-shift-p40-preservable",
            spec: shifted_spec(vec![
                ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "NewParent",
                    None,
                    [10.0, -5.0, 3.0],
                    [0.3, 0.4, 0.5],
                    [2.0; 3],
                ),
                (
                    "Child",
                    Some(0),
                    [1.25, 0.5, -1.5],
                    [0.2, 0.3, 0.4],
                    [1.0; 3],
                ),
            ]),
            reparent: (2, 1),
            grandchild: None,
            door_accepts: true,
            dimensionless_ok: true,
            position_class: "artifact",
            analytic: None,
        };
        // (b) The whole-scene 2⁴⁰ GENUINE-DAMAGE arm: the owner-ordered
        // same-scale cell — the door CANNOT see it (its per-axis
        // translation recompute reads zero) and ACCEPTS; the
        // reconstruction's dimensionless legs catch it at the
        // unit-invariant law (the 0.995-class breakage rides through).
        let arm_b = D3RecRow {
            name: "door-shift-p40-genuine-damage",
            spec: shifted_spec(vec![
                ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "NewParent",
                    None,
                    [10.0, -5.0, 3.0],
                    [0.0; 3],
                    [1000.0, 1.0, 1.0],
                ),
                (
                    "Child",
                    Some(0),
                    [1.25, 0.5, -1.5],
                    [0.0, 0.0, 1e-5],
                    [1.0; 3],
                ),
            ]),
            reparent: (2, 1),
            grandchild: None,
            door_accepts: true,
            dimensionless_ok: false,
            position_class: "shift-damage",
            analytic: Some((1000.0, 1e-5, None)),
        };
        // (c) The author1-d cancellation class, canonical magnitudes: the
        // door REFUSES (the ratified absolute class — installing nothing);
        // the reconstruction's dimensionless legs stay EXACTLY zero (a
        // pure-translation geometry) and its absolute leg fires in the
        // SAME class (the parity of both doors).
        let arm_c = D3RecRow {
            name: "door-cancellation-author1d",
            spec: vec![
                (
                    "NewParent",
                    None,
                    [-424_124.5, 0.0, 0.0],
                    [0.0; 3],
                    [1.0; 3],
                ),
                ("Child", None, [458_890.6, 0.0, 0.0], [0.0; 3], [1.0; 3]),
            ],
            reparent: (1, 0),
            grandchild: None,
            door_accepts: false,
            dimensionless_ok: true,
            position_class: "door-parity",
            analytic: None,
        };
        // (d) The SAME class at the 2⁴⁰ local magnitudes (the large-LOCAL
        // offset arm — power-of-two scaling preserves the mantissa
        // rounding exactly, so the cancellation error scales with the
        // coordinates: the door's refusal deepens and the reconstruction
        // tracks it — the parity re-proven at the owner's unit extreme).
        let scale40 = |c: [f32; 3]| [c[0] * C2_UNIT_K, c[1] * C2_UNIT_K, c[2] * C2_UNIT_K];
        let arm_d = D3RecRow {
            name: "door-cancellation-author1d-2p40",
            spec: vec![
                (
                    "NewParent",
                    None,
                    scale40([-424_124.5, 0.0, 0.0]),
                    [0.0; 3],
                    [1.0; 3],
                ),
                (
                    "Child",
                    None,
                    scale40([458_890.6, 0.0, 0.0]),
                    [0.0; 3],
                    [1.0; 3],
                ),
            ],
            reparent: (1, 0),
            grandchild: None,
            door_accepts: false,
            dimensionless_ok: true,
            position_class: "door-parity",
            analytic: None,
        };
        for row in [arm_a, arm_b, arm_c, arm_d] {
            let mut scene = D3RecDoorScene::new(&row);
            let child_id = scene.id(row.reparent.0);
            let new_parent_id = scene.id(row.reparent.1);
            let pre_op = scene.objects().to_vec();
            let mut tally = D3RecTally::default();
            let reconstruction =
                d3rec_reconstruct(&pre_op, child_id, Some(new_parent_id), &mut tally);
            let door = scene
                .service
                .set_object_parent(child_id, Some(new_parent_id));
            let door_accepts = door.is_ok();
            assert_eq!(
                door_accepts,
                row.door_accepts,
                "arm {}: the LIVE door's verdict moved (expected {}, refused op: {:?})",
                row.name,
                row.door_accepts,
                door.err().map(|error| error.to_string()),
            );
            if !door_accepts {
                let after = scene
                    .service
                    .object_with(child_id)
                    .expect("the object survives the refusal");
                assert_eq!(
                    after.parent,
                    pre_op
                        .iter()
                        .find(|object| object.id == child_id)
                        .and_then(|object| object.parent),
                    "arm {}: the refused op installed nothing (the parent)",
                    row.name
                );
                assert_eq!(
                    after.translation.map(f32::to_bits),
                    pre_op
                        .iter()
                        .find(|object| object.id == child_id)
                        .map(|object| object.translation.map(f32::to_bits))
                        .expect("the pre-op object"),
                    "arm {}: the refused op installed nothing (the local)",
                    row.name
                );
            }
            let outcome = reconstruction.expect("the arm composes (non-singular chains)");
            let child = &outcome.members[0];
            let dimensionless = child.orientation.max(child.scale_rel).max(child.shear);
            let dimensionless_clean = dimensionless <= D3REC_ANCHOR;
            assert_eq!(
                dimensionless_clean, row.dimensionless_ok,
                "arm {}: the reconstruction's dimensionless verdict moved",
                row.name
            );
            println!(
                "TRSEXP-C2 DOOR arm {}: door={} dimensionless={:e} pos-abs={:e} \
                 pos-rel={:e} winding-ok={}",
                row.name,
                door_accepts,
                dimensionless,
                child.position_abs,
                child.position_rel,
                outcome.winding_ok
            );
            match row.position_class {
                "artifact" => {
                    // The whole-scene slide: the door's world reads are
                    // EXACT (dyadic class); the reconstruction alone
                    // carries the ulp-of-coordinates finding — a
                    // position-only firing (the recorded units finding;
                    // the magnitude is construction-specific: 3.2768e4
                    // in this dyadic-exact layout, the frozen row-16
                    // construction reads 1.048576e6).
                    assert!(
                        child.position_abs > 1e3,
                        "arm {}: the shifted frame must fire the absolute position \
                         leg position-ONLY (measured {} — the ulp-of-coordinates \
                         class; a reading at or under the anchor would miss the \
                         artifact band entirely)",
                        row.name,
                        child.position_abs
                    );
                    assert!(
                        child.position_rel < D3REC_ANCHOR,
                        "arm {}: the relative form must pass at the shifted frame \
                         (measured {})",
                        row.name,
                        child.position_rel
                    );
                    let coordinate_aware = c2_position_under(C2Rule::CoordinateAware, child);
                    assert!(
                        coordinate_aware < D3REC_ANCHOR,
                        "arm {}: the coordinate-aware form must pass at the shifted \
                         frame (measured {coordinate_aware:e})",
                        row.name
                    );
                }
                "door-parity" => {
                    // The cancellation class: the dimensionless trio is
                    // EXACTLY zero (a pure-translation geometry — a fork
                    // that moves it would fail here), the absolute leg
                    // fires in the door's own class, and the relative form
                    // stays clean (the remedy shapes' evidence).
                    assert!(
                        child.orientation == 0.0
                            && child.scale_abs == 0.0
                            && child.shear == 0.0
                            && child.scale_rel == 0.0,
                        "arm {}: the pure-translation geometry's dimensionless legs \
                         must be EXACTLY zero (ori {} scale {} shear {} scale-rel {})",
                        row.name,
                        child.orientation,
                        child.scale_abs,
                        child.shear,
                        child.scale_rel
                    );
                    assert!(
                        child.position_abs > D3REC_ANCHOR,
                        "arm {}: the absolute leg must fire in the door's own \
                         cancellation class (measured {})",
                        row.name,
                        child.position_abs
                    );
                    assert!(
                        child.position_rel < D3REC_ANCHOR,
                        "arm {}: the relative form must stay clean at the parity \
                         class (measured {})",
                        row.name,
                        child.position_rel
                    );
                    if row.name.ends_with("2p40") {
                        assert!(
                            child.position_abs > 1e9,
                            "arm {}: the 2⁴⁰-scaled arm's cancellation error must scale \
                             with the coordinates (measured {} — the expected \
                             ~3.4e10 class)",
                            row.name,
                            child.position_abs
                        );
                    }
                }
                _ => {
                    // The genuine-damage arm at the shifted frame: the
                    // door accepts (translation-blind) and the
                    // reconstruction's dimensionless LEGS catch it — the
                    // owner-ordered same-scale measurement at the law.
                    assert!(
                        dimensionless > D3REC_ANCHOR,
                        "arm {}: the genuine damage at the shifted frame must catch \
                         on the dimensionless legs (measured {dimensionless:e})",
                        row.name
                    );
                    let law = d3rec_analytic_roll_law(1000.0, 1e-5, None);
                    assert!(
                        (child.orientation - law[0]).abs() < 1e-5 + 1e-5 * law[0],
                        "arm {}: the shifted-frame orientation {} must sit on the \
                         unit-invariant law {} (the breakage is dimensionless-\
                         invariant)",
                        row.name,
                        child.orientation,
                        law[0]
                    );
                }
            }
            scene.finish();
        }
        println!(
            "TRSEXP-C2 DOOR DONE: the whole-scene slide separates on the frame (door \
             exact, reconstruction artifact band); the cancellation class binds BOTH \
             doors at both magnitude bands"
        );
    }

    /// MEASUREMENT (LANE-C2 BATCH C — THE ONE-ULP NEIGHBOURHOODS): the
    /// candidate rules AND the arms' rule-set verdicts survive a one-bit
    /// perturbation of the construction's own inputs (the ratio axis,
    /// the child's roll, the child's local pivot): the perturbed cell's
    /// per-rule catch-set must EQUAL the reference cell's (no rule flips
    /// on a 1-ULP input step — the metric-stability claim), and every
    /// figure's deviation prints against the reference. The perturbation
    /// walks f32's bit space directly (the neighbours' own); every
    /// perturbed field stays a finite normal at this battery's
    /// magnitudes.
    #[test]
    fn trsexp_c2_one_ulp_perturbations_hold_the_rule_set() {
        let cells = c2_case_cells();
        // The golden subset: one arm per class across the families (the
        // reference set the neighbourhoods probe).
        let names = [
            "uniform-power-origin",
            "shear-lattice-ceiling-plus-origin",
            "shear-lattice-damage-plus-origin",
            "descendant-corridor-y-origin",
            "descendant-swing-plus-origin",
            "reflection-clean-origin",
            "reflection-mirror-damage-plus-origin",
            "pole-crossing-plus-half-pi-origin",
            "boundary-45deg-origin",
        ];
        assert_eq!(names.len(), 9, "the golden reference set is complete");
        for name in names {
            let golden_cell = cells
                .iter()
                .find(|cell| cell.name == name)
                .unwrap_or_else(|| panic!("golden cell {name} exists"));
            // The pole cell's rotation target is its pitch (axis 0); the
            // rest carry the roll (axis 2).
            let rotation_index = if golden_cell.family == "pole-crossing" {
                0
            } else {
                2
            };
            let targets: [(usize, C2Field, usize); 4] = [
                (golden_cell.reparent.1, C2Field::Scale, 0),
                (golden_cell.reparent.0, C2Field::Rotation, rotation_index),
                (golden_cell.reparent.0, C2Field::Translation, 0),
                (golden_cell.reparent.0, C2Field::Translation, 1),
            ];
            let reference = c2_score_cell(golden_cell, &mut C2Census::default());
            let reference_sets: Vec<[bool; 3]> = reference
                .iter()
                .map(|reading| reading.catch_under)
                .collect();
            for (row_index, field, field_index) in targets {
                for direction in [1i32, -1] {
                    // The walk's own contract: a FINITE-NORMAL
                    // neighbourhood. A zero-valued reference walks into
                    // the denormal/NaN region (−1 bit on +0.0 is NaN) —
                    // outside the probe's class, named here and skipped.
                    let current = match field {
                        C2Field::Translation => golden_cell.spec[row_index].2[field_index],
                        C2Field::Rotation => golden_cell.spec[row_index].3[field_index],
                        C2Field::Scale => golden_cell.spec[row_index].4[field_index],
                    };
                    let stepped = f32::from_bits(current.to_bits().wrapping_add(direction as u32));
                    if !stepped.is_finite() || stepped == 0.0 {
                        println!(
                            "TRSEXP-C2 ULP cell={name} row={row_index} {field:?}[{field_index}] \
                             direction={direction:+}: SKIP — the stepped value leaves the \
                             finite-normal band (the zero-valued reference's neighbours are \
                             denormals/NaN); the probe covers finite-normal neighbourhoods"
                        );
                        continue;
                    }
                    let spec =
                        perturb_spec(&golden_cell.spec, row_index, field, field_index, direction);
                    let perturbed = C2Cell {
                        name: leaked(&format!(
                            "{}-{}{field_index}-{direction}-{}",
                            golden_cell.name,
                            match field {
                                C2Field::Translation => "t",
                                C2Field::Rotation => "r",
                                C2Field::Scale => "s",
                            },
                            if row_index == golden_cell.reparent.0 {
                                "child"
                            } else {
                                "parent"
                            }
                        )),
                        family: golden_cell.family,
                        truth: golden_cell.truth,
                        offset: golden_cell.offset,
                        sign: golden_cell.sign,
                        spec,
                        reparent: golden_cell.reparent,
                        grandchild: golden_cell.grandchild,
                        confirm: C2Confirm::None,
                    };
                    let mut census = C2Census::default();
                    let readings = c2_score_cell(&perturbed, &mut census);
                    assert_eq!(readings.len(), reference.len(), "the member set held");
                    for (reading, reference_set) in readings.iter().zip(&reference_sets) {
                        assert_eq!(
                            reading.catch_under, *reference_set,
                            "cell {} perturbation row={row_index} {field:?}[{field_index}] \
                             {direction:+}: the rule-set verdict FLIPPED ({:?} vs \
                             reference {:?}) — a 1-ULP input step moving a candidate \
                             verdict is a stability finding",
                            golden_cell.name, reading.catch_under, reference_set,
                        );
                    }
                    let deviation = readings
                        .iter()
                        .zip(reference.iter())
                        .map(|(reading, reference)| {
                            (reading.position_abs - reference.position_abs)
                                .abs()
                                .max((reading.dimless_worst - reference.dimless_worst).abs())
                        })
                        .fold(0.0f32, f32::max);
                    println!(
                        "TRSEXP-C2 ULP cell={name} row={row_index} {field:?}[{field_index}] \
                         direction={direction:+}: rule-set HELD; worst figure deviation \
                         = {deviation:e}",
                    );
                    // The deviation band: the recorded corridor's own
                    // order-of-magnitude separation (the legitimate
                    // classes read ≤ 1.7881393e-7, the broken class
                    // ≥ 9.85e-2 — the band sits four orders below the
                    // smallest measured damage signal: a fork that moves
                    // readings materially fails HERE, the perturbation's
                    // own ulp step never does).
                    assert!(
                        deviation < 1e-5,
                        "cell {} perturbation row={row_index} {field:?}[{field_index}] \
                         {direction:+}: the figure deviation {deviation:e} exceeds the \
                         corridor's separation band",
                        golden_cell.name,
                    );
                }
            }
        }
        println!(
            "TRSEXP-C2 ULP DONE: 9 golden cells × 4 targets × both directions — every \
             rule-set verdict HELD (no flips), every deviation inside the corridor band"
        );
    }

    /// The construction field one perturbation targets.
    #[derive(Clone, Copy, std::fmt::Debug)]
    enum C2Field {
        Translation,
        Rotation,
        Scale,
    }

    /// The spec clone with one field perturbed by `direction`
    /// representation steps at `field_index` on the row at `row_index`
    /// (the neighbours' own; every value this battery perturbs is a
    /// finite normal at its magnitude).
    fn perturb_spec(
        spec: &[D3RecSpecRow],
        row_index: usize,
        field: C2Field,
        field_index: usize,
        direction: i32,
    ) -> Vec<D3RecSpecRow> {
        spec.iter()
            .enumerate()
            .map(|(index, (name, parent, translation, rotation, scale))| {
                if index != row_index {
                    return (*name, *parent, *translation, *rotation, *scale);
                }
                let step =
                    |value: f32| f32::from_bits(value.to_bits().wrapping_add(direction as u32));
                match field {
                    C2Field::Translation => {
                        let mut perturbed = *translation;
                        perturbed[field_index] = step(perturbed[field_index]);
                        (*name, *parent, perturbed, *rotation, *scale)
                    }
                    C2Field::Rotation => {
                        let mut perturbed = *rotation;
                        perturbed[field_index] = step(perturbed[field_index]);
                        (*name, *parent, *translation, perturbed, *scale)
                    }
                    C2Field::Scale => {
                        let mut perturbed = *scale;
                        perturbed[field_index] = step(perturbed[field_index]);
                        (*name, *parent, *translation, *rotation, perturbed)
                    }
                }
            })
            .collect()
    }

    /// MEASUREMENT (LANE-C2 BATCH C — THE UNDO/REDO TRANSITIONS): the
    /// history's bit-exact reversal law on the offset arms, through the
    /// frozen pattern (door op → close → REOPEN — the recorded pair
    /// durable through the journal's own pair walk → UNDO — the
    /// recorded parent ref and local triple restored VERBATIM, never
    /// recomputed → REDO — the forward pair re-applied): the isolated
    /// scoring re-runs at every transition and the restored scene's
    /// figures must be BIT-IDENTICAL to the pre-op panel (undo) and the
    /// post-op panel (redo) — the metric readings do not drift across
    /// the op cycle. The refusal arm installs NOTHING (both fields
    /// bit-exact in memory and durable after the reopen), journals no
    /// step, and the scored panel stays at the pre-op reading. The
    /// arms' doors recompute a CHANGING local (the new parent sits off
    /// the old one's coordinates), so every transition carries a real
    /// translation fact alongside the edge. Presentation-gated with the
    /// history stack itself.
    #[cfg(feature = "presentation")]
    #[test]
    fn trsexp_c2_undo_redo_transitions_keep_the_scores_stable() {
        // The isolated panel: every member's scored figures as bits (the
        // transition equivalence reads this — a bit moved is a drift
        // finding).
        let panel = |objects: &[SceneObject], child: u64, parent: u64| -> Vec<(u64, [u32; 8])> {
            let mut tally = D3RecTally::default();
            d3rec_reconstruct(objects, child, Some(parent), &mut tally)
                .expect("the arm's chain composes")
                .members
                .iter()
                .map(|member| {
                    (
                        member.member,
                        [
                            member.position_abs.to_bits(),
                            member.position_rel.to_bits(),
                            c2_position_under(C2Rule::CoordinateAware, member).to_bits(),
                            member.orientation.to_bits(),
                            member.scale_abs.to_bits(),
                            member.scale_rel.to_bits(),
                            member.shear.to_bits(),
                            member.winding_ok as u32,
                        ],
                    )
                })
                .collect()
        };
        let readable = |service: &ProjectService, id: u64| {
            let object = service.object_with(id).expect("the object is readable");
            (
                object.parent,
                object.translation.map(f32::to_bits),
                object.rotation.map(f32::to_bits),
                object.scale.map(f32::to_bits),
            )
        };
        // The arms: the new parent sits OFF the old one's coordinates
        // in both accepted arms (the door's recompute carries a real
        // translation fact); the third is the author1-d cancellation
        // class (the door refuses).
        let arms: [(&str, Vec<D3RecSpecRow>, bool); 3] = [
            (
                "undo-redo-arm-preservable",
                vec![
                    (
                        "OldParent",
                        None,
                        [10.0, -5.0, 3.0],
                        [0.3, 0.4, 0.5],
                        [1.0; 3],
                    ),
                    (
                        "NewParent",
                        None,
                        [14.0, -7.0, 5.0],
                        [0.3, 0.4, 0.5],
                        [2.0; 3],
                    ),
                    (
                        "Child",
                        Some(0),
                        [1.25, 0.5, -1.5],
                        [0.2, 0.3, 0.4],
                        [1.0; 3],
                    ),
                ],
                true,
            ),
            (
                "undo-redo-arm-invisible-damage",
                vec![
                    ("OldParent", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                    (
                        "NewParent",
                        None,
                        [14.0, -7.0, 5.0],
                        [0.0; 3],
                        [1000.0, 1.0, 1.0],
                    ),
                    (
                        "Child",
                        Some(0),
                        [1.25, 0.5, -1.5],
                        [0.0, 0.0, 1e-5],
                        [1.0; 3],
                    ),
                ],
                true,
            ),
            (
                "undo-redo-arm-cancellation-refusal",
                vec![
                    (
                        "NewParent",
                        None,
                        [-424_124.5, 0.0, 0.0],
                        [0.0; 3],
                        [1.0; 3],
                    ),
                    ("Child", None, [458_890.6, 0.0, 0.0], [0.0; 3], [1.0; 3]),
                ],
                false,
            ),
        ];
        for (name, spec, door_accepts) in arms {
            let row = D3RecRow {
                name,
                spec,
                reparent: if door_accepts { (2, 1) } else { (1, 0) },
                grandchild: None,
                door_accepts,
                dimensionless_ok: true,
                position_class: "exact",
                analytic: None,
            };
            let mut scene = D3RecDoorScene::new(&row);
            let dir = scene.root.join("project");
            let child = scene.id(row.reparent.0);
            let new_parent = scene.id(row.reparent.1);
            // BOTH panels score the SAME trial edge (child → new
            // parent): the isolated trial composes the object's old
            // world from wherever it stands and weights the rebuilt
            // chord against it — the pre-op and post-op states differ
            // only through the op's own locals, and both restorations
            // must return their own panel bit-for-bit.
            let pre_state = readable(&scene.service, child);
            let pre_panel = panel(scene.objects(), child, new_parent);
            let door = scene.service.set_object_parent(child, Some(new_parent));
            if !door_accepts {
                assert!(door.is_err(), "arm {name}: the door refuses");
                // The atomic refusal: nothing installed in memory.
                assert_eq!(
                    readable(&scene.service, child),
                    pre_state,
                    "arm {name}: the refused op installed NEITHER field"
                );
                let refused_panel = panel(scene.objects(), child, new_parent);
                assert_eq!(
                    refused_panel, pre_panel,
                    "arm {name}: the refused op left the scored panel untouched"
                );
                scene.service.close().unwrap();
                // The durable side: the reopen sees the pre-op state.
                let reopened = ProjectService::open(&dir).unwrap();
                assert_eq!(
                    readable(&reopened, child),
                    pre_state,
                    "arm {name}: the refusal left nothing durable either"
                );
                reopened.close().unwrap();
                fs::remove_dir_all(&scene.root).unwrap();
                println!(
                    "TRSEXP-C2 UNDO-REDO arm {name}: the door refused — both fields \
                     bit-exact in memory and durable, panel unchanged"
                );
                continue;
            }
            door.expect("arm {name}: the accepted arm's door");
            let post_state = readable(&scene.service, child);
            let post_panel = panel(scene.objects(), child, new_parent);
            scene.service.close().unwrap();
            // THE REOPEN: the recorded pair durable (the journal's own
            // pair walk), the post-op state readable.
            let mut reopened = ProjectService::open(&dir).unwrap();
            assert_eq!(
                readable(&reopened, child),
                post_state,
                "arm {name}: the reopen carries the op's state"
            );
            // THE UNDO: the recorded parent + local restored
            // BIT-EXACTLY (the exact-inverse law — never recomputed).
            let step = reopened.undo().expect("arm {name}: the undo applies");
            assert!(step.applied, "arm {name}: the undo applied");
            assert_eq!(
                step.object,
                Some(child),
                "arm {name}: the undo targets the op's object"
            );
            assert_eq!(
                readable(&reopened, child),
                pre_state,
                "arm {name}: the undo restored the recorded parent ref and local triple \
                 BIT-EXACTLY"
            );
            let undo_panel = panel(reopened.objects(), child, new_parent);
            assert_eq!(
                undo_panel, pre_panel,
                "arm {name}: the restored scene's scored panel is BIT-IDENTICAL to the \
                 pre-op panel"
            );
            // THE REDO: the forward pair re-applied verbatim.
            let step = reopened.redo().expect("arm {name}: the redo applies");
            assert!(step.applied, "arm {name}: the redo applied");
            assert_eq!(
                step.object,
                Some(child),
                "arm {name}: the redo targets the op's object"
            );
            assert_eq!(
                readable(&reopened, child),
                post_state,
                "arm {name}: the redo re-applied the op's state bit-for-bit"
            );
            let redo_panel = panel(reopened.objects(), child, new_parent);
            assert_eq!(
                redo_panel, post_panel,
                "arm {name}: the redone scene's scored panel is BIT-IDENTICAL to the \
                 post-op panel"
            );
            reopened.close().unwrap();
            fs::remove_dir_all(&scene.root).unwrap();
            println!(
                "TRSEXP-C2 UNDO-REDO arm {name}: door accepted through the reopen; undo \
                 restored pre-state + pre-panel BIT-EXACT; redo restored post-state + \
                 post-panel BIT-EXACT — the scored readings do not drift across the op \
                 cycle"
            );
        }
        println!(
            "TRSEXP-C2 UNDO-REDO DONE: the history's bit-exact reversal carries the \
             isolated scoring across both transitions; the atomic refusal left memory, \
             the durable store and the panel untouched"
        );
    }
    /// Test-only indexed forest used to compare affected-subtree traversal
    /// with the exhaustive reconstruction. It is not a production index or
    /// a live reparent semantics change.
    struct IndexedForest {
        children: std::collections::BTreeMap<u64, Vec<u64>>,
        parents: std::collections::BTreeMap<u64, Option<u64>>,
        build_parent_reads: usize,
        traversal_queue_pops: usize,
        child_checks: usize,
        updates: usize,
    }

    impl IndexedForest {
        fn new(objects: &[SceneObject]) -> Result<Self, String> {
            let mut ids = std::collections::BTreeSet::new();
            for object in objects {
                if !ids.insert(object.id) {
                    return Err("duplicate object id".into());
                }
            }
            let mut children: std::collections::BTreeMap<u64, Vec<u64>> =
                std::collections::BTreeMap::new();
            let mut parents: std::collections::BTreeMap<u64, Option<u64>> =
                std::collections::BTreeMap::new();
            for object in objects {
                if let Some(parent) = object.parent {
                    if !ids.contains(&parent) {
                        return Err("missing parent".into());
                    }
                    children.entry(parent).or_default().push(object.id);
                }
                parents.insert(object.id, object.parent);
            }
            for siblings in children.values_mut() {
                siblings.sort_unstable();
            }
            Ok(Self {
                children,
                parents,
                build_parent_reads: objects.len(),
                traversal_queue_pops: 0,
                child_checks: 0,
                updates: 0,
            })
        }

        /// Breadth-first affected set, canonicalized by `(depth, id)` to
        /// match the exhaustive adoption pass order. A repeated visit is a
        /// parent cycle; a missing root or parent is a typed test refusal.
        fn subtree(&mut self, root: u64) -> Result<Vec<u64>, String> {
            if !self.parents.contains_key(&root) {
                return Err("unknown root".into());
            }
            let mut depths = std::collections::BTreeMap::new();
            depths.insert(root, 0_u32);
            let mut queue = std::collections::VecDeque::from([root]);
            while let Some(parent) = queue.pop_front() {
                self.traversal_queue_pops += 1;
                let next_depth = depths[&parent] + 1;
                if let Some(siblings) = self.children.get(&parent) {
                    for &child in siblings {
                        self.child_checks += 1;
                        if depths.contains_key(&child) {
                            return Err("parent cycle".into());
                        }
                        depths.insert(child, next_depth);
                        queue.push_back(child);
                    }
                }
            }
            let mut members: Vec<(u32, u64)> =
                depths.into_iter().map(|(id, depth)| (depth, id)).collect();
            members.sort_by_key(|(depth, id)| (*depth, *id));
            Ok(members.into_iter().map(|(_, id)| id).collect())
        }

        /// Maintain the index through a real parent mutation, including
        /// missing-parent and cycle refusal before any edge changes.
        fn set_parent(&mut self, id: u64, parent: Option<u64>) -> Result<(), String> {
            if !self.parents.contains_key(&id) {
                return Err("unknown object".into());
            }
            let old = self.parents[&id];
            if let Some(new_parent) = parent {
                if !self.parents.contains_key(&new_parent) {
                    return Err("missing parent".into());
                }
                if new_parent == id || self.subtree(id)?.contains(&new_parent) {
                    return Err("parent cycle".into());
                }
            }
            if old == parent {
                return Ok(());
            }
            if let Some(old) = old
                && let Some(siblings) = self.children.get_mut(&old)
            {
                siblings.retain(|child| *child != id);
            }
            if let Some(new_parent) = parent {
                self.children.entry(new_parent).or_default().push(id);
                if let Some(siblings) = self.children.get_mut(&new_parent) {
                    siblings.sort_unstable();
                }
            }
            self.parents.insert(id, parent);
            self.updates += 1;
            Ok(())
        }
    }

    /// MEASUREMENT (LANE-C2 BATCH C — THE POPULATION SCAN, AGENTS
    /// PRIORITY 3): the bounded-composition claim's full evidence —
    /// parent-edge reads counted ALONGSIDE transform calls as the
    /// unrelated population grows (N = 0 / 2048 / 16384, the frozen
    /// record's own instrumentation extended one decade): the
    /// reconstruction's transform work is FLAT in the population (exactly
    /// the affected set's ids composed, the count constant) while the
    /// member scan's parent-EDGE reads grow linearly (2 passes × (5 + N)
    /// — the production door's own subtree-marking shape, inherited
    /// unchanged: the only O(N) term of the whole path). The figure
    /// panel stays BIT-IDENTICAL across every N with the unrelated
    /// population POISONED (sentinels, not NaN — a real read would
    /// surface in the figures); the timing ladder prints medians/p99 for
    /// the record (no timing assert — environment noise is not the
    /// subject; the structural instruments carry the claim).
    #[test]
    fn trsexp_c2_population_scan_counts_edges_not_transforms() {
        let affected = |unrelated_count: usize| {
            let mut spec: Vec<D3RecSpecRow> = vec![
                ("OldRoot", None, [10.0, -5.0, 3.0], [0.0; 3], [1.0; 3]),
                (
                    "NewRoot",
                    None,
                    [10.0, -5.0, 3.0],
                    [0.0; 3],
                    [1000.0, 1.0, 1.0],
                ),
                (
                    "Child",
                    Some(0),
                    [1.25, 0.5, -1.5],
                    [0.0, 0.0, 1e-5],
                    [1.0; 3],
                ),
                ("GrandchildX", Some(2), [0.5, 0.0, 0.0], [0.0; 3], [1.0; 3]),
                ("GrandchildY", Some(2), [0.0, 0.5, 0.0], [0.0; 3], [1.0; 3]),
            ];
            if unrelated_count > 0 {
                spec.push((
                    "UnrelatedRoot",
                    None,
                    [1e30, -1e30, 1e30],
                    [1234.5, -5678.9, 9012.3],
                    [-1e30, 1e30, -1e29],
                ));
                for index in 0..unrelated_count - 1 {
                    spec.push((
                        "Unrelated",
                        Some(5),
                        [1e29 + index as f32, 0.0, 0.0],
                        [0.0, index as f32, 0.0],
                        [-(index as f32 + 1.0), 1.0, 1.0],
                    ));
                }
            }
            spec
        };
        let populations = [0usize, 2048, 16384];
        /// The population scan's cross-N instruments: the N=0 panel,
        /// the unique-id count and the transform-call count.
        type C2PopulationBaseline = (Vec<(u64, [u32; 7])>, usize, usize);
        let mut baseline: Option<C2PopulationBaseline> = None;
        let mut transform_calls: Option<usize> = None;
        for unrelated_count in populations {
            let objects = d3rec_scene(&affected(unrelated_count));
            let mut tally = D3RecTally::default();
            let outcome = d3rec_reconstruct(&objects, 3, Some(2), &mut tally)
                .expect("the affected configuration composes");
            // The transform work: exactly the affected set's ids, the
            // count CONSTANT across the population (the frozen record's
            // own instrument — 6 calls, 5 unique ids).
            let allowed = [1u64, 2, 3, 4, 5];
            for touched in tally.unique_touched() {
                assert!(
                    allowed.contains(touched),
                    "N={unrelated_count}: the reconstruction composed the transform \
                     of unrelated id {touched} — the scope leaked",
                );
            }
            assert_eq!(
                tally.unique_touched().len(),
                allowed.len(),
                "N={unrelated_count}: the transform work is flat ({} unique ids — \
                 the affected set exactly)",
                tally.unique_touched().len()
            );
            match transform_calls {
                None => transform_calls = Some(tally.touched_order.len()),
                Some(count) => assert_eq!(
                    tally.touched_order.len(),
                    count,
                    "N={unrelated_count}: the transform-call count moved against the \
                     N=0 reading — the arithmetic is NOT flat in the population",
                ),
            }
            // The enumeration cost: the scan's passes are depth-bounded
            // (the adoption law), the EDGE reads 2 passes × (5 + N) —
            // reported (and pinned) honestly, never transform work.
            let expected_reads = 2 * (5 + unrelated_count);
            assert_eq!(
                tally.parent_field_reads, expected_reads,
                "N={unrelated_count}: the enumeration's edge reads must be exactly the \
                 production door's shape (2 passes × (5 + N) = {expected_reads})",
            );
            let panel: Vec<(u64, [u32; 7])> = outcome
                .members
                .iter()
                .map(|member| {
                    (
                        member.member,
                        [
                            member.position_abs.to_bits(),
                            member.position_rel.to_bits(),
                            c2_position_under(C2Rule::CoordinateAware, member).to_bits(),
                            member.orientation.to_bits(),
                            member.scale_abs.to_bits(),
                            member.scale_rel.to_bits(),
                            member.shear.to_bits(),
                        ],
                    )
                })
                .collect();
            match &baseline {
                None => {
                    baseline = Some((
                        panel,
                        tally.unique_touched().len(),
                        tally.touched_order.len(),
                    ))
                }
                Some((base_panel, _, _)) => assert_eq!(
                    panel, *base_panel,
                    "N={unrelated_count}: the figure panel moved against the N=0 \
                     baseline — the unrelated data entered the arithmetic (the poison \
                     would surface here)",
                ),
            }
            for member in &outcome.members {
                assert!(
                    member.position_abs.is_finite()
                        && member.orientation.is_finite()
                        && member.scale_rel.is_finite()
                        && member.shear.is_finite(),
                    "N={unrelated_count}: a figure went non-finite",
                );
            }
            println!(
                "TRSEXP-C2 POPULATION N={unrelated_count}: transform-call count={} \
                 unique-ids={} scan-passes={} parent-edge-reads={} (the enumeration is \
                 the production door's own shape — edges, never transforms; the record \
                 cites 10 → 4106 across 0 → 2048, this ladder extends it)",
                tally.touched_order.len(),
                tally.unique_touched().len(),
                tally.scan_passes,
                tally.parent_field_reads,
            );
        }
        let expected_transform_calls = transform_calls.expect("the first reading exists");
        // The timing ladder — printed for the record only (the
        // structural instruments above carry the assertion; a timing
        // assert in a shared test binary is flake, not evidence).
        use std::time::Instant;
        for unrelated_count in [0usize, 512, 2048, 16384] {
            let objects = d3rec_scene(&affected(unrelated_count));
            let mut indexed = IndexedForest::new(&objects).unwrap();
            let mut samples = Vec::with_capacity(32);
            let mut indexed_samples = Vec::with_capacity(32);
            for _ in 0..32 {
                let mut tally = D3RecTally::default();
                let started = Instant::now();
                let outcome = d3rec_reconstruct(&objects, 3, Some(2), &mut tally)
                    .expect("the timing cell composes");
                samples.push(started.elapsed().as_secs_f64() * 1e3);
                std::hint::black_box(&outcome);
                let indexed_started = Instant::now();
                let indexed_members = indexed.subtree(3).unwrap();
                indexed_samples.push(indexed_started.elapsed().as_secs_f64() * 1e3);
                let expected_members: Vec<u64> =
                    outcome.members.iter().map(|member| member.member).collect();
                assert_eq!(indexed_members, expected_members);
            }
            samples.sort_by(|a, b| a.total_cmp(b));
            let median = samples[16];
            let p99 = samples[(samples.len() - 1) * 99 / 100];
            println!(
                "TRSEXP-C2 POPULATION TIMING N={unrelated_count}: median={median:.6}ms \
                 p99={p99:.6}ms (32 samples; the slope across the ladder is the \
                 record — no assertion: environment noise is not the subject)",
            );
            indexed_samples.sort_by(|a, b| a.total_cmp(b));
            let indexed_median = indexed_samples[16];
            let indexed_p99 = indexed_samples[(indexed_samples.len() - 1) * 99 / 100];
            println!(
                "TRSEXP-C2 INDEXED TIMING N={unrelated_count}: median={indexed_median:.6}ms \
                 p99={indexed_p99:.6}ms; build-parent-reads={} traversal-queue-pops={} \
                 child-checks={} updates={} (index build is O(N) once; affected traversal is separate)",
                indexed.build_parent_reads,
                indexed.traversal_queue_pops,
                indexed.child_checks,
                indexed.updates
            );
        }
        // Index maintenance through a real mutation, reopen and undo/redo,
        // plus cycle and missing-parent refusal on disposable objects.
        let root = scratch_root();
        let dir = root.join("project");
        let mut service = ProjectService::create(&dir).unwrap();
        let second = service
            .create_object("Second".to_owned(), [0.0; 3])
            .unwrap();
        let child = service.create_object("Child".to_owned(), [0.0; 3]).unwrap();
        let grandchild = service
            .create_object("Grandchild".to_owned(), [0.0; 3])
            .unwrap();
        service.set_object_parent(child, Some(1)).unwrap();
        service.set_object_parent(grandchild, Some(child)).unwrap();
        let mut forest = IndexedForest::new(service.objects()).unwrap();
        assert_eq!(forest.subtree(1).unwrap(), vec![1, child, grandchild]);
        assert!(forest.set_parent(1, Some(child)).is_err());
        assert_eq!(forest.subtree(1).unwrap(), vec![1, child, grandchild]);
        service.set_object_parent(child, Some(second)).unwrap();
        forest.set_parent(child, Some(second)).unwrap();
        assert_eq!(
            forest.subtree(second).unwrap(),
            vec![second, child, grandchild]
        );
        assert_eq!(forest.subtree(1).unwrap(), vec![1]);
        service.close().unwrap();

        // The history stack is presentation-gated. Keep the indexed
        // traversal and mutation checks available in headless test builds.
        #[cfg(feature = "presentation")]
        {
            let mut reopened = ProjectService::open(&dir).unwrap();
            let mut reopened_forest = IndexedForest::new(reopened.objects()).unwrap();
            assert_eq!(
                reopened_forest.subtree(second).unwrap(),
                vec![second, child, grandchild]
            );
            let step = reopened.undo().unwrap();
            assert!(step.applied);
            reopened_forest.set_parent(child, Some(1)).unwrap();
            assert_eq!(
                reopened_forest.subtree(1).unwrap(),
                vec![1, child, grandchild]
            );
            let step = reopened.redo().unwrap();
            assert!(step.applied);
            reopened_forest.set_parent(child, Some(second)).unwrap();
            assert_eq!(
                reopened_forest.subtree(second).unwrap(),
                vec![second, child, grandchild]
            );
            reopened.close().unwrap();
        }

        let mut cyclic = vec![SceneObject::default(), SceneObject::default()];
        cyclic[0].id = 1;
        cyclic[0].parent = Some(2);
        cyclic[1].id = 2;
        cyclic[1].parent = Some(1);
        let mut cyclic_forest = IndexedForest::new(&cyclic).unwrap();
        assert!(cyclic_forest.subtree(1).is_err());
        let mut missing = vec![SceneObject::default()];
        missing[0].id = 1;
        missing[0].parent = Some(99);
        assert!(IndexedForest::new(&missing).is_err());
        fs::remove_dir_all(root).unwrap();

        println!(
            "TRSEXP-C2 POPULATION DONE: transform work flat ({expected_transform_calls} \
             calls, 5 unique ids at EVERY N); parent-edge reads 10 → 4106 → 32778 \
             across N = 0/2048/16384 (2 passes × (5+N) — the ONLY O(N) term, \
             inherited from the production door's subtree-marking shape; the \
             reconstruction's arithmetic is flat: the bounded-composition claim holds \
             with the enumeration cost recorded, not asserted)",
        );
    }
}
