//! The authored starter scene and its canonical campaign representation.

use engine_core::{Decoder, Encoder, SaveError};
use engine_persist::hash::Hash;
use engine_persist::{AppendOutcome, CanonicalMedium, RevisionRecord, StoredObject};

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

/// The admitted pipeline a scene asset reference names — the typed
/// half of the reference (M5 §1c's ratified subset: static meshes
/// onto the lit-textured pipeline). The wire form is a `u64`
/// discriminant, fail-closed on any other value; a second kind
/// earns its variant when a second admitted pipeline exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    /// A static mesh (positions/normals/uv + one material) — the
    /// glTF subset §1c ratifies for M5.
    StaticMesh,
}

impl AssetKind {
    /// The wire discriminant (`StaticMesh` is 0).
    const fn discriminant(self) -> u64 {
        match self {
            AssetKind::StaticMesh => 0,
        }
    }

    /// Decodes the wire discriminant — fail-closed on every value
    /// this build does not define (never a guess across kinds).
    fn from_discriminant(value: u64) -> Result<Self, SaveError> {
        match value {
            0 => Ok(AssetKind::StaticMesh),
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
/// `assets` store (see [`assets`]); the bytes themselves never
/// enter the scene content (AGENTS.md priority 3: save costs stay
/// flat in art volume).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssetRef {
    /// The admitted pipeline the referenced bytes feed.
    pub kind: AssetKind,
    /// The referenced asset's content identity.
    pub hash: Hash,
}

/// The first scene format contains a single built-in crate with a stable ID.
///
/// The M5 asset-reference extension (§1d): `assets` holds the
/// scene's asset references, canonically ordered by content hash
/// (ascending, no duplicate identities — `decode` enforces both).
/// An EMPTY list is the assetless form, which encodes BYTE-IDENTICALLY
/// to the pre-asset format (the section is absent, never empty).
#[derive(Debug, Clone, PartialEq)]
pub struct SceneObject {
    pub id: u64,
    pub name: String,
    pub translation: [f32; 3],
    pub assets: Vec<AssetRef>,
}

impl Default for SceneObject {
    fn default() -> Self {
        Self {
            id: 1,
            name: "Crate".to_owned(),
            translation: [0.0; 3],
            assets: Vec::new(),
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
    /// object-level witnesses inside it).
    fn encode_into(&self, encoder: &mut Encoder) {
        encoder.write_str(SCENE_DOMAIN);
        encoder.write_u64(self.id);
        encoder.write_str(&self.name);
        for coordinate in self.translation {
            encoder.write_u32(coordinate.to_bits());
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
        if object.id == 0
            || object.name.trim().is_empty()
            || !object.translation.iter().all(|v| v.is_finite())
        {
            return Err(SaveError::Integrity("editor-scene/invalid-object"));
        }
        Ok(object)
    }

    /// Parses one object's fields AFTER its leading domain tag —
    /// the shared parse, one implementation with two callers (the
    /// v1 reader above and the v2 document stream in [`document`],
    /// the `scene.rs` one-decoder law lifted to the collection).
    ///
    /// The section decision: bytes that remain after the
    /// translation carry EITHER this object's asset-reference
    /// section OR — only in a document stream — the NEXT object's
    /// leading domain tag. The house `Decoder` cannot peek without
    /// consuming, so the parse reads the tag to classify it and
    /// hands a non-assets tag back as `Some(observed)`: the v1
    /// caller re-mints the exact `Domain` refusal above (the v1
    /// error shape is part of the format's compatibility surface),
    /// and the document caller adopts it as the next object's
    /// leading tag. The reads, their order, and every error below
    /// are the v1 decoder's own, unchanged.
    fn parse_fields(decoder: &mut Decoder) -> Result<(Self, Option<String>), SaveError> {
        let id = decoder.read_u64()?;
        let name = decoder.read_str(256, SCENE_DOMAIN)?.to_owned();
        let translation = [
            f32::from_bits(decoder.read_u32()?),
            f32::from_bits(decoder.read_u32()?),
            f32::from_bits(decoder.read_u32()?),
        ];
        let assets = if decoder.remaining() > 0 {
            let observed = decoder.read_str(engine_core::wire::MAX_TAG_LEN, "domain-tag")?;
            if observed != ASSETS_SECTION_DOMAIN {
                return Ok((
                    Self {
                        id,
                        name,
                        translation,
                        assets: Vec::new(),
                    },
                    Some(observed.to_owned()),
                ));
            }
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
                previous = Some(hash);
                assets.push(AssetRef { kind, hash });
            }
            assets
        } else {
            Vec::new()
        };
        Ok((
            Self {
                id,
                name,
                translation,
                assets,
            },
            None,
        ))
    }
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
    medium: &mut impl CanonicalMedium,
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
/// only window in which a sequential service can observe a changed
/// parent. Production callers use [`save_document`] directly.
struct PreparedDocumentAppend {
    parent: Hash,
    record: RevisionRecord,
    content: StoredObject,
}

fn prepare_document_append(
    medium: &mut impl CanonicalMedium,
    document: &SceneDocument,
    tick: u64,
) -> Result<PreparedDocumentAppend, String> {
    let parent = medium
        .head()
        .map_err(|error| error.to_string())?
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
    medium: &mut impl CanonicalMedium,
    document: &SceneDocument,
    tick: u64,
    before_append: impl FnOnce() -> Result<(), String>,
) -> Result<AppendOutcome, String> {
    let prepared = prepare_document_append(medium, document, tick)?;
    before_append()?;
    append_prepared_document(medium, prepared)
}

// The production read half of the service's document boundary.
pub(super) fn load_document(
    medium: &mut impl CanonicalMedium,
    limits: &DocumentDecodeLimits,
) -> Result<SceneDocument, String> {
    Ok(match load_document_with_head(medium, limits)? {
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

/// The service open path's document load: the same family walk
/// [`load_document`] performs, additionally reporting which form
/// the head carried (one walk, one caller shape — the service's
/// [`super::service::ProjectService::open`] consumes the form for
/// its unchanged-save no-op condition).
pub(super) fn load_document_with_head(
    medium: &mut impl CanonicalMedium,
    limits: &DocumentDecodeLimits,
) -> Result<DocumentHead, String> {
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
            let (document, form) = decode_family_head(&bytes, limits)
                .map_err(|error| format!("read authored scene: {error}"))?;
            return Ok(match form {
                FamilyHeadForm::Document => DocumentHead::Document(document),
                FamilyHeadForm::MigratedObject => DocumentHead::Migrated(document),
            });
        }
        next = record.parent;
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
