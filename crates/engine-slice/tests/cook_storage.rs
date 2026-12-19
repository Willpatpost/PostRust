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
//! This binary needs presentation for the renderer's cook types. Only
//! the explicitly ignored case requires a drawable.

#![cfg(feature = "presentation")]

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
