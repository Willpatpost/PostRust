//! (E10: this battery drives the presentation surface — the SDL
//! shell, the Vulkan renderer, the render census, or the graphical
//! campaign route — and compiles only under the default-on
//! `presentation` feature. The headless configuration builds it as
//! an EMPTY test binary; every headless battery lives in the
//! feature-independent files.)
#![cfg(feature = "presentation")]

//! R4-1b — the skin-admission RENDERER half (plan §5, D2-F-29 /
//! NOV29-CORE-06): the SAME admitted asset the CPU pose oracle
//! evaluates, fed to the renderer, with the pose digests compared
//! ACROSS CRATES — engine-animation's oracle digest against the
//! bytes the renderer's own palette packing (`repack_poses`)
//! produces over the blocks this crate hands it — and the mesh
//! identity pinned (the fixture's mesh emission is byte-equal to
//! the renderer's `skinned_humanoid_mesh`, so the mesh the renderer
//! uploads IS the admitted asset's mesh).
//!
//! Run the two device tests with a Vulkan drawable and validation.
//! On macOS, use the pusher_device example so SDL starts on the process
//! main thread. Each invocation runs one case.
//!
//! - `pusher_color_output_matches_the_cpu_oracle_on_device` — the
//!   admitted skin's full-push pose through the renderer, the
//!   upper-arm's front face per-pixel against the CPU skinning
//!   oracle (`skin_vertex_on_palette` composed with the instance
//!   transform, `lit_surface_color` with the SKINNED normal), plus
//!   the rest-pose differential (the render_instanced
//!   `skinned_pose_matches_the_cpu_oracle` discipline applied to
//!   the R4-1b fixture). MEASURED CPU-side at this fixture (the
//!   discrimination gate below): the pushed arm face's N·L 0.9799
//!   (strongly lit) vs the un-skinned control's 0.7071 — a
//!   mid-face color delta of 78.1/255, 7× the Era-2 torso
//!   fixture's own 10.9/255.
//! - `pusher_shadow_output_matches_the_cpu_raycaster_on_device` —
//!   the same pose's shadow-map output against the populated
//!   raycaster (`map_texel_depth_populated` with `NpcOccluder`
//!   reading the SAME blocks the renderer drew from), differential
//!   rest-vs-push (the render_shadows
//!   `populated_shadow_map_matches_the_raycaster` discipline).
//!
//! The two non-ignored gates below run everywhere the presentation
//! build does (pure CPU — no window, no Vulkan): the cross-crate
//! digest and the fixture's measured discrimination (the device
//! legs' known-answer inputs, verified where they can be verified).

use engine_animation::asset::skin_vertex_on_palette;
use engine_animation::gltf_skin::{PoseBlock, SkinEvalScratch};
use engine_animation::{BOX_JOINT, HUMANOID_BOXES, POSE_STRIDE};
use engine_renderer::lit_scene::{day_preset, intersection_boxes, lit_surface_color, materials};
use engine_renderer::proc_texture::{TEXTURE_SIZE, procedural_texture};
use engine_renderer::proxy_instances::{InstanceTransform, ProxyInstance};
use engine_renderer::shadows::{self, NpcOccluder, map_texel_depth_populated, scene_bounds};
use engine_renderer::{
    DemoScenePreference, ProxyPopulation, RenderConfig, Renderer, ValidationPreference,
};
use engine_shell::{DriverPreference, ShellApp, ShellConfig};
use engine_slice::admitted_skin::{pusher_mesh, pusher_pose_grid, pusher_skin_asset};
use engine_slice::corner_demo::corner_submission;
use engine_slice::corner_scene::corner_bounds;

/// The digest grid's sample count (the headless battery's own).
const SAMPLES: usize = 64;

/// Original Pusher pin from the software rasterizer census. Keep this
/// separate from the broader populated test's hardware tolerance.
const POPULATED_MAP_TOLERANCE: f32 = 3.0e-7;

/// The FNV-1a 64-bit constants (the repo's standard — the same
/// values every crate's digest folds; spelled here because both
/// the animation core's and the renderer's are private).
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// THE CROSS-CRATE POSE DIGEST, renderer half: the blocks this
/// crate evaluates for the renderer, packed through the renderer's
/// OWN palette packing (`repack_poses` — the exact byte path the
/// pose carve uploads), hash to engine-animation's CPU pose-oracle
/// digest over the same asset and grid. Two crates' code paths, one
/// byte stream: the GPU palette receives exactly the oracle's pose
/// bytes. THE MESH IDENTITY beside it: the fixture's mesh emission
/// is byte-equal to the renderer's `skinned_humanoid_mesh` — the
/// mesh the skinned pipeline uploads is the admitted asset's mesh
/// (two emissions of engine-animation's one authored table, pinned).
#[cfg_attr(test, test)]
pub fn the_renderer_palette_bytes_match_the_cpu_pose_digest() {
    let skin = pusher_skin_asset();
    let oracle = skin.pose_block_digest(SAMPLES);

    let mut scratch = SkinEvalScratch::new(skin.joint_count());
    let mut blocks = Vec::new();
    pusher_pose_grid(&skin, SAMPLES, &mut scratch, &mut blocks)
        .expect("the fixture's blocks pass the pre-upload gate");
    let mut buffer = Vec::new();
    engine_renderer::repack_poses(&mut buffer, &blocks)
        .expect("the fixture's palette fits the pose capacity");
    assert_eq!(buffer.len(), SAMPLES * POSE_STRIDE);

    let mut renderer_side = FNV_OFFSET_BASIS;
    for &byte in &buffer {
        renderer_side ^= u64::from(byte);
        renderer_side = renderer_side.wrapping_mul(FNV_PRIME);
    }
    assert_eq!(
        oracle, renderer_side,
        "the renderer's palette bytes hash to the CPU pose-oracle digest"
    );

    // THE MESH IDENTITY: the fixture's emission and the renderer's
    // are the same vertex stream (every field, bit for bit).
    let fixture_mesh = pusher_mesh();
    let renderer_mesh = engine_renderer::skinned_humanoid_mesh();
    assert_eq!(fixture_mesh.len(), renderer_mesh.len());
    for (fixture, renderer) in fixture_mesh.iter().zip(renderer_mesh.iter()) {
        assert_eq!(fixture.pos, renderer.pos);
        assert_eq!(fixture.normal, renderer.normal);
        assert_eq!(fixture.uv, renderer.uv);
        assert_eq!(fixture.joints, renderer.joints);
        assert_eq!(fixture.weights, renderer.weights);
    }
}

/// THE DEVICE FIXTURE'S MEASURED DISCRIMINATION (CPU-side, the
/// device legs' known-answer inputs): the full-push block's arm
/// face — rigid to the upper-arm joint, pitched 45° forward by the
/// push reach — through the CPU oracle, under the device legs'
/// instance placement and light. Asserts the fixture the device
/// legs ride is strongly lit (not ambient-only), discriminates a
/// dropped normal skinning by far more than the pixel tolerance,
/// and preserves its authored extents (the rigid-rectangle model
/// the dead-on camera derivation needs). PRINTS the measured values
/// the device legs' doc comments cite.
#[cfg_attr(test, test)]
pub fn the_device_fixture_discriminates_cpu_side() {
    let (block, rectangle) = push_fixture_rectangle();
    let instance = pusher_instance();

    // The world normal of the skinned face (the yaw composes the
    // skin's pitched normal — the device legs' lit surface rides
    // this).
    let world_normal = rectangle.world_normal;
    let light = day_preset();
    let l = normalize(light.dir_toward_light);
    let n_dot_l = dot3(world_normal, l);
    println!(
        "r4-1b device fixture: N·L skinned {n_dot_l:.4}, rectangle {} x {} m, \
         corners {:?}",
        rectangle.hw * 2.0,
        rectangle.hh * 2.0,
        rectangle.world
    );
    assert!(
        n_dot_l > 0.5,
        "the pushed arm face is strongly lit, not ambient-only (N·L {n_dot_l:.4})"
    );

    // The un-skinned control (what a shader that dropped the pose's
    // normal skinning would use): the yawed AUTHORED normal.
    let (s, c) = engine_renderer::proxy_instances::sin_cos_turn(instance.transform.turn);
    let basis_len = (s * s + c * c).sqrt();
    let unskinned_normal = normalize([s / basis_len, 0.0, c / basis_len]);
    let n_dot_l_unskinned = dot3(unskinned_normal, l);
    let mat = materials()[1];
    let albedo = [0.5f32; 3];
    let view = [
        4.0 * world_normal[0],
        4.0 * world_normal[1],
        4.0 * world_normal[2],
    ];
    let correct = lit_surface_color(albedo, world_normal, view, mat, light);
    let unskinned = lit_surface_color(albedo, unskinned_normal, view, mat, light);
    let delta = (correct[0] - unskinned[0]).abs();
    println!(
        "r4-1b device fixture: N·L skinned {n_dot_l:.4} vs un-skinned \
         {n_dot_l_unskinned:.4}, mid-face color delta {:.1}/255",
        delta * 255.0
    );
    assert!(
        delta > 2.0 / 255.0,
        "the fixture discriminates a dropped normal skinning (delta {delta:.4})"
    );

    // The rest differential input: the pushed AABB differs from the
    // rest AABB (the shadow leg's cast moves — the NpcOccluder's
    // world bounds under the two blocks).
    let rest_blocks = [engine_animation::rest_pose_block()];
    let pushed_blocks = [block];
    let rest_occluder = NpcOccluder::new(&instance, &rest_blocks);
    let pushed_occluder = NpcOccluder::new(&instance, &pushed_blocks);
    assert_ne!(
        rest_occluder.world_bounds, pushed_occluder.world_bounds,
        "the push pose moves the figure's world AABB (the shadow cast moves)"
    );
}

/// The device legs' instance: the pusher at the road-cross origin,
/// turned 225° (the same discriminator turn the Era-2 skinning
/// fixture uses — the yawed local +Z faces the day light).
fn pusher_instance() -> ProxyInstance {
    ProxyInstance {
        transform: InstanceTransform {
            pos: [0.0, 0.0, 0.0],
            turn: 40_960,
            scale: 1.0,
        },
        tint: [0.9, 0.7, 0.6],
        alpha: 1.0,
        pose_index: 0,
    }
}

/// The full-push block and its skinned arm-face rectangle (the
/// derivation the device legs and the CPU-side discrimination gate
/// share): the upper-arm box's front face, rigid to the upper-arm
/// joint, skinned through the CPU oracle, then the instance yaw
/// applied — with the dead-on camera's basis (r_hat, u_hat), the
/// half extents, the world corners, the center and the world
/// normal.
struct PushFixture {
    world: Vec<[f32; 3]>,
    r_hat: [f32; 3],
    u_hat: [f32; 3],
    hw: f32,
    hh: f32,
    center: [f32; 3],
    world_normal: [f32; 3],
    lo: [f32; 3],
}

fn push_fixture_rectangle() -> (PoseBlock, PushFixture) {
    let skin = pusher_skin_asset();
    let mut scratch = SkinEvalScratch::new(skin.joint_count());
    let mut block = PoseBlock::default();
    skin.evaluate_block_into(0.5, &mut scratch, &mut block)
        .expect("the full-push block is finite");
    assert_ne!(
        block,
        engine_animation::rest_pose_block(),
        "the full-push pose is off rest"
    );

    // The upper-arm L box (emission box 3) and its joint.
    let (lo, hi) = HUMANOID_BOXES[3];
    assert_eq!(
        joint_of(3),
        3,
        "the upper-arm box binds to the upper-arm joint"
    );
    let skin_at = |pos: [f32; 3], normal: [f32; 3]| {
        skin_vertex_on_palette(
            &engine_animation::SkinnedVertex {
                pos,
                normal,
                uv: [0.0, 0.0],
                joints: [joint_of(3), 0, 0, 0],
                weights: [1.0, 0.0, 0.0, 0.0],
            },
            &block,
        )
    };
    // The front-face corners (local z = hi[2]), authored order:
    // bottom-left, bottom-right, top-right, top-left.
    let corners = [
        [lo[0], lo[1], hi[2]],
        [hi[0], lo[1], hi[2]],
        [hi[0], hi[1], hi[2]],
        [lo[0], hi[1], hi[2]],
    ];
    let skinned: Vec<_> = corners
        .iter()
        .map(|corner| skin_at(*corner, [0.0, 0.0, 1.0]).0)
        .collect();
    let skinned_normal = skin_at(corners[0], [0.0, 0.0, 1.0]).1;
    // The rigid binding makes the normal identical at every corner.
    for corner in &corners[1..] {
        assert_eq!(skin_at(*corner, [0.0, 0.0, 1.0]).1, skinned_normal);
    }

    // The instance yaw's basis images (the same sin_cos_turn the
    // packed instance bytes carry, normalized as the shader does).
    let instance = pusher_instance();
    let (s, c) = engine_renderer::proxy_instances::sin_cos_turn(instance.transform.turn);
    let basis_len = (s * s + c * c).sqrt();
    let x_image = [c / basis_len, 0.0, -s / basis_len];
    let z_image = [s / basis_len, 0.0, c / basis_len];
    let world_of = |skinned_point: [f32; 3]| {
        [
            instance.transform.pos[0]
                + x_image[0] * skinned_point[0]
                + z_image[0] * skinned_point[2],
            instance.transform.pos[1] + skinned_point[1],
            instance.transform.pos[2]
                + x_image[2] * skinned_point[0]
                + z_image[2] * skinned_point[2],
        ]
    };
    let world: Vec<_> = skinned.iter().map(|p| world_of(*p)).collect();

    // The derivation crosses (the oblique-wheel discipline): the
    // edges preserve the authored extents (the rigid rotation), the
    // affine center agrees with the corner midpoint.
    let edge_r = subtract(world[1], world[0]);
    let edge_u = subtract(world[3], world[0]);
    let r_hat = normalize(edge_r);
    let u_hat = normalize(edge_u);
    let hw = dot3(edge_r, r_hat) / 2.0;
    let hh = dot3(edge_u, u_hat) / 2.0;
    assert!(
        (hw - (hi[0] - lo[0]) / 2.0).abs() < 1e-4 && (hh - (hi[1] - lo[1]) / 2.0).abs() < 1e-4,
        "the skinned arm face preserves the authored extents: {hw} x {hh}"
    );
    let face_center_local = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, hi[2]];
    let affine_center = world_of(skin_at(face_center_local, [0.0, 0.0, 1.0]).0);
    let midpoint = [
        (world[0][0] + world[2][0]) / 2.0,
        (world[0][1] + world[2][1]) / 2.0,
        (world[0][2] + world[2][2]) / 2.0,
    ];
    for axis in 0..3 {
        assert!(
            (affine_center[axis] - midpoint[axis]).abs() < 1e-5,
            "the affine model agrees with the oracle on axis {axis}"
        );
    }
    // The world normal: the yaw composes the skinned (pitched)
    // normal.
    let world_normal = normalize([
        x_image[0] * skinned_normal[0] + z_image[0] * skinned_normal[2],
        skinned_normal[1],
        x_image[2] * skinned_normal[0] + z_image[2] * skinned_normal[2],
    ]);
    let cross_ru = cross(r_hat, u_hat);
    assert!(
        dot3(cross_ru, world_normal) > 0.99,
        "the (r, u, n) basis is right-handed (a transposed derivation mirrors the scene)"
    );

    (
        block,
        PushFixture {
            world,
            r_hat,
            u_hat,
            hw,
            hh,
            center: midpoint,
            world_normal,
            lo,
        },
    )
}

/// The emission box's binding joint.
fn joint_of(box_index: usize) -> u32 {
    BOX_JOINT[box_index] as u32
}

fn subtract(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / len, v[1] / len, v[2] / len]
}

/// SDL's initialization is process-global — the sibling batteries'
/// serialization guard (declared FIRST so it drops LAST).
fn sdl_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| std::sync::Mutex::new(()))
        .lock()
        .unwrap()
}

/// THE COLOR DEVICE LEG (pending-owner — the commands in the module
/// docs): the admitted skin's full-push pose through the renderer,
/// the pushed arm face per-pixel against the CPU skinning oracle —
/// `skin_vertex_on_palette` composed with the instance transform,
/// `lit_surface_color` with the SKINNED normal, the albedo sampled
/// at the AUTHORED uv recovered through the affine map (the shader
/// passes uv through unskinned) — with the repeat-determinism and
/// rest-pose differentials. The camera is derived dead-on from the
/// skinned rectangle (self-adjusting: the derivation crosses in
/// `push_fixture_rectangle` prove the rectangle before any pixel is
/// asserted).
#[cfg_attr(test, test)]
#[cfg_attr(test, ignore = "requires a Vulkan drawable and validation layers")]
pub fn pusher_color_output_matches_the_cpu_oracle_on_device() {
    let _guard = sdl_lock();
    let (block, fixture) = push_fixture_rectangle();
    let instance = pusher_instance();

    let mut app = ShellApp::new(ShellConfig {
        title: "R4-1b skin admission".into(),
        width: 256,
        height: 256,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .unwrap();
    let mut renderer = Renderer::new(
        app.window(),
        RenderConfig {
            demo_scene: DemoScenePreference::Omitted,
            validation: ValidationPreference::On,
            replace_pipelines: true,
            ..Default::default()
        },
    )
    .unwrap();
    engine_slice::corner_scene::attach_corner_scene(&mut renderer).unwrap();
    let size = app.window().size_in_pixels();
    assert_eq!(size, (256, 256));
    assert!(renderer.stats().validation_active);
    let _ = app.frame();

    // --- THE DEAD-ON CAMERA (the finding-13 fixture's pinned
    // layout, derived from the pushed rectangle): NDC.x =
    // (P−C)·r̂/hw, NDC.y = (P−C)·û/hh, depth = 0.25 −
    // 0.0625·((P−C)·n̂); the eye 4 units out along the world
    // normal.
    let matrix = [
        [
            fixture.r_hat[0] / fixture.hw,
            fixture.u_hat[0] / fixture.hh,
            -0.0625 * fixture.world_normal[0],
            0.0,
        ],
        [
            fixture.r_hat[1] / fixture.hw,
            fixture.u_hat[1] / fixture.hh,
            -0.0625 * fixture.world_normal[1],
            0.0,
        ],
        [
            fixture.r_hat[2] / fixture.hw,
            fixture.u_hat[2] / fixture.hh,
            -0.0625 * fixture.world_normal[2],
            0.0,
        ],
        [
            -dot3(fixture.center, fixture.r_hat) / fixture.hw,
            -dot3(fixture.center, fixture.u_hat) / fixture.hh,
            0.25 + 0.0625 * dot3(fixture.center, fixture.world_normal),
            1.0,
        ],
    ];
    let eye = [
        fixture.center[0] + 4.0 * fixture.world_normal[0],
        fixture.center[1] + 4.0 * fixture.world_normal[1],
        fixture.center[2] + 4.0 * fixture.world_normal[2],
    ];

    // --- THE CAPTURE: one pusher instance, the full-push block.
    let single = [instance];
    let blocks = [block];
    let population = ProxyPopulation {
        instance_generation: 0,
        pose_generation: 0,
        npc: &single,
        npc_poses: &blocks,
        npc_material: 1,
        vehicle: &[],
        vehicle_material: 0,
        rain: &[],
        rain_material: 0,
    };
    renderer.request_frame_capture().unwrap();
    let frame = renderer
        .submit_frame(corner_submission(
            &matrix,
            eye,
            day_preset(),
            None,
            corner_bounds(),
            Some(population),
            None,
            false,
            None,
            size,
        ))
        .unwrap();
    assert!(frame.presented);
    assert_eq!(
        frame.geometry.proxy_draw_calls, 1,
        "the single pushed npc draws once"
    );
    let image = renderer.take_frame_capture().unwrap().unwrap();

    // --- THE PER-PIXEL ORACLE (the skinned_pose discipline): every
    // interior pixel's expected color through the lit equation with
    // the SKINNED normal, the albedo at the AUTHORED uv (the affine
    // recovery through the basis dots — the rigid binding preserves
    // the face's parameterization).
    let mat = materials()[1];
    let texture = procedural_texture(mat.texture);
    let light = day_preset();
    let mut largest_error = 0u8;
    let mut checked = 0usize;
    for y in 8..size.1 - 8 {
        for x in 8..size.0 - 8 {
            let dx = (x as f32 + 0.5) * 2. / size.0 as f32 - 1.;
            let dy = (y as f32 + 0.5) * 2. / size.1 as f32 - 1.;
            // Screen → world (the dead-on inverse; pixel-down is
            // world-down along −u).
            let world_point = [
                fixture.center[0] + dx * fixture.hw * fixture.r_hat[0]
                    - dy * fixture.hh * fixture.u_hat[0],
                fixture.center[1] + dx * fixture.hw * fixture.r_hat[1]
                    - dy * fixture.hh * fixture.u_hat[1],
                fixture.center[2] + dx * fixture.hw * fixture.r_hat[2]
                    - dy * fixture.hh * fixture.u_hat[2],
            ];
            // World → AUTHORED local (the uv's source): the arm
            // face's authored uv is [pos.x/4, pos.y/4] (box_faces'
            // [0, 1] axes for the +Z face).
            let offset = subtract(world_point, fixture.world[0]);
            let local_x = fixture.lo[0] + dot3(offset, fixture.r_hat);
            let local_y = fixture.lo[1] + dot3(offset, fixture.u_hat);
            let [tx, ty] = [(local_x / 4.), (local_y / 4.)]
                .map(|m| (m.rem_euclid(1.) * TEXTURE_SIZE as f32).floor() as usize);
            let index = 4 * (ty * TEXTURE_SIZE as usize + tx);
            let albedo =
                std::array::from_fn(|ch| texture[index + ch] as f32 / 255. * instance.tint[ch]);
            let view = std::array::from_fn(|i| eye[i] - world_point[i]);
            let expected = lit_surface_color(albedo, fixture.world_normal, view, mat, light)
                .map(|ch| (255. * ch.clamp(0., 1.)).round() as u8);
            let pixel = image.pixel_rgba(x, y);
            let error = expected
                .iter()
                .zip(pixel)
                .map(|(e, a)| e.abs_diff(a))
                .max()
                .unwrap();
            largest_error = largest_error.max(error);
            assert!(
                error <= 2,
                "r4-1b pixel ({x},{y}) world {world_point:?}: expected {expected:?}, got \
                 {pixel:?} (a dropped or transposed pose rotation, or a pose-block addressing \
                 error, moves this pixel off its expected value)"
            );
            assert_eq!(pixel[3], 255);
            checked += 1;
        }
    }
    assert!(checked > 0);
    println!(
        "r4-1b color device leg (full push, turn 40960): {checked} framebuffer pixels, max RGB \
         error {largest_error}/255 — the pushed arm face through the CPU skinning oracle"
    );

    // --- THE REPEAT DETERMINISM.
    renderer.request_frame_capture().unwrap();
    let repeat_frame = renderer
        .submit_frame(corner_submission(
            &matrix,
            eye,
            day_preset(),
            None,
            corner_bounds(),
            Some(population),
            None,
            false,
            None,
            size,
        ))
        .unwrap();
    assert!(repeat_frame.presented);
    let repeat = renderer.take_frame_capture().unwrap().unwrap();
    assert_frames_equal(&image, &repeat, "the pushed capture is deterministic");

    // --- THE REST DIFFERENTIAL: the same camera with the REST block
    // must be pixel-different (the push reach both moves the
    // silhouette — the arm swings from hanging to 45° forward — and
    // tilts the lit normal; the CPU-side gate measured the delta).
    let rest_blocks = [engine_animation::rest_pose_block()];
    let rest_population = ProxyPopulation {
        instance_generation: 0,
        pose_generation: 0,
        npc: &single,
        npc_poses: &rest_blocks,
        npc_material: 1,
        vehicle: &[],
        vehicle_material: 0,
        rain: &[],
        rain_material: 0,
    };
    renderer.request_frame_capture().unwrap();
    let rest_frame = renderer
        .submit_frame(corner_submission(
            &matrix,
            eye,
            day_preset(),
            None,
            corner_bounds(),
            Some(rest_population),
            None,
            false,
            None,
            size,
        ))
        .unwrap();
    assert!(rest_frame.presented);
    let rest_image = renderer.take_frame_capture().unwrap().unwrap();
    let mut differing = 0usize;
    for y in 0..size.1 {
        for x in 0..size.0 {
            if image.pixel_rgba(x, y) != rest_image.pixel_rgba(x, y) {
                differing += 1;
            }
        }
    }
    check_validation(&renderer);
    assert!(
        differing > 1000,
        "the push pose visibly changes the frame ({differing} pixels differ from rest)"
    );
    println!(
        "r4-1b color device leg: rest differential {differing} pixels (the push moves the \
         silhouette and the lit normal)"
    );
}

fn check_validation(renderer: &Renderer) {
    let stats = renderer.stats();
    println!(
        "{}: {} validation warnings, {} errors",
        stats.gpu_name, stats.validation_warnings, stats.validation_errors
    );
    assert_eq!((stats.validation_warnings, stats.validation_errors), (0, 0));
}

/// THE SHADOW DEVICE LEG: the same pose's shadow-map output against the populated
/// raycaster, DIFFERENTIAL rest-vs-push — the form the Era-2
/// populated gate's own density lesson prescribes for a single
/// figure (the npc class's texel bucket is a presence proof, not a
/// coverage proof; the moved cast's depths are carried where the
/// comparison exists). Every texel whose CPU expectation differs
/// between the rest and pushed occluders is compared at BOTH poses
/// against the GPU map within the populated tolerance, and the GPU
/// maps themselves must differ (the shadow moves with the pose).
#[cfg_attr(test, test)]
#[cfg_attr(test, ignore = "requires a Vulkan drawable and validation layers")]
pub fn pusher_shadow_output_matches_the_cpu_raycaster_on_device() {
    let _guard = sdl_lock();
    let (block, _fixture) = push_fixture_rectangle();
    // At the road origin the 22 m southwest building hides the whole
    // actor from the daylight. Along the east road the light clears it.
    let mut instance = pusher_instance();
    instance.transform.pos[0] = 10.5;
    let rest = engine_animation::rest_pose_block();

    let mut app = ShellApp::new(ShellConfig {
        title: "R4-1b skin admission (shadow)".into(),
        width: 256,
        height: 256,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .unwrap();
    let mut renderer = Renderer::new(
        app.window(),
        RenderConfig {
            demo_scene: DemoScenePreference::Omitted,
            validation: ValidationPreference::On,
            replace_pipelines: true,
            ..Default::default()
        },
    )
    .unwrap();
    engine_slice::corner_scene::attach_corner_scene(&mut renderer).unwrap();
    let size = app.window().size_in_pixels();
    assert_eq!(size, (256, 256));
    assert!(renderer.stats().validation_active);
    let _ = app.frame();

    // The cascade (the light's own — the camera is arbitrary for the
    // map): the corner scene's static bounds.
    let light = day_preset();
    let boxes = intersection_boxes();
    let (min, max) = scene_bounds(boxes);
    let cascade = shadows::try_cascade_for(light.dir_toward_light, min, max)
        .expect("the corner scene's cascade is valid under this light");
    let (matrix, eye) = ground_camera([0.0, 0.0], 1.0);

    // The CPU occluders at both poses (the oracle reads exactly the
    // blocks the renderer draws from).
    let pushed_blocks = [block];
    let rest_blocks = [rest];
    let pushed_occluders = [NpcOccluder::new(&instance, &pushed_blocks)];
    let rest_occluders = [NpcOccluder::new(&instance, &rest_blocks)];

    // THE REST MAP.
    let rest_population = ProxyPopulation {
        instance_generation: 0,
        pose_generation: 0,
        npc: &[instance],
        npc_poses: &rest_blocks,
        npc_material: 1,
        vehicle: &[],
        vehicle_material: 0,
        rain: &[],
        rain_material: 0,
    };
    renderer.request_shadow_map_capture().unwrap();
    let rest_frame = renderer
        .submit_frame(corner_submission(
            &matrix,
            eye,
            light,
            Some(engine_slice::corner_demo::demo_bias()),
            corner_bounds(),
            Some(rest_population),
            None,
            false,
            None,
            size,
        ))
        .unwrap();
    assert!(rest_frame.presented);
    let rest_map = renderer.take_shadow_map_capture().unwrap().unwrap();
    assert_eq!(rest_map.extent, shadows::SHADOW_MAP_EXTENT);

    // THE PUSHED MAP.
    let pushed_population = ProxyPopulation {
        instance_generation: 0,
        pose_generation: 0,
        npc: &[instance],
        npc_poses: &pushed_blocks,
        npc_material: 1,
        vehicle: &[],
        vehicle_material: 0,
        rain: &[],
        rain_material: 0,
    };
    renderer.request_shadow_map_capture().unwrap();
    let pushed_frame = renderer
        .submit_frame(corner_submission(
            &matrix,
            eye,
            light,
            Some(engine_slice::corner_demo::demo_bias()),
            corner_bounds(),
            Some(pushed_population),
            None,
            false,
            None,
            size,
        ))
        .unwrap();
    assert!(pushed_frame.presented);
    let pushed_map = renderer.take_shadow_map_capture().unwrap().unwrap();
    assert_eq!(pushed_map.extent, shadows::SHADOW_MAP_EXTENT);

    // THE DIFFERENTIAL: every texel whose CPU expectation moves
    // between the poses is compared at BOTH poses; the GPU maps
    // differ on at least the moved cast.
    let extent = rest_map.extent;
    // Opt-in audit trail. Preserve the exact compared f32 values so a
    // reviewer can recompute every error without reading rounded floats.
    let trace = std::env::var_os("POSTRUST_SHADOW_TEXELS").is_some();
    let mut cpu_differing = 0usize;
    let mut gpu_differing = 0usize;
    let mut compared = 0usize;
    let mut max_error = 0.0f32;
    let mut mismatches = 0usize;
    let mut worst = None;
    for y in 0..extent {
        for x in 0..extent {
            let at_rest =
                map_texel_depth_populated(&cascade, boxes, &rest_occluders, &[], x, y, extent);
            let pushed =
                map_texel_depth_populated(&cascade, boxes, &pushed_occluders, &[], x, y, extent);
            let cpu_moves = at_rest.depth != pushed.depth;
            let index = (y * extent + x) as usize;
            let gpu_moves = rest_map.depths[index] != pushed_map.depths[index];
            if gpu_moves {
                gpu_differing += 1;
            }
            if !cpu_moves {
                continue;
            }
            cpu_differing += 1;
            // The moved cast's depths are correct at BOTH poses
            // (the find-14 discipline: reject nonfinite or
            // out-of-range GPU depth first).
            for (pose, gpu, expected) in [
                ("rest", rest_map.depths[index], at_rest.depth),
                ("push", pushed_map.depths[index], pushed.depth),
            ] {
                if trace {
                    println!(
                        "texel,{x},{y},{pose},{:08x},{:08x}",
                        expected.to_bits(),
                        gpu.to_bits()
                    );
                }
                assert!(
                    gpu.is_finite() && (0.0..=1.0 + 1e-6).contains(&gpu),
                    "texel ({x},{y}): the GPU depth {gpu} is out of range"
                );
                let error = (gpu - expected).abs();
                assert!(expected.is_finite());
                if error > max_error {
                    max_error = error;
                    worst = Some((x, y, gpu, expected));
                }
                if error > POPULATED_MAP_TOLERANCE {
                    mismatches += 1;
                }
                compared += 1;
            }
        }
    }
    println!(
        "r4-1b shadow device leg: {cpu_differing} CPU-moved texels, {gpu_differing} \
         GPU-differing texels, {compared} depth comparisons, max |Δdepth| {max_error:.2e}"
    );
    check_validation(&renderer);
    assert_eq!(
        mismatches, 0,
        "depth errors above {POPULATED_MAP_TOLERANCE}, worst (x,y,GPU,CPU) {worst:?}"
    );
    assert!(
        cpu_differing > 0,
        "the push pose moves the CPU-expected cast (the fixture's AABBs differ)"
    );
    assert!(
        gpu_differing > 0,
        "the push pose moves the GPU shadow map (the shadow follows the admitted asset's pose)"
    );
}

/// The ground-patch orthographic camera (the render_shadows gate's
/// own form, transcribed: NDC.x = (x−cx)/h, NDC.y = −(z−cz)/h,
/// depth −y + 0.5 — 0.5 on the ground, eye straight above the
/// center; the map's camera is arbitrary).
fn ground_camera(center: [f32; 2], half: f32) -> ([[f32; 4]; 4], [f32; 3]) {
    let matrix = [
        [1.0 / half, 0.0, 0.0, 0.0],
        [0.0, 0.0, -1.0, 0.0],
        [0.0, -1.0 / half, 0.0, 0.0],
        [-center[0] / half, center[1] / half, 0.5, 1.0],
    ];
    (matrix, [center[0], 1.7, center[1]])
}

/// Byte-equality of two captures (the repeat-determinism pin).
fn assert_frames_equal(
    a: &engine_renderer::CapturedFrame,
    b: &engine_renderer::CapturedFrame,
    label: &str,
) {
    for y in 0..a.height {
        for x in 0..a.width {
            assert_eq!(
                a.pixel_rgba(x, y),
                b.pixel_rgba(x, y),
                "{label}: pixel ({x},{y}) differs between the repeated captures"
            );
        }
    }
}
