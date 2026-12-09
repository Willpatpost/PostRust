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
//! IDENTITY (§3.1): ids are positive, unique within a revision,
//! and allocated from the persisted `next_id` watermark (mint,
//! then advance) — O(1) allocation with no history scan, and
//! never-reuse by construction: removing an object never lowers
//! the watermark, so a later create cannot collide with an object
//! an undo may restore. Every decoded object id is below the
//! watermark; a zero watermark names no future valid id and
//! refuses typed.
//!
//! BOUNDED DECODE (§7): the fixed budgets are contract constants —
//! `MAX_DOCUMENT_OBJECTS` at the count field, the v1 name and
//! per-object reference caps inherited verbatim through the shared
//! parse, `MAX_DOCUMENT_ASSETS` on the derived asset-union — and
//! the decode RESERVE is a mandatory caller budget (the T21 form:
//! every document-level transient charged at its requested
//! capacity BEFORE the allocation trusts it, refused typed as
//! [`SaveError::Limit`] naming the budget; there is no
//! `u64::MAX` default anywhere — the F-24 lesson applied to this
//! anchor from day one).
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
    AssetRef, MAX_OBJECT_NAME_BYTES, SCENE_DOCUMENT_DOMAIN, SCENE_DOMAIN, SceneObject,
    admit_reference_count, admit_reference_step,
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

// (R2-D0 D1, 2026-12-04) `new` has no production caller at D1 by
// design: it is the composition-boundary constructor — the D2
// service fold owns the production reserve number and is its
// caller (every limit in the D1 battery is constructed explicitly
// through it). The allow fires in non-test builds only (the F-20
// shape); when D2 wires the boundary the attribute goes and the
// compiler speaks again.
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

/// The object-field integrity gate (§2.1 rows 5b–5d): a positive
/// id, a non-blank name, a finite translation — the decoder's own
/// `editor-scene/invalid-object` refusal, verbatim.
fn admit_fields(id: u64, name: &str, translation: &[f32; 3]) -> Result<(), SaveError> {
    if id == 0 || name.trim().is_empty() || !translation.iter().all(|v| v.is_finite()) {
        return Err(SaveError::Integrity("editor-scene/invalid-object"));
    }
    Ok(())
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
/// an explicit reserve: the object-count ceiling and the TWO T21
/// reserve charges the decode's own ledger runs (the object
/// collection and the asset-union dedup pass, each charged at its
/// requested capacity) — the same arithmetic, one canonical form
/// both the decode and the value seams consume. Pure arithmetic:
/// no allocation. The dedup-pass charge is the review's blocker-2
/// blind spot made good — a heavily-shared document whose UNION is
/// small but whose TOTAL reference count exceeds the reserve is a
/// payload the production decode refuses, so the admission refuses
/// it too (FA-05: a legal identity never carries an unreadable
/// payload).
fn admit_collection_budgets(
    object_count: u64,
    total_references: u64,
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
    let mut reserved = 0;
    charge_reserve(
        object_count * size_of::<SceneObject>() as u64,
        "object collection reservation",
        limits,
        &mut reserved,
    )?;
    charge_reserve(
        total_references * size_of::<AssetRef>() as u64,
        "asset union dedup pass reservation",
        limits,
        &mut reserved,
    )?;
    Ok(())
}

/// The derived-union ceiling (§7 row 4) — the exact dedup pass
/// ONLY when the total reference count exceeds the ceiling (the
/// union is then at most the total, so the exact pass is the only
/// way to know; an ordinary document never pays it). The pass is
/// the decode's own sort-and-dedup over the same (identity,
/// pipeline) total order — one canonical form.
fn admit_union_ceiling(objects: &[SceneObject]) -> Result<(), SaveError> {
    let total_references: u64 = objects
        .iter()
        .map(|object| object.assets.len() as u64)
        .sum();
    if total_references > MAX_DOCUMENT_ASSETS {
        let mut union: Vec<AssetRef> = objects
            .iter()
            .flat_map(|object| object.assets.iter().copied())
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
/// additionally refuses any non-ascending stream.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneDocument {
    /// The id watermark: the next id `create` mints. Positive,
    /// monotone across the document's life, and NEVER lowered by a
    /// removal (§3.1 — never-reuse by construction).
    next_id: u64,
    /// The objects, strictly ascending by id (the canonical order
    /// the wire carries).
    objects: Vec<SceneObject>,
}

/// The wire: the `/2` header and each object's exact v1 bytes
/// (consumed by the scene module's save/load seams — the
/// compiler-checked live path; nothing here is dead-code-suppressed).
impl SceneDocument {
    /// Encodes the canonical `/2` document bytes: the domain tag,
    /// the schema version, the watermark, the count, then every
    /// object's v1 bytes VERBATIM (the embed property — the v1
    /// born/moved pins remain the object-level witnesses inside
    /// the document bytes at a fixed offset). Identical logical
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
            admit_fields(object.id, &object.name, &object.translation)?;
            objects.push(object);
            pending = trailing;
        }
        // A tag the last object's parse consumed but no object
        // claimed is trailing bytes wearing a tag: the parse
        // consumed exactly its length prefix plus the tag, which
        // `finish` can no longer see, so the loop refuses it here
        // with the byte count it occupied (§2.1 row 6).
        if let Some(observed) = pending {
            return Err(SaveError::Trailing {
                leftover: 8 + observed.len() as u64,
            });
        }
        decoder.finish()?;
        // The derived asset union (§2.2/§7): the dedup pass charged
        // at its requested capacity before any reservation trusts
        // it (T21 charge two — the ledger is the decode's own), then
        // the ONE shared union ceiling (admit_union_ceiling — the
        // same canonical form every value seam consumes; the exact
        // dedup pass runs only when the total exceeds the ceiling,
        // so an ordinary decode allocates nothing here). The
        // per-object reference vectors are not document-level
        // transients: each is bounded by the v1 section's own 4096
        // ceiling inside the shared parse (the inherited gate), so
        // the ledger charges exactly the two transients this decode
        // itself creates.
        let total_references: u64 = objects
            .iter()
            .map(|object| object.assets.len() as u64)
            .sum();
        charge_reserve(
            total_references * size_of::<AssetRef>() as u64,
            "asset union dedup pass reservation",
            limits,
            &mut reserved,
        )?;
        admit_union_ceiling(&objects)?;
        Ok(Self { next_id, objects })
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
    pub fn from_v1_object(object: &SceneObject) -> Result<Self, SaveError> {
        admit_name(&object.name)?;
        admit_fields(object.id, &object.name, &object.translation)?;
        admit_references(&object.assets)?;
        let next_id = object.id.checked_add(1).ok_or(SaveError::Overflow {
            section: SCENE_DOCUMENT_DOMAIN,
        })?;
        Ok(Self {
            next_id,
            objects: vec![object.clone()],
        })
    }
}

// The value surface: the empty document, the service's edit
// primitives, and the read-only views. `ProjectService` is the
// production consumer; the WIRE impl above remains the byte
// authority both the service and the battery call.
impl SceneDocument {
    /// The empty document (OD-1, owner-ruled ALLOW): zero objects,
    /// watermark 1 — deletion-to-empty is a product state, and the
    /// watermark keeps the never-reuse law through it.
    pub const fn empty() -> Self {
        Self {
            next_id: 1,
            objects: Vec::new(),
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
    /// refuses typed before any mutation.
    pub fn create(&mut self, name: String, translation: [f32; 3]) -> Result<u64, SaveError> {
        // The collection budgets (§7 rows 1 and 5): the mint that
        // would push the count past the ceiling — or the resulting
        // collection past the production reserve — refuses typed
        // BEFORE any mutation, the decoder's own errors at the seam
        // where the collection would grow.
        let total_references: u64 = self
            .objects
            .iter()
            .map(|object| object.assets.len() as u64)
            .sum();
        admit_collection_budgets(
            self.objects.len() as u64 + 1,
            total_references,
            &DOCUMENT_DECODE_LIMITS,
        )?;
        // The field rules (the minted id is positive by construction
        // — the watermark starts at 1 and never lowers — so the
        // integrity gate's id clause is satisfied by the mint
        // itself; the rule still runs as the one shared predicate).
        admit_name(&name)?;
        admit_fields(self.next_id, &name, &translation)?;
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
                assets: Vec::new(),
            },
        );
        Ok(minted)
    }

    /// Removes the object with this id. The watermark is NEVER
    /// lowered (§3.1: never-reuse by construction — a later create
    /// cannot collide with an object an undo may restore); an
    /// unknown id refuses typed.
    pub fn remove(&mut self, id: u64) -> Result<(), SaveError> {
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
    /// object passes (FA-05's one rule set), and the collection
    /// caps admit the restored collection. The input document is
    /// untouched on every path.
    pub fn with_restored_object(&self, object: SceneObject) -> Result<Self, SaveError> {
        if object.id >= self.next_id {
            return Err(SaveError::Integrity("editor-scene/id-above-watermark"));
        }
        admit_name(&object.name)?;
        admit_fields(object.id, &object.name, &object.translation)?;
        admit_references(&object.assets)?;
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
        let total_references: u64 = restored
            .objects
            .iter()
            .map(|object| object.assets.len() as u64)
            .sum();
        admit_collection_budgets(
            restored.objects.len() as u64,
            total_references,
            &DOCUMENT_DECODE_LIMITS,
        )?;
        admit_union_ceiling(&restored.objects)?;
        Ok(restored)
    }

    /// The id watermark (the next id `create` mints).
    pub const fn next_id(&self) -> u64 {
        self.next_id
    }

    /// Replaces one existing object with a validated value — the
    /// D2 service's value-producing edit seam (R2-D0 §2.2: the
    /// runtime never receives mutable access, so an edit returns a
    /// NEW document). The id must already exist; creation stays
    /// [`Self::create`]'s watermark-minting operation. Every decode
    /// admission rule is re-applied through the one shared rule set
    /// (FA-05): the watermark law, the name bound, the field
    /// integrity gate, the per-object reference ceiling and
    /// canonical order, and the document-level collection caps —
    /// the object count and the derived asset union — so a
    /// replacement can never produce a document whose encode the
    /// reader would refuse. The replacement is installed at the
    /// canonical position; the input document is untouched on every
    /// path.
    pub fn with_object(&self, object: SceneObject) -> Result<Self, SaveError> {
        if object.id >= self.next_id {
            return Err(SaveError::Integrity("editor-scene/id-above-watermark"));
        }
        admit_name(&object.name)?;
        admit_fields(object.id, &object.name, &object.translation)?;
        admit_references(&object.assets)?;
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
        let total_references: u64 = edited
            .objects
            .iter()
            .map(|object| object.assets.len() as u64)
            .sum();
        admit_collection_budgets(
            edited.objects.len() as u64,
            total_references,
            &DOCUMENT_DECODE_LIMITS,
        )?;
        admit_union_ceiling(&edited.objects)?;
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
    /// — the review's blocker-2 second half). Every per-object rule
    /// and every document-level budget runs: the same canonical
    /// forms the value seams and the decoder consume.
    pub fn admit(&self, limits: &DocumentDecodeLimits) -> Result<(), SaveError> {
        for object in &self.objects {
            admit_name(&object.name)?;
            admit_fields(object.id, &object.name, &object.translation)?;
            admit_references(&object.assets)?;
        }
        let total_references: u64 = self
            .objects
            .iter()
            .map(|object| object.assets.len() as u64)
            .sum();
        admit_collection_budgets(self.objects.len() as u64, total_references, limits)?;
        admit_union_ceiling(&self.objects)
    }

    /// The derived asset table (§2.2, OD-2): the deduplicated union
    /// of the per-object reference sets, ascending — computed on
    /// access from the objects, never a stored field, so there is
    /// no table-vs-refs consistency to validate and no second
    /// canonical form to drift. The union's SIZE is bounded at
    /// decode ([`MAX_DOCUMENT_ASSETS`]); this accessor only
    /// derives what decode already admitted.
    pub fn asset_table(&self) -> Vec<AssetRef> {
        let mut table: Vec<AssetRef> = self
            .objects
            .iter()
            .flat_map(|object| object.assets.iter().copied())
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
    use super::super::{
        ASSETS_SECTION_DOMAIN, AssetKind, AssetRef, MAX_SCENE_ASSETS, SCENE_DOCUMENT_DOMAIN,
        SCENE_DOMAIN, SCENE_FAMILY, SceneObject, load as load_v1, load_document, save as save_v1,
        save_document,
    };
    use super::{
        DOCUMENT_VERSION, DocumentDecodeLimits, MAX_DOCUMENT_ASSETS, MAX_DOCUMENT_OBJECTS,
        SceneDocument,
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
    /// generalized to any id/name).
    fn object_bytes(
        id: u64,
        name: &str,
        translation: [f32; 3],
        references: &[AssetRef],
    ) -> Vec<u8> {
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/1");
        encoder.write_u64(id);
        encoder.write_str(name);
        for coordinate in translation {
            encoder.write_u32(coordinate.to_bits());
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
            assets: full.clone(),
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
            assets: over,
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
            assets: shared,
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
            assets: over,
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
    /// object-collection charge 520 × 72 = 37,440 plus the
    /// dedup-pass charge 2,129,920 × 32 = 68,157,440 — 68,194,880 >
    /// 67,108,864; `AssetKind` is zero-sized, so an `AssetRef`
    /// reserves 32 bytes) — and the value-op admission accepted it,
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
            assets: Vec::new(),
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
}
