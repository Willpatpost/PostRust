//! The project-root asset store (M5 §1d, OWNER-RATIFIED): "assets
//! are FILES under the project root (an assets directory — the
//! editor convention users expect); identity = the existing
//! content Hash recorded in the versioned authored scene's asset
//! references; dedup and reimport detection by hash comparison; a
//! failed reimport preserves the last working asset. Large binary
//! never routes through the journal."
//!
//! WHAT THIS MODULE OWNS: the store's files-under-the-project-root
//! management and the asset operations on the one
//! [`ProjectService`] boundary (the import flow, the D2 service,
//! and the tests all drive the same seam) — declared from inside
//! the scene module so `app.rs` keeps its single writer. Pure CPU +
//! the project directory: no window, no renderer, no wall clock,
//! no network — the module compiles in the E10 headless
//! composition.
//!
//! THE ADMITTED-ASSET TYPE (the minimal typed shape the scene
//! reference names): a reference is
//! `{kind: [`AssetKind`], hash: [`Hash`]}` — the kind names the
//! admitted pipeline the bytes feed (M5 owns one: the §1c
//! static-mesh subset), the hash is the identity. The BYTES are
//! any canonical form that begins with a well-formed
//! length-prefixed domain tag — exactly the admission the
//! persistence store's own [`StoredObject::new`] enforces, REUSED
//! here (the existing content-hash form, never re-derived). The
//! store is DOMAIN-AGNOSTIC beyond that tag (the persistence
//! store's own stance: integrity, not interpretation): m5a's glTF
//! parser output maps onto the admitted static-mesh byte form at
//! m5c, and a second admitted pipeline earns its
//! [`AssetKind`] variant then.
//!
//! THE LAYOUT: one file per identity, `assets/<64-char lowercase
//! hex>` under the project root — the identity IS the name (the
//! store's canonical display form), no extension (the bytes carry
//! their own domain tag; the kind lives in the scene reference).
//! The directory is created LAZILY by the first registration: an
//! assetless project's on-disk form is exactly the pre-asset
//! form's. The store addresses files BY IDENTITY and never
//! enumerates the directory, so the flat layout's only cost — a
//! listing tool's readdir on a very large store — touches no
//! engine path; a sharded layout earns itself when a real listing
//! consumer exists (AGENTS.md priority 8).
//!
//! THE RULES (each witnessed in the battery below):
//!
//! - **Dedup / reimport detection** (§1d): the same bytes
//!   registered twice are ONE asset — the identity is the content
//!   hash, so the second registration finds the file present and
//!   verified and returns the same reference. Different bytes are
//!   a new identity (a new file; the old file stays — the journal
//!   may still reference it).
//! - **The preservation rule** (§1d): ADMISSION BEFORE ANY WRITE —
//!   bytes that are not an admitted form refuse typed
//!   ([`AssetError::Inadmissible`]) having touched nothing; the
//!   last working asset — a different identity, a different file —
//!   remains usable, and the project remains usable.
//! - **The missing asset refuses cleanly** (the na3 lesson: typed
//!   refusals, never panics): a scene reference whose file is gone
//!   refuses AT READ with [`AssetError::Missing`]; the project
//!   itself stays usable (open, edit, save — the scene keeps the
//!   reference, so restoring the file heals). A file whose bytes
//!   do not hash to its name is [`AssetError::Corrupt`] — never
//!   repaired, never deleted (the fail-closed discipline).
//! - **Journal flatness** (§1d, AGENTS.md priority 3):
//!   registration writes ONLY the asset file; attaching records
//!   only the fixed-size reference in the scene revision — the
//!   asset BYTES live only in the assets dir, so persistence
//!   growth is flat in art volume.
//!
//! DETERMINISM: identity is byte-derived (the existing SHA-256
//! form), the path form is platform-uniform hex, and identical
//! bytes produce identical identity and file bytes on every
//! platform.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use engine_persist::hash::{Hash, hash_object};
use engine_persist::{MediumError, StoredObject};

use super::super::service::{ProjectService, SaveOutcome, ServiceError, ServiceResult};
use super::{AssetKind, AssetRef};

/// The store's directory name under the project root (the editor
/// convention §1d ratifies).
const ASSET_DIR: &str = "assets";

/// A typed asset-store refusal (the na3 lesson — never a panic,
/// never a stringly error on the store's paths).
#[derive(Debug)]
pub enum AssetError {
    /// The offered bytes are not an admitted asset form (no
    /// well-formed leading domain tag — the persistence store's
    /// own admission refusal, carried through). Nothing was
    /// written: the preservation rule holds.
    Inadmissible { refusal: MediumError },
    /// A referenced asset's file is absent from the store. The
    /// project remains usable; restoring the file heals the
    /// reference (content addressing).
    Missing { hash: Hash },
    /// A file in the store does not hash to the identity its name
    /// claims — fail-closed, evidence preserved (never repaired,
    /// never deleted).
    Corrupt { hash: Hash },
    /// Filesystem I/O, with the operation and path for context.
    Io {
        op: &'static str,
        path: String,
        source: io::Error,
    },
}

impl fmt::Display for AssetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AssetError::Inadmissible { refusal } => {
                write!(f, "the bytes are not an admitted asset form ({refusal})")
            }
            AssetError::Missing { hash } => {
                write!(
                    f,
                    "the asset {hash} is missing from the project's assets store"
                )
            }
            AssetError::Corrupt { hash } => {
                write!(f, "the asset file for {hash} does not match its identity")
            }
            AssetError::Io { op, path, source } => {
                write!(f, "{op} at {path}: {source}")
            }
        }
    }
}

impl std::error::Error for AssetError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            AssetError::Inadmissible { refusal } => Some(refusal),
            AssetError::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// The store's path form for one identity:
/// `<project root>/assets/<identity hex>` (the layout the module
/// doc records).
fn asset_path(root: &Path, hash: &Hash) -> PathBuf {
    root.join(ASSET_DIR).join(hash.hex())
}

// F-15 (R2-D0 §8 D2, corrected on this lane): the production
// consumer is the D2 PROJECT SERVICE itself, not a future caller.
// `ProjectService` exposes register/read/verify/attach on the one
// boundary and is consumed by the hub import flow (presentation),
// the CLI, the sample generator, and the batteries — so the store
// has a live production consumer in EVERY feature shape, including
// the E10 headless composition, and no dead-code suppression is
// needed. The store stays pure CPU + the project directory.
impl ProjectService {
    /// Registers admitted asset bytes into the project's asset
    /// store and returns their reference (the identity + the kind
    /// naming the pipeline the bytes feed). ADMISSION BEFORE ANY
    /// WRITE (the preservation rule): bytes that are not an
    /// admitted form refuse typed having touched nothing. The same
    /// bytes registered twice are ONE asset — the identity is the
    /// content hash the persistence store already mints (reused,
    /// never re-derived), so a re-registration finds the file
    /// present and hash-verified and returns the same reference
    /// (dedup and reimport detection by hash comparison, §1d).
    pub fn register_asset(&self, kind: AssetKind, bytes: Vec<u8>) -> Result<AssetRef, AssetError> {
        let object =
            StoredObject::new(bytes).map_err(|refusal| AssetError::Inadmissible { refusal })?;
        let hash = object.hash();
        let path = asset_path(self.root(), &hash);
        if path.exists() {
            // The identity is already stored: verify it (a file
            // that does not hash to its name is corruption —
            // fail-closed, never repaired) and dedup onto it.
            let stored = fs::read(&path).map_err(|source| AssetError::Io {
                op: "read the registered asset",
                path: path.display().to_string(),
                source,
            })?;
            if hash_object(&stored) != hash {
                return Err(AssetError::Corrupt { hash });
            }
            return Ok(AssetRef { kind, hash });
        }
        // The first registration creates the store's directory
        // (lazily — an assetless project's on-disk form is the
        // pre-asset form's) and writes the bytes under their
        // identity. The write touches ONLY this file: the journal
        // and the store database are unchanged (priority 3).
        let dir = self.root().join(ASSET_DIR);
        fs::create_dir_all(&dir).map_err(|source| AssetError::Io {
            op: "create the assets directory",
            path: dir.display().to_string(),
            source,
        })?;
        fs::write(&path, object.into_bytes()).map_err(|source| AssetError::Io {
            op: "write the registered asset",
            path: path.display().to_string(),
            source,
        })?;
        Ok(AssetRef { kind, hash })
    }

    /// Records an asset reference in the versioned authored scene,
    /// through the same append path every scene edit takes (the
    /// one durability surface — no second journal). The reference
    /// list stays canonical (ascending by hash, one reference per
    /// identity); re-attaching a recorded reference is a no-op
    /// (the pipeline's own no-op rule), and the same identity
    /// under a different kind refuses — the reference's kind is
    /// the recorded naming, never silently reinterpreted.
    pub fn attach_asset(&mut self, reference: AssetRef) -> ServiceResult<()> {
        self.ensure_writable()?;
        let mut object = self.object().clone();
        if let Some(existing) = object
            .assets
            .iter()
            .find(|recorded| recorded.hash == reference.hash)
        {
            if *existing == reference {
                return Ok(());
            }
            return Err(ServiceError::Refusal(format!(
                "the asset {} is already referenced as a different kind",
                reference.hash
            )));
        }
        let at = object
            .assets
            .partition_point(|recorded| recorded.hash < reference.hash);
        object.assets.insert(at, reference);
        // The value-producing edit: the runtime never mutates the
        // document in place; the service adopts the new value only
        // after the append is accepted. The save receipt's no-op
        // arm cannot arise here (the reference change makes the
        // candidate differ from the stored value) but stays total:
        // an already-stored value needs no durability claim.
        let edited = self.document().with_object(object).map_err(|error| {
            ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
        })?;
        match self.save_document(&edited)? {
            SaveOutcome {
                durability: None, ..
            } => Ok(()),
            SaveOutcome {
                durability: Some(engine_persist::AppendOutcome::Accepted { .. }),
                ..
            } => Ok(()),
            SaveOutcome {
                durability: Some(outcome),
                ..
            } => Err(ServiceError::Durability(outcome)),
        }
    }

    /// The scene's recorded asset references (canonical order).
    pub fn asset_references(&self) -> &[AssetRef] {
        &self.object().assets
    }

    /// Reads an asset's bytes back from the store, verifying them
    /// against the reference's identity (integrity — the store's
    /// only claim). A missing file refuses typed
    /// ([`AssetError::Missing`]) with the project unaffected; a
    /// file that does not hash to its name refuses typed
    /// ([`AssetError::Corrupt`]) — never repaired.
    pub fn read_asset(&self, reference: &AssetRef) -> Result<Vec<u8>, AssetError> {
        let path = asset_path(self.root(), &reference.hash);
        let bytes = fs::read(&path).map_err(|source| match source.kind() {
            io::ErrorKind::NotFound => AssetError::Missing {
                hash: reference.hash,
            },
            _ => AssetError::Io {
                op: "read the asset",
                path: path.display().to_string(),
                source,
            },
        })?;
        if hash_object(&bytes) != reference.hash {
            return Err(AssetError::Corrupt {
                hash: reference.hash,
            });
        }
        Ok(bytes)
    }

    /// Verifies a reference's stored bytes against its identity —
    /// the explicit D2 verify operation. It is exactly
    /// [`Self::read_asset`]'s integrity check without returning the
    /// bytes; `Missing` and `Corrupt` stay typed and the project
    /// remains usable.
    pub fn verify_asset(&self, reference: &AssetRef) -> Result<(), AssetError> {
        self.read_asset(reference).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use engine_core::Encoder;
    use engine_persist::hash::Hash;
    use engine_persist::{CanonicalMedium, SqliteMedium};

    use super::super::super::{ProjectRuntime, ProjectService};
    use super::super::{
        AssetKind, AssetRef, SCENE_FAMILY, SceneObject, load as load_v1, save as save_v1,
    };
    use super::*;

    /// The base form's born-scene content bytes — the default
    /// `SceneObject` exactly as the base tree encodes it (MEASURED
    /// at 1e9e721: the length-prefixed `postrust/editor-scene/1`
    /// domain tag, the id, the name, the three translation
    /// bit-patterns).
    const PINNED_BASE_BORN_FORM: &str = concat!(
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f31",
        "0100000000000000",
        "0500000000000000",
        "4372617465",
        "000000000000000000000000",
    );

    /// The base form's MOVED-scene content bytes — the same object
    /// after the m2c walkthrough edit (translation
    /// `[1.25, 0, -1.5]`), the save path's own bytes (MEASURED at
    /// 1e9e721).
    const PINNED_BASE_MOVED_FORM: &str = concat!(
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f31",
        "0100000000000000",
        "0500000000000000",
        "4372617465",
        "0000a03f",
        "00000000",
        "0000c0bf",
    );

    /// The born form's content identity — `hash_object` over the
    /// pinned bytes (MEASURED at 1e9e721; the store's content ref
    /// for the born scene revision is exactly this hash).
    const PINNED_BASE_BORN_HASH: &str =
        "1aef432ed1022949b385249f46250788237471f595477d48389c7150a2055284";

    /// The monotonic per-process scratch counter — the journal
    /// battery's own nonce discipline (the hub battery's pattern:
    /// parallel threads can draw the same nanosecond on coarse
    /// clocks; the counter + pid cannot collide).
    static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

    fn scratch_root() -> PathBuf {
        let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "postrust-m5b-{}-{seq}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        root
    }

    /// A real pre-D2 v1 project (runtime snapshot + v1 scene
    /// revisions through the untouched v1 `save` seam), so the
    /// old-byte witnesses remain about the OLD project behavior —
    /// the D2 service deliberately mints v2.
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

    /// The authored-scene revision's content identity and bytes
    /// from a project's store — the same read-only head→parent walk
    /// `scene::load` performs (the hub battery's `scene_revision`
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

    /// The base wire form written by hand — the exact fields the
    /// base tree's saves write (the domain tag, the id, the name,
    /// the three translation bit-patterns), with NO trailing
    /// section. Building it with the raw `Encoder` primitives (not
    /// `SceneObject::encode`) keeps the old-form leg independent of
    /// the code under witness.
    fn base_form_bytes(translation: [f32; 3]) -> Vec<u8> {
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/1");
        encoder.write_u64(1);
        encoder.write_str("Crate");
        for coordinate in translation {
            encoder.write_u32(coordinate.to_bits());
        }
        encoder.into_bytes()
    }

    /// Hand-constructs one asset-bearing scene content: the base
    /// form's fields plus the asset-reference section carrying the
    /// given references (the section's exact wire shape — the
    /// specification the decoder must match).
    fn asset_bearing_form_bytes(translation: [f32; 3], references: &[AssetRef]) -> Vec<u8> {
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/1");
        encoder.write_u64(1);
        encoder.write_str("Crate");
        for coordinate in translation {
            encoder.write_u32(coordinate.to_bits());
        }
        encoder.write_str("postrust/editor-scene/assets/1");
        encoder.write_count(references.len());
        for reference in references {
            encoder.write_u64(reference.kind.discriminant());
            encoder.write_bytes(reference.hash.as_bytes());
        }
        encoder.into_bytes()
    }

    /// Hand-constructs admitted asset bytes: a well-formed
    /// length-prefixed domain tag (the admission requirement — any
    /// tag admits; the store is domain-agnostic) followed by the
    /// marker pattern repeated to the payload length. The battery
    /// never parses glTF (m5a's lane); these are the admitted bytes
    /// the store's rules are driven with.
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

    /// Whether `haystack` contains `needle` (the byte-presence
    /// check the journal-flatness witness rides).
    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack
            .windows(needle.len())
            .any(|window| window == needle)
    }

    /// A file's size in bytes.
    fn size(path: &Path) -> u64 {
        fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
    }

    /// WITNESS (the old-form byte identity, forever): a pre-D2 v1
    /// project with NO assets saves byte-identical to the base form
    /// — both the BORN scene's content and a MOVED scene's content
    /// equal the bytes MEASURED at the base tree 1e9e721, and the
    /// born revision's content identity equals the pinned hash. The
    /// D2 service deliberately mints v2 (the next witness), so this
    /// fixture writes through the untouched v1 seam: the v1 pins
    /// stay object/migration witnesses, never a claim about the
    /// service's new born format.
    #[test]
    fn the_v1_assetless_scene_saves_byte_identical_to_the_base_form() {
        let root = scratch_root();
        let dir = root.join("project");
        create_v1_project(&dir, &[]);

        let (hash, born) = scene_content(&dir);
        assert_eq!(
            born,
            bytes_from_hex(PINNED_BASE_BORN_FORM),
            "the born v1 content is byte-identical to the base form"
        );
        assert_eq!(
            hash,
            Hash::from_hex(PINNED_BASE_BORN_HASH).unwrap(),
            "the born revision's content identity is the pinned base hash"
        );
        assert_eq!(
            SceneObject::default().encode(),
            bytes_from_hex(PINNED_BASE_BORN_FORM),
            "the pure encode of the default object is the pinned base form"
        );
        assert!(
            !dir.join(ASSET_DIR).exists(),
            "an assetless project carries no assets directory"
        );

        let moved_dir = root.join("moved");
        create_v1_project(&moved_dir, &[[1.25, 0.0, -1.5]]);
        let (_, moved) = scene_content(&moved_dir);
        assert_eq!(
            moved,
            bytes_from_hex(PINNED_BASE_MOVED_FORM),
            "the moved v1 content is byte-identical to the base form"
        );
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the D2 born/moved formats): the service mints the
    /// v2 document — the exact `/2` envelope (the D1 golden form:
    /// 115 bytes for the born one-object assetless document, the
    /// pinned 64-byte v1 object embedded verbatim) — and the moved
    /// service revision is the same envelope over the v1 moved
    /// bytes. `ProjectService::open` reads both back through the
    /// v2 decoder.
    #[test]
    fn the_service_mints_v2_born_and_moved_documents() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let (_, born) = scene_content(&dir);
        let born_document =
            super::super::SceneDocument::from_v1_object(&SceneObject::default()).unwrap();
        assert_eq!(born, born_document.encode(), "the born document is v2");
        assert_eq!(born.len(), 115, "51-byte header + the 64-byte v1 object");
        assert_eq!(
            &born[51..],
            bytes_from_hex(PINNED_BASE_BORN_FORM),
            "the v1 born form is embedded verbatim"
        );
        project
            .move_object(project.object().id, [1.25, 0.0, -1.5])
            .unwrap();
        project.close().unwrap();
        let (_, moved) = scene_content(&dir);
        let moved_object = SceneObject {
            translation: [1.25, 0.0, -1.5],
            ..SceneObject::default()
        };
        let moved_document = super::super::SceneDocument::from_v1_object(&moved_object).unwrap();
        assert_eq!(moved, moved_document.encode(), "the moved document is v2");
        assert_eq!(
            &moved[51..],
            bytes_from_hex(PINNED_BASE_MOVED_FORM),
            "the v1 moved form is embedded verbatim"
        );
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.object().translation, [1.25, 0.0, -1.5]);
        assert_eq!(
            reopened.load_document().unwrap(),
            moved_document,
            "the service loads the v2 head"
        );
        reopened.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (old-form readability, the second hard bar): the
    /// base wire form — hand-built with the raw `Encoder`
    /// primitives, exactly the bytes a pre-change project's saves
    /// wrote (and pinned byte-for-byte above) — decodes into the
    /// object that authored it, and a real assetless project (whose
    /// scene bytes ARE the old form, per the byte-identity witness)
    /// reopens clean with its authored state recovered exactly.
    #[test]
    fn an_old_form_scene_decodes_and_reopens_clean() {
        let bytes = base_form_bytes([1.25, 0.0, -1.5]);
        let object = SceneObject::decode(&bytes).expect("the old form decodes");
        assert_eq!(object.id, 1);
        assert_eq!(object.name, "Crate");
        assert_eq!(object.translation, [1.25, 0.0, -1.5]);
        assert!(object.assets.is_empty(), "the old form holds no references");

        let root = scratch_root();
        let dir = root.join("project");
        create_v1_project(&dir, &[]);
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let born = load_v1(&mut audit).unwrap().translation;
        drop(audit);
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened.object().translation,
            born,
            "the old-form project reopens with its authored state recovered"
        );
        // The close-before-cleanup discipline (the Windows
        // sharing-violation lesson, b0dd3cc).
        reopened.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the asset-bearing form, the third hard bar): the
    /// extended form decodes with its references recovered — and
    /// the section is versioned and fail-closed, exactly the wire
    /// discipline every section carries: a wrong version tag, an
    /// unknown kind discriminant, a duplicate identity, a
    /// noncanonical (descending) order, and an EMPTY section (the
    /// encoder never emits one — assetless is ABSENT, not empty)
    /// each refuse typed, never guessed across and never repaired.
    /// The section's shape is the one the RED-commit witness
    /// hand-encoded (the specification the decoder landed).
    #[test]
    fn the_asset_bearing_form_is_versioned_and_fail_closed() {
        let hash = Hash::from_bytes(&[0xa5u8; 32]).unwrap();
        let reference = AssetRef {
            kind: AssetKind::StaticMesh,
            hash,
        };
        let bytes = asset_bearing_form_bytes([1.25, 0.0, -1.5], &[reference]);
        let object = SceneObject::decode(&bytes).expect("the asset-bearing form decodes");
        assert_eq!(object.id, 1);
        assert_eq!(object.name, "Crate");
        assert_eq!(object.translation, [1.25, 0.0, -1.5]);
        assert_eq!(object.assets, vec![reference]);

        // The round-trip: the decoded object re-encodes to the same
        // bytes (canonical — one form per value).
        assert_eq!(object.encode(), bytes);

        // A wrong version tag refuses typed (never a guess across
        // versions).
        let mut future = base_form_bytes([1.25, 0.0, -1.5]);
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/assets/2");
        encoder.write_count(1);
        encoder.write_u64(0);
        encoder.write_bytes(&[0xa5u8; 32]);
        future.extend_from_slice(&encoder.into_bytes());
        assert_eq!(
            SceneObject::decode(&future).unwrap_err(),
            engine_core::SaveError::Domain {
                expected: "postrust/editor-scene/assets/1",
                observed: "postrust/editor-scene/assets/2".to_owned(),
            },
            "a future section version refuses typed"
        );

        // An unknown kind discriminant refuses typed.
        let mut unknown = base_form_bytes([1.25, 0.0, -1.5]);
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/assets/1");
        encoder.write_count(1);
        encoder.write_u64(7);
        encoder.write_bytes(&[0xa5u8; 32]);
        unknown.extend_from_slice(&encoder.into_bytes());
        assert_eq!(
            SceneObject::decode(&unknown).unwrap_err(),
            engine_core::SaveError::Enum {
                section: "postrust/editor-scene/assets/1",
                discriminant: 7,
            },
            "an unknown kind discriminant refuses typed"
        );

        // A duplicate identity refuses typed (one asset, one
        // reference).
        assert_eq!(
            SceneObject::decode(&asset_bearing_form_bytes(
                [1.25, 0.0, -1.5],
                &[reference, reference]
            ))
            .unwrap_err(),
            engine_core::SaveError::Duplicate {
                section: "postrust/editor-scene/assets/1",
                seq: 1,
            },
            "a duplicate identity refuses typed"
        );

        // A noncanonical (descending) order refuses typed.
        let lower = AssetRef {
            kind: AssetKind::StaticMesh,
            hash: Hash::from_bytes(&[0x14u8; 32]).unwrap(),
        };
        assert_eq!(
            SceneObject::decode(&asset_bearing_form_bytes(
                [1.25, 0.0, -1.5],
                &[reference, lower]
            ))
            .unwrap_err(),
            engine_core::SaveError::Order {
                section: "postrust/editor-scene/assets/1",
            },
            "a descending reference order refuses typed"
        );

        // An EMPTY section refuses typed: the encoder never emits
        // one (assetless is ABSENT), so it is a noncanonical form.
        let mut empty = base_form_bytes([1.25, 0.0, -1.5]);
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/assets/1");
        encoder.write_count(0);
        empty.extend_from_slice(&encoder.into_bytes());
        assert_eq!(
            SceneObject::decode(&empty).unwrap_err(),
            engine_core::SaveError::Integrity("editor-scene/empty-asset-section"),
            "an empty asset section refuses typed"
        );
    }

    /// Confirms the helper round-trips a moved scene against the
    /// base encode path (the old-form bytes are the base bytes).
    #[test]
    fn the_hand_built_base_form_matches_the_base_encode() {
        let moved = SceneObject {
            translation: [1.25, 0.0, -1.5],
            ..SceneObject::default()
        };
        assert_eq!(
            base_form_bytes([1.25, 0.0, -1.5]),
            moved.encode(),
            "the hand-built old form and the base encode agree"
        );
    }

    /// WITNESS (dedup, §1d): the same admitted bytes registered
    /// twice are ONE asset — one identity, one file in the store,
    /// named by the identity, holding exactly the offered bytes —
    /// and the identity is stable across projects and runs (the
    /// existing content-hash form is deterministic: identical bytes
    /// produce identical identity and file bytes, the
    /// platform-uniform path form).
    #[test]
    fn the_same_admitted_bytes_register_one_asset_with_one_identity() {
        let root = scratch_root();
        let dir = root.join("project");
        let project = ProjectService::create(&dir).unwrap();
        let bytes = admitted_bytes(b"m5b-dedup-payload", 512);
        let first = project
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap();
        let second = project
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap();
        assert_eq!(
            first, second,
            "the same bytes register one asset with one identity"
        );

        let store = dir.join(ASSET_DIR);
        let mut names: Vec<String> = fs::read_dir(&store)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names.len(), 1, "one file for one identity");
        assert_eq!(
            names[0],
            first.hash.hex(),
            "the file is named by the identity (the canonical display form)"
        );
        assert_eq!(
            fs::read(store.join(&names[0])).unwrap(),
            bytes,
            "the stored file holds exactly the offered bytes"
        );
        assert_eq!(
            project.read_asset(&first).unwrap(),
            bytes,
            "the read path returns the same bytes"
        );

        // The double-run identity: a second fresh project fed the
        // same bytes derives the same identity and the same file
        // bytes (deterministic, platform-uniform).
        let twin_dir = root.join("twin");
        let twin = ProjectService::create(&twin_dir).unwrap();
        let again = twin
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap();
        assert_eq!(again, first, "the identity is stable across projects");
        assert_eq!(
            fs::read(twin_dir.join(ASSET_DIR).join(first.hash.hex())).unwrap(),
            bytes,
            "the twin's file holds the same bytes under the same name"
        );
        // The close-before-cleanup discipline.
        project.close().unwrap();
        twin.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (reimport detection, §1d): different bytes are a NEW
    /// identity — a new file beside the old (the journal may still
    /// reference it), and the scene holds BOTH references after
    /// both are attached, in the canonical order, recovered exactly
    /// through save/quit/reopen.
    #[test]
    fn different_admitted_bytes_are_a_new_identity() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let first = project
            .register_asset(AssetKind::StaticMesh, admitted_bytes(b"m5b-asset-a", 256))
            .unwrap();
        let second = project
            .register_asset(AssetKind::StaticMesh, admitted_bytes(b"m5b-asset-b", 256))
            .unwrap();
        assert_ne!(
            first.hash, second.hash,
            "different bytes are a new identity"
        );
        assert_eq!(
            fs::read_dir(dir.join(ASSET_DIR)).unwrap().count(),
            2,
            "one file per identity, the old file preserved"
        );

        project.attach_asset(first).unwrap();
        project.attach_asset(second).unwrap();
        project.close().unwrap();

        let reopened = ProjectService::open(&dir).unwrap();
        let mut expected = vec![first, second];
        expected.sort_by_key(|reference| reference.hash);
        assert_eq!(
            reopened.asset_references(),
            expected.as_slice(),
            "both references survive the round-trip in canonical order"
        );
        assert!(
            reopened.read_asset(&first).is_ok() && reopened.read_asset(&second).is_ok(),
            "both assets remain readable"
        );
        reopened.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the preservation rule, §1d — the M5 exit
    /// demonstration's failed-reimport leg): a failed reimport
    /// preserves the last working asset. The new bytes are
    /// inadmissible (no well-formed leading domain tag): the
    /// registration refuses TYPED, having touched nothing — the
    /// store still holds exactly the working asset, the working
    /// asset remains readable with its bytes unchanged, and the
    /// project remains usable (the scene keeps the reference, an
    /// edit still saves, the round-trip recovers the reference and
    /// the asset).
    #[test]
    fn a_failed_reimport_preserves_the_last_working_asset() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let bytes = admitted_bytes(b"m5b-working-asset", 512);
        let reference = project
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap();
        project.attach_asset(reference).unwrap();
        project.close().unwrap();

        let mut project = ProjectService::open(&dir).unwrap();
        let refused = project.register_asset(
            AssetKind::StaticMesh,
            b"not an admitted asset form".to_vec(),
        );
        assert!(
            matches!(refused, Err(AssetError::Inadmissible { .. })),
            "the refusal is typed: {refused:?}"
        );

        // The last working asset remains usable, its file intact.
        assert_eq!(
            project.read_asset(&reference).unwrap(),
            bytes,
            "the working asset's bytes are unchanged"
        );
        assert_eq!(
            fs::read_dir(dir.join(ASSET_DIR)).unwrap().count(),
            1,
            "the refused registration wrote nothing"
        );

        // The project remains usable: the scene keeps the
        // reference, an edit still saves, and the round-trip
        // recovers both.
        project
            .move_object(project.object().id, [2.0, 0.0, -1.0])
            .unwrap();
        project.close().unwrap();
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened.asset_references(),
            &[reference],
            "the scene still records the working asset"
        );
        assert_eq!(
            reopened.read_asset(&reference).unwrap(),
            bytes,
            "the working asset round-trips"
        );
        reopened.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the missing/corrupt refusals, §3's clear refusals
    /// — the M5 exit demonstration's missing-asset leg): a scene
    /// reference whose file is gone refuses AT READ with a TYPED
    /// error while the project stays usable — reopen is clean, the
    /// scene keeps the reference, edits still save — and restoring
    /// the file HEALS (content addressing: any copy of the right
    /// bytes). A file tampered at the identity path refuses typed
    /// as corrupt — never repaired, never a panic (the na3
    /// lesson).
    #[test]
    fn a_missing_or_corrupt_asset_refuses_cleanly_with_the_project_usable() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let bytes = admitted_bytes(b"m5b-missing-asset", 256);
        let reference = project
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap();
        project.attach_asset(reference).unwrap();
        project.close().unwrap();

        // The missing asset: the file is gone, the project reopens
        // clean and stays usable, the read refuses typed.
        fs::remove_file(dir.join(ASSET_DIR).join(reference.hash.hex())).unwrap();
        let mut project = ProjectService::open(&dir).unwrap();
        assert!(
            matches!(
                project.read_asset(&reference),
                Err(AssetError::Missing { .. })
            ),
            "the missing asset refuses typed"
        );
        assert_eq!(
            project.asset_references(),
            &[reference],
            "the scene keeps the reference (the project is usable without the bytes)"
        );
        project
            .move_object(project.object().id, [3.0, 0.0, -1.0])
            .unwrap();
        project.close().unwrap();

        // Restoring the file heals the reference.
        fs::write(dir.join(ASSET_DIR).join(reference.hash.hex()), &bytes).unwrap();
        let mut reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened.read_asset(&reference).unwrap(),
            bytes,
            "restoring the file heals the reference"
        );

        // The corrupt asset: garbage at the identity path refuses
        // typed — never repaired — and the project still works.
        fs::write(dir.join(ASSET_DIR).join(reference.hash.hex()), b"tampered").unwrap();
        assert!(
            matches!(
                reopened.read_asset(&reference),
                Err(AssetError::Corrupt { .. })
            ),
            "a file that does not hash to its name refuses typed"
        );
        reopened
            .move_object(reopened.object().id, [4.0, 0.0, -1.0])
            .unwrap();
        reopened.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (journal flatness, §1d / AGENTS.md priority 3 — the
    /// K-slope pattern): registering an asset adds NO persistence
    /// growth whatever its size (the registration writes only the
    /// asset file), and the scene revision that records the
    /// reference grows by the FIXED reference cost, not by the
    /// asset's volume — a small asset and a large asset attached
    /// through identical twin histories leave the persistence files
    /// (the journal and the store database) at IDENTICAL sizes, and
    /// the large asset's bytes appear in NEITHER file: the bytes
    /// live only in the assets dir.
    #[test]
    fn journal_growth_is_flat_in_asset_volume() {
        let root = scratch_root();
        let dir = root.join("project");
        ProjectService::create(&dir).unwrap().close().unwrap();
        let twin_dir = root.join("twin");
        ProjectService::create(&twin_dir).unwrap().close().unwrap();
        // The twin control: identical histories start identical.
        assert_eq!(
            (size(&dir.join("journal.t1")), size(&dir.join("store.db"))),
            (
                size(&twin_dir.join("journal.t1")),
                size(&twin_dir.join("store.db"))
            ),
            "the twin projects start byte-size identical"
        );

        // The large asset (a MiB, a unique marker inside).
        let large_marker = b"m5b-large-asset";
        let large = admitted_bytes(large_marker, 1024 * 1024);
        let mut project = ProjectService::open(&dir).unwrap();
        let before = (size(&dir.join("journal.t1")), size(&dir.join("store.db")));
        let reference = project
            .register_asset(AssetKind::StaticMesh, large.clone())
            .unwrap();
        let after_register = (size(&dir.join("journal.t1")), size(&dir.join("store.db")));
        assert_eq!(
            after_register, before,
            "registering a MiB asset adds no journal or store growth"
        );
        project.attach_asset(reference).unwrap();
        project.close().unwrap();
        let after_large = (size(&dir.join("journal.t1")), size(&dir.join("store.db")));

        // The small asset (a KiB) through the identical twin
        // history.
        let small_marker = b"m5b-small-asset";
        let small = admitted_bytes(small_marker, 1024);
        let mut twin = ProjectService::open(&twin_dir).unwrap();
        let twin_before = (
            size(&twin_dir.join("journal.t1")),
            size(&twin_dir.join("store.db")),
        );
        let small_reference = twin.register_asset(AssetKind::StaticMesh, small).unwrap();
        let twin_after_register = (
            size(&twin_dir.join("journal.t1")),
            size(&twin_dir.join("store.db")),
        );
        assert_eq!(
            twin_after_register, twin_before,
            "registering a KiB asset adds no journal or store growth"
        );
        twin.attach_asset(small_reference).unwrap();
        twin.close().unwrap();
        let after_small = (
            size(&twin_dir.join("journal.t1")),
            size(&twin_dir.join("store.db")),
        );

        // The K-slope: the attach's persistence growth is IDENTICAL
        // for the KiB and the MiB asset — the reference is
        // fixed-size, the bytes never route through.
        assert_eq!(
            (after_large.0 - before.0, after_large.1 - before.1),
            (after_small.0 - twin_before.0, after_small.1 - twin_before.1),
            "persistence growth is flat in asset volume (the small and large attaches grow the files identically)"
        );

        // The direct proof the bytes never routed: the large
        // asset's marker appears in neither persistence file of
        // either twin.
        for project_dir in [&dir, &twin_dir] {
            for file in ["journal.t1", "store.db"] {
                let persisted = fs::read(project_dir.join(file)).unwrap();
                assert!(
                    !contains(&persisted, large_marker),
                    "the large asset's bytes live only in the assets dir ({file})"
                );
            }
        }
        fs::remove_dir_all(root).unwrap();
    }
}
