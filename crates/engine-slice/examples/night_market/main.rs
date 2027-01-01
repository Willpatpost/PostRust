//! A walkable lighting study. Run with --help for interactive and rig controls.
mod market;
#[cfg(test)]
mod packing;
mod paint;
#[cfg(feature = "sqlite")]
mod project;
mod rain;
mod rig;
#[cfg(test)]
#[path = "../../src/test_allocations.rs"]
mod test_allocations;
#[cfg(test)]
mod visibility;

use engine_renderer::{
    DynamicLayers, ExperimentalScenePolicy, FrameCamera, FrameResult, FrameSubmission,
    OutputTarget, RenderConfig, Renderer, SceneFrame, ValidationPreference, WetFrame,
    lit_scene::LightParams,
    post::{BloomFilter, PostFilter, PostFilters},
};
use engine_shell::{DriverPreference, InputSnapshot, Keycode, ShellApp, ShellConfig};
use engine_slice::math::{camera_view, mul, perspective};
use rain::record_booth::{self, Quality};
use std::time::{Duration, Instant};

const SIZE: (u32, u32) = (1280, 720);
const FAR: f32 = 125.;
const ENTRY: View = View {
    x: 2.,
    z: 6.8,
    yaw: -0.79,
    pitch: 0.065,
};

#[derive(Clone, Copy)]
struct View {
    x: f32,
    z: f32,
    yaw: f32,
    pitch: f32,
}

fn camera(size: (u32, u32), view: View) -> FrameCamera {
    let eye = [view.x, 1.65, view.z];
    let proj = perspective(1.0, size.0 as f32 / size.1 as f32, 0.07, FAR);
    let view_proj = mul(&proj, &camera_view(eye, view.yaw, view.pitch, 0.));
    FrameCamera { eye, view_proj }
}

fn draw(renderer: &mut Renderer, size: (u32, u32), view: View, wet: bool) -> FrameResult {
    draw_with_post(renderer, size, view, wet, true)
}

fn draw_with_post(
    renderer: &mut Renderer,
    size: (u32, u32),
    view: View,
    wet: bool,
    post: bool,
) -> FrameResult {
    renderer
        .submit_frame(FrameSubmission {
            camera: camera(size, view),
            output: OutputTarget { window_size: size },
            layers: DynamicLayers::default(),
            scene: Some(SceneFrame {
                light: LightParams {
                    dir_toward_light: [-0.6, 0.48, 0.64],
                    light_color: [1.35, 1.45, 1.58],
                    ambient: [0.92, 0.88, 1.04],
                },
                shadows: None,
                population_snapshot: None,
                population: None,
                sky: None,
                post,
                wet: wet.then_some(WetFrame { ripple: None }),
            }),
        })
        .expect("market frame")
}

fn turn(view: &mut View, yaw: f32, pitch: f32) {
    use std::f32::consts::{PI, TAU};
    view.yaw = (view.yaw + yaw) % TAU;
    if view.yaw > PI {
        view.yaw -= TAU;
    }
    if view.yaw < -PI {
        view.yaw += TAU;
    }
    view.pitch = (view.pitch + pitch).clamp(-1.5, 1.5);
}

fn walk(
    app: &mut ShellApp,
    mut renderer: Renderer,
    start: View,
    look: Look,
    mut toggle: impl FnMut(&ShellApp, Renderer) -> Result<Renderer, Box<dyn std::error::Error>>,
) -> Result<Renderer, Box<dyn std::error::Error>> {
    let mut input = InputSnapshot::default();
    let mut view = start;
    let world = matches!(look, Look::AfterRain { .. }).then(rain::walk::world);
    let mut wet = true;
    let mut high_refresh = false;
    let mut last = Instant::now();
    loop {
        app.frame_into(&mut input);
        if input.quit_requested || input.keys_pressed.contains(&Keycode::Escape) {
            break;
        }
        let mouse = if input.focus_lost || input.window_minimized {
            app.set_relative_mouse(false);
            (0., 0.)
        } else if input
            .mouse_pressed
            .contains(&engine_shell::MouseButton::Left)
        {
            app.set_relative_mouse(!app.relative_mouse());
            (0., 0.)
        } else {
            input.look_delta
        };
        let size = app.window_size();
        if input.window_minimized || size.0 == 0 || size.1 == 0 {
            std::thread::sleep(Duration::from_millis(32));
            last = Instant::now();
            continue;
        }
        let now = Instant::now();
        let dt = (now - last).as_secs_f32().min(0.05);
        last = now;
        let axis = |a, b| f32::from(i8::from(app.is_held(a)) - i8::from(app.is_held(b)));
        turn(
            &mut view,
            dt * 1.4 * axis(Keycode::Left, Keycode::Right) - mouse.0 * 0.0025,
            dt * axis(Keycode::Up, Keycode::Down) - mouse.1 * 0.0025,
        );
        let (s, c) = engine_core::sin_cos(view.yaw);
        let f = f32::from(input.move_forward);
        let r = f32::from(input.move_strafe);
        let step = 4.5 * dt / (r * r + f * f).max(1.).sqrt();
        rain::walk::step(
            &mut view,
            (r * c - f * s) * step,
            -(f * c + r * s) * step,
            world.as_ref(),
        );
        for (key, pose) in [
            (Keycode::_1, rain::counter::MISO),
            (Keycode::_2, rain::counter::HACHI),
            (Keycode::_3, rain::ARRIVAL),
            (Keycode::_4, rain::COMMUTE),
            (Keycode::_5, rain::cinema::PREMIERE),
            (Keycode::_6, rain::cinema::MATINEE),
            (Keycode::_7, record_booth::VINYL),
            (Keycode::_8, record_booth::CRATES),
        ] {
            if input.keys_pressed.contains(&key) {
                view = pose;
            }
        }
        if input.keys_pressed.contains(&Keycode::Home) {
            view = start;
        }
        if input.keys_pressed.contains(&Keycode::Space) {
            wet = !wet;
        }
        if input.keys_pressed.contains(&Keycode::Tab) {
            renderer = toggle(app, renderer)?;
        }
        if input.keys_pressed.contains(&Keycode::V) {
            high_refresh = !high_refresh;
            println!("walk target {} fps", if high_refresh { 120 } else { 60 });
        }
        draw(&mut renderer, size, view, wet);
        let fps = if high_refresh { 120. } else { 60. };
        engine_shell::app::pace_until(now + Duration::from_secs_f64(1. / fps));
    }
    app.set_relative_mouse(false);
    Ok(renderer)
}

#[derive(Clone, Copy)]
enum Geometry {
    Flat,
    Indexed,
    Culled,
}

#[derive(Clone, Copy)]
enum Look {
    Original,
    AfterRain {
        road: rain::Road,
        shops: bool,
        marquee: bool,
        orbit: Option<Quality>,
        geometry: Geometry,
        filters: PostFilters,
    },
}

impl Look {
    fn shops(self) -> bool {
        matches!(self, Self::AfterRain { shops: true, .. })
    }

    fn marquee(self) -> bool {
        matches!(self, Self::AfterRain { marquee: true, .. })
    }

    fn orbit(self) -> Option<Quality> {
        match self {
            Self::Original => None,
            Self::AfterRain { orbit, .. } => orbit,
        }
    }

    fn fixture(self) -> engine_renderer::SceneProgram {
        let kit = self.shops().then(|| {
            let mut kit = rain::counter::Kit::embedded();
            if self.marquee() {
                kit.posters = Some(rain::cinema::sheet());
            }
            kit
        });
        let scene = if self.orbit().is_some() {
            market::furnished(true, true)
        } else {
            market::program(self.shops())
        };
        self.apply(scene, kit, self.orbit().map(record_booth::Kit::embedded))
    }

    fn apply(
        self,
        scene: engine_renderer::SceneProgram,
        kit: Option<rain::counter::Kit>,
        orbit: Option<record_booth::Kit>,
    ) -> engine_renderer::SceneProgram {
        match self {
            Self::Original => scene,
            Self::AfterRain { road, geometry, .. } => {
                let mut scene = if orbit.is_some() {
                    rain::dress_with_booths(scene, road, kit, orbit)
                } else {
                    rain::dress(scene, road, kit)
                };
                if !matches!(geometry, Geometry::Flat) {
                    assert!(
                        scene.pack_quad_runs().expect("valid market draws"),
                        "the street must benefit from indexing"
                    );
                }
                if matches!(geometry, Geometry::Culled) {
                    // Measured on both camera and mirror plans in visibility.rs.
                    scene
                        .partition_indexed_draws(std::num::NonZeroU32::new(1024).unwrap())
                        .expect("valid market groups");
                }
                scene
            }
        }
    }

    fn filters(self) -> PostFilters {
        match self {
            Self::Original => PostFilters::default(),
            Self::AfterRain { filters, .. } => filters,
        }
    }

    fn parse(args: &[String]) -> Result<(Self, &[String]), String> {
        let (mut compact, mut shops, mut indexed, mut smooth) = (false, false, false, false);
        let mut marquee = false;
        let mut orbit = None;
        let mut cull = false;
        let mut coverage = false;
        let mut input = args;
        while let Some((arg, rest)) = input.split_first() {
            let selected = match arg.as_str() {
                "--orbit-booth" => {
                    if orbit.is_some() {
                        return Err(format!("repeated option {arg}"));
                    }
                    let (value, tail) = rest
                        .split_first()
                        .ok_or("expected full or mid after --orbit-booth")?;
                    orbit = Some(quality(value)?);
                    input = tail;
                    continue;
                }
                "--compact-road" => &mut compact,
                "--shops" => &mut shops,
                "--indexed" => &mut indexed,
                "--cull" => &mut cull,
                "--smooth" => &mut smooth,
                "--coverage-bloom" => &mut coverage,
                "--marquee" => &mut marquee,
                _ => break,
            };
            if *selected {
                return Err(format!("repeated option {arg}"));
            }
            *selected = true;
            input = rest;
        }
        if input.iter().skip(1).any(|arg| {
            matches!(
                arg.as_str(),
                "--compact-road"
                    | "--shops"
                    | "--indexed"
                    | "--smooth"
                    | "--coverage-bloom"
                    | "--marquee"
                    | "--cull"
                    | "--orbit-booth"
            )
        }) {
            return Err("After Rain options must precede the command".into());
        }
        let look = match input.first().map(String::as_str) {
            Some(
                "--rain" | "--check-rain" | "--bench-rain" | "--bench-rain-4k" | "--capture-rain",
            ) => Self::AfterRain {
                geometry: if cull {
                    Geometry::Culled
                } else if indexed {
                    Geometry::Indexed
                } else {
                    Geometry::Flat
                },
                shops: shops || marquee || orbit.is_some(),
                marquee: marquee || orbit.is_some(),
                orbit,
                filters: PostFilters {
                    scene: if smooth {
                        PostFilter::SmoothEdges
                    } else {
                        PostFilter::Native
                    },
                    bloom: if coverage {
                        BloomFilter::Coverage
                    } else {
                        BloomFilter::Centre
                    },
                },
                road: if compact {
                    rain::Road::Compact
                } else {
                    rain::Road::Full
                },
            },
            _ if input.len() != args.len() => {
                return Err("Street options require an After Rain mode".into());
            }
            _ => Self::Original,
        };
        Ok((look, input))
    }
}

fn quality(value: &str) -> Result<Quality, String> {
    match value {
        "full" => Ok(Quality::Full),
        "mid" => Ok(Quality::MidDistance),
        _ => Err("ORBIT quality must be full or mid".into()),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input: Vec<_> = std::env::args().skip(1).collect();
    let (look, args) = Look::parse(&input)?;
    let shops = look.shops();
    let compact = matches!(
        look,
        Look::AfterRain {
            road: rain::Road::Compact,
            ..
        }
    );
    #[cfg(feature = "sqlite")]
    let mut capture_output = None;
    #[cfg(feature = "sqlite")]
    let mut district_request = None;
    #[cfg(feature = "sqlite")]
    let project_path = match args {
        [flag, value, dir] if flag == "--new-orbit-booth" => {
            return project::create_orbit(dir.as_ref(), quality(value)?);
        }
        [flag, dir] if flag == "--new-market" || flag == "--new-marquee" => {
            return project::create(dir.as_ref(), flag == "--new-marquee");
        }
        [flag, dir] if flag == "--project" || flag == "--rain" => {
            Some(std::path::PathBuf::from(dir))
        }
        [flag, dir] if flag == "--check-market" => {
            std::fs::create_dir(dir)?;
            let root = std::path::Path::new(dir).join("project");
            project::create(&root, false)?;
            Some(root)
        }
        [flag, project, output] if flag == "--capture" || flag == "--capture-rain" => {
            capture_output = Some(std::path::PathBuf::from(output));
            Some(std::path::PathBuf::from(project))
        }
        [flag, rows]
            if matches!(
                flag.as_str(),
                "--district" | "--district-culled" | "--district-window"
            ) =>
        {
            let rows = rows
                .parse::<usize>()
                .map_err(|_| "--district requires a positive row count")?;
            if rows == 0 {
                return Err("--district requires a positive row count".into());
            }
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root = std::env::temp_dir().join(format!(
                "night-market-district-{}-{rows}-{nonce}",
                std::process::id()
            ));
            let (project, objects) = project::create_district(&root, rows)?;
            project.close()?;
            district_request = Some((root.clone(), rows, objects, flag == "--district-culled"));
            Some(root)
        }
        _ => None,
    };
    let validation = match args {
        #[cfg(feature = "sqlite")]
        [flag, _] if flag == "--project" || flag == "--rain" => ValidationPreference::Auto,
        #[cfg(feature = "sqlite")]
        [flag, _] if flag == "--check-market" => ValidationPreference::On,
        #[cfg(feature = "sqlite")]
        [flag, _, _] if flag == "--capture" || flag == "--capture-rain" => ValidationPreference::On,
        #[cfg(feature = "sqlite")]
        [flag, _]
            if matches!(
                flag.as_str(),
                "--district" | "--district-culled" | "--district-window"
            ) =>
        {
            ValidationPreference::On
        }
        [flag] if flag == "--rain" => ValidationPreference::Auto,
        [flag] if flag == "--bench-rain" || flag == "--bench-rain-4k" => ValidationPreference::Off,
        [flag, _] if flag == "--check-rain" => ValidationPreference::On,
        [] => ValidationPreference::Auto,
        [b] if b == "--bench" => ValidationPreference::Off,
        [c, _] if c == "--check" => ValidationPreference::On,
        _ => {
            println!(
                "Night Market  |  WASD move, click to toggle mouse look or use arrows, V 60/120 fps target, Space reflections, Home reset, Esc exit\n--check NEW_DIRECTORY   validate and export PPMs\n--bench                 time the same walk with reflections off and on\n--shops                 prefix an After Rain command to import the counter kit\n--compact-road          prefix an After Rain command for 1024x320 pavement\n--rain                  walk the After Rain street study\n--check-rain NEW_DIR    capture the street and verify dry/wet views\n--bench-rain            time the same walk with the street detail\n--bench-rain-4k         require a 3840x2160 drawable for the same timing"
            );
            #[cfg(feature = "sqlite")]
            println!(
                "--rain PROJECT          walk the detailed market, Tab changes the saved sign\n--capture-rain PROJECT NEW_DIR  verify and capture the detailed market\n--new-orbit-booth full|mid NEW_DIR   create a Marquee project with three listening booths\n--new-marquee NEW_DIR   save signs, counter kit, placements and cinema prints\n--new-market NEW_DIR    create a generated project and print the editable sign identities\n--project DIR           walk it and press Tab to save a change to stall 3\n--check-market NEW_DIR  create, edit, reopen and capture a disposable market\n--capture PROJECT NEW_DIR capture the current project sign as dry and wet PPMs\n--district ROWS         measure a deterministic multi-block project district\n--district-culled ROWS  repeat with packed geometry and per-shop visibility\n--district-window ROWS  load only the forward view at each scripted stop"
            );
            println!("--indexed               pack repeated quad corners in After Rain");
            println!(
                "--cull                  include indexing and cull off-camera groups in After Rain"
            );
            println!(
                "--marquee               include counters and cinema prints (keys 5/6), use --new-marquee for projects"
            );
            println!(
                "--orbit-booth full|mid   include Marquee and ORBIT (7 street, 8 album close-up)"
            );
            println!("--coverage-bloom        include thin lights across the full HDR footprint");
            println!("--smooth                soften diagonal steps in the HDR image");
            if args != ["--help"] {
                std::process::exit(2);
            }
            return Ok(());
        }
    };
    let title = "Night Market    WASD move    Click for mouse look / arrows    V 60/120    Space reflections    Home reset    Esc exit";
    #[cfg(feature = "sqlite")]
    let title = if matches!(look, Look::AfterRain { .. }) && project_path.is_some() {
        "After Rain    Tab change & save sign    Home arrival    WASD move    Click for mouse look / arrows    V 60/120    Space reflections    Esc exit"
    } else if district_request.is_some() {
        "Night Market    deterministic district measurement    Esc exit"
    } else if capture_output.is_some() {
        "Night Market    capture current project sign    Esc exit"
    } else if project_path.is_some() {
        "Night Market    Tab change & save sign    Home stall 3    WASD move    Click for mouse look / arrows    V 60/120    Space reflections    Esc exit"
    } else {
        title
    };
    let title = if compact {
        format!("Compact road  |  {title}")
    } else {
        title.into()
    };
    let title = if let Some(q) = look.orbit() {
        format!("ORBIT {q:?}    7 Vinyl   8 Crates   5 Cinema   1 Miso  |  {title}")
    } else if look.marquee() {
        format!("Luna Cinema   5 Premiere   6 Matinee   3 Street  |  {title}")
    } else if shops {
        format!("Food stalls  |  1 Miso  2 Hachi  3 Street  4 Commute  |  {title}")
    } else {
        title
    };
    let size = if args == ["--bench-rain-4k"] {
        (3840, 2160)
    } else {
        SIZE
    };
    let mut app = ShellApp::new(ShellConfig {
        title,
        width: size.0,
        height: size.1,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("SDL window");
    // A decorated window can be confined to the desktop work area on macOS.
    if size != SIZE && app.window_size() != size {
        let mut window = app.window().clone();
        window.set_bordered(false);
        window.set_size(size.0, size.1)?;
        window.sync();
        let _ = app.frame();
        if app.window_size() != size {
            return Err(format!(
                "requested {size:?}, got {:?}. No benchmark recorded",
                app.window_size()
            )
            .into());
        }
    }

    #[cfg(feature = "sqlite")]
    if let (Some((root, rows, objects, _)), [flag, _]) = (&district_request, args)
        && flag == "--district-window"
    {
        rig::window::run(&mut app, root, *rows, objects)?;
        std::fs::remove_dir_all(root)?;
        return Ok(());
    }
    #[cfg(feature = "sqlite")]
    let scene = match &project_path {
        Some(path) => {
            if let Some((_, rows, objects, culled)) = &district_request {
                project::load_district_root(path, *rows, objects, *culled)?
            } else {
                project::load(path, look)?
            }
        }
        None => look.fixture(),
    };
    #[cfg(not(feature = "sqlite"))]
    let scene = look.fixture();
    #[cfg(feature = "sqlite")]
    let district_scene = district_request
        .as_ref()
        .map(|_| rig::DistrictPlan::new(&scene));
    let mut renderer = open_renderer(&app, validation, scene, look.filters())?;
    match args {
        #[cfg(feature = "sqlite")]
        [flag, _] if flag == "--district" || flag == "--district-culled" => {
            let (root, rows, objects, _) = district_request.as_ref().unwrap();
            renderer = rig::district(
                &mut app,
                renderer,
                root,
                *rows,
                objects,
                district_scene.as_ref().unwrap(),
            )?
        }
        #[cfg(feature = "sqlite")]
        [flag, _, _] if flag == "--capture" => {
            renderer = project::capture_project(
                project_path.as_deref().unwrap(),
                capture_output.as_deref().unwrap(),
                &mut app,
                renderer,
            )?
        }
        #[cfg(feature = "sqlite")]
        [flag, dir] if flag == "--check-market" => {
            renderer = project::check(
                project_path.as_deref().unwrap(),
                &std::path::Path::new(dir).join("captures"),
                &mut app,
                renderer,
            )?
        }
        #[cfg(feature = "sqlite")]
        [flag, dir] if flag == "--project" || flag == "--rain" => {
            let start = if matches!(look, Look::AfterRain { .. }) {
                rain::ARRIVAL
            } else {
                project::STALL
            };
            renderer = walk(&mut app, renderer, start, look, |app, renderer| {
                project::switch(dir.as_ref(), app, renderer, look)
            })?
        }
        #[cfg(feature = "sqlite")]
        [flag, _, dir] if flag == "--capture-rain" => {
            rig::rain_check(&mut app, &mut renderer, dir.as_ref(), look)
        }
        [flag, dir] if flag == "--check-rain" => {
            rig::rain_check(&mut app, &mut renderer, dir.as_ref(), look)
        }
        [flag] if flag == "--rain" => {
            renderer = walk(&mut app, renderer, rain::ARRIVAL, look, |_, r| Ok(r))?
        }
        [_, dir] => rig::check(&mut app, &mut renderer, dir.as_ref()),
        [_] => rig::bench(&mut app, &mut renderer, size),
        _ => renderer = walk(&mut app, renderer, ENTRY, look, |_, r| Ok(r))?,
    }
    let stats = renderer.stats();
    assert_eq!(stats.validation_errors, 0, "{:?}", stats.recent_validation);
    if matches!(args, [flag, _] if flag == "--check") {
        drop(renderer);
        rig::filtered_panel(&mut app);
    }
    Ok(())
}

fn open_renderer(
    app: &ShellApp,
    validation: ValidationPreference,
    scene: engine_renderer::SceneProgram,
    filters: PostFilters,
) -> Result<Renderer, engine_renderer::RendererError> {
    let mut renderer = Renderer::new_with_post_filters(
        app.window(),
        RenderConfig {
            validation,
            ..Default::default()
        },
        filters,
    )?;
    println!("post_filter={:?} bloom={:?}", filters.scene, filters.bloom);
    let vertices = scene.mesh.vertices.len();
    let (elements, index_bytes) = scene.indexed.as_ref().map_or((vertices, 0), |i| {
        (i.stream.len() as usize, i.stream.byte_len())
    });
    println!(
        "device={} triangles={} draws={} textures={}",
        renderer.stats().gpu_name,
        elements / 3,
        scene.mesh.draws.len(),
        scene.textures.len()
    );
    println!(
        "vertices={vertices} vertex_bytes={} index_bytes={index_bytes} groups={}",
        size_of_val(scene.mesh.vertices.as_slice()),
        scene.indexed.as_ref().map_or(0, |i| i.groups.len())
    );
    renderer.attach_program_experimental(scene, ExperimentalScenePolicy::PerMaterialSamplers)?;
    println!("texture_bytes={}", renderer.allocations().texture_bytes);
    Ok(renderer)
}

#[cfg(test)]
mod options {
    use super::*;

    #[test]
    fn booth_quality_is_explicit_and_cannot_consume_a_project_path() {
        for (arg, q) in [("full", Quality::Full), ("mid", Quality::MidDistance)] {
            let args =
                ["--orbit-booth", arg, "--compact-road", "--rain", "project"].map(String::from);
            let (look, tail) = Look::parse(&args).unwrap();
            assert_eq!(look.orbit(), Some(q));
            assert!(look.shops() && look.marquee());
            assert_eq!(tail, ["--rain", "project"]);
        }
        for invalid in [
            "--orbit-booth",
            "--orbit-booth --rain",
            "--orbit-booth low --rain",
            "--orbit-booth mid --orbit-booth full --rain",
            "--rain --orbit-booth mid",
            "--new-market --orbit-booth",
            "--orbit-booth full --new-market project",
        ] {
            let args = invalid
                .split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>();
            assert!(Look::parse(&args).is_err(), "{invalid}");
        }
    }

    #[test]
    fn street_options_compose_and_never_become_project_paths() {
        let mut flags = [
            "--smooth",
            "--coverage-bloom",
            "--indexed",
            "--cull",
            "--compact-road",
            "--shops",
            "--marquee",
        ];
        for _ in 0..flags.len() {
            let mut args = flags.map(String::from).to_vec();
            args.extend(["--capture-rain", "project", "output"].map(String::from));
            let (look, command) = Look::parse(&args).unwrap();
            assert_eq!(command, ["--capture-rain", "project", "output"]);
            assert!(matches!(
                look,
                Look::AfterRain {
                    shops: true,
                    marquee: true,
                    orbit: None,
                    geometry: Geometry::Culled,
                    road: rain::Road::Compact,
                    filters: PostFilters {
                        scene: PostFilter::SmoothEdges,
                        bloom: BloomFilter::Coverage
                    }
                }
            ));
            let flag = flags[0];
            for invalid in [
                vec![flag, flag, "--rain"],
                vec!["--new-market", flag],
                vec![flag, "--check", "out"],
                vec!["--rain", flag],
            ] {
                assert!(
                    Look::parse(&invalid.into_iter().map(String::from).collect::<Vec<_>>())
                        .is_err()
                );
            }
            flags.rotate_left(1);
        }
        assert_eq!(
            Look::parse(&["--rain".into()]).unwrap().0.filters(),
            PostFilters::default()
        );
    }
}

#[cfg(test)]
#[test]
fn free_look_wraps_in_both_directions_and_never_flips() {
    use std::f32::consts::{PI, TAU};
    let mut v = ENTRY;
    turn(&mut v, -TAU * 3. - PI, 4.);
    assert!((v.yaw - ENTRY.yaw - PI).abs() < 0.00001);
    assert_eq!(v.pitch, 1.5);
    turn(&mut v, PI + TAU, -4.);
    assert!((v.yaw - ENTRY.yaw).abs() < 0.00001);
    assert_eq!(v.pitch, -1.5);
}
