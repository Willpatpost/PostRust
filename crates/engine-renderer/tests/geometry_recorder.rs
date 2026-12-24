//! Actual command-recording witnesses for the owned frame/public counter mapping.
//!
//! Potential work, independent CPU plans, actual recorded commands, queue
//! presentation, and timing are separate observations. Device legs are ignored
//! by default. Run with an SDL Vulkan drawable and validation enabled.

use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::ops::Range;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Instant;

use engine_renderer::lit_mesh::{indexed_from_flat, mesh_from_boxes};
use engine_renderer::lit_scene::{SceneBox, day_preset, materials};
use engine_renderer::proc_texture::{ProcTextureSet, TEXTURE_COUNT, procedural_texture};
use engine_renderer::scene::SceneVertex;
use engine_renderer::scene_culling::{FrustumPlanes, PlanBuffers, plan_visible_ranges};
use engine_renderer::shadows::{ShadowBias, scene_bounds, try_cascade_for};
use engine_renderer::{
    CaptureSurfacePreference, CapturedFrame, DemoScenePreference, DynamicLayers, FrameCamera,
    FrameResult, FrameSubmission, GroundRoles, IndexedGeometry, LifecycleFaultSite, OutputTarget,
    PASS_FAMILY_MATERIAL_COUNT, PrimitiveGroup, RegionStatics, RenderConfig, Renderer,
    RendererError, SceneBounds, SceneDescription, SceneFrame, SceneMesh, SceneProgram,
    ValidationPreference, WetFrame,
};

const SIZE: (u32, u32) = (160, 96);
const EYE: [f32; 3] = [0.0, 1.7, 15.0];
const BIAS: ShadowBias = ShadowBias {
    constant: 0.0015,
    slope_scale: 0.002,
};

fn sdl_lock() -> MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    match LOCK.get_or_init(|| Mutex::new(())).lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SceneKind {
    Flat,
    Indexed,
    Culled,
}

impl SceneKind {
    fn name(self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::Indexed => "indexed",
            Self::Culled => "culled",
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Flat => 0,
            Self::Indexed => 1,
            Self::Culled => 2,
        }
    }
}

const KINDS: [SceneKind; 3] = [SceneKind::Flat, SceneKind::Indexed, SceneKind::Culled];

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Counts {
    camera_static: u64,
    mirror_static: u64,
    shadow_static: u64,
    post_fullscreen: u64,
    overlay: u64,
}

impl Counts {
    fn json(self) -> String {
        format!(
            "{{\"camera_static\":{},\"mirror_static\":{},\"shadow_static\":{},\"post_fullscreen\":{},\"overlay\":{}}}",
            self.camera_static,
            self.mirror_static,
            self.shadow_static,
            self.post_fullscreen,
            self.overlay
        )
    }
}

fn actual_counts(result: &FrameResult) -> Counts {
    Counts {
        camera_static: result.geometry.recorded_camera_static_draws,
        mirror_static: result.geometry.recorded_mirror_static_draws,
        shadow_static: result.geometry.recorded_shadow_static_draws,
        post_fullscreen: result.geometry.recorded_post_draws,
        overlay: result.geometry.recorded_overlay_draws,
    }
}

fn assert_counts(result: &FrameResult, expected: Counts) {
    assert_eq!(actual_counts(result), expected, "actual recorder counts");
}

fn assert_not_double_counts(result: &FrameResult, expected: Counts) {
    let doubled = Counts {
        camera_static: expected.camera_static * 2,
        mirror_static: expected.mirror_static * 2,
        shadow_static: expected.shadow_static * 2,
        post_fullscreen: expected.post_fullscreen * 2,
        overlay: expected.overlay * 2,
    };
    assert_ne!(
        actual_counts(result),
        doubled,
        "a failed attempt's recorded commands leaked into the retry"
    );
}

fn boxes() -> [SceneBox; 2] {
    [
        SceneBox {
            min: [6.0, 0.0, 6.0],
            max: [24.0, 18.0, 24.0],
            material: 1,
        },
        SceneBox {
            min: [-24.0, 0.0, -24.0],
            max: [-6.0, 9.0, -6.0],
            material: 2,
        },
    ]
}

fn flat_program() -> SceneProgram {
    let boxes = boxes();
    let (vertices, draws) = mesh_from_boxes(&boxes, 24.0, 0.0, PASS_FAMILY_MATERIAL_COUNT);
    let (min, max) = scene_bounds(&boxes);
    SceneDescription {
        mesh: SceneMesh {
            vertices,
            draws: draws.clone(),
        },
        materials: materials().to_vec(),
        textures: ProcTextureSet {
            textures: (0..TEXTURE_COUNT).map(procedural_texture).collect(),
        },
        bounds: SceneBounds { min, max },
        ground: GroundRoles {
            receiver: draws[0].clone(),
            receiver_plane_y: 0.0,
            reflected: [draws[1].clone(), draws[2].clone()],
        },
    }
    .into_program()
}

fn vertex_bytes(vertices: &[engine_renderer::LitVertex]) -> &[u8] {
    engine_animation::pod::cast_slice(vertices)
}

fn indexed_program(mut program: SceneProgram, culled: bool) -> SceneProgram {
    let flat_vertices = program.mesh.vertices.clone();
    let (unique, stream) = indexed_from_flat(&flat_vertices);
    let expanded = stream.expand_against(&unique, 0..stream.len());
    assert_eq!(
        vertex_bytes(&expanded),
        vertex_bytes(&flat_vertices),
        "indexed expansion must preserve every vertex byte and fetch order"
    );

    let flat_draws = program.mesh.draws.clone();
    let mut spans: Vec<Range<u32>> = vec![0..0; flat_draws.len()];
    for position in 0..stream.len() {
        let index = stream.index(position);
        let material = flat_draws
            .iter()
            .position(|range| range.contains(&position))
            .expect("the flat table covers the stream");
        let span = &mut spans[material];
        if span.end <= span.start {
            *span = index..index + 1;
        } else {
            span.start = span.start.min(index);
            span.end = span.end.max(index + 1);
        }
    }
    program.mesh = SceneMesh {
        vertices: unique,
        draws: spans,
    };
    program.indexed = Some(IndexedGeometry {
        stream,
        draws: flat_draws,
        primitive_bounds: vec![None; PASS_FAMILY_MATERIAL_COUNT],
        groups: Vec::new(),
    });
    if culled {
        program
            .partition_indexed_draws(NonZeroU32::new(1).expect("one triangle per group"))
            .expect("the indexed fixture partitions");
    }
    program.validate().expect("the indexed fixture admits");
    program
}

fn program(kind: SceneKind) -> SceneProgram {
    match kind {
        SceneKind::Flat => flat_program(),
        SceneKind::Indexed => indexed_program(flat_program(), false),
        SceneKind::Culled => indexed_program(flat_program(), true),
    }
}

#[derive(Debug, Clone, Copy)]
struct View {
    eye: [f32; 3],
    view_proj: [[f32; 4]; 4],
}

fn mul(a: &[[f32; 4]; 4], b: &[[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0; 4]; 4];
    for (column, out_column) in out.iter_mut().enumerate() {
        for row in 0..4 {
            out_column[row] = a[0][row] * b[column][0]
                + a[1][row] * b[column][1]
                + a[2][row] * b[column][2]
                + a[3][row] * b[column][3];
        }
    }
    out
}

fn perspective(aspect: f32) -> [[f32; 4]; 4] {
    let focal = 1.0 / (65_f32.to_radians() / 2.0).tan();
    let mut matrix = [[0.0; 4]; 4];
    matrix[0][0] = focal / aspect;
    matrix[1][1] = focal;
    matrix[2][2] = 150.0 / (0.1 - 150.0);
    matrix[2][3] = -1.0;
    matrix[3][2] = 0.1 * 150.0 / (0.1 - 150.0);
    matrix
}

fn camera_view(position: [f32; 3], yaw: f32, pitch: f32) -> [[f32; 4]; 4] {
    let (sy, cy) = engine_core::sin_cos(yaw);
    let (sp, cp) = engine_core::sin_cos(pitch);
    let rotation = [
        [cy, 0.0, -sy, 0.0],
        [sy * sp, cp, cy * sp, 0.0],
        [sy * cp, -sp, cy * cp, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let mut view = [[0.0; 4]; 4];
    for column in 0..3 {
        for row in 0..3 {
            view[column][row] = rotation[row][column];
        }
    }
    for row in 0..3 {
        view[3][row] = -(rotation[row][0] * position[0]
            + rotation[row][1] * position[1]
            + rotation[row][2] * position[2]);
    }
    view[3][3] = 1.0;
    view
}

fn view(yaw: f32, pitch: f32) -> View {
    View {
        eye: EYE,
        view_proj: mul(
            &perspective(SIZE.0 as f32 / SIZE.1 as f32),
            &camera_view(EYE, yaw, pitch),
        ),
    }
}

fn groups_and_table(program: &SceneProgram) -> (&[PrimitiveGroup], &[Range<u32>]) {
    match &program.indexed {
        Some(indexed) => (indexed.groups.as_slice(), indexed.draws.as_slice()),
        None => (&[], program.mesh.draws.as_slice()),
    }
}

#[derive(Debug, Default)]
struct PlanReport {
    counts: Counts,
    camera_ranges: Vec<(u32, Range<u32>)>,
    mirror_ranges: Vec<Range<u32>>,
    shadow_ranges: Vec<Range<u32>>,
    receiver: Option<Range<u32>>,
    role_intersections: Vec<usize>,
    culled_roles: usize,
    max_role_intersections: usize,
}

fn potential_counts(
    program: &SceneProgram,
    wet: bool,
    shadows: bool,
    post: bool,
    overlay: bool,
) -> Counts {
    Counts {
        camera_static: program.materials.len() as u64 + u64::from(wet),
        mirror_static: if wet {
            program
                .ground
                .as_ref()
                .map_or(0, |ground| ground.reflected.len() as u64)
        } else {
            0
        },
        shadow_static: u64::from(shadows),
        post_fullscreen: if post { 4 } else { 0 },
        overlay: u64::from(overlay),
    }
}

fn planned_counts(
    program: &SceneProgram,
    view: &View,
    wet: bool,
    shadows: bool,
    post: bool,
    overlay: bool,
) -> PlanReport {
    let (groups, table) = groups_and_table(program);
    let mut camera_buffers = PlanBuffers::default();
    let camera_plan = plan_visible_ranges(
        &mut camera_buffers,
        groups,
        table,
        &FrustumPlanes::from_view_proj(&view.view_proj),
    );
    let camera_ranges = camera_plan.lit.to_vec();
    let mut mirror_ranges = Vec::new();
    let mut role_intersections = Vec::new();
    let mut culled_roles = 0;
    let mut max_role_intersections = 0;
    if wet {
        let ground = program.ground.as_ref().expect("the fixture has wet roles");
        let mirrored = engine_renderer::planar::mirrored_view_projection(
            &view.view_proj,
            ground.receiver_plane_y,
        );
        let mut mirror_buffers = PlanBuffers::default();
        let mirror_plan = plan_visible_ranges(
            &mut mirror_buffers,
            groups,
            table,
            &FrustumPlanes::from_view_proj(&mirrored),
        );
        for role in &ground.reflected {
            let mut intersections = 0;
            for span in mirror_plan.merged {
                let start = role.range.start.max(span.start);
                let end = role.range.end.min(span.end);
                if end > start {
                    intersections += 1;
                    mirror_ranges.push(start..end);
                }
            }
            role_intersections.push(intersections);
            culled_roles += usize::from(intersections == 0);
            max_role_intersections = max_role_intersections.max(intersections);
        }
    }
    let mut shadow_ranges = Vec::new();
    if shadows {
        let light = day_preset();
        let cascade = try_cascade_for(
            light.dir_toward_light,
            program.bounds.min,
            program.bounds.max,
        )
        .expect("the fixture shadow cascade is representable");
        let mut light_buffers = PlanBuffers::default();
        let light_plan = plan_visible_ranges(
            &mut light_buffers,
            groups,
            table,
            &FrustumPlanes::from_view_proj(&cascade.matrix),
        );
        shadow_ranges = light_plan.merged.to_vec();
    }
    let counts = Counts {
        camera_static: camera_ranges.len() as u64 + u64::from(wet),
        mirror_static: mirror_ranges.len() as u64,
        shadow_static: shadow_ranges.len() as u64,
        post_fullscreen: if post { 4 } else { 0 },
        // The existing post branch does not enter the main-pass overlay site.
        overlay: u64::from(overlay && !post),
    };
    PlanReport {
        counts,
        camera_ranges,
        mirror_ranges,
        shadow_ranges,
        receiver: program
            .ground
            .as_ref()
            .map(|ground| ground.receiver.range.clone()),
        role_intersections,
        culled_roles,
        max_role_intersections,
    }
}

/// Recorder-branch availability, independent of the CPU visibility plan.
/// Prepared device cases ensure every family; synthetic cases vary these
/// switches to pin the recorder's guards without claiming invalid device input.
#[derive(Debug, Clone)]
struct RecorderBranches {
    descriptor_sets: Vec<bool>,
    camera_family: bool,
    receiver: bool,
    mirror: bool,
    shadow: bool,
    post: bool,
    overlay: bool,
}

impl RecorderBranches {
    fn prepared(material_count: usize) -> Self {
        Self {
            descriptor_sets: vec![true; material_count],
            camera_family: true,
            receiver: true,
            mirror: true,
            shadow: true,
            post: true,
            overlay: true,
        }
    }
}

/// Derives expected ACTUAL commands from the exact recorder branches. Plan
/// ranges are inputs to those branches, never a universal actual-count oracle.
fn expected_actual_from_plan(
    plan: &PlanReport,
    wet: bool,
    shadows: bool,
    post: bool,
    overlay: bool,
    branches: &RecorderBranches,
) -> Counts {
    let material_commands = if branches.camera_family {
        plan.camera_ranges
            .iter()
            .filter(|(material, _)| {
                branches
                    .descriptor_sets
                    .get(*material as usize)
                    .copied()
                    .unwrap_or(false)
            })
            .count() as u64
    } else {
        0
    };
    // record_ground_redraw issues its command for Some(receiver), even when
    // the range is empty. Public admission requires nonempty receivers; the
    // synthetic empty-range case pins the command-site rule without attaching
    // an invalid scene.
    let receiver_command = u64::from(wet && branches.receiver && plan.receiver.is_some());
    let nonempty = |ranges: &[Range<u32>]| {
        ranges
            .iter()
            .filter(|range| range.end > range.start)
            .count() as u64
    };
    Counts {
        camera_static: material_commands + receiver_command,
        mirror_static: if wet && branches.mirror {
            nonempty(&plan.mirror_ranges)
        } else {
            0
        },
        shadow_static: if shadows && branches.shadow {
            nonempty(&plan.shadow_ranges)
        } else {
            0
        },
        post_fullscreen: if post && branches.post { 4 } else { 0 },
        // The main-pass overlay site is entered only outside an active post
        // recorder. A requested-but-unavailable post state takes the main arm.
        overlay: u64::from(overlay && branches.overlay && (!post || !branches.post)),
    }
}

fn planned_and_expected_actual(
    program: &SceneProgram,
    view: &View,
    wet: bool,
    shadows: bool,
    post: bool,
    overlay: bool,
) -> (PlanReport, Counts) {
    let plan = planned_counts(program, view, wet, shadows, post, overlay);
    let expected = expected_actual_from_plan(
        &plan,
        wet,
        shadows,
        post,
        overlay,
        &RecorderBranches::prepared(program.materials.len()),
    );
    (plan, expected)
}

fn culled_view(program: &SceneProgram) -> View {
    for yaw_step in 0..16 {
        let yaw = yaw_step as f32 * std::f32::consts::PI / 8.0;
        for pitch in [-0.15, 0.05, 0.25] {
            let view = view(yaw, pitch);
            let planned = planned_counts(program, &view, true, true, true, false);
            let potential = potential_counts(program, true, true, true, false);
            if planned.counts.camera_static < potential.camera_static
                && planned.culled_roles > 0
                && planned.max_role_intersections >= 2
                && planned.counts.shadow_static > 0
            {
                return view;
            }
        }
    }
    panic!("no deterministic view culls camera/roles and splits a reflected role");
}

fn scene_submission(
    program: &SceneProgram,
    view: &View,
    wet: bool,
    shadows: bool,
    post: bool,
    overlay: bool,
    size: (u32, u32),
) -> FrameSubmission<'static> {
    FrameSubmission {
        camera: FrameCamera {
            view_proj: view.view_proj,
            eye: view.eye,
        },
        output: OutputTarget { window_size: size },
        layers: DynamicLayers {
            debug_text: overlay.then_some("A"),
            ..Default::default()
        },
        scene: Some(SceneFrame {
            light: day_preset(),
            shadows: shadows.then_some(engine_renderer::ShadowFrame {
                bias: BIAS,
                bounds: program.bounds,
            }),
            population: None,
            population_snapshot: None,
            sky: None,
            post,
            wet: wet.then_some(WetFrame { ripple: None }),
        }),
    }
}

fn layers_submission(view: &View, size: (u32, u32), overlay: bool) -> FrameSubmission<'static> {
    FrameSubmission {
        camera: FrameCamera {
            view_proj: view.view_proj,
            eye: view.eye,
        },
        output: OutputTarget { window_size: size },
        layers: DynamicLayers {
            debug_text: overlay.then_some("A"),
            ..Default::default()
        },
        scene: None,
    }
}

fn new_renderer(
    video: &sdl3::VideoSubsystem,
    program: Option<SceneProgram>,
    demo_scene: DemoScenePreference,
) -> (Renderer, sdl3::video::Window) {
    new_renderer_with_surface(
        video,
        program,
        demo_scene,
        Some(CaptureSurfacePreference::Unclipped),
    )
}

fn new_renderer_with_surface(
    video: &sdl3::VideoSubsystem,
    program: Option<SceneProgram>,
    demo_scene: DemoScenePreference,
    capture_surface: Option<CaptureSurfacePreference>,
) -> (Renderer, sdl3::video::Window) {
    let window = video
        .window("PostRust geometry recorder", SIZE.0, SIZE.1)
        .vulkan()
        .build()
        .expect("the recorder window builds");
    let mut renderer = Renderer::new(
        &window,
        RenderConfig {
            demo_scene,
            validation: ValidationPreference::On,
            ..Default::default()
        },
    )
    .expect("the recorder renderer constructs");
    assert!(renderer.stats().validation_active);
    if let Some(capture_surface) = capture_surface {
        renderer.set_capture_surface(capture_surface);
    }
    if let Some(program) = program {
        renderer
            .attach_program(program)
            .expect("the fixture attaches");
    }
    (renderer, window)
}

fn warm(renderer: &mut Renderer, submission: &FrameSubmission<'_>, frames: usize) {
    for _ in 0..frames {
        let result = renderer
            .submit_frame(*submission)
            .expect("warm frame renders");
        assert!(result.presented, "warm frame presents: {result:?}");
    }
}

struct Measurement {
    result: FrameResult,
    capture: Option<CapturedFrame>,
    submit_ms: f64,
}

fn timed_submit(
    renderer: &mut Renderer,
    submission: &FrameSubmission<'_>,
    capture: bool,
    label: &str,
) -> Measurement {
    if capture {
        renderer
            .request_frame_capture()
            .expect("capture is requested");
    }
    let started = Instant::now();
    let result = renderer
        .submit_frame(*submission)
        .expect("measured frame renders");
    let submit_ms = started.elapsed().as_secs_f64() * 1000.0;
    assert!(result.presented, "measured frame presents: {result:?}");
    let capture = if capture {
        let captured = renderer
            .take_frame_capture()
            .expect("capture readback completes")
            .expect("a capture is ready");
        if let Some(directory) = std::env::var_os("GEOMETRY_RECORDER_CAPTURE_DIR") {
            let directory = std::path::PathBuf::from(directory);
            std::fs::create_dir_all(&directory).expect("capture directory creates");
            std::fs::write(directory.join(format!("{label}.rgba")), &captured.bytes)
                .expect("raw capture bytes are retained");
        }
        Some(captured)
    } else {
        None
    };
    Measurement {
        result,
        capture,
        submit_ms,
    }
}

fn measure(
    renderer: &mut Renderer,
    submission: &FrameSubmission<'_>,
    capture: bool,
    label: &str,
) -> Measurement {
    warm(renderer, submission, 2);
    timed_submit(renderer, submission, capture, label)
}

fn hex(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn capture_hash(capture: &Option<CapturedFrame>) -> String {
    capture.as_ref().map_or_else(
        || "null".to_owned(),
        |capture| quoted(&hex(&engine_core::sha256::digest(&capture.bytes))),
    )
}

fn emit_simple_case(
    label: &str,
    potential: Counts,
    planned: Counts,
    expected: Counts,
    measurement: &Measurement,
    validation_errors: u64,
) {
    let recorded = actual_counts(&measurement.result).json();
    println!(
        "GEOMETRY_RECORDER_CASE {{\"case\":{},\"potential\":{},\"planned_counts\":{},\"expected_actual\":{},\"recorded\":{},\"presented\":{},\"deferred\":{},\"present_out_of_date\":{},\"capture_sha256\":{},\"validation_errors\":{},\"submit_ms\":{},\"gpu_ms\":{}}}",
        quoted(label),
        potential.json(),
        planned.json(),
        expected.json(),
        recorded,
        measurement.result.presented,
        measurement.result.deferred,
        measurement.result.present_out_of_date,
        capture_hash(&measurement.capture),
        validation_errors,
        measurement.submit_ms,
        measurement
            .result
            .gpu_render_ms
            .map_or_else(|| "null".to_owned(), |ms| ms.to_string()),
    );
}

struct CaseOutput {
    capture: Option<CapturedFrame>,
}

#[allow(clippy::too_many_arguments)]
fn run_case(
    video: &sdl3::VideoSubsystem,
    kind: SceneKind,
    view: &View,
    wet: bool,
    shadows: bool,
    post: bool,
    overlay: bool,
) -> CaseOutput {
    run_program_case(
        video,
        kind.name(),
        program(kind),
        view,
        wet,
        shadows,
        post,
        overlay,
    )
}

#[allow(clippy::too_many_arguments)]
fn run_program_case(
    video: &sdl3::VideoSubsystem,
    case_name: &str,
    program: SceneProgram,
    view: &View,
    wet: bool,
    shadows: bool,
    post: bool,
    overlay: bool,
) -> CaseOutput {
    let potential = potential_counts(&program, wet, shadows, post, overlay);
    let (planned, expected) =
        planned_and_expected_actual(&program, view, wet, shadows, post, overlay);
    let submission = scene_submission(&program, view, wet, shadows, post, overlay, SIZE);
    let (mut renderer, _window) = new_renderer(video, Some(program), DemoScenePreference::Omitted);
    let label = format!(
        "{}-wet{}-post{}-shadows{}-overlay{}",
        case_name,
        u8::from(wet),
        u8::from(post),
        u8::from(shadows),
        u8::from(overlay)
    );
    let measurement = measure(&mut renderer, &submission, true, &label);
    assert_counts(&measurement.result, expected);
    let validation_errors = renderer.stats().validation_errors;
    assert_eq!(
        validation_errors,
        0,
        "{:?}",
        renderer.stats().recent_validation
    );
    let recorded = actual_counts(&measurement.result).json();
    println!(
        "GEOMETRY_RECORDER_CASE {{\"case\":{},\"potential\":{},\"planned_counts\":{},\"planned_camera_ranges\":{},\"planned_mirror_ranges\":{},\"planned_shadow_ranges\":{},\"role_intersections\":{},\"culled_roles\":{},\"max_role_intersections\":{},\"expected_actual\":{},\"recorded\":{},\"presented\":{},\"deferred\":{},\"present_out_of_date\":{},\"capture_sha256\":{},\"validation_errors\":{},\"submit_ms\":{},\"gpu_ms\":{}}}",
        quoted(&label),
        potential.json(),
        planned.counts.json(),
        quoted(&format!("{:?}", planned.camera_ranges)),
        quoted(&format!("{:?}", planned.mirror_ranges)),
        quoted(&format!("{:?}", planned.shadow_ranges)),
        quoted(&format!("{:?}", planned.role_intersections)),
        planned.culled_roles,
        planned.max_role_intersections,
        expected.json(),
        recorded,
        measurement.result.presented,
        measurement.result.deferred,
        measurement.result.present_out_of_date,
        capture_hash(&measurement.capture),
        validation_errors,
        measurement.submit_ms,
        measurement
            .result
            .gpu_render_ms
            .map_or_else(|| "null".to_owned(), |ms| ms.to_string()),
    );
    CaseOutput {
        capture: measurement.capture,
    }
}

#[test]
fn indexed_fixture_expands_byte_for_byte_and_culling_view_is_nonvacuous() {
    for kind in [SceneKind::Indexed, SceneKind::Culled] {
        let program = program(kind);
        let indexed = program.indexed.as_ref().expect("indexed fixture");
        let expanded = indexed
            .stream
            .expand_against(&program.mesh.vertices, 0..indexed.stream.len());
        assert_eq!(
            vertex_bytes(&expanded),
            vertex_bytes(&flat_program().mesh.vertices)
        );
        if kind == SceneKind::Culled {
            assert!(!indexed.groups.is_empty());
            let view = culled_view(&program);
            let planned = planned_counts(&program, &view, true, true, true, false);
            let potential = potential_counts(&program, true, true, true, false);
            assert!(planned.counts.camera_static < potential.camera_static);
            assert!(planned.culled_roles > 0);
            assert!(planned.max_role_intersections >= 2);
            assert!(planned.counts.shadow_static > 0);
        }
    }
}

fn guard_plan() -> PlanReport {
    PlanReport {
        // Deliberately wrong as an actual oracle: only the independent plan
        // column carries these values. Branch expectations ignore them.
        counts: Counts {
            camera_static: 90,
            mirror_static: 90,
            shadow_static: 90,
            post_fullscreen: 90,
            overlay: 90,
        },
        camera_ranges: vec![(0, 0..6), (1, 6..12), (2, 12..18)],
        mirror_ranges: vec![0..6, 6..6, 12..18],
        shadow_ranges: vec![0..3, 3..3, 6..9],
        receiver: Some(0..0),
        ..Default::default()
    }
}

#[test]
fn actual_expectation_uses_descriptor_and_family_guards() {
    let plan = guard_plan();
    let prepared = RecorderBranches::prepared(3);
    let expected = expected_actual_from_plan(&plan, true, true, false, false, &prepared);
    assert_eq!(expected.camera_static, 4, "three sets plus the receiver");

    let mut missing_set = prepared.clone();
    missing_set.descriptor_sets[1] = false;
    let expected = expected_actual_from_plan(&plan, true, true, false, false, &missing_set);
    assert_eq!(
        expected.camera_static, 3,
        "the unavailable set skips its draw"
    );

    let mut no_family = prepared.clone();
    no_family.camera_family = false;
    no_family.receiver = false;
    let expected = expected_actual_from_plan(&plan, true, true, false, false, &no_family);
    assert_eq!(
        expected.camera_static, 0,
        "the family belt guard skips the arm"
    );
    assert_eq!(
        expected.mirror_static, 2,
        "other families keep their own guards"
    );
    assert_eq!(expected.shadow_static, 2);
}

#[test]
fn actual_expectation_counts_issued_empty_receiver_and_only_nonempty_spans() {
    let plan = guard_plan();
    let expected = expected_actual_from_plan(
        &plan,
        true,
        true,
        false,
        false,
        &RecorderBranches::prepared(3),
    );
    assert_eq!(
        expected.camera_static, 4,
        "Some(0..0) still issues the receiver command at its command site"
    );
    assert_eq!(
        expected.mirror_static, 2,
        "the empty mirror intersection is skipped"
    );
    assert_eq!(
        expected.shadow_static, 2,
        "the empty shadow span is skipped"
    );
    assert_eq!(
        plan.counts.camera_static, 90,
        "the separate plan column is untouched"
    );
}

#[test]
fn actual_expectation_follows_post_and_overlay_branches() {
    let plan = guard_plan();
    let prepared = RecorderBranches::prepared(3);
    let post = expected_actual_from_plan(&plan, true, true, true, true, &prepared);
    assert_eq!(post.post_fullscreen, 4);
    assert_eq!(
        post.overlay, 0,
        "the active post branch excludes the main overlay site"
    );

    let mut main = prepared.clone();
    main.post = false;
    let main = expected_actual_from_plan(&plan, true, true, true, true, &main);
    assert_eq!(main.post_fullscreen, 0);
    assert_eq!(
        main.overlay, 1,
        "the unavailable post state takes the main arm"
    );

    let empty = expected_actual_from_plan(
        &PlanReport::default(),
        false,
        false,
        false,
        false,
        &prepared,
    );
    assert_eq!(empty, Counts::default());
}

#[test]
#[ignore = "requires an SDL Vulkan drawable and validation layers"]
fn flat_indexed_and_culled_dry_wet_matrix_preserves_presented_bytes() {
    let _guard = sdl_lock();
    let sdl = sdl3::init().expect("SDL initializes");
    let video = sdl.video().expect("SDL video initializes");
    let culled_program = program(SceneKind::Culled);
    let view = culled_view(&culled_program);
    let mut captures: BTreeMap<(bool, bool, bool), [Option<CapturedFrame>; 3]> = BTreeMap::new();
    for kind in KINDS {
        for wet in [false, true] {
            for post in [false, true] {
                for shadows in [false, true] {
                    let output = run_case(&video, kind, &view, wet, shadows, post, false);
                    captures
                        .entry((wet, post, shadows))
                        .or_insert_with(|| [None, None, None])[kind.index()] = output.capture;
                }
            }
        }
    }
    for ((wet, post, shadows), frames) in captures {
        let flat = frames[0].as_ref().expect("flat capture exists");
        for kind in [SceneKind::Indexed, SceneKind::Culled] {
            let other = frames[kind.index()]
                .as_ref()
                .expect("indexed capture exists");
            assert_eq!((flat.width, flat.height), (other.width, other.height));
            assert_eq!(
                flat.bytes, other.bytes,
                "{kind:?} changed presented bytes at wet={wet} post={post} shadows={shadows}"
            );
        }
    }

    // Empty a role that contributes in the unmodified fixture. The expected
    // actual count comes from the recorder's nonempty-intersection guard, not
    // from the number of authored roles or the independent plan total.
    let full_plan = planned_counts(&culled_program, &view, true, false, false, false);
    let role = full_plan
        .role_intersections
        .iter()
        .position(|&count| count > 0)
        .expect("the disjoint-span fixture has a contributing role");
    let full_expected = expected_actual_from_plan(
        &full_plan,
        true,
        false,
        false,
        false,
        &RecorderBranches::prepared(culled_program.materials.len()),
    );
    let mut empty_role = culled_program.clone();
    let start = empty_role.ground.as_ref().unwrap().reflected[role]
        .range
        .start;
    empty_role.ground.as_mut().unwrap().reflected[role].range = start..start;
    let (empty_plan, empty_expected) =
        planned_and_expected_actual(&empty_role, &view, true, false, false, false);
    assert_eq!(empty_plan.role_intersections[role], 0);
    assert!(empty_expected.mirror_static < full_expected.mirror_static);
    assert!(
        empty_plan
            .mirror_ranges
            .iter()
            .all(|range| range.end > range.start)
    );
    run_program_case(
        &video,
        "culled-empty-role",
        empty_role,
        &view,
        true,
        false,
        false,
        false,
    );
}

#[test]
#[ignore = "requires an SDL Vulkan drawable and validation layers"]
fn empty_deferred_and_failed_frames_do_not_leak_recorded_counts() {
    let _guard = sdl_lock();
    let sdl = sdl3::init().expect("SDL initializes");
    let video = sdl.video().expect("SDL video initializes");
    let view = view(0.0, 0.05);

    let empty_submission = layers_submission(&view, SIZE, false);
    let (mut empty, _empty_window) = new_renderer(&video, None, DemoScenePreference::Omitted);
    let measurement = measure(&mut empty, &empty_submission, true, "empty");
    assert!(measurement.result.presented && !measurement.result.deferred);
    assert_counts(&measurement.result, Counts::default());
    emit_simple_case(
        "empty",
        Counts::default(),
        Counts::default(),
        Counts::default(),
        &measurement,
        empty.stats().validation_errors,
    );
    assert_eq!(empty.stats().validation_errors, 0);

    let program = program(SceneKind::Culled);
    let view = culled_view(&program);
    let submission = scene_submission(&program, &view, true, true, true, false, SIZE);
    let potential = potential_counts(&program, true, true, true, false);
    let (plan, expected) = planned_and_expected_actual(&program, &view, true, true, true, false);
    let (mut deferred, _deferred_window) = new_renderer_with_surface(
        &video,
        Some(program.clone()),
        DemoScenePreference::Omitted,
        None,
    );
    warm(&mut deferred, &submission, 2);
    let mut minimized = submission;
    minimized.output.window_size = (0, 0);
    let started = Instant::now();
    let deferred_result = deferred
        .submit_frame(minimized)
        .expect("zero extent defers");
    let deferred_measurement = Measurement {
        result: deferred_result,
        capture: None,
        submit_ms: started.elapsed().as_secs_f64() * 1000.0,
    };
    assert!(deferred_result.deferred && !deferred_result.presented);
    assert_counts(&deferred_result, Counts::default());
    emit_simple_case(
        "deferred",
        potential,
        plan.counts,
        Counts::default(),
        &deferred_measurement,
        deferred.stats().validation_errors,
    );

    let recovered = timed_submit(&mut deferred, &submission, false, "deferred-recovered");
    assert!(recovered.result.presented && !recovered.result.deferred);
    assert_counts(&recovered.result, expected);
    assert_not_double_counts(&recovered.result, expected);
    emit_simple_case(
        "deferred-recovered",
        potential,
        plan.counts,
        expected,
        &recovered,
        deferred.stats().validation_errors,
    );
    assert_eq!(deferred.stats().validation_errors, 0);

    for site in [
        LifecycleFaultSite::FrameRecord,
        LifecycleFaultSite::FrameSubmit,
    ] {
        let (mut renderer, _window) = new_renderer_with_surface(
            &video,
            Some(program.clone()),
            DemoScenePreference::Omitted,
            None,
        );
        warm(&mut renderer, &submission, 2);
        renderer.inject_lifecycle_fault(site, 1);
        let error = renderer
            .submit_frame(submission)
            .expect_err("the injected boundary refuses the frame");
        assert!(
            matches!(error, RendererError::InjectedFault(_)),
            "{error:?}"
        );
        let label = format!("fault-{site:?}");
        let recovered = timed_submit(&mut renderer, &submission, false, &label);
        assert!(recovered.result.presented, "{site:?} retry presents");
        assert_counts(&recovered.result, expected);
        assert_not_double_counts(&recovered.result, expected);
        emit_simple_case(
            &label,
            potential,
            plan.counts,
            expected,
            &recovered,
            renderer.stats().validation_errors,
        );
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "{site:?}: {:?}",
            renderer.stats().recent_validation
        );
    }
}

fn validation_phase(renderer: &Renderer, label: &str) {
    let stats = renderer.stats();
    println!(
        "GEOMETRY_RECORDER_PHASE case={} validation_errors={} frames_presented={} swapchain_images={} recent_validation={:?}",
        quoted(label),
        stats.validation_errors,
        stats.frames_presented,
        stats.swapchain_images,
        stats.recent_validation
    );
    assert_eq!(
        stats.validation_errors, 0,
        "{label}: {:?}",
        stats.recent_validation
    );
}

#[test]
#[ignore = "requires an SDL Vulkan drawable and validation layers"]
fn fault_phase_probe_requires_clean_release_and_retries() {
    let _guard = sdl_lock();
    let sdl = sdl3::init().expect("SDL initializes");
    let video = sdl.video().expect("SDL video initializes");
    let program = flat_program();
    let view = view(0.0, 0.05);
    let submission = scene_submission(&program, &view, false, false, false, false, SIZE);
    let (mut renderer, _window) =
        new_renderer_with_surface(&video, Some(program), DemoScenePreference::Omitted, None);
    for frame in 0..3 {
        warm(&mut renderer, &submission, 1);
        validation_phase(&renderer, &format!("warm-{frame}"));
    }

    renderer.inject_lifecycle_fault(LifecycleFaultSite::FrameRecord, 1);
    let error = renderer
        .submit_frame(submission)
        .expect_err("FrameRecord injection refuses the frame");
    assert!(
        matches!(error, RendererError::InjectedFault(_)),
        "{error:?}"
    );
    validation_phase(&renderer, "injected-error-before-drain");

    // A deferred call returns through finish_frame and drains queued validation
    // without acquiring or presenting an image. It therefore attributes any
    // already-queued release hazard without creating a new present hazard.
    let mut drain = submission;
    drain.output.window_size = (0, 0);
    let deferred = renderer
        .submit_frame(drain)
        .expect("validation drain defers");
    assert!(deferred.deferred && !deferred.presented);
    validation_phase(&renderer, "after-deferred-validation-drain");

    for retry in 0..3 {
        let result = renderer.submit_frame(submission).expect("retry renders");
        assert!(result.presented);
        validation_phase(&renderer, &format!("retry-{retry}"));
    }
    assert_eq!(renderer.stats().frames_presented, 6);
}

fn region_statics() -> RegionStatics {
    let quad = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
    ];
    let vertices = [0, 1, 2, 0, 2, 3]
        .into_iter()
        .map(|index| SceneVertex {
            pos: quad[index],
            col: [0.5, 0.5, 0.5],
        })
        .collect();
    RegionStatics { vertices }
}

fn la01_ndc(cascade: &engine_renderer::shadows::ShadowCascade, point: [f32; 3]) -> [f32; 3] {
    let clip: [f32; 4] = std::array::from_fn(|index| {
        cascade.matrix[0][index] * point[0]
            + cascade.matrix[1][index] * point[1]
            + cascade.matrix[2][index] * point[2]
            + cascade.matrix[3][index]
    });
    [clip[0] / clip[3], clip[1] / clip[3], clip[2] / clip[3]]
}

#[test]
fn la01_expanded_world_bounds_restore_cascade_coverage_and_depth() {
    let program = flat_program();
    let bounds = program.bounds;
    let light = day_preset().dir_toward_light;
    let attached = try_cascade_for(light, bounds.min, bounds.max).unwrap();
    let world = SceneBox {
        min: [98.0, 0.0, -2.0],
        max: [102.0, 5.0, 2.0],
        material: 0,
    };
    let expanded_bounds = SceneBounds {
        min: bounds.min,
        max: [102.0, bounds.max[1], bounds.max[2]],
    };
    let expanded = try_cascade_for(light, expanded_bounds.min, expanded_bounds.max).unwrap();
    let point = [100.0, 5.0, 0.0];
    let old_ndc = la01_ndc(&attached, point);
    let new_ndc = la01_ndc(&expanded, point);

    assert!(
        old_ndc[0] < -1.0 || old_ndc[0] > 1.0,
        "negative control: the attached-only cascade must clip the outside world point, got {old_ndc:?}"
    );
    assert!(
        (-1.0..=1.0).contains(&new_ndc[0])
            && (-1.0..=1.0).contains(&new_ndc[1])
            && (0.0..=1.0).contains(&new_ndc[2]),
        "the strict world union must cover the same point, got {new_ndc:?}"
    );

    let extent = 1024;
    let fx = (new_ndc[0] + 1.0) * 0.5 * extent as f32;
    let fy = (1.0 - (new_ndc[1] + 1.0) * 0.5) * extent as f32;
    let x = (fx as u32).min(extent - 1);
    let y = (fy as u32).min(extent - 1);
    let expected = engine_renderer::shadows::map_texel_depth(&expanded, &[world], x, y, extent);
    assert_eq!(
        expected.box_index,
        Some(0),
        "the expanded map hits the world box"
    );
    let hit = expected.hit.expect("the world-box depth oracle has a hit");
    let hit_ndc = la01_ndc(&expanded, hit);
    assert!(
        (hit_ndc[2] - expected.depth).abs() < 0.0001,
        "matrix depth {} and raycaster depth {} disagree at {x},{y}",
        hit_ndc[2],
        expected.depth
    );
}

// Follow a moving world box through the actual depth image. A separate
// foreground box shares the VBO but must never occlude the world.
fn world_shadow_probe(video: &sdl3::VideoSubsystem, view: &View) {
    use engine_renderer::shadows::{map_texel_depth, try_cascade_for};
    let program = flat_program();
    let bounds = program.bounds;
    let light = day_preset().dir_toward_light;
    let cascade = try_cascade_for(light, bounds.min, bounds.max).unwrap();
    let frame = scene_submission(&program, view, false, true, false, false, SIZE);
    let (mut renderer, _window) = new_renderer(video, Some(program), DemoScenePreference::Omitted);
    let mut foreground = Vec::new();
    engine_renderer::scene::push_box(&mut foreground, [0.0; 3], 8.0, 9.0, [1.0; 3]);
    let mut capture = |vertices: &[_], near: bool| {
        let mut submitted = frame;
        submitted.layers.world = vertices;
        submitted.layers.foreground = near.then_some(engine_renderer::SceneLayer {
            vertices: &foreground,
            view_proj: &view.view_proj,
        });
        renderer.request_shadow_map_capture().unwrap();
        let result = renderer.submit_frame(submitted).unwrap();
        assert_eq!(
            result.geometry.recorded_shadow_world_draws,
            u64::from(!vertices.is_empty())
        );
        assert_eq!(result.geometry.recorded_shadow_static_draws, 1);
        assert!(result.presented);
        renderer.take_shadow_map_capture().unwrap().unwrap()
    };
    let base = capture(&[], false);
    assert_eq!(capture(&[], true).depths, base.depths);
    for center in [-3.0, 3.0] {
        let mut vertices = Vec::new();
        engine_renderer::scene::push_box(&mut vertices, [center, 0.0, 0.0], 4.0, 5.0, [0.5; 3]);
        let map = capture(&vertices, true);
        let [a, b] = boxes();
        let expected = [
            a,
            b,
            SceneBox {
                min: [center - 2.0, 0.0, -2.0],
                max: [center + 2.0, 5.0, 2.0],
                material: 0,
            },
        ];
        let mut checked = 0;
        for y in (0..map.extent).step_by(4) {
            for x in (0..map.extent).step_by(4) {
                let texel = map_texel_depth(&cascade, &expected, x, y, map.extent);
                if let Some([hx, hy, hz]) = texel.hit
                    && texel.box_index == Some(2)
                    && (hy - 5.0).abs() < 0.0001
                    && (hx - center).abs() < 1.9
                    && hz.abs() < 1.9
                {
                    let index = (y * map.extent + x) as usize;
                    assert!(
                        (map.depths[index] - texel.depth).abs() < 0.0001,
                        "moving box depth at {x},{y}"
                    );
                    assert!(map.depths[index] < base.depths[index]);
                    checked += 1;
                }
            }
        }
        eprintln!("world caster x={center} known top texels={checked}");
        assert!(checked > 50);
        assert_eq!(capture(&vertices, false).depths, map.depths);
        assert_eq!(capture(&[], false).depths, base.depths);
    }
    // LA-01: an outside-AABB caster needs the expanded per-frame bounds.
    // This extends the existing ignored probe; it is not a new test target.
    let center = 100.0;
    let mut vertices = Vec::new();
    engine_renderer::scene::push_box(&mut vertices, [center, 0.0, 0.0], 4.0, 5.0, [0.5; 3]);
    let expanded_bounds = SceneBounds {
        min: bounds.min,
        max: [102.0, bounds.max[1], bounds.max[2]],
    };
    let expanded_cascade =
        try_cascade_for(light, expanded_bounds.min, expanded_bounds.max).unwrap();
    let mut expanded_frame = frame;
    expanded_frame
        .scene
        .as_mut()
        .unwrap()
        .shadows
        .as_mut()
        .unwrap()
        .bounds = expanded_bounds;
    let mut capture_expanded = |vertices: &[_], near: bool, overlay: bool| {
        let mut submitted = expanded_frame;
        submitted.layers.world = vertices;
        submitted.layers.foreground = near.then_some(engine_renderer::SceneLayer {
            vertices: &foreground,
            view_proj: &view.view_proj,
        });
        submitted.layers.debug_text = overlay.then_some("A");
        renderer.request_shadow_map_capture().unwrap();
        let result = renderer.submit_frame(submitted).unwrap();
        assert_eq!(
            result.geometry.recorded_shadow_world_draws,
            u64::from(!vertices.is_empty())
        );
        assert_eq!(result.geometry.recorded_shadow_static_draws, 1);
        assert!(result.presented);
        renderer.take_shadow_map_capture().unwrap().unwrap()
    };
    let expanded_base = capture_expanded(&[], false, false);
    let map = capture_expanded(&vertices, true, false);
    let [a, b] = boxes();
    let expected = [
        a,
        b,
        SceneBox {
            min: [center - 2.0, 0.0, -2.0],
            max: [center + 2.0, 5.0, 2.0],
            material: 0,
        },
    ];
    let mut checked = 0;
    for y in (0..map.extent).step_by(4) {
        for x in (0..map.extent).step_by(4) {
            let texel = map_texel_depth(&expanded_cascade, &expected, x, y, map.extent);
            if let Some([hx, hy, hz]) = texel.hit
                && texel.box_index == Some(2)
                && (hy - 5.0).abs() < 0.0001
                && (hx - center).abs() < 1.9
                && hz.abs() < 1.9
            {
                let index = (y * map.extent + x) as usize;
                assert!(
                    (map.depths[index] - texel.depth).abs() < 0.0001,
                    "outside world depth at {x},{y}"
                );
                assert!(map.depths[index] < expanded_base.depths[index]);
                checked += 1;
            }
        }
    }
    eprintln!("LA-01 outside world caster known top texels={checked}");
    assert!(checked > 50);
    assert_eq!(capture_expanded(&vertices, false, false).depths, map.depths);
    assert_eq!(
        capture_expanded(&vertices, true, true).depths,
        map.depths,
        "foreground and HUD must not change the outside world's shadow map"
    );
    assert_eq!(
        capture_expanded(&[], false, false).depths,
        expanded_base.depths
    );

    // Pending and completed-but-unread captures keep the pass alive.
    renderer.request_shadow_map_capture().unwrap();
    assert!(renderer.release_preview_shadows().is_err());
    renderer.submit_frame(frame).unwrap();
    assert!(renderer.release_preview_shadows().is_err());
    assert_eq!(
        renderer.take_shadow_map_capture().unwrap().unwrap().depths,
        base.depths
    );
    let original = timed_submit(&mut renderer, &frame, true, "caster-three")
        .capture
        .unwrap();
    for count in [4, 9, 3] {
        renderer.release_preview_shadows().unwrap();
        renderer.release_preview_shadows().unwrap();
        // Split real triangles between identical materials. Every slot
        // must select the matching texture and shadow map after reattach.
        let mut changed = flat_program();
        changed.ground = None;
        while changed.materials.len() < count {
            let last = &mut changed.mesh.draws[2];
            let end = last.end;
            last.end -= 3;
            changed.mesh.draws.insert(3, end - 3..end);
            changed.materials.push(changed.materials[2]);
        }
        renderer.attach_program(changed).unwrap();
        for slot in 0..3 {
            let name = format!("caster-{count}-{slot}");
            let result = timed_submit(&mut renderer, &frame, true, &name);
            assert_eq!(
                result.result.geometry.recorded_camera_static_draws,
                count as u64
            );
            assert!(
                result.capture.unwrap().bytes == original.bytes,
                "material table changed pixels at {name}"
            );
        }
    }
    assert_eq!(renderer.stats().validation_errors, 0);
}

#[test]
#[ignore = "requires an SDL Vulkan drawable and validation layers"]
fn direct_resident_demo_and_overlay_sites_are_counted_once() {
    let _guard = sdl_lock();
    let sdl = sdl3::init().expect("SDL initializes");
    let video = sdl.video().expect("SDL video initializes");
    let view = view(0.0, 0.05);
    world_shadow_probe(&video, &view);
    let submission = layers_submission(&view, SIZE, false);

    let (mut resident, _resident_window) = new_renderer(&video, None, DemoScenePreference::Omitted);
    resident
        .attach_region_statics(region_statics())
        .expect("resident statics attach");
    let expected = Counts {
        camera_static: 1,
        ..Default::default()
    };
    let measurement = measure(&mut resident, &submission, true, "resident-static");
    assert_counts(&measurement.result, expected);
    emit_simple_case(
        "resident-static",
        expected,
        expected,
        expected,
        &measurement,
        resident.stats().validation_errors,
    );
    assert_eq!(resident.stats().validation_errors, 0);

    let (mut demo, _demo_window) = new_renderer(&video, None, DemoScenePreference::Included);
    let measurement = measure(&mut demo, &submission, true, "demo-static");
    assert_counts(&measurement.result, expected);
    emit_simple_case(
        "demo-static",
        expected,
        expected,
        expected,
        &measurement,
        demo.stats().validation_errors,
    );
    assert_eq!(demo.stats().validation_errors, 0);

    let overlay_submission = layers_submission(&view, SIZE, true);
    let (mut overlay, _overlay_window) = new_renderer(&video, None, DemoScenePreference::Omitted);
    let expected = Counts {
        overlay: 1,
        ..Default::default()
    };
    let measurement = measure(&mut overlay, &overlay_submission, true, "overlay");
    assert_counts(&measurement.result, expected);
    assert_eq!(measurement.result.geometry.dynamic_draw_calls, 1);
    emit_simple_case(
        "overlay",
        expected,
        expected,
        expected,
        &measurement,
        overlay.stats().validation_errors,
    );
    assert_eq!(overlay.stats().validation_errors, 0);

    // Supplied overlay work is potential work only on the existing post branch;
    // the main-pass overlay recorder is not entered there.
    let program = flat_program();
    let potential = potential_counts(&program, false, false, true, true);
    let (plan, expected) = planned_and_expected_actual(&program, &view, false, false, true, true);
    let post_submission = scene_submission(&program, &view, false, false, true, true, SIZE);
    let (mut post, _post_window) =
        new_renderer(&video, Some(program), DemoScenePreference::Omitted);
    let measurement = measure(&mut post, &post_submission, true, "post-overlay");
    assert_counts(&measurement.result, expected);
    emit_simple_case(
        "post-overlay",
        potential,
        plan.counts,
        expected,
        &measurement,
        post.stats().validation_errors,
    );
    assert_eq!(post.stats().validation_errors, 0);
}

#[test]
#[ignore = "requires an SDL Vulkan drawable and validation layers"]
fn timing_emits_raw_samples_separately_from_counts() {
    let _guard = sdl_lock();
    let sdl = sdl3::init().expect("SDL initializes");
    let video = sdl.video().expect("SDL video initializes");
    let culled_program = program(SceneKind::Culled);
    let view = culled_view(&culled_program);
    for (kind, wet, post, shadows) in [
        (SceneKind::Flat, false, false, false),
        (SceneKind::Flat, true, true, true),
        (SceneKind::Culled, true, true, true),
    ] {
        let program = program(kind);
        let submission = scene_submission(&program, &view, wet, shadows, post, false, SIZE);
        let (_, expected) = planned_and_expected_actual(&program, &view, wet, shadows, post, false);
        let label = format!(
            "timing-{}-wet{}-post{}-shadows{}",
            kind.name(),
            u8::from(wet),
            u8::from(post),
            u8::from(shadows)
        );
        let (mut renderer, _window) =
            new_renderer(&video, Some(program), DemoScenePreference::Omitted);
        warm(&mut renderer, &submission, 4);
        for iteration in 0..16 {
            let measurement = timed_submit(&mut renderer, &submission, false, &label);
            println!(
                "GEOMETRY_RECORDER_TIMING case={} iteration={} submit_ms={} gpu_ms={}",
                quoted(&label),
                iteration,
                measurement.submit_ms,
                measurement
                    .result
                    .gpu_render_ms
                    .map_or_else(|| "null".to_owned(), |ms| ms.to_string())
            );
            if iteration == 15 {
                assert_counts(&measurement.result, expected);
            }
        }
        assert_eq!(renderer.stats().validation_errors, 0);
    }
}
