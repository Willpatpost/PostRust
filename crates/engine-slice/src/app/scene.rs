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
    fn encode(&self) -> Vec<u8> {
        let mut encoder = Encoder::new();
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
        encoder.into_bytes()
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
        let id = decoder.read_u64()?;
        let name = decoder.read_str(256, SCENE_DOMAIN)?.to_owned();
        let translation = [
            f32::from_bits(decoder.read_u32()?),
            f32::from_bits(decoder.read_u32()?),
            f32::from_bits(decoder.read_u32()?),
        ];
        let assets = if decoder.remaining() > 0 {
            decoder.read_domain(ASSETS_SECTION_DOMAIN)?;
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
        decoder.finish()?;
        if id == 0 || name.trim().is_empty() || !translation.iter().all(|v| v.is_finite()) {
            return Err(SaveError::Integrity("editor-scene/invalid-object"));
        }
        Ok(Self {
            id,
            name,
            translation,
            assets,
        })
    }
}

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

pub(super) fn save(
    medium: &mut impl CanonicalMedium,
    object: &SceneObject,
    tick: u64,
) -> Result<(), String> {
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

    match medium
        .append(&record, &[content], Some(parent))
        .map_err(|error| error.to_string())?
    {
        AppendOutcome::Accepted { .. } => Ok(()),
        AppendOutcome::RejectedStaleParent { .. } => {
            Err("the project changed during the edit. Reopen it before retrying".to_owned())
        }
        AppendOutcome::Unknown { reason } => Err(format!(
            "the scene save outcome is uncertain ({reason:?}). Reopen the project to recover it"
        )),
    }
}
