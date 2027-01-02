//! The checking and timing paths are separate to keep readback out of timings.
#[cfg(feature = "sqlite")]
pub mod window;
#[cfg(feature = "sqlite")]
use super::project;
use super::{ENTRY, SIZE, View, camera, draw, paint::SHOPS};
use engine_renderer::{
    CapturedFrame, Renderer,
    glyph_atlas::{ATLAS_WIDTH, GlyphAtlas},
};
#[cfg(feature = "sqlite")]
use engine_renderer::{
    SceneBounds,
    scene_culling::{FrustumPlanes, PlanBuffers, aabb_intersects_frustum, plan_visible_ranges},
};

#[cfg(feature = "sqlite")]
const DISTRICT_WET: bool = true;
#[cfg(feature = "sqlite")]
const DISTRICT_POST: bool = false;
use engine_shell::ShellApp;
#[cfg(feature = "sqlite")]
use engine_slice::app::ProjectService;
use engine_slice::math::percentile;
use std::{io::Write, path::Path, time::Instant};

pub(super) fn save(dir: &Path, name: &str, pixels: &CapturedFrame) {
    let mut file = std::io::BufWriter::new(
        std::fs::File::create_new(dir.join(format!("{name}.ppm"))).unwrap(),
    );
    writeln!(file, "P6\n{} {}\n255", pixels.width, pixels.height).unwrap();
    for y in 0..pixels.height {
        for x in 0..pixels.width {
            file.write_all(&pixels.pixel_rgba(x, y)[..3]).unwrap();
        }
    }
    file.flush().unwrap();
}

// Project the centre of each expected font cell independently of the
// sign painter. Verify ink AND negative space through the final tonemap.
fn contrast(frame: &CapturedFrame, view: View, name: &str, font: &GlyphAtlas) -> (u8, u8) {
    let m = camera(SIZE, view).view_proj;
    let mut dimmest = 255;
    let mut brightest = 0;
    for (letter, code) in name.bytes().enumerate() {
        for row in 0..8 {
            for col in 0..8 {
                let u = (91 + 6 * (letter as u32 * 8 + col)) as f32 / 512.;
                let v = (30 + 6 * row) as f32 / 96.;
                let x = view.x + (u - 0.5) * 7.1;
                let y = 4.33 - 1.32 * v;
                let clip = |i: usize| x * m[0][i] + y * m[1][i] + 0.28 * m[2][i] + m[3][i];
                let px = ((1. + clip(0) / clip(3)) * frame.width as f32 * 0.5) as u32;
                let py = ((1. - clip(1) / clip(3)) * frame.height as f32 * 0.5) as u32;
                let [r, g, b, _] = frame.pixel_rgba(px, py);
                let light = r.min(g).min(b);
                let atlas_x = u32::from(code % 16) * 8 + col;
                let atlas_y = u32::from(code / 16) * 8 + row;
                if font.atlas_bitmap()[(atlas_y * ATLAS_WIDTH + atlas_x) as usize] != 0 {
                    dimmest = dimmest.min(light);
                } else {
                    brightest = brightest.max(light);
                }
            }
        }
    }
    (dimmest, brightest)
}

pub(super) fn lettering(frame: &CapturedFrame, view: View, name: &str, font: &GlyphAtlas) {
    let (dimmest, brightest) = contrast(frame, view, name, font);
    println!(
        "{name} cells={} min_ink={dimmest} max_gap={brightest}",
        name.len() * 64
    );
    assert!(
        dimmest >= 180 && brightest < 120,
        "lost sign contrast on {name}"
    );
    // An alternate word of the same length must fail on these exact pixels.
    let mut wrong = name.as_bytes().to_vec();
    wrong.reverse();
    let (ink, gap) = contrast(frame, view, std::str::from_utf8(&wrong).unwrap(), font);
    assert!(
        ink < 180 || gap >= 120,
        "the mirrored word passed as {name}"
    );
}

/// The independent atlas oracle for a deliberately invalid sign. A blank,
/// blurred, reversed, or wrong word must not satisfy the expected label's
/// ink-and-negative-space contract on the final presented pixels.
#[cfg(feature = "sqlite")]
pub(super) fn lettering_rejected(frame: &CapturedFrame, view: View, name: &str, font: &GlyphAtlas) {
    let (ink, gap) = contrast(frame, view, name, font);
    println!(
        "rejected {name} cells={} min_ink={ink} max_gap={gap}",
        name.len() * 64
    );
    assert!(
        ink < 180 || gap >= 120,
        "invalid sign unexpectedly passed as {name}"
    );
}

pub fn check(app: &mut ShellApp, renderer: &mut Renderer, dir: &Path) {
    std::fs::create_dir(dir).expect("provide a new capture directory");
    let mut capture = |view, wet| {
        let _ = app.frame();
        renderer.request_frame_capture().unwrap();
        assert!(draw(renderer, SIZE, view, wet).presented);
        let pixels = renderer.take_frame_capture().unwrap().unwrap();
        assert_eq!((pixels.width, pixels.height), SIZE);
        pixels
    };
    let entry = capture(ENTRY, true);
    save(dir, "entry", &entry);
    let dry = capture(ENTRY, false);
    save(dir, "dry", &dry);
    let ground_offset = entry.bytes.len() * 3 / 4;
    // Merely darkening the road passes a difference test even if an
    // opaque surface blocks the reflected camera. Require returned light.
    let brightened = entry.bytes[ground_offset..]
        .as_chunks::<4>()
        .0
        .iter()
        .zip(dry.bytes[ground_offset..].as_chunks::<4>().0)
        .filter(|(a, b)| (0..3).any(|i| a[i].saturating_sub(b[i]) > 30))
        .count();
    println!("lower quarter pixels brightened by reflections: {brightened}");
    assert!(
        brightened > 20_000,
        "shop lights are missing from the wet ground"
    );
    let font = GlyphAtlas::new();
    for (lot, (name, _, _)) in SHOPS.iter().enumerate() {
        let view = View {
            x: 8. * lot as f32,
            z: 6.,
            yaw: 0.,
            pitch: 0.1,
        };
        let pixels = capture(view, true);
        save(dir, &format!("shop-{lot}"), &pixels);
        lettering(&pixels, view, name, &font);
    }
    let end = capture(
        View {
            x: 34.,
            z: 4.6,
            yaw: 1.13,
            pitch: 0.085,
        },
        true,
    );
    save(dir, "return", &end);
    assert!(
        capture(ENTRY, true).bytes == entry.bytes,
        "entry must reproduce after toggling"
    );
    println!("validation complete, wet return identical");
}

// Two triangles, one mipmapped texture. No visibility groups, reflection,
// sky, shadow or post-processing. Keep SDL on the main thread on macOS.
pub(super) fn filtered_panel(app: &mut ShellApp) {
    // The taper makes the two triangles sample with different UV gradients.
    let mut panel = crate::market::program(false);
    panel.ground = None;
    panel.materials.truncate(1);
    panel.textures.truncate(1);
    panel.mesh.draws.truncate(1);
    panel.mesh.vertices.truncate(6);
    let uv = [[0., 1.], [1., 1.], [1., 0.], [0., 1.], [1., 0.], [0., 0.]];
    for (v, [u, t]) in panel.mesh.vertices.iter_mut().zip(uv) {
        v.pos = [(u - 0.5) * (0.5 + t), 2.0 - t * 0.7, 0.];
        v.uv = [u, t];
        v.normal = [0., 0., 1.];
    }
    let mut capture = |panel| {
        let mut renderer = crate::open_renderer(
            app,
            crate::ValidationPreference::On,
            panel,
            crate::Look::Original.filters(),
        )
        .unwrap();
        let _ = app.frame();
        let view = View {
            x: 0.12,
            z: 2.91,
            yaw: 0.01,
            pitch: -0.065,
        };
        renderer.request_frame_capture().unwrap();
        assert!(crate::draw_with_post(&mut renderer, SIZE, view, false, false).presented);
        let frame = renderer.take_frame_capture().unwrap().unwrap();
        assert_eq!((frame.width, frame.height), SIZE);
        assert!(renderer.stats().validation_active);
        assert_eq!(renderer.stats().validation_errors, 0);
        frame.bytes
    };
    let flat = capture(panel.clone());
    assert!(panel.pack_quad_runs().unwrap());
    let (pixels, rest) = flat.as_chunks::<4>();
    assert!(rest.is_empty());
    assert!(pixels.iter().any(|p| p != &pixels[0]), "empty reference");
    let indexed = capture(panel);
    let changes = flat.iter().zip(&indexed).filter(|(x, y)| x != y).count();
    assert_eq!(flat.len(), indexed.len());
    assert_eq!(changes, 0, "filtered panel changed after packing");
}

pub fn rain_check(app: &mut ShellApp, renderer: &mut Renderer, dir: &Path, look: crate::Look) {
    use crate::rain::{ARCADE, ARRIVAL, CROSSING};
    std::fs::create_dir(dir).expect("provide a new capture directory");
    assert!(renderer.stats().validation_active);
    let mut capture = |pose, wet| {
        let _ = app.frame();
        renderer.request_frame_capture().unwrap();
        assert!(draw(renderer, SIZE, pose, wet).presented);
        let pixels = renderer.take_frame_capture().unwrap().unwrap();
        assert_eq!((pixels.width, pixels.height), SIZE);
        pixels
    };
    let arrival = capture(ARRIVAL, true);
    save(dir, "arrival", &arrival);
    let dry = capture(ARRIVAL, false);
    save(dir, "dry", &dry);
    let floor = arrival.bytes.len() * 3 / 4;
    let reflected = arrival.bytes[floor..]
        .as_chunks::<4>()
        .0
        .iter()
        .zip(dry.bytes[floor..].as_chunks::<4>().0)
        .filter(|(a, b)| (0..3).any(|i| a[i].saturating_sub(b[i]) > 30))
        .count();
    assert!(reflected > 8_000, "lost road reflections: {reflected}");
    println!("reflected pavement pixels={reflected}");
    let kiosk = View {
        x: 16.,
        z: 6.,
        yaw: 0.,
        pitch: 0.1,
    };
    save(dir, "kiosk", &capture(kiosk, true));
    // Look up from just inside the first brim. A missing lining exposes
    // the sky and the shop above it instead of the red fabric.
    let lining = capture(
        View {
            x: 2.525,
            z: 2.56,
            yaw: 0.,
            pitch: 1.06,
        },
        true,
    );
    let fabric = (0..lining.height)
        .step_by(8)
        .flat_map(|y| (0..lining.width).step_by(8).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let [r, g, b, _] = lining.pixel_rgba(x, y);
            r > 60 && r > g.saturating_add(40) && r > b.saturating_add(40)
        })
        .count();
    assert!(fabric > 10_800, "umbrella lost its lining ({fabric}/14400)");
    save(dir, "lining", &lining);
    // Aim down at the road below each lens. With the mirror disabled the
    // blue channel must still rise above the near unlit lane.
    for x in [4.35, 19.65, 28.4] {
        let frame = capture(
            View {
                x,
                z: 9.,
                yaw: 0.,
                pitch: -0.33,
            },
            false,
        );
        let blue = |y| {
            (600..680)
                .map(|i| u32::from(frame.pixel_rgba(i, y)[2]))
                .sum::<u32>()
                / 80
        };
        let (lit, edge) = (blue(360), blue(660));
        println!("lamp x={x} blue={lit} edge={edge}");
        assert!(lit > edge + 30, "missing dry pavement light at x={x}");
    }
    for (name, pose) in [
        ("crossing", CROSSING),
        (
            "lamps",
            View {
                x: 21.5,
                z: 10.8,
                yaw: -0.32,
                pitch: 0.015,
            },
        ),
        (
            "return",
            View {
                x: 14.,
                z: 2.8,
                yaw: std::f32::consts::PI,
                pitch: 0.08,
            },
        ),
        ("arcade", ARCADE),
        ("entry", ENTRY),
        ("miso", crate::rain::counter::MISO),
        ("hachi", crate::rain::counter::HACHI),
        ("commute", crate::rain::COMMUTE),
    ] {
        save(dir, name, &capture(pose, true));
    }
    if look.orbit().is_some() {
        save(dir, "vinyl", &capture(crate::record_booth::VINYL, true));
        save(dir, "crates", &capture(crate::record_booth::CRATES, true));
    }
    if look.marquee() {
        save(
            dir,
            "premiere",
            &capture(crate::rain::cinema::PREMIERE, true),
        );
        save(dir, "matinee", &capture(crate::rain::cinema::MATINEE, true));
    }
    assert!(
        capture(ARRIVAL, true).bytes == arrival.bytes,
        "wet return changed"
    );
    println!("RAIN_CHECK wet return identical");
}

pub fn bench(app: &mut ShellApp, renderer: &mut Renderer, size: (u32, u32)) {
    // Verify the real swapchain image once outside the timing loop.
    renderer.request_frame_capture().unwrap();
    assert!(draw(renderer, size, ENTRY, true).presented);
    let frame = renderer.take_frame_capture().unwrap().unwrap();
    assert_eq!(
        (frame.width, frame.height),
        size,
        "benchmark drawable was resized"
    );
    drop(frame);
    println!("drawable={}x{}", size.0, size.1);
    let mut input = engine_shell::InputSnapshot::default();
    for wet in [false, true] {
        let mut cpu = Vec::with_capacity(480);
        let mut gpu = Vec::with_capacity(480);
        let mut intervals = Vec::with_capacity(480);
        let mut previous = Instant::now();
        for i in 0..528_i32 {
            let view = View {
                x: 0.15 * (240 - (i - 288).abs()).max(0) as f32 - 2.,
                yaw: -0.47,
                ..ENTRY
            };
            app.frame_into(&mut input);
            if input.quit_requested {
                eprintln!("benchmark cancelled before completion");
                std::process::exit(2);
            }
            assert_eq!(
                app.window_size(),
                size,
                "benchmark requires a fixed drawable"
            );
            let start = Instant::now();
            let result = draw(renderer, size, view, wet);
            let returned = Instant::now();
            let submit_ms = (returned - start).as_secs_f64() * 1000.;
            assert!(result.presented);
            if i >= 48 {
                cpu.push(submit_ms);
                gpu.extend(result.gpu_render_ms);
                intervals.push((returned - previous).as_secs_f64() * 1000.);
            }
            previous = returned;
        }
        // Queries retire asynchronously. Keep their sequence separate
        // from CPU submission order, and write only after measurement.
        if let Some(path) = std::env::var_os("NIGHT_MARKET_SAMPLES") {
            let name = if wet { "wet.csv" } else { "dry.csv" };
            let mut file = std::io::BufWriter::new(
                std::fs::File::create_new(Path::new(&path).join(name)).unwrap(),
            );
            writeln!(file, "counter,sample,ms").unwrap();
            for (label, data) in [("submit", &cpu), ("gpu", &gpu), ("interval", &intervals)] {
                for (index, value) in data.iter().enumerate() {
                    writeln!(file, "{label},{index},{value}").unwrap();
                }
            }
            file.flush().unwrap();
        }
        for (label, data) in [("submit", &cpu), ("gpu", &gpu), ("interval", &intervals)] {
            if data.is_empty() {
                println!("{label} unsupported");
                continue;
            }
            println!(
                "wet={wet} {label} samples={} p50_ms={:.4} p99_ms={:.4}",
                data.len(),
                percentile(data, 0.5),
                percentile(data, 0.99)
            );
        }
    }
}

#[cfg(feature = "sqlite")]
fn district_view(row: usize, lot: usize) -> View {
    View {
        x: 8. * lot as f32,
        z: row as f32 * 16. + 6.,
        yaw: 0.,
        pitch: 0.1,
    }
}

#[cfg(feature = "sqlite")]
fn capture_district(
    app: &mut ShellApp,
    renderer: &mut Renderer,
    view: View,
) -> Result<CapturedFrame, Box<dyn std::error::Error>> {
    let _ = app.frame();
    renderer.request_frame_capture()?;
    if !super::draw_with_post(renderer, SIZE, view, DISTRICT_WET, DISTRICT_POST).presented {
        return Err("district frame did not present".into());
    }
    let pixels = renderer
        .take_frame_capture()?
        .ok_or("missing district capture")?;
    assert_eq!((pixels.width, pixels.height), SIZE);
    Ok(pixels)
}

#[cfg(feature = "sqlite")]
fn peak_rss_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status.lines().find_map(|line| {
        line.strip_prefix("VmHWM:")?
            .trim()
            .trim_end_matches("kB")
            .trim()
            .parse()
            .ok()
    })
}

#[cfg(feature = "sqlite")]
fn json_peak(peak: Option<u64>) -> String {
    peak.map_or_else(|| "null".to_owned(), |value| value.to_string())
}

/// The evidence rig needs the submission layout after upload. Keep
/// one AABB per draw, never a second mesh, index stream or texture set.
#[cfg(feature = "sqlite")]
pub struct DistrictPlan {
    draws: Vec<std::ops::Range<u32>>,
    groups: Vec<engine_renderer::PrimitiveGroup>,
    ground: Option<engine_renderer::GroundPlan>,
    culled: bool,
    elements: usize,
}

#[cfg(feature = "sqlite")]
impl DistrictPlan {
    pub fn new(scene: &engine_renderer::SceneProgram) -> Self {
        let (draws, groups, elements) = if let Some(indexed) = &scene.indexed {
            assert_eq!(indexed.groups.len(), indexed.draws.len());
            assert!(
                indexed
                    .groups
                    .iter()
                    .zip(&indexed.draws)
                    .all(|(g, d)| g.range == *d)
            );
            (
                indexed.draws.clone(),
                indexed.groups.clone(),
                indexed.stream.len() as usize,
            )
        } else {
            let draws = &scene.mesh.draws;
            let groups = draws
                .iter()
                .map(|range| {
                    let vertices = &scene.mesh.vertices[range.start as usize..range.end as usize];
                    let mut bounds = SceneBounds {
                        min: vertices[0].pos,
                        max: vertices[0].pos,
                    };
                    for vertex in &vertices[1..] {
                        for axis in 0..3 {
                            bounds.min[axis] = bounds.min[axis].min(vertex.pos[axis]);
                            bounds.max[axis] = bounds.max[axis].max(vertex.pos[axis]);
                        }
                    }
                    engine_renderer::PrimitiveGroup {
                        range: range.clone(),
                        bounds,
                    }
                })
                .collect();
            (draws.clone(), groups, scene.mesh.vertices.len())
        };
        Self {
            draws,
            groups,
            ground: scene.ground.clone(),
            culled: scene.indexed.is_some(),
            elements,
        }
    }
}

#[cfg(feature = "sqlite")]
fn district_range_visible(scene: &DistrictPlan, frustum: &FrustumPlanes, index: usize) -> bool {
    index == 0 || aabb_intersects_frustum(&scene.groups[index].bounds, frustum)
}

#[cfg(feature = "sqlite")]
fn district_visible(scene: &DistrictPlan, view: View) -> (usize, usize) {
    let frustum = FrustumPlanes::from_view_proj(&camera(SIZE, view).view_proj);
    let mut visible_draws = 0;
    let mut visible_triangles = 0;
    for (index, range) in scene.draws.iter().enumerate() {
        if district_range_visible(scene, &frustum, index) {
            visible_draws += 1;
            visible_triangles += (range.end - range.start) as usize / 3;
        }
    }
    (visible_draws, visible_triangles)
}

#[cfg(feature = "sqlite")]
fn district_mirror_frustum(scene: &DistrictPlan, view: View) -> Option<FrustumPlanes> {
    let ground = scene.ground.as_ref()?;
    let mirrored = engine_renderer::planar::mirrored_view_projection(
        &camera(SIZE, view).view_proj,
        ground.receiver_plane_y,
    );
    Some(FrustumPlanes::from_view_proj(&mirrored))
}

#[cfg(feature = "sqlite")]
fn district_reflected_visible(scene: &DistrictPlan, view: View) -> (usize, usize) {
    let Some(frustum) = district_mirror_frustum(scene, view) else {
        return (0, 0);
    };
    let mut visible_draws = 0;
    let mut visible_triangles = 0;
    if let Some(ground) = &scene.ground {
        for role in &ground.reflected {
            if district_range_visible(scene, &frustum, role.primitive as usize) {
                visible_draws += 1;
                visible_triangles += (role.range.end - role.range.start) as usize / 3;
            }
        }
    }
    (visible_draws, visible_triangles)
}

/// CPU visibility-planner totals, not command-recording or queue-submission counts.
#[cfg(feature = "sqlite")]
fn district_planned_counts(
    scene: &DistrictPlan,
    view: View,
    wet: bool,
) -> (usize, usize, usize, usize) {
    let camera = camera(SIZE, view);
    let true_frustum = FrustumPlanes::from_view_proj(&camera.view_proj);
    let groups = if scene.culled {
        scene.groups.as_slice()
    } else {
        &[]
    };
    let table = scene.draws.as_slice();
    let mut camera_buffers = PlanBuffers::default();
    let camera_plan = plan_visible_ranges(&mut camera_buffers, groups, table, &true_frustum);
    let mut planned_camera_draws = camera_plan.lit.len();
    let mut planned_camera_vertices = camera_plan
        .lit
        .iter()
        .map(|(_, range)| (range.end - range.start) as usize)
        .sum::<usize>();
    let mut planned_mirror_draws = 0;
    let mut planned_mirror_vertices = 0;
    if wet && let Some(ground) = &scene.ground {
        // The receiver is deliberately never culled; the reflection pass
        // uses the mirrored camera's independent surviving-span plan.
        planned_camera_draws += 1;
        planned_camera_vertices +=
            (ground.receiver.range.end - ground.receiver.range.start) as usize;
        if let Some(mirror_frustum) = district_mirror_frustum(scene, view) {
            let mut mirror_buffers = PlanBuffers::default();
            let mirror_plan =
                plan_visible_ranges(&mut mirror_buffers, groups, table, &mirror_frustum);
            for role in &ground.reflected {
                let first = mirror_plan
                    .merged
                    .partition_point(|r| r.end <= role.range.start);
                for span in &mirror_plan.merged[first..] {
                    if span.start >= role.range.end {
                        break;
                    }
                    let start = role.range.start.max(span.start);
                    let end = role.range.end.min(span.end);
                    if end > start {
                        planned_mirror_draws += 1;
                        planned_mirror_vertices += (end - start) as usize;
                    }
                }
            }
        }
    }
    (
        planned_camera_draws,
        planned_camera_vertices,
        planned_mirror_draws,
        planned_mirror_vertices,
    )
}

#[cfg(feature = "sqlite")]
fn district_sign_draw(row: usize, lot: usize) -> usize {
    // The ground is draw zero, followed by row-major sign quads.
    1 + row * SHOPS.len() + lot
}

/// A close frontal pose for the neighbour, with the edited sign outside the
/// frustum. Check both range conditions here so a future geometry or camera
/// change cannot silently turn the neighbour capture into a vacuous control.
#[cfg(feature = "sqlite")]
fn district_isolated_neighbour_view(
    scene: &DistrictPlan,
    edit_row: usize,
    edit_lot: usize,
    neighbour_lot: usize,
) -> View {
    let view = View {
        x: 8. * neighbour_lot as f32,
        z: edit_row as f32 * 16. + 4.,
        yaw: 0.,
        pitch: 0.24,
    };
    let frustum = FrustumPlanes::from_view_proj(&camera(SIZE, view).view_proj);
    let target = district_sign_draw(edit_row, edit_lot);
    let neighbour = district_sign_draw(edit_row, neighbour_lot);
    assert!(
        district_range_visible(scene, &frustum, neighbour),
        "the neighbouring sign is not visible in its isolation pose"
    );
    assert!(
        !district_range_visible(scene, &frustum, target),
        "the edited target sign remains visible in the neighbour isolation pose"
    );
    view
}

/// Measure a deterministic district through the real project-backed sign
/// command. Visibility transitions are reported separately from renderer
/// LOD: this renderer exposes no geometry-LOD transition counter.
#[cfg(feature = "sqlite")]
pub fn district(
    app: &mut ShellApp,
    mut renderer: Renderer,
    root: &Path,
    rows: usize,
    objects: &[u64],
    scene: &DistrictPlan,
) -> Result<Renderer, Box<dyn std::error::Error>> {
    let outcome = (|| -> Result<Renderer, Box<dyn std::error::Error>> {
        assert_eq!(objects.len(), rows * SHOPS.len());
        if rows == 1 {
            let reference = super::market::district(1);
            assert_eq!(reference.mesh.draws.len(), 7);
            assert_ne!(reference.mesh.draws, scene.draws);
        }
        // The project-backed district is a separate fixture from the
        // original seven-draw program(), including at one row. The far
        // row is the edit target so the camera really arrives there.
        let edit_row = rows - 1;
        let edit_lot = 2;
        let edit_index = edit_row * SHOPS.len() + edit_lot;
        let target_view = district_view(edit_row, edit_lot);
        let target_frustum = FrustumPlanes::from_view_proj(&camera(SIZE, target_view).view_proj);
        assert!(
            district_range_visible(
                scene,
                &target_frustum,
                district_sign_draw(edit_row, edit_lot)
            ),
            "the far-row target sign is not visible from its arrival pose"
        );
        let neighbour_lot = (edit_lot + 1) % SHOPS.len();
        let neighbour_view =
            district_isolated_neighbour_view(scene, edit_row, edit_lot, neighbour_lot);
        let mut project = ProjectService::open(root)?;
        let target = objects[edit_index];
        let (_, old_sign) = project
            .active_sign(target)
            .ok_or("district target has no active sign")?;
        // Prefer a row-zero donor, but choose from actual reopened
        // assignments rather than assuming a particular identity.
        let donor_index = (0..SHOPS.len())
            .find(|&lot| {
                let candidate = objects[lot];
                project
                    .active_sign(candidate)
                    .is_some_and(|(_, reference)| reference != old_sign)
            })
            .ok_or("no row-zero donor with a distinct sign")?;
        let donor = objects[donor_index];
        let (_, new_sign) = project
            .active_sign(donor)
            .ok_or("district donor has no active sign")?;
        assert_ne!(new_sign, old_sign, "the district edit must change identity");

        let views = [
            ("stationary", ENTRY),
            (
                "travel",
                View {
                    x: ENTRY.x + 4.,
                    ..ENTRY
                },
            ),
            ("backtrack", ENTRY),
            ("teleport", target_view),
        ];
        let mut view_records = String::from("[");
        let mut previous_signature = None;
        let mut visibility_transitions = 0;
        for (index, (name, view)) in views.into_iter().enumerate() {
            let result =
                super::draw_with_post(&mut renderer, SIZE, view, DISTRICT_WET, DISTRICT_POST);
            assert!(result.presented, "district view {name} presents");
            let geometry = result.geometry;
            let allocations = renderer.allocations();
            let (visible_draws, visible_triangles) = district_visible(scene, view);
            let (reflected_potential_draws, reflected_potential_triangles) =
                district_reflected_visible(scene, view);
            let (
                planned_camera_draws,
                planned_camera_vertices,
                planned_mirror_draws,
                planned_mirror_vertices,
            ) = district_planned_counts(scene, view, DISTRICT_WET);
            assert_eq!(
                geometry.recorded_camera_static_draws, planned_camera_draws as u64,
                "{name} camera plan"
            );
            assert_eq!(
                geometry.recorded_mirror_static_draws, planned_mirror_draws as u64,
                "{name} mirror plan"
            );
            if scene.culled {
                assert_eq!(
                    planned_camera_draws,
                    visible_draws + 1,
                    "{name} uncullable wet receiver"
                );
                assert_eq!(
                    planned_mirror_draws, reflected_potential_draws,
                    "{name} reflected bodies"
                );
            }
            if !scene.culled {
                assert_eq!(
                    planned_camera_draws,
                    scene.draws.len() + usize::from(DISTRICT_WET && scene.ground.is_some()),
                    "flat district plan must include every authored range and the wet receiver"
                );
                assert_eq!(
                    planned_camera_vertices,
                    scene.elements
                        + scene.ground.as_ref().map_or(0, |ground| {
                            (ground.receiver.range.end - ground.receiver.range.start) as usize
                        }),
                    "flat district plan must include every authored vertex and the wet receiver"
                );
                assert_eq!(
                    planned_mirror_draws,
                    scene
                        .ground
                        .as_ref()
                        .map_or(0, |ground| ground.reflected.len()),
                    "flat mirrored plan must include every reflected role"
                );
            }
            let signature = (visible_draws, visible_triangles);
            if previous_signature.is_some_and(|previous| previous != signature) {
                visibility_transitions += 1;
            }
            previous_signature = Some(signature);
            if index > 0 {
                view_records.push(',');
            }
            // Keep the established JSON keys for evidence consumers. Their
            // planner values are not actual recorder or queue-submission counts.
            view_records.push_str(&format!(
                "{{\"name\":\"{name}\",\"authored_draws\":{},\"authored_triangles\":{},\"visible_draws\":{},\"visible_triangles\":{},\"dynamic_submitted_draw_calls\":{},\"dynamic_submitted_vertices\":{},\"reflected_authored_draws\":{},\"reflected_potentially_visible_draws\":{},\"reflected_potentially_visible_triangles\":{},\"reflected_submitted_draws\":{},\"reflected_submitted_vertices\":{},\"submission_basis\":\"CPU visibility planner only; not command recording, queue submission, or presentation\",\"recorded_camera_draws\":{},\"recorded_mirror_draws\":{},\"dynamic_uploaded_bytes\":{},\"texture_bytes\":{},\"texture_memory\":{},\"upload_submits\":{},\"peak_rss_kib\":{}}}",
                scene.draws.len(),
                scene.elements / 3,
                visible_draws,
                visible_triangles,
                planned_camera_draws,
                planned_camera_vertices,
                scene.ground.as_ref().map_or(0, |ground| ground.reflected.len()),
                reflected_potential_draws,
                reflected_potential_triangles,
                planned_mirror_draws,
                planned_mirror_vertices,
                geometry.recorded_camera_static_draws, geometry.recorded_mirror_static_draws,geometry.uploaded_bytes,
                allocations.texture_bytes,
                allocations.texture_memory,
                allocations.upload_submits,
                json_peak(peak_rss_kib())
            ));
            println!(
                "GEOMETRY_RECORDER_DISTRICT {{\"name\":\"{name}\",\"potential\":{{\"authored_camera_draws\":{},\"authored_reflected_roles\":{}}},\"planned\":{{\"camera_draws\":{},\"camera_vertices\":{},\"mirror_draws\":{},\"mirror_vertices\":{}}},\"recorded\":{{\"camera_static\":{},\"mirror_static\":{},\"shadow_static\":{},\"post_fullscreen\":{},\"overlay\":{}}},\"presented\":{},\"deferred\":{},\"present_out_of_date\":{},\"basis\":\"command-site recording; queue submission and presentation are separate\"}}",
                scene.draws.len(),
                scene
                    .ground
                    .as_ref()
                    .map_or(0, |ground| ground.reflected.len()),
                planned_camera_draws,
                planned_camera_vertices,
                planned_mirror_draws,
                planned_mirror_vertices,
                geometry.recorded_camera_static_draws,
                geometry.recorded_mirror_static_draws,
                geometry.recorded_shadow_static_draws,
                geometry.recorded_post_draws,
                geometry.recorded_overlay_draws,
                result.presented,
                result.deferred,
                result.present_out_of_date
            );
        }
        view_records.push(']');

        if let Some(dir) = std::env::var_os("DISTRICT_EVIDENCE_DIR") {
            window::reference(app, &mut renderer, rows, Path::new(&dir))?;
        }
        assert!(renderer.stats().validation_active);
        assert_eq!(
            renderer.stats().validation_errors,
            0,
            "{:?}",
            renderer.stats().recent_validation
        );
        let before = capture_district(app, &mut renderer, target_view)?;
        let before_neighbour = capture_district(app, &mut renderer, neighbour_view)?;
        let before_allocations = renderer.allocations();
        project.bind_sign(target, new_sign)?;
        project.close()?;
        let program = project::load_district_root(root, rows, objects, scene.culled)?;
        let validation = engine_renderer::ValidationPreference::On;
        drop(renderer);
        renderer = super::open_renderer(app, validation, program, Default::default())
            .map_err(|error| format!("Saved. Display refresh failed. {error}"))?;
        let after = capture_district(app, &mut renderer, target_view)?;
        let after_neighbour = capture_district(app, &mut renderer, neighbour_view)?;
        let changed = |before: &CapturedFrame, after: &CapturedFrame| {
            before
                .bytes
                .as_chunks::<4>()
                .0
                .iter()
                .zip(after.bytes.as_chunks::<4>().0.iter())
                .filter(|(before, after)| before != after)
                .count()
        };
        let changed_pixels = changed(&before, &after);
        let neighbour_changed_pixels = changed(&before_neighbour, &after_neighbour);
        assert!(changed_pixels > 0, "the edited sign must change pixels");
        assert_eq!(
            neighbour_changed_pixels, 0,
            "the neighbouring sign must stay isolated"
        );
        let after_allocations = renderer.allocations();
        let stats = renderer.stats();
        assert!(stats.validation_active);
        assert_eq!(stats.validation_errors, 0, "{:?}", stats.recent_validation);

        let validation = engine_renderer::ValidationPreference::On;
        drop(renderer);
        let program = project::load_district_root(root, rows, objects, scene.culled)?;
        renderer = super::open_renderer(app, validation, program, Default::default())?;
        let cold = capture_district(app, &mut renderer, target_view)?;
        assert!(
            after.bytes == cold.bytes,
            "fresh renderer must reproduce the edit"
        );
        assert!(renderer.stats().validation_active);
        assert_eq!(renderer.stats().validation_errors, 0);

        let mut project = ProjectService::open(root)?;
        project.bind_sign(target, old_sign)?;
        project.close()?;
        let restored_program = project::load_district_root(root, rows, objects, scene.culled)?;
        drop(renderer);
        renderer = super::open_renderer(app, validation, restored_program, Default::default())?;
        let restored = capture_district(app, &mut renderer, target_view)?;
        let restored_neighbour = capture_district(app, &mut renderer, neighbour_view)?;
        assert_eq!(
            restored.bytes, before.bytes,
            "restoration must recover the original pixels"
        );
        let restored_neighbour_changed_pixels = changed(&before_neighbour, &restored_neighbour);
        assert_eq!(restored_neighbour_changed_pixels, 0);
        assert!(renderer.stats().validation_active);
        assert_eq!(renderer.stats().validation_errors, 0);
        let edit_record = format!(
            "{{\"target\":{},\"donor\":{},\"old_sign\":\"{}\",\"new_sign\":\"{}\",\"changed_pixels\":{},\"neighbour_changed_pixels\":{},\"before_texture_bytes\":{},\"after_texture_bytes\":{},\"before_texture_memory\":{},\"after_texture_memory\":{},\"before_upload_submits\":{},\"after_upload_submits\":{},\"cold_match\":true,\"restored_match\":true,\"restored_neighbour_changed_pixels\":{},\"validation_errors\":{}}}",
            target,
            donor,
            old_sign.hash.hex(),
            new_sign.hash.hex(),
            changed_pixels,
            neighbour_changed_pixels,
            before_allocations.texture_bytes,
            after_allocations.texture_bytes,
            before_allocations.texture_memory,
            after_allocations.texture_memory,
            before_allocations.upload_submits,
            after_allocations.upload_submits,
            restored_neighbour_changed_pixels,
            renderer.stats().validation_errors
        );
        let result = format!(
            "{{\"fixture\":\"project-backed-district\",\"project_draws\":{},\"rows\":{rows},\"culled\":{},\"visibility_transitions\":{visibility_transitions},\"views\":{view_records},\"edit\":{edit_record}}}",
            scene.draws.len(),
            scene.culled
        );
        if let Some(directory) = std::env::var_os("DISTRICT_EVIDENCE_DIR") {
            let directory = std::path::PathBuf::from(directory);
            std::fs::create_dir_all(&directory)?;
            save(&directory, "before", &before);
            save(&directory, "after", &after);
            save(&directory, "before-neighbour", &before_neighbour);
            save(&directory, "after-neighbour", &after_neighbour);
            save(&directory, "cold", &cold);
            save(&directory, "restored", &restored);
            save(&directory, "restored-neighbour", &restored_neighbour);
            std::fs::write(directory.join("result.json"), result.clone())?;
        }
        println!("DISTRICT_RESULT {result}");
        Ok(renderer)
    })();
    if outcome.is_ok() {
        std::fs::remove_dir_all(root)?;
    }
    outcome
}
