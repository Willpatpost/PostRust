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
/// skinned path. Fail-closed both ways: a reader that does not know
/// the discriminant refuses it typed, and this build refuses every
/// value past 1.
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
}

impl AssetKind {
    /// The wire discriminant (`StaticMesh` is 0, `SkinnedMesh` is 1).
    const fn discriminant(self) -> u64 {
        match self {
            AssetKind::StaticMesh => 0,
            AssetKind::SkinnedMesh => 1,
        }
    }

    /// Decodes the wire discriminant — fail-closed on every value
    /// this build does not define (never a guess across kinds).
    fn from_discriminant(value: u64) -> Result<Self, SaveError> {
        match value {
            0 => Ok(AssetKind::StaticMesh),
            1 => Ok(AssetKind::SkinnedMesh),
            discriminant => Err(SaveError::Enum {
                section: ASSETS_SECTION_DOMAIN,
                discriminant,
            }),
        }
    }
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

// ---------------------------------------- the FA-07 validated latest-scene
// locator (plan §3, the audited 1/17/257 sequence's remainder): the
// ten-priority ruling moved the latest-document selection onto the
// mandatory verified cold walk and recorded what remained — "the
// cold integrity walk still depends on chain length". The locator
// is the plan's bounded half for the LOOKUP the audit isolated
// ("document lookup, isolated from runtime and undo recovery"):
// a VALIDATED cache of a verified walk's own answer, tied to the
// head that walk proved, so the latest-document lookup reads a
// FLAT number of records instead of the whole chain of unrelated
// revisions. The open write path's mandatory walk is untouched
// (the ruling's law: cold validation still visits all required
// records) — the locator serves re-reads, never the open's
// verification.
//
// **The trust theorem (why a locator never authorizes an unverified
// revision):** the row names the head a full verified walk proved
// and the scene revision that walk selected (or the append's own
// accepted record). A lookup consumes it ONLY when the store's
// observed head row EQUALS that proven head — the single-writer
// append contract moves `meta.head` only inside committed append
// transactions, so equality means the chain is exactly the one the
// walk verified — and then re-verifies every claim against the
// store's own content-addressed rows: the named record's bytes
// hash-check at its identity, its idempotency key carries the
// scene family, its single content reference matches the locator's
// commitment, and the content object's bytes hash-check at that
// reference. The unfounded form — the one claim with no content
// bytes to re-verify — carries its own absence cross-check: any
// record keyed under the family anywhere in the store disagrees
// with the claim (a forged or corrupt unfounded locator can never
// suppress a scene document that exists). Any disagreement — a
// missing, stale, invalid or
// interrupted locator — degrades to the compatible fallback: the
// same mandatory verified walk that has always served the lookup,
// correct for every chain ever written. The locator adds no new
// trust root: it trusts exactly what the walk trusts (the head row
// plus content-addressed rows), never a latest-row query (the
// ruling's orphan hazard — a locator names a proven chain position,
// never a "newest matching row").
//
// **The bounded history walk (the undo recovery below) NEVER
// consults the locator.** A locator cannot authorize an unverified
// revision: every revision the undo walk recovers is read,
// hash-verified and decoded by that walk itself, under its own
// budgets — the recovery's independence is structural (no code
// path joins the two), not merely conventional.

/// The locator row's meta key — the `advisory/` namespace
/// engine-persist reserves for caller-owned rows that are NEVER
/// trusted on their own (the advisory contract: written by the
/// single writer outside the append transaction, re-verified by
/// every consumer).
pub(super) const SCENE_LOCATOR_KEY: &str = "advisory/editor-scene-locator";

/// The locator's versioned wire domain — the fail-closed identity
/// every versioned form carries (a reader that does not know the
/// form refuses it typed, never guesses).
const SCENE_LOCATOR_DOMAIN: &str = "postrust/editor-scene-locator/1";

/// The validated latest-scene locator: the proven head, the newest
/// scene-family revision under it, and that revision's single
/// content object. The unfounded form carries [`Hash::ZERO`] as the
/// scene record — a walk-proven ABSENCE of any scene revision under
/// the proven head (the runtime-only legacy root), which the lookup
/// serves with zero record reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SceneLocator {
    /// The chain head the writing walk verified (or the append
    /// accepted). Equality with the store's observed head row is
    /// the locator's entire validity condition.
    proven_head: Hash,
    /// The newest scene-family revision on that chain — `Hash::ZERO`
    /// for the unfounded form.
    scene_record: Hash,
    /// That revision's single content object (the belt-and-braces
    /// commitment: the served record's content reference must match
    /// it exactly).
    scene_content: Hash,
}

impl SceneLocator {
    /// The unfounded form — no scene revision exists under
    /// `proven_head` (proven by the writing walk).
    fn unfounded(proven_head: Hash) -> Self {
        Self {
            proven_head,
            scene_record: Hash::ZERO,
            scene_content: Hash::ZERO,
        }
    }

    fn encode(&self) -> Vec<u8> {
        let mut encoder = Encoder::new();
        encoder.write_str(SCENE_LOCATOR_DOMAIN);
        encoder.write_bytes(self.proven_head.as_bytes());
        encoder.write_bytes(self.scene_record.as_bytes());
        encoder.write_bytes(self.scene_content.as_bytes());
        encoder.into_bytes()
    }

    /// Fail-closed decode: the domain tag, three exact-width
    /// identities, no trailing bytes (a corrupt or future-form row
    /// is the invalid-locator case — the caller falls back to the
    /// walk, never repairs a guess).
    fn decode(bytes: &[u8]) -> Result<Self, SaveError> {
        let mut decoder = Decoder::new(bytes);
        decoder.read_domain(SCENE_LOCATOR_DOMAIN)?;
        let proven_head = Self::read_identity(&mut decoder)?;
        let scene_record = Self::read_identity(&mut decoder)?;
        let scene_content = Self::read_identity(&mut decoder)?;
        decoder.finish()?;
        Ok(Self {
            proven_head,
            scene_record,
            scene_content,
        })
    }

    fn read_identity(decoder: &mut Decoder) -> Result<Hash, SaveError> {
        let bytes = decoder.read_bytes(Hash::WIDTH, SCENE_LOCATOR_DOMAIN)?;
        Hash::from_bytes(bytes).ok_or(SaveError::Integrity(
            "editor-scene/invalid-locator-identity",
        ))
    }
}

/// Writes the locator on the writable handle — the writer boundary's
/// refresh (service `open`, after the mandatory walk proved the
/// chain and selected the scene revision; service save, from the
/// append's own accepted record). The write is a single-row advisory
/// transaction, deliberately NOT coupled to any append: an
/// interrupted refresh leaves the previous locator, which the
/// lookup handles as the routine stale case (fallback to the walk)
/// until the next writer boundary repairs it.
pub(super) fn write_scene_locator(
    medium: &mut SqliteMedium,
    proven_head: Hash,
    scene: Option<(Hash, Hash)>,
) -> Result<(), engine_persist::MediumError> {
    let locator = match scene {
        Some((scene_record, scene_content)) => SceneLocator {
            proven_head,
            scene_record,
            scene_content,
        },
        None => SceneLocator::unfounded(proven_head),
    };
    medium.write_advisory_row(SCENE_LOCATOR_KEY, &locator.encode())
}

/// Which path served one latest-document lookup — the K-slope
/// batteries' measured report (production drops it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LatestLookupPath {
    /// The locator served the lookup under a matching proven head
    /// (flat reads: the named record and its content object).
    Locator,
    /// The compatible fallback — the mandatory verified walk (a
    /// missing, stale, invalid or interrupted locator; the legacy
    /// cost, correct for every chain ever written, including every
    /// pre-locator project on disk).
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
/// through the locator when it is valid, through the mandatory
/// verified walk otherwise. Every claim the locator makes is
/// re-verified against the store's own bytes (the trust theorem
/// above); a failure BEFORE the record verifies degrades to the
/// walk, a failure AFTER it (the content object or its decode)
/// propagates — the walk would refuse the same store identically,
/// so the locator never softens a real corruption.
pub(super) fn load_latest_document(
    store: &Path,
    limits: &DocumentDecodeLimits,
) -> Result<(SceneDocument, LatestLookupReport), String> {
    let mut medium = SqliteMedium::open_read_only_unwalked(store)
        .map_err(|error| format!("open the store at rest: {error}"))?;
    let observed = medium
        .observed_head_unverified()
        .map_err(|error| format!("read the observed head: {error}"))?;
    let row = medium
        .advisory_row(SCENE_LOCATOR_KEY)
        .map_err(|error| format!("read the scene locator: {error}"))?;
    // The invalid row decodes to None-by-Decode-error: a corrupt or
    // future-form locator is the advisory contract's routine case —
    // the walk serves the lookup and the next writer boundary
    // overwrites the row.
    if let (Some(observed), Some(locator)) = (
        observed,
        row.as_deref()
            .and_then(|bytes| SceneLocator::decode(bytes).ok()),
    ) && locator.proven_head == observed
    {
        // The unfounded form: a walk-proven absence, served with
        // zero record reads (the runtime-only legacy root). The
        // absence claim is the one claim with no content bytes to
        // re-verify, so it carries its own cross-check: any record
        // keyed under the family anywhere in the store (on-chain or
        // orphan) DISAGREES with the claim — a forged or corrupt
        // unfounded locator can never suppress a scene document that
        // exists, and the disagreement degrades to the walk (the
        // safe direction; an orphan-only match equally degrades,
        // never serves).
        if locator.scene_record == Hash::ZERO {
            // `any_record_keyed` reports PRESENCE; the unfounded
            // claim needs absence.
            let scene_records_absent = !medium
                .any_record_keyed(SCENE_FAMILY.as_bytes())
                .map_err(|error| format!("probe the scene family: {error}"))?;
            if scene_records_absent {
                let document = SceneDocument::from_v1_object(&SceneObject::default())
                    .map_err(|error| format!("read authored scene: {error}"))?;
                return Ok((
                    document,
                    LatestLookupReport {
                        path: LatestLookupPath::Locator,
                        record_reads: medium.walk_stats().direct_record_reads,
                    },
                ));
            }
            // A record keyed under the family exists: the unfounded
            // claim failed re-verification — the walk is the
            // authority.
        }
        // The named record must verify at its own identity (the
        // content-addressed row), carry the scene family, and match
        // the locator's content commitment — every claim re-verified
        // before the locator serves anything.
        let record = medium.read_record(&locator.scene_record);
        let verified = record.is_ok_and(|record| {
            record
                .idempotency_key
                .as_deref()
                .is_some_and(|key| key.starts_with(SCENE_FAMILY.as_bytes()))
                && record.content_refs.as_slice() == [locator.scene_content]
        });
        if verified {
            let bytes = medium
                .read_object(&locator.scene_content)
                .map_err(|error| format!("read the scene content: {error}"))?;
            let (document, _form) = decode_family_head(&bytes, limits)
                .map_err(|error| format!("read authored scene: {error}"))?;
            return Ok((
                document,
                LatestLookupReport {
                    path: LatestLookupPath::Locator,
                    record_reads: medium.walk_stats().direct_record_reads,
                },
            ));
        }
        // A mismatched or unreadable named record: the locator's
        // claims failed re-verification — the walk is the authority.
    }
    // The compatible fallback: the mandatory verified walk, exactly
    // the lookup's pre-locator shape (the selection riding the cold
    // walk — the ten-priority ruling's own form).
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
        project.attach_asset(registered.reference).unwrap();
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
    /// WITNESS (the FA-07 locator's own wire form): the three
    /// identities round-trip byte-exactly; every noncanonical shape
    /// refuses typed — a wrong domain, a truncated identity, a
    /// trailing byte, a short row — never a guessed decode (the
    /// fail-closed law every versioned form carries; the refusal is
    /// the lookup's invalid-locator fallback).
    #[test]
    fn the_scene_locator_form_round_trips_and_refuses_noncanonical_shapes() {
        use super::{SCENE_LOCATOR_DOMAIN, SceneLocator};
        use engine_core::Decoder;
        use engine_persist::Hash;
        let identity = |seed: u8| Hash::from_bytes(&[seed; Hash::WIDTH as usize]).unwrap();
        let locator = SceneLocator {
            proven_head: identity(1),
            scene_record: identity(2),
            scene_content: identity(3),
        };
        let bytes = locator.encode();
        assert_eq!(SceneLocator::decode(&bytes).unwrap(), locator);
        // The unfounded form round-trips identically.
        let unfounded = SceneLocator::unfounded(identity(4));
        assert_eq!(
            SceneLocator::decode(&unfounded.encode()).unwrap(),
            unfounded
        );
        // A wrong domain refuses (the version identity).
        let wrong_domain = {
            let mut encoder = Encoder::new();
            encoder.write_str("postrust/editor-scene-locator/2");
            encoder.write_bytes(&[0u8; Hash::WIDTH as usize]);
            encoder.write_bytes(&[0u8; Hash::WIDTH as usize]);
            encoder.write_bytes(&[0u8; Hash::WIDTH as usize]);
            encoder.into_bytes()
        };
        assert!(SceneLocator::decode(&wrong_domain).is_err());
        // A truncated identity refuses.
        assert!(SceneLocator::decode(&bytes[..bytes.len() - 1]).is_err());
        // A trailing byte refuses.
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(SceneLocator::decode(&trailing).is_err());
        // A short row refuses.
        assert!(SceneLocator::decode(b"po").is_err());
        // The wire form is fixed-width and domain-led (the shape the
        // service battery forges independently).
        let mut decoder = Decoder::new(&bytes);
        assert_eq!(
            decoder
                .read_str(engine_core::wire::MAX_TAG_LEN, "domain-tag")
                .unwrap(),
            SCENE_LOCATOR_DOMAIN
        );
    }
}
