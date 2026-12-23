//! The alpha's sample-project generator + its battery — M5's last
//! assembly step (the m5e lane; Route A of the m5d stop-and-record,
//! ratified in the lane brief: IN-CRATE, NO public API change —
//! Route B, publishing the store seam, stays the owner's call and
//! is never taken). The whole module is TEST-TIER: nothing here
//! compiles into the release exe or the headless composition (the
//! `#[cfg(all(test, feature = "presentation"))]` declaration in
//! `app.rs`), because the generator is an ASSEMBLY step the owner
//! runs when building the portable alpha
//! (`docs/engineering-excellence/ALPHA-PORTABLE.md`, recipe step
//! 3), not a product surface.
//!
//! ## The entry point (the survey's recorded choice)
//!
//! The owner invokes the generator as an `#[ignore]`d test reading
//! its target from `POSTRUST_SAMPLE_PROJECT` — the lavapipe
//! `#[ignore]` invocation precedent (the only in-tree form for
//! "run this explicitly, never in CI"):
//!
//! ```text
//! POSTRUST_SAMPLE_PROJECT=<alpha>/sample-project \
//!   cargo test --release -p engine-slice --lib -- \
//!   --ignored --nocapture generate_the_sample_project
//! ```
//!
//! The release profile reuses the artifacts the recipe's step 1
//! already built, and nothing beyond cargo is needed (assembly
//! already requires cargo for the release build; §1e's
//! "no packaging tooling" is about installer/packaging
//! dependencies, not a cargo invocation). REJECTED alternatives:
//! a `src/bin/` target (the crate carries no bin-but-main
//! precedent; a second permanent production target would compile
//! in every gate for a rare assembly step — priority 8 — and its
//! headless arm would need an empty-main cfg shim); a script (the
//! §1e default is a documented copy list, and a generator script
//! outside the crate could not reach the in-crate seam this module
//! exists to drive).
//!
//! ## What is driven, and what stays hub-private (the visibility
//! record)
//!
//! The m5d stop-and-record named the wall: the store seam
//! (`register_asset`/`attach_asset`/`read_asset`) is
//! `pub(in crate::app)` and the hub's import-form state machine is
//! private to `app/hub/import.rs`. In-crate (Route A) the seam is
//! reachable; the hub's SCREEN state (`Hub`, `Action`,
//! `confirm_import`, `composed_scene`) is not — and this lane's
//! brief fences `hub.rs` read-only. The generator therefore drives
//! the hub's own DURABLE decision sequence, through the identical
//! landed functions in the identical order: read the file (typed),
//! `gltf::import` the source FIRST (fail-early — m5a's documented
//! seam contract; the store never receives bytes whose source
//! cannot parse), mint the admitted-mesh envelope, `register_asset`,
//! `attach_asset`, the Save gesture through `move_object` (the
//! pipeline's own no-op rule at the born translation), and the
//! graceful `close`. The screen-tier decisions around them (the
//! never-fight gates, the form routing, the placed composition's
//! staleness and production) write NO durable bytes: they are
//! private to `hub.rs` and witnessed by the m5c battery, which
//! drives the same flow through the real `Hub`. Never a
//! hand-assembled store — the product flow IS the authoring (the
//! m5d recorded choice).
//!
//! The assembly adds one decision the interactive flow does not
//! have: a fail-closed IDENTITY gate — the mesh must be the
//! committed sample crate mesh, so the scene records exactly the
//! pinned admitted-mesh identity (the alpha's contract), and the
//! target must live OUTSIDE the repo checkout (the m5d recorded
//! choice: the mesh is COMMITTED, the project is GENERATED AT
//! ASSEMBLY — a committed copy would freeze the scene format at
//! commit time).
//!
//! ## The envelope's wire form
//!
//! The hub's envelope minter is private; this module re-derives
//! the DOCUMENTED wire form through the public `Encoder` — the m5d
//! battery's own oracle precedent ("its doc is the wire
//! contract"). The pinned identity makes any drift from the hub's
//! form loud in both batteries at once.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use engine_core::{Decoder, Encoder};
use engine_persist::hash::{Hash, hash_object};
use engine_persist::{CanonicalMedium, SqliteMedium};

use super::ProjectService;
use super::gltf;
use super::journal::JournalUndo;
use super::scene::assets::AssetError;
use super::scene::{AssetKind, AssetRef, SCENE_FAMILY};

/// The admitted-mesh envelope's domain tag — the m5c import flow's
/// recorded wire contract (`gltf/envelope.rs`'s `ADMITTED_MESH_DOMAIN`;
/// the m5d battery pins the same literal through its own oracle).
const ADMITTED_MESH_DOMAIN: &str = "postrust/admitted-mesh/1";

/// The envelope's source-byte ceiling — the m5c flow's documented
/// checked maximum, mirrored here for the strip below (the readback
/// is bytes this module registered, always far under it).
const MAX_MESH_BYTES: u64 = 64 * 1024 * 1024;

/// The admitted-mesh identity the generated project's scene MUST
/// record — the m5d lane's measured pin over the committed
/// `sample/crate-mesh.glb` (the envelope over the source, hashed).
/// This is the alpha's contract: the sample project places exactly
/// the mesh the walkthrough imports, and reimporting that file
/// dedups onto the same identity (§1d's source-hash reimport
/// detection). A pin move here is a migration, never silent.
const PINNED_IDENTITY: &str = "0f1fdfa6a73cd7cc073b8c9acc9b4e343a39166cb5e7155a684faba6bd5d8051";

/// The generated project's authored-scene CONTENT identity — the
/// hash of [`expected_scene_content`] (the D2 v2 document: the
/// `/2` envelope around the born object plus its asset-reference
/// section carrying the pinned identity), REMEASURED from a live
/// generation at the D2 service migration (the m5b
/// pin-from-actuals discipline). This is the sample project's frozen
/// scene form: the two-run identity's deterministic surface, pinned
/// so any change to the scene wire form — or to what the generator
/// authors — moves it loudly. A pin move here is a migration, never
/// silent.
const PINNED_SCENE_CONTENT: &str =
    "cb7a0fc1043db3f591f40c232330f91d43d27a1946862df1bd80eb985beee8c6";

/// The sample crate mesh's committed location (compile-time
/// absolute — the m5d battery's own `CARGO_MANIFEST_DIR` pattern;
/// assembly runs from the repo, so the committed file is the
/// generator's input and the alpha's copy list ships the same
/// bytes).
fn sample_mesh() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../sample/crate-mesh.glb")
}

/// Mints the admitted-mesh envelope: the length-prefixed domain
/// tag, then the glTF source bytes under their own length prefix —
/// the documented wire form the glTF storage helper produces (its
/// doc is the contract; this re-derivation through the public
/// `Encoder` is the m5d battery's oracle precedent).
fn admitted_mesh_envelope(source: &[u8]) -> Vec<u8> {
    let mut encoder = Encoder::new();
    encoder.write_str(ADMITTED_MESH_DOMAIN);
    encoder.write_bytes(source);
    encoder.into_bytes()
}

/// Strips the envelope back to the glTF source bytes — the compose
/// path's own decode step (the placed scene's program derives from
/// the STORED bytes, never a stale in-memory copy).
fn admitted_mesh_source(envelope: &[u8]) -> Vec<u8> {
    let mut decoder = Decoder::new(envelope);
    decoder
        .read_domain(ADMITTED_MESH_DOMAIN)
        .expect("the registered envelope carries the domain tag");
    let source = decoder
        .read_bytes(MAX_MESH_BYTES, ADMITTED_MESH_DOMAIN)
        .expect("the registered envelope carries its source")
        .to_vec();
    decoder
        .finish()
        .expect("the registered envelope has no trailing bytes");
    source
}

/// The never-committed law's mechanical half: refuse a target inside
/// this checkout. The sample project is a DERIVED form generated at
/// assembly into the alpha directory; a copy inside the repo would
/// freeze the m5b scene format at commit time (the m5d recorded
/// choice). Best-effort for the owning tree: the compile-time
/// manifest path names this checkout, and a parent that does not
/// exist (or cannot be canonicalized) is `ProjectService::create`'s
/// own typed refusal, not this guard's.
fn refuse_repo_target(target: &Path) -> Result<(), String> {
    let absolute = std::path::absolute(target).map_err(|error| error.to_string())?;
    if let Some(parent) = absolute.parent()
        && let Ok(parent) = parent.canonicalize()
        && let Ok(checkout) = fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        && parent.starts_with(&checkout)
    {
        return Err(format!(
            "the sample project is generated at assembly into the alpha directory, never \
             committed into the repo (a committed copy would freeze the scene format) — {} \
             is inside the checkout {}",
            absolute.display(),
            checkout.display()
        ));
    }
    Ok(())
}

/// Authors the alpha's sample project at `target` from `mesh` and
/// returns the asset reference its scene records. THE PRODUCT FLOW
/// IS THE AUTHORING (never a hand-assembled store): the hub's own
/// durable decision sequence from `confirm_import`, through the
/// identical landed functions — read (typed), `gltf::import` FIRST
/// (fail-early: the store never receives bytes whose source cannot
/// parse), the envelope, `register_asset`, `attach_asset` — then the
/// Save gesture at the born translation (the hub's `move_object`
/// path; the pipeline's own no-op rule — nothing is dirty at the
/// born pose) and the graceful close. Two assembly-only gates ride
/// beside the flow: the IDENTITY gate (the mesh must be the
/// committed sample, so the scene records exactly the pinned
/// identity) and the repo-target guard above. The target directory
/// must not exist (`ProjectService::create` refuses it — the re-assembly
/// discipline is to remove the old `sample-project/` first).
fn generate_sample_project(target: &Path, mesh: &Path) -> Result<AssetRef, String> {
    refuse_repo_target(target)?;
    let source =
        fs::read(mesh).map_err(|error| format!("read the mesh {}: {error}", mesh.display()))?;
    gltf::import(&source).map_err(|refusal| format!("Import the mesh. {refusal}"))?;
    let envelope = admitted_mesh_envelope(&source);
    let identity = hash_object(&envelope);
    if identity.hex() != PINNED_IDENTITY {
        return Err(format!(
            "the mesh {} is not the pinned sample crate mesh: its admitted-mesh identity is \
             {} but the sample project must record {} — the committed bytes diverged \
             (regenerate with sample/generate_crate_mesh.py) or the pin moved without a \
             migration",
            mesh.display(),
            identity.hex(),
            PINNED_IDENTITY
        ));
    }
    let mut project = ProjectService::create(target)?;
    let reference = project
        .register_asset(AssetKind::StaticMesh, envelope)
        .map_err(|error| format!("Register the mesh. {error}"))?
        .reference;
    project
        .attach_asset(project.object().id, reference)
        .map_err(|error| format!("Attach the mesh reference. {error}"))?;
    let (id, translation) = {
        let object = project.object();
        (object.id, object.translation)
    };
    project.move_object(id, translation)?;
    project.close()?;
    Ok(reference)
}

/// The assembly entry point (ALPHA-PORTABLE.md's recipe step 3) —
/// the `#[ignore]`d invocation form, never run by the battery (it
/// writes a REAL project at a chosen target, not a scratch
/// witness). Run explicitly at assembly, from the repo, with the
/// release profile (it reuses the artifacts the recipe's step 1
/// already built):
///
/// ```text
/// POSTRUST_SAMPLE_PROJECT=<alpha>/sample-project \
///   cargo test --release -p engine-slice --lib -- \
///   --ignored --nocapture generate_the_sample_project
/// ```
///
/// The generation is its own witness: the recorded reference must
/// be the pinned identity, and the project directory must be the
/// generated form's exact shape (`store.db`, `journal.t1`, the
/// journal's empty `journal.t1.lock` flock husk, and
/// `assets/<identity>` — the writer's close leaves no SQLite
/// sidecars).
///
/// **The location-binding constraint (measured, see the relocated-
/// copy witness below):** the campaign's journal-root binding names
/// the ABSOLUTE path this generation runs at, and the ordinary
/// recovery refuses a relocated copy — generate the project at the
/// path it will be opened from, never elsewhere-then-copy.
#[test]
#[ignore = "the assembly generator (ALPHA-PORTABLE.md's recipe step 3): POSTRUST_SAMPLE_PROJECT=<the alpha's sample-project path> names the target — run explicitly at assembly, never inside the repo"]
fn generate_the_sample_project() {
    let target = std::env::var("POSTRUST_SAMPLE_PROJECT").unwrap_or_else(|_| {
        panic!(
            "the sample-project generator needs POSTRUST_SAMPLE_PROJECT=<the alpha \
             directory's sample-project path> — the exact command is documented in \
             docs/engineering-excellence/ALPHA-PORTABLE.md's assembly recipe"
        )
    });
    let target = PathBuf::from(target);
    let reference = generate_sample_project(&target, &sample_mesh())
        .unwrap_or_else(|error| panic!("generate the sample project: {error}"));
    assert_eq!(reference.kind, AssetKind::StaticMesh);
    assert_eq!(
        reference.hash.hex(),
        PINNED_IDENTITY,
        "the scene records the pinned admitted-mesh identity"
    );
    let mut shape: Vec<String> = fs::read_dir(&target)
        .expect("the generated project directory")
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    shape.sort();
    assert_eq!(
        shape,
        vec![
            "assets".to_owned(),
            "journal.t1".to_owned(),
            "journal.t1.lock".to_owned(),
            "store.db".to_owned()
        ],
        "the generated directory's exact shape"
    );
    eprintln!(
        "the sample project is generated at {} — the scene records the admitted-mesh \
         identity {}",
        target.display(),
        reference.hash.hex()
    );
}

/// The monotonic per-process scratch counter — the hub battery's
/// nonce discipline (parallel lib-test threads can draw the same
/// nanosecond on coarse clocks; the counter + pid cannot collide).
static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

fn scratch_root() -> PathBuf {
    let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
        "postrust-m5e-{}-{seq}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    root
}

/// The authored-scene revision's content identity, bytes, and
/// informational tick from a project's store — the same read-only
/// head→parent walk `scene::load` performs (the m5b battery's
/// `scene_content` precedent). This is the save's DETERMINISTIC
/// surface (the m2c finding, honestly composed through the sample):
/// the initial snapshot's byte order is per-instance, so whole-file
/// `store.db`/`journal.t1` comparison is unmeetable by any edit
/// path — the content object is what identical flows must reproduce
/// identically.
pub(in crate::app) fn scene_revision(dir: &Path) -> (Hash, Vec<u8>, u64) {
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
            return (*hash, content, record.tick);
        }
        next = record.parent;
    }
    panic!("no authored scene revision in {}", dir.display());
}

/// The expected v1 scene OBJECT bytes for the generated project —
/// the m5b battery's hand-built control form (independent of
/// `SceneObject::encode`): the born object (id 1, the name
/// "Crate", the born translation) plus the asset-reference section
/// carrying exactly the pinned identity.
fn expected_v1_scene_content() -> Vec<u8> {
    let pinned = Hash::from_hex(PINNED_IDENTITY).expect("the pinned identity is well-formed");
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
    encoder.write_bytes(pinned.as_bytes());
    encoder.into_bytes()
}

/// The expected scene content for the generated project at the D2
/// service boundary — a hand-built v2 envelope around the existing
/// hand-built v1 object bytes: `/2` domain, schema version 2, the
/// one-object watermark `next_id = 2`, count 1, then the v1 object
/// VERBATIM (the embed property). The envelope is assembled here
/// independently of `SceneDocument::encode`, so the pin is a wire
/// witness, not a re-encoding of the production path.
fn expected_scene_content() -> Vec<u8> {
    let mut envelope = Encoder::new();
    envelope.write_str("postrust/editor-scene/2");
    envelope.write_u32(2);
    envelope.write_u64(2);
    envelope.write_count(1);
    let mut bytes = envelope.into_bytes();
    bytes.extend_from_slice(&expected_v1_scene_content());
    bytes
}

/// WITNESS (the identity gate): a mesh that imports cleanly but is
/// NOT the committed sample (the BIN payload's first POSITION low
/// byte flipped — the m5d tooth's own proven-safe perturbation:
/// `-0.5` becomes `-0.50000006`, finite, the container, chunk
/// table, and JSON stay valid, so the subset importer admits it;
/// only the bytes differ) refuses at the assembly gate BEFORE
/// anything is authored — no project directory, and the typed
/// refusal names both identities and the correction path. The alpha
/// never assembles over a diverged mesh silently.
#[test]
fn the_generator_refuses_a_diverged_mesh_before_authoring() {
    let root = scratch_root();
    let mut diverged = fs::read(sample_mesh()).unwrap();
    let json_len = u32::from_le_bytes(diverged[12..16].try_into().unwrap()) as usize;
    let first_position = 12 + 8 + json_len + 8;
    diverged[first_position] ^= 0x01;
    let mesh = root.join("diverged.glb");
    fs::write(&mesh, diverged).unwrap();
    let target = root.join("sample-project");

    let refusal = generate_sample_project(&target, &mesh)
        .expect_err("a diverged mesh must refuse at the identity gate");
    assert!(
        refusal.contains("is not the pinned sample crate mesh"),
        "the refusal is the identity gate's typed message: {refusal}"
    );
    assert!(
        refusal.contains(PINNED_IDENTITY),
        "the refusal names the pinned identity: {refusal}"
    );
    assert!(!target.exists(), "nothing was authored");
    fs::remove_dir_all(root).unwrap();
}

/// WITNESS (the fail-early order, m5a's documented seam contract):
/// a corrupt mesh refuses at the IMPORT — the typed importer
/// message, the hub's own error-line prefix — with the store never
/// touched: no project directory, no assets file. The parse runs
/// before anything is written, exactly as `confirm_import` orders
/// it (the m5c lane's tooth-proven order).
#[test]
fn a_corrupt_mesh_refuses_at_import_with_the_store_untouched() {
    let root = scratch_root();
    let mesh = root.join("corrupt.glb");
    fs::write(&mesh, b"not a glTF file at all").unwrap();
    let target = root.join("sample-project");

    let refusal = generate_sample_project(&target, &mesh)
        .expect_err("a corrupt mesh must refuse at the import");
    assert_eq!(
        refusal,
        "Import the mesh. neither a GLB container nor a JSON text document — the M5 \
         subset reads the GLB binary form (magic 'glTF') or a bare JSON object",
        "the importer's own typed message, the hub's prefix"
    );
    assert!(
        !target.exists(),
        "the store never received the corrupt bytes"
    );
    fs::remove_dir_all(root).unwrap();
}

/// WITNESS (the never-committed law): a target inside the repo
/// checkout refuses typed — the sample project is generated at
/// assembly into the alpha directory, never committed (a committed
/// copy would freeze the scene format at commit time; the recorded
/// choice, with mechanical teeth).
#[test]
fn the_generator_refuses_a_target_inside_the_repo_tree() {
    let root = scratch_root();
    let checkout = fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
    let target = checkout.join("sample-project-inside-the-checkout");

    let refusal = generate_sample_project(&target, &sample_mesh())
        .expect_err("a target inside the checkout must refuse");
    assert!(
        refusal.contains("never committed into the repo"),
        "the refusal is the recorded choice's typed message: {refusal}"
    );
    assert!(!target.exists(), "nothing was authored");
    fs::remove_dir_all(root).unwrap();
}

/// WITNESS (the two-run byte-identity — the m5b bar composed
/// through the sample): two generation runs reproduce the same
/// deterministic save surfaces — the authored-scene revision's
/// content bytes (the hand-built expected form, independent of
/// `SceneObject::encode`), its content identity, its revision tick,
/// and the asset file's bytes (the envelope over the committed
/// source, named by the pinned identity) — and each project
/// directory is the shipped form exactly as the generation left it
/// (the copy list's three entries plus the journal's empty flock
/// husk; the writer's close leaves no SQLite sidecars). The
/// whole-file surfaces are the m2c instance-specific finding
/// composed through the sample (measured in the lane report, never
/// asserted here): the campaign's initial snapshot carries
/// per-instance byte order, so `store.db` and `journal.t1` are not
/// byte-comparable across creates.
#[test]
fn the_generated_project_is_deterministic_the_two_run_identity() {
    let root = scratch_root();
    fs::create_dir(root.join("run-one")).unwrap();
    fs::create_dir(root.join("run-two")).unwrap();
    let mesh = sample_mesh();
    let first = generate_sample_project(&root.join("run-one/sample-project"), &mesh)
        .expect("run one generates");
    let second = generate_sample_project(&root.join("run-two/sample-project"), &mesh)
        .expect("run two generates");
    assert_eq!(
        first, second,
        "the recorded reference is stable across runs"
    );
    assert_eq!(second.hash.hex(), PINNED_IDENTITY);

    // THE SHIPPED FORM, captured before any read-only walk: the
    // writer's close leaves NO SQLite sidecars (measured through
    // the landed CLI: create/close and edit/close are clean) — the
    // -wal/-shm husks a read-only connection leaves behind appear
    // only after a READ, so the copy-list form is the dir exactly
    // as the generation left it.
    let source = fs::read(&mesh).unwrap();
    for run in ["run-one", "run-two"] {
        let project = root.join(run).join("sample-project");
        let mut shape: Vec<String> = fs::read_dir(&project)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        shape.sort();
        assert_eq!(
            shape,
            vec![
                "assets".to_owned(),
                "journal.t1".to_owned(),
                "journal.t1.lock".to_owned(),
                "store.db".to_owned()
            ],
            "the generated directory's exact shape ({run}) — the copy list's three \
             entries plus the journal's empty flock husk"
        );
        let assets = project.join("assets");
        let names: Vec<String> = fs::read_dir(&assets)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(
            names,
            [PINNED_IDENTITY.to_owned()],
            "one asset file, named by the pinned identity ({run})"
        );
        assert_eq!(
            fs::read(assets.join(PINNED_IDENTITY)).unwrap(),
            admitted_mesh_envelope(&source),
            "the stored bytes are the envelope over the committed source ({run})"
        );
    }

    let (hash_one, bytes_one, tick_one) = scene_revision(&root.join("run-one/sample-project"));
    let (hash_two, bytes_two, tick_two) = scene_revision(&root.join("run-two/sample-project"));
    assert_eq!(
        bytes_one, bytes_two,
        "the scene revision content is byte-identical across runs"
    );
    assert_eq!(
        bytes_one,
        expected_scene_content(),
        "the content is the hand-built expected form"
    );
    assert_eq!(hash_one, hash_two, "the content identity is stable");
    assert_eq!(
        hash_one.hex(),
        hash_object(&expected_scene_content()).hex(),
        "the store's content ref is the hash of the expected form"
    );
    assert_eq!(
        hash_one.hex(),
        PINNED_SCENE_CONTENT,
        "the generated scene's content identity is the frozen pin"
    );
    assert_eq!(tick_one, tick_two, "the revision tick is stable");
    fs::remove_dir_all(root).unwrap();
}

/// WITNESS (the reopen round-trip): the generated project reopens
/// with the reference, the translation, and the composition's whole
/// input set intact — the merge itself is the hub's private surface
/// (m5c's own witness); what the store round-trips is the reference
/// plus the asset bytes plus the authored translation, from which
/// the compose reproduces the same placed scene. The MOVED leg
/// proves a non-trivial translation round-trips through the
/// product's own save path (`move_object` — the hub's Save gesture
/// and the `--app move` scaffold's shared path), with the m4b
/// adapter's recovered tail surviving the restart (the
/// walkthrough's Ctrl+Z-after-reopen claim, over the generated
/// project).
#[test]
fn the_generated_project_reopens_with_the_reference_translation_and_composition_intact() {
    let root = scratch_root();
    let mesh = sample_mesh();
    let reference =
        generate_sample_project(&root.join("sample-project"), &mesh).expect("the generation");
    let source = fs::read(&mesh).unwrap();

    // THE REOPEN at the born pose.
    let mut project =
        ProjectService::open(&root.join("sample-project")).expect("the reopen is clean");
    assert_eq!(project.object().id, 1);
    assert_eq!(project.object().translation, [0.0; 3]);
    assert_eq!(project.object().assets, vec![reference]);
    let stored = project
        .read_asset(&reference)
        .expect("the asset reads back");
    assert_eq!(
        stored,
        admitted_mesh_envelope(&source),
        "the readback is the envelope over the source"
    );
    assert_eq!(
        admitted_mesh_source(&stored),
        source,
        "the envelope strips back to the source"
    );
    assert_eq!(
        gltf::import(&admitted_mesh_source(&stored)).expect("the readback re-imports"),
        gltf::import(&source).expect("the direct import"),
        "the compose's readback-derived program equals the direct import (the m5c \
         recorded property: the decoded program derives from the STORED bytes)"
    );

    // THE MOVED leg: the product's own save path, then the graceful
    // close and reopen (the m2c restart check's translation).
    project
        .move_object(1, [1.25, 0.0, -1.5])
        .expect("the edit saves");
    project.close().expect("the close");
    let reopened =
        ProjectService::open(&root.join("sample-project")).expect("the second reopen is clean");
    assert_eq!(reopened.object().translation, [1.25, 0.0, -1.5]);
    assert_eq!(
        reopened.object().assets,
        vec![reference],
        "the reference survives the edit cycle"
    );
    assert_eq!(
        reopened.read_asset(&reference).unwrap(),
        stored,
        "the asset is unchanged by the edit cycle"
    );
    assert_eq!(
        JournalUndo::recover(&reopened).depth(),
        1,
        "the m4b adapter recovers the move as the restart-surviving undo history"
    );
    reopened.close().expect("the close");
    fs::remove_dir_all(root).unwrap();
}

/// WITNESS (the missing-asset leg through the GENERATED project —
/// the M5 exit demonstration's refusal, store half): the asset file
/// deleted, the reopen is CLEAN (the missing asset refuses at USE,
/// not at open) with the typed `Missing` at the compose's own read,
/// the scene keeps the reference, an edit still saves, a tampered
/// file at the identity path refuses `Corrupt` typed (never
/// repaired), and restoring the file HEALS. The crate-mesh fallback
/// that renders while the compose refuses is the hub's own surface,
/// witnessed by the m5c battery's same-shaped leg.
#[test]
fn a_missing_asset_refuses_at_use_with_the_project_usable() {
    let root = scratch_root();
    let reference = generate_sample_project(&root.join("sample-project"), &sample_mesh())
        .expect("the generation");
    let asset = root
        .join("sample-project/assets")
        .join(reference.hash.hex());
    let envelope = fs::read(&asset).unwrap();

    // THE MISSING asset: clean reopen, typed refusal at use.
    fs::remove_file(&asset).unwrap();
    let mut project = ProjectService::open(&root.join("sample-project"))
        .expect("the reopen is clean — the missing asset refuses at use, not at open");
    assert_eq!(
        project.object().assets,
        vec![reference],
        "the scene keeps the reference"
    );
    match project.read_asset(&reference) {
        Err(AssetError::Missing { hash }) => assert_eq!(hash, reference.hash),
        other => panic!("the missing asset refuses typed at use, not {other:?}"),
    }
    project
        .move_object(1, [0.5, 0.0, 0.5])
        .expect("edits still save while the asset is unusable");
    project.close().expect("the close");

    // THE CORRUPT asset: garbage at the identity path refuses typed
    // — never repaired.
    fs::write(&asset, b"tampered").unwrap();
    let again =
        ProjectService::open(&root.join("sample-project")).expect("the corrupt reopen is clean");
    match again.read_asset(&reference) {
        Err(AssetError::Corrupt { hash }) => assert_eq!(hash, reference.hash),
        other => panic!("the corrupt asset refuses typed at use, not {other:?}"),
    }
    again.close().expect("the close");

    // THE HEAL: the right bytes back at the identity path.
    fs::write(&asset, &envelope).unwrap();
    let healed = ProjectService::open(&root.join("sample-project")).expect("the healed reopen");
    assert_eq!(
        healed.read_asset(&reference).unwrap(),
        envelope,
        "restoring the file heals at the next use"
    );
    healed.close().expect("the close");
    fs::remove_dir_all(root).unwrap();
}

/// WITNESS (the location binding — the recipe's constraint with
/// teeth): a project directory is BOUND to the absolute path it was
/// created at (the campaign's write-once journal-root binding, a
/// landed PERSIST contract — `ProjectService::create` publishes it naming
/// the journal's location, and the ordinary recovery refuses a
/// foreign or relocated root). A relocated copy of the generated
/// project therefore refuses at the open with the typed
/// `journal-root/location-mismatch`, while the ORIGINAL at its own
/// path still opens clean — the copy is untouched evidence, never
/// repaired or re-bound (the isolated-copy join exists only for the
/// backup-verification path, with expected provenance, and never
/// rebinds). THE ASSEMBLY RULE this pins: generate the sample
/// project at the path it will be opened from; a pre-generated
/// project shipped inside a moved directory (a portable alpha
/// unzipped elsewhere) does NOT open — the shipped-sample-project
/// question that raises is recorded for the owner in
/// ALPHA-PORTABLE.md, not decided here.
#[test]
fn a_relocated_copy_of_the_generated_project_refuses_typed() {
    let root = scratch_root();
    let reference = generate_sample_project(&root.join("sample-project"), &sample_mesh())
        .expect("the generation");
    let original = root.join("sample-project");

    // THE RELOCATED COPY: the whole directory, byte-for-byte.
    let relocated = root.join("relocated");
    fs::create_dir(&relocated).unwrap();
    copy_dir_recursive(&original, &relocated);
    let refusal = match ProjectService::open(&relocated) {
        Ok(project) => panic!(
            "a relocated project must refuse at the ordinary open, but {} recovered",
            project.root().display()
        ),
        Err(refusal) => refusal.to_string(),
    };
    assert!(
        refusal.contains("journal-root/location-mismatch"),
        "the refusal is the write-once binding's typed location mismatch: {refusal}"
    );

    // THE ORIGINAL is untouched by the copy's refusal: it still
    // opens clean at its own path, reference and translation intact.
    let project = ProjectService::open(&original).expect("the original still opens clean");
    assert_eq!(project.object().assets, vec![reference]);
    assert_eq!(project.object().translation, [0.0; 3]);
    project.close().expect("the close");
    fs::remove_dir_all(root).unwrap();
}

/// Copies a directory tree recursively (the relocated-copy
/// witness's own hands — the test tier keeps no dependency on an
/// external copy tool).
fn copy_dir_recursive(source: &Path, target: &Path) {
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let to = target.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            fs::create_dir(&to).unwrap();
            copy_dir_recursive(&entry.path(), &to);
        } else {
            fs::copy(entry.path(), &to).unwrap();
        }
    }
}
