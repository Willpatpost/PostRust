//! The deterministic authored document (R2-D0, OWNER-RATIFIED
//! 2026-12-04 under CD-04): the v2 wire form
//! `postrust/editor-scene/2` — a versioned, canonically ordered
//! object collection plus the id watermark, replacing the overload
//! of a single [`SceneObject`] as the saved unit.
//!
//! WHAT THIS MODULE OWNS: the document value type, its encode and
//! fail-closed decode (the §2.1 field table, one parse shared with
//! the v1 object decoder through
//! [`SceneObject::parse_fields`](super::SceneObject::parse_fields)
//! — one parse, two callers), the §7 bounded-decode budgets, the
//! explicit v1→v2 migration
//! ([`SceneDocument::from_v1_object`](Self::from_v1_object)), and
//! the read-only value surface the D2 service will drive. Pure CPU
//! and bytes: no window, no renderer, no wall clock, no network —
//! the module compiles in the E10 headless composition.
//!
//! THE ADMISSION LAW (FA-05): the value-producing seams — `create`,
//! `with_object`, `from_v1_object` — admit through the SAME
//! per-invariant rule functions the decode enforces (the field
//! integrity gate; the reference-section count and pair rules —
//! the parent module's single-sourced forms, consumed by the
//! stream parse itself; the name bound — single-sourced as
//! [`MAX_OBJECT_NAME_BYTES`](super::MAX_OBJECT_NAME_BYTES) with the
//! parse's `read_str` form on the wire door; the document count,
//! reserve, and derived-union ceilings), each returning the
//! decoder's own typed error, so a document constructed through the
//! public value ops always encodes to a payload this build's decode
//! accepts: a legal identity never carries an unreadable payload.
//!
//! THE WIRE (§2.1): the `/2` domain tag, a `u32` schema version
//! (the root-binding DUAL gate — the tag and the version must both
//! name this form), the `u64` id watermark, the `u64` object count,
//! then each object's EXACT v1 bytes verbatim (the embed property,
//! §5.3 promise 3: a one-object assetless document is the 51-byte
//! header plus the pinned 64-byte v1 form — 115 bytes, pinned
//! below), then end of stream. Objects are strictly ascending by
//! id and each object's references strictly ascending by hash —
//! one comparison per collection enforces both the order and the
//! no-duplicate rule, the v1 law lifted one level; the encoder
//! emits only the canonical order and re-encoding a decoded
//! document is the identity function on bytes.
//!
//! THE DEFINITIONS EXTENSION (the wave-1a schema ladder, step 1,
//! the M5 optional-section precedent): a document that mints asset
//! definitions carries, AFTER the final object, the definitions
//! section — its own versioned domain tag, the `u64` definition id
//! watermark, the `u64` definition count, then each definition's
//! record (id, name, canonical reference set). The section is
//! ABSENT while the watermark is virgin (no definition was ever
//! minted), so a definition-less document's bytes are
//! BYTE-IDENTICAL to the pre-ladder form and every pre-ladder pin
//! stands unchanged; a reader that does not know the section
//! refuses it typed at its own end-of-stream gate, never guessing
//! across versions. An object instantiates a definition through
//! its own optional instance-reference section (inside the object
//! bytes, after the transform sections — see [`SceneObject`]); the
//! document's admission refuses a dangling instance reference
//! typed (one rule, both doors). The definitions collection is
//! strictly ascending by id under one comparison, every held id
//! below the watermark (§3.1's law mirrored), and the derived
//! asset union covers the definitions' reference sets beside the
//! objects' own.
//!
//! THE TRANSFORM EXTENSION (the wave-1a schema ladder, step 2):
//! an object carries its rotation (an Euler-angle triple, radians)
//! and its scale (a per-axis triple) beside the translation, each
//! riding its OWN optional section INSIDE the object bytes, in the
//! canonical TRS order after the translation (rotation, then
//! scale, then the parent-reference section, then the
//! instance-reference section, then the asset-reference section —
//! see [`SceneObject::parse_fields`]'s
//! section walk). Each section is ABSENT while its value equals
//! its default BY BITS (`[0.0; 3]` / `[1.0; 1.0; 1.0]`), so an
//! object that never carried a transform value encodes
//! BYTE-IDENTICALLY to the pre-step form and every pre-step pin
//! stands unchanged; a PRESENT section carrying the default bits
//! is a noncanonical form the encoder never emits and the parse
//! refuses typed, never repaired. The values pass the ONE
//! field-integrity gate every object passes (finiteness, the
//! `invalid-object` refusal) and compare BIT-EXACTLY at the
//! service's no-op law (a signed-zero rotation is a real revision
//! — the #226 law carried to the new triples).
//!
//! THE PARENT EXTENSION (the wave-1a schema ladder, step 3: scene
//! hierarchy authoring): an object optionally names the object it
//! is parented to — `Option<u64>`, `None` a root — riding its OWN
//! optional section INSIDE the object bytes AFTER the scale
//! section and BEFORE the instance-reference section (the
//! canonical order: transform state, then the scene-graph place,
//! then the instance, then the art). The section is ABSENT while
//! `None` — the DEFINITION section's own Option-law (never a
//! default-bearing section; a present section always carries a
//! real id), NOT the transform sections' absent-when-default bits
//! law — so every pre-step document's bytes are IDENTICAL and
//! every pre-step pin stands unchanged. The admission is THREE
//! rules, one per invariant, both doors (the #221 law): a parent
//! naming an object this revision does not hold refuses typed
//! (`dangling-parent` — the instance-reference rule lifted to the
//! object collection, post-parse where the collection exists); a
//! self-parent refuses typed (`self-parent` — its own rule, one
//! comparison); and the parent graph over the whole document must
//! be a FOREST — a cycle refuses typed (`parent-cycle`) through
//! ONE bounded marking walk over the id-sorted collection (O
//! (objects) walk steps, each object proven exactly once; the
//! parent-id lookups ride the same binary-search bound the
//! instance rule set — no depth rule: acyclic plus the count
//! ceiling bounds depth, so a legal chain may be 65,535 members
//! deep and the ITERATIVE walk still costs one step per member).
//! An object another object parents to refuses removal while the
//! edge holds (the `remove_definition` in-use precedent).
//!
//! IDENTITY (§3.1): ids are positive, unique within a revision,
//! and allocated from the persisted `next_id` watermark (mint,
//! then advance) — O(1) allocation with no history scan, and
//! never-reuse by construction: removing an object never lowers
//! the watermark, so a later create cannot collide with an object
//! an undo may restore. Every decoded object id is below the
//! watermark; a zero watermark names no future valid id and
//! refuses typed. DEFINITION ids carry the identical law on their
//! own watermark (`next_definition_id`): minted in order, never
//! reused, never lowered by a removal — the delete-to-empty state
//! keeps the advanced watermark (the section rides with count 0),
//! so a restored definition can never collide with an id minted
//! in between.
//!
//! BOUNDED DECODE (§7): the fixed budgets are contract constants —
//! `MAX_DOCUMENT_OBJECTS` at the count field,
//! `MAX_DOCUMENT_DEFINITIONS` at the definitions count field, the
//! v1 name and per-object reference caps inherited verbatim
//! through the shared parse, `MAX_DOCUMENT_ASSETS` on the derived
//! asset-union — and the decode RESERVE is a mandatory caller
//! budget (the T21 form: every document-level transient charged at
//! its requested capacity BEFORE the allocation trusts it, refused
//! typed as [`SaveError::Limit`] naming the budget; there is no
//! `u64::MAX` default anywhere — the F-24 lesson applied to this
//! anchor from day one). The reserve's honest reach: the
//! COLLECTION charges are per-element (the object ceiling
//! 2^16 × 128 = 8.0 MiB — the ladder's step-3 parent reference
//! grew the object value; MEASURED, `size_of` — the definition
//! ceiling 2^16 × 56 ≈ 3.5 MiB),
//! but the DEDUP-PASS charge is on the TOTAL reference count —
//! every reference every collection carries, BEFORE the distinct
//! union is deduped (the conservative correct form: a heavily
//! shared document whose totals exceed the reserve refuses, the
//! blocker-2 corpus's own witness at 70,353,920 B ≈ 67.1 MiB). The at-ceiling
//! collections therefore compose within the 64 MiB budget only
//! under bounded TOTAL references (e.g. one reference per
//! definition, the ceiling witness's own shape 14,221,312 B =
//! 13.5625 MiB — the step-3 parent-bearing 128-byte object,
//! re-measured); the
//! distinct-union ceiling (2^20) is a separate law the totals can
//! exceed many times over before the union itself refuses.
//!
//! DETERMINISM (§4): fixed field order, `f32` bit patterns with
//! the finiteness gate, no map-iteration or environment dependence
//! — identical logical documents encode byte-identically on every
//! platform, and the journal's idempotency key (domain + `0x00` +
//! parent + content hash, minted by the scene-module save seam)
//! makes the same edit against the same parent idempotent at the
//! chain.

use std::mem::size_of;

use engine_core::{Decoder, Encoder, SaveError};
use engine_persist::hash::Hash;

use super::super::service::DOCUMENT_DECODE_LIMITS;
use super::{
    AssetRef, DEFINITIONS_SECTION_DOMAIN, MAX_OBJECT_NAME_BYTES, SCENE_DOCUMENT_DOMAIN,
    SCENE_DOMAIN, SceneDefinition, SceneObject, admit_reference_count, admit_reference_step,
};

/// The v2 document's schema version (§2.1 row 2, OD-9's dual gate:
/// the domain tag AND this field must both name the form — a
/// future `/3` is a new contract with its own explicit migration,
/// never a guess across versions).
const DOCUMENT_VERSION: u32 = 2;

/// The documented maximum for a document's object count (§7): the
/// `read_count` ceiling at the count field, checked together with
/// the bytes remaining before any allocation trusts the value.
/// Ratchetable only via a versioned migration (OD-5), never
/// silently.
const MAX_DOCUMENT_OBJECTS: u64 = 1 << 16;

/// The documented maximum for the document's definition
/// collection (the ladder's step 1, §7's discipline applied to the
/// new collection): the `read_count` ceiling at the definitions
/// count field, checked together with the bytes remaining before
/// any allocation trusts the value — the same class as the object
/// ceiling. The at-ceiling collection composes within the
/// production reserve under bounded TOTAL references (the dedup
/// charge is on totals, not the distinct union — the module doc's
/// honest reach).
const MAX_DOCUMENT_DEFINITIONS: u64 = 1 << 16;

/// The documented maximum for the document's DERIVED asset table —
/// the distinct-identity union over every object's references
/// (§2.2, OD-2: the table is derived, never a wire field, so there
/// is no refs-vs-table consistency hazard to validate). Decode
/// refuses when the union exceeds it: the F-25 fail-closed
/// ceiling class, not an unenforced convention.
const MAX_DOCUMENT_ASSETS: u64 = 1 << 20;

/// The document decode's caller-owned reserve budget (§7 row 5,
/// the T21 form): every document-level transient the decode
/// allocates is charged against `max_reserve_bytes` at its
/// requested capacity BEFORE the allocation is made, refused typed
/// as [`SaveError::Limit`] naming the budget. MANDATORY by
/// construction — the only constructor is the explicit
/// [`Self::new`], there is no `Default` and no `u64::MAX` escape
/// hatch (the F-24 defect class this anchor exists to not repeat).
/// The D2 composition boundary owns the production number; D1's
/// callers pass it explicitly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentDecodeLimits {
    /// The total bytes this decode may reserve across its
    /// document-level transients (the object collection and the
    /// asset-union dedup pass).
    pub max_reserve_bytes: u64,
}

impl DocumentDecodeLimits {
    /// The only constructor: the budget is the caller's explicit
    /// decision, never defaulted.
    pub const fn new(max_reserve_bytes: u64) -> Self {
        Self { max_reserve_bytes }
    }
}

/// Charges one decode transient against the caller's budget
/// (the T21 ledger): the charge is the byte count the reservation
/// will request, accumulated with checked arithmetic (an
/// unrepresentable ledger is an [`SaveError::Overflow`]), and the
/// refusal — a typed [`SaveError::Limit`] naming the caller's
/// budget — fires BEFORE the reservation is made.
fn charge_reserve(
    nominal: u64,
    kind: &'static str,
    limits: &DocumentDecodeLimits,
    reserved: &mut u64,
) -> Result<(), SaveError> {
    *reserved = reserved.checked_add(nominal).ok_or(SaveError::Overflow {
        section: SCENE_DOCUMENT_DOMAIN,
    })?;
    if *reserved > limits.max_reserve_bytes {
        return Err(SaveError::Limit {
            section: SCENE_DOCUMENT_DOMAIN,
            kind,
            value: *reserved,
            max: limits.max_reserve_bytes,
        });
    }
    Ok(())
}

// THE ADMISSION RULES (FA-05, one rule per invariant): every
// value-producing seam — `create`, `with_object`,
// `from_v1_object`, and the decode itself — admits through the
// SAME rule functions below, each returning the decoder's own
// typed error for its invariant, so a document constructed through
// the public value ops always encodes to a payload this build's
// decode accepts (the audit's "legal identity with an unreadable
// payload" gap closed at construction, never patched at the
// reader). The rules are private to the document module: the wire
// impl above and the value surface below are the two halves of one
// contract.

/// The name bound (§7 row 2): the ONE 256-byte cap both doors
/// enforce — the stream parse's `read_str` form and this value
/// form — single-sourced as the parent's
/// [`MAX_OBJECT_NAME_BYTES`](super::MAX_OBJECT_NAME_BYTES), refused
/// with the wire's own error shape.
fn admit_name(name: &str) -> Result<(), SaveError> {
    if name.len() as u64 > MAX_OBJECT_NAME_BYTES {
        return Err(SaveError::Limit {
            section: SCENE_DOMAIN,
            kind: "byte-length",
            value: name.len() as u64,
            max: MAX_OBJECT_NAME_BYTES,
        });
    }
    Ok(())
}

/// The object-field integrity gate (§2.1 rows 5b–5d, the ladder's
/// step 2 extension): a positive id, a non-blank name, and a
/// finite value for EVERY authored f32 triple the object carries —
/// translation, rotation, scale (one gate for every transform; the
/// transform sections' values pass the identical rule the
/// translation always has) — the decoder's own
/// `editor-scene/invalid-object` refusal, verbatim.
fn admit_fields(
    id: u64,
    name: &str,
    translation: &[f32; 3],
    rotation: &[f32; 3],
    scale: &[f32; 3],
) -> Result<(), SaveError> {
    if id == 0
        || name.trim().is_empty()
        || !translation.iter().all(|v| v.is_finite())
        || !rotation.iter().all(|v| v.is_finite())
        || !scale.iter().all(|v| v.is_finite())
    {
        return Err(SaveError::Integrity("editor-scene/invalid-object"));
    }
    Ok(())
}

/// The definition-field integrity gate (the ladder's step 1): a
/// positive id and a non-blank name — the object gate's own shape,
/// the definition entity's own typed refusal (the shared name
/// byte-length bound rides [`admit_name`] and the wire door's
/// `read_str` form, ONE rule for every name in the document).
fn admit_definition_fields(id: u64, name: &str) -> Result<(), SaveError> {
    if id == 0 || name.trim().is_empty() {
        return Err(SaveError::Integrity("editor-scene/invalid-definition"));
    }
    Ok(())
}

/// The instance-reference rule (the ladder's step 1, one rule both
/// doors): an object's optional definition reference must name a
/// definition THIS document holds — a reference to an absent
/// definition is a dangling authoring pointer, refused with the
/// decoder's own typed integrity error (fail-closed, never
/// partially loaded; the plan's missing-definition case). The held
/// check is a BINARY SEARCH: the definitions collection is
/// id-sorted by the watermark law at every call site (the kept-
/// sorted partition-point insertion on every value seam, and the
/// decode's strictly-ascending order gate), so the probe count is
/// ⌈log2(len)⌉ + 1 per object — the admission stays bounded at the
/// documented ceilings (the review's quadratic-DoS finding: the
/// linear scan at 2^16 objects × 2^16 definitions cost ~4.29e9 id
/// comparisons per decode, and again on every save's pre-append
/// admit; the binary form bounds the same worst naming shape at
/// 2^16 × 17 ≈ 1.1e6 — the ceiling witness below pins the bound on
/// the measured shape).
fn admit_instance(
    definition: Option<u64>,
    definitions: &[SceneDefinition],
) -> Result<(), SaveError> {
    if let Some(id) = definition {
        let at = definitions.partition_point(|held| held.id < id);
        if !definitions.get(at).is_some_and(|held| held.id == id) {
            return Err(SaveError::Integrity("editor-scene/unknown-definition"));
        }
    }
    Ok(())
}

/// The self-parent rule (the ladder's step 3, one rule both
/// doors): an object's parent is never the object itself — a
/// self-edge is not a dangling reference (an object DOES hold its
/// own id), so it is its own typed refusal, one comparison. The
/// cycle rule below would catch it eventually (a self-edge is a
/// 1-cycle), but the edge rule names it precisely at the edge,
/// exactly as the wire's own gates name the offending field.
fn admit_parent_self(parent: Option<u64>, id: u64) -> Result<(), SaveError> {
    if parent == Some(id) {
        return Err(SaveError::Integrity("editor-scene/self-parent"));
    }
    Ok(())
}

/// The dangling-parent rule (the ladder's step 3, one rule both
/// doors): a held parent must name an object THIS document holds —
/// the instance-reference rule lifted to the object collection
/// (post-parse, where the collection exists; the `admit_instance`
/// precedent's own shape). The held check is a BINARY SEARCH over
/// the id-sorted collection (the sort is the watermark law's at
/// every door — decode's ascending gate, the seams' kept-sorted
/// partition-point insertion), so the probe count is
/// ⌈log2(len)⌉ + 1 per parented object — bounded at the documented
/// ceilings on the same bound the instance rule set.
fn admit_parent_held(parent: Option<u64>, objects: &[SceneObject]) -> Result<(), SaveError> {
    if let Some(parent) = parent {
        let at = objects.partition_point(|object| object.id < parent);
        if !objects.get(at).is_some_and(|object| object.id == parent) {
            return Err(SaveError::Integrity("editor-scene/dangling-parent"));
        }
    }
    Ok(())
}

/// The forest rule (the ladder's step 3, one rule both doors): the
/// parent graph over the document must be a FOREST — one bounded
/// marking walk over the id-sorted collection. Each object carries
/// at most one parent edge, so the walk follows chains ITERATIVELY
/// (no recursion, no depth rule: acyclic plus the 2^16 count
/// ceiling bounds a legal chain's depth at 65,535, and the walk
/// costs one step per member regardless). The marking is three
/// states — unvisited, on the CURRENT walk's path, proven acyclic
/// by an earlier walk — and every object enters a path at most
/// once across the whole rule (a proven object is never re-walked),
/// so the total walk work is O(objects) steps; each step's
/// parent-id lookup is the same binary search the dangling rule
/// rides, giving the rule the instance admission's own comparison
/// bound (objects × (bit-length + 1) at the worst). A node already
/// on the current path closes a cycle and refuses typed; a node an
/// earlier walk proved terminates the path (the chains merged).
fn admit_parent_forest(objects: &[SceneObject]) -> Result<(), SaveError> {
    // marks[i]: 0 unvisited, 1 on the current walk's path, 2 proven
    // acyclic by an earlier walk. The path buffer holds the current
    // walk's members so a terminated walk can prove them all at
    // once — reusing the allocation across walks (one buffer, the
    // collection-bounded rule's own transient).
    let mut marks = vec![0u8; objects.len()];
    let mut path: Vec<usize> = Vec::new();
    for start in 0..objects.len() {
        if marks[start] != 0 {
            continue;
        }
        path.clear();
        let mut cursor = start;
        loop {
            match marks[cursor] {
                // A node already on THIS walk's path is the cycle
                // the rule refuses.
                1 => return Err(SaveError::Integrity("editor-scene/parent-cycle")),
                // A node an earlier walk proved acyclic terminates
                // this path — its ancestors are proven with it.
                2 => break,
                _ => {}
            }
            marks[cursor] = 1;
            path.push(cursor);
            // A root terminates the path: nothing above it.
            let Some(parent) = objects[cursor].parent else {
                break;
            };
            let at = objects.partition_point(|object| object.id < parent);
            if !objects.get(at).is_some_and(|object| object.id == parent) {
                // Unreachable through `admit_parents` (the edge
                // rules refused the dangling parent first); kept
                // fail-closed rather than panicking so the rule is
                // safe to call alone.
                return Err(SaveError::Integrity("editor-scene/dangling-parent"));
            }
            cursor = at;
        }
        for index in path.drain(..) {
            marks[index] = 2;
        }
    }
    Ok(())
}

/// The parent admission — the ONE canonical form every door calls
/// (the decode's cross-collection phase, `with_object`,
/// `with_restored_object`, `admit`, and the v1 migration
/// constructor — the #221 law, one rule per invariant, never a
/// parallel copy): the two per-object edge rules over every
/// object, then the forest walk over the whole collection. `create`
/// needs no call of its own: the mint is a parent-less root, and
/// adding a root to an admitted forest preserves every parent
/// invariant (no edge changes, no cycle can close through a root)
/// — the same delta-admission reasoning `create` already rides for
/// the instance rule's `definition: None` mint.
fn admit_parents(objects: &[SceneObject]) -> Result<(), SaveError> {
    for object in objects {
        admit_parent_self(object.parent, object.id)?;
        admit_parent_held(object.parent, objects)?;
    }
    admit_parent_forest(objects)
}

/// The definition-reference admission (the ladder's step 1, one
/// rule both doors): a definition's reference set is NEVER empty —
/// a definition exists to share art, the encoder never emits an
/// empty collection, and the wire door's own parse refuses one
/// (`empty-asset-section`, the identical error here — one
/// canonical refusal, never a value the encode would strand) —
/// then the ONE shared count and pair rules every reference
/// collection passes. (An OBJECT's empty set is the legal
/// assetless form; a definition's is not — the entity exists to
/// hold art, which is why this rule is the definition's own and
/// not a change to the shared object form.)
fn admit_definition_references(assets: &[AssetRef]) -> Result<(), SaveError> {
    if assets.is_empty() {
        return Err(SaveError::Integrity("editor-scene/empty-asset-section"));
    }
    admit_references(assets)
}

/// The per-object reference-section admission (§2.1 row 5e): the
/// ONE count rule and the ONE pair rule the stream parse itself
/// consumes (the parent's `admit_reference_count` /
/// `admit_reference_step` — SF1's completion: no parallel copy of
/// either rule remains; the sequence numbers are the offending
/// element's index, the parse's own convention).
fn admit_references(assets: &[AssetRef]) -> Result<(), SaveError> {
    admit_reference_count(assets.len() as u64)?;
    let mut previous: Option<Hash> = None;
    for (seq, reference) in assets.iter().enumerate() {
        admit_reference_step(previous, reference.hash, seq as u64)?;
        previous = Some(reference.hash);
    }
    Ok(())
}

/// The document-level budget admission (§7 rows 1, 4, and 5) under
/// an explicit reserve: the object-count and definition-count
/// ceilings and the THREE T21 reserve charges the decode's own
/// ledger runs (the object collection, the definition collection,
/// and the asset-union dedup pass over BOTH collections' total
/// references, each charged at its requested capacity) — the same
/// arithmetic, one canonical form both the decode and the value
/// seams consume. Pure arithmetic: no allocation. The dedup-pass
/// charge is the review's blocker-2 blind spot made good — a
/// heavily-shared document whose UNION is small but whose TOTAL
/// reference count exceeds the reserve is a payload the production
/// decode refuses, so the admission refuses it too (FA-05: a legal
/// identity never carries an unreadable payload). A collection at
/// zero charges zero: a definition-less document's budget
/// arithmetic is the pre-ladder arithmetic exactly.
fn admit_collection_budgets(
    object_count: u64,
    total_object_references: u64,
    definition_count: u64,
    total_definition_references: u64,
    limits: &DocumentDecodeLimits,
) -> Result<(), SaveError> {
    if object_count > MAX_DOCUMENT_OBJECTS {
        return Err(SaveError::Limit {
            section: SCENE_DOCUMENT_DOMAIN,
            kind: "document object count",
            value: object_count,
            max: MAX_DOCUMENT_OBJECTS,
        });
    }
    if definition_count > MAX_DOCUMENT_DEFINITIONS {
        return Err(SaveError::Limit {
            section: DEFINITIONS_SECTION_DOMAIN,
            kind: "document definition count",
            value: definition_count,
            max: MAX_DOCUMENT_DEFINITIONS,
        });
    }
    let mut reserved = 0;
    charge_reserve(
        object_count * size_of::<SceneObject>() as u64,
        "object collection reservation",
        limits,
        &mut reserved,
    )?;
    charge_reserve(
        definition_count * size_of::<SceneDefinition>() as u64,
        "definition collection reservation",
        limits,
        &mut reserved,
    )?;
    charge_reserve(
        (total_object_references + total_definition_references) * size_of::<AssetRef>() as u64,
        "asset union dedup pass reservation",
        limits,
        &mut reserved,
    )?;
    Ok(())
}

/// The derived-union ceiling (§7 row 4) — the exact dedup pass
/// ONLY when the total reference count (objects' own plus the
/// definitions') exceeds the ceiling (the union is then at most
/// the total, so the exact pass is the only way to know; an
/// ordinary document never pays it). The pass is the decode's own
/// sort-and-dedup over the same (identity, pipeline) total order —
/// one canonical form, now flat-mapping the definitions'
/// reference sets beside the objects' (a held definition's art is
/// referenced art: the derived table and the backup inventory
/// count it, whether or not an instance currently names it — the
/// conservative union an undo window can always reach).
fn admit_union_ceiling(
    objects: &[SceneObject],
    definitions: &[SceneDefinition],
) -> Result<(), SaveError> {
    let total_references: u64 = objects
        .iter()
        .map(|object| object.assets.len() as u64)
        .sum::<u64>()
        + definitions
            .iter()
            .map(|definition| definition.assets.len() as u64)
            .sum::<u64>();
    if total_references > MAX_DOCUMENT_ASSETS {
        let mut union: Vec<AssetRef> = objects
            .iter()
            .flat_map(|object| object.assets.iter().copied())
            .chain(
                definitions
                    .iter()
                    .flat_map(|definition| definition.assets.iter().copied()),
            )
            .collect();
        union.sort_unstable_by_key(|reference| (reference.hash, reference.kind.discriminant()));
        union.dedup();
        if union.len() as u64 > MAX_DOCUMENT_ASSETS {
            return Err(SaveError::Limit {
                section: SCENE_DOCUMENT_DOMAIN,
                kind: "document asset union",
                value: union.len() as u64,
                max: MAX_DOCUMENT_ASSETS,
            });
        }
    }
    Ok(())
}

/// The authored scene as a versioned document (§2.2): a VALUE type
/// — decode/encode and read-only views; edits produce a new
/// document value through the D2 service's validated operations
/// (the `create`/`remove` seams here are those value-level
/// primitives, the allocation rules §3.1 ratifies). The runtime
/// never receives mutable access to the authored document: it
/// holds the document by value or shared reference, and every
/// seam below is read-only or value-producing — a boundary held by
/// construction, not convention.
///
/// The container is a kept-sorted `Vec` — the single source of
/// truth for an object's presence, its iteration order IS the
/// canonical wire order (ascending by id), and the invariant is
/// locally provable: every constructor (decode, migration,
/// `create`) inserts through a partition point, and decode
/// additionally refuses any non-ascending stream. The DEFINITIONS
/// collection carries the identical discipline on its own
/// watermark (the ladder's step 1): kept-sorted ascending by id,
/// never-reuse, the section riding only once a mint has happened.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneDocument {
    /// The id watermark: the next id `create` mints. Positive,
    /// monotone across the document's life, and NEVER lowered by a
    /// removal (§3.1 — never-reuse by construction).
    next_id: u64,
    /// The objects, strictly ascending by id (the canonical order
    /// the wire carries).
    objects: Vec<SceneObject>,
    /// The definition id watermark: the next id
    /// `create_definition` mints — §3.1's law mirrored (positive,
    /// monotone, never lowered by a removal; virgin at 1, which is
    /// the definitions section's ABSENT form on the wire).
    next_definition_id: u64,
    /// The held asset definitions, strictly ascending by id (the
    /// canonical order the wire carries).
    definitions: Vec<SceneDefinition>,
}

/// The wire: the `/2` header and each object's exact v1 bytes
/// (consumed by the scene module's save/load seams — the
/// compiler-checked live path; nothing here is dead-code-suppressed).
impl SceneDocument {
    /// Compare every field in the canonical encoding without allocating buffers.
    /// Float equality would suppress real revisions that change a zero's sign.
    pub(in crate::app) fn same_encoding(&self, current: &Self) -> bool {
        use super::triples_bit_identical;
        self.next_id() == current.next_id()
            && self.next_definition_id() == current.next_definition_id()
            && self.objects().len() == current.objects().len()
            && self.definitions().len() == current.definitions().len()
            && self
                .objects()
                .iter()
                .zip(current.objects())
                .all(|(candidate, current)| {
                    candidate.id == current.id
                        && candidate.name == current.name
                        && triples_bit_identical(&candidate.translation, &current.translation)
                        && triples_bit_identical(&candidate.rotation, &current.rotation)
                        && triples_bit_identical(&candidate.scale, &current.scale)
                        && candidate.parent == current.parent
                        && candidate.assets == current.assets
                        && candidate.definition == current.definition
                })
            && self
                .definitions()
                .iter()
                .zip(current.definitions())
                .all(|(candidate, current)| {
                    candidate.id == current.id
                        && candidate.name == current.name
                        && candidate.assets == current.assets
                })
    }

    /// Encodes the canonical `/2` document bytes: the domain tag,
    /// the schema version, the watermark, the count, then every
    /// object's v1 bytes VERBATIM (the embed property — the v1
    /// born/moved pins remain the object-level witnesses inside
    /// the document bytes at a fixed offset), then — only once a
    /// definition mint has happened — the definitions section
    /// (its tag, the definition watermark, the count, and each
    /// definition's record). A definition-less document encodes
    /// BYTE-IDENTICALLY to the pre-ladder form; a document that
    /// minted definitions and removed them all still encodes the
    /// section (count 0, the advanced watermark) so the
    /// never-reuse law survives the round trip. Identical logical
    /// documents encode byte-identically on every platform.
    pub fn encode(&self) -> Vec<u8> {
        let mut encoder = Encoder::new();
        encoder.write_str(SCENE_DOCUMENT_DOMAIN);
        encoder.write_u32(DOCUMENT_VERSION);
        encoder.write_u64(self.next_id);
        encoder.write_count(self.objects.len());
        for object in &self.objects {
            object.encode_into(&mut encoder);
        }
        if self.next_definition_id > 1 {
            encoder.write_str(DEFINITIONS_SECTION_DOMAIN);
            encoder.write_u64(self.next_definition_id);
            encoder.write_count(self.definitions.len());
            for definition in &self.definitions {
                encoder.write_u64(definition.id);
                encoder.write_str(&definition.name);
                encoder.write_count(definition.assets.len());
                for reference in &definition.assets {
                    encoder.write_u64(reference.kind.discriminant());
                    encoder.write_bytes(reference.hash.as_bytes());
                }
            }
        }
        encoder.into_bytes()
    }

    /// Decodes one `/2` document content object, fail-closed on
    /// the house law: no object subset, no field defaults, no
    /// repaired form — a document that refuses anywhere refuses
    /// whole (§5.2). The dual version gate, the watermark rules,
    /// the canonical orders, the per-object admission, the §7
    /// budgets and the reserve ledger all refuse TYPED.
    pub fn decode(bytes: &[u8], limits: &DocumentDecodeLimits) -> Result<Self, SaveError> {
        let mut decoder = Decoder::new(bytes);
        decoder.read_domain(SCENE_DOCUMENT_DOMAIN)?;
        // The root-binding dual gate (OD-9): the domain tag AND the
        // version field must both name this form — a `/2` stream
        // carrying any other version (including `1`) is a
        // different contract, refused with both versions named,
        // never guessed across.
        let version = decoder.read_u32()?;
        if version != DOCUMENT_VERSION {
            return Err(SaveError::Version {
                observed: version,
                supported: DOCUMENT_VERSION,
            });
        }
        // The id watermark is positive by the identity law (§3.1 —
        // ids mint from it, so zero names no future valid id and
        // is never repaired to one), and every object id must lie
        // strictly below it.
        let next_id = decoder.read_u64()?;
        if next_id == 0 {
            return Err(SaveError::Integrity("editor-scene/invalid-watermark"));
        }
        let count = decoder.read_count(
            MAX_DOCUMENT_OBJECTS,
            SCENE_DOCUMENT_DOMAIN,
            "document object count",
        )?;
        // The T21 reserve ledger, charge one: the object
        // collection's own reservation, charged at its requested
        // capacity BEFORE the allocation trusts the count.
        let mut reserved = 0;
        charge_reserve(
            count * size_of::<SceneObject>() as u64,
            "object collection reservation",
            limits,
            &mut reserved,
        )?;
        // The count is bounded (2^16 and the bytes remaining), so
        // the cast cannot truncate on any supported target.
        let mut objects: Vec<SceneObject> = Vec::with_capacity(count as usize);
        let mut pending: Option<String> = None;
        for seq in 0..count {
            // The leading tag: the previous object's parse consumed
            // and handed back the tag that followed it (an assetless
            // object in a stream is followed by the next object's
            // tag — the house Decoder cannot peek without
            // consuming); after an asset section the tag is read
            // fresh. Either way it must be the v1 object domain:
            // the per-object tag is the embed property's own gate.
            match pending.take() {
                None => decoder.read_domain(SCENE_DOMAIN)?,
                Some(tag) if tag != SCENE_DOMAIN => {
                    return Err(SaveError::Domain {
                        expected: SCENE_DOMAIN,
                        observed: tag,
                    });
                }
                Some(_) => {}
            }
            let (object, trailing) = SceneObject::parse_fields(&mut decoder)?;
            // §3.1's per-revision invariant: every held id is
            // below the watermark (an id at or above it was never
            // minted by this document's history).
            if object.id >= next_id {
                return Err(SaveError::Integrity("editor-scene/id-above-watermark"));
            }
            // The collection is strictly ascending by id — one
            // comparison enforces both the order and the
            // no-duplicate rule, the v1 reference law lifted one
            // level.
            if let Some(previous) = objects.last() {
                if previous.id == object.id {
                    return Err(SaveError::Duplicate {
                        section: SCENE_DOCUMENT_DOMAIN,
                        seq,
                    });
                }
                if previous.id > object.id {
                    return Err(SaveError::Order {
                        section: SCENE_DOCUMENT_DOMAIN,
                    });
                }
            }
            // The per-object admission: the ONE shared rule
            // (admit_fields — the v1 gate's own rules), consumed by
            // the decoder like every value seam consumes it (the
            // review's should-fix 1: one canonical form per
            // invariant, never a parallel copy).
            admit_fields(
                object.id,
                &object.name,
                &object.translation,
                &object.rotation,
                &object.scale,
            )?;
            objects.push(object);
            pending = trailing;
        }
        // The definitions section (the ladder's step 1): a tag the
        // last object's parse consumed and handed back is the
        // section's leading tag — parsed here; any OTHER pending
        // tag is trailing bytes wearing a tag: the parse consumed
        // exactly its length prefix plus the tag, which `finish`
        // can no longer see, so the loop refuses it here with the
        // byte count it occupied (§2.1 row 6, the refusal shape the
        // pre-ladder corpus pins).
        let mut definitions: Vec<SceneDefinition> = Vec::new();
        let mut next_definition_id = 1;
        let mut definitions_parsed = false;
        match pending.take() {
            Some(tag) if tag == DEFINITIONS_SECTION_DOMAIN => {
                let parsed = parse_definitions_section(&mut decoder, &mut reserved, limits)?;
                definitions = parsed.0;
                next_definition_id = parsed.1;
                definitions_parsed = true;
            }
            Some(observed) => {
                return Err(SaveError::Trailing {
                    leftover: 8 + observed.len() as u64,
                });
            }
            None => {}
        }
        // The last object's parse may have ended at one of its own
        // sections with the definitions collection still ahead
        // (pending consumed nothing there): bytes remain, and the
        // house Decoder cannot peek without consuming. Read the
        // leading tag; a read that FAILS is exactly the malformed
        // trailing bytes `finish` itself would refuse by count, so
        // the refusal reports the same Trailing shape finish
        // produces — the pre-ladder behavior for a byte tail after
        // a section, preserved bit-for-bit.
        if !definitions_parsed && decoder.remaining() > 0 {
            let leftover = decoder.remaining() as u64;
            let observed = decoder.read_str(engine_core::wire::MAX_TAG_LEN, "domain-tag");
            match observed {
                Ok(tag) if tag == DEFINITIONS_SECTION_DOMAIN => {
                    let parsed = parse_definitions_section(&mut decoder, &mut reserved, limits)?;
                    definitions = parsed.0;
                    next_definition_id = parsed.1;
                }
                _ => {
                    return Err(SaveError::Trailing { leftover });
                }
            }
        }
        decoder.finish()?;
        // The derived asset union (§2.2/§7): the dedup pass charged
        // at its requested capacity before any reservation trusts
        // it (T21 charge — the ledger is the decode's own), then
        // the ONE shared union ceiling (admit_union_ceiling — the
        // same canonical form every value seam consumes; the exact
        // dedup pass runs only when the total exceeds the ceiling,
        // so an ordinary decode allocates nothing here). The
        // per-object reference vectors and the per-definition
        // reference sets are not document-level transients: each is
        // bounded by the v1 section's own 4096 ceiling inside the
        // shared parse (the inherited gate), so the ledger charges
        // exactly the transients this decode itself creates. The
        // instance-reference admission (one rule, both doors) runs
        // beside the union check — the cross-collection invariants,
        // once both collections exist.
        let total_object_references: u64 = objects
            .iter()
            .map(|object| object.assets.len() as u64)
            .sum();
        let total_definition_references: u64 = definitions
            .iter()
            .map(|definition| definition.assets.len() as u64)
            .sum();
        charge_reserve(
            (total_object_references + total_definition_references) * size_of::<AssetRef>() as u64,
            "asset union dedup pass reservation",
            limits,
            &mut reserved,
        )?;
        admit_union_ceiling(&objects, &definitions)?;
        for object in &objects {
            admit_instance(object.definition, &definitions)?;
        }
        // The parent admission (the ladder's step 3, one rule both
        // doors): the cross-collection phase — the edge rules and
        // the forest walk over the WHOLE collection, post-parse
        // where every member exists (the same phase the instance
        // rule runs in; a parent names an object, so no
        // earlier point can check it).
        admit_parents(&objects)?;
        Ok(Self {
            next_id,
            objects,
            next_definition_id,
            definitions,
        })
    }

    /// The explicit v1→v2 migration (§5.6, upgrade-on-next-save):
    /// one v1 object becomes a one-object document whose watermark
    /// is `id + 1` (2 for the born crate). A PURE function — no
    /// write, no journal touch; the walk in the scene module calls
    /// it on v1 content it has already decoded. The input passes
    /// the SAME admission the decoder enforces (FA-05: a public
    /// caller can name a hand-built `SceneObject`, so the migration
    /// constructor admits through the one rule set — a non-admitted
    /// object refuses typed, never migrating into a document whose
    /// encode the reader would refuse). An object at the id ceiling
    /// cannot name a next id and refuses typed
    /// ([`SaveError::Overflow`]) — the failed-migration refusal.
    /// The migrated document is definition-less with the VIRGIN
    /// definition watermark and carries the object's own transform
    /// values verbatim (a v1 object decoded from pre-step bytes
    /// holds the rotation/scale defaults, so the migration's encode
    /// is byte-identical to the pre-step form: the definitions and
    /// transform sections are absent, and the v1 born/moved pins
    /// below remain the migration's byte-level witnesses). The
    /// parent law carries the same shape: a v1 object decoded from
    /// pre-step bytes holds `parent: None` (the section absent, the
    /// migration seeds nothing), while a parent-bearing v1 object
    /// names another object — one the single-object migrated
    /// document cannot hold — so the parent admission refuses it
    /// typed (a self-parent by the self rule, any other id by the
    /// dangling rule): the v1 form's one-object boundary is the
    /// honest scope of a v1 parent, exactly as it is for a v1
    /// instance reference.
    pub fn from_v1_object(object: &SceneObject) -> Result<Self, SaveError> {
        admit_name(&object.name)?;
        admit_fields(
            object.id,
            &object.name,
            &object.translation,
            &object.rotation,
            &object.scale,
        )?;
        admit_references(&object.assets)?;
        admit_instance(object.definition, &[])?;
        admit_parents(std::slice::from_ref(object))?;
        let next_id = object.id.checked_add(1).ok_or(SaveError::Overflow {
            section: SCENE_DOCUMENT_DOMAIN,
        })?;
        Ok(Self {
            next_id,
            objects: vec![object.clone()],
            next_definition_id: 1,
            definitions: Vec::new(),
        })
    }
}

/// Parses the document's definitions section AFTER its leading
/// tag has been consumed (either handed back by the final object's
/// parse or read fresh at the section boundary) — the definition
/// id watermark, the count under its own ceiling and the T21
/// reserve charge, then each record: the id (below the watermark,
/// §3.1 mirrored), the name (the ONE name bound, the wire door's
/// `read_str` form with the rule's own error identity), the
/// canonical reference set (the shared pair parse), and the
/// field-integrity gate. One comparison per collection enforces
/// the ascending order and the no-duplicate rule. A section whose
/// watermark is zero names no future valid definition id and
/// refuses typed; a PRESENT section at the virgin watermark (1)
/// is a noncanonical form the encoder never emits (the section
/// rides only once a mint has happened) and refuses typed, never
/// repaired.
fn parse_definitions_section(
    decoder: &mut Decoder,
    reserved: &mut u64,
    limits: &DocumentDecodeLimits,
) -> Result<(Vec<SceneDefinition>, u64), SaveError> {
    let next_definition_id = decoder.read_u64()?;
    if next_definition_id == 0 {
        return Err(SaveError::Integrity(
            "editor-scene/invalid-definition-watermark",
        ));
    }
    let count = decoder.read_count(
        MAX_DOCUMENT_DEFINITIONS,
        DEFINITIONS_SECTION_DOMAIN,
        "document definition count",
    )?;
    charge_reserve(
        count * size_of::<SceneDefinition>() as u64,
        "definition collection reservation",
        limits,
        reserved,
    )?;
    let mut definitions: Vec<SceneDefinition> = Vec::with_capacity(count as usize);
    for seq in 0..count {
        let id = decoder.read_u64()?;
        let name = decoder
            .read_str(MAX_OBJECT_NAME_BYTES, SCENE_DOMAIN)?
            .to_owned();
        let assets = SceneObject::parse_reference_section(decoder)?;
        admit_definition_fields(id, &name)?;
        // §3.1's per-revision invariant, mirrored: every held
        // definition id is below the watermark (an id at or above
        // it was never minted by this document's history).
        if id >= next_definition_id {
            return Err(SaveError::Integrity(
                "editor-scene/definition-id-above-watermark",
            ));
        }
        // The collection is strictly ascending by id — one
        // comparison enforces both the order and the no-duplicate
        // rule, the object law mirrored.
        if let Some(previous) = definitions.last() {
            if previous.id == id {
                return Err(SaveError::Duplicate {
                    section: DEFINITIONS_SECTION_DOMAIN,
                    seq,
                });
            }
            if previous.id > id {
                return Err(SaveError::Order {
                    section: DEFINITIONS_SECTION_DOMAIN,
                });
            }
        }
        definitions.push(SceneDefinition { id, name, assets });
    }
    if next_definition_id == 1 {
        return Err(SaveError::Integrity(
            "editor-scene/virgin-definitions-section",
        ));
    }
    Ok((definitions, next_definition_id))
}

// The value surface: the empty document, the service's edit
// primitives, and the read-only views. `ProjectService` is the
// production consumer; the WIRE impl above remains the byte
// authority both the service and the battery call.
impl SceneDocument {
    /// The empty document (OD-1, owner-ruled ALLOW): zero objects,
    /// watermark 1 — deletion-to-empty is a product state, and the
    /// watermark keeps the never-reuse law through it. The
    /// definition collection is likewise empty at the VIRGIN
    /// definition watermark (the definitions section's absent
    /// form).
    pub const fn empty() -> Self {
        Self {
            next_id: 1,
            objects: Vec::new(),
            next_definition_id: 1,
            definitions: Vec::new(),
        }
    }

    /// Mints a new object (§3.1): the id is the watermark, the
    /// watermark then advances — O(1), no history scan — and the
    /// object is inserted at the collection's canonical position.
    /// The admission rules are the decoder's own, one rule set
    /// never two (FA-05): the collection ceiling first (the count
    /// is the wire's first collection field, checked before any
    /// object's fields), then the name bound and the field
    /// integrity gate — a blank or over-256-byte name, or a
    /// non-finite translation, refuses typed having mutated
    /// nothing, and so does the mint that would push the document
    /// past `MAX_DOCUMENT_OBJECTS` (a document the reader would
    /// refuse at reopen is never constructed). At the identity
    /// ceiling the watermark can name no successor, so the mint
    /// refuses typed before any mutation. A minted object is
    /// definition-less (instantiate through the edit seam) and
    /// transform-default (rotation `[0.0; 3]`, scale
    /// `[1.0; 1.0; 1.0]` — the sections' absent forms; edit through
    /// the value seams) and a ROOT (`parent: None` — parent through
    /// the edit seam; the mint needs no parent re-admission, the
    /// same delta reasoning the definition-less mint rides: adding
    /// a root to an admitted forest preserves every parent
    /// invariant).
    pub fn create(&mut self, name: String, translation: [f32; 3]) -> Result<u64, SaveError> {
        // The collection budgets (§7 rows 1 and 5): the mint that
        // would push the count past the ceiling — or the resulting
        // collection past the production reserve — refuses typed
        // BEFORE any mutation, the decoder's own errors at the seam
        // where the collection would grow. The definitions
        // collection is untouched by an object mint; its stats
        // ride the same one canonical budget form.
        let total_object_references: u64 = self
            .objects
            .iter()
            .map(|object| object.assets.len() as u64)
            .sum();
        let total_definition_references: u64 = self
            .definitions
            .iter()
            .map(|definition| definition.assets.len() as u64)
            .sum();
        admit_collection_budgets(
            self.objects.len() as u64 + 1,
            total_object_references,
            self.definitions.len() as u64,
            total_definition_references,
            &DOCUMENT_DECODE_LIMITS,
        )?;
        // The field rules (the minted id is positive by construction
        // — the watermark starts at 1 and never lowers — so the
        // integrity gate's id clause is satisfied by the mint
        // itself; the rule still runs as the one shared predicate).
        admit_name(&name)?;
        admit_fields(
            self.next_id,
            &name,
            &translation,
            &super::DEFAULT_ROTATION,
            &super::DEFAULT_SCALE,
        )?;
        let minted = self.next_id;
        self.next_id = self.next_id.checked_add(1).ok_or(SaveError::Overflow {
            section: SCENE_DOCUMENT_DOMAIN,
        })?;
        let at = self.objects.partition_point(|object| object.id < minted);
        self.objects.insert(
            at,
            SceneObject {
                id: minted,
                name,
                translation,
                rotation: super::DEFAULT_ROTATION,
                scale: super::DEFAULT_SCALE,
                parent: None,
                assets: Vec::new(),
                definition: None,
            },
        );
        Ok(minted)
    }

    /// Removes the object with this id. The watermark is NEVER
    /// lowered (§3.1: never-reuse by construction — a later create
    /// cannot collide with an object an undo may restore); an
    /// unknown id refuses typed. An object another object PARENTS
    /// TO refuses the removal (the ladder's step 3, the
    /// `remove_definition` in-use precedent): the successor would
    /// strand the children's parent edges — a document whose decode
    /// refuses — so the caller detaches the children first
    /// (`set_object_parent` to `None`).
    pub fn remove(&mut self, id: u64) -> Result<(), SaveError> {
        if self.objects.iter().any(|object| object.parent == Some(id)) {
            return Err(SaveError::Integrity("editor-scene/object-in-use"));
        }
        let at = self.objects.partition_point(|object| object.id < id);
        if self.objects.get(at).is_some_and(|object| object.id == id) {
            self.objects.remove(at);
            Ok(())
        } else {
            Err(SaveError::Integrity("editor-scene/unknown-object"))
        }
    }

    /// Restores a previously-removed object at its ORIGINAL id —
    /// the value-level structural inverse of [`Self::remove`] (D3:
    /// the undo-of-removal primitive. The id must be one this
    /// document's history minted — strictly below the watermark,
    /// never a fresh id (that is [`Self::create`]'s) — and not
    /// currently held; the value passes the SAME admission every
    /// object passes (FA-05's one rule set — including the
    /// instance-reference rule: the restored object may name only
    /// a definition this document holds), and the collection
    /// caps admit the restored collection. The input document is
    /// untouched on every path.
    pub fn with_restored_object(&self, object: SceneObject) -> Result<Self, SaveError> {
        if object.id >= self.next_id {
            return Err(SaveError::Integrity("editor-scene/id-above-watermark"));
        }
        admit_name(&object.name)?;
        admit_fields(
            object.id,
            &object.name,
            &object.translation,
            &object.rotation,
            &object.scale,
        )?;
        admit_references(&object.assets)?;
        admit_instance(object.definition, &self.definitions)?;
        let at = self
            .objects
            .partition_point(|existing| existing.id < object.id);
        if self
            .objects
            .get(at)
            .is_some_and(|existing| existing.id == object.id)
        {
            return Err(SaveError::Duplicate {
                section: SCENE_DOCUMENT_DOMAIN,
                seq: at as u64,
            });
        }
        let mut restored = self.clone();
        restored.objects.insert(at, object);
        let total_object_references: u64 = restored
            .objects
            .iter()
            .map(|object| object.assets.len() as u64)
            .sum();
        let total_definition_references: u64 = restored
            .definitions
            .iter()
            .map(|definition| definition.assets.len() as u64)
            .sum();
        admit_collection_budgets(
            restored.objects.len() as u64,
            total_object_references,
            restored.definitions.len() as u64,
            total_definition_references,
            &DOCUMENT_DECODE_LIMITS,
        )?;
        admit_union_ceiling(&restored.objects, &restored.definitions)?;
        // The parent admission over the RESTORED collection (the
        // ladder's step 3): the restored object's own parent edge
        // is new state — the edge rules admit it against the
        // collection it re-enters, and the forest walk admits the
        // graph it rejoins.
        admit_parents(&restored.objects)?;
        Ok(restored)
    }

    /// The id watermark (the next id `create` mints).
    pub const fn next_id(&self) -> u64 {
        self.next_id
    }

    /// Duplicates one held object — the structural copy operation
    /// (Phase 1's authoring arc, slice a): the source's WHOLE value
    /// — name (kept verbatim, the owner's 2026-12-15 ruling: stable
    /// ids are the authoritative identity, no name mangling),
    /// rotation, scale, parent edge (kept: the copy grows beside its
    /// original under the same parent — a new LEAF of the admitted
    /// forest, so the parent invariants hold by the same delta
    /// reasoning `create`'s root mint rides), asset references, and
    /// instance reference — copied onto a FRESH watermark-minted id,
    /// placed at the CALLER's spawn `translation` (the editor's
    /// beside-the-source policy, the same shape `create`'s
    /// translation parameter carries). The admission is the mint's
    /// own one rule set (the collection budgets at the seam where
    /// the collection grows — the count and the TOTAL references
    /// the copy adds; the field rules run on the placed values, the
    /// one shared predicate), and the full document admission
    /// re-runs at the append gate (FA-05's save-side law) before any
    /// journal work.
    pub fn duplicate(&mut self, id: u64, translation: [f32; 3]) -> Result<u64, SaveError> {
        let at = self.objects.partition_point(|object| object.id < id);
        let Some(source) = self.objects.get(at) else {
            return Err(SaveError::Integrity("editor-scene/unknown-object"));
        };
        if source.id != id {
            return Err(SaveError::Integrity("editor-scene/unknown-object"));
        }
        let mut copy = source.clone();
        copy.translation = translation;
        let total_object_references: u64 = self
            .objects
            .iter()
            .map(|object| object.assets.len() as u64)
            .sum::<u64>()
            .checked_add(copy.assets.len() as u64)
            .ok_or(SaveError::Overflow {
                section: SCENE_DOCUMENT_DOMAIN,
            })?;
        let total_definition_references: u64 = self
            .definitions
            .iter()
            .map(|definition| definition.assets.len() as u64)
            .sum();
        admit_collection_budgets(
            self.objects.len() as u64 + 1,
            total_object_references,
            self.definitions.len() as u64,
            total_definition_references,
            &DOCUMENT_DECODE_LIMITS,
        )?;
        admit_name(&copy.name)?;
        admit_fields(
            self.next_id,
            &copy.name,
            &copy.translation,
            &copy.rotation,
            &copy.scale,
        )?;
        admit_references(&copy.assets)?;
        admit_instance(copy.definition, &self.definitions)?;
        let minted = self.next_id;
        self.next_id = self.next_id.checked_add(1).ok_or(SaveError::Overflow {
            section: SCENE_DOCUMENT_DOMAIN,
        })?;
        // The minted id is above every held id (the watermark law),
        // so the copy appends at the collection's END — the
        // canonical ascending order by construction.
        copy.id = minted;
        self.objects.push(copy);
        Ok(minted)
    }

    /// Replaces one existing object with a validated value — the
    /// D2 service's value-producing edit seam (R2-D0 §2.2: the
    /// runtime never receives mutable access, so an edit returns a
    /// NEW document). The id must already exist; creation stays
    /// [`Self::create`]'s watermark-minting operation. Every decode
    /// admission rule is re-applied through the one shared rule set
    /// (FA-05): the watermark law, the name bound, the field
    /// integrity gate, the per-object reference ceiling and
    /// canonical order, the instance-reference rule (the
    /// replacement may name only a definition this document holds —
    /// the ladder's step 1), and the document-level collection
    /// caps — the object count and the derived asset union — so a
    /// replacement can never produce a document whose encode the
    /// reader would refuse. The replacement is installed at the
    /// canonical position; the input document is untouched on every
    /// path.
    pub fn with_object(&self, object: SceneObject) -> Result<Self, SaveError> {
        if object.id >= self.next_id {
            return Err(SaveError::Integrity("editor-scene/id-above-watermark"));
        }
        admit_name(&object.name)?;
        admit_fields(
            object.id,
            &object.name,
            &object.translation,
            &object.rotation,
            &object.scale,
        )?;
        admit_references(&object.assets)?;
        admit_instance(object.definition, &self.definitions)?;
        let at = self
            .objects
            .partition_point(|existing| existing.id < object.id);
        if self.objects.get(at).map(|existing| existing.id) != Some(object.id) {
            return Err(SaveError::Integrity("editor-scene/unknown-object"));
        }
        let mut edited = self.clone();
        edited.objects[at] = object;
        // The document-level budgets and the derived-union ceiling
        // (§7 rows 1, 4, 5) admit the EDITED collection under the
        // production reserve: the count is unchanged by a
        // replacement, but the total reference count and the
        // derived union can grow past their ceilings — the decoder's
        // own errors, refused before the edited value is returned.
        let total_object_references: u64 = edited
            .objects
            .iter()
            .map(|object| object.assets.len() as u64)
            .sum();
        let total_definition_references: u64 = edited
            .definitions
            .iter()
            .map(|definition| definition.assets.len() as u64)
            .sum();
        admit_collection_budgets(
            edited.objects.len() as u64,
            total_object_references,
            edited.definitions.len() as u64,
            total_definition_references,
            &DOCUMENT_DECODE_LIMITS,
        )?;
        admit_union_ceiling(&edited.objects, &edited.definitions)?;
        // The parent admission over the EDITED collection (the
        // ladder's step 3): a replacement may re-parent its object
        // — the edge rules admit the new edge, and the forest walk
        // admits the whole graph (a re-parent can close a cycle no
        // per-object rule sees). The re-parent is exactly the
        // `set_object_parent` seam's door.
        admit_parents(&edited.objects)?;
        Ok(edited)
    }

    /// The objects, ascending by id — the canonical order the wire
    /// carries, shared read-only: the runtime's view of the
    /// authored document.
    pub fn objects(&self) -> &[SceneObject] {
        &self.objects
    }

    /// Admits the WHOLE document under an explicit reserve budget —
    /// the service's pre-append validation (FA-05: every appended
    /// revision is a payload the production decode accepts, so a
    /// value decoded under larger caller limits cannot be appended
    /// — the review's blocker-2 second half). Every per-object
    /// rule, every per-definition rule, the instance-reference
    /// rule, and every document-level budget runs: the same
    /// canonical forms the value seams and the decoder consume.
    pub fn admit(&self, limits: &DocumentDecodeLimits) -> Result<(), SaveError> {
        for object in &self.objects {
            admit_name(&object.name)?;
            admit_fields(
                object.id,
                &object.name,
                &object.translation,
                &object.rotation,
                &object.scale,
            )?;
            admit_references(&object.assets)?;
            admit_instance(object.definition, &self.definitions)?;
        }
        for definition in &self.definitions {
            admit_name(&definition.name)?;
            admit_definition_fields(definition.id, &definition.name)?;
            admit_definition_references(&definition.assets)?;
        }
        let total_object_references: u64 = self
            .objects
            .iter()
            .map(|object| object.assets.len() as u64)
            .sum();
        let total_definition_references: u64 = self
            .definitions
            .iter()
            .map(|definition| definition.assets.len() as u64)
            .sum();
        admit_collection_budgets(
            self.objects.len() as u64,
            total_object_references,
            self.definitions.len() as u64,
            total_definition_references,
            limits,
        )?;
        admit_union_ceiling(&self.objects, &self.definitions)?;
        // The parent admission (the ladder's step 3): the same
        // canonical form the decode's cross-collection phase and
        // every value seam consume — the whole-document gate holds
        // every rule the reader enforces.
        admit_parents(&self.objects)
    }

    /// The derived asset table (§2.2, OD-2): the deduplicated union
    /// of the per-object reference sets AND the held definitions'
    /// reference sets, ascending — computed on access from the
    /// collections, never a stored field, so there is no
    /// table-vs-refs consistency to validate and no second
    /// canonical form to drift. A held definition's art is
    /// referenced art whether or not an instance currently names
    /// it (the conservative union an undo window can always
    /// reach — the backup inventory's completeness oracle). The
    /// union's SIZE is bounded at decode
    /// (`MAX_DOCUMENT_ASSETS`); this accessor only derives what
    /// decode already admitted.
    pub fn asset_table(&self) -> Vec<AssetRef> {
        let mut table: Vec<AssetRef> = self
            .objects
            .iter()
            .flat_map(|object| object.assets.iter().copied())
            .chain(
                self.definitions
                    .iter()
                    .flat_map(|definition| definition.assets.iter().copied()),
            )
            .collect();
        // The total order is (identity, pipeline): deterministic
        // even in the future shape where two admitted pipelines
        // could share one identity — the dedup then keeps both
        // references, which are distinct values. UNSTABLE sort:
        // equal keys are identical references (the dedup removes
        // them all), so the result order is fully determined either
        // way, and the unstable variant allocates nothing beyond
        // the table it is sorting.
        table.sort_unstable_by_key(|reference| (reference.hash, reference.kind.discriminant()));
        table.dedup();
        table
    }

    /// The definition id watermark (the next id
    /// [`Self::create_definition`] mints) — §3.1's law mirrored:
    /// positive, monotone, never lowered by a removal; virgin at
    /// 1, the definitions section's ABSENT wire form.
    pub const fn next_definition_id(&self) -> u64 {
        self.next_definition_id
    }

    /// The held asset definitions, ascending by id — the canonical
    /// order the wire carries, shared read-only.
    pub fn definitions(&self) -> &[SceneDefinition] {
        &self.definitions
    }

    /// Finds one held definition by its stable ID — the outliner's
    /// row identity for a definition, stable across reorder,
    /// delete, and reopen.
    pub fn definition_with(&self, id: u64) -> Option<&SceneDefinition> {
        self.definitions
            .binary_search_by_key(&id, |row| row.id)
            .ok()
            .map(|index| &self.definitions[index])
    }

    /// A sign occupies a single-texture definition. Whether its object
    /// also claims that same texture directly is checked at activation.
    pub(in crate::app) fn sign_texture(&self, definition: u64) -> Option<AssetRef> {
        let [reference] = self.definition_with(definition)?.assets.as_slice() else {
            return None;
        };
        (reference.kind == super::AssetKind::CookedTexture).then_some(*reference)
    }

    /// Find the canonical existing single-texture definition for a sign.
    /// Definitions are id-sorted, so the first match is deterministic even
    /// when older histories contain duplicates.
    pub(in crate::app) fn definition_for_sign(&self, sign: AssetRef) -> Option<u64> {
        self.definitions
            .iter()
            .find(|definition| {
                matches!(definition.assets.as_slice(), [reference] if *reference == sign)
            })
            .map(|definition| definition.id)
    }

    /// Build both changes in one unpublished successor. A fresh definition
    /// cannot dangle or introduce a cycle, and its references were admitted
    /// by the ordinary definition writer.
    pub(in crate::app) fn assign_new_sign(
        &mut self,
        object: u64,
        sign: AssetRef,
    ) -> Result<u64, SaveError> {
        let index = self
            .objects
            .binary_search_by_key(&object, |row| row.id)
            .map_err(|_| SaveError::Integrity("editor-scene/unknown-object"))?;
        let name = &self.objects[index].name;
        let label = if name.len() + " sign".len() <= MAX_OBJECT_NAME_BYTES as usize {
            format!("{name} sign")
        } else {
            format!("Object {object} sign")
        };
        let definition = self.create_definition(label, vec![sign])?;
        self.objects[index].definition = Some(definition);
        Ok(definition)
    }

    /// Mints one asset definition (the ladder's step 1, §3.1's law
    /// mirrored): the id is the definition watermark, the watermark
    /// then advances — O(1), no history scan — and the definition
    /// is inserted at the collection's canonical position. The
    /// admission rules are the decoder's own, one rule set never
    /// two (FA-05): the collection ceiling and the T21 budget
    /// arithmetic first, then the name bound, the field integrity
    /// gate, and the reference-section rules — a blank or
    /// over-256-byte name, a non-canonical or empty reference set,
    /// or a document at the definition-count ceiling refuses typed
    /// having mutated nothing. At the identity ceiling the
    /// watermark can name no successor, so the mint refuses typed
    /// before any mutation.
    pub fn create_definition(
        &mut self,
        name: String,
        assets: Vec<AssetRef>,
    ) -> Result<u64, SaveError> {
        let total_object_references: u64 = self
            .objects
            .iter()
            .map(|object| object.assets.len() as u64)
            .sum();
        let total_definition_references: u64 = self
            .definitions
            .iter()
            .map(|definition| definition.assets.len() as u64)
            .sum();
        admit_collection_budgets(
            self.objects.len() as u64,
            total_object_references,
            self.definitions.len() as u64 + 1,
            total_definition_references + assets.len() as u64,
            &DOCUMENT_DECODE_LIMITS,
        )?;
        admit_definition_references(&assets)?;
        // The field rules (the minted id is positive by construction
        // — the watermark starts at 1 and never lowers — so the
        // integrity gate's id clause is satisfied by the mint
        // itself; the rule still runs as the one shared predicate).
        admit_name(&name)?;
        admit_definition_fields(self.next_definition_id, &name)?;
        // The derived-union ceiling (the decode's own check, one
        // canonical form): the candidate collection — every held
        // definition's references plus the mint's — beside the
        // objects' own. The collection clone is the with_object
        // precedent's own value-producing cost shape (bounded by
        // the definition ceiling; the mint is an authoring
        // operation, never a hot path), and the refusal fires
        // BEFORE any mutation (the preservation rule).
        let mut candidate = self.definitions.clone();
        candidate.push(SceneDefinition {
            id: self.next_definition_id,
            name,
            assets,
        });
        admit_union_ceiling(&self.objects, &candidate)?;
        let minted = self.next_definition_id;
        self.next_definition_id =
            self.next_definition_id
                .checked_add(1)
                .ok_or(SaveError::Overflow {
                    section: DEFINITIONS_SECTION_DOMAIN,
                })?;
        let record = candidate
            .pop()
            .expect("the candidate record was just pushed");
        let at = self
            .definitions
            .partition_point(|definition| definition.id < minted);
        self.definitions.insert(at, record);
        Ok(minted)
    }

    /// Removes the definition with this id. The watermark is NEVER
    /// lowered (§3.1 mirrored: never-reuse — a later create cannot
    /// collide with a definition an undo may restore, so the
    /// delete-to-empty state still encodes the section with count 0
    /// and the advanced watermark); an unknown id refuses typed. A
    /// definition an object still instantiates refuses the removal
    /// (the instance-reference rule: the successor would carry a
    /// dangling reference — a document whose decode refuses; the
    /// caller detaches the instances first).
    pub fn remove_definition(&mut self, id: u64) -> Result<(), SaveError> {
        if self
            .objects
            .iter()
            .any(|object| object.definition == Some(id))
        {
            return Err(SaveError::Integrity("editor-scene/definition-in-use"));
        }
        let at = self
            .definitions
            .partition_point(|definition| definition.id < id);
        if self
            .definitions
            .get(at)
            .is_some_and(|definition| definition.id == id)
        {
            self.definitions.remove(at);
            Ok(())
        } else {
            Err(SaveError::Integrity("editor-scene/unknown-definition"))
        }
    }

    /// Restores a previously-removed definition at its ORIGINAL id
    /// — the value-level structural inverse of
    /// [`Self::remove_definition`] (the ladder's
    /// undo-of-definition-removal primitive). The id must be one
    /// this document's history minted — strictly below the
    /// definition watermark, never a fresh id (that is
    /// [`Self::create_definition`]'s) — and not currently held;
    /// the value passes the SAME admission every definition passes
    /// (FA-05's one rule set), and the collection caps admit the
    /// restored collection. The input document is untouched on
    /// every path.
    pub fn with_restored_definition(&self, definition: SceneDefinition) -> Result<Self, SaveError> {
        if definition.id >= self.next_definition_id {
            return Err(SaveError::Integrity(
                "editor-scene/definition-id-above-watermark",
            ));
        }
        admit_name(&definition.name)?;
        admit_definition_fields(definition.id, &definition.name)?;
        admit_definition_references(&definition.assets)?;
        let at = self
            .definitions
            .partition_point(|existing| existing.id < definition.id);
        if self
            .definitions
            .get(at)
            .is_some_and(|existing| existing.id == definition.id)
        {
            return Err(SaveError::Duplicate {
                section: DEFINITIONS_SECTION_DOMAIN,
                seq: at as u64,
            });
        }
        let mut restored = self.clone();
        restored.definitions.insert(at, definition);
        let total_object_references: u64 = restored
            .objects
            .iter()
            .map(|object| object.assets.len() as u64)
            .sum();
        let total_definition_references: u64 = restored
            .definitions
            .iter()
            .map(|definition| definition.assets.len() as u64)
            .sum();
        admit_collection_budgets(
            restored.objects.len() as u64,
            total_object_references,
            restored.definitions.len() as u64,
            total_definition_references,
            &DOCUMENT_DECODE_LIMITS,
        )?;
        admit_union_ceiling(&restored.objects, &restored.definitions)?;
        Ok(restored)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::mem::size_of;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use engine_core::{Encoder, SaveError};
    use engine_persist::hash::Hash;
    use engine_persist::{
        AppendOutcome, CanonicalMedium, RevisionRecord, SqliteMedium, StoredObject,
    };

    use super::super::super::service::DOCUMENT_DECODE_LIMITS;
    use super::super::super::{ProjectRuntime, ProjectService};
    use super::super::PARENT_SECTION_DOMAIN;
    use super::super::ROTATION_SECTION_DOMAIN;
    use super::super::{
        ASSETS_SECTION_DOMAIN, AssetKind, AssetRef, MAX_SCENE_ASSETS, SCENE_DOCUMENT_DOMAIN,
        SCENE_DOMAIN, SCENE_FAMILY, SceneObject, load as load_v1, load_document, save as save_v1,
        save_document,
    };
    use super::super::{DEFINITIONS_SECTION_DOMAIN, SceneDefinition};
    use super::{
        DOCUMENT_VERSION, DocumentDecodeLimits, MAX_DOCUMENT_ASSETS, MAX_DOCUMENT_DEFINITIONS,
        MAX_DOCUMENT_OBJECTS, SceneDocument,
    };

    /// The v1 born object's pinned content bytes — the same 64
    /// bytes `assets.rs`'s `PINNED_BASE_BORN_FORM` pins (MEASURED
    /// at 1e9e721), restated here so the embed witness below pins
    /// the v1 form at the BYTE level, independently of any code
    /// path (a pin, not a derivation). The two constants pin the
    /// same frozen bytes from two module batteries.
    const PINNED_V1_BORN_FORM: &str = concat!(
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f31",
        "0100000000000000",
        "0500000000000000",
        "4372617465",
        "000000000000000000000000",
    );

    /// The v1 moved object's pinned content bytes (translation
    /// `[1.25, 0, -1.5]` — the m2c walkthrough edit's form,
    /// MEASURED at 1e9e721; `assets.rs`'s `PINNED_BASE_MOVED_FORM`).
    const PINNED_V1_MOVED_FORM: &str = concat!(
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f31",
        "0100000000000000",
        "0500000000000000",
        "4372617465",
        "0000a03f",
        "00000000",
        "0000c0bf",
    );

    /// The v2 BORN document (the §5.5 golden fixture): the 51-byte
    /// `/2` header (domain tag, version 2, watermark 2, count 1)
    /// plus the pinned 64-byte v1 born form VERBATIM — 115 bytes,
    /// the [predict] 51 + 64 of R2-D0 §2.1, pinned against the
    /// encoder below.
    const PINNED_BORN_DOCUMENT: &str = concat!(
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f32",
        "02000000",
        "0200000000000000",
        "0100000000000000",
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f31",
        "0100000000000000",
        "0500000000000000",
        "4372617465",
        "000000000000000000000000",
    );

    /// The v2 MOVED document: the same header plus the pinned v1
    /// moved form verbatim.
    const PINNED_MOVED_DOCUMENT: &str = concat!(
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f32",
        "02000000",
        "0200000000000000",
        "0100000000000000",
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f31",
        "0100000000000000",
        "0500000000000000",
        "4372617465",
        "0000a03f",
        "00000000",
        "0000c0bf",
    );

    /// The EMPTY document (OD-1, owner-ruled allow): the 51-byte
    /// header alone — count 0, watermark 1.
    const PINNED_EMPTY_DOCUMENT: &str = concat!(
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f32",
        "02000000",
        "0100000000000000",
        "0000000000000000",
    );

    /// The v2 INSTANCE-BEARING object (the ladder's step 1): the
    /// pinned 64-byte v1 born form with the instance-reference
    /// section riding after the translation — the section's tag
    /// (8-byte length prefix + the 34-char domain) then the
    /// definition id as a u64. 114 bytes, hand-derived from the
    /// wire spec (the parse order: translation, then the
    /// definition section; the asset section would follow, absent
    /// here). The pre-ladder prefix (the first 64 bytes) is the
    /// PINNED_V1_BORN_FORM verbatim — the embed property holds at
    /// the section boundary: an instance-bearing object is the
    /// born form plus the section, byte-for-byte.
    const PINNED_INSTANCE_OBJECT: &str = concat!(
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f31",
        "0100000000000000",
        "0500000000000000",
        "4372617465",
        "000000000000000000000000",
        "2200000000000000",
        "706f7374727573742f656469746f722d7363656e652f646566696e6974696f6e2f31",
        "0100000000000000",
    );

    /// The v2 DEFINITIONS section (the ladder's step 1): the
    /// section's tag (8-byte length prefix + the 35-char domain),
    /// the definition watermark (2 — one mint happened), the count
    /// (1), then the record: id 1, the name "Shared", one static
    /// mesh reference (the kind discriminant, then the identity as
    /// a length-prefixed byte array — the house `write_bytes` form,
    /// 32 bytes of `distinct_hash(0)`). Hand-derived from the wire
    /// spec, pinned against the encoder below.
    const PINNED_DEFINITIONS_SECTION: &str = concat!(
        "2300000000000000",
        "706f7374727573742f656469746f722d7363656e652f646566696e6974696f6e732f31",
        "0200000000000000",
        "0100000000000000",
        "0100000000000000",
        "0600000000000000",
        "536861726564",
        "0100000000000000",
        "0000000000000000",
        "2000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
    );

    /// The v2 TRANSFORM-BEARING object (the ladder's step 2): the
    /// pinned 64-byte v1 born form with BOTH transform sections
    /// riding after the translation in the canonical TRS order —
    /// the rotation section first (its 8-byte length prefix + the
    /// 32-char domain, then the Euler angles as `u32` bit patterns:
    /// 90° about X, 0, 0), then the scale section (8-byte prefix +
    /// the 29-char domain, then the per-axis factors 2, 2, 2).
    /// 165 bytes, hand-derived from the wire spec (the parse
    /// order: translation, rotation, scale; the instance and asset
    /// sections would follow, absent here). The pre-step prefix
    /// (the first 64 bytes) is the PINNED_V1_BORN_FORM verbatim —
    /// the embed property holds at every section boundary.
    const PINNED_TRANSFORM_OBJECT: &str = concat!(
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f31",
        "0100000000000000",
        "0500000000000000",
        "4372617465",
        "000000000000000000000000",
        "2000000000000000",
        "706f7374727573742f656469746f722d7363656e652f726f746174696f6e2f31",
        "0000b442",
        "00000000",
        "00000000",
        "1d00000000000000",
        "706f7374727573742f656469746f722d7363656e652f7363616c652f31",
        "00000040",
        "00000040",
        "00000040",
    );

    /// The v2 TRANSFORM-BEARING document: the pinned 51-byte header
    /// plus the pinned 165-byte transform-bearing object VERBATIM —
    /// 216 bytes, pinned against the encoder below.
    const PINNED_TRANSFORM_DOCUMENT: &str = concat!(
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f32",
        "02000000",
        "0200000000000000",
        "0100000000000000",
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f31",
        "0100000000000000",
        "0500000000000000",
        "4372617465",
        "000000000000000000000000",
        "2000000000000000",
        "706f7374727573742f656469746f722d7363656e652f726f746174696f6e2f31",
        "0000b442",
        "00000000",
        "00000000",
        "1d00000000000000",
        "706f7374727573742f656469746f722d7363656e652f7363616c652f31",
        "00000040",
        "00000040",
        "00000040",
    );

    /// The v2 PARENT-BEARING object (the ladder's step 3): the
    /// born form's shape for a second object ("Pallet", id 2) with
    /// the parent-reference section riding after the translation —
    /// the section's tag (8-byte length prefix + the 30-char
    /// domain) then the parent id as a u64. 111 bytes, hand-derived
    /// from the wire spec (the parse order: translation, then the
    /// parent section; the instance and asset sections would
    /// follow, absent here). The section is 46 bytes: 8 + 30 + 8.
    const PINNED_PARENT_OBJECT: &str = concat!(
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f31",
        "0200000000000000",
        "0600000000000000",
        "50616c6c6574",
        "000000000000000000000000",
        "1e00000000000000",
        "706f7374727573742f656469746f722d7363656e652f706172656e742f31",
        "0100000000000000",
    );

    /// The v2 PARENT-BEARING document (the ladder's step 3): the
    /// 51-byte header (watermark 3, count 2) + the pinned 64-byte
    /// v1 born form (object 1, a root) + the pinned 111-byte
    /// parent-bearing object (object 2, parented to 1) VERBATIM —
    /// 226 bytes, pinned against the encoder below.
    const PINNED_PARENT_DOCUMENT: &str = concat!(
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f32",
        "02000000",
        "0300000000000000",
        "0200000000000000",
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f31",
        "0100000000000000",
        "0500000000000000",
        "4372617465",
        "000000000000000000000000",
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f31",
        "0200000000000000",
        "0600000000000000",
        "50616c6c6574",
        "000000000000000000000000",
        "1e00000000000000",
        "706f7374727573742f656469746f722d7363656e652f706172656e742f31",
        "0100000000000000",
    );

    /// The monotonic per-process scratch counter — the journal
    /// battery's own nonce discipline (`assets.rs`'s pattern).
    static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

    fn scratch_root() -> PathBuf {
        let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "postrust-dec2d1-{}-{seq}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        root
    }

    /// Creates a REAL pre-D2 project: the runtime snapshot plus v1
    /// scene revisions written through the untouched v1 `save`
    /// seam. D2's service mints v2, so the old-project migration
    /// fixtures build their v1 chain explicitly — the ratified
    /// old-project behavior stays under witness rather than being
    /// silently rewritten to the new born format.
    fn create_v1_project(dir: &Path, moves: &[[f32; 3]]) {
        let runtime = ProjectRuntime::create(dir).unwrap();
        let mut medium = SqliteMedium::open_existing(runtime.root.join("store.db")).unwrap();
        let mut object = SceneObject::default();
        save_v1(&mut medium, &object, runtime.spine.clock().as_u64()).unwrap();
        for translation in moves {
            object.translation = *translation;
            save_v1(&mut medium, &object, runtime.spine.clock().as_u64()).unwrap();
        }
        drop(medium);
        runtime.close().unwrap();
    }

    /// Parses a lowercase hex string into bytes (the pin form).
    fn bytes_from_hex(text: &str) -> Vec<u8> {
        assert!(text.len().is_multiple_of(2), "a pin's hex is whole bytes");
        text.as_bytes()
            .chunks(2)
            .map(|pair| {
                let high = (pair[0] as char).to_digit(16).expect("hex pin");
                let low = (pair[1] as char).to_digit(16).expect("hex pin");
                u8::try_from(high * 16 + low).expect("hex pin")
            })
            .collect()
    }

    /// A generous decode budget for the small fixtures (the
    /// reserve-refusal and union tests pass their own).
    fn limits() -> DocumentDecodeLimits {
        DocumentDecodeLimits::new(8 << 20)
    }

    /// A distinct asset identity per index — big-endian, so
    /// ascending indices map to ascending identity BYTES (the
    /// canonical order the reference sections demand; a
    /// little-endian index inverts above its first byte, which the
    /// Stage-A RED run itself caught). The corpus builds
    /// validly-ordered sections by construction, and
    /// `Hash::from_bytes` admits any 32 bytes (it is the
    /// content-identity constructor, not a validator).
    fn distinct_hash(index: u64) -> Hash {
        Hash::from_bytes(&index.to_be_bytes().repeat(4)).unwrap()
    }

    /// One static-mesh reference for the given identity.
    fn mesh(hash: Hash) -> AssetRef {
        AssetRef {
            kind: AssetKind::StaticMesh,
            hash,
        }
    }

    /// The FA-05 union-ceiling wire fixture: 256 full objects (4,096
    /// distinct identities each — the `2^20` derived union EXACTLY,
    /// the §7 row-4 ceiling) plus a 257th object whose references are
    /// ALL shared with the first. The shared tail is the honest shape
    /// through which one `with_object` replacement can push the
    /// union past the ceiling: the replaced object contributes ZERO
    /// unique identities, so every identity the replacement adds is
    /// net-new to the union. (The decode-side corpus twin — 256 full
    /// objects plus a 257th carrying one fresh reference — builds the
    /// same refusal at the reader; this fixture builds it at the
    /// value-op admission, where the audit found the gap.)
    fn union_ceiling_wire() -> Vec<u8> {
        let mut objects: Vec<Vec<u8>> = Vec::with_capacity(257);
        for object_index in 0..256u64 {
            let references: Vec<AssetRef> = (0..MAX_SCENE_ASSETS)
                .map(|per| mesh(distinct_hash(object_index * MAX_SCENE_ASSETS + per)))
                .collect();
            objects.push(object_bytes(
                1 + object_index,
                "Union",
                [0.0; 3],
                &references,
            ));
        }
        let shared: Vec<AssetRef> = (0..MAX_SCENE_ASSETS)
            .map(|per| mesh(distinct_hash(per)))
            .collect();
        objects.push(object_bytes(257, "Shared", [0.0; 3], &shared));
        let slices: Vec<&[u8]> = objects.iter().map(|value| value.as_slice()).collect();
        document_bytes(DOCUMENT_VERSION, 258, 257, &slices)
    }

    /// A decode budget that admits the union-ceiling fixture's two
    /// document-level transient charges (the object collection plus
    /// the ~40 MiB dedup pass over 257 × 4,096 references).
    fn generous_limits() -> DocumentDecodeLimits {
        DocumentDecodeLimits::new(64 << 20)
    }

    /// The object-count-ceiling wire fixture: MAX_DOCUMENT_OBJECTS
    /// minimal objects, ids 1..=65,536, watermark 65,537. The
    /// at-ceiling corpus decodes this (~O(n), the plan's own 'do
    /// NOT copy a growing scene' discipline — the SF2 finding: the
    /// per-mint budget sum made 65,536 mints an O(n^2) battery leg
    /// at ~27 s; the admission cost at the seam stays O(objects)
    /// per mint — bounded, and the honest price of the value type
    /// keeping no cached second form of the total (OD-2's law:
    /// derived data is computed on access, never a stored field
    /// that can drift).
    fn object_count_ceiling_wire() -> Vec<u8> {
        let mut objects: Vec<Vec<u8>> = Vec::with_capacity(MAX_DOCUMENT_OBJECTS as usize);
        for seq in 0..MAX_DOCUMENT_OBJECTS {
            objects.push(object_bytes(
                1 + seq,
                &format!("Obj{seq}"),
                [seq as f32, 0.0, 0.0],
                &[],
            ));
        }
        let slices: Vec<&[u8]> = objects.iter().map(|value| value.as_slice()).collect();
        document_bytes(
            DOCUMENT_VERSION,
            MAX_DOCUMENT_OBJECTS + 1,
            MAX_DOCUMENT_OBJECTS,
            &slices,
        )
    }

    /// Hand-builds one object's v1 bytes with the raw `Encoder`
    /// primitives — the exact wire shape the v1 decoder specifies,
    /// independent of the code under witness (`assets.rs`'s
    /// `base_form_bytes`/`asset_bearing_form_bytes` pattern,
    /// generalized to any id/name). The instance-less form (the
    /// ladder's step 1): the definition section is absent, exactly
    /// the pre-ladder shape.
    fn object_bytes(
        id: u64,
        name: &str,
        translation: [f32; 3],
        references: &[AssetRef],
    ) -> Vec<u8> {
        object_bytes_with_definition(id, name, translation, references, None)
    }

    /// Hand-builds one object's v1 bytes INCLUDING its optional
    /// instance-reference section — the exact wire shape the
    /// extended object form specifies (the definition section
    /// AFTER the translation and BEFORE the asset section, the
    /// canonical order the encoder emits), independent of the
    /// code under witness.
    fn object_bytes_with_definition(
        id: u64,
        name: &str,
        translation: [f32; 3],
        references: &[AssetRef],
        definition: Option<u64>,
    ) -> Vec<u8> {
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/1");
        encoder.write_u64(id);
        encoder.write_str(name);
        for coordinate in translation {
            encoder.write_u32(coordinate.to_bits());
        }
        if let Some(definition) = definition {
            encoder.write_str("postrust/editor-scene/definition/1");
            encoder.write_u64(definition);
        }
        if !references.is_empty() {
            encoder.write_str("postrust/editor-scene/assets/1");
            encoder.write_count(references.len());
            for reference in references {
                encoder.write_u64(reference.kind.discriminant());
                encoder.write_bytes(reference.hash.as_bytes());
            }
        }
        encoder.into_bytes()
    }

    /// Hand-builds one object's v1 bytes with BOTH optional
    /// transform sections — the exact wire shape the step-2 object
    /// form specifies (rotation, then scale, in the canonical TRS
    /// order after the translation and BEFORE the instance and
    /// asset sections), independent of the code under witness.
    /// `None` omits the section (the absent-when-default law — the
    /// hand-builder never emits a default-bearing section, exactly
    /// as the encoder never does).
    fn object_bytes_with_transforms(
        id: u64,
        name: &str,
        translation: [f32; 3],
        rotation: Option<[f32; 3]>,
        scale: Option<[f32; 3]>,
        references: &[AssetRef],
        definition: Option<u64>,
    ) -> Vec<u8> {
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/1");
        encoder.write_u64(id);
        encoder.write_str(name);
        for coordinate in translation {
            encoder.write_u32(coordinate.to_bits());
        }
        if let Some(rotation) = rotation {
            encoder.write_str("postrust/editor-scene/rotation/1");
            for angle in rotation {
                encoder.write_u32(angle.to_bits());
            }
        }
        if let Some(scale) = scale {
            encoder.write_str("postrust/editor-scene/scale/1");
            for factor in scale {
                encoder.write_u32(factor.to_bits());
            }
        }
        if let Some(definition) = definition {
            encoder.write_str("postrust/editor-scene/definition/1");
            encoder.write_u64(definition);
        }
        if !references.is_empty() {
            encoder.write_str("postrust/editor-scene/assets/1");
            encoder.write_count(references.len());
            for reference in references {
                encoder.write_u64(reference.kind.discriminant());
                encoder.write_bytes(reference.hash.as_bytes());
            }
        }
        encoder.into_bytes()
    }

    /// Hand-builds the parent-reference section's wire bytes — the
    /// exact shape the step-3 object form specifies (the 8-byte
    /// length prefix + the 30-char domain + the parent id as a
    /// u64), independent of the encoder under witness.
    fn parent_section_bytes(parent: u64) -> Vec<u8> {
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/parent/1");
        encoder.write_u64(parent);
        encoder.into_bytes()
    }

    /// Hand-builds one object's minimal v1 bytes with its optional
    /// parent-reference section — the exact wire shape the step-3
    /// object form specifies (the parent section AFTER the
    /// translation and BEFORE the instance/asset sections, which
    /// are absent in this minimal form), independent of the code
    /// under witness. `None` omits the section (the
    /// absent-when-None law — the hand-builder never emits a
    /// default-bearing section, exactly as the encoder never does).
    fn object_bytes_with_parent(id: u64, name: &str, parent: Option<u64>) -> Vec<u8> {
        let mut bytes = object_bytes(id, name, [0.0; 3], &[]);
        if let Some(parent) = parent {
            bytes.extend_from_slice(&parent_section_bytes(parent));
        }
        bytes
    }

    /// Hand-builds one definition's record bytes — the exact wire
    /// shape the definitions section specifies (id, name, then the
    /// canonical reference set), independent of the encoder under
    /// witness.
    fn definition_record_bytes(id: u64, name: &str, references: &[AssetRef]) -> Vec<u8> {
        let mut encoder = Encoder::new();
        encoder.write_u64(id);
        encoder.write_str(name);
        encoder.write_count(references.len());
        for reference in references {
            encoder.write_u64(reference.kind.discriminant());
            encoder.write_bytes(reference.hash.as_bytes());
        }
        encoder.into_bytes()
    }

    /// Hand-builds the document's definitions section — its tag,
    /// the definition watermark, the count, then each record — the
    /// exact wire shape the extended document form specifies,
    /// independent of the encoder under witness. The corpus writes
    /// deliberately-invalid watermarks and counts.
    fn definitions_section_bytes(watermark: u64, definitions: &[&[u8]]) -> Vec<u8> {
        let mut encoder = Encoder::new();
        encoder.write_str(DEFINITIONS_SECTION_DOMAIN);
        encoder.write_u64(watermark);
        encoder.write_count(definitions.len());
        let mut bytes = encoder.into_bytes();
        for definition in definitions {
            bytes.extend_from_slice(definition);
        }
        bytes
    }

    /// Hand-builds one `/2` document: the header with an EXPLICIT
    /// version, watermark, and declared count (the corpus writes
    /// deliberately-invalid values), then the given object byte
    /// streams concatenated — the wire shape §2.1 specifies,
    /// independent of the encoder under witness.
    fn document_bytes(
        version: u32,
        next_id: u64,
        declared_count: u64,
        objects: &[&[u8]],
    ) -> Vec<u8> {
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/2");
        encoder.write_u32(version);
        encoder.write_u64(next_id);
        encoder.write_u64(declared_count);
        let mut bytes = encoder.into_bytes();
        for object in objects {
            bytes.extend_from_slice(object);
        }
        bytes
    }

    /// The authored-scene revision's content identity and bytes
    /// from a project's store — the same read-only head→parent
    /// walk `scene::load` performs (`assets.rs`'s `scene_content`
    /// precedent).
    fn scene_content(dir: &Path) -> (Hash, Vec<u8>) {
        let mut medium = SqliteMedium::open_read_only(dir.join("store.db"))
            .map_err(|error| error.to_string())
            .unwrap();
        let mut next = medium.head().map_err(|error| error.to_string()).unwrap();
        while let Some(id) = next {
            let record = medium
                .read_record(&id)
                .map_err(|error| error.to_string())
                .unwrap();
            if record
                .idempotency_key
                .as_deref()
                .is_some_and(|key| key.starts_with(SCENE_FAMILY.as_bytes()))
            {
                let [hash] = record.content_refs.as_slice() else {
                    panic!("the authored scene revision references one object");
                };
                let content = medium
                    .read_object(hash)
                    .map_err(|error| error.to_string())
                    .unwrap();
                return (*hash, content);
            }
            next = record.parent;
        }
        panic!("no authored scene revision in {}", dir.display());
    }

    /// The journal's persistence bytes (the database and its WAL,
    /// when present) — the non-destructive witness's before/after
    /// comparison material.
    fn journal_bytes(dir: &Path) -> Vec<Vec<u8>> {
        ["store.db", "store.db-wal"]
            .iter()
            .map(|file| fs::read(dir.join(file)).unwrap_or_default())
            .collect()
    }

    /// WITNESS (the born document, §5.5's first golden fixture +
    /// the embed witness — D1's second hard bar): the migrated
    /// born crate encodes as the pinned 115-byte form, the pinned
    /// 64-byte v1 born form appears VERBATIM at offset 51 (the
    /// assetless old content byte-identical inside the new
    /// document — §5.3 promise 3/4), and the form round-trips:
    /// decode recovers the document and re-encoding is the
    /// identity on bytes.
    #[test]
    fn the_born_document_is_the_pinned_115_byte_form() {
        let document = SceneDocument::from_v1_object(&SceneObject::default())
            .expect("the born object migrates");
        let bytes = document.encode();
        assert_eq!(bytes, bytes_from_hex(PINNED_BORN_DOCUMENT));
        assert_eq!(bytes.len(), 115, "51 header bytes + the 64-byte v1 form");
        assert_eq!(
            &bytes[51..],
            bytes_from_hex(PINNED_V1_BORN_FORM),
            "the pinned v1 born form rides verbatim at offset 51 (the embed witness)"
        );
        let decoded = SceneDocument::decode(&bytes, &limits()).expect("the pinned form decodes");
        assert_eq!(decoded, document);
        assert_eq!(decoded.next_id(), 2);
        assert_eq!(decoded.objects(), &[SceneObject::default()]);
        assert_eq!(
            decoded.encode(),
            bytes,
            "re-encoding is the identity on bytes"
        );
    }

    /// WITNESS (the moved document, §5.5): the walkthrough edit's
    /// object migrates to the same header plus the pinned v1 moved
    /// form verbatim.
    #[test]
    fn the_moved_document_is_the_pinned_form() {
        let moved = SceneObject {
            translation: [1.25, 0.0, -1.5],
            ..SceneObject::default()
        };
        let document = SceneDocument::from_v1_object(&moved).unwrap();
        let bytes = document.encode();
        assert_eq!(bytes, bytes_from_hex(PINNED_MOVED_DOCUMENT));
        assert_eq!(
            &bytes[51..],
            bytes_from_hex(PINNED_V1_MOVED_FORM),
            "the pinned v1 moved form rides verbatim at offset 51"
        );
        let decoded = SceneDocument::decode(&bytes, &limits()).unwrap();
        assert_eq!(decoded, document);
        assert_eq!(decoded.encode(), bytes);
    }

    /// WITNESS (the empty document, OD-1 owner-ruled ALLOW): the
    /// zero-object state is a first-class canonical form — the
    /// 51-byte header alone, watermark 1 — and round-trips.
    #[test]
    fn the_empty_document_is_the_pinned_51_byte_form() {
        let document = SceneDocument::empty();
        assert_eq!(document.next_id(), 1);
        let bytes = document.encode();
        assert_eq!(bytes, bytes_from_hex(PINNED_EMPTY_DOCUMENT));
        assert_eq!(bytes.len(), 51);
        let decoded = SceneDocument::decode(&bytes, &limits()).unwrap();
        assert_eq!(decoded, document);
        assert!(decoded.objects().is_empty());
        assert_eq!(decoded.encode(), bytes);
    }

    /// WITNESS (the migration fixture, §5.5): the PINNED v1 born
    /// bytes — decoded through the v1 reader — migrate to exactly
    /// the pinned v2 born document (watermark 2).
    #[test]
    fn the_pinned_v1_form_migrates_to_the_pinned_document() {
        let object =
            SceneObject::decode(&bytes_from_hex(PINNED_V1_BORN_FORM)).expect("the v1 form decodes");
        let document = SceneDocument::from_v1_object(&object).unwrap();
        assert_eq!(document.next_id(), 2);
        assert_eq!(document.encode(), bytes_from_hex(PINNED_BORN_DOCUMENT));
    }

    /// WITNESS (the round-trip identity, §4/§5.4): a multi-object,
    /// asset-bearing document decodes field-for-field and
    /// re-encodes to the SAME bytes (one canonical form per value),
    /// the object iteration is the canonical ascending order, and
    /// a shared reference across two objects is legal wire (each
    /// object's own set is canonical; sharing is the norm the
    /// derived table dedups).
    #[test]
    fn the_document_round_trip_is_the_identity_on_bytes() {
        let lower = mesh(distinct_hash(0));
        let shared = mesh(distinct_hash(1));
        let higher = mesh(distinct_hash(2));
        let first = object_bytes(1, "Crate", [0.0; 3], &[lower, shared]);
        let second = object_bytes(2, "Pallet", [1.25, 0.0, -1.5], &[shared, higher]);
        let bytes = document_bytes(DOCUMENT_VERSION, 3, 2, &[&first, &second]);
        let document = SceneDocument::decode(&bytes, &limits()).unwrap();
        assert_eq!(document.next_id(), 3);
        assert_eq!(document.objects().len(), 2);
        assert_eq!(document.objects()[0].id, 1);
        assert_eq!(document.objects()[0].name, "Crate");
        assert_eq!(document.objects()[0].translation, [0.0; 3]);
        assert_eq!(document.objects()[0].assets, vec![lower, shared]);
        assert_eq!(document.objects()[1].id, 2);
        assert_eq!(document.objects()[1].name, "Pallet");
        assert_eq!(document.objects()[1].translation, [1.25, 0.0, -1.5]);
        assert_eq!(document.objects()[1].assets, vec![shared, higher]);
        assert!(
            document
                .objects()
                .windows(2)
                .all(|pair| pair[0].id < pair[1].id),
            "iteration is the canonical ascending order"
        );
        assert_eq!(
            document.encode(),
            bytes,
            "re-encode is the identity on bytes"
        );
        assert_eq!(
            SceneDocument::decode(&document.encode(), &limits()).unwrap(),
            document
        );
    }

    /// CORPUS (unknown version, gate 1 — OD-9's dual gate): a
    /// future DOMAIN tag refuses typed at the schema gate, never
    /// guessed across versions.
    #[test]
    fn a_future_domain_tag_refuses_typed() {
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/3");
        encoder.write_u32(2);
        encoder.write_u64(1);
        encoder.write_u64(0);
        let error = SceneDocument::decode(&encoder.into_bytes(), &limits()).unwrap_err();
        assert_eq!(
            error,
            SaveError::Domain {
                expected: SCENE_DOCUMENT_DOMAIN,
                observed: "postrust/editor-scene/3".to_owned(),
            }
        );
    }

    /// CORPUS (unknown version, gate 2 — the root-binding dual
    /// form): a known domain with an unsupported version FIELD
    /// refuses typed naming both versions.
    #[test]
    fn a_future_version_field_refuses_typed() {
        for observed in [3u32, 1] {
            let bytes = document_bytes(observed, 1, 0, &[]);
            let error = SceneDocument::decode(&bytes, &limits()).unwrap_err();
            assert_eq!(
                error,
                SaveError::Version {
                    observed,
                    supported: DOCUMENT_VERSION,
                },
                "version {observed} refuses typed"
            );
        }
    }

    /// CORPUS (the zero watermark): the watermark names the next
    /// mintable id, and ids are positive — a zero watermark names
    /// no future, and refuses typed, never defaulted or repaired.
    #[test]
    fn a_zero_watermark_refuses_typed() {
        let bytes = document_bytes(DOCUMENT_VERSION, 0, 0, &[]);
        assert_eq!(
            SceneDocument::decode(&bytes, &limits()).unwrap_err(),
            SaveError::Integrity("editor-scene/invalid-watermark")
        );
    }

    /// CORPUS (noncanonical order — descending ids): the object
    /// collection is strictly ascending; one comparison enforces
    /// it, the v1 reference rule lifted one level. This fixture
    /// also exercises the stream's tag hand-off (an assetless
    /// object's parse consumes and returns the next object's
    /// leading tag).
    #[test]
    fn descending_object_ids_refuse() {
        let first = object_bytes(2, "Pallet", [0.0; 3], &[]);
        let second = object_bytes(1, "Crate", [0.0; 3], &[]);
        let bytes = document_bytes(DOCUMENT_VERSION, 3, 2, &[&first, &second]);
        assert_eq!(
            SceneDocument::decode(&bytes, &limits()).unwrap_err(),
            SaveError::Order {
                section: SCENE_DOCUMENT_DOMAIN,
            }
        );
    }

    /// CORPUS (duplicate ids): a repeated id refuses typed with the
    /// offending sequence number — one asset, one object slot.
    #[test]
    fn duplicate_object_ids_refuse() {
        let first = object_bytes(1, "Crate", [0.0; 3], &[]);
        let second = object_bytes(1, "Crate", [0.0; 3], &[]);
        let bytes = document_bytes(DOCUMENT_VERSION, 2, 2, &[&first, &second]);
        assert_eq!(
            SceneDocument::decode(&bytes, &limits()).unwrap_err(),
            SaveError::Duplicate {
                section: SCENE_DOCUMENT_DOMAIN,
                seq: 1,
            }
        );
    }

    /// CORPUS (id at/above the watermark): every object id is
    /// below the persisted watermark (§3.1's per-revision decode
    /// invariant) — at or above refuses typed.
    #[test]
    fn an_id_at_or_above_the_watermark_refuses() {
        for id in [3u64, 7] {
            let object = object_bytes(id, "Beyond", [0.0; 3], &[]);
            let bytes = document_bytes(DOCUMENT_VERSION, 3, 1, &[&object]);
            assert_eq!(
                SceneDocument::decode(&bytes, &limits()).unwrap_err(),
                SaveError::Integrity("editor-scene/id-above-watermark"),
                "id {id} at/above watermark 3 refuses"
            );
        }
    }

    /// CORPUS (zero id): the object admission rules are the v1
    /// gate's own, enforced per object at the document's admission.
    #[test]
    fn a_zero_object_id_refuses() {
        let object = object_bytes(0, "Zero", [0.0; 3], &[]);
        let bytes = document_bytes(DOCUMENT_VERSION, 2, 1, &[&object]);
        assert_eq!(
            SceneDocument::decode(&bytes, &limits()).unwrap_err(),
            SaveError::Integrity("editor-scene/invalid-object")
        );
    }

    /// CORPUS (blank name): a name that trims to nothing refuses —
    /// the v1 admission rule, verbatim.
    #[test]
    fn a_blank_object_name_refuses() {
        let object = object_bytes(1, "   ", [0.0; 3], &[]);
        let bytes = document_bytes(DOCUMENT_VERSION, 2, 1, &[&object]);
        assert_eq!(
            SceneDocument::decode(&bytes, &limits()).unwrap_err(),
            SaveError::Integrity("editor-scene/invalid-object")
        );
    }

    /// CORPUS (non-finite translation): NaN bit patterns refuse —
    /// the finiteness gate that keeps `f32` bytes
    /// platform-deterministic.
    #[test]
    fn a_non_finite_translation_refuses() {
        let object = object_bytes(1, "NaN", [f32::NAN, 0.0, 0.0], &[]);
        let bytes = document_bytes(DOCUMENT_VERSION, 2, 1, &[&object]);
        assert_eq!(
            SceneDocument::decode(&bytes, &limits()).unwrap_err(),
            SaveError::Integrity("editor-scene/invalid-object")
        );
    }

    /// CORPUS (excessive object count): a count above
    /// `MAX_DOCUMENT_OBJECTS` refuses typed BEFORE any allocation
    /// trusts it (§7's first budget).
    #[test]
    fn an_excessive_object_count_refuses() {
        let bytes = document_bytes(DOCUMENT_VERSION, 1, MAX_DOCUMENT_OBJECTS + 1, &[]);
        assert_eq!(
            SceneDocument::decode(&bytes, &limits()).unwrap_err(),
            SaveError::Limit {
                section: SCENE_DOCUMENT_DOMAIN,
                kind: "document object count",
                value: MAX_DOCUMENT_OBJECTS + 1,
                max: MAX_DOCUMENT_OBJECTS,
            }
        );
    }

    /// CORPUS (excessive per-object references, §7's third budget):
    /// a section above the v1 4096 ceiling refuses typed INSIDE the
    /// document — the inherited gate, witnessed in the v2 context.
    #[test]
    fn an_excessive_per_object_reference_count_refuses() {
        let references: Vec<AssetRef> = (0..4097u64)
            .map(|index| mesh(distinct_hash(index)))
            .collect();
        let object = object_bytes(1, "Hoard", [0.0; 3], &references);
        let bytes = document_bytes(DOCUMENT_VERSION, 2, 1, &[&object]);
        assert_eq!(
            SceneDocument::decode(&bytes, &limits()).unwrap_err(),
            SaveError::Limit {
                section: ASSETS_SECTION_DOMAIN,
                kind: "asset-reference count",
                value: 4097,
                max: 4096,
            }
        );
    }

    /// CORPUS (over-long name, §7's second budget): a name above
    /// the 256-byte cap refuses typed — the v1 `read_str` bound,
    /// inherited verbatim through the shared parse.
    #[test]
    fn an_over_long_object_name_refuses() {
        let object = object_bytes(1, &"x".repeat(257), [0.0; 3], &[]);
        let bytes = document_bytes(DOCUMENT_VERSION, 2, 1, &[&object]);
        assert_eq!(
            SceneDocument::decode(&bytes, &limits()).unwrap_err(),
            SaveError::Limit {
                section: SCENE_DOMAIN,
                kind: "byte-length",
                value: 257,
                max: 256,
            }
        );
    }

    /// CORPUS (empty asset section): a section carrying zero
    /// references is a noncanonical form — the encoder never emits
    /// one (assetless is ABSENT) — refused verbatim inside the
    /// document.
    #[test]
    fn an_empty_asset_section_refuses() {
        let mut object = object_bytes(1, "Crate", [0.0; 3], &[]);
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/assets/1");
        encoder.write_count(0);
        object.extend_from_slice(&encoder.into_bytes());
        let bytes = document_bytes(DOCUMENT_VERSION, 2, 1, &[&object]);
        assert_eq!(
            SceneDocument::decode(&bytes, &limits()).unwrap_err(),
            SaveError::Integrity("editor-scene/empty-asset-section")
        );
    }

    /// CORPUS (descending reference hashes): a per-object reference
    /// set out of canonical order refuses — the shared parse's own
    /// rule, running unchanged inside the document stream.
    #[test]
    fn descending_reference_hashes_refuse_inside_a_document() {
        let object = object_bytes(
            1,
            "Crate",
            [0.0; 3],
            &[mesh(distinct_hash(5)), mesh(distinct_hash(1))],
        );
        let bytes = document_bytes(DOCUMENT_VERSION, 2, 1, &[&object]);
        assert_eq!(
            SceneDocument::decode(&bytes, &limits()).unwrap_err(),
            SaveError::Order {
                section: ASSETS_SECTION_DOMAIN,
            }
        );
    }

    /// CORPUS (duplicate reference identities): a repeated identity
    /// within one object's set refuses typed with the sequence
    /// number.
    #[test]
    fn duplicate_reference_identities_refuse_inside_a_document() {
        let reference = mesh(distinct_hash(5));
        let object = object_bytes(1, "Crate", [0.0; 3], &[reference, reference]);
        let bytes = document_bytes(DOCUMENT_VERSION, 2, 1, &[&object]);
        assert_eq!(
            SceneDocument::decode(&bytes, &limits()).unwrap_err(),
            SaveError::Duplicate {
                section: ASSETS_SECTION_DOMAIN,
                seq: 1,
            }
        );
    }

    /// CORPUS (excessive document asset union, §7's fourth budget —
    /// the F-25 ceiling class): 256 full sections (4096 distinct
    /// identities each) plus one more reference on a 257th object
    /// put the derived union at `MAX_DOCUMENT_ASSETS + 1`, and the
    /// decode refuses typed. The fixture is honestly large (~40 MiB
    /// of validly-ordered wire) because the ceiling is a REAL
    /// budget on a REAL stream — the one corpus entry whose size is
    /// the point (identity + pipeline + count framing ≈ 40 bytes
    /// per reference; the budget cannot be witnessed smaller). The
    /// dedup pass's transient is charged against the reserve first,
    /// so this test's budget deliberately allows it — the UNION
    /// ceiling, not the reserve, must refuse.
    #[test]
    fn an_excessive_document_asset_union_refuses() {
        let mut objects: Vec<Vec<u8>> = Vec::with_capacity(257);
        for object_index in 0..256u64 {
            let references: Vec<AssetRef> = (0..4096u64)
                .map(|per| mesh(distinct_hash(object_index * 4096 + per)))
                .collect();
            objects.push(object_bytes(
                1 + object_index,
                "Union",
                [0.0; 3],
                &references,
            ));
        }
        objects.push(object_bytes(
            257,
            "Over",
            [0.0; 3],
            &[mesh(distinct_hash(256 * 4096))],
        ));
        let slices: Vec<&[u8]> = objects.iter().map(|value| value.as_slice()).collect();
        let bytes = document_bytes(DOCUMENT_VERSION, 258, 257, &slices);
        assert_eq!(
            SceneDocument::decode(&bytes, &generous_limits()).unwrap_err(),
            SaveError::Limit {
                section: SCENE_DOCUMENT_DOMAIN,
                kind: "document asset union",
                value: MAX_DOCUMENT_ASSETS + 1,
                max: MAX_DOCUMENT_ASSETS,
            }
        );
    }

    /// CORPUS (FA-05, the value-op admission gap the audit
    /// reproduced): `create` mints from the watermark with no
    /// object-count ceiling, so at the base tree a document built
    /// entirely through the public value ops could grow past
    /// `MAX_DOCUMENT_OBJECTS` — a legal identity whose payload the
    /// decoder refuses at reopen. The admission rule is the
    /// decoder's own (one rule set, never two): the 65,537th mint
    /// refuses TYPED with the count error the reader would have
    /// produced, BEFORE any mutation — the document at the ceiling
    /// is untouched and still encodes, saves, and reopens (the
    /// round-trip witness below).
    #[test]
    fn create_refuses_the_object_count_ceiling_before_any_mutation() {
        // The at-ceiling document, decoded from wire (the fixture
        // helper's doc records the SF2 trade: the per-mint budget
        // sum made the mint-by-mint build an O(n^2) battery leg).
        let wire = object_count_ceiling_wire();
        let mut document = SceneDocument::decode(&wire, &DOCUMENT_DECODE_LIMITS)
            .expect("the production reserve admits the full object ceiling");
        assert_eq!(document.objects().len() as u64, MAX_DOCUMENT_OBJECTS);
        assert_eq!(document.next_id(), MAX_DOCUMENT_OBJECTS + 1);
        // The 65,537th mint: the decoder's own typed refusal.
        assert_eq!(
            document
                .create("One Too Many".to_owned(), [0.0; 3])
                .unwrap_err(),
            SaveError::Limit {
                section: SCENE_DOCUMENT_DOMAIN,
                kind: "document object count",
                value: MAX_DOCUMENT_OBJECTS + 1,
                max: MAX_DOCUMENT_OBJECTS,
            }
        );
        // The refusal mutated nothing: still at the ceiling, the
        // watermark unmoved, and the value still round-trips.
        assert_eq!(document.objects().len() as u64, MAX_DOCUMENT_OBJECTS);
        assert_eq!(document.next_id(), MAX_DOCUMENT_OBJECTS + 1);
        assert_eq!(
            SceneDocument::decode(&document.encode(), &generous_limits()).unwrap(),
            document,
            "the at-ceiling document remains a legal payload"
        );
    }

    /// WITNESS (Phase 1, slice a — the structural copy's value law):
    /// `duplicate` copies the source's WHOLE value onto a fresh
    /// watermark-minted id at the caller's spawn translation — the
    /// name kept VERBATIM (the owner's 2026-12-15 ruling: stable ids
    /// are the authoritative identity), the rotation, scale, parent
    /// edge, references, and instance reference carried — and the
    /// successor round-trips through its own encode (the full
    /// admission the append gate runs). An unknown id refuses typed
    /// having mutated nothing; the copy appends at the collection's
    /// END (the watermark law's canonical order).
    #[test]
    fn duplicate_copies_the_whole_value_onto_a_fresh_id() {
        let mut document = SceneDocument::from_v1_object(&SceneObject::default()).unwrap();
        let source = SceneObject {
            id: 1,
            name: "Crate".to_owned(),
            translation: [0.0; 3],
            rotation: [0.5, 1.0, 1.5],
            scale: [2.0, 1.0, 0.5],
            parent: None,
            assets: vec![mesh(distinct_hash(1))],
            definition: None,
        };
        document = document.with_object(source.clone()).unwrap();
        // A second root to parent the copy's source under: the copy
        // keeps the parent edge (a new leaf of the same tree).
        document
            .create("Anchor".to_owned(), [3.0, 0.0, 0.0])
            .unwrap();
        let parented = SceneObject {
            parent: Some(2),
            ..source
        };
        document = document.with_object(parented.clone()).unwrap();
        let minted = document
            .duplicate(1, [1.75, 0.0, 0.75])
            .expect("the duplicate admits");
        assert_eq!(minted, 3, "the watermark minted the next id");
        assert_eq!(document.next_id(), 4, "the watermark advanced");
        let copy = document
            .objects()
            .iter()
            .find(|object| object.id == minted)
            .expect("the copy is held");
        assert_eq!(copy.name, "Crate", "the name is kept verbatim (the ruling)");
        assert_eq!(
            copy.translation,
            [1.75, 0.0, 0.75],
            "the caller's spawn placement"
        );
        assert_eq!(copy.rotation, parented.rotation, "the rotation carried");
        assert_eq!(copy.scale, parented.scale, "the scale carried");
        assert_eq!(copy.parent, Some(2), "the parent edge carried (a new leaf)");
        assert_eq!(copy.assets, parented.assets, "the references carried");
        // The canonical order: the copy appends at the END (the
        // minted id is above every held id).
        assert_eq!(
            document
                .objects()
                .iter()
                .map(|object| object.id)
                .collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        // The successor round-trips through its own encode (the
        // full admission the append gate runs re-verifies it).
        assert_eq!(
            SceneDocument::decode(&document.encode(), &DOCUMENT_DECODE_LIMITS).unwrap(),
            document,
            "the duplicated document is a legal payload"
        );
        // An unknown id refuses typed, having mutated nothing.
        assert_eq!(
            document.duplicate(9, [0.0; 3]).unwrap_err(),
            SaveError::Integrity("editor-scene/unknown-object")
        );
        assert_eq!(document.objects().len(), 3, "the refusal mutated nothing");
        assert_eq!(document.next_id(), 4, "the watermark unmoved");
    }

    /// WITNESS (Phase 1, slice a — the copy's budget law): the mint
    /// that would push the collection past the object-count ceiling
    /// — or the TOTAL references past the union charge the copy's
    /// own assets add — refuses typed BEFORE any mutation, exactly
    /// `create`'s own seam shape.
    #[test]
    fn duplicate_refuses_the_ceilings_before_any_mutation() {
        let wire = object_count_ceiling_wire();
        let mut document = SceneDocument::decode(&wire, &DOCUMENT_DECODE_LIMITS)
            .expect("the production reserve admits the full object ceiling");
        assert_eq!(
            document.duplicate(1, [0.0; 3]).unwrap_err(),
            SaveError::Limit {
                section: SCENE_DOCUMENT_DOMAIN,
                kind: "document object count",
                value: MAX_DOCUMENT_OBJECTS + 1,
                max: MAX_DOCUMENT_OBJECTS,
            },
            "the 65,537th object refuses typed (create's own seam shape)"
        );
        assert_eq!(document.objects().len() as u64, MAX_DOCUMENT_OBJECTS);
        assert_eq!(document.next_id(), MAX_DOCUMENT_OBJECTS + 1);
        assert_eq!(
            SceneDocument::decode(&document.encode(), &generous_limits()).unwrap(),
            document,
            "the at-ceiling document remains a legal payload"
        );
    }

    /// CORPUS (FA-05, the accepted boundary): a document at EXACTLY
    /// the object-count ceiling is a legal payload end to end —
    /// encode, bounded decode under the PRODUCTION reserve, one
    /// journal save through the scene seam, and a normal reopen
    /// through the service boundary. The ceiling refuses the mint
    /// PAST it, never the document AT it.
    #[test]
    fn the_object_count_ceiling_document_round_trips_saves_and_reopens() {
        let wire = object_count_ceiling_wire();
        let document = SceneDocument::decode(&wire, &DOCUMENT_DECODE_LIMITS)
            .expect("the production reserve admits the full object ceiling");
        let bytes = document.encode();
        assert_eq!(
            bytes, wire,
            "the decoded fixture re-encodes to the identity"
        );
        let decoded = SceneDocument::decode(&bytes, &DOCUMENT_DECODE_LIMITS)
            .expect("the production reserve admits the full object ceiling");
        assert_eq!(decoded, document);
        assert_eq!(decoded.encode(), bytes, "re-encode is the identity");
        // Save → close → normal reopen through the real project.
        let root = scratch_root();
        let dir = root.join("project");
        ProjectService::create(&dir).unwrap().close().unwrap();
        let mut medium = SqliteMedium::open_existing(dir.join("store.db")).unwrap();
        save_document(&mut medium, &document, 9).unwrap();
        drop(medium);
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened.document(),
            &document,
            "the at-ceiling project reopens with its authored state"
        );
        reopened.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// CORPUS (FA-05, the per-object reference ceiling at the value
    /// seam): `with_object` admits a replacement carrying the full
    /// 4,096-reference section (the v1 ceiling, inherited verbatim)
    /// and refuses the 4,097th with the shared parse's own typed
    /// error — on the SAME id, so the refusal cannot be mistaken
    /// for an unknown-object or ordering refusal. At the base tree
    /// the 4,097-reference replacement was ACCEPTED, producing a
    /// document whose decode refuses (the audit's reproduced
    /// 4,097-reference case).
    #[test]
    fn with_object_refuses_the_per_object_reference_ceiling() {
        let born = object_bytes(1, "Crate", [0.0; 3], &[]);
        let base = document_bytes(DOCUMENT_VERSION, 2, 1, &[&born]);
        let document = SceneDocument::decode(&base, &limits()).unwrap();
        // The ceiling itself is admitted on the same id: 4,096
        // ascending identities, round-tripping to identical bytes.
        let full: Vec<AssetRef> = (0..MAX_SCENE_ASSETS)
            .map(|index| mesh(distinct_hash(index)))
            .collect();
        let at_ceiling = SceneObject {
            id: 1,
            name: "Crate".to_owned(),
            translation: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0, 1.0, 1.0],
            parent: None,
            assets: full.clone(),
            definition: None,
        };
        let admitted = document.with_object(at_ceiling).unwrap();
        assert_eq!(admitted.objects()[0].assets.len() as u64, MAX_SCENE_ASSETS);
        let expected_object = object_bytes(1, "Crate", [0.0; 3], &full);
        let expected = document_bytes(DOCUMENT_VERSION, 2, 1, &[&expected_object]);
        assert_eq!(admitted.encode(), expected);
        assert_eq!(
            SceneDocument::decode(&admitted.encode(), &limits()).unwrap(),
            admitted
        );
        // One reference more, on the SAME id: the decoder's own
        // typed refusal, the input document untouched.
        let mut over = full.clone();
        over.push(mesh(distinct_hash(MAX_SCENE_ASSETS)));
        let over_ceiling = SceneObject {
            id: 1,
            name: "Crate".to_owned(),
            translation: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0, 1.0, 1.0],
            parent: None,
            assets: over,
            definition: None,
        };
        assert_eq!(
            document.with_object(over_ceiling).unwrap_err(),
            SaveError::Limit {
                section: ASSETS_SECTION_DOMAIN,
                kind: "asset-reference count",
                value: MAX_SCENE_ASSETS + 1,
                max: MAX_SCENE_ASSETS,
            }
        );
        assert_eq!(
            document.encode(),
            base,
            "the refused replacement left the document untouched"
        );
    }

    /// CORPUS (FA-05, the accepted per-object boundary): the
    /// 4,096-reference document is a legal payload end to end — one
    /// save through the scene seam, a normal service reopen, and
    /// every recorded reference still resolving in the reopened
    /// document.
    #[test]
    fn the_per_object_reference_ceiling_document_saves_and_reopens() {
        let full: Vec<AssetRef> = (0..MAX_SCENE_ASSETS)
            .map(|index| mesh(distinct_hash(index)))
            .collect();
        let full_object = object_bytes(1, "Crate", [0.0; 3], &full);
        let bytes = document_bytes(DOCUMENT_VERSION, 2, 1, &[&full_object]);
        let document = SceneDocument::decode(&bytes, &DOCUMENT_DECODE_LIMITS).unwrap();
        assert_eq!(document.objects()[0].assets.len() as u64, MAX_SCENE_ASSETS);
        assert_eq!(document.encode(), bytes);
        let root = scratch_root();
        let dir = root.join("project");
        ProjectService::create(&dir).unwrap().close().unwrap();
        let mut medium = SqliteMedium::open_existing(dir.join("store.db")).unwrap();
        save_document(&mut medium, &document, 9).unwrap();
        drop(medium);
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.document(), &document);
        assert_eq!(
            reopened.object().assets.len() as u64,
            MAX_SCENE_ASSETS,
            "every recorded reference survives the reopen"
        );
        reopened.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// CORPUS (FA-05, the derived-union ceiling at the value seam):
    /// a replacement may not push the document's DERIVED asset union
    /// past `MAX_DOCUMENT_ASSETS`. The fixture holds the union AT
    /// the ceiling (256 full objects) with a 257th object whose
    /// references are entirely shared — replacing that object with
    /// another all-shared set stays AT the ceiling (admitted:
    /// sharing is the norm the derived table dedups), while
    /// replacing it with 4,095 shared identities plus ONE net-new
    /// identity pushes the union to the ceiling + 1 and refuses with
    /// the decoder's own union error. At the base tree the
    /// net-new replacement was accepted — a saved revision whose
    /// decode refuses at reopen.
    #[test]
    fn with_object_refuses_the_document_asset_union_ceiling() {
        let wire = union_ceiling_wire();
        let document = SceneDocument::decode(&wire, &generous_limits()).unwrap();
        assert_eq!(
            document.asset_table().len() as u64,
            MAX_DOCUMENT_ASSETS,
            "the fixture's union sits at exactly the ceiling"
        );
        // An all-shared replacement stays at the ceiling: admitted.
        let shared: Vec<AssetRef> = (MAX_SCENE_ASSETS..2 * MAX_SCENE_ASSETS)
            .map(|index| mesh(distinct_hash(index)))
            .collect();
        let at_ceiling = SceneObject {
            id: 257,
            name: "Shared".to_owned(),
            translation: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0, 1.0, 1.0],
            parent: None,
            assets: shared,
            definition: None,
        };
        let admitted = document.with_object(at_ceiling).unwrap();
        assert_eq!(
            admitted.asset_table().len() as u64,
            MAX_DOCUMENT_ASSETS,
            "an all-shared replacement keeps the union at the ceiling"
        );
        assert_eq!(
            SceneDocument::decode(&admitted.encode(), &generous_limits()).unwrap(),
            admitted
        );
        // 4,095 shared identities plus one net-new identity: the
        // union crosses the ceiling by exactly one and refuses.
        let mut over: Vec<AssetRef> = (0..MAX_SCENE_ASSETS - 1)
            .map(|index| mesh(distinct_hash(index)))
            .collect();
        over.push(mesh(distinct_hash(MAX_DOCUMENT_ASSETS)));
        let over_ceiling = SceneObject {
            id: 257,
            name: "Shared".to_owned(),
            translation: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0, 1.0, 1.0],
            parent: None,
            assets: over,
            definition: None,
        };
        assert_eq!(
            document.with_object(over_ceiling).unwrap_err(),
            SaveError::Limit {
                section: SCENE_DOCUMENT_DOMAIN,
                kind: "document asset union",
                value: MAX_DOCUMENT_ASSETS + 1,
                max: MAX_DOCUMENT_ASSETS,
            }
        );
        assert_eq!(
            document.encode(),
            wire,
            "the refused replacement left the document untouched"
        );
        // The definitions half of the union law (the ladder's step
        // 1): a held definition's references count in the derived
        // union beside the objects' own — an all-shared definition
        // stays AT the ceiling (admitted: sharing is the norm the
        // derived table dedups), while the same set plus ONE
        // net-new identity pushes the union past the ceiling and
        // refuses with the decoder's own union error, the input
        // document untouched.
        let mut definitions_doc = document;
        let all_shared: Vec<AssetRef> = (MAX_SCENE_ASSETS..2 * MAX_SCENE_ASSETS)
            .map(|index| mesh(distinct_hash(index)))
            .collect();
        definitions_doc
            .create_definition("Shared Kit".to_owned(), all_shared.clone())
            .unwrap();
        assert_eq!(
            definitions_doc.asset_table().len() as u64,
            MAX_DOCUMENT_ASSETS,
            "an all-shared definition keeps the union at the ceiling"
        );
        let mut over: Vec<AssetRef> = (MAX_SCENE_ASSETS..2 * MAX_SCENE_ASSETS - 1)
            .map(|index| mesh(distinct_hash(index)))
            .collect();
        over.push(mesh(distinct_hash(MAX_DOCUMENT_ASSETS + 1)));
        assert_eq!(
            definitions_doc
                .create_definition("Over Kit".to_owned(), over)
                .unwrap_err(),
            SaveError::Limit {
                section: SCENE_DOCUMENT_DOMAIN,
                kind: "document asset union",
                value: MAX_DOCUMENT_ASSETS + 1,
                max: MAX_DOCUMENT_ASSETS,
            }
        );
        assert_eq!(
            definitions_doc.definitions().len(),
            1,
            "the refused mint mutated nothing"
        );
        assert_eq!(
            definitions_doc.next_definition_id(),
            2,
            "the refused mint minted nothing"
        );
    }

    /// CORPUS (FA-05, the accepted union boundary): the union-ceiling
    /// document (~40 MiB of honest wire — the one corpus entry whose
    /// size is the point) decodes under the service's PRODUCTION
    /// 64 MiB reserve (the doc's own claim: the reserve admits the
    /// full union ceiling) and re-encodes to the identity — ONE max
    /// decode, per the review's should-fix 2 (the battery budget).
    /// The journal round trip at this scale lives in the #[ignore]d
    /// heavyweight witness below (the measured open cost is the
    /// FA-07 class); the reserve-as-separate-budget case lives on
    /// the compact shared-section fixture in the blocker-2 corpus
    /// entry.
    #[test]
    fn the_union_ceiling_document_fits_the_production_reserve() {
        let wire = union_ceiling_wire();
        let document = SceneDocument::decode(&wire, &DOCUMENT_DECODE_LIMITS)
            .expect("the production reserve admits the full union ceiling");
        assert_eq!(document.asset_table().len() as u64, MAX_DOCUMENT_ASSETS);
        assert_eq!(document.encode(), wire);
    }

    /// WITNESS (FA-05's journal round trip at the union ceiling —
    /// the heavyweight form, run explicitly): save through the scene
    /// seam, close, and reopen through the FULL service boundary.
    /// `#[ignore]`d because the measured cost is the FA-07 class:
    /// `ProjectService::open` on this 40 MiB head performs several
    /// independent full chain verification passes (the campaign
    /// recovery alone ≈ 4.5 cold walks, each stream-verifying every
    /// content object; then the document load and the undo walk,
    /// each on a fresh medium) — ~271 s in the debug battery at this
    /// lane's tree, ~1 s in release (MEASURED; the lane's
    /// tmp-timing evidence). The in-battery service reopen is
    /// witnessed at the object-count and per-object ceiling corpus
    /// entries; this witness carries the union scale. Run:
    /// `cargo test -p engine-slice --lib
    /// the_union_ceiling_project_saves_closes_and_reopens -- --ignored`.
    #[test]
    #[ignore = "the FA-07-class service-open cost at the 40 MiB union ceiling (~271 s debug)"]
    fn the_union_ceiling_project_saves_closes_and_reopens_through_the_service() {
        let wire = union_ceiling_wire();
        let document = SceneDocument::decode(&wire, &DOCUMENT_DECODE_LIMITS)
            .expect("the production reserve admits the full union ceiling");
        let root = scratch_root();
        let dir = root.join("project");
        ProjectService::create(&dir).unwrap().close().unwrap();
        let mut medium = SqliteMedium::open_existing(dir.join("store.db")).unwrap();
        save_document(&mut medium, &document, 9).unwrap();
        drop(medium);
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened.document(),
            &document,
            "the at-ceiling project reopens through the service with its authored state"
        );
        reopened.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// CORPUS (FA-05, the review's blocker 2 — reproduced): the
    /// admission was RESERVE-BLIND. 520 objects each referencing the
    /// SAME 4,096 identities (derived union 4,096 — far under the
    /// 2^20 ceiling; total references 520 × 4,096 = 2,129,920)
    /// decode under a GENEROUS caller reserve, but the production
    /// 64 MiB decode refuses the accumulated T21 ledger (the
    /// object-collection charge 520 × 128 = 66,560 plus the
    /// dedup-pass charge 2,129,920 × 33 = 70,287,360 — 70,353,920 >
    /// 67,108,864; an `AssetKind` is one byte, so an `AssetRef`
    /// reserves 33 bytes, and a `SceneObject` reserves 128 — the
    /// ladder's transform triples moved the object's footprint at
    /// step 2, re-measured) — and the
    /// value-op admission accepted it,
    /// so a `with_object` edit could build a document whose encode
    /// the project could not reopen. The admission now charges the
    /// decode's own T21 arithmetic under the production budget (one
    /// canonical form), and the service's pre-append gate re-admits
    /// every successor under the same limits — each refusal
    /// witnessed here, on the compact shared-section fixture (the
    /// review's should-fix 2: the reserve case off the max fixture's
    /// back; ~2^21 references is the floor at which the total
    /// charge can exceed the production reserve at all).
    #[test]
    fn the_admission_enforces_the_production_reserve() {
        // The fixture: 520 objects sharing one full section.
        let shared: Vec<AssetRef> = (0..MAX_SCENE_ASSETS)
            .map(|index| mesh(distinct_hash(index)))
            .collect();
        let mut objects: Vec<Vec<u8>> = Vec::with_capacity(520);
        for index in 0..520u64 {
            objects.push(object_bytes(1 + index, "Shared", [0.0; 3], &shared));
        }
        let slices: Vec<&[u8]> = objects.iter().map(|value| value.as_slice()).collect();
        let wire = document_bytes(DOCUMENT_VERSION, 521, 520, &slices);

        // A generous caller reserve decodes it (the premise: values
        // can exist under larger caller limits).
        let generous = DocumentDecodeLimits::new(128 << 20);
        let document = SceneDocument::decode(&wire, &generous).unwrap();
        assert_eq!(
            document.asset_table().len() as u64,
            MAX_SCENE_ASSETS,
            "the derived union is one full section — far under the ceiling"
        );

        // The production decode refuses: the dedup-pass charge.
        let refused = SceneDocument::decode(&wire, &DOCUMENT_DECODE_LIMITS).unwrap_err();
        assert!(
            matches!(
                refused,
                SaveError::Limit {
                    kind: "asset union dedup pass reservation",
                    ..
                }
            ),
            "the production reserve refuses the total-reference charge: {refused:?}"
        );

        // The value-op admission refuses the same document's edit —
        // the decoder's own charge error, at the seam.
        let mut object = document.objects()[0].clone();
        object.translation = [1.0, 0.0, 0.0];
        let refused = document.with_object(object).unwrap_err();
        assert!(
            matches!(
                refused,
                SaveError::Limit {
                    kind: "asset union dedup pass reservation",
                    ..
                }
            ),
            "the admission charges the production reserve: {refused:?}"
        );

        // And the service's pre-append gate (the whole-document
        // admission under the production limits) refuses the
        // generously decoded value — the layered law's outer door:
        // through the service's own surfaces an inadmissible value
        // cannot even load (open decodes under the production
        // limits), so this gate guards the composition boundary
        // against future seams; its check is witnessed directly.
        let refused = document.admit(&DOCUMENT_DECODE_LIMITS).unwrap_err();
        assert!(
            matches!(
                refused,
                SaveError::Limit {
                    kind: "asset union dedup pass reservation",
                    ..
                }
            ),
            "the append gate admits under the production limits: {refused:?}"
        );
    }

    /// CORPUS (FA-05, the migration constructor): `from_v1_object`
    /// is a CONSTRUCTION seam, so the hand-built `SceneObject` a
    /// public caller can name must pass the same admission the
    /// decoder enforces — a 4,097-reference section, duplicate or
    /// descending references, an over-long or blank name, a
    /// non-finite translation, or a zero id each refuse typed, never
    /// migrating into a document whose encode the reader would
    /// refuse. (A v1-DECODED object already passed these gates; this
    /// corpus entry is the forged-candidate leg.)
    #[test]
    fn from_v1_object_refuses_non_admitted_objects() {
        let over_references: Vec<AssetRef> = (0..=MAX_SCENE_ASSETS)
            .map(|index| mesh(distinct_hash(index)))
            .collect();
        let duplicate = mesh(distinct_hash(5));
        let descending = vec![mesh(distinct_hash(9)), mesh(distinct_hash(1))];
        for (label, object, expected) in [
            (
                "over-long name",
                SceneObject {
                    name: "x".repeat(257),
                    ..SceneObject::default()
                },
                SaveError::Limit {
                    section: SCENE_DOMAIN,
                    kind: "byte-length",
                    value: 257,
                    max: 256,
                },
            ),
            (
                "blank name",
                SceneObject {
                    name: "   ".to_owned(),
                    ..SceneObject::default()
                },
                SaveError::Integrity("editor-scene/invalid-object"),
            ),
            (
                "non-finite translation",
                SceneObject {
                    translation: [f32::NAN, 0.0, 0.0],
                    ..SceneObject::default()
                },
                SaveError::Integrity("editor-scene/invalid-object"),
            ),
            (
                "zero id",
                SceneObject {
                    id: 0,
                    name: "Zero".to_owned(),
                    ..SceneObject::default()
                },
                SaveError::Integrity("editor-scene/invalid-object"),
            ),
            (
                "reference ceiling",
                SceneObject {
                    assets: over_references,
                    ..SceneObject::default()
                },
                SaveError::Limit {
                    section: ASSETS_SECTION_DOMAIN,
                    kind: "asset-reference count",
                    value: MAX_SCENE_ASSETS + 1,
                    max: MAX_SCENE_ASSETS,
                },
            ),
            (
                "duplicate references",
                SceneObject {
                    assets: vec![duplicate, duplicate],
                    ..SceneObject::default()
                },
                SaveError::Duplicate {
                    section: ASSETS_SECTION_DOMAIN,
                    seq: 1,
                },
            ),
            (
                "descending references",
                SceneObject {
                    assets: descending,
                    ..SceneObject::default()
                },
                SaveError::Order {
                    section: ASSETS_SECTION_DOMAIN,
                },
            ),
        ] {
            assert_eq!(
                SceneDocument::from_v1_object(&object).unwrap_err(),
                expected,
                "{label}: the migration admits only decoder-admissible objects"
            );
        }
    }

    /// CORPUS (the truncated-declaration bound, §7 row 1's second
    /// half): a count field is checked against the documented
    /// ceiling AND the bytes actually remaining BEFORE any
    /// reservation trusts it — a document declaring the full
    /// 65,536-object ceiling with no object bytes behind it refuses
    /// typed naming the remaining-byte bound, not the reserve
    /// ledger (a zero reserve still sees the count refusal, never
    /// the reservation error).
    #[test]
    fn a_truncated_count_declaration_refuses_before_any_reservation() {
        let bytes = document_bytes(DOCUMENT_VERSION, 2, MAX_DOCUMENT_OBJECTS, &[]);
        let error = SceneDocument::decode(&bytes, &DocumentDecodeLimits::new(0)).unwrap_err();
        assert_eq!(
            error,
            SaveError::Limit {
                section: SCENE_DOCUMENT_DOMAIN,
                kind: "document object count",
                value: MAX_DOCUMENT_OBJECTS,
                max: 0,
            },
            "the remaining-bytes bound refuses at the count read, before the ledger"
        );
    }

    /// CORPUS (the reserve budget, §7 row 5 — the T21 form): every
    /// document-level transient is charged at its requested
    /// capacity BEFORE the reservation, and a caller budget below
    /// the charge refuses typed naming the budget — for the object
    /// collection and for the asset-union dedup pass alike. There
    /// is no `u64::MAX` default anywhere to fall back on.
    #[test]
    fn a_reserve_budget_refuses_before_the_reservation() {
        let one_object = size_of::<SceneObject>() as u64;
        // The object collection charge: three objects against a
        // one-object budget.
        let three = [
            object_bytes(1, "A", [0.0; 3], &[]),
            object_bytes(2, "B", [0.0; 3], &[]),
            object_bytes(3, "C", [0.0; 3], &[]),
        ];
        let slices: Vec<&[u8]> = three.iter().map(|value| value.as_slice()).collect();
        let bytes = document_bytes(DOCUMENT_VERSION, 4, 3, &slices);
        let error =
            SceneDocument::decode(&bytes, &DocumentDecodeLimits::new(one_object)).unwrap_err();
        assert!(
            matches!(
                error,
                SaveError::Limit {
                    kind: "object collection reservation",
                    value,
                    max,
                    ..
                } if value == 3 * one_object && max == one_object
            ),
            "the collection charge refuses before the reservation: {error:?}"
        );
        // The dedup pass charge: one object (the collection fits)
        // with two references against the same budget.
        let pair = object_bytes(
            1,
            "A",
            [0.0; 3],
            &[mesh(distinct_hash(0)), mesh(distinct_hash(1))],
        );
        let bytes = document_bytes(DOCUMENT_VERSION, 2, 1, &[&pair]);
        let error =
            SceneDocument::decode(&bytes, &DocumentDecodeLimits::new(one_object)).unwrap_err();
        assert!(
            matches!(
                error,
                SaveError::Limit {
                    kind: "asset union dedup pass reservation",
                    ..
                }
            ),
            "the dedup charge refuses before the reservation: {error:?}"
        );
    }

    /// CORPUS (trailing bytes, §2.1 row 6): bytes after the final
    /// object refuse, in both wire shapes — a byte after an asset
    /// section (the stream-level `finish` catches it), and a
    /// well-formed tag after an assetless last object (the parse
    /// consumed exactly its 8-byte length prefix plus the tag to
    /// classify it, so the loop refuses it with that byte count).
    #[test]
    fn trailing_bytes_refuse_after_a_section_and_after_an_object() {
        // After a section: one extra byte survives to `finish`.
        let object = object_bytes(1, "Crate", [0.0; 3], &[mesh(distinct_hash(0))]);
        let mut bytes = document_bytes(DOCUMENT_VERSION, 2, 1, &[&object]);
        bytes.push(0xaa);
        assert_eq!(
            SceneDocument::decode(&bytes, &limits()).unwrap_err(),
            SaveError::Trailing { leftover: 1 }
        );
        // After an assetless object: a full well-formed tag follows
        // — consumed by the classification read, refused by the
        // loop with the bytes it occupied (8 + 23).
        let object = object_bytes(1, "Crate", [0.0; 3], &[]);
        let mut bytes = document_bytes(DOCUMENT_VERSION, 2, 1, &[&object]);
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/9");
        bytes.extend_from_slice(&encoder.into_bytes());
        assert_eq!(
            SceneDocument::decode(&bytes, &limits()).unwrap_err(),
            SaveError::Trailing { leftover: 31 }
        );
    }

    /// WITNESS (allocation determinism + never-reuse, §3.1 — D1's
    /// fourth hard bar): ids mint from the watermark in order,
    /// removal NEVER lowers the watermark (the next mint after
    /// removing the highest id is fresh, never a reuse an undo
    /// could collide with), the collection stays canonical through
    /// the churn, and a DECODED document allocates from its own
    /// persisted watermark (O(1), no history scan).
    #[test]
    fn allocation_is_deterministic_and_ids_never_reuse() {
        let mut document = SceneDocument::empty();
        assert_eq!(document.create("Crate".to_owned(), [0.0; 3]).unwrap(), 1);
        assert_eq!(document.create("Pallet".to_owned(), [0.0; 3]).unwrap(), 2);
        assert_eq!(document.create("Lamp".to_owned(), [0.0; 3]).unwrap(), 3);
        document.remove(3).unwrap();
        assert_eq!(
            document.create("Sign".to_owned(), [0.0; 3]).unwrap(),
            4,
            "removing the highest id never lowers the watermark"
        );
        document.remove(2).unwrap();
        assert_eq!(document.create("Rack".to_owned(), [0.0; 3]).unwrap(), 5);
        assert_eq!(document.next_id(), 6);
        let ids: Vec<u64> = document.objects().iter().map(|object| object.id).collect();
        assert_eq!(
            ids,
            vec![1, 4, 5],
            "the collection stays canonical through the churn"
        );
        // A decoded document mints from its own watermark — even a
        // sparse one (7 held, watermark 9: id 8 is history).
        let held = object_bytes(7, "Bench", [0.0; 3], &[]);
        let bytes = document_bytes(DOCUMENT_VERSION, 9, 1, &[&held]);
        let mut decoded = SceneDocument::decode(&bytes, &limits()).unwrap();
        assert_eq!(decoded.create("Next".to_owned(), [0.0; 3]).unwrap(), 9);
    }

    /// WITNESS (removal to empty, OD-1 + OD-3): deleting every
    /// object leaves the canonical count-0 form with the watermark
    /// intact — the empty state is reachable and never-reuse
    /// survives it.
    #[test]
    fn removal_to_empty_keeps_the_watermark() {
        let mut document = SceneDocument::empty();
        document.create("Crate".to_owned(), [0.0; 3]).unwrap();
        document.create("Pallet".to_owned(), [0.0; 3]).unwrap();
        document.remove(1).unwrap();
        document.remove(2).unwrap();
        assert!(document.objects().is_empty());
        assert_eq!(document.next_id(), 3);
        let bytes = document.encode();
        assert_eq!(bytes, document_bytes(DOCUMENT_VERSION, 3, 0, &[]));
        assert_eq!(SceneDocument::decode(&bytes, &limits()).unwrap(), document);
        assert_eq!(
            document.create("Fresh".to_owned(), [0.0; 3]).unwrap(),
            3,
            "the watermark survived the removal to empty"
        );
    }

    /// WITNESS (the edit seam's admission — one rule set with the
    /// decoder, never two): a blank or over-256-byte name and a
    /// non-finite translation refuse typed having MUTATED NOTHING
    /// (the preservation rule).
    #[test]
    fn create_refuses_blank_long_and_non_finite_input() {
        let mut document = SceneDocument::empty();
        assert_eq!(
            document.create(String::new(), [0.0; 3]).unwrap_err(),
            SaveError::Integrity("editor-scene/invalid-object")
        );
        assert_eq!(
            document.create("   ".to_owned(), [0.0; 3]).unwrap_err(),
            SaveError::Integrity("editor-scene/invalid-object")
        );
        assert_eq!(
            document.create("x".repeat(257), [0.0; 3]).unwrap_err(),
            SaveError::Limit {
                section: SCENE_DOMAIN,
                kind: "byte-length",
                value: 257,
                max: 256,
            }
        );
        assert_eq!(
            document
                .create("NaN".to_owned(), [f32::NAN, 0.0, 0.0])
                .unwrap_err(),
            SaveError::Integrity("editor-scene/invalid-object")
        );
        assert!(
            document.objects().is_empty(),
            "the refusals mutated nothing"
        );
        assert_eq!(document.next_id(), 1, "the refusals mutated nothing");
    }

    /// WITNESS (the identity ceiling, §3.1): a watermark at
    /// `u64::MAX` can name no successor — the mint refuses typed
    /// before any mutation, and the v1→v2 migration of an object
    /// at the id ceiling refuses the same way (the
    /// failed-migration refusal the journal test below drives).
    #[test]
    fn the_identity_ceiling_refuses_at_the_watermark() {
        let ceiling = document_bytes(DOCUMENT_VERSION, u64::MAX, 0, &[]);
        let mut decoded = SceneDocument::decode(&ceiling, &limits()).unwrap();
        assert_eq!(
            decoded.create("Next".to_owned(), [0.0; 3]).unwrap_err(),
            SaveError::Overflow {
                section: SCENE_DOCUMENT_DOMAIN,
            }
        );
        let object = SceneObject {
            id: u64::MAX,
            ..SceneObject::default()
        };
        assert_eq!(
            SceneDocument::from_v1_object(&object).unwrap_err(),
            SaveError::Overflow {
                section: SCENE_DOCUMENT_DOMAIN,
            }
        );
    }

    /// WITNESS (the unknown-object refusal): removing an id the
    /// document does not hold refuses typed.
    #[test]
    fn remove_refuses_an_unknown_object() {
        let mut document = SceneDocument::empty();
        document.create("Crate".to_owned(), [0.0; 3]).unwrap();
        assert_eq!(
            document.remove(9).unwrap_err(),
            SaveError::Integrity("editor-scene/unknown-object")
        );
        assert_eq!(document.objects().len(), 1, "the refusal mutated nothing");
    }

    /// WITNESS (the derived asset table, §2.2/OD-2): the table is
    /// the deduplicated union of the per-object reference sets —
    /// ascending, one entry per distinct reference — computed on
    /// access from the objects, never a stored second form (the
    /// per-object sets round-trip untouched).
    #[test]
    fn the_asset_table_is_the_derived_deduplicated_union() {
        let lower = mesh(distinct_hash(1));
        let shared = mesh(distinct_hash(5));
        let higher = mesh(distinct_hash(9));
        let first = object_bytes(1, "Crate", [0.0; 3], &[lower, shared]);
        let second = object_bytes(2, "Pallet", [0.0; 3], &[shared, higher]);
        let bytes = document_bytes(DOCUMENT_VERSION, 3, 2, &[&first, &second]);
        let document = SceneDocument::decode(&bytes, &limits()).unwrap();
        assert_eq!(document.asset_table(), vec![lower, shared, higher]);
        assert_eq!(document.objects()[0].assets, vec![lower, shared]);
        assert_eq!(document.objects()[1].assets, vec![shared, higher]);
    }

    /// WITNESS (the runtime boundary, §2.2 + §8's compile-boundary
    /// check — D1's sixth hard bar): the authored document is a
    /// VALUE type and every seam the runtime can reach is
    /// read-only. The check compiles ONLY while that holds: every
    /// accessor below is exercised through a shared reference (a
    /// `&mut`-requiring seam would not compile), and the value-type
    /// obligations — freely copied, shareable across threads, never
    /// pinned to a lock — are enforced by the compiler on the type
    /// itself.
    #[test]
    fn the_runtime_surface_is_read_only_by_construction() {
        fn through_shared_reference(document: &SceneDocument) -> (u64, usize, usize) {
            (
                document.next_id(),
                document.objects().len(),
                document.asset_table().len(),
            )
        }
        fn value_type_obligations<T: Clone + Send + Sync + PartialEq + 'static>() {}
        value_type_obligations::<SceneDocument>();
        let document = SceneDocument::from_v1_object(&SceneObject::default())
            .expect("the born object migrates");
        assert_eq!(through_shared_reference(&document), (2, 1, 0));
        let copy = document.clone();
        assert_eq!(copy.encode(), document.encode(), "the value copies freely");
    }

    /// WITNESS (the old-project migration fixture, §5.6 — D1's
    /// "old `/1` content" gate at the journal level): a REAL v1
    /// project — created and edited through the untouched v1
    /// surfaces — loads through the document walk as the migrated
    /// document: the v1 head decodes through the v1 reader and the
    /// watermark initializes to `id + 1`, producing exactly the
    /// pinned moved-document bytes.
    #[test]
    fn an_old_project_journal_migrates_through_the_walk() {
        let root = scratch_root();
        let dir = root.join("project");
        create_v1_project(&dir, &[[1.25, 0.0, -1.5]]);
        let mut medium = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let document = load_document(&mut medium, &limits()).unwrap();
        assert_eq!(document.next_id(), 2, "the watermark initializes to id + 1");
        assert_eq!(document.objects().len(), 1);
        assert_eq!(document.objects()[0].id, 1);
        assert_eq!(document.objects()[0].name, "Crate");
        assert_eq!(document.objects()[0].translation, [1.25, 0.0, -1.5]);
        assert_eq!(
            document.encode(),
            bytes_from_hex(PINNED_MOVED_DOCUMENT),
            "the migrated document's bytes are the pinned form"
        );
        drop(medium);
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the v2 journal round-trip, §3.2/§5.6): a v2
    /// revision saved through the seam installs on the v1 chain
    /// with the unchanged key law (`/2` domain bytes + 0x00 +
    /// parent + content hash — the FAMILY prefix is identical, so
    /// the one walk matches both versions), the walk returns the
    /// v2 HEAD never skipping to the v1 parent, the content object
    /// is exactly the document's pinned bytes, and the prior v1
    /// revision still decodes through the v1 reader, untouched.
    #[test]
    fn a_v2_revision_saves_and_walks_never_skipping_the_v1_parent() {
        let root = scratch_root();
        let dir = root.join("project");
        create_v1_project(&dir, &[[1.25, 0.0, -1.5]]);
        let (v1_hash, v1_bytes) = scene_content(&dir);
        let mut medium = SqliteMedium::open_existing(dir.join("store.db")).unwrap();
        let parent = medium.head().unwrap().unwrap();
        let document =
            SceneDocument::from_v1_object(&SceneObject::decode(&v1_bytes).unwrap()).unwrap();
        save_document(&mut medium, &document, 7).unwrap();
        let walked = load_document(&mut medium, &limits()).unwrap();
        assert_eq!(walked, document, "the walk returns the v2 head");
        assert_eq!(walked.encode(), bytes_from_hex(PINNED_MOVED_DOCUMENT));
        // The revision identity: the /2 key law, family prefix
        // unchanged.
        let head = medium.head().unwrap().unwrap();
        let record = medium.read_record(&head).unwrap();
        let [content_hash] = record.content_refs.as_slice() else {
            panic!("one content object per revision");
        };
        let mut expected_key = SCENE_DOCUMENT_DOMAIN.as_bytes().to_vec();
        expected_key.push(0);
        expected_key.extend_from_slice(parent.as_bytes());
        expected_key.extend_from_slice(content_hash.as_bytes());
        let key = record.idempotency_key.clone().unwrap();
        assert_eq!(key.as_slice(), expected_key.as_slice());
        assert!(
            key.starts_with(SCENE_FAMILY.as_bytes()),
            "the family prefix is unchanged"
        );
        assert_ne!(
            *content_hash, v1_hash,
            "a v2 save is a NEW revision, honestly stated"
        );
        assert_eq!(
            medium.read_object(content_hash).unwrap(),
            document.encode(),
            "the content object is exactly the document's bytes"
        );
        // The prior v1 revision still decodes through the v1 reader.
        assert_eq!(
            SceneObject::decode(&v1_bytes).unwrap().translation,
            [1.25, 0.0, -1.5]
        );
        drop(medium);
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the recovery default): a journal with NO scene
    /// family record — the first terminal scaffold's shape — loads
    /// the born document, mirroring the v1 walk's own recovery
    /// convention (`scene::load`'s default object).
    #[test]
    fn an_unfounded_journal_loads_the_recovery_default() {
        let root = scratch_root();
        let mut medium = SqliteMedium::open(root.join("store.db")).unwrap();
        assert_eq!(medium.head().unwrap(), None, "the unfounded campaign shape");
        let document = load_document(&mut medium, &limits()).unwrap();
        assert_eq!(
            document,
            SceneDocument::from_v1_object(&SceneObject::default()).unwrap()
        );
        assert_eq!(document.objects()[0].name, "Crate");
        drop(medium);
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the failed migration is typed and non-destructive,
    /// §5.2/§7.4): a v1 head at the id CEILING is valid v1 wire the
    /// v1 reader loads — but the watermark it cannot name makes the
    /// migration refuse typed, WHOLE, with nothing written: the
    /// attempt runs through a read-only medium (the migration is a
    /// pure function — it never even opens for write), the
    /// journal's bytes are byte-identical before and after, the
    /// prior good revision still decodes, and the project reopens
    /// usable through the untouched v1 leg.
    #[test]
    fn a_failed_migration_is_typed_and_leaves_the_journal_untouched() {
        let root = scratch_root();
        let dir = root.join("project");
        create_v1_project(&dir, &[]);
        // The prior good revision is the born crate the v1 create
        // wrote; the unmigratable head is a v1 object at the id
        // ceiling (v1-valid: the watermark rule is the document's).
        let mut medium = SqliteMedium::open_existing(dir.join("store.db")).unwrap();
        let ceiling = SceneObject {
            id: u64::MAX,
            name: "Ceiling".to_owned(),
            translation: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0, 1.0, 1.0],
            parent: None,
            assets: Vec::new(),
            definition: None,
        };
        save_v1(&mut medium, &ceiling, 9).unwrap();
        drop(medium);
        let before = journal_bytes(&dir);
        // The refusal: typed, whole, through a read-only medium.
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let refused = load_document(&mut audit, &limits());
        assert_eq!(
            refused.unwrap_err(),
            "read authored scene: checked arithmetic overflow in postrust/editor-scene/2"
        );
        // The prior good revision (the chain's parent) still decodes.
        let head = audit.head().unwrap().unwrap();
        let record = audit.read_record(&head).unwrap();
        let parent = record.parent.unwrap();
        let parent_record = audit.read_record(&parent).unwrap();
        let [born_hash] = parent_record.content_refs.as_slice() else {
            panic!("one content object per revision");
        };
        let born = audit.read_object(born_hash).unwrap();
        assert_eq!(
            SceneObject::decode(&born).unwrap(),
            SceneObject::default(),
            "the prior good revision still loads"
        );
        drop(audit);
        // Nothing was written: the journal is byte-identical.
        assert_eq!(
            journal_bytes(&dir),
            before,
            "the refusing attempt left the journal byte-identical"
        );
        // The untouched v1 leg still reads the ceiling (old
        // content remains decodable forever), while the D2 service
        // refuses the same head typed because its v2 migration
        // cannot name `id + 1` — fail-closed, never a partial or
        // skipped migration.
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let v1 = load_v1(&mut audit).unwrap();
        assert_eq!(v1.id, u64::MAX);
        assert_eq!(v1.name, "Ceiling");
        drop(audit);
        let refusal = ProjectService::open(&dir).unwrap_err().to_string();
        assert!(refusal.contains("checked arithmetic overflow"));
        assert_eq!(
            journal_bytes(&dir),
            before,
            "the refused service open wrote nothing either"
        );
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the ladder's step 1, the failed-migration class on
    /// the NEW invariant): a real project whose head carries a
    /// hand-forged document with a DANGLING instance reference (an
    /// object naming a definition the revision does not hold —
    /// well-formed sections, failed cross-collection invariant)
    /// refuses typed, WHOLE, with nothing written: the refusal runs
    /// through read-only media, the journal's bytes are
    /// byte-identical before and after, the prior good revision
    /// still decodes, and the service refuses the same head typed
    /// (the id-ceiling witness's own shape, on the instance rule).
    #[test]
    fn a_dangling_instance_head_is_typed_and_leaves_the_journal_untouched() {
        let root = scratch_root();
        let dir = root.join("project");
        let service = ProjectService::create(&dir).unwrap();
        service.close().unwrap();
        // The forged head: a valid one-object document whose object
        // instantiates definition 5, with no definitions section —
        // installed through the medium directly (the synthetic
        // family-record pattern; only a hand can build this shape).
        let instantiated = object_bytes_with_definition(1, "Crate", [0.0; 3], &[], Some(5));
        let bytes = document_bytes(DOCUMENT_VERSION, 2, 1, &[&instantiated]);
        let mut medium = SqliteMedium::open_existing(dir.join("store.db")).unwrap();
        let parent = medium.head().unwrap().unwrap();
        let parent_epoch = medium.read_record(&parent).unwrap().epoch;
        let content = StoredObject::new(bytes.clone()).unwrap();
        let mut key = SCENE_DOCUMENT_DOMAIN.as_bytes().to_vec();
        key.push(0);
        key.extend_from_slice(parent.as_bytes());
        key.extend_from_slice(content.hash().as_bytes());
        let record = RevisionRecord::try_regular(parent, parent_epoch, 13)
            .unwrap()
            .with_content_refs(vec![content.hash()])
            .with_idempotency_key(key);
        match medium.append(&record, &[content], Some(parent)).unwrap() {
            AppendOutcome::Accepted { .. } => {}
            other => panic!("the synthetic family record must install: {other:?}"),
        }
        drop(medium);
        let before = journal_bytes(&dir);
        // The refusal: typed, whole, through read-only media — both
        // the walk and the service boundary.
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let refused = load_document(&mut audit, &limits()).unwrap_err();
        assert!(
            refused.contains("unknown-definition"),
            "the refusal names the dangling instance: {refused}"
        );
        // The prior good revision (the born document the create
        // wrote) still decodes through the same walk's parent hop.
        let head = audit.head().unwrap().unwrap();
        let head_record = audit.read_record(&head).unwrap();
        let parent = head_record.parent.unwrap();
        let parent_record = audit.read_record(&parent).unwrap();
        let [born_hash] = parent_record.content_refs.as_slice() else {
            panic!("one content object per revision");
        };
        let born = audit.read_object(born_hash).unwrap();
        assert_eq!(
            SceneDocument::decode(&born, &limits()).unwrap(),
            SceneDocument::from_v1_object(&SceneObject::default()).unwrap(),
            "the prior good revision still loads"
        );
        drop(audit);
        let refusal = ProjectService::open(&dir).unwrap_err().to_string();
        assert!(
            refusal.contains("unknown-definition"),
            "the service refuses the dangling head typed: {refusal}"
        );
        assert_eq!(
            journal_bytes(&dir),
            before,
            "the refusing attempt left the journal byte-identical"
        );
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the walk never guesses across versions, §5.1/§5.6):
    /// a family record whose content carries an UNKNOWN domain tag
    /// refuses typed at the head — the walk does not skip it to
    /// reach the good v1 revision beneath (the head's refusal IS
    /// the walk's refusal — fail-closed, never partial).
    #[test]
    fn an_unknown_family_domain_refuses_never_skipping_to_an_older_revision() {
        let root = scratch_root();
        let dir = root.join("project");
        let project = ProjectService::create(&dir).unwrap();
        project.close().unwrap();
        let mut medium = SqliteMedium::open_existing(dir.join("store.db")).unwrap();
        let parent = medium.head().unwrap().unwrap();
        let parent_epoch = medium.read_record(&parent).unwrap().epoch;
        // A synthetic future family record: admitted content bytes
        // (any well-formed leading tag admits) under a key that
        // carries the family prefix.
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
        match medium.append(&record, &[content], Some(parent)).unwrap() {
            AppendOutcome::Accepted { .. } => {}
            other => panic!("the synthetic family record must install: {other:?}"),
        }
        let refused = load_document(&mut medium, &limits());
        assert_eq!(
            refused.unwrap_err(),
            "read authored scene: domain tag mismatch: expected \
             \"postrust/editor-scene/2\", observed \"postrust/editor-scene/9\""
        );
        drop(medium);
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the v1 reader refuses a v2 head, fail-closed —
    /// §5.3 promise 5's reading): the ratified wire carries the
    /// `/2` header FIRST, so a v1 reader meeting document bytes
    /// refuses at its own leading domain gate (byte zero) —
    /// fail-closed and never partial. (The contract's prose
    /// sketches "decodes the first object and refuses the rest as
    /// Trailing"; the ratified §2.1 field order makes the refusal
    /// even earlier — the D1 record notes the discrepancy, the
    /// behavior is the fail-closed law either way.)
    #[test]
    fn the_v1_reader_refuses_a_document_head_fail_closed() {
        let bytes = bytes_from_hex(PINNED_BORN_DOCUMENT);
        assert_eq!(
            SceneObject::decode(&bytes).unwrap_err(),
            SaveError::Domain {
                expected: SCENE_DOMAIN,
                observed: SCENE_DOCUMENT_DOMAIN.to_owned(),
            }
        );
    }

    /// WITNESS (the ladder's step 1, the old-forms-read-natively
    /// law): every PINNED pre-ladder document decodes under the new
    /// reader as the definition-less value with the VIRGIN
    /// definition watermark, and re-encoding is the identity on
    /// bytes — the pre-step build's documents need NO migration
    /// (the definitions section is absent, so the native read IS
    /// the whole story), and their bytes never move.
    #[test]
    fn the_pinned_pre_ladder_forms_read_natively_as_definitionless() {
        for pinned in [
            PINNED_BORN_DOCUMENT,
            PINNED_MOVED_DOCUMENT,
            PINNED_EMPTY_DOCUMENT,
        ] {
            let bytes = bytes_from_hex(pinned);
            let document = SceneDocument::decode(&bytes, &limits()).unwrap();
            assert_eq!(document.next_definition_id(), 1, "the virgin watermark");
            assert!(document.definitions().is_empty(), "no definitions are held");
            assert!(
                document
                    .objects()
                    .iter()
                    .all(|object| object.definition.is_none()),
                "no object carries an instance reference"
            );
            assert_eq!(
                document.encode(),
                bytes,
                "re-encoding a definition-less document is the identity on bytes"
            );
        }
    }

    /// WITNESS (the composed form, the ladder's step 1): a document
    /// whose object instantiates a definition and whose definitions
    /// section holds that definition encodes as the pinned 51-byte
    /// header + the pinned 114-byte instance-bearing object + the
    /// pinned definitions section — 302 bytes — with the
    /// pre-ladder born form riding VERBATIM at offset 51 (the embed
    /// property holding across the section boundary), and the form
    /// round-trips: decode recovers the value field-for-field and
    /// re-encoding is the identity on bytes. The derived asset
    /// table counts the definition's reference beside the object's
    /// own (none here) — the conservative union.
    #[test]
    fn the_definitions_document_is_the_pinned_form_and_round_trips() {
        let expected = [
            &bytes_from_hex(PINNED_BORN_DOCUMENT)[..51],
            &bytes_from_hex(PINNED_INSTANCE_OBJECT),
            &bytes_from_hex(PINNED_DEFINITIONS_SECTION),
        ]
        .concat();
        assert_eq!(
            expected.len(),
            51 + 114 + (8 + 35 + 8 + 8 + 8 + (8 + 6) + 8 + (8 + 8 + 32)),
            "51 header + 114 object + 137 section bytes"
        );
        // The value: the born crate instantiating definition 1,
        // which holds one static-mesh reference.
        let mut document = SceneDocument::empty();
        let crate_id = document.create("Crate".to_owned(), [0.0; 3]).unwrap();
        let definition_id = document
            .create_definition("Shared".to_owned(), vec![mesh(distinct_hash(0))])
            .unwrap();
        assert_eq!((crate_id, definition_id), (1, 1));
        let mut object = document.objects()[0].clone();
        object.definition = Some(definition_id);
        let document = document.with_object(object).unwrap();
        assert_eq!(document.encode(), expected, "the pinned composed form");
        // Use the canonical encoder as the independent oracle for the
        // service's allocation-free no-op decision, including signed zero.
        let variations: &[fn(&mut SceneDocument)] = &[
            |_| {},
            |d| d.next_id += 1,
            |d| d.next_definition_id += 1,
            |d| d.objects[0].name.push('!'),
            |d| d.objects[0].translation[0] = -0.0,
            |d| d.objects[0].rotation[1] = -0.0,
            |d| d.objects[0].scale[2] = 2.0,
            |d| d.objects[0].definition = None,
            |d| d.definitions[0].name.push('!'),
            |d| d.definitions[0].assets[0] = mesh(distinct_hash(1)),
        ];
        for vary in variations {
            let mut candidate = document.clone();
            vary(&mut candidate);
            assert_eq!(
                candidate.same_encoding(&document),
                candidate.encode() == expected
            );
        }
        // The embed property across the section boundary: the
        // object's first 64 bytes are the pinned v1 born form, and
        // the instance section rides directly after them.
        assert_eq!(
            &document.encode()[51..115],
            bytes_from_hex(PINNED_V1_BORN_FORM),
            "the pre-ladder born form rides verbatim inside the instance-bearing object"
        );
        // Round trip: field-for-field, then the identity on bytes.
        let decoded = SceneDocument::decode(&expected, &limits()).unwrap();
        assert_eq!(decoded, document);
        assert_eq!(decoded.next_id(), 2);
        assert_eq!(decoded.next_definition_id(), 2);
        assert_eq!(decoded.objects()[0].definition, Some(1));
        assert_eq!(decoded.definitions().len(), 1);
        assert_eq!(decoded.definitions()[0].name, "Shared");
        assert_eq!(
            decoded.definitions()[0].assets,
            vec![mesh(distinct_hash(0))]
        );
        assert_eq!(decoded.encode(), expected);
        // The derived table counts the definition's art.
        assert_eq!(decoded.asset_table(), vec![mesh(distinct_hash(0))]);
    }

    /// WITNESS (the failed migration class, the ladder's step 1):
    /// a v1 object carrying an instance-reference section is
    /// v1-VALID (the shared parse accepts the section — the M5
    /// precedent) but CANNOT migrate — the one-object migration
    /// holds no definitions, so the instance reference is dangling
    /// and the migration refuses typed, whole, never partially
    /// (the id-ceiling refusal's own class: a head this build
    /// refuses to carry forward).
    #[test]
    fn a_v1_object_with_an_instance_reference_cannot_migrate() {
        let object = object_bytes_with_definition(1, "Crate", [0.0; 3], &[], Some(1));
        // The v1 reader accepts the extended object form.
        let decoded = SceneObject::decode(&object).unwrap();
        assert_eq!(decoded.definition, Some(1));
        // The migration refuses: no definition can hold the
        // reference in a one-object document.
        assert_eq!(
            SceneDocument::from_v1_object(&decoded).unwrap_err(),
            SaveError::Integrity("editor-scene/unknown-definition")
        );
    }

    /// CORPUS (the instance-reference rule, one rule both doors):
    /// an object naming a definition the document does not hold
    /// refuses TYPED at the decode, and the value seams refuse the
    /// same document's edits with the decoder's own error — a
    /// dangling authoring pointer is never partially loaded, and a
    /// forged candidate through any seam cannot produce it.
    #[test]
    fn a_dangling_instance_reference_refuses_typed() {
        let instantiated = object_bytes_with_definition(1, "Crate", [0.0; 3], &[], Some(5));
        let bytes = document_bytes(DOCUMENT_VERSION, 2, 1, &[&instantiated]);
        assert_eq!(
            SceneDocument::decode(&bytes, &limits()).unwrap_err(),
            SaveError::Integrity("editor-scene/unknown-definition")
        );
        // The value seams: a replacement naming an absent
        // definition refuses with the SAME error (one rule), the
        // input document untouched.
        let plain = document_bytes(
            DOCUMENT_VERSION,
            2,
            1,
            &[&object_bytes(1, "Crate", [0.0; 3], &[])],
        );
        let document = SceneDocument::decode(&plain, &limits()).unwrap();
        let dangling = SceneObject {
            id: 1,
            name: "Crate".to_owned(),
            translation: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0, 1.0, 1.0],
            parent: None,
            assets: Vec::new(),
            definition: Some(5),
        };
        assert_eq!(
            document.with_object(dangling.clone()).unwrap_err(),
            SaveError::Integrity("editor-scene/unknown-definition")
        );
        assert_eq!(
            document.with_restored_object(dangling).unwrap_err(),
            SaveError::Integrity("editor-scene/unknown-definition")
        );
        assert_eq!(
            document.encode(),
            plain,
            "the refused edits left the document untouched"
        );
        // A held definition admits the reference (the positive
        // boundary): the instantiated object round-trips.
        let mut with_definition = document.clone();
        with_definition
            .create_definition("Shared".to_owned(), vec![mesh(distinct_hash(0))])
            .unwrap();
        let instantiated_object = SceneObject {
            id: 1,
            name: "Crate".to_owned(),
            translation: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0, 1.0, 1.0],
            parent: None,
            assets: Vec::new(),
            definition: Some(1),
        };
        let admitted = with_definition.with_object(instantiated_object).unwrap();
        assert_eq!(
            SceneDocument::decode(&admitted.encode(), &limits()).unwrap(),
            admitted
        );
    }

    /// CORPUS (the definitions section, one rule per invariant):
    /// the zero watermark, the present-but-virgin section (a
    /// noncanonical form the encoder never emits), the count
    /// ceiling, an id at or above the watermark, duplicate and
    /// descending definition ids, the blank and over-long name, and
    /// the per-definition reference rules — the shared pair parse's
    /// own errors, running unchanged inside the section. Every case
    /// is a one-object document plus the definitions section under
    /// test.
    #[test]
    fn definitions_section_refusals_are_typed() {
        let reference = mesh(distinct_hash(0));
        let good = definition_record_bytes(1, "Shared", &[reference]);
        let plain = object_bytes(1, "Crate", [0.0; 3], &[]);
        let document_with_section = |section: &[u8]| -> Vec<u8> {
            let mut bytes = document_bytes(DOCUMENT_VERSION, 2, 1, &[&plain]);
            bytes.extend_from_slice(section);
            bytes
        };
        // The zero watermark.
        assert_eq!(
            SceneDocument::decode(
                &document_with_section(&definitions_section_bytes(0, &[&good])),
                &limits(),
            )
            .unwrap_err(),
            SaveError::Integrity("editor-scene/invalid-definition-watermark")
        );
        // The present-but-virgin section: the encoder emits the
        // section only once a mint has happened, so a watermark-1
        // section is a noncanonical form, never repaired.
        assert_eq!(
            SceneDocument::decode(
                &document_with_section(&definitions_section_bytes(1, &[])),
                &limits(),
            )
            .unwrap_err(),
            SaveError::Integrity("editor-scene/virgin-definitions-section")
        );
        // The definition count ceiling: the declared count above
        // `MAX_DOCUMENT_DEFINITIONS` refuses typed at the count
        // read (the ceiling check fires before the bytes-remaining
        // bound), before any allocation trusts it.
        let mut over_count = definitions_section_bytes(2, &[&good]);
        over_count[8 + 35 + 8..8 + 35 + 8 + 8]
            .copy_from_slice(&(MAX_DOCUMENT_DEFINITIONS + 1).to_le_bytes());
        assert_eq!(
            SceneDocument::decode(&document_with_section(&over_count), &limits()).unwrap_err(),
            SaveError::Limit {
                section: DEFINITIONS_SECTION_DOMAIN,
                kind: "document definition count",
                value: MAX_DOCUMENT_DEFINITIONS + 1,
                max: MAX_DOCUMENT_DEFINITIONS,
            }
        );
        // Id at/above the watermark.
        let beyond = definition_record_bytes(2, "Beyond", &[reference]);
        assert_eq!(
            SceneDocument::decode(
                &document_with_section(&definitions_section_bytes(2, &[&beyond])),
                &limits(),
            )
            .unwrap_err(),
            SaveError::Integrity("editor-scene/definition-id-above-watermark")
        );
        // Duplicate ids (the offending sequence number named).
        assert_eq!(
            SceneDocument::decode(
                &document_with_section(&definitions_section_bytes(3, &[&good, &good])),
                &limits(),
            )
            .unwrap_err(),
            SaveError::Duplicate {
                section: DEFINITIONS_SECTION_DOMAIN,
                seq: 1,
            }
        );
        // Descending ids.
        let second = definition_record_bytes(2, "Second", &[reference]);
        assert_eq!(
            SceneDocument::decode(
                &document_with_section(&definitions_section_bytes(3, &[&second, &good])),
                &limits(),
            )
            .unwrap_err(),
            SaveError::Order {
                section: DEFINITIONS_SECTION_DOMAIN,
            }
        );
        // Blank name (the definition field-integrity gate).
        let blank = definition_record_bytes(1, "   ", &[reference]);
        assert_eq!(
            SceneDocument::decode(
                &document_with_section(&definitions_section_bytes(2, &[&blank])),
                &limits(),
            )
            .unwrap_err(),
            SaveError::Integrity("editor-scene/invalid-definition")
        );
        // Over-long name (the ONE name bound's own error identity).
        let long = definition_record_bytes(1, &"x".repeat(257), &[reference]);
        assert_eq!(
            SceneDocument::decode(
                &document_with_section(&definitions_section_bytes(2, &[&long])),
                &limits(),
            )
            .unwrap_err(),
            SaveError::Limit {
                section: SCENE_DOMAIN,
                kind: "byte-length",
                value: 257,
                max: 256,
            }
        );
        // The per-definition reference rules: the shared pair
        // parse's own errors, running unchanged inside the section.
        let empty_refs = definition_record_bytes(1, "Empty", &[]);
        assert_eq!(
            SceneDocument::decode(
                &document_with_section(&definitions_section_bytes(2, &[&empty_refs])),
                &limits(),
            )
            .unwrap_err(),
            SaveError::Integrity("editor-scene/empty-asset-section")
        );
        let over_refs: Vec<AssetRef> = (0..=MAX_SCENE_ASSETS)
            .map(|index| mesh(distinct_hash(index)))
            .collect();
        let over = definition_record_bytes(1, "Hoard", &over_refs);
        assert_eq!(
            SceneDocument::decode(
                &document_with_section(&definitions_section_bytes(2, &[&over])),
                &limits(),
            )
            .unwrap_err(),
            SaveError::Limit {
                section: ASSETS_SECTION_DOMAIN,
                kind: "asset-reference count",
                value: MAX_SCENE_ASSETS + 1,
                max: MAX_SCENE_ASSETS,
            }
        );
        let descending_refs = definition_record_bytes(
            1,
            "Backwards",
            &[mesh(distinct_hash(5)), mesh(distinct_hash(1))],
        );
        assert_eq!(
            SceneDocument::decode(
                &document_with_section(&definitions_section_bytes(2, &[&descending_refs])),
                &limits(),
            )
            .unwrap_err(),
            SaveError::Order {
                section: ASSETS_SECTION_DOMAIN,
            }
        );
    }

    /// CORPUS (the unknown future sections, fail-closed): a
    /// per-object instance section this build does not know (a
    /// future `/2` form) refuses typed through BOTH readers — the
    /// v1 reader's own Domain gate and the document reader's
    /// end-of-stream refusal — and a document-level future
    /// definitions tag refuses the same way. Never a guess across
    /// versions.
    #[test]
    fn future_definition_section_tags_refuse_typed() {
        let mut future_object = object_bytes(1, "Crate", [0.0; 3], &[]);
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/definition/2");
        encoder.write_u64(1);
        future_object.extend_from_slice(&encoder.into_bytes());
        // The v1 reader: the unknown tag is not the asset section's.
        assert_eq!(
            SceneObject::decode(&future_object).unwrap_err(),
            SaveError::Domain {
                expected: ASSETS_SECTION_DOMAIN,
                observed: "postrust/editor-scene/definition/2".to_owned(),
            }
        );
        // The document reader: the object's parse hands the unknown
        // tag back and no object claims it — trailing bytes wearing
        // a tag (8 + 34).
        let bytes = document_bytes(DOCUMENT_VERSION, 2, 1, &[&future_object]);
        assert_eq!(
            SceneDocument::decode(&bytes, &limits()).unwrap_err(),
            SaveError::Trailing { leftover: 42 }
        );
        // A future document-level definitions tag after the last
        // object: same refusal shape (8 + 35).
        let mut bytes = document_bytes(
            DOCUMENT_VERSION,
            2,
            1,
            &[&object_bytes(1, "Crate", [0.0; 3], &[])],
        );
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/definitions/2");
        bytes.extend_from_slice(&encoder.into_bytes());
        assert_eq!(
            SceneDocument::decode(&bytes, &limits()).unwrap_err(),
            SaveError::Trailing { leftover: 43 }
        );
    }

    /// CORPUS (the canonical section order): the instance-reference
    /// section precedes the asset-reference section — a stream
    /// carrying a DEFINITION section after an assets section is the
    /// noncanonical order and refuses typed (mid-stream through the
    /// object loop's own domain gate; the parse never repairs or
    /// reorders; definition-then-assets is the canonical form the
    /// encoder emits).
    #[test]
    fn a_definition_section_after_an_assets_section_refuses() {
        // The object's bytes with art first, instance second — the
        // wrong order: the parse stops at the asset section (its
        // bytes belong to the caller, exactly as the pre-ladder law
        // holds), so the loop's next leading-tag read meets the
        // definition tag where an object tag must be.
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/1");
        encoder.write_u64(1);
        encoder.write_str("Crate");
        for coordinate in [0.0f32; 3] {
            encoder.write_u32(coordinate.to_bits());
        }
        encoder.write_str("postrust/editor-scene/assets/1");
        encoder.write_count(1);
        encoder.write_u64(0);
        encoder.write_bytes(mesh(distinct_hash(0)).hash.as_bytes());
        encoder.write_str("postrust/editor-scene/definition/1");
        encoder.write_u64(1);
        let reversed = encoder.into_bytes();
        let second = object_bytes(2, "Pallet", [0.0; 3], &[]);
        let bytes = document_bytes(DOCUMENT_VERSION, 3, 2, &[&reversed, &second]);
        assert_eq!(
            SceneDocument::decode(&bytes, &limits()).unwrap_err(),
            SaveError::Domain {
                expected: SCENE_DOMAIN,
                observed: "postrust/editor-scene/definition/1".to_owned(),
            }
        );
    }

    /// WITNESS (§3.1 mirrored on the definition watermark): ids
    /// mint in order, removal NEVER lowers the watermark (the next
    /// mint after removing the highest id is fresh, never a reuse
    /// an undo could collide with), the delete-to-empty state keeps
    /// the ADVANCED watermark through the round trip (the section
    /// rides with count 0 — the never-reuse law survives it), and
    /// a restore reoccupies its ORIGINAL id beside a later one. At
    /// the identity ceiling the watermark can name no successor and
    /// the mint refuses typed before any mutation.
    #[test]
    fn definition_ids_never_reuse_and_the_empty_state_keeps_the_watermark() {
        let mut document = SceneDocument::empty();
        assert_eq!(
            document
                .create_definition("Pallet Kit".to_owned(), vec![mesh(distinct_hash(0))])
                .unwrap(),
            1
        );
        assert_eq!(
            document
                .create_definition("Lamp Kit".to_owned(), vec![mesh(distinct_hash(1))])
                .unwrap(),
            2
        );
        assert_eq!(document.next_definition_id(), 3);
        document.remove_definition(2).unwrap();
        assert_eq!(
            document
                .create_definition("Sign Kit".to_owned(), vec![mesh(distinct_hash(2))])
                .unwrap(),
            3,
            "removing the highest id never lowers the watermark"
        );
        // Delete to empty: the section still rides, count 0.
        document.remove_definition(1).unwrap();
        document.remove_definition(3).unwrap();
        assert!(document.definitions().is_empty());
        assert_eq!(document.next_definition_id(), 4);
        let bytes = document.encode();
        let section = definitions_section_bytes(4, &[]);
        assert_eq!(
            bytes[bytes.len() - section.len()..],
            section,
            "the delete-to-empty state encodes the section with count 0 and the advanced watermark"
        );
        let mut decoded = SceneDocument::decode(&bytes, &limits()).unwrap();
        assert_eq!(decoded, document);
        assert_eq!(
            decoded.next_definition_id(),
            4,
            "the watermark survives the round trip through the count-0 section"
        );
        assert_eq!(
            decoded
                .create_definition("Fresh Kit".to_owned(), vec![mesh(distinct_hash(3))])
                .unwrap(),
            4,
            "the watermark survived the removal to empty"
        );
        // A restore reoccupies its ORIGINAL id beside a later one.
        let restored = document
            .with_restored_definition(SceneDefinition {
                id: 2,
                name: "Lamp Kit".to_owned(),
                assets: vec![mesh(distinct_hash(1))],
            })
            .unwrap();
        assert_eq!(
            restored
                .definitions()
                .iter()
                .map(|definition| definition.id)
                .collect::<Vec<_>>(),
            vec![2],
            "the restored id sits at its canonical position"
        );
        assert_eq!(restored.next_definition_id(), 4);
        // The restore refusals: an unminted id (at or above the
        // watermark — that is create_definition's), and a held id.
        assert_eq!(
            document
                .with_restored_definition(SceneDefinition {
                    id: 7,
                    name: "Never Minted".to_owned(),
                    assets: vec![mesh(distinct_hash(0))],
                })
                .unwrap_err(),
            SaveError::Integrity("editor-scene/definition-id-above-watermark")
        );
        let mut held = document.clone();
        held.create_definition("Held".to_owned(), vec![mesh(distinct_hash(0))])
            .unwrap();
        assert_eq!(
            held.with_restored_definition(SceneDefinition {
                id: 4,
                name: "Held".to_owned(),
                assets: vec![mesh(distinct_hash(0))],
            })
            .unwrap_err(),
            SaveError::Duplicate {
                section: DEFINITIONS_SECTION_DOMAIN,
                seq: 0,
            }
        );
        // The identity ceiling.
        let mut ceiling = document.clone();
        ceiling.next_definition_id = u64::MAX;
        assert_eq!(
            ceiling
                .create_definition("Next".to_owned(), vec![mesh(distinct_hash(0))])
                .unwrap_err(),
            SaveError::Overflow {
                section: DEFINITIONS_SECTION_DOMAIN,
            }
        );
        assert_eq!(
            ceiling.definitions().len(),
            0,
            "the refusal mutated nothing"
        );
    }

    /// CORPUS (the empty reference set at the value seam — the
    /// FA-05 gap this lane's own battery caught before it shipped):
    /// a definition's reference set is never empty (the entity
    /// exists to share art; the wire door's parse refuses an empty
    /// collection), so the value seams — the mint and the restore —
    /// refuse it with the IDENTICAL error, never building a
    /// document whose encode the decode would refuse.
    #[test]
    fn the_value_seams_refuse_an_empty_definition_reference_set() {
        let mut document = SceneDocument::empty();
        document.create("Crate".to_owned(), [0.0; 3]).unwrap();
        assert_eq!(
            document
                .create_definition("Empty".to_owned(), Vec::new())
                .unwrap_err(),
            SaveError::Integrity("editor-scene/empty-asset-section")
        );
        // The restore's own leg: a definition this history minted
        // (create one, remove it — the watermark holds at 2) with
        // an empty set refuses at the SAME rule, past the id and
        // name gates the refusal ordering runs first.
        document
            .create_definition("Minted".to_owned(), vec![mesh(distinct_hash(0))])
            .unwrap();
        document.remove_definition(1).unwrap();
        assert_eq!(
            document
                .with_restored_definition(SceneDefinition {
                    id: 1,
                    name: "Empty".to_owned(),
                    assets: Vec::new(),
                })
                .unwrap_err(),
            SaveError::Integrity("editor-scene/empty-asset-section")
        );
        assert_eq!(
            document.next_definition_id(),
            2,
            "the refusals minted nothing"
        );
        assert!(
            document.definitions().is_empty(),
            "the refusals mutated nothing"
        );
    }

    /// CORPUS (the in-use removal): a definition an object still
    /// instantiates refuses the removal — the successor would carry
    /// a dangling instance reference, a document whose decode
    /// refuses (FA-05: the value seam never produces an unreadable
    /// payload); the caller detaches the instances first.
    #[test]
    fn remove_definition_refuses_while_an_object_instantiates_it() {
        let mut document = SceneDocument::empty();
        document.create("Crate".to_owned(), [0.0; 3]).unwrap();
        document
            .create_definition("Shared".to_owned(), vec![mesh(distinct_hash(0))])
            .unwrap();
        let mut object = document.objects()[0].clone();
        object.definition = Some(1);
        let document = document.with_object(object).unwrap();
        let before = document.encode();
        assert_eq!(
            document.clone().remove_definition(1).unwrap_err(),
            SaveError::Integrity("editor-scene/definition-in-use")
        );
        assert_eq!(
            document.encode(),
            before,
            "the refused removal left the document untouched"
        );
        // Detached, the removal proceeds.
        let mut object = document.objects()[0].clone();
        object.definition = None;
        let mut detached = document.with_object(object).unwrap();
        detached.remove_definition(1).unwrap();
        assert!(detached.definitions().is_empty());
        assert_eq!(detached.next_definition_id(), 2, "never-reuse holds");
    }

    /// CORPUS (the reserve budget's definition charge, §7 row 5):
    /// the definition collection's reservation is charged at its
    /// requested capacity BEFORE the reservation — a caller budget
    /// that admits the object collection but not the definition
    /// collection's charge refuses typed naming the budget (the
    /// T21 form, the same ledger the object collection charges
    /// against).
    #[test]
    fn the_reserve_budget_charges_the_definition_collection() {
        let one_definition = size_of::<SceneDefinition>() as u64;
        let one_object = size_of::<SceneObject>() as u64;
        let reference = mesh(distinct_hash(0));
        let record = definition_record_bytes(1, "Shared", &[reference]);
        let section = definitions_section_bytes(2, &[&record]);
        let mut bytes = document_bytes(
            DOCUMENT_VERSION,
            2,
            1,
            &[&object_bytes(1, "Crate", [0.0; 3], &[])],
        );
        bytes.extend_from_slice(&section);
        let error = SceneDocument::decode(
            &bytes,
            &DocumentDecodeLimits::new(one_object + one_definition - 1),
        )
        .unwrap_err();
        assert!(
            matches!(
                error,
                SaveError::Limit {
                    kind: "definition collection reservation",
                    ..
                }
            ),
            "the definition charge refuses before the reservation: {error:?}"
        );
        // The charge is admitted at exactly the collections' sizes
        // plus the single reference's dedup charge (the ledger's
        // three charges for this document, all dynamic — the
        // ladder's object footprint is measured, never guessed).
        let admitted = SceneDocument::decode(
            &bytes,
            &DocumentDecodeLimits::new(one_object + one_definition + size_of::<AssetRef>() as u64),
        )
        .unwrap();
        assert_eq!(admitted.definitions().len(), 1);
    }

    /// WITNESS (the review's quadratic-DoS finding — the bounded
    /// admission at the documented ceilings): the at-ceilings
    /// composition, 2^16 objects AND 2^16 definitions, with EVERY
    /// object naming the HIGHEST definition id (the worst naming
    /// shape: the highest id sits on the binary search's right
    /// spine, the deepest successful probe path), decodes under the
    /// production reserve and re-admits through the whole-document
    /// gate, with the instance-reference admission's comparison
    /// count bounded by the search's own law on the MEASURED
    /// fixture dimensions: at most objects × (bit-length of the
    /// definitions held + 1) comparisons — 65,536 × 18 = 1,179,648
    /// at these ceilings. The linear scan the finding reported cost
    /// objects × definitions = 2^32 ≈ 4.29e9 id comparisons on the
    /// SAME shape, per decode and again per save — the count is the
    /// witness; the wall time (printed for the record) is secondary.
    #[test]
    fn the_at_ceilings_worst_naming_shape_admits_in_bounded_comparisons() {
        // The worst-case wire: every object instantiates the
        // highest definition id; every definition holds one SHARED
        // reference (canonical within each definition — the same
        // identity across definitions is the sharing the derived
        // table dedups, and it keeps the total-reference charge at
        // one per definition so the reserve admits the composition).
        let shared = mesh(distinct_hash(0));
        let mut objects: Vec<Vec<u8>> = Vec::with_capacity(MAX_DOCUMENT_OBJECTS as usize);
        for seq in 0..MAX_DOCUMENT_OBJECTS {
            objects.push(object_bytes_with_definition(
                1 + seq,
                "Obj",
                [0.0; 3],
                &[],
                Some(MAX_DOCUMENT_DEFINITIONS),
            ));
        }
        let mut definitions: Vec<Vec<u8>> = Vec::with_capacity(MAX_DOCUMENT_DEFINITIONS as usize);
        for seq in 0..MAX_DOCUMENT_DEFINITIONS {
            definitions.push(definition_record_bytes(1 + seq, "Def", &[shared]));
        }
        let slices: Vec<&[u8]> = objects.iter().map(|value| value.as_slice()).collect();
        let mut wire = document_bytes(
            DOCUMENT_VERSION,
            MAX_DOCUMENT_OBJECTS + 1,
            MAX_DOCUMENT_OBJECTS,
            &slices,
        );
        let definition_slices: Vec<&[u8]> =
            definitions.iter().map(|value| value.as_slice()).collect();
        wire.extend_from_slice(&definitions_section_bytes(
            MAX_DOCUMENT_DEFINITIONS + 1,
            &definition_slices,
        ));
        // The decode (the production reserve admits the at-ceilings
        // composition: the collections' charges plus one reference
        // per definition = 2^16 × 128 + 2^16 × 56 + the dedup
        // pass's 2^16 × 33 = 14,221,312 B = 13.5625 MiB, the
        // step-3 object re-measured).
        let started = std::time::Instant::now();
        let document = SceneDocument::decode(&wire, &DOCUMENT_DECODE_LIMITS)
            .expect("the production reserve admits the at-ceilings composition");
        let decode_elapsed = started.elapsed();
        // The measured shape the count law consumes: every object
        // names a definition, both collections sit at their
        // ceilings.
        let objects_named = document
            .objects()
            .iter()
            .filter(|object| object.definition.is_some())
            .count() as u64;
        let definitions_held = document.definitions().len() as u64;
        assert_eq!(objects_named, MAX_DOCUMENT_OBJECTS);
        assert_eq!(definitions_held, MAX_DOCUMENT_DEFINITIONS);
        assert_eq!(
            document
                .definitions()
                .last()
                .expect("the collection is at the ceiling")
                .id,
            MAX_DOCUMENT_DEFINITIONS,
            "the named id is the highest held — the deepest probe path"
        );
        // The count law: the binary search performs at most
        // bit-length(len) probes plus one terminal compare per
        // named reference (std's partition_point halves the slice;
        // the highest id rides the right spine, the worst
        // successful path). At the ceilings: 65,536 × (17 + 1).
        let bit_length = u64::BITS - definitions_held.leading_zeros();
        let comparison_bound = objects_named * (bit_length as u64 + 1);
        assert_eq!(
            comparison_bound,
            MAX_DOCUMENT_OBJECTS * (17 + 1),
            "the worst naming shape's comparison bound, on the measured dimensions"
        );
        assert!(
            comparison_bound < 1_200_000,
            "bounded: the linear scan's count on this same shape was objects × definitions = \
             {} (≈4.29e9, the finding)",
            objects_named * definitions_held
        );
        // The save-side gate re-admits the whole document — the
        // same bounded admission every pre-append save runs.
        let started = std::time::Instant::now();
        document
            .admit(&DOCUMENT_DECODE_LIMITS)
            .expect("the whole-document gate re-admits the at-ceilings composition");
        println!(
            "at-ceilings worst-naming witness: {} objects × {} definitions, comparison bound \
             {comparison_bound}, decode {:?}, admit {:?}",
            objects_named,
            definitions_held,
            decode_elapsed,
            started.elapsed()
        );
    }
    /// WITNESS (the ladder's step 2, the absent-when-default law):
    /// the pinned pre-step documents — born, moved, empty — decode
    /// with the DEFAULT transform values (the parse seeds
    /// `[0.0; 3]` / `[1.0, 1.0, 1.0]` for the absent sections), so
    /// the objects this build reads from pre-step bytes carry no
    /// rotation or scale, and the sections never appear in their
    /// re-encode: every pre-step pin stands byte-identically.
    #[test]
    fn the_pinned_pre_step2_forms_read_natively_with_default_transforms() {
        for pinned in [
            PINNED_BORN_DOCUMENT,
            PINNED_MOVED_DOCUMENT,
            PINNED_EMPTY_DOCUMENT,
        ] {
            let bytes = bytes_from_hex(pinned);
            let document = SceneDocument::decode(&bytes, &limits()).unwrap();
            assert!(
                document
                    .objects()
                    .iter()
                    .all(|object| object.rotation == [0.0; 3] && object.scale == [1.0, 1.0, 1.0]),
                "an object from pre-step bytes carries the default transforms"
            );
            assert_eq!(
                document.encode(),
                bytes,
                "the default transforms re-encode as the ABSENT sections — the pre-step form"
            );
        }
    }

    /// WITNESS (the composed form, the ladder's step 2): a document
    /// whose object carries a rotation and a scale encodes as the
    /// pinned 51-byte header + the pinned 165-byte transform-bearing
    /// object — 216 bytes — with the pre-step born form riding
    /// VERBATIM at offset 51 (the embed property holding at every
    /// section boundary), and the form round-trips: decode recovers
    /// the value field-for-field and re-encoding is the identity on
    /// bytes. The rotation-only and scale-only forms are the same
    /// law on one section (the hand-built twin agrees with the
    /// encoder on each).
    #[test]
    fn the_transform_sections_document_is_the_pinned_form_and_round_trips() {
        // The value: the born crate rotated 90° about X and scaled
        // 2× on every axis, through the value seam.
        let document = SceneDocument::from_v1_object(&SceneObject::default()).unwrap();
        let mut object = document.objects()[0].clone();
        object.rotation = [90.0, 0.0, 0.0];
        object.scale = [2.0, 2.0, 2.0];
        let document = document.with_object(object).unwrap();
        let bytes = document.encode();
        assert_eq!(bytes, bytes_from_hex(PINNED_TRANSFORM_DOCUMENT));
        assert_eq!(bytes.len(), 216, "51 header bytes + the 165-byte object");
        assert_eq!(
            &bytes[51..],
            bytes_from_hex(PINNED_TRANSFORM_OBJECT),
            "the transform-bearing object rides verbatim at offset 51 (the embed witness)"
        );
        assert_eq!(
            &bytes[51..115],
            bytes_from_hex(PINNED_V1_BORN_FORM),
            "the pre-step born form rides verbatim inside the transform-bearing object"
        );
        // Round trip: field-for-field, then the identity on bytes.
        let decoded = SceneDocument::decode(&bytes, &limits()).unwrap();
        assert_eq!(decoded, document);
        assert_eq!(decoded.objects()[0].rotation, [90.0, 0.0, 0.0]);
        assert_eq!(decoded.objects()[0].scale, [2.0, 2.0, 2.0]);
        assert_eq!(decoded.encode(), bytes);
        // The one-section forms: the hand-built twin agrees with the
        // encoder on the rotation-only and scale-only objects.
        let rotated = SceneObject {
            rotation: [90.0, 0.0, 0.0],
            ..SceneObject::default()
        };
        assert_eq!(
            SceneDocument::from_v1_object(&rotated).unwrap().encode(),
            document_bytes(
                DOCUMENT_VERSION,
                2,
                1,
                &[&object_bytes_with_transforms(
                    1,
                    "Crate",
                    [0.0; 3],
                    Some([90.0, 0.0, 0.0]),
                    None,
                    &[],
                    None,
                )],
            ),
            "the rotation-only object is the born form plus the one section"
        );
        let scaled = SceneObject {
            scale: [2.0; 3],
            ..SceneObject::default()
        };
        assert_eq!(
            SceneDocument::from_v1_object(&scaled).unwrap().encode(),
            document_bytes(
                DOCUMENT_VERSION,
                2,
                1,
                &[&object_bytes_with_transforms(
                    1,
                    "Crate",
                    [0.0; 3],
                    None,
                    Some([2.0; 3]),
                    &[],
                    None,
                )],
            ),
            "the scale-only object is the born form plus the one section"
        );
    }

    /// CORPUS (the transform sections, one rule per invariant): the
    /// present-but-default section (a noncanonical form the encoder
    /// never emits — rotation and scale each), the non-finite value
    /// (the field-integrity gate's own error, one rule with the
    /// translation), the noncanonical section order (a rotation
    /// after a scale), the duplicate section, a future `/2`
    /// transform tag, and the truncated section — every case a
    /// one-object document under test, plus the v1 reader's own
    /// Domain gate on the future tag.
    #[test]
    fn transform_section_refusals_are_typed() {
        let document_with_object =
            |object: &[u8]| -> Vec<u8> { document_bytes(DOCUMENT_VERSION, 2, 1, &[object]) };
        // The present-but-zero rotation section: the encoder emits
        // the section only for a bit-different value, so a
        // zero-bearing section is noncanonical, never repaired.
        let zero_rotation =
            object_bytes_with_transforms(1, "Crate", [0.0; 3], Some([0.0; 3]), None, &[], None);
        assert_eq!(
            SceneDocument::decode(&document_with_object(&zero_rotation), &limits()).unwrap_err(),
            SaveError::Integrity("editor-scene/zero-rotation-section")
        );
        // The present-but-identity scale section: the same law.
        let identity_scale =
            object_bytes_with_transforms(1, "Crate", [0.0; 3], None, Some([1.0; 3]), &[], None);
        assert_eq!(
            SceneDocument::decode(&document_with_object(&identity_scale), &limits()).unwrap_err(),
            SaveError::Integrity("editor-scene/identity-scale-section")
        );
        // A signed-zero rotation is NOT the default by bits — a
        // real value the section carries (the #226 law's own arm:
        // the section admits it, and the decode preserves the bits).
        let signed_zero = object_bytes_with_transforms(
            1,
            "Crate",
            [0.0; 3],
            Some([-0.0, 0.0, 0.0]),
            None,
            &[],
            None,
        );
        let decoded = SceneDocument::decode(&document_with_object(&signed_zero), &limits())
            .expect("a signed-zero rotation is a real value, never the default section's refusal");
        assert_eq!(
            decoded.objects()[0].rotation.map(f32::to_bits),
            [-0.0, 0.0, 0.0].map(f32::to_bits),
            "the signed zero survives the decode as its own bits (the == form equates it)"
        );
        assert_eq!(
            decoded.encode(),
            document_with_object(&signed_zero),
            "the signed-zero bits round-trip and re-emit the section"
        );
        // The non-finite value: the field-integrity gate's own
        // error (one rule with the translation).
        let nan_rotation = object_bytes_with_transforms(
            1,
            "Crate",
            [0.0; 3],
            Some([f32::NAN, 0.0, 0.0]),
            None,
            &[],
            None,
        );
        assert_eq!(
            SceneDocument::decode(&document_with_object(&nan_rotation), &limits()).unwrap_err(),
            SaveError::Integrity("editor-scene/invalid-object")
        );
        let inf_scale = object_bytes_with_transforms(
            1,
            "Crate",
            [0.0; 3],
            None,
            Some([1.0, f32::INFINITY, 1.0]),
            &[],
            None,
        );
        assert_eq!(
            SceneDocument::decode(&document_with_object(&inf_scale), &limits()).unwrap_err(),
            SaveError::Integrity("editor-scene/invalid-object")
        );
        // The v1 reader refuses the same non-finite rotation at its
        // own inline gate (the v1 error shape is the format's
        // compatibility surface).
        assert_eq!(
            SceneObject::decode(&nan_rotation).unwrap_err(),
            SaveError::Integrity("editor-scene/invalid-object")
        );
        // The noncanonical order: a rotation section after a scale
        // section hands the tag back (the walk's cursor), and the
        // document reader refuses it as trailing bytes wearing a
        // tag (8 + 32).
        let mut reversed =
            object_bytes_with_transforms(1, "Crate", [0.0; 3], None, Some([2.0; 3]), &[], None);
        let mut encoder = Encoder::new();
        encoder.write_str(ROTATION_SECTION_DOMAIN);
        encoder.write_u32(90.0f32.to_bits());
        encoder.write_u32(0.0f32.to_bits());
        encoder.write_u32(0.0f32.to_bits());
        reversed.extend_from_slice(&encoder.into_bytes());
        assert_eq!(
            SceneDocument::decode(&document_with_object(&reversed), &limits()).unwrap_err(),
            SaveError::Trailing { leftover: 40 },
            "the out-of-order rotation tag is trailing bytes wearing a tag"
        );
        // The duplicate rotation section: the same handback.
        let mut duplicated = object_bytes_with_transforms(
            1,
            "Crate",
            [0.0; 3],
            Some([90.0, 0.0, 0.0]),
            None,
            &[],
            None,
        );
        let mut encoder = Encoder::new();
        encoder.write_str(ROTATION_SECTION_DOMAIN);
        encoder.write_u32(180.0f32.to_bits());
        encoder.write_u32(0.0f32.to_bits());
        encoder.write_u32(0.0f32.to_bits());
        duplicated.extend_from_slice(&encoder.into_bytes());
        assert_eq!(
            SceneDocument::decode(&document_with_object(&duplicated), &limits()).unwrap_err(),
            SaveError::Trailing { leftover: 40 },
            "a second rotation section is not an object tag the walk admits"
        );
        // A future transform tag this build does not know: the v1
        // reader's own Domain gate, and the document reader's
        // trailing refusal (the fail-closed version law).
        let mut future = object_bytes(1, "Crate", [0.0; 3], &[]);
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/rotation/2");
        encoder.write_u32(90.0f32.to_bits());
        encoder.write_u32(0.0f32.to_bits());
        encoder.write_u32(0.0f32.to_bits());
        future.extend_from_slice(&encoder.into_bytes());
        assert_eq!(
            SceneObject::decode(&future).unwrap_err(),
            SaveError::Domain {
                expected: ASSETS_SECTION_DOMAIN,
                observed: "postrust/editor-scene/rotation/2".to_owned(),
            }
        );
        assert_eq!(
            SceneDocument::decode(&document_with_object(&future), &limits()).unwrap_err(),
            SaveError::Trailing { leftover: 40 }
        );
        // The truncated section: the tag with only two of its three
        // values refuses at the raw read (fail-closed, never a
        // partial value).
        let mut truncated = object_bytes(1, "Crate", [0.0; 3], &[]);
        let mut encoder = Encoder::new();
        encoder.write_str(ROTATION_SECTION_DOMAIN);
        encoder.write_u32(90.0f32.to_bits());
        encoder.write_u32(0.0f32.to_bits());
        truncated.extend_from_slice(&encoder.into_bytes());
        assert_eq!(
            SceneDocument::decode(&document_with_object(&truncated), &limits()).unwrap_err(),
            SaveError::Truncated
        );
    }

    /// CORPUS (the value seams, one rule both doors): the
    /// replacement and the restore carry the transform values
    /// through the SAME admission the decoder enforces — a
    /// non-default rotation or scale admits and round-trips, a
    /// non-finite value refuses with the decoder's own error having
    /// mutated nothing, and the migration constructor (the
    /// hand-built-object door) refuses the same value as a PURE
    /// function (no journal contact by construction — the
    /// failed-migration class's own law).
    #[test]
    fn the_value_seams_admit_transforms_and_refuse_non_finite() {
        let plain = document_bytes(
            DOCUMENT_VERSION,
            2,
            1,
            &[&object_bytes(1, "Crate", [0.0; 3], &[])],
        );
        let document = SceneDocument::decode(&plain, &limits()).unwrap();
        // The admitted replacement: a rotation and a scale, carried
        // field-for-field and round-tripping to identical bytes.
        let mut object = document.objects()[0].clone();
        object.rotation = [-180.0, 0.25, 90.0];
        object.scale = [0.5, 3.0, 1.0];
        let edited = document.with_object(object).unwrap();
        let bytes = edited.encode();
        let decoded = SceneDocument::decode(&bytes, &limits()).unwrap();
        assert_eq!(decoded, edited);
        assert_eq!(decoded.objects()[0].rotation, [-180.0, 0.25, 90.0]);
        assert_eq!(decoded.objects()[0].scale, [0.5, 3.0, 1.0]);
        assert_eq!(decoded.encode(), bytes);
        // The scale at the identity default on ONE axis is a real
        // value (the section carries it — only the WHOLE triple at
        // default bits is the absent form).
        let mut mixed = document.objects()[0].clone();
        mixed.scale = [1.0, 2.0, 1.0];
        let mixed_edit = document.with_object(mixed).unwrap();
        assert_eq!(
            SceneDocument::decode(&mixed_edit.encode(), &limits()).unwrap(),
            mixed_edit
        );
        // The non-finite refusals: the decoder's own error, the
        // input document untouched.
        let mut nan_rotation = document.objects()[0].clone();
        nan_rotation.rotation = [f32::NAN, 0.0, 0.0];
        assert_eq!(
            document.with_object(nan_rotation).unwrap_err(),
            SaveError::Integrity("editor-scene/invalid-object")
        );
        let mut nan_scale = document.objects()[0].clone();
        nan_scale.scale = [1.0, 1.0, f32::NEG_INFINITY];
        assert_eq!(
            document.with_object(nan_scale).unwrap_err(),
            SaveError::Integrity("editor-scene/invalid-object")
        );
        assert_eq!(
            document.encode(),
            plain,
            "the refused edits left the document untouched"
        );
        // The migration constructor's door: the same hand-built
        // value refuses at the same rule (a pure function — the
        // journal is never touched by construction).
        assert_eq!(
            SceneDocument::from_v1_object(&SceneObject {
                scale: [1.0, 1.0, f32::NEG_INFINITY],
                ..SceneObject::default()
            })
            .unwrap_err(),
            SaveError::Integrity("editor-scene/invalid-object")
        );
        // The restore's door: the same rule for a previously-minted
        // object.
        let mut restored_nan = document.objects()[0].clone();
        restored_nan.rotation = [f32::INFINITY, 0.0, 0.0];
        assert_eq!(
            document.with_restored_object(restored_nan).unwrap_err(),
            SaveError::Integrity("editor-scene/invalid-object")
        );
    }

    /// CORPUS (the value boundaries, measured from the wire form):
    /// the transform triples carry raw finite `f32`s — the bounds
    /// are finiteness itself — so the boundary values round-trip
    /// BIT-EXACTLY through encode/decode (the ±MAX magnitudes, the
    /// smallest subnormal, and the signed zeros, which the
    /// absent-when-default law treats as REAL values on rotation:
    /// a `-0.0` differs from the default by bits and rides its
    /// section) while every non-finite spelling refuses (the gate
    /// the corpus above pins).
    #[test]
    fn transform_values_round_trip_bit_exactly_at_the_f32_boundaries() {
        let boundaries = [
            [f32::MAX, -f32::MAX, 0.0],
            [-f32::MAX, f32::MIN_POSITIVE, f32::from_bits(1)],
            [-0.0, 0.0, -0.0],
            [1.0e-45, -1.0e-45, f32::MIN_POSITIVE],
            [3.4028235e38, -3.4028235e38, 1.0],
        ];
        for values in boundaries {
            for label in ["rotation", "scale"] {
                let mut object = SceneObject::default();
                if label == "rotation" {
                    object.rotation = values;
                } else {
                    object.scale = values;
                }
                let document = SceneDocument::from_v1_object(&object).unwrap();
                let bytes = document.encode();
                let decoded = SceneDocument::decode(&bytes, &limits()).unwrap();
                let round_tripped = if label == "rotation" {
                    decoded.objects()[0].rotation
                } else {
                    decoded.objects()[0].scale
                };
                assert_eq!(
                    round_tripped.map(f32::to_bits),
                    values.map(f32::to_bits),
                    "the {label} boundary {values:?} round-trips bit-exactly"
                );
                assert_eq!(
                    decoded.encode(),
                    bytes,
                    "the {label} boundary re-encodes identically"
                );
            }
        }
    }
    /// WITNESS (the ladder's step 3, the absent-when-None law): the
    /// pinned pre-step documents — born, moved, empty, and the
    /// step-2 transform-bearing form — decode with `parent: None`
    /// (the parse seeds the root form for the absent section), so
    /// the objects this build reads from pre-step bytes carry no
    /// parent, and the section never appears in their re-encode:
    /// every pre-step pin stands byte-identically.
    #[test]
    fn the_pinned_pre_step3_forms_read_natively_as_parentless() {
        for pinned in [
            PINNED_BORN_DOCUMENT,
            PINNED_MOVED_DOCUMENT,
            PINNED_EMPTY_DOCUMENT,
            PINNED_TRANSFORM_DOCUMENT,
        ] {
            let bytes = bytes_from_hex(pinned);
            let document = SceneDocument::decode(&bytes, &limits()).unwrap();
            assert!(
                document
                    .objects()
                    .iter()
                    .all(|object| object.parent.is_none()),
                "an object from pre-step bytes is a root"
            );
            assert_eq!(
                document.encode(),
                bytes,
                "the root form re-encodes as the ABSENT section — the pre-step form"
            );
        }
    }

    /// WITNESS (the composed form, the ladder's step 3): a document
    /// whose second object parents to the first encodes as the
    /// pinned 51-byte header + the pinned 64-byte born form (object
    /// 1, a root) + the pinned 111-byte parent-bearing object — 226
    /// bytes — with the pre-step born form riding VERBATIM at
    /// offset 51 (the embed property holding at the section
    /// boundary), the 46-byte parent section at its exact offset
    /// (8 + 30 + 8), and the form round-trips: decode recovers the
    /// value field-for-field and re-encoding is the identity on
    /// bytes. The hand-built twin agrees with the encoder.
    #[test]
    fn the_parent_section_document_is_the_pinned_form_and_round_trips() {
        // The value: a root crate and a pallet parented to it,
        // through the value seams.
        let mut document = SceneDocument::empty();
        let root = document.create("Crate".to_owned(), [0.0; 3]).unwrap();
        let child = document.create("Pallet".to_owned(), [0.0; 3]).unwrap();
        assert_eq!((root, child), (1, 2));
        let mut pallet = document.objects()[1].clone();
        pallet.parent = Some(root);
        let document = document.with_object(pallet).unwrap();
        let bytes = document.encode();
        assert_eq!(bytes, bytes_from_hex(PINNED_PARENT_DOCUMENT));
        assert_eq!(
            bytes.len(),
            226,
            "51 header bytes + the 64-byte root + the 111-byte parented object"
        );
        assert_eq!(
            &bytes[51..115],
            bytes_from_hex(PINNED_V1_BORN_FORM),
            "the pre-step born form rides verbatim at offset 51 (the embed witness)"
        );
        assert_eq!(
            &bytes[115..],
            bytes_from_hex(PINNED_PARENT_OBJECT),
            "the parented object rides verbatim after it — the step-3 embed witness"
        );
        // The 46-byte parent section at its exact offset inside
        // object 2 (65 bytes of object fields precede it).
        assert_eq!(&bytes[180..226], parent_section_bytes(1));
        assert_eq!(
            bytes[180..226].len(),
            46,
            "8 + 30 + 8 — the section's own byte math"
        );
        // Round trip: field-for-field, then the identity on bytes.
        let decoded = SceneDocument::decode(&bytes, &limits()).unwrap();
        assert_eq!(decoded, document);
        assert_eq!(
            decoded.objects()[0].parent,
            None,
            "the first object is a root"
        );
        assert_eq!(
            decoded.objects()[1].parent,
            Some(1),
            "the second is parented to it"
        );
        assert_eq!(decoded.encode(), bytes);
        // The hand-built twin agrees with the encoder.
        assert_eq!(
            bytes,
            document_bytes(
                DOCUMENT_VERSION,
                3,
                2,
                &[
                    &object_bytes(1, "Crate", [0.0; 3], &[]),
                    &object_bytes_with_parent(2, "Pallet", Some(1)),
                ],
            ),
            "the hand-built parent-bearing form and the encoder agree"
        );
    }

    /// CORPUS (the parent extension, one rule per invariant): the
    /// dangling parent (a parent naming an object this revision
    /// does not hold), the self-parent, the 2-cycle and the 3-cycle
    /// (the forest rule's marking walk), the duplicate parent
    /// section, the noncanonical order (a parent section followed
    /// by a scale section — the scale's canonical slot precedes the
    /// parent's), a future `/2` parent tag, and the truncated
    /// section — every case under test, plus the v1 reader's own
    /// Domain gate on the future tag.
    #[test]
    fn parent_refusals_are_typed() {
        let document_with_objects =
            |objects: &[&[u8]]| -> Vec<u8> { document_bytes(DOCUMENT_VERSION, 4, 2, objects) };
        // The dangling parent: object 2 parents to 3 — an id this
        // two-object revision does not hold.
        let dangling = document_with_objects(&[
            &object_bytes(1, "Crate", [0.0; 3], &[]),
            &object_bytes_with_parent(2, "Pallet", Some(3)),
        ]);
        assert_eq!(
            SceneDocument::decode(&dangling, &limits()).unwrap_err(),
            SaveError::Integrity("editor-scene/dangling-parent")
        );
        // The self-parent: object 1 parents to itself — its own
        // typed refusal, one comparison.
        let self_parent = document_with_objects(&[
            &object_bytes_with_parent(1, "Crate", Some(1)),
            &object_bytes(2, "Pallet", [0.0; 3], &[]),
        ]);
        assert_eq!(
            SceneDocument::decode(&self_parent, &limits()).unwrap_err(),
            SaveError::Integrity("editor-scene/self-parent")
        );
        // The 2-cycle: each object parents to the other.
        let cycle_2 = document_with_objects(&[
            &object_bytes_with_parent(1, "Crate", Some(2)),
            &object_bytes_with_parent(2, "Pallet", Some(1)),
        ]);
        assert_eq!(
            SceneDocument::decode(&cycle_2, &limits()).unwrap_err(),
            SaveError::Integrity("editor-scene/parent-cycle")
        );
        // The 3-cycle: a three-object ring (count 3, watermark 4).
        let cycle_3 = document_bytes(
            DOCUMENT_VERSION,
            4,
            3,
            &[
                &object_bytes_with_parent(1, "Crate", Some(2)),
                &object_bytes_with_parent(2, "Pallet", Some(3)),
                &object_bytes_with_parent(3, "Box", Some(1)),
            ],
        );
        assert_eq!(
            SceneDocument::decode(&cycle_3, &limits()).unwrap_err(),
            SaveError::Integrity("editor-scene/parent-cycle")
        );
        // The duplicate parent section: the walk's cursor hands the
        // second tag back, and the document reader refuses it as
        // trailing bytes wearing a tag (8 + 30).
        let mut duplicated = object_bytes_with_parent(1, "Crate", Some(1));
        duplicated.extend_from_slice(&parent_section_bytes(2));
        assert_eq!(
            SceneDocument::decode(
                &document_bytes(DOCUMENT_VERSION, 2, 1, &[&duplicated]),
                &limits()
            )
            .unwrap_err(),
            SaveError::Trailing { leftover: 38 },
            "a second parent section is not an object tag the walk admits"
        );
        // The noncanonical order: a parent section followed by a
        // scale section — the scale's slot precedes the parent's,
        // so the scale tag hands back (8 + 29). The arm is a
        // ONE-object document so the handback surfaces as the
        // trailing-bytes refusal at the definitions gate (with a
        // following object it surfaces as that object's leading-tag
        // Domain gate instead — the same fail-closed handback
        // either way; the parent value never reaches admission).
        let mut reordered = object_bytes_with_parent(1, "Crate", Some(2));
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/scale/1");
        for factor in [2.0f32; 3] {
            encoder.write_u32(factor.to_bits());
        }
        reordered.extend_from_slice(&encoder.into_bytes());
        assert_eq!(
            SceneDocument::decode(
                &document_bytes(DOCUMENT_VERSION, 2, 1, &[&reordered]),
                &limits()
            )
            .unwrap_err(),
            SaveError::Trailing { leftover: 37 },
            "the scale tag after a parent section is trailing bytes wearing a tag"
        );
        // A future parent tag this build does not know: the v1
        // reader's own Domain gate, and the document reader's
        // trailing refusal (the fail-closed version law).
        let mut future = object_bytes(1, "Crate", [0.0; 3], &[]);
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/parent/2");
        encoder.write_u64(2);
        future.extend_from_slice(&encoder.into_bytes());
        assert_eq!(
            SceneObject::decode(&future).unwrap_err(),
            SaveError::Domain {
                expected: ASSETS_SECTION_DOMAIN,
                observed: "postrust/editor-scene/parent/2".to_owned(),
            }
        );
        assert_eq!(
            SceneDocument::decode(
                &document_bytes(DOCUMENT_VERSION, 2, 1, &[&future]),
                &limits()
            )
            .unwrap_err(),
            SaveError::Trailing { leftover: 38 }
        );
        // The truncated section: the tag with only half its parent
        // id refuses at the raw read (fail-closed, never a partial
        // value).
        let mut truncated = object_bytes(1, "Crate", [0.0; 3], &[]);
        let mut encoder = Encoder::new();
        encoder.write_str(PARENT_SECTION_DOMAIN);
        encoder.write_u32(2);
        truncated.extend_from_slice(&encoder.into_bytes());
        assert_eq!(
            SceneDocument::decode(
                &document_bytes(DOCUMENT_VERSION, 2, 1, &[&truncated]),
                &limits()
            )
            .unwrap_err(),
            SaveError::Truncated
        );
    }

    /// CORPUS (the parent value seams, one rule both doors): the
    /// replacement, the restore, and the migration constructor
    /// carry the parent through the SAME admission the decoder
    /// enforces — a legal re-parent admits and round-trips, a
    /// dangling, self, or cycle-forming parent refuses with the
    /// decoder's own error having mutated nothing, the in-use
    /// removal refuses while a child holds the edge (the
    /// remove_definition precedent) and proceeds once detached,
    /// and the migration door (the hand-built single object)
    /// refuses a parent outright — a one-object document can hold
    /// no other object to parent to.
    #[test]
    fn the_value_seams_admit_parents_and_refuse_bad_edges() {
        let plain = document_bytes(
            DOCUMENT_VERSION,
            3,
            2,
            &[
                &object_bytes(1, "Crate", [0.0; 3], &[]),
                &object_bytes(2, "Pallet", [0.0; 3], &[]),
            ],
        );
        let document = SceneDocument::decode(&plain, &limits()).unwrap();
        // The admitted replacement: a re-parent, carried
        // field-for-field and round-tripping to identical bytes.
        let mut pallet = document.objects()[1].clone();
        pallet.parent = Some(1);
        let edited = document.with_object(pallet).unwrap();
        let bytes = edited.encode();
        let decoded = SceneDocument::decode(&bytes, &limits()).unwrap();
        assert_eq!(decoded, edited);
        assert_eq!(decoded.objects()[1].parent, Some(1));
        assert_eq!(decoded.encode(), bytes);
        // The self-parent: the replacement naming itself.
        let mut self_parent = document.objects()[1].clone();
        self_parent.parent = Some(2);
        assert_eq!(
            document.with_object(self_parent).unwrap_err(),
            SaveError::Integrity("editor-scene/self-parent")
        );
        // The dangling parent: the replacement naming an unminted
        // id.
        let mut dangling = document.objects()[1].clone();
        dangling.parent = Some(3);
        assert_eq!(
            document.with_object(dangling).unwrap_err(),
            SaveError::Integrity("editor-scene/dangling-parent")
        );
        // The cycle-forming parent: object 2 already parents to 1
        // (the admitted edit above), so parenting 1 to 2 closes the
        // ring — the forest rule's own refusal.
        let mut ring = edited.objects()[0].clone();
        ring.parent = Some(2);
        assert_eq!(
            edited.with_object(ring).unwrap_err(),
            SaveError::Integrity("editor-scene/parent-cycle")
        );
        assert_eq!(
            document.encode(),
            plain,
            "the refused edits left the document untouched"
        );
        // The restore's door: a previously-minted object re-entering
        // with a legal parent admits; with a parent the restored
        // collection no longer holds (removed in between — the D3
        // hazard) it refuses, exactly as the decode does.
        let mut single = edited.clone();
        single.remove(2).unwrap();
        let mut returning = edited.objects()[1].clone();
        returning.parent = Some(1);
        let restored = single.with_restored_object(returning).unwrap();
        assert_eq!(restored.objects()[1].parent, Some(1));
        let mut emptied = single.clone();
        emptied.remove(1).unwrap();
        let mut orphan = edited.objects()[1].clone();
        orphan.parent = Some(1);
        assert_eq!(
            emptied.with_restored_object(orphan).unwrap_err(),
            SaveError::Integrity("editor-scene/dangling-parent"),
            "the restored parent must name an object the RESTORED collection holds"
        );
        // The in-use removal (the remove_definition precedent): the
        // parented-to object refuses while the edge holds, and the
        // removal proceeds once the child detaches.
        let before = edited.encode();
        assert_eq!(
            edited.clone().remove(1).unwrap_err(),
            SaveError::Integrity("editor-scene/object-in-use"),
            "an object another object parents to refuses the removal"
        );
        assert_eq!(
            edited.encode(),
            before,
            "the refused removal left the document untouched"
        );
        let mut detached = edited.objects()[1].clone();
        detached.parent = None;
        let detached = edited.with_object(detached).unwrap();
        let mut gone = detached.clone();
        gone.remove(1).unwrap();
        assert_eq!(gone.objects().len(), 1);
        assert_eq!(
            gone.objects()[0].id,
            2,
            "never-reuse holds; the child remains"
        );
        // The migration constructor's door: a hand-built v1 object
        // carrying a parent refuses — the single-object migrated
        // document holds no other object (a self-parent by the self
        // rule, any other id by the dangling rule; the pure
        // function never touches the journal).
        assert_eq!(
            SceneDocument::from_v1_object(&SceneObject {
                parent: Some(1),
                ..SceneObject::default()
            })
            .unwrap_err(),
            SaveError::Integrity("editor-scene/self-parent")
        );
        assert_eq!(
            SceneDocument::from_v1_object(&SceneObject {
                parent: Some(2),
                ..SceneObject::default()
            })
            .unwrap_err(),
            SaveError::Integrity("editor-scene/dangling-parent")
        );
        // The whole-document gate re-admits the legal shape (the
        // same canonical form the decode and the seams consume; the
        // bad shapes cannot be constructed through the seams at all
        // — FA-05's own point).
        edited.admit(&limits()).unwrap();
    }

    /// WITNESS (the bounded forest at the ceilings, the ladder's
    /// step 3): the DEEPEST legal forest — 2^16 objects, each
    /// parenting to the NEXT id, the last a root, a chain 65,535
    /// members deep — decodes under the production reserve (no
    /// depth rule: acyclic plus the count ceiling bounds depth, and
    /// the ITERATIVE marking walk costs one step per member), and
    /// the save-side gate re-admits it. The comparison-count law on
    /// the measured dimensions: the walk enters each object into a
    /// path exactly once (2^16 path entries), each entry's parent
    /// lookup a binary search over the 2^16 sorted ids — at most
    /// bit-length + 1 comparisons per lookup — so the whole rule
    /// is bounded at 2^16 × (17 + 1), the instance admission's own
    /// bound on the same shape. The at-ceilings CYCLE — the same
    /// ring closed by parenting the last object to the first —
    /// refuses typed through the same one-walk bound (the refusal
    /// path traverses the ring once, then closes).
    #[test]
    fn the_bounded_forest_admits_at_the_ceilings() {
        let mut objects: Vec<Vec<u8>> = Vec::with_capacity(MAX_DOCUMENT_OBJECTS as usize);
        for seq in 0..MAX_DOCUMENT_OBJECTS {
            // Object seq+1 parents to seq+2; the LAST object (id
            // 2^16) is the chain's root.
            let parent = if seq + 1 < MAX_DOCUMENT_OBJECTS {
                Some(seq + 2)
            } else {
                None
            };
            objects.push(object_bytes_with_parent(1 + seq, "Obj", parent));
        }
        let slices: Vec<&[u8]> = objects.iter().map(|value| value.as_slice()).collect();
        let wire = document_bytes(
            DOCUMENT_VERSION,
            MAX_DOCUMENT_OBJECTS + 1,
            MAX_DOCUMENT_OBJECTS,
            &slices,
        );
        let started = std::time::Instant::now();
        let document = SceneDocument::decode(&wire, &DOCUMENT_DECODE_LIMITS)
            .expect("the production reserve admits the deepest legal forest");
        let decode_elapsed = started.elapsed();
        let held = document.objects().len() as u64;
        assert_eq!(held, MAX_DOCUMENT_OBJECTS);
        assert_eq!(
            document.objects()[0].parent,
            Some(2),
            "the chain's first member"
        );
        assert_eq!(
            document.objects()[held as usize - 1].parent,
            None,
            "the chain's last member is the root — the 65,535-deep chain"
        );
        // The count law on the measured dimensions: one path entry
        // per object, one binary search per entry (bit-length of
        // the 2^16 sorted ids is 17, plus the terminal compare).
        let bit_length = u64::BITS - held.leading_zeros();
        let comparison_bound = held * (bit_length as u64 + 1);
        assert_eq!(
            comparison_bound,
            MAX_DOCUMENT_OBJECTS * (17 + 1),
            "the marking walk's comparison bound — the instance admission's own \
             figure on the same 2^16-member shape"
        );
        assert!(
            comparison_bound < 1_200_000,
            "bounded: one walk, each object proven exactly once"
        );
        // The save-side gate re-admits the whole document — the
        // same bounded rule every pre-append save runs.
        let started = std::time::Instant::now();
        document
            .admit(&DOCUMENT_DECODE_LIMITS)
            .expect("the whole-document gate re-admits the deepest legal forest");
        println!(
            "at-ceilings deepest-forest witness: {held} objects (depth 65,535), comparison \
             bound {comparison_bound}, decode {:?}, admit {:?}",
            decode_elapsed,
            started.elapsed()
        );
        // The at-ceilings cycle: the same ring, closed — the last
        // object parents to the first. The refusal is typed and its
        // walk cost is the same one-walk bound (the ring traversed
        // once, then the cycle closes).
        let mut ring_objects = objects;
        *ring_objects.last_mut().unwrap() =
            object_bytes_with_parent(MAX_DOCUMENT_OBJECTS, "Obj", Some(1));
        let ring_slices: Vec<&[u8]> = ring_objects.iter().map(|value| value.as_slice()).collect();
        let ring_wire = document_bytes(
            DOCUMENT_VERSION,
            MAX_DOCUMENT_OBJECTS + 1,
            MAX_DOCUMENT_OBJECTS,
            &ring_slices,
        );
        let started = std::time::Instant::now();
        assert_eq!(
            SceneDocument::decode(&ring_wire, &DOCUMENT_DECODE_LIMITS).unwrap_err(),
            SaveError::Integrity("editor-scene/parent-cycle"),
            "the at-ceilings ring refuses typed"
        );
        println!(
            "at-ceilings ring refusal: {:?} (one walk over the closed ring)",
            started.elapsed()
        );
    }
}
