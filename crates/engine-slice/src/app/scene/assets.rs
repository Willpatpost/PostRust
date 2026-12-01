//! M5 §1d (OWNER-RATIFIED) — the assets-as-files battery's format
//! leg, witness-first: the three hard format bars of the scene's
//! asset-reference extension, witnessed BEFORE the extension exists
//! (the m4b f69c1c4 precedent — the witnesses compile against BASE
//! surfaces alone, so the base's own behavior is the RED control).
//!
//! The bars (the determinism law, AGENTS.md priority 9):
//!
//! 1. **Assetless byte-identity** — a project with NO assets saves
//!    BYTE-IDENTICAL to the current form: the reference section is
//!    ABSENT, never empty. The pinned bytes below were MEASURED at
//!    the base tree 1e9e721 (the post-#133 main, before this lane):
//!    both the born scene's content and a moved scene's content —
//!    every existing pin must hold through the extension.
//! 2. **Old-form readability** — a project created BEFORE this
//!    change reopens clean: the base wire form (no trailing
//!    section) decodes, and a real assetless project round-trips.
//! 3. **The asset-bearing form decodes** — the extended form (the
//!    base fields plus a trailing subset-scoped asset-reference
//!    section) decodes. RED at the base tree by construction: the
//!    base decoder is fail-closed on trailing bytes, so this
//!    witness's Ok is exactly the behavior the extension adds —
//!    and its hand-encoded bytes are the format specification the
//!    implementation must match.

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use engine_core::Encoder;
    use engine_persist::hash::Hash;
    use engine_persist::{CanonicalMedium, SqliteMedium};

    use super::super::super::Project;
    use super::super::{SCENE_FAMILY, SceneObject};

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

    /// WITNESS (assetless byte-identity, the first hard bar): a
    /// project with NO assets saves byte-identical to the base form
    /// — both the BORN scene's content and a MOVED scene's content
    /// equal the bytes MEASURED at the base tree 1e9e721, the born
    /// revision's content identity equals the pinned hash, the pure
    /// `encode` of the default object is the same pinned form, and
    /// the assetless project's directory carries no `assets` store
    /// (the directory is created lazily by the first registration,
    /// never eagerly at create — the on-disk form of an assetless
    /// project is untouched).
    #[test]
    fn the_assetless_scene_saves_byte_identical_to_the_base_form() {
        let root = scratch_root();
        let dir = root.join("project");
        let project = Project::create(&dir).unwrap();
        project.close().unwrap();

        let (hash, born) = scene_content(&dir);
        assert_eq!(
            born,
            bytes_from_hex(PINNED_BASE_BORN_FORM),
            "the born scene's content is byte-identical to the base form"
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
            !dir.join("assets").exists(),
            "an assetless project carries no assets directory"
        );

        // The save path's own bytes after the walkthrough edit: the
        // moved scene's content is the base form's moved bytes.
        let mut project = Project::open(&dir).unwrap();
        project
            .move_object(project.object().id, [1.25, 0.0, -1.5])
            .unwrap();
        project.close().unwrap();
        let (_, moved) = scene_content(&dir);
        assert_eq!(
            moved,
            bytes_from_hex(PINNED_BASE_MOVED_FORM),
            "the moved scene's content is byte-identical to the base form"
        );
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

        let root = scratch_root();
        let dir = root.join("project");
        let project = Project::create(&dir).unwrap();
        let born = project.object().translation;
        project.close().unwrap();
        let reopened = Project::open(&dir).unwrap();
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

    /// WITNESS (the asset-bearing form decodes, the third hard
    /// bar's RED half): the extended form — the base fields plus a
    /// trailing subset-scoped asset-reference section — decodes.
    /// The section's hand-encoded shape below IS the specification:
    /// the versioned section domain tag, the reference count, then
    /// per reference the kind discriminant and the 32 identity
    /// bytes. RED at the base tree by construction (the base
    /// decoder is fail-closed on trailing bytes — the refusal is
    /// the typed `Trailing` error, never a misread); the extension
    /// lands exactly this decode.
    #[test]
    fn the_asset_bearing_scene_form_decodes() {
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/1");
        encoder.write_u64(1);
        encoder.write_str("Crate");
        encoder.write_u32(1.25f32.to_bits());
        encoder.write_u32(0.0f32.to_bits());
        encoder.write_u32((-1.5f32).to_bits());
        encoder.write_str("postrust/editor-scene/assets/1");
        encoder.write_count(1);
        encoder.write_u64(0);
        encoder.write_bytes(&[0xa5u8; 32]);
        let bytes = encoder.into_bytes();
        match SceneObject::decode(&bytes) {
            Ok(object) => {
                assert_eq!(object.id, 1);
                assert_eq!(object.name, "Crate");
                assert_eq!(object.translation, [1.25, 0.0, -1.5]);
            }
            Err(error) => panic!("the asset-bearing scene form must decode: {error}"),
        }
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
}
