//! The authored starter scene and its canonical campaign representation.

use engine_core::{Decoder, Encoder, SaveError};
use engine_persist::{AppendOutcome, CanonicalMedium, RevisionRecord, StoredObject};

// The authored scene's idempotency-key family — the prefix every
// scene revision's key carries (`scene::save` mints it; the M4
// journal-as-undo adapter's recovery walk filters the record chain
// by it, the same filter `load` walks).
pub(super) const SCENE_FAMILY: &str = "postrust/editor-scene/";
const SCENE_DOMAIN: &str = "postrust/editor-scene/1";

// M5 §1d: the assets-as-files battery (the store itself lands with
// the format extension this module's witnesses specify).
mod assets;

/// The first scene format contains a single built-in crate with a stable ID.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneObject {
    pub id: u64,
    pub name: String,
    pub translation: [f32; 3],
}

impl Default for SceneObject {
    fn default() -> Self {
        Self {
            id: 1,
            name: "Crate".to_owned(),
            translation: [0.0; 3],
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
        encoder.into_bytes()
    }

    /// Decodes one authored-scene content object. `load` walks the
    /// head; the M4 journal-as-undo adapter's recovery walk decodes
    /// the WHOLE scene-family chain through the same seam (one
    /// decoder for one format — never re-derived in two places).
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
        decoder.finish()?;
        if id == 0 || name.trim().is_empty() || !translation.iter().all(|v| v.is_finite()) {
            return Err(SaveError::Integrity("editor-scene/invalid-object"));
        }
        Ok(Self {
            id,
            name,
            translation,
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
