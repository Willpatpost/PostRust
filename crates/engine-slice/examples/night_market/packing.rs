//! Exercise the renderer packing boundary against the actual market scenes.
use super::{Look, View, market, rain};
use engine_renderer::lit_scene::LightParams;
use engine_renderer::planar::mirrored_view_projection;
use engine_renderer::scene_culling::{
    CullScratch, FrustumPlanes, aabb_intersects_frustum, plan_visible_ranges,
    vertex_invocation_count,
};
use engine_renderer::shadows::{ShadowBias, try_cascade_for};
use engine_renderer::{
    AllocationStats, CapturedFrame, DynamicLayers, FrameCamera, FrameSubmission, IndexStream,
    LitVertex, OutputTarget, PrimitiveGroup, RenderConfig, Renderer, SceneBounds, SceneFrame,
    SceneProgram, ShadowFrame, SkyFrame, ValidationPreference, WetFrame,
};
use engine_shell::{DriverPreference, ShellApp, ShellConfig};
use std::ops::Range;

fn bits(v: &LitVertex) -> [u32; 8] {
    let [x, y, z] = v.pos;
    let [a, b, c] = v.normal;
    [x, y, z, a, b, c, v.uv[0], v.uv[1]].map(f32::to_bits)
}

fn prove(mut scene: SceneProgram) -> SceneProgram {
    let flat = scene.mesh.clone();
    scene.admit().unwrap();
    assert!(scene.pack_quad_runs().unwrap());
    scene.admit().unwrap();
    let live = scene.indexed.as_ref().unwrap();
    assert_eq!(live.draws, flat.draws);
    assert_eq!(live.stream.len() as usize, flat.vertices.len());
    assert!(
        size_of_val(scene.mesh.vertices.as_slice()) as u64 + live.stream.byte_len()
            < size_of_val(flat.vertices.as_slice()) as u64
    );
    for (range, span) in live.draws.iter().zip(&scene.mesh.draws) {
        for i in range.clone() {
            let j = live.stream.index(i);
            assert!(span.contains(&j));
            assert_eq!(
                bits(&flat.vertices[i as usize]),
                bits(&scene.mesh.vertices[j as usize])
            );
        }
    }
    assert!(!scene.pack_quad_runs().unwrap());
    scene
}

#[test]
fn both_streets_expand_exactly_including_reflection_and_receiver_ranges() {
    prove(market::program(false));
    for shops in [false, true] {
        let scene = rain::dress(
            market::program(shops),
            rain::Road::Compact,
            shops.then(rain::counter::Kit::embedded),
        );
        let plan = scene.ground.clone().unwrap();
        let packed = prove(scene);
        assert_eq!(packed.ground.as_ref().unwrap(), &plan);
    }
}

fn row(count: usize) -> SceneProgram {
    let mut s = market::program(false);
    s.ground = None;
    s.materials.truncate(1);
    let quad = s.mesh.vertices[..6].to_vec();
    s.mesh.vertices = quad.repeat(count);
    s.mesh.draws = std::iter::once(0..s.mesh.vertices.len() as u32).collect();
    s
}

fn nearest_row(count: usize) -> SceneProgram {
    let mut scene = row(count);
    scene.textures[0].role = engine_renderer::textures::TextureRole::PixelArt;
    scene
}

#[test]
fn width_tracks_packed_count_and_never_truncates_an_index() {
    let narrow = prove(nearest_row(16384));
    let wide = prove(nearest_row(16385));
    assert_eq!(narrow.mesh.vertices.len(), 65536);
    assert_eq!(wide.mesh.vertices.len(), 65540);
    assert!(matches!(
        narrow.indexed.unwrap().stream,
        IndexStream::U16(_)
    ));
    assert!(matches!(wide.indexed.unwrap().stream, IndexStream::U32(_)));

    // The paving texture uses trilinear filtering. A separated diagonal
    // must be included in the width calculation before writing any indices.
    for count in [13_107, 13_108, 16_384, 16_385] {
        let packed = prove(row(count));
        assert_eq!(packed.mesh.vertices.len(), 5 * count);
        let stream = packed.indexed.unwrap().stream;
        assert_eq!(matches!(stream, IndexStream::U16(_)), count == 13_107);
        assert_eq!(
            (0..6).map(|i| stream.index(i)).collect::<Vec<_>>(),
            [0, 1, 2, 0, 3, 4]
        );
    }
}

#[test]
fn skip_split_pairs_and_empty_draws_preserve_seams_and_refuse_bad_ranges() {
    let mut s = row(10);
    s.materials.resize(3, s.materials[0].clone());
    s.mesh.draws = vec![0..3, 3..3, 3..60];
    s.mesh.vertices[9].normal[0] = -0.0;
    s.mesh.vertices[6].normal[0] = 0.0;
    s.mesh.vertices[16].uv[0] += 0.01;
    let filtered = prove(s.clone());
    assert_eq!(filtered.mesh.draws, vec![0..3, 3..3, 3..53]);
    s.textures[0].role = engine_renderer::textures::TextureRole::PixelArt;
    let packed = prove(s);
    assert_eq!(packed.mesh.draws, vec![0..3, 3..3, 3..46]);
    let mut single = row(1);
    single.mesh.vertices[3].uv[0] += 0.01;
    assert!(!single.pack_quad_runs().unwrap());
    assert!(single.indexed.is_none());
    single.mesh.draws[0].end = 9;
    assert!(single.pack_quad_runs().is_err());
    assert!(single.indexed.is_none());
    assert_eq!(single.mesh.vertices.len(), 6);
}

#[test]
fn validation_scratch_depends_on_draws_and_rejects_the_same_bad_input() {
    use crate::test_allocations::{measure, measure_peak};
    let mut scenes = [row(1), row(16384), row(16385)];
    let mut baseline = None;
    for scene in &mut scenes {
        assert!(scene.pack_quad_runs().unwrap());
        let (_, peak) = measure_peak(|| scene.validate().unwrap());
        let (events, bytes, _) = measure(1, || scene.validate().unwrap());
        println!(
            "vertices={} events={events} allocated={bytes} peak={peak}",
            scene.mesh.vertices.len()
        );
        let cost = (events, bytes, peak);
        assert_eq!(
            *baseline.get_or_insert(cost),
            cost,
            "no index payload copies"
        );
        let original = scene.admit().unwrap();
        let indices = &mut scene.indexed.as_mut().unwrap().stream;
        match indices {
            IndexStream::U16(v) => v.pop().map(u32::from),
            IndexStream::U32(v) => v.pop(),
        }
        .unwrap();
        let error = scene.validate().unwrap_err().to_string();
        assert_eq!(error, scene.admit().unwrap_err().to_string());
        assert_eq!(
            original.draw_stream_len(),
            scene.indexed.as_ref().unwrap().stream.len() + 1
        );
    }
    let mut scene = rain::dress(
        market::program(true),
        rain::Road::Compact,
        Some(rain::counter::Kit::embedded()),
    );
    assert!(scene.pack_quad_runs().unwrap());
    let (_, peak) = measure_peak(|| scene.validate().unwrap());
    let (events, _, _) = measure(1, || scene.validate().unwrap());
    assert_eq!(
        events,
        baseline.unwrap().0,
        "no per-reflection diagnostic allocations"
    );
    let (snapshot, owned) = measure_peak(|| scene.admit().unwrap());
    println!("shops validation_peak={peak} owned_peak={owned}");
    assert!(peak < scene.indexed.as_ref().unwrap().stream.byte_len() as i64);
    assert!(
        owned
            >= scene
                .textures
                .iter()
                .map(|t| t.bytes.len() as i64)
                .sum::<i64>()
    );
    scene.textures[0].bytes.pop();
    assert_eq!(
        scene.validate().unwrap_err().to_string(),
        scene.admit().unwrap_err().to_string()
    );
    assert_eq!(
        snapshot.textures[0].bytes.len(),
        scene.textures[0].bytes.len() + 1
    );
}

/// Excludes source construction and cloning from both timers. The general
/// indexer only builds buffers, the pair path also updates the draw tables.
#[test]
#[ignore = "release measurement, run alone with --nocapture"]
fn measure_geometry_build() {
    use std::{hint::black_box, time::Instant};
    for shops in [false, true] {
        let scene = rain::dress(
            market::program(shops),
            rain::Road::Compact,
            shops.then(rain::counter::Kit::embedded),
        );
        let mut pair = Vec::new();
        let mut general = Vec::new();
        for trial in 0..105 {
            for packed in [trial % 2 == 0, trial % 2 != 0] {
                let mut input = scene.clone();
                let start = Instant::now();
                let (elapsed, vertices, stream) = if packed {
                    assert!(black_box(&mut input).pack_quad_runs().unwrap());
                    (
                        start.elapsed(),
                        input.mesh.vertices,
                        input.indexed.unwrap().stream,
                    )
                } else {
                    let (vertices, stream) = engine_renderer::lit_mesh::indexed_from_flat(
                        black_box(&input.mesh.vertices),
                    );
                    (start.elapsed(), vertices, stream)
                };
                if trial == 0 {
                    assert!(
                        stream
                            .expand_against(&vertices, 0..stream.len())
                            .iter()
                            .map(bits)
                            .eq(scene.mesh.vertices.iter().map(bits))
                    );
                    println!(
                        "shops={shops} pairs={packed} buffer_bytes={}",
                        size_of_val(vertices.as_slice()) as u64 + stream.byte_len()
                    );
                }
                if trial >= 5 {
                    let timings = if packed { &mut pair } else { &mut general };
                    timings.push(elapsed.as_micros());
                }
            }
        }
        for (name, mut samples) in [("pairs", pair), ("general", general)] {
            samples.sort_unstable();
            println!(
                "shops={shops} {name} p50_us={} p99_us={}",
                samples[49], samples[98]
            );
        }
    }
}

#[test]
#[ignore = "release measurement, run alone with --nocapture"]
fn measure_scene_validation() {
    use crate::test_allocations::measure_peak;
    for shops in [false, true] {
        let mut scene = rain::dress(
            market::program(shops),
            rain::Road::Compact,
            shops.then(rain::counter::Kit::embedded),
        );
        assert!(scene.pack_quad_runs().unwrap());
        let validate = || std::hint::black_box(&scene).validate().unwrap();
        let (_, peak) = measure_peak(validate);
        let mut samples = Vec::with_capacity(100);
        for i in 0..105 {
            let start = std::time::Instant::now();
            validate();
            if i >= 5 {
                samples.push(start.elapsed().as_micros());
            }
        }
        samples.sort_unstable();
        println!(
            "shops={shops} validation peak={peak} p50_us={} p99_us={}",
            samples[49], samples[98]
        );
    }
}

fn pack_for_groups(mut scene: SceneProgram) -> SceneProgram {
    if scene.indexed.is_none() {
        assert!(scene.pack_quad_runs().unwrap());
    }
    scene
}

fn stream_bits(scene: &SceneProgram) -> Vec<[u32; 8]> {
    let geometry = scene.indexed.as_ref().unwrap();
    (0..geometry.stream.len())
        .map(|position| bits(&scene.mesh.vertices[geometry.stream.index(position) as usize]))
        .collect()
}

/// Slow independent containment oracle. This does not call the grouping
/// helper's position closure or reuse its bounds arithmetic.
fn independent_group_walk(scene: &SceneProgram, limit: u32) {
    scene
        .validate_group_containment()
        .expect("strict group containment");
    let geometry = scene.indexed.as_ref().unwrap();
    let mut at = 0;
    for (group_index, group) in geometry.groups.iter().enumerate() {
        assert_eq!(group.range.start, at, "group {group_index} starts a gap");
        assert!(!group.range.is_empty());
        assert!((group.range.end - group.range.start) / 3 <= limit);
        assert!(
            geometry
                .draws
                .iter()
                .any(|span| { span.start <= group.range.start && group.range.end <= span.end })
        );
        let mut expected: Option<SceneBounds> = None;
        for position in group.range.clone() {
            let vertex = scene.mesh.vertices[geometry.stream.index(position) as usize];
            let bounds = expected.get_or_insert(SceneBounds {
                min: vertex.pos,
                max: vertex.pos,
            });
            for axis in 0..3 {
                let coordinate = vertex.pos[axis];
                assert!(coordinate >= group.bounds.min[axis]);
                assert!(coordinate <= group.bounds.max[axis]);
                if coordinate < bounds.min[axis] {
                    bounds.min[axis] = coordinate;
                }
                if coordinate > bounds.max[axis] {
                    bounds.max[axis] = coordinate;
                }
            }
        }
        assert_eq!(group.bounds, expected.unwrap());
        at = group.range.end;
    }
    assert_eq!(at, geometry.stream.len());
}

#[test]
fn grouping_containment_covers_district_market_marquee_and_loaded_gltf() {
    let marquee = Look::parse(&[
        "--marquee".into(),
        "--indexed".into(),
        "--compact-road".into(),
        "--rain".into(),
    ])
    .unwrap()
    .0
    .fixture();
    let scenes = vec![
        ("district-4-rows", pack_for_groups(market::district(4))),
        ("plain-market", pack_for_groups(market::program(false))),
        ("marquee", marquee),
        (
            "loaded-gltf",
            engine_slice::app::gltf::import(rain::counter::MODEL).unwrap(),
        ),
    ];
    for (name, mut scene) in scenes {
        let expected = stream_bits(&scene);
        for limit in [1, 257, 1024, u32::MAX] {
            scene
                .partition_indexed_draws(std::num::NonZeroU32::new(limit).unwrap())
                .unwrap();
            independent_group_walk(&scene, limit);
            assert_eq!(
                stream_bits(&scene),
                expected,
                "triangle fetch order changed"
            );
            let geometry = scene.indexed.as_ref().unwrap();
            println!(
                "GEOMETRY_GROUP scene={name} limit={limit} groups={} triangles={} stream_positions={} containment=independent",
                geometry.groups.len(),
                geometry.stream.len() / 3,
                geometry.stream.len(),
            );
        }
    }

    let mut invalid = pack_for_groups(market::program(false));
    invalid
        .partition_indexed_draws(std::num::NonZeroU32::new(64).unwrap())
        .unwrap();
    invalid.indexed.as_mut().unwrap().groups[0].bounds = SceneBounds {
        min: [1.0e20; 3],
        max: [1.1e20; 3],
    };
    invalid
        .validate()
        .expect("default acceptance remains finite/ordered only");
    assert!(
        invalid.validate_group_containment().is_err(),
        "strict opt-in validation refuses the finite wrong AABB"
    );
}

const TRACE_SIZE: (u32, u32) = (320, 180);

#[derive(Clone, Copy)]
struct TraceCase {
    name: &'static str,
    size: (u32, u32),
    camera: FrameCamera,
    wet: bool,
    shadows: bool,
    sky: bool,
}

fn view_trace(
    name: &'static str,
    size: (u32, u32),
    view: View,
    wet: bool,
    shadows: bool,
    sky: bool,
) -> TraceCase {
    TraceCase {
        name,
        size,
        camera: crate::camera(size, view),
        wet,
        shadows,
        sky,
    }
}

fn trace_light() -> LightParams {
    LightParams {
        dir_toward_light: [-0.6, 0.48, 0.64],
        light_color: [1.35, 1.45, 1.58],
        ambient: [0.92, 0.88, 1.04],
    }
}

fn ortho_trace(min: [f32; 3], max: [f32; 3]) -> [[f32; 4]; 4] {
    let center = |axis: usize| (min[axis] + max[axis]) / 2.0;
    let half = |axis: usize| ((max[axis] - min[axis]) / 2.0).max(1.0);
    let mut matrix = [[0.0f32; 4]; 4];
    matrix[0][0] = 1.0 / half(0);
    matrix[3][0] = -center(0) / half(0);
    matrix[1][1] = 1.0 / half(1);
    matrix[3][1] = -center(1) / half(1);
    matrix[2][2] = 1.0 / (2.0 * half(2));
    matrix[3][2] = -center(2) / (2.0 * half(2)) + 0.5;
    matrix[3][3] = 1.0;
    matrix
}

fn trace_cases(scene: &SceneProgram) -> Vec<TraceCase> {
    let mut cases = vec![
        view_trace("arrival", TRACE_SIZE, rain::ARRIVAL, true, true, false),
        view_trace(
            "door-08",
            TRACE_SIZE,
            View {
                x: 8.0,
                z: 5.8,
                yaw: 0.0,
                pitch: 0.1,
            },
            true,
            true,
            false,
        ),
        view_trace(
            "door-16",
            TRACE_SIZE,
            View {
                x: 16.0,
                z: 5.8,
                yaw: 0.0,
                pitch: 0.1,
            },
            true,
            true,
            false,
        ),
        view_trace(
            "wall-proximity",
            TRACE_SIZE,
            View {
                x: 16.0,
                z: 1.5,
                yaw: 0.69,
                pitch: -0.06,
            },
            true,
            true,
            false,
        ),
        view_trace(
            "look-away",
            TRACE_SIZE,
            View {
                yaw: rain::ARRIVAL.yaw + std::f32::consts::PI,
                ..rain::ARRIVAL
            },
            true,
            true,
            false,
        ),
        view_trace(
            "reversal",
            TRACE_SIZE,
            View {
                yaw: -rain::CROSSING.yaw,
                ..rain::CROSSING
            },
            true,
            true,
            false,
        ),
        view_trace(
            "teleport-hachi",
            TRACE_SIZE,
            rain::counter::HACHI,
            true,
            true,
            false,
        ),
        view_trace(
            "teleport-miso",
            TRACE_SIZE,
            rain::counter::MISO,
            true,
            true,
            false,
        ),
        view_trace("aspect-square", (240, 240), rain::ARCADE, true, true, false),
        view_trace("aspect-tall", (180, 320), rain::COMMUTE, true, true, false),
        view_trace(
            "low-sky",
            TRACE_SIZE,
            View {
                pitch: -0.44,
                ..rain::ARRIVAL
            },
            true,
            true,
            true,
        ),
        view_trace(
            "mirror-only-wet",
            TRACE_SIZE,
            rain::counter::MISO,
            true,
            true,
            false,
        ),
        view_trace(
            "mirror-only-dry",
            TRACE_SIZE,
            rain::counter::MISO,
            false,
            true,
            false,
        ),
    ];
    let geometry = scene.indexed.as_ref().unwrap();
    let (group_index, group) = geometry
        .groups
        .iter()
        .enumerate()
        .find(|(_, group)| !group.range.is_empty())
        .unwrap();
    let tangent_min = [group.bounds.max[0], -100.0, -100.0];
    let tangent_max = [group.bounds.max[0] + 20.0, 100.0, 100.0];
    let tangent = ortho_trace(tangent_min, tangent_max);
    assert!(aabb_intersects_frustum(
        &group.bounds,
        &FrustumPlanes::from_view_proj(&tangent)
    ));
    cases.push(TraceCase {
        name: "edge-tangent",
        size: TRACE_SIZE,
        camera: FrameCamera {
            view_proj: tangent,
            eye: [0.0, 1.65, 0.0],
        },
        wet: true,
        shadows: true,
        sky: false,
    });
    let outside = group.bounds.max[0] + 0.01;
    let outside_matrix = ortho_trace([outside, -100.0, -100.0], [outside + 20.0, 100.0, 100.0]);
    assert!(!aabb_intersects_frustum(
        &group.bounds,
        &FrustumPlanes::from_view_proj(&outside_matrix)
    ));
    cases.push(TraceCase {
        name: "edge-outside",
        size: TRACE_SIZE,
        camera: FrameCamera {
            view_proj: outside_matrix,
            eye: [0.0, 1.65, 0.0],
        },
        wet: true,
        shadows: true,
        sky: false,
    });
    println!(
        "GEOMETRY_TANGENCY group={group_index} bounds={:?}",
        group.bounds
    );
    cases
}

fn clip_range(a: &Range<u32>, b: &Range<u32>) -> Option<Range<u32>> {
    let start = a.start.max(b.start);
    let end = a.end.min(b.end);
    (start < end).then_some(start..end)
}

#[derive(Clone, Debug, Default, PartialEq)]
struct PlanRecord {
    camera_draws: usize,
    camera_positions: u64,
    light_draws: usize,
    light_positions: u64,
    mirror_spans: usize,
    mirror_positions: u64,
    reflection_draws: usize,
    reflection_positions: u64,
    off_camera_shadow_positions: u64,
    mirror_only_positions: u64,
    cull_passes: usize,
    mirror_merged: Vec<Range<u32>>,
    reflection_ranges: Vec<(usize, Range<u32>)>,
}

impl PlanRecord {
    fn reset(&mut self) {
        self.camera_draws = 0;
        self.camera_positions = 0;
        self.light_draws = 0;
        self.light_positions = 0;
        self.mirror_spans = 0;
        self.mirror_positions = 0;
        self.reflection_draws = 0;
        self.reflection_positions = 0;
        self.off_camera_shadow_positions = 0;
        self.mirror_only_positions = 0;
        self.cull_passes = 0;
        self.mirror_merged.clear();
        self.reflection_ranges.clear();
    }
}

struct TracePlanner<'a> {
    scene: &'a SceneProgram,
    cases: &'a [TraceCase],
    scratch: CullScratch,
    records: Vec<PlanRecord>,
}

impl<'a> TracePlanner<'a> {
    fn new(scene: &'a SceneProgram, cases: &'a [TraceCase]) -> Self {
        Self {
            scene,
            cases,
            scratch: CullScratch::default(),
            records: (0..cases.len()).map(|_| PlanRecord::default()).collect(),
        }
    }

    fn run(&mut self) -> &[PlanRecord] {
        let Self {
            scene,
            cases,
            scratch,
            records,
        } = self;
        let geometry = scene.indexed.as_ref().unwrap();
        let ground = scene.ground.as_ref();
        for (index, case) in cases.iter().enumerate() {
            let record = &mut records[index];
            record.reset();
            let camera = FrustumPlanes::from_view_proj(&case.camera.view_proj);
            let light = case.shadows.then(|| {
                FrustumPlanes::from_view_proj(
                    &try_cascade_for(
                        trace_light().dir_toward_light,
                        scene.bounds.min,
                        scene.bounds.max,
                    )
                    .unwrap()
                    .matrix,
                )
            });
            let mirror = case.wet.then(|| {
                FrustumPlanes::from_view_proj(&mirrored_view_projection(
                    &case.camera.view_proj,
                    ground.unwrap().receiver_plane_y,
                ))
            });
            for group in &geometry.groups {
                let camera_visible = aabb_intersects_frustum(&group.bounds, &camera);
                let light_visible = light
                    .as_ref()
                    .is_some_and(|frustum| aabb_intersects_frustum(&group.bounds, frustum));
                let mirror_visible = mirror
                    .as_ref()
                    .is_some_and(|frustum| aabb_intersects_frustum(&group.bounds, frustum));
                if light_visible && !camera_visible {
                    record.off_camera_shadow_positions +=
                        u64::from(group.range.end - group.range.start);
                }
                if mirror_visible && !camera_visible {
                    for role in &ground.unwrap().reflected {
                        if let Some(range) = clip_range(&group.range, &role.range) {
                            record.mirror_only_positions += u64::from(range.end - range.start);
                        }
                    }
                }
            }
            let plan = plan_visible_ranges(
                &mut scratch.camera,
                &geometry.groups,
                &geometry.draws,
                &camera,
            );
            record.camera_draws = plan.lit.len();
            record.camera_positions = vertex_invocation_count(plan.merged);
            record.cull_passes = 1;
            if let Some(frustum) = &light {
                let plan = plan_visible_ranges(
                    &mut scratch.light,
                    &geometry.groups,
                    &geometry.draws,
                    frustum,
                );
                record.light_draws = plan.merged.len();
                record.light_positions = vertex_invocation_count(plan.merged);
                record.cull_passes += 1;
            }
            if let Some(frustum) = &mirror {
                let plan = plan_visible_ranges(
                    &mut scratch.mirror,
                    &geometry.groups,
                    &geometry.draws,
                    frustum,
                );
                record.mirror_spans = plan.merged.len();
                record.mirror_positions = vertex_invocation_count(plan.merged);
                record.mirror_merged.extend_from_slice(plan.merged);
                for (role_index, role) in ground.unwrap().reflected.iter().enumerate() {
                    for span in plan.merged {
                        if let Some(range) = clip_range(&role.range, span) {
                            record.reflection_ranges.push((role_index, range));
                        }
                    }
                }
                record.reflection_draws = record.reflection_ranges.len();
                record.reflection_positions = record
                    .reflection_ranges
                    .iter()
                    .map(|(_, range)| u64::from(range.end - range.start))
                    .sum();
                record.cull_passes += 1;
            }
        }
        records.as_slice()
    }
}

fn print_plan(case: &TraceCase, record: &PlanRecord) {
    println!(
        "GEOMETRY_PLAN view={} size={}x{} cull_passes={} camera_draws={} camera_positions={} light_draws={} light_positions={} mirror_spans={} mirror_positions={} reflection_draws={} reflection_positions={} off_camera_shadow_positions={} mirror_only_positions={} mirror_merged={:?} reflection_ranges={:?}",
        case.name,
        case.size.0,
        case.size.1,
        record.cull_passes,
        record.camera_draws,
        record.camera_positions,
        record.light_draws,
        record.light_positions,
        record.mirror_spans,
        record.mirror_positions,
        record.reflection_draws,
        record.reflection_positions,
        record.off_camera_shadow_positions,
        record.mirror_only_positions,
        record.mirror_merged,
        record.reflection_ranges,
    );
}

fn marquee_flat() -> SceneProgram {
    Look::parse(&["--marquee".into(), "--compact-road".into(), "--rain".into()])
        .unwrap()
        .0
        .fixture()
}

fn marquee_indexed() -> SceneProgram {
    let mut scene = marquee_flat();
    assert!(scene.pack_quad_runs().unwrap());
    scene
}

#[test]
fn deterministic_camera_plans_cover_special_views_and_reuse_all_scratch() {
    let mut scene = marquee_indexed();
    scene
        .partition_indexed_draws(std::num::NonZeroU32::new(64).unwrap())
        .unwrap();
    scene.validate_group_containment().unwrap();
    let cases = trace_cases(&scene);
    let mut planner = TracePlanner::new(&scene, &cases);
    let expected = planner.run().to_vec();
    assert!(
        expected
            .iter()
            .any(|record| record.off_camera_shadow_positions > 0)
    );
    assert!(
        expected
            .iter()
            .any(|record| record.mirror_only_positions > 0)
    );
    assert!(expected.iter().any(|record| record.reflection_draws > 0));
    let (events, bytes, _) = crate::test_allocations::measure(4, || {
        assert_eq!(planner.run(), expected.as_slice());
    });
    assert_eq!((events, bytes), (0, 0), "warm culling scratch allocates");
    for (case, record) in cases.iter().zip(planner.run()) {
        print_plan(case, record);
    }
}

fn draw_trace(
    renderer: &mut Renderer,
    case: &TraceCase,
    bounds: SceneBounds,
) -> engine_renderer::FrameResult {
    renderer
        .submit_frame(FrameSubmission {
            camera: case.camera,
            output: OutputTarget {
                window_size: case.size,
            },
            layers: DynamicLayers::default(),
            scene: Some(SceneFrame {
                light: trace_light(),
                shadows: case.shadows.then_some(ShadowFrame {
                    bias: ShadowBias {
                        constant: 0.0015,
                        slope_scale: 0.002,
                    },
                    bounds,
                }),
                population_snapshot: None,
                population: None,
                sky: case.sky.then(|| {
                    let atmosphere = engine_renderer::sky::atmosphere_at(1.0);
                    SkyFrame {
                        palette: atmosphere.sky,
                        disc_dir: atmosphere.disc_dir,
                    }
                }),
                post: true,
                wet: case.wet.then_some(WetFrame { ripple: None }),
            }),
        })
        .expect("trace frame")
}

fn descriptor_key(stats: &AllocationStats) -> (u64, u64, u64, u64, u64, u64) {
    (
        stats.descriptor_pools,
        stats.descriptor_sets,
        stats.samplers,
        stats.descriptor_writes,
        stats.descriptor_write_payload_bytes,
        stats.per_material_sampler_entries,
    )
}

fn capture_representation(
    app: &mut ShellApp,
    label: &str,
    scene: SceneProgram,
    cases: &[TraceCase],
) -> (Vec<CapturedFrame>, AllocationStats, Vec<AllocationStats>) {
    let mut window = app.window().clone();
    window
        .set_size(TRACE_SIZE.0, TRACE_SIZE.1)
        .expect("reset trace extent");
    window.sync();
    let _ = app.frame();
    let bounds = scene.bounds;
    let mut renderer = Renderer::new(
        app.window(),
        RenderConfig {
            validation: ValidationPreference::On,
            ..Default::default()
        },
    )
    .expect("trace renderer");
    renderer.attach_program(scene).expect("attach trace scene");
    let attached = renderer.allocations();
    let mut frames = Vec::with_capacity(cases.len());
    let mut view_allocations = Vec::with_capacity(cases.len());
    for case in cases {
        if app.window_size() != case.size {
            window
                .set_size(case.size.0, case.size.1)
                .expect("resize trace extent");
            window.sync();
        }
        let _ = app.frame();
        renderer.request_frame_capture().unwrap();
        assert!(
            draw_trace(&mut renderer, case, bounds).presented,
            "{}",
            case.name
        );
        let frame = renderer
            .take_frame_capture()
            .unwrap()
            .expect("trace capture");
        assert_eq!((frame.width, frame.height), case.size, "{}", case.name);
        let allocations = renderer.allocations();
        println!(
            "GEOMETRY_DESCRIPTOR representation={label} view={} pools={} sets={} samplers={} writes={} payload={} material_samplers={} recorder_counts=integration-request",
            case.name,
            allocations.descriptor_pools,
            allocations.descriptor_sets,
            allocations.samplers,
            allocations.descriptor_writes,
            allocations.descriptor_write_payload_bytes,
            allocations.per_material_sampler_entries,
        );
        view_allocations.push(allocations);
        frames.push(frame);
    }
    assert_eq!(renderer.stats().validation_errors, 0);
    (frames, attached, view_allocations)
}

fn sdl_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| std::sync::Mutex::new(()))
        .lock()
        .unwrap()
}

#[test]
#[ignore = "requires an SDL Vulkan drawable; run serially with the selected software or desktop ICD"]
fn geometry_camera_trace_rgb_exact() {
    let _guard = sdl_lock();
    let mut app = ShellApp::new(ShellConfig {
        title: "geometry deterministic trace".into(),
        width: TRACE_SIZE.0,
        height: TRACE_SIZE.1,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("trace shell");
    let flat = marquee_flat();
    let indexed = marquee_indexed();
    let expected = flat.mesh.vertices.iter().map(bits).collect::<Vec<_>>();
    assert_eq!(stream_bits(&indexed), expected);
    let mut culled = indexed.clone();
    culled
        .partition_indexed_draws(std::num::NonZeroU32::new(64).unwrap())
        .unwrap();
    assert_eq!(stream_bits(&culled), expected);
    let mut cases = trace_cases(&culled);
    for case in &mut cases {
        // The existing shadowed descriptor family is compiled for three
        // materials. Marquee's eleven-material wet/sky trace keeps shadows
        // off; the separate three-material corner trace below covers the
        // actual shadow path without changing that renderer boundary.
        case.shadows = false;
    }
    let (flat_frames, flat_attached, flat_views) =
        capture_representation(&mut app, "flat", flat, &cases);
    let (indexed_frames, indexed_attached, indexed_views) =
        capture_representation(&mut app, "indexed", indexed, &cases);
    let (culled_frames, culled_attached, culled_views) =
        capture_representation(&mut app, "culled", culled, &cases);
    assert_eq!(
        descriptor_key(&flat_attached),
        descriptor_key(&indexed_attached)
    );
    assert_eq!(
        descriptor_key(&flat_attached),
        descriptor_key(&culled_attached)
    );
    for (index, case) in cases.iter().enumerate() {
        assert_eq!(
            descriptor_key(&flat_views[index]),
            descriptor_key(&indexed_views[index]),
            "flat/indexed descriptors at {}",
            case.name
        );
        assert_eq!(
            descriptor_key(&flat_views[index]),
            descriptor_key(&culled_views[index]),
            "flat/culled descriptors at {}",
            case.name
        );
        assert_eq!(
            flat_frames[index].bytes.as_slice(),
            indexed_frames[index].bytes.as_slice(),
            "flat/indexed RGBA at {}",
            case.name
        );
        assert_eq!(
            indexed_frames[index].bytes.as_slice(),
            culled_frames[index].bytes.as_slice(),
            "unculled/culled RGBA at {}",
            case.name
        );
        println!(
            "GEOMETRY_RGB view={} size={}x{} bytes={} flat_indexed_exact=true unculled_culled_exact=true",
            case.name,
            case.size.0,
            case.size.1,
            flat_frames[index].bytes.len(),
        );
    }
    let wet = cases
        .iter()
        .position(|case| case.name == "mirror-only-wet")
        .unwrap();
    let dry = cases
        .iter()
        .position(|case| case.name == "mirror-only-dry")
        .unwrap();
    assert_ne!(
        flat_frames[wet].bytes.as_slice(),
        flat_frames[dry].bytes.as_slice(),
        "the mirror trace must be non-vacuous"
    );
    geometry_corner_shadow_trace_rgb_exact(&mut app);
}

fn geometry_corner_shadow_trace_rgb_exact(app: &mut ShellApp) {
    let flat = engine_slice::corner_scene::corner_scene_description().into_program();
    let mut indexed = flat.clone();
    assert!(indexed.pack_quad_runs().unwrap());
    let expected = flat.mesh.vertices.iter().map(bits).collect::<Vec<_>>();
    assert_eq!(stream_bits(&indexed), expected);
    let mut culled = indexed.clone();
    culled
        .partition_indexed_draws(std::num::NonZeroU32::new(2).unwrap())
        .unwrap();
    let view = View {
        x: 0.0,
        z: 0.0,
        yaw: 0.78,
        pitch: 0.04,
    };
    let cases = vec![
        view_trace("corner-shadow-on", TRACE_SIZE, view, true, true, false),
        view_trace("corner-shadow-off", TRACE_SIZE, view, true, false, false),
        view_trace(
            "corner-look-away",
            TRACE_SIZE,
            View {
                yaw: view.yaw + std::f32::consts::PI,
                ..view
            },
            true,
            true,
            false,
        ),
    ];
    let mut planner = TracePlanner::new(&culled, &cases);
    let plans = planner.run().to_vec();
    assert!(
        plans
            .iter()
            .any(|record| record.off_camera_shadow_positions > 0)
    );
    for (case, record) in cases.iter().zip(&plans) {
        print_plan(case, record);
    }
    let (flat_frames, flat_attached, flat_views) =
        capture_representation(app, "corner-flat", flat, &cases);
    let (indexed_frames, indexed_attached, indexed_views) =
        capture_representation(app, "corner-indexed", indexed, &cases);
    let (culled_frames, culled_attached, culled_views) =
        capture_representation(app, "corner-culled", culled, &cases);
    assert_eq!(
        descriptor_key(&flat_attached),
        descriptor_key(&indexed_attached)
    );
    assert_eq!(
        descriptor_key(&flat_attached),
        descriptor_key(&culled_attached)
    );
    for (index, case) in cases.iter().enumerate() {
        assert_eq!(
            descriptor_key(&flat_views[index]),
            descriptor_key(&indexed_views[index])
        );
        assert_eq!(
            descriptor_key(&flat_views[index]),
            descriptor_key(&culled_views[index])
        );
        assert_eq!(
            flat_frames[index].bytes.as_slice(),
            indexed_frames[index].bytes.as_slice(),
            "corner flat/indexed RGBA at {}",
            case.name
        );
        assert_eq!(
            indexed_frames[index].bytes.as_slice(),
            culled_frames[index].bytes.as_slice(),
            "corner unculled/culled RGBA at {}",
            case.name
        );
        println!(
            "GEOMETRY_RGB view={} size={}x{} bytes={} flat_indexed_exact=true unculled_culled_exact=true",
            case.name,
            case.size.0,
            case.size.1,
            flat_frames[index].bytes.len(),
        );
    }
    assert_ne!(
        flat_frames[0].bytes.as_slice(),
        flat_frames[1].bytes.as_slice(),
        "the corner shadow trace must be non-vacuous"
    );
}

fn groups_for_ranges(scene: &SceneProgram, ranges: Vec<Range<u32>>) -> Vec<PrimitiveGroup> {
    let geometry = scene.indexed.as_ref().unwrap();
    let mut groups = Vec::with_capacity(ranges.len());
    let mut at = 0;
    for range in ranges {
        assert_eq!(range.start, at, "authoring ranges must be contiguous");
        assert!(!range.is_empty());
        assert!(range.start.is_multiple_of(3) && range.end.is_multiple_of(3));
        assert!(
            geometry
                .draws
                .iter()
                .any(|span| { span.start <= range.start && range.end <= span.end })
        );
        let mut bounds: Option<SceneBounds> = None;
        for position in range.clone() {
            let vertex = scene.mesh.vertices[geometry.stream.index(position) as usize];
            let local = bounds.get_or_insert(SceneBounds {
                min: vertex.pos,
                max: vertex.pos,
            });
            for axis in 0..3 {
                if vertex.pos[axis] < local.min[axis] {
                    local.min[axis] = vertex.pos[axis];
                }
                if vertex.pos[axis] > local.max[axis] {
                    local.max[axis] = vertex.pos[axis];
                }
            }
        }
        at = range.end;
        groups.push(PrimitiveGroup {
            range,
            bounds: bounds.unwrap(),
        });
    }
    assert_eq!(at, geometry.stream.len(), "authoring ranges must cover");
    groups
}

/// Independent, deliberately slow per-material chunking oracle.
fn simple_material_groups(scene: &SceneProgram, limit: u32) -> Vec<PrimitiveGroup> {
    let geometry = scene.indexed.as_ref().unwrap();
    let step = limit.saturating_mul(3);
    let mut ranges = Vec::new();
    for draw in &geometry.draws {
        let mut start = draw.start;
        while start < draw.end {
            let end = start.saturating_add(step).min(draw.end);
            ranges.push(start..end);
            start = end;
        }
    }
    groups_for_ranges(scene, ranges)
}

fn install_groups(scene: &mut SceneProgram, groups: Vec<PrimitiveGroup>) {
    scene.indexed.as_mut().unwrap().groups = groups;
    scene.validate_group_containment().unwrap();
}

#[test]
fn material_chunking_matches_the_independent_oracle_and_preserves_order() {
    let mut scene = pack_for_groups(market::program(false));
    let expected = stream_bits(&scene);
    for limit in [1, 7, 64, 1024, u32::MAX] {
        scene
            .partition_indexed_draws(std::num::NonZeroU32::new(limit).unwrap())
            .unwrap();
        let oracle = simple_material_groups(&scene, limit);
        assert_eq!(scene.indexed.as_ref().unwrap().groups, oracle);
        independent_group_walk(&scene, limit);
        assert_eq!(stream_bits(&scene), expected);
    }
}

/// Infer the ten tower-wing ranges from the actual flat authoring walk. The
/// renderer retains no wing metadata, so every signature and envelope is
/// checked here rather than presenting these ranges as engine-supplied facts.
fn tower_authoring_ranges(flat: &SceneProgram, packed: &SceneProgram) -> Vec<Range<u32>> {
    assert_eq!(
        stream_bits(packed),
        flat.mesh.vertices.iter().map(bits).collect::<Vec<_>>()
    );
    let street_index = market::program(true).mesh.draws.len();
    assert_eq!(street_index + 4, flat.mesh.draws.len());
    let street = flat.mesh.draws[street_index].clone();
    let mut cursor = street.start;
    let mut first = None;
    let mut wings = Vec::with_capacity(10);
    for (x, side) in [(40.0, -1.0), (-9.0, 1.0)] {
        for wing in 0..5usize {
            let z = wing as f32 * 7.0 - 7.0;
            let plane = x + (wing % 2) as f32 * side * 1.3;
            let p0 = [plane, 0.0, z - 3.5];
            let p1 = [plane, 0.0, z + 3.5];
            let p2 = [plane, 34.0, z + 3.5];
            let p3 = [plane, 34.0, z - 3.5];
            let expected = if side < 0.0 {
                [p0, p1, p2]
            } else {
                [p0, p3, p2]
            };
            if first.is_none() {
                cursor = (street.start..street.end - 2)
                    .find(|&start| {
                        (0..3).all(|offset| {
                            flat.mesh.vertices[start as usize + offset].pos == expected[offset]
                        })
                    })
                    .expect("first tower-wing signature");
                first = Some(cursor);
            } else {
                for offset in 0..3 {
                    assert_eq!(
                        flat.mesh.vertices[cursor as usize + offset].pos,
                        expected[offset],
                        "tower-wing boundary signature"
                    );
                }
            }
            let start = cursor;
            let end = start + 486 * 3;
            assert!(end <= street.end, "tower-wing triangle count changed");
            for vertex in &flat.mesh.vertices[start as usize..end as usize] {
                let depth = (vertex.pos[0] - plane) * side;
                assert!((-0.0001..=0.1101).contains(&depth));
                assert!((z - 3.5001..=z + 3.5001).contains(&vertex.pos[2]));
                assert!((-0.0001..=34.0001).contains(&vertex.pos[1]));
            }
            wings.push(start..end);
            cursor = end;
        }
    }
    let mut ranges = Vec::new();
    for (index, draw) in flat.mesh.draws.iter().enumerate() {
        if index == street_index {
            ranges.push(street.start..first.unwrap());
            ranges.extend(wings.iter().cloned());
            ranges.push(cursor..street.end);
        } else {
            ranges.push(draw.clone());
        }
    }
    println!(
        "GEOMETRY_TOWER_WINGS count=10 triangles_per_wing=486 basis=independent-flat-walk-inferred"
    );
    ranges
}

#[test]
fn authoring_boundaries_cover_shop_lots_tower_wings_car_and_counter() {
    let mut district = pack_for_groups(market::district(2));
    let ranges = district.indexed.as_ref().unwrap().draws.clone();
    let groups = groups_for_ranges(&district, ranges);
    println!(
        "GEOMETRY_AUTHORING scene=district-shop-lots groups={} basis=real-draw-ranges",
        groups.len()
    );
    install_groups(&mut district, groups);
    independent_group_walk(&district, u32::MAX);

    let flat = marquee_flat();
    let mut packed = marquee_indexed();
    let ranges = tower_authoring_ranges(&flat, &packed);
    let street_index = market::program(true).mesh.draws.len();
    assert!(
        ranges.contains(&flat.mesh.draws[street_index + 1]),
        "car boundary"
    );
    assert!(
        ranges.contains(&flat.mesh.draws[street_index + 2]),
        "counter-batch boundary"
    );
    let groups = groups_for_ranges(&packed, ranges);
    println!(
        "GEOMETRY_AUTHORING scene=marquee-tower-car-counter groups={} basis=mixed-real-and-inferred",
        groups.len()
    );
    install_groups(&mut packed, groups);
    independent_group_walk(&packed, u32::MAX);

    let mut loaded = engine_slice::app::gltf::import(rain::counter::MODEL).unwrap();
    let ranges = loaded.indexed.as_ref().unwrap().draws.clone();
    let groups = groups_for_ranges(&loaded, ranges);
    println!(
        "GEOMETRY_AUTHORING scene=loaded-counter groups={} basis=real-import-draw",
        groups.len()
    );
    install_groups(&mut loaded, groups);
    independent_group_walk(&loaded, u32::MAX);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct SweepRecord {
    potential_group_tests: u64,
    potential_positions: u64,
    planned_ranges: u64,
    planned_positions: u64,
    recorder_shaped_draws: u64,
    recorder_shaped_positions: u64,
    camera_draws: u64,
    light_draws: u64,
    mirror_spans: u64,
    reflection_draws: u64,
}

/// Scalar-only sweep path. Unlike `TracePlanner`, this does not retain
/// diagnostic range vectors or duplicate the plane walk for an oracle.
struct SweepPlanner<'a> {
    scene: &'a SceneProgram,
    cases: &'a [TraceCase],
    scratch: CullScratch,
}

impl<'a> SweepPlanner<'a> {
    fn new(scene: &'a SceneProgram, cases: &'a [TraceCase]) -> Self {
        Self {
            scene,
            cases,
            scratch: CullScratch::default(),
        }
    }

    fn run(&mut self) -> SweepRecord {
        let Self {
            scene,
            cases,
            scratch,
        } = self;
        let geometry = scene.indexed.as_ref().unwrap();
        let ground = scene.ground.as_ref();
        let mut total = SweepRecord::default();
        for case in cases.iter() {
            let passes = 1 + usize::from(case.shadows) + usize::from(case.wet);
            total.potential_group_tests += geometry.groups.len() as u64 * passes as u64;
            total.potential_positions += u64::from(geometry.stream.len()) * passes as u64;
            let camera = FrustumPlanes::from_view_proj(&case.camera.view_proj);
            let plan = plan_visible_ranges(
                &mut scratch.camera,
                &geometry.groups,
                &geometry.draws,
                &camera,
            );
            let positions = vertex_invocation_count(plan.merged);
            total.camera_draws += plan.lit.len() as u64;
            total.planned_ranges += plan.lit.len() as u64;
            total.planned_positions += positions;
            total.recorder_shaped_draws += plan.lit.len() as u64;
            total.recorder_shaped_positions += positions;
            if case.shadows {
                let frustum = FrustumPlanes::from_view_proj(
                    &try_cascade_for(
                        trace_light().dir_toward_light,
                        scene.bounds.min,
                        scene.bounds.max,
                    )
                    .unwrap()
                    .matrix,
                );
                let plan = plan_visible_ranges(
                    &mut scratch.light,
                    &geometry.groups,
                    &geometry.draws,
                    &frustum,
                );
                let positions = vertex_invocation_count(plan.merged);
                total.light_draws += plan.merged.len() as u64;
                total.planned_ranges += plan.merged.len() as u64;
                total.planned_positions += positions;
                total.recorder_shaped_draws += plan.merged.len() as u64;
                total.recorder_shaped_positions += positions;
            }
            if case.wet {
                let ground = ground.expect("wet trace requires ground roles");
                let frustum = FrustumPlanes::from_view_proj(&mirrored_view_projection(
                    &case.camera.view_proj,
                    ground.receiver_plane_y,
                ));
                let plan = plan_visible_ranges(
                    &mut scratch.mirror,
                    &geometry.groups,
                    &geometry.draws,
                    &frustum,
                );
                total.mirror_spans += plan.merged.len() as u64;
                total.planned_ranges += plan.merged.len() as u64;
                total.planned_positions += vertex_invocation_count(plan.merged);
                for role in &ground.reflected {
                    for span in plan.merged {
                        if let Some(range) = clip_range(&role.range, span) {
                            total.reflection_draws += 1;
                            total.recorder_shaped_draws += 1;
                            total.recorder_shaped_positions += u64::from(range.end - range.start);
                        }
                    }
                }
                total.recorder_shaped_draws += 1;
                total.recorder_shaped_positions +=
                    u64::from(ground.receiver.range.end - ground.receiver.range.start);
            }
        }
        total
    }
}

fn sweep_cases(scene: &SceneProgram) -> Vec<TraceCase> {
    let mut cases: Vec<_> = trace_cases(scene)
        .into_iter()
        .filter(|case| {
            matches!(
                case.name,
                "arrival"
                    | "door-16"
                    | "look-away"
                    | "aspect-square"
                    | "mirror-only-wet"
                    | "edge-tangent"
            )
        })
        .collect();
    if scene.ground.is_none() {
        for case in &mut cases {
            case.wet = false;
        }
    }
    cases
}

fn print_sweep(label: &str, groups: usize, record: SweepRecord) {
    println!(
        "GEOMETRY_SWEEP strategy={label} groups={groups} potential_group_tests={} potential_positions={} planned_ranges={} planned_positions={} recorder_shaped_draws={} recorder_shaped_positions={} camera_draws={} light_draws={} mirror_spans={} reflection_draws={} actual_recorded=integration-request",
        record.potential_group_tests,
        record.potential_positions,
        record.planned_ranges,
        record.planned_positions,
        record.recorder_shaped_draws,
        record.recorder_shaped_positions,
        record.camera_draws,
        record.light_draws,
        record.mirror_spans,
        record.reflection_draws,
    );
}

fn measure_sweep(planner: &mut SweepPlanner<'_>, label: &str) {
    let expected = planner.run();
    let (events, bytes, _) = crate::test_allocations::measure(4, || {
        assert_eq!(planner.run(), expected);
    });
    assert_eq!((events, bytes), (0, 0), "warm sweep scratch allocates");
    let mut samples = Vec::with_capacity(100);
    for trial in 0..105 {
        let start = std::time::Instant::now();
        let record = std::hint::black_box(planner.run());
        let elapsed = start.elapsed().as_nanos();
        assert_eq!(record, expected);
        if trial >= 5 {
            samples.push(elapsed);
            println!(
                "GEOMETRY_SWEEP_TIME strategy={label} trial={} ns={elapsed}",
                trial - 5
            );
        }
    }
    samples.sort_unstable();
    println!(
        "GEOMETRY_SWEEP_TIME_SUMMARY strategy={label} samples={} p50_ns={} p99_ns={}",
        samples.len(),
        samples[49],
        samples[98],
    );
}

fn run_sweep_strategy(
    label: &str,
    scene: &SceneProgram,
    cases: &[TraceCase],
    expected: &[[u32; 8]],
) {
    assert_eq!(stream_bits(scene), expected);
    scene.validate_group_containment().unwrap();
    let groups = scene.indexed.as_ref().unwrap().groups.len();
    let mut planner = SweepPlanner::new(scene, cases);
    let record = planner.run();
    print_sweep(label, groups, record);
    measure_sweep(&mut planner, label);
}

#[test]
#[ignore = "release group-size/authoring sweep; run alone with --nocapture"]
fn measure_group_scaling() {
    let mut reference = marquee_indexed();
    reference
        .partition_indexed_draws(std::num::NonZeroU32::new(64).unwrap())
        .unwrap();
    let cases = sweep_cases(&reference);
    let expected = stream_bits(&reference);
    for limit in [1, 4, 16, 64, 256, 1024, 4096, u32::MAX] {
        let mut scene = reference.clone();
        scene
            .partition_indexed_draws(std::num::NonZeroU32::new(limit).unwrap())
            .unwrap();
        assert_eq!(
            scene.indexed.as_ref().unwrap().groups,
            simple_material_groups(&scene, limit)
        );
        run_sweep_strategy(&format!("marquee-fixed-{limit}"), &scene, &cases, &expected);
    }
    let flat = marquee_flat();
    let mut authoring = marquee_indexed();
    let ranges = tower_authoring_ranges(&flat, &authoring);
    let groups = groups_for_ranges(&authoring, ranges);
    install_groups(&mut authoring, groups);
    run_sweep_strategy("marquee-authoring", &authoring, &cases, &expected);

    let mut district_reference = pack_for_groups(market::district(2));
    district_reference
        .partition_indexed_draws(std::num::NonZeroU32::new(64).unwrap())
        .unwrap();
    let district_cases = sweep_cases(&district_reference);
    let district_expected = stream_bits(&district_reference);
    for limit in [64, 1024] {
        let mut scene = district_reference.clone();
        scene
            .partition_indexed_draws(std::num::NonZeroU32::new(limit).unwrap())
            .unwrap();
        assert_eq!(
            scene.indexed.as_ref().unwrap().groups,
            simple_material_groups(&scene, limit)
        );
        run_sweep_strategy(
            &format!("district-fixed-{limit}"),
            &scene,
            &district_cases,
            &district_expected,
        );
    }
    let mut district_authoring = district_reference.clone();
    let ranges = district_authoring.indexed.as_ref().unwrap().draws.clone();
    let groups = groups_for_ranges(&district_authoring, ranges);
    install_groups(&mut district_authoring, groups);
    run_sweep_strategy(
        "district-authoring-shop-lots",
        &district_authoring,
        &district_cases,
        &district_expected,
    );

    let mut loaded_reference = engine_slice::app::gltf::import(rain::counter::MODEL).unwrap();
    loaded_reference
        .partition_indexed_draws(std::num::NonZeroU32::new(64).unwrap())
        .unwrap();
    let loaded_cases = sweep_cases(&loaded_reference);
    let loaded_expected = stream_bits(&loaded_reference);
    for limit in [64, 512, u32::MAX] {
        let mut scene = loaded_reference.clone();
        scene
            .partition_indexed_draws(std::num::NonZeroU32::new(limit).unwrap())
            .unwrap();
        assert_eq!(
            scene.indexed.as_ref().unwrap().groups,
            simple_material_groups(&scene, limit)
        );
        run_sweep_strategy(
            &format!("counter-fixed-{limit}"),
            &scene,
            &loaded_cases,
            &loaded_expected,
        );
    }
    let mut loaded_authoring = loaded_reference.clone();
    let ranges = loaded_authoring.indexed.as_ref().unwrap().draws.clone();
    let groups = groups_for_ranges(&loaded_authoring, ranges);
    install_groups(&mut loaded_authoring, groups);
    run_sweep_strategy(
        "counter-authoring",
        &loaded_authoring,
        &loaded_cases,
        &loaded_expected,
    );
}

#[test]
#[ignore = "smallest desktop rerun: release group sweep followed by exact RGB trace"]
fn geometry_desktop_rerun() {
    measure_group_scaling();
    geometry_camera_trace_rgb_exact();
}
