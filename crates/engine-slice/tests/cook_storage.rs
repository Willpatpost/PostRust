//! The overnight B2+B7 phase-2 round-trip ladder (the isolated
//! project round-trip PROTOTYPE — owner-gated for any live wire
//! change, public compatibility promise or valuable-project rollout;
//! everything here runs on DISPOSABLE projects under the test
//! runner's temp dir, removed at each test's end).
//!
//! # The ladder this battery draws
//!
//! **import → cook → acknowledge → remove source access → restart
//! in a FRESH process → evict → reload → compare → back up →
//! restore into a clean location**: the parent test authors a
//! project whose ONLY texture is a cooked swatch inside the
//! `postrust/cook-texture/1` envelope (the import source file
//! lives OUTSIDE the project and is moved out of reach before the
//! runtime half), then a genuinely fresh PROCESS (this same test
//! binary, driven by `--exact` + an environment variable — the
//! cli_corpus joint-acceptance pattern) reopens the project and
//! loads the texture from the STORE alone, byte-compared against an
//! oracle file. The backup leg (`backup_campaign` →
//! `restore_backup`, the FA-11 asset-inclusive set) restores the
//! project into a CLEAN location, and a second fresh process
//! reloads the restored pair byte-identically. In the device run each
//! process also renders and replaces the stored texture. The parent
//! compares the complete images before and after restoration.
//!
//! **draw via B → evict → reload → compare** (the `#[ignore]` device
//! leg, the E4 internal-integration ladder's pattern in this lane's
//! own file): the envelope-loaded texture attaches through the
//! EXPERIMENTAL per-material sampler policy (the direction — the
//! default promotion stays owner-gated), a second store load
//! replaces the drawn generation, the captures are byte-identical,
//! a TAMPERED asset file refuses typed while the drawn scene keeps
//! drawing the last good byte-exactly, and the healed file reloads.
//!
//! The renderer supplies the cook types and SQLite supplies the project
//! store and backup APIs. Only the ignored cases require a drawable.

#![cfg(all(feature = "presentation", feature = "sqlite"))]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use engine_renderer::textures::TextureRole;
use engine_renderer::{TextureAsset, TextureExtent};

use engine_slice::app::{
    AssetKind, AssetRef, ProjectService, cook_texture_envelope, parse_cook_texture_envelope,
};
use engine_slice::backup::{backup_campaign, restore_backup};

/// The child-role environment variable (the parent spawns this same
/// binary with `--exact` + this variable set; the child legs are
/// otherwise no-ops, so the ordinary matrix run is count-stable).
const CHILD: &str = "COOK2_CHILD_TARGET";
const DRAW: &str = "COOK2_CHILD_VULKAN";

/// The monotonic per-process scratch counter (the nonce discipline:
/// parallel threads can draw the same nanosecond on coarse clocks;
/// the counter + pid cannot collide).
static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

fn scratch_root(name: &str) -> PathBuf {
    let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
        "postrust-cook2-{name}-{}-{seq}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    root
}

/// A generated RGBA8 swatch (the cook battery's own fixture class —
/// no acquired content), reconstructible in the child from the same
/// arithmetic.
fn swatch(width: u32, height: u32) -> TextureAsset {
    let mut bytes = vec![0_u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let index = ((y * width + x) * 4) as usize;
            bytes[index] = ((x * 5 + y * 3) % 251) as u8;
            bytes[index + 1] = ((x * 2 + y * 11) % 251) as u8;
            bytes[index + 2] = ((x * 13 + y * 7) % 251) as u8;
            bytes[index + 3] = 255;
        }
    }
    TextureAsset {
        bytes,
        extent: TextureExtent {
            width,
            height,
            bytes_per_texel: 4,
        },
        role: TextureRole::WorldMaterial,
        cooked: None,
    }
}

/// Cooks one swatch with an HONEST identity (the provenance law).
fn cooked_swatch(width: u32, height: u32) -> engine_renderer::cook::CookedAsset {
    cook_source(&swatch(width, height))
}

fn cook_source(source: &TextureAsset) -> engine_renderer::cook::CookedAsset {
    let TextureExtent { width, height, .. } = source.extent;
    let identity = engine_renderer::cook::SourceIdentity {
        name: format!("the ladder swatch {width}x{height}"),
        license: "generated — no acquired content".into(),
        source_sha256: engine_core::sha256::digest(&source.bytes),
    };
    engine_renderer::cook::cook_asset(source, &identity).expect("the swatch cooks")
}

/// The digest's lowercase hex (the oracle file's form).
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// THE LADDER'S PARENT HALF. The child half is
/// [`cook_storage_fresh_child`] below (a no-op unless driven).
#[test]
fn the_envelope_round_trips_through_a_fresh_process_and_a_clean_restore() {
    round_trip(false);
}

fn round_trip(draw: bool) {
    if std::env::var_os(CHILD).is_some() {
        return; // the driven child legs run their own bodies below
    }
    let root = scratch_root("roundtrip");
    let project_dir = root.join("project");

    // ---- IMPORT → COOK → ACKNOWLEDGE. The import source lives
    // OUTSIDE the project (the authoring half's only input); the
    // oracle files beside it carry the byte-comparison truth the
    // fresh processes assert against.
    let source_path = root.join("source-swatch.bin");
    let source = swatch(65, 65);
    fs::write(&source_path, &source.bytes).unwrap();
    let imported = TextureAsset {
        bytes: fs::read(&source_path).unwrap(),
        ..source
    };
    let cooked = cook_source(&imported);
    fs::write(root.join("oracle-base"), &source.bytes).unwrap();
    fs::write(root.join("oracle-digest"), hex(&cooked.digest)).unwrap();

    let mut project = ProjectService::create(&project_dir).unwrap();
    let registered = project
        .register_cooked_texture(&cooked)
        .expect("the cooked swatch registers into the project store");
    project
        .attach_asset(1, registered.reference)
        .expect("the scene acknowledges the texture reference");
    project.close().unwrap();
    assert!(
        project_dir
            .join("assets")
            .join(registered.reference.hash.hex())
            .exists(),
        "the envelope is published under its whole-object identity"
    );

    // ---- REMOVE SOURCE ACCESS: the import source moves out of
    // reach — the runtime halves hold only the project directory.
    fs::create_dir(root.join("out-of-reach")).unwrap();
    fs::rename(&source_path, root.join("out-of-reach/source-swatch.bin")).unwrap();

    // ---- RESTART IN A FRESH PROCESS: this binary, driven by
    // `--exact` + the child variable (the cli_corpus pattern); the
    // child opens the project and loads the texture from the STORE
    // alone, byte-compared against the oracle, leaving a marker.
    let fresh = || {
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "cook_storage_fresh_child", "--nocapture"])
            .env(CHILD, "project")
            .env(DRAW, if draw { "1" } else { "0" })
            .current_dir(&root)
            .output()
            .expect("fresh process");
        assert!(
            child.status.success(),
            "child failed:\n{}\n{}",
            String::from_utf8_lossy(&child.stdout),
            String::from_utf8_lossy(&child.stderr)
        );
        println!("{}", String::from_utf8_lossy(&child.stdout));
        assert_eq!(
            fs::read_to_string(project_dir.join("child-loaded")).unwrap(),
            "ok"
        );
        fs::remove_file(project_dir.join("child-loaded")).unwrap();
        draw.then(|| {
            let path = root.join("fresh-frame");
            let bytes = fs::read(&path).expect("child must publish rendered pixels");
            fs::remove_file(path).unwrap();
            assert_eq!(bytes.len(), 256 * 256 * 4);
            bytes
        })
    };
    let initial = fresh();

    // ---- BACK UP (the FA-11 asset-inclusive set over the closed
    // project).
    let backup_dir = root.join("backup");
    let report = backup_campaign(
        &project_dir.join("store.db"),
        &project_dir.join("journal.t1"),
        &backup_dir,
    )
    .expect("the closed project backs up");
    println!(
        "COOK2: the backup captured a chain of {} records over {} content objects",
        report.summary.height, report.summary.content_objects
    );

    // ---- RESTORE INTO A CLEAN LOCATION. The journal-root binding
    // is WRITE-ONCE with an absolute logical root (the tool's own
    // law: a relocation would be a rebind it refuses typed), so the
    // clean location is the project's OWN path after the live
    // project moves out of reach — the restore rebuilds the whole
    // project (store.db + journal.t1 + the assets directory) into
    // the emptied, clean root.
    fs::rename(
        &project_dir,
        root.join("out-of-reach").join("project-original"),
    )
    .unwrap();
    assert!(
        !project_dir.exists(),
        "the live project is gone — the restore's destination is clean"
    );
    // The recreated project root's EMPTY-DIRECTORY shape (the
    // restore's own documented expectation — it tolerates a
    // pre-existing assets directory and creates what is absent,
    // but the root itself must stand).
    fs::create_dir(&project_dir).unwrap();
    restore_backup(
        &backup_dir,
        &project_dir.join("store.db"),
        &project_dir.join("journal.t1"),
    )
    .expect("the backup restores into the clean location");
    assert!(
        project_dir
            .join("assets")
            .join(registered.reference.hash.hex())
            .exists()
    );

    // ---- THE RESTORED PROJECT RELOADS IN A SECOND FRESH PROCESS,
    // byte-identically.
    let restored = fresh();
    assert!(
        initial == restored,
        "the restored image differs from the first fresh process"
    );
    if let Some(bytes) = initial {
        println!(
            "COOK2: fresh draws match, {} bytes, sha256={}",
            bytes.len(),
            hex(&engine_core::sha256::digest(&bytes))
        );
    }

    // The moved-out original is untouched beside the restored copy.
    assert!(
        root.join("out-of-reach")
            .join("project-original")
            .join("assets")
            .join(registered.reference.hash.hex())
            .exists()
    );

    fs::remove_dir_all(root).unwrap();
}

/// THE LADDER'S CHILD HALF (a no-op unless the parent drives it
/// through `--exact` + the child variable): open the target project
/// (the original or the restored clean location), load the stored
/// envelope through all THREE validation layers, byte-compare
/// against the oracle files, and leave the marker.
#[test]
fn cook_storage_fresh_child() {
    let Some(target) = std::env::var_os(CHILD) else {
        return; // not driven — the ordinary matrix run's no-op
    };
    let root = std::env::current_dir().unwrap();
    let project =
        ProjectService::open(&root.join(&target)).expect("the fresh process opens the project");
    let references = project.asset_references();
    assert_eq!(
        references.len(),
        1,
        "the project holds exactly the one texture reference"
    );
    let reference = references[0];
    assert_eq!(
        reference.kind,
        AssetKind::CookedTexture,
        "the recorded reference names the texture pipeline"
    );
    let loaded = project
        .read_cooked_texture(&reference)
        .expect("the fresh process loads the stored envelope");
    let oracle_base = fs::read(root.join("oracle-base")).unwrap();
    let oracle_digest = fs::read_to_string(root.join("oracle-digest")).unwrap();
    assert_eq!(
        loaded.asset.bytes, oracle_base,
        "the loaded base is byte-identical to the cooked source (the store's \
         envelope, the only input)"
    );
    assert_eq!(hex(&loaded.digest), oracle_digest);
    // The envelope's own parse is exercised directly too (the seam
    // the failure matrix doctors through).
    let envelope_bytes = project
        .read_asset(&reference)
        .expect("the raw envelope reads");
    let parsed = parse_cook_texture_envelope(&envelope_bytes).expect("the envelope parses");
    assert_eq!(
        parsed.artifact.len() as u64,
        loaded.artifact_bytes,
        "the parsed artifact is the loaded artifact"
    );
    assert!(parsed.manifest.contains("artifact-sha256"));
    assert_eq!(hex(&loaded.digest), oracle_digest);
    project.close().unwrap();
    assert!(!root.join("source-swatch.bin").exists());
    if std::env::var(DRAW).as_deref() == Ok("1") {
        use std::io::Write;
        let frame = draw_project(&root.join(&target), reference, false);
        fs::File::create_new(root.join("fresh-frame"))
            .unwrap()
            .write_all(&frame)
            .unwrap();
    }
    fs::write(root.join(&target).join("child-loaded"), "ok").unwrap();
}

/// THE ENVELOPE CONTRACT, integration-side (the pure lib battery
/// holds the failure matrix; this leg pins the PUBLIC seam the
/// ladder consumes): the envelope builds and parses through the
/// exported surface, preserves the artifact bytes, and keeps the
/// whole-object digest distinct from the embedded artifact digest.
#[test]
fn the_envelope_seam_round_trips_the_public_surface() {
    let cooked = cooked_swatch(45, 27);
    let envelope = cook_texture_envelope(&cooked).expect("the envelope builds");
    let parsed = parse_cook_texture_envelope(&envelope).expect("the envelope parses");
    assert_eq!(parsed.artifact, &cooked.artifact[..]);
    assert_eq!(parsed.manifest, &cooked.manifest[..]);
    let expected = engine_renderer::cook::manifest_artifact_digest(parsed.manifest).unwrap();
    assert_eq!(expected, cooked.digest);
    let loaded = engine_renderer::cook::load_cooked_artifact_bytes(parsed.artifact, Some(expected))
        .expect("the parsed pair loads through the hardened reader");
    assert_eq!(loaded.asset.bytes, swatch(45, 27).bytes);
    // The identity distinction, integration-side: the whole
    // envelope's hash is NOT the embedded cook digest.
    let whole = engine_core::sha256::digest(&envelope);
    assert_ne!(whole, cooked.digest);
}

/// THE DEVICE LADDER (the `#[ignore]` real-Vulkan leg — the pod's
/// offscreen lavapipe configuration, the E4 internal-integration
/// pattern in this lane's own file): the envelope-loaded texture
/// DRAWS through the experimental per-material sampler policy (B,
/// the direction — the default promotion stays owner-gated), a
/// SECOND store load replaces the drawn generation (the evict
/// shape), the captures are byte-identical, a TAMPERED asset file
/// refuses typed while the drawn scene keeps drawing the last good
/// byte-exactly (a failed reload displaces nothing), and the healed
/// file reloads.
#[test]
#[ignore = "requires a Vulkan drawable and validation layer"]
fn the_envelope_texture_draws_via_b_and_reloads_byte_identically() {
    round_trip(true);
    // Only the parent owns the disposable fault-injection project.
    let root = scratch_root("device");
    let project_dir = root.join("project");
    let cooked = cooked_swatch(65, 65);
    let mut project = ProjectService::create(&project_dir).unwrap();
    let registered = project
        .register_cooked_texture(&cooked)
        .expect("the swatch registers");
    project
        .attach_asset(1, registered.reference)
        .expect("the scene records the reference");
    project.close().unwrap();
    let reference = registered.reference;
    draw_project(&project_dir, reference, true);
    fs::remove_dir_all(root).unwrap();
}

fn draw_project(project_dir: &Path, reference: AssetRef, inject_fault: bool) -> Vec<u8> {
    use engine_renderer::lit_scene::Material;
    use engine_renderer::{
        CapturedFrame, DemoScenePreference, FrameCamera, FrameSubmission, LitVertex, OutputTarget,
        RenderConfig, Renderer, SceneBounds, SceneMesh, SceneProgram,
    };
    use engine_shell::{DriverPreference, ShellApp, ShellConfig};

    fn sdl_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
        match LOCK.get_or_init(|| std::sync::Mutex::new(())).lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// One camera-facing quad, eight UV repeats (the scene pass's
    /// own REPEAT address mode), the loaded texture on material 0.
    fn quad_program(asset: TextureAsset) -> SceneProgram {
        let h = 1.0_f32;
        let corners = [(-h, -h), (h, -h), (h, h), (-h, h)];
        let uv = |x: f32, y: f32| [(x + h) / (2.0 * h) * 8.0, (y + h) / (2.0 * h) * 8.0];
        let vertices: Vec<LitVertex> = [0_usize, 1, 2, 0, 2, 3]
            .iter()
            .map(|&i| {
                let (x, y) = corners[i];
                LitVertex {
                    pos: [x, y, 0.0],
                    normal: [0.0, 0.0, 1.0],
                    uv: uv(x, y),
                }
            })
            .collect();
        SceneProgram {
            mesh: SceneMesh {
                vertices,
                // One material, one draw range: the first six
                // vertices (two triangles). The table is a Vec by
                // contract; clippy's single-range suggestion
                // (`vec![0; 6]` — six zero RANGES) is not the intent.
                #[allow(clippy::single_range_in_vec_init)]
                draws: vec![0..6],
            },
            indexed: None,
            materials: vec![Material {
                texture: 0,
                specular: [0.05, 0.05, 0.05],
                shininess: 4,
            }],
            textures: vec![asset],
            bounds: SceneBounds {
                min: [-1.0, -1.0, -0.5],
                max: [1.0, 1.0, 0.5],
            },
            ground: None,
        }
    }

    let _guard = sdl_lock();
    let load_generation = || {
        let reopened = ProjectService::open(project_dir).unwrap();
        let loaded = reopened.read_cooked_texture(&reference);
        reopened.close().unwrap();
        loaded
    };
    let first = load_generation().expect("the first store load");
    assert_eq!(first.asset.bytes, swatch(65, 65).bytes);

    let mut app = ShellApp::new(ShellConfig {
        title: "COOK2 device ladder".into(),
        width: 256,
        height: 256,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("the offscreen shell opens");
    let mut renderer = Renderer::new(
        app.window(),
        RenderConfig {
            demo_scene: DemoScenePreference::Omitted,
            validation: engine_renderer::ValidationPreference::On,
            replace_pipelines: true,
            ..Default::default()
        },
    )
    .expect("the renderer constructs");
    let floor = renderer.allocations();
    renderer
        .attach_program_experimental(
            quad_program(first.asset.clone()),
            engine_renderer::ExperimentalScenePolicy::PerMaterialSamplers,
        )
        .expect("the envelope-loaded texture attaches through policy B");
    let census = renderer.allocations();
    println!(
        "COOK2: attach census — texture bytes {} (floor {}), samplers {}, staging {} B, \
         validation {}",
        census.texture_bytes,
        floor.texture_bytes,
        census.samplers,
        census.staging_pool_bytes,
        renderer.stats().validation_errors
    );

    // The capture path (the E4 ladder's own shape): request, submit
    // a lit scene frame through the quad-facing camera, present,
    // read the capture back.
    let view_proj = {
        use engine_slice::math::{camera_view, mul, perspective};
        const FOV_Y: f32 = 65.0_f32.to_radians();
        const ASPECT: f32 = 1.0;
        const NEAR: f32 = 0.1;
        const FAR: f32 = 100.0;
        // The camera faces the quad straight on (the quad spans
        // ±1 in x/y at z = 0; the eye sits on +z).
        let forward: [f32; 3] = [0.0, 0.0, -1.0];
        let pitch = forward[1].asin();
        let yaw = (-forward[0]).atan2(-forward[2]);
        mul(
            &perspective(FOV_Y, ASPECT, NEAR, FAR),
            &camera_view([0.0, 0.0, 3.0], yaw, pitch, 0.0),
        )
    };
    let capture = |renderer: &mut Renderer, app: &mut ShellApp| -> CapturedFrame {
        renderer.request_frame_capture().expect("capture requested");
        let result = renderer
            .submit_frame(FrameSubmission {
                camera: FrameCamera {
                    view_proj,
                    eye: [0.0, 0.0, 3.0],
                },
                output: OutputTarget {
                    window_size: (256, 256),
                },
                layers: engine_renderer::DynamicLayers::default(),
                scene: Some(engine_renderer::SceneFrame {
                    light: engine_renderer::lit_scene::LightParams {
                        dir_toward_light: [0.0, 0.0, 1.0],
                        light_color: [0.55, 0.55, 0.55],
                        ambient: [0.45, 0.45, 0.45],
                    },
                    shadows: None,
                    population_snapshot: None,
                    population: None,
                    sky: None,
                    post: false,
                    wet: None,
                }),
            })
            .expect("the frame presents");
        assert!(result.presented, "the frame presented");
        let _ = app.frame();
        renderer
            .take_frame_capture()
            .expect("the capture is read back")
            .expect("one capture per request")
    };
    let before = capture(&mut renderer, &mut app);
    assert_eq!(
        renderer.stats().validation_errors,
        0,
        "the envelope-loaded draw through policy B is validation-clean"
    );

    // ---- EVICT + RELOAD: the second attach on the live renderer is
    // a REPLACEMENT (the ledger retires the drawn generation); the
    // fresh generation uploads from a SECOND store load.
    let second = load_generation().expect("the second store load");
    assert_eq!(
        first.asset, second.asset,
        "the reload's asset is byte-identical to the first load"
    );
    renderer
        .attach_program_experimental(
            quad_program(second.asset.clone()),
            engine_renderer::ExperimentalScenePolicy::PerMaterialSamplers,
        )
        .expect("the replacement attaches");
    let after = capture(&mut renderer, &mut app);
    assert_eq!(
        before.bytes, after.bytes,
        "the reloaded generation renders BYTE-IDENTICAL to the first"
    );
    assert_eq!(renderer.stats().validation_errors, 0);

    // Equality of two clears would be vacuous. The central 96x96 pixels
    // lie inside the textured quad, away from its silhouette.
    let mut range = (u8::MAX, u8::MIN);
    for y in 80..176 {
        for x in 80..176 {
            let r = before.pixel_rgba(x, y)[0];
            range = (range.0.min(r), range.1.max(r));
        }
    }
    println!(
        "COOK2: adapter={} red range={range:?}",
        renderer.stats().gpu_name
    );
    assert!(range.1 - range.0 > 40, "texture absent or nearly uniform");
    assert!(renderer.stats().validation_active);
    if !inject_fault {
        return before.bytes;
    }

    let asset_path = project_dir.join("assets").join(reference.hash.hex());
    let envelope_bytes = fs::read(&asset_path).unwrap();

    // ---- THE TAMPERED FILE: the store refuses typed (the envelope
    // no longer hashes to its name) while the drawn scene keeps
    // drawing the last good byte-exactly (a failed reload displaces
    // nothing).
    fs::write(&asset_path, &envelope_bytes[..envelope_bytes.len() - 1]).unwrap();
    let refused = match load_generation() {
        Ok(loaded) => panic!(
            "the truncated envelope must refuse typed (it loaded {:?})",
            loaded.digest
        ),
        Err(refused) => refused,
    };
    println!("COOK2: the tampered file's typed refusal: {refused}");
    let last_good = capture(&mut renderer, &mut app);
    assert_eq!(
        after.bytes, last_good.bytes,
        "the failed reload displaced nothing — the last good still draws"
    );

    // ---- THE HEAL: restoring the exact bytes reloads clean.
    fs::write(&asset_path, &envelope_bytes).unwrap();
    let healed = load_generation().expect("the healed envelope loads");
    assert_eq!(
        healed.asset, second.asset,
        "the healed reload is byte-identical"
    );

    renderer
        .attach_program_experimental(
            quad_program(healed.asset),
            engine_renderer::ExperimentalScenePolicy::PerMaterialSamplers,
        )
        .unwrap();
    assert!(
        capture(&mut renderer, &mut app).bytes == before.bytes,
        "healed draw changed"
    );
    assert_eq!(renderer.stats().validation_errors, 0);
    before.bytes
}

// ─────────────────────────────────────────────────────────────────────
// lane A3 — THE JOINED-PATH MATRIX (the bigzip handoff's D2 joined-path
// item, the owner-adopted charter): the disposable ladder above proves
// the STORAGE round trip; this matrix proves the JOINED path — the
// ACTUAL product authoring flow (the sample generator's documented
// sequence: read the source file → cook → register the envelope →
// attach to the named objects → the journaled Save gestures), with
// MULTIPLE textures (three distinct generated extents, one identity
// SHARED across two objects), the ORIGINAL files DELETED (missing
// originals — the store becomes the only input), FRESH-PROCESS reloads
// against oracle files, an EDITED SHARED MATERIAL (a replacement texture
// attaches to one sharing object while the neighbor keeps its identity
// and bytes), and BACKUP RECOVERY (backup → damage → typed refusal →
// verify → restore into the clean root → healed reload). The device
// leg runs the same matrix with each fresh child drawing the
// multi-texture scene through policy B, retaining the fresh-draw frame
// equality around the restore (the 7c9cf945 law, multi-texture).
//
// ONE WRITER PER FILE: this matrix rides the same binary as the storage
// prototype above; the envelope/validation production code belongs to
// the D2-storage lane and is untouched here. The envelope's rollout
// stays owner-gated exactly as COOK-STORAGE-P2 records (no live wire,
// no valuable projects, no public format promise; postrust/cook-texture/1
// remains the CANDIDATE envelope — any incompatible change bumps the
// domain tag's trailing version, a new domain).
// ─────────────────────────────────────────────────────────────────────

use engine_slice::app::{AssetDurability, AssetError, CookTextureError, RegisteredAsset};
use engine_slice::backup::verify_backup;

/// The A3 child-role environment variable (the parent spawns this same
/// binary with `--exact` + the variable set; the child leg is otherwise
/// a no-op, so the ordinary matrix run is count-stable — the p2 child's
/// own pattern).
const A3_CHILD: &str = "COOK_A3_CHILD";

/// The A3 child's device-draw toggler (set `1` only by the device leg's
/// parent).
const A3_DRAW: &str = "COOK_A3_DRAW";

/// A generated RGBA8 texture DISTINCT from [`swatch`]'s (the respray —
/// different coefficients and modulus, so the re-cooked identity differs
///; the matrix asserts that divergence rather than assuming it).
fn resprayed_texture(width: u32, height: u32) -> TextureAsset {
    let mut bytes = vec![0_u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let index = ((y * width + x) * 4) as usize;
            bytes[index] = ((x * 7 + y * 17) % 233) as u8;
            bytes[index + 1] = ((x * 23 + y * 5) % 233) as u8;
            bytes[index + 2] = ((x * 3 + y * 29) % 233) as u8;
            bytes[index + 3] = 255;
        }
    }
    TextureAsset {
        bytes,
        extent: TextureExtent {
            width,
            height,
            bytes_per_texel: 4,
        },
        role: TextureRole::WorldMaterial,
        cooked: None,
    }
}

/// THE AUTHORING PATH'S OWN SEQUENCE for one source file (the product
/// flow's shape at the texture door, the sample generator's documented
/// discipline): READ the source file (a missing file refuses typed at
/// the read — the fail-early boundary), COOK it with the honest
/// identity over the READ bytes, REGISTER the envelope through the
/// store's staged/verified/atomic publication. Returns the receipt's
/// reference + durability alongside the cooked pair (the oracle truth).
fn register_source_texture(
    project: &mut ProjectService,
    file: &Path,
    width: u32,
    height: u32,
) -> (RegisteredAsset, engine_renderer::cook::CookedAsset) {
    let bytes = fs::read(file).expect("the authoring path reads the source file");
    let source = TextureAsset {
        bytes,
        extent: TextureExtent {
            width,
            height,
            bytes_per_texel: 4,
        },
        role: TextureRole::WorldMaterial,
        cooked: None,
    };
    let cooked = cook_source(&source);
    let registered = project
        .register_cooked_texture(&cooked)
        .expect("the envelope registers into the project store");
    (registered, cooked)
}

/// One oracle: an authored identity's byte truth + digest truth (the
/// FRESH processes compare against these, never against the store).
struct A3Oracle {
    /// The identity's hex (expectations keyed).
    hex: String,
    /// The authored source bytes the load must reproduce.
    bytes: Vec<u8>,
    /// The embedded cook digest, hex.
    digest: String,
}

/// Writes the fresh processes' truth files: the expectations (every
/// object's recorded references — canonical order — exactly) and the
/// oracle files (one `a3-oracle-<hex>` payload + `<hex>.digest` pair
/// per authored identity). The child re-derives nothing the parent
/// authored; it proves the journal round trip preserves both exactly.
fn write_a3_expectations(root: &Path, project: &ProjectService, oracles: &[A3Oracle]) {
    let mut lines: Vec<String> = Vec::new();
    for object in project.document().objects() {
        let refs: Vec<String> = object
            .assets
            .iter()
            .map(|recorded| recorded.hash.hex())
            .collect();
        lines.push(format!(
            "object {} {}",
            object.id,
            if refs.is_empty() {
                "-".to_owned()
            } else {
                refs.join(",")
            }
        ));
    }
    for oracle in oracles {
        let payload = format!("a3-oracle-{}", oracle.hex);
        fs::write(root.join(&payload), &oracle.bytes).unwrap();
        fs::write(root.join(format!("{payload}.digest")), &oracle.digest).unwrap();
        lines.push(format!(
            "oracle {} {} {}",
            oracle.hex, payload, oracle.digest
        ));
    }
    let mut text = lines.join("\n");
    text.push('\n');
    fs::write(root.join("a3-expectations"), text).unwrap();
}

/// Spawns ONE fresh process for the matrix (the `--exact` + env pattern
/// the ladder's child uses) and collects the contract: exit 0, the
/// child-loaded marker, and (device run) the published frame bytes.
fn spawn_a3_matrix_child(root: &Path, draw: bool, frames: &mut Vec<Vec<u8>>) {
    let project_dir = root.join("project");
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "the_authoring_path_matrix_fresh_child",
            "--nocapture",
        ])
        .env(A3_CHILD, "project")
        .env(A3_DRAW, if draw { "1" } else { "0" })
        .current_dir(root)
        .output()
        .expect("the fresh-process matrix child spawns");
    assert!(
        child.status.success(),
        "the matrix child failed:\n{}\n{}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
    println!("{}", String::from_utf8_lossy(&child.stdout));
    assert_eq!(
        fs::read_to_string(project_dir.join("child-loaded")).unwrap(),
        "ok",
        "the fresh process loaded the authored matrix from the store alone"
    );
    fs::remove_file(project_dir.join("child-loaded")).unwrap();
    if draw {
        let path = root.join("a3-frame");
        let bytes = fs::read(&path).expect("the matrix child must publish rendered pixels");
        fs::remove_file(path).unwrap();
        assert_eq!(bytes.len(), 256 * 256 * 4);
        frames.push(bytes);
    }
}

/// THE JOINED-PATH MATRIX, end to end (the charter's five legs). Runs
/// the authoring flow on disposables, deletes the originals, round-trips
/// through fresh processes and a restore, edits a shared material, and
/// returns the per-fresh-child frame bytes (empty per child when
/// `draw` is false).
fn authoring_path_matrix(draw: bool) -> Vec<Vec<u8>> {
    let root = scratch_root("a3-matrix");
    let project_dir = root.join("project");

    // ---- THE IMPORT SOURCES: three generated swatch files under
    // imports/ (the authoring input; distinct odd extents — the G01
    // fixture class, nothing acquired).
    let imports = root.join("imports");
    fs::create_dir(&imports).unwrap();
    fs::write(imports.join("sign-a-65x65.bin"), &swatch(65, 65).bytes).unwrap();
    fs::write(imports.join("shared-33x33.bin"), &swatch(33, 33).bytes).unwrap();
    fs::write(imports.join("sign-b-45x27.bin"), &swatch(45, 27).bytes).unwrap();

    // ---- AUTHOR (the product flow): the born scene plus two named
    // objects; the texture door's sequence per source file.
    let mut project = ProjectService::create(&project_dir).unwrap();
    let sign_a = project
        .create_object("Sign A".to_owned(), [-1.5, 0.0, 0.0])
        .expect("object A");
    let sign_b = project
        .create_object("Sign B".to_owned(), [1.5, 0.0, 0.0])
        .expect("object B");

    let (texture_a, cooked_a) =
        register_source_texture(&mut project, &imports.join("sign-a-65x65.bin"), 65, 65);
    assert!(
        matches!(texture_a.durability, AssetDurability::Published { .. }),
        "the first publication is the staged/verified/atomic door"
    );
    let (shared, cooked_shared) =
        register_source_texture(&mut project, &imports.join("shared-33x33.bin"), 33, 33);
    let (texture_b, _cooked_b) =
        register_source_texture(&mut project, &imports.join("sign-b-45x27.bin"), 45, 27);

    // THE DEDUP LAW: re-cooking the SAME source re-registers the SAME
    // envelope identity (reimport detection — the store's, never a
    // second file).
    let shared_source_bytes = fs::read(imports.join("shared-33x33.bin")).unwrap();
    let reuse = project
        .register_cooked_texture(&cook_source(&TextureAsset {
            bytes: shared_source_bytes.clone(),
            extent: TextureExtent {
                width: 33,
                height: 33,
                bytes_per_texel: 4,
            },
            role: TextureRole::WorldMaterial,
            cooked: None,
        }))
        .expect("the re-registration");
    assert_eq!(reuse.durability, AssetDurability::Reused);
    assert_eq!(
        reuse.reference.hash, shared.reference.hash,
        "reimport detection: same bytes, one identity"
    );

    // The attachments: object A takes the A texture + the SHARED
    // identity; object B shares the SAME registered reference (one
    // asset file, two recorded names) plus the B texture.
    project
        .attach_asset(sign_a, texture_a.reference)
        .expect("A attaches its texture");
    project
        .attach_asset(sign_a, shared.reference)
        .expect("A attaches the shared identity");
    project
        .attach_asset(sign_b, shared.reference)
        .expect("B shares the same identity (no second publication)");
    project
        .attach_asset(sign_b, texture_b.reference)
        .expect("B attaches its texture");

    // THE JOURNALED SAVE GESTURES (the product flow's edit surface):
    // a move is the canonical save gesture; a rotation is the second
    // value-op family. Both ride the one journal append path.
    project
        .move_object(sign_a, [1.25, 0.0, -1.5])
        .expect("the journaled save gesture");
    project
        .set_object_rotation(sign_b, [0.1, 0.2, 0.3])
        .expect("the journaled rotation");

    // The canonical order law: every object's recorded references stay
    // ascending by identity (the store's insert law — 64-char hex
    // strings compare byte-for-byte in lexicographic order). Object B's
    // authored reference set is captured here — the EDITED-shared-material
    // leg asserts the neighbor's set survives the edit EXACTLY.
    let b_refs_before: Vec<String> = project
        .document()
        .objects()
        .iter()
        .find(|object| object.id == sign_b)
        .expect("object B")
        .assets
        .iter()
        .map(|recorded| recorded.hash.hex())
        .collect();
    for object in project.document().objects() {
        for pair in object.assets.windows(2) {
            assert!(
                pair[0].hash.hex() < pair[1].hash.hex(),
                "object {}'s recorded references stay canonical ascending",
                object.id
            );
        }
    }

    // The oracle truths (the authored bytes + the cook digests — the
    // fresh processes compare against THESE, never the store) and the
    // expectations file.
    let oracle_a_bytes = fs::read(imports.join("sign-a-65x65.bin")).unwrap();
    let oracle_shared_bytes = shared_source_bytes;
    let oracle_b_bytes = fs::read(imports.join("sign-b-45x27.bin")).unwrap();
    let mut oracles = vec![
        A3Oracle {
            hex: texture_a.reference.hash.hex(),
            bytes: oracle_a_bytes,
            digest: hex(&cooked_a.digest),
        },
        A3Oracle {
            hex: shared.reference.hash.hex(),
            bytes: oracle_shared_bytes.clone(),
            digest: hex(&cooked_shared.digest),
        },
        A3Oracle {
            hex: texture_b.reference.hash.hex(),
            bytes: oracle_b_bytes,
            digest: hex(&_cooked_b.digest),
        },
    ];

    // The printed identity census (measurement, never a pin): the
    // envelope sizes at authoring.
    println!(
        "COOK-A3: authored {} identities — envelope bytes {} / {} / {} ({}x{} / {}x{} / {}x{})",
        oracles.len(),
        project.read_asset(&texture_a.reference).unwrap().len(),
        project.read_asset(&shared.reference).unwrap().len(),
        project.read_asset(&texture_b.reference).unwrap().len(),
        65,
        65,
        33,
        33,
        45,
        27
    );

    write_a3_expectations(&root, &project, &oracles);
    project.close().unwrap();

    // ---- MISSING ORIGINAL FILES: the import directory is DELETED
    // (stronger than the ladder's out-of-reach move — the originals are
    // gone; the store becomes the only input the fresh processes can
    // read).
    fs::remove_dir_all(&imports).unwrap();

    // ---- FRESH PROCESS 1: the authored matrix reloads from the store
    // alone, every object's references canonical, every identity
    // byte-compared against the oracles.
    let mut frames: Vec<Vec<u8>> = Vec::new();
    spawn_a3_matrix_child(&root, draw, &mut frames);

    // ---- EDITED SHARED MATERIAL: a REPLACEMENT texture (different
    // generated content) is cooked + registered as a NEW identity and
    // attached to object A only (the journaled append). The neighbor
    // keeps its recorded identity; the shared asset itself is untouched
    // on disk and reloads the original bytes.
    let mut project = ProjectService::open(&project_dir).expect("the post-edit reopen");
    let replacement = resprayed_texture(65, 65);
    let replacement_cooked = cook_source(&replacement);
    let replacement_ref = project
        .register_cooked_texture(&replacement_cooked)
        .expect("the respray registers as its own identity");
    assert_ne!(
        replacement_ref.reference.hash, texture_a.reference.hash,
        "the respray's envelope identity differs from the original's"
    );
    assert_ne!(
        replacement_cooked.digest, cooked_a.digest,
        "the respray's cook digest differs from the original's"
    );
    project
        .attach_asset(sign_a, replacement_ref.reference)
        .expect("the edited object takes the replacement");
    let b_object = project
        .document()
        .objects()
        .iter()
        .find(|object| object.id == sign_b)
        .expect("object B survives the edit");
    assert_eq!(
        b_object
            .assets
            .iter()
            .map(|recorded| recorded.hash.hex())
            .collect::<Vec<_>>(),
        b_refs_before,
        "the neighbor's recorded references are EXACTLY its authored set — \
         the edit touched NEITHER the shared identity nor the neighbor's other art"
    );
    project
        .verify_asset(&shared.reference)
        .expect("the shared asset file stands untouched on disk");
    let reloaded_shared = project
        .read_cooked_texture(&shared.reference)
        .expect("the neighbor's shared texture reloads");
    assert_eq!(
        reloaded_shared.asset.bytes, oracle_shared_bytes,
        "the neighbor still byte-loads the original shared bytes"
    );
    assert_eq!(hex(&reloaded_shared.digest), oracles[1].digest);

    // The replacement's oracle truth + the post-edit expectations.
    oracles.push(A3Oracle {
        hex: replacement_ref.reference.hash.hex(),
        bytes: replacement.bytes,
        digest: hex(&replacement_cooked.digest),
    });
    write_a3_expectations(&root, &project, &oracles);
    project.close().unwrap();

    // ---- FRESH PROCESS 2: the EDITED matrix reloads (four
    // identities — the respray now visible through the store).
    spawn_a3_matrix_child(&root, draw, &mut frames);

    // ---- BACKUP + RECOVERY: back up the closed project; DAMAGE the
    // shared asset file in the live project (the tamper class); the
    // store refuses typed; the backup verifies; the damaged project
    // moves out of reach; the restore rebuilds into the clean root;
    // the shared asset heals.
    let backup_dir = root.join("backup");
    let report = backup_campaign(
        &project_dir.join("store.db"),
        &project_dir.join("journal.t1"),
        &backup_dir,
    )
    .expect("the closed project backs up");
    println!(
        "COOK-A3: the backup captured a chain of {} records over {} content objects",
        report.summary.records, report.summary.content_objects
    );

    let shared_path = project_dir.join("assets").join(shared.reference.hash.hex());
    let shared_envelope = fs::read(&shared_path).unwrap();
    fs::write(&shared_path, &shared_envelope[..shared_envelope.len() - 1]).unwrap();
    let damaged = ProjectService::open(&project_dir)
        .expect("the damaged project opens")
        .read_cooked_texture(&shared.reference);
    assert!(
        matches!(
            damaged,
            Err(CookTextureError::Store(AssetError::Corrupt { .. }))
        ),
        "the damaged shared file refuses typed, got {damaged:?}"
    );
    println!(
        "COOK-A3: the damaged shared file's typed refusal: {}",
        damaged.unwrap_err()
    );

    fs::create_dir(root.join("out-of-reach")).unwrap();
    fs::rename(
        &project_dir,
        root.join("out-of-reach").join("project-damaged"),
    )
    .expect("the damaged project moves out of reach");
    let summary = verify_backup(&backup_dir).expect("the backup verifies before the restore");
    println!(
        "COOK-A3: the backup chain verified — {} records over {} content objects",
        summary.records, summary.content_objects
    );
    // The restore's own documented shape: the rebuilt project at its
    // OWN (now-clean) path — the write-once journal-root binding
    // satisfied.
    fs::create_dir(&project_dir).unwrap();
    restore_backup(
        &backup_dir,
        &project_dir.join("store.db"),
        &project_dir.join("journal.t1"),
    )
    .expect("the backup restores into the clean root");
    assert!(
        project_dir
            .join("assets")
            .join(shared.reference.hash.hex())
            .exists(),
        "the shared asset HEALED by the restore"
    );

    // ---- FRESH PROCESS 3: the RESTORED project reloads the edited
    // matrix byte-identically (and the device child draws it — the
    // frame the restore must reproduce exactly).
    spawn_a3_matrix_child(&root, draw, &mut frames);

    // The damaged original stands untouched beside the restored copy
    // (evidence preserved, never repaired in place).
    assert!(
        root.join("out-of-reach")
            .join("project-damaged")
            .join("store.db")
            .exists()
    );

    fs::remove_dir_all(root).unwrap();
    frames
}

/// THE MATRIX'S CHILD HALF (a no-op unless the parent drives it
/// through `--exact` + the child variable): the import directory MUST
/// be gone; open the target project (the original or the restored clean
/// location), walk EVERY object's recorded references against the
/// parent-written expectations (canonical order preserved through the
/// journal round trip), load every distinct identity from the STORE
/// alone byte-compared against the oracle files, then (device run) draw
/// the multi-texture scene through policy B and publish the frame.
#[test]
fn the_authoring_path_matrix_fresh_child() {
    let Some(target) = std::env::var_os(A3_CHILD) else {
        return; // not driven — the ordinary matrix run's no-op
    };
    let root = std::env::current_dir().unwrap();
    assert!(
        !root.join("imports").exists(),
        "the missing-original leg: the import directory must be GONE before the child opens"
    );
    let project =
        ProjectService::open(&root.join(&target)).expect("the fresh process opens the project");

    // The expectations: every object's recorded references, then the
    // oracle truths keyed by identity.
    let expectations = fs::read_to_string(root.join("a3-expectations")).unwrap();
    let mut expected_objects: Vec<(u64, Vec<String>)> = Vec::new();
    let mut oracles: Vec<(String, String, String)> = Vec::new();
    for line in expectations.lines() {
        let mut fields = line.split(' ');
        match fields.next() {
            Some("object") => {
                let id: u64 = fields.next().expect("the object id").parse().unwrap();
                let list = fields.next().unwrap_or("-");
                let refs = if list == "-" {
                    Vec::new()
                } else {
                    list.split(',').map(str::to_owned).collect()
                };
                expected_objects.push((id, refs));
            }
            Some("oracle") => {
                let hash = fields.next().expect("the identity").to_owned();
                let file = fields.next().expect("the oracle payload").to_owned();
                let digest = fields.next().expect("the digest").to_owned();
                oracles.push((hash, file, digest));
            }
            Some(other) => panic!("the expectations file's unknown line: {other}"),
            None => {}
        }
    }
    assert!(!oracles.is_empty());

    // Every object's recorded references — the WHOLE document, not the
    // first-object compatibility view — match the expectations exactly
    // (the journal round trip preserved both identities and order).
    let actual: Vec<(u64, Vec<String>)> = project
        .document()
        .objects()
        .iter()
        .map(|object| {
            (
                object.id,
                object
                    .assets
                    .iter()
                    .map(|recorded| recorded.hash.hex())
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        actual, expected_objects,
        "the reloaded project's per-object references match the authored expectations"
    );

    // Every distinct identity loads from the store alone, byte-compared
    // against the source oracles.
    for (hash_hex, file, digest_hex) in &oracles {
        let reference = project
            .document()
            .objects()
            .iter()
            .flat_map(|object| object.assets.iter())
            .find(|recorded| &recorded.hash.hex() == hash_hex)
            .copied()
            .expect("the expectation names a recorded identity");
        assert_eq!(reference.kind, AssetKind::CookedTexture);
        let loaded = project
            .read_cooked_texture(&reference)
            .expect("the fresh process loads the stored envelope");
        assert_eq!(
            loaded.asset.bytes,
            fs::read(root.join(file)).unwrap(),
            "identity {hash_hex} reloads the authored source bytes exactly"
        );
        assert_eq!(hex(&loaded.digest), *digest_hex);
    }

    // THE DEVICE DRAW (the joined path's render half): the distinct
    // identities in canonical ascending order (the same program on
    // every leg — the frame equality is across PROCESSES of the same
    // project state), one camera-facing quad per texture through
    // policy B.
    if std::env::var(A3_DRAW).as_deref() == Ok("1") {
        use std::io::Write;
        let mut identities: Vec<(String, engine_slice::app::AssetRef)> = Vec::new();
        for object in project.document().objects() {
            for recorded in &object.assets {
                let hex_value = recorded.hash.hex();
                if !identities.iter().any(|(known, _)| *known == hex_value) {
                    identities.push((hex_value, *recorded));
                }
            }
        }
        identities.sort_by(|left, right| left.0.cmp(&right.0));
        let textures: Vec<TextureAsset> = identities
            .iter()
            .map(|(_, reference)| {
                project
                    .read_cooked_texture(reference)
                    .expect("the draw leg loads every identity")
                    .asset
            })
            .collect();
        let frame = draw_authored_matrix(&textures);
        fs::File::create_new(root.join("a3-frame"))
            .unwrap()
            .write_all(&frame)
            .unwrap();
    }

    project.close().unwrap();
    fs::write(root.join(&target).join("child-loaded"), "ok").unwrap();
}

/// THE MATRIX'S DEVICE DRAW helper: one camera-facing quad per distinct
/// texture (stacked vertically), one draw range + material per texture —
/// the multi-texture scene the authoring matrix authored — attached
/// through the EXPERIMENTAL per-material sampler policy (B, the
/// direction — the default promotion stays owner-gated). Returns the
/// capture bytes; asserts the draw is validation-clean and NOT a uniform
/// clear (the textures actually drew). Software-Vulkan correctness
/// class — never a performance or cross-GPU pixel claim.
fn draw_authored_matrix(textures: &[TextureAsset]) -> Vec<u8> {
    use engine_renderer::lit_scene::Material;
    use engine_renderer::{
        DemoScenePreference, FrameCamera, FrameSubmission, LitVertex, OutputTarget, RenderConfig,
        Renderer, SceneBounds, SceneMesh, SceneProgram,
    };
    use engine_shell::{DriverPreference, ShellApp, ShellConfig};

    fn sdl_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
        match LOCK.get_or_init(|| std::sync::Mutex::new(())).lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    let _guard = sdl_lock();
    let n = textures.len();
    assert!(n >= 1);
    let h = 1.0_f32;
    let spacing = 2.0_f32;
    let mut vertices: Vec<LitVertex> = Vec::with_capacity(n * 6);
    let mut draws: Vec<std::ops::Range<u32>> = Vec::with_capacity(n);
    let mut min_y = f32::MAX;
    let mut max_y = f32::MIN;
    for i in 0..n {
        let center = ((n as f32 - 1.0) / 2.0 - i as f32) * spacing;
        let corners = [
            (-h, center - h),
            (h, center - h),
            (h, center + h),
            (-h, center + h),
        ];
        for &vi in [0_usize, 1, 2, 0, 2, 3].iter() {
            let (x, y) = corners[vi];
            vertices.push(LitVertex {
                pos: [x, y, 0.0],
                normal: [0.0, 0.0, 1.0],
                // The quad's own UV span, eight repeats (the scene
                // pass's REPEAT address mode).
                uv: [
                    (x + h) / (2.0 * h) * 8.0,
                    (y - center + h) / (2.0 * h) * 8.0,
                ],
            });
        }
        draws.push((6 * i) as u32..(6 * (i + 1)) as u32);
        min_y = min_y.min(center - h);
        max_y = max_y.max(center + h);
    }
    let program = SceneProgram {
        mesh: SceneMesh { vertices, draws },
        indexed: None,
        materials: (0..n)
            .map(|i| Material {
                texture: i as u32,
                specular: [0.05, 0.05, 0.05],
                shininess: 4,
            })
            .collect(),
        textures: textures.to_vec(),
        bounds: SceneBounds {
            min: [-h, min_y, -0.5],
            max: [h, max_y, 0.5],
        },
        ground: None,
    };

    let mut app = ShellApp::new(ShellConfig {
        title: "A3 matrix device leg".into(),
        width: 256,
        height: 256,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("the offscreen shell opens");
    let mut renderer = Renderer::new(
        app.window(),
        RenderConfig {
            demo_scene: DemoScenePreference::Omitted,
            validation: engine_renderer::ValidationPreference::On,
            replace_pipelines: true,
            ..Default::default()
        },
    )
    .expect("the renderer constructs");
    let floor = renderer.allocations();
    renderer
        .attach_program_experimental(
            program,
            engine_renderer::ExperimentalScenePolicy::PerMaterialSamplers,
        )
        .expect("the matrix scene attaches through policy B");
    let census = renderer.allocations();
    println!(
        "COOK-A3: the matrix attach census — {} texture(s), texture bytes {} (floor {}), \
         samplers {}, staging {} B, validation {}",
        n,
        census.texture_bytes,
        floor.texture_bytes,
        census.samplers,
        census.staging_pool_bytes,
        renderer.stats().validation_errors
    );

    let view_proj = {
        use engine_slice::math::{camera_view, mul, perspective};
        const FOV_Y: f32 = 65.0_f32.to_radians();
        const ASPECT: f32 = 1.0;
        const NEAR: f32 = 0.1;
        const FAR: f32 = 100.0;
        // The camera faces the row stack straight on from +z (the
        // widest leg's extreme row stays inside the frustum).
        mul(
            &perspective(FOV_Y, ASPECT, NEAR, FAR),
            &camera_view([0.0, 0.0, 7.0], 0.0, 0.0, 0.0),
        )
    };
    renderer.request_frame_capture().expect("capture requested");
    let result = renderer
        .submit_frame(FrameSubmission {
            camera: FrameCamera {
                view_proj,
                eye: [0.0, 0.0, 7.0],
            },
            output: OutputTarget {
                window_size: (256, 256),
            },
            layers: engine_renderer::DynamicLayers::default(),
            scene: Some(engine_renderer::SceneFrame {
                light: engine_renderer::lit_scene::LightParams {
                    dir_toward_light: [0.0, 0.0, 1.0],
                    light_color: [0.55, 0.55, 0.55],
                    ambient: [0.45, 0.45, 0.45],
                },
                shadows: None,
                population_snapshot: None,
                population: None,
                sky: None,
                post: false,
                wet: None,
            }),
        })
        .expect("the frame presents");
    assert!(result.presented, "the frame presented");
    let _ = app.frame();
    let capture = renderer
        .take_frame_capture()
        .expect("the capture is read back")
        .expect("one capture per request");
    assert_eq!(
        renderer.stats().validation_errors,
        0,
        "the multi-texture draw through policy B is validation-clean"
    );
    assert!(renderer.stats().validation_active);
    // The central-pixel non-uniformity oracle (the #325 pattern): the
    // mid frame would demand the middle row; the FULL-frame red span
    // holds for every leg's row stack and refuses the viewport-clear
    // class ("the texture absent or nearly uniform").
    let mut range = (u8::MAX, u8::MIN);
    for y in 0..256 {
        for x in 0..256 {
            let r = capture.pixel_rgba(x, y)[0];
            range = (range.0.min(r), range.1.max(r));
        }
    }
    println!(
        "COOK-A3: the matrix frame drew — red range={range:?}, adapter={}",
        renderer.stats().gpu_name
    );
    assert!(range.1 - range.0 > 40, "textures absent or nearly uniform");
    capture.bytes
}

/// THE JOINED-PATH MATRIX (pure legs — every composition runs them
/// through the presentation-gated file; the charter's five legs on
/// disposables).
#[test]
fn the_authoring_path_matrix_survives_missing_originals_edits_and_recovery() {
    if std::env::var_os(A3_CHILD).is_some() {
        return;
    }
    authoring_path_matrix(false);
}

/// THE JOINED-PATH DEVICE LEG (the `#[ignore]` real-Vulkan shape — the
/// pod's offscreen lavapipe configuration, the pattern the ladder's own
/// device leg + the fresh-draw test above use): the same matrix with
/// each fresh child DRAWING the multi-texture scene through policy B,
/// retaining the fresh-draw frame equality around the restore — the
/// initial frame, the post-edit frame (the respray visible) and the
/// restored frame (the recovery re-draw must equal it exactly).
#[test]
#[ignore = "requires a Vulkan drawable and validation layer"]
fn the_joined_path_draws_the_authored_textures_across_recovery() {
    if std::env::var_os(A3_CHILD).is_some() {
        return;
    }
    let frames = authoring_path_matrix(true);
    assert_eq!(frames.len(), 3, "one frame per fresh child");
    assert_ne!(
        frames[0], frames[1],
        "the shared-material edit changed the drawn scene (the respray is visible)"
    );
    assert_eq!(
        frames[1], frames[2],
        "the RESTORED project re-drew the post-edit scene BYTE-IDENTICALLY \
         (the joined-path recovery law — software-adapter correctness class)"
    );
}
