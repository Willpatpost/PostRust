//! A walkable lighting study. Run with --help for interactive and rig controls.
mod market;
mod paint;
mod rig;

use engine_renderer::{
    DynamicLayers, ExperimentalScenePolicy, FrameCamera, FrameResult, FrameSubmission,
    OutputTarget, RenderConfig, Renderer, SceneFrame, ValidationPreference, WetFrame,
    lit_scene::LightParams,
};
use engine_shell::{DriverPreference, InputSnapshot, Keycode, ShellApp, ShellConfig};
use engine_slice::math::{camera_view, mul, perspective};
use std::time::{Duration, Instant};

const SIZE: (u32, u32) = (1280, 720);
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
    let proj = perspective(1.0, size.0 as f32 / size.1 as f32, 0.07, 125.);
    let view_proj = mul(&proj, &camera_view(eye, view.yaw, view.pitch, 0.));
    FrameCamera { eye, view_proj }
}

fn draw(renderer: &mut Renderer, size: (u32, u32), view: View, wet: bool) -> FrameResult {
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
                post: true,
                wet: wet.then_some(WetFrame { ripple: None }),
            }),
        })
        .expect("market frame")
}

fn walk(app: &mut ShellApp, renderer: &mut Renderer) {
    let mut input = InputSnapshot::default();
    let mut view = ENTRY;
    let mut wet = true;
    let mut last = Instant::now();
    loop {
        app.frame_into(&mut input);
        if input.quit_requested || input.keys_pressed.contains(&Keycode::Escape) {
            break;
        }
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
        view.yaw = (view.yaw + dt * 1.4 * axis(Keycode::Left, Keycode::Right)).clamp(-1.25, 1.25);
        view.pitch = (view.pitch + dt * axis(Keycode::Up, Keycode::Down)).clamp(-0.45, 0.42);
        let (s, c) = engine_core::sin_cos(view.yaw);
        let f = f32::from(input.move_forward);
        let r = f32::from(input.move_strafe);
        let step = 4.5 * dt / (r * r + f * f).max(1.).sqrt();
        view.x = (view.x + (r * c - f * s) * step).clamp(-3.8, 35.8);
        view.z = (view.z - (f * c + r * s) * step).clamp(1.5, 11.5);
        if input.keys_pressed.contains(&Keycode::Home) {
            view = ENTRY;
        }
        if input.keys_pressed.contains(&Keycode::Space) {
            wet = !wet;
        }
        draw(renderer, size, view, wet);
        engine_shell::app::pace_until(now + Duration::from_secs_f64(1. / 60.));
    }
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let validation = match args.as_slice() {
        [] => ValidationPreference::Auto,
        [b] if b == "--bench" => ValidationPreference::Off,
        [c, _] if c == "--check" => ValidationPreference::On,
        _ => {
            println!(
                "Night Market  |  WASD move, arrows look, Space reflections, Home reset, Esc exit\n--check NEW_DIRECTORY   validate and export PPMs\n--bench                 time the same walk with reflections off and on"
            );
            if args != ["--help"] {
                std::process::exit(2);
            }
            return;
        }
    };
    let mut app = ShellApp::new(ShellConfig {
        title: "Night Market    WASD move    Arrows look    Space reflections    Home reset    Esc exit".into(),
        width: SIZE.0,
        height: SIZE.1,
        target_fps: 60,
        driver: DriverPreference::Real,
    })
    .expect("SDL window");
    let mut renderer = Renderer::new(
        app.window(),
        RenderConfig {
            validation,
            ..Default::default()
        },
    )
    .expect("Vulkan renderer");
    let scene = market::program();
    println!(
        "device={} triangles={} draws={} textures={}",
        renderer.stats().gpu_name,
        scene.mesh.vertices.len() / 3,
        scene.mesh.draws.len(),
        scene.textures.len()
    );
    renderer
        .attach_program_experimental(scene, ExperimentalScenePolicy::PerMaterialSamplers)
        .expect("attach night market");
    println!("texture_bytes={}", renderer.allocations().texture_bytes);
    match args.as_slice() {
        [_, dir] => rig::check(&mut app, &mut renderer, dir.as_ref()),
        [_] => rig::bench(&mut app, &mut renderer),
        _ => walk(&mut app, &mut renderer),
    }
    let stats = renderer.stats();
    assert_eq!(stats.validation_errors, 0, "{:?}", stats.recent_validation);
}
