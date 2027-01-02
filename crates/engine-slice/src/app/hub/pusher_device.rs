//! Opt-in native main-thread smoke. Use a disposable project, with the
//! dynamic crate first and one assigned player facing it.
use super::{
    Hub, ProjectScreen, ProjectService, Screen, play_submission, push_play_crate,
    pusher_view::Figure, run,
};
use engine_animation::gltf_skin::SkinEvalScratch;
use engine_renderer::{DemoScenePreference, RenderConfig, ValidationPreference};
use engine_shell::{Audio, DriverPreference, ShellConfig};
use std::{
    io::{self, Write},
    path::Path,
    time::Duration,
};

/// Render the checked project through the editor submission path and
/// capture both poses across swapchain replacements. Only the supplied
/// destination receives images.
pub fn check_pusher_room(project: &Path, output: &Path) -> Result<(), String> {
    std::fs::create_dir(output).map_err(|e| e.to_string())?;
    let mut hub = Hub::new(Err(io::Error::other(
        "device check has no preference store",
    )));
    hub.opened_project(ProjectService::open(project));
    hub.start_play();
    let result = match (&mut hub.screen, hub.error.take()) {
        (_, Some(e)) => Err(e),
        (Screen::Project(state), None) => render(state, output).map_err(|e| e.to_string()),
        _ => Err("project did not open".into()),
    };
    hub.finish_window(result)
}

fn render(state: &mut ProjectScreen, output: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let shell = ShellConfig {
        title: "PostRust | Pusher check".into(),
        width: 800,
        height: 500,
        target_fps: 60,
        driver: DriverPreference::Real,
    };
    let render = RenderConfig {
        demo_scene: DemoScenePreference::Omitted,
        validation: ValidationPreference::On,
        ..Default::default()
    };
    let mut presentation = crate::presentation::Presentation::without_capture(shell, render)?;
    let (app, renderer, _) = presentation.parts();
    let mut audio = Audio::initialize(app.platform());
    println!("Audio {:?}", audio.status());
    let program = state.composed_program().ok_or("no editor scene")?;
    if let Some(reason) = state.take_refusal() {
        return Err(reason.into());
    }
    renderer.attach_program(program.clone())?;
    let extent = app.window().size_in_pixels();
    let mut scratch = SkinEvalScratch::new(engine_animation::HUMANOID_JOINTS);
    let mut world = Vec::new();
    let mut captures = Vec::new();
    let mut shadows = Vec::new();
    for tick in 0..=90 {
        let _ = app.frame();
        let play = state.play.as_mut().ok_or("Play did not start")?;
        if tick != 0 {
            run::advance_play(
                play,
                Duration::from_nanos(16_666_667),
                engine_core::MoveIntent {
                    forward: 1,
                    ..Default::default()
                },
                Some(&mut audio),
            );
        }
        if play.dynamics().tick() != tick {
            return Err("expected exactly one fixed step per advance".into());
        }
        if !matches!(tick, 0 | 55) {
            continue;
        }
        let play = state.play.as_ref().unwrap();
        push_play_crate(&mut world, state, play);
        let figure = Figure::for_screen(state, &mut scratch)?.ok_or("no player figure")?;
        // Freeze simulation, animation and audio while replacing only
        // presentation resources. Every request must yield a fresh pair.
        let mut capture =
            |size: (u32, u32), inject: bool| -> Result<_, Box<dyn std::error::Error>> {
                let mut submission =
                    play_submission(size.0 as f32 / size.1 as f32, size, &world, &[], play);
                run::preview_lighting(&mut submission, &program);
                figure.submit(&mut submission);
                renderer.request_frame_capture()?;
                renderer.request_shadow_map_capture()?;
                if inject {
                    renderer.inject_acquire_out_of_date();
                }
                let frame = renderer.submit_frame(submission)?;
                if !frame.presented || frame.deferred || frame.geometry.proxy_draw_calls != 1 {
                    return Err(format!("Pusher frame at {size:?}: {frame:?}").into());
                }
                let image = renderer.take_frame_capture()?.ok_or("missing image")?;
                let map = renderer
                    .take_shadow_map_capture()?
                    .ok_or("missing shadow map")?;
                let (pixels, tail) = image.bytes.as_chunks::<4>();
                if (image.width, image.height) != size
                    || !tail.is_empty()
                    || pixels.len() != image.width as usize * image.height as usize
                    || pixels.iter().all(|p| p == &pixels[0])
                {
                    return Err("stale extent or empty image".into());
                }
                if map.extent == 0
                    || map.depths.len() != (map.extent as usize).pow(2)
                    || map.depths.iter().any(|z| !(0.0..=1.0).contains(z))
                {
                    return Err("incomplete or invalid shadow map".into());
                }
                Ok((image, map, frame.recreated))
            };
        let (image, map, _) = capture(extent, false)?;
        if tick == 55 {
            let original = app.window_size();
            let mut window = app.window().clone();
            let odd = (803, 503);
            for target in [None, Some(odd), Some(original)] {
                if let Some((w, h)) = target {
                    window.set_size(w, h)?;
                    window.sync();
                    let _ = app.frame();
                }
                let actual = window.size_in_pixels();
                if target == Some(odd) && (actual.0.is_multiple_of(2) || actual.1.is_multiple_of(2))
                {
                    return Err(format!("odd drawable unavailable: {actual:?}").into());
                }
                if target != Some(odd) && actual != extent {
                    return Err(format!("original extent was not restored: {actual:?}").into());
                }
                let (next, shadow, recreated) = capture(actual, target.is_none())?;
                if !recreated {
                    return Err(format!("swapchain not replaced at {actual:?}").into());
                }
                if image.format != next.format
                    || (actual == extent && image.bytes != next.bytes)
                    || !map
                        .depths
                        .iter()
                        .map(|v| v.to_bits())
                        .eq(shadow.depths.iter().map(|v| v.to_bits()))
                {
                    return Err(format!("frozen pose changed at {actual:?}").into());
                }
                println!("tick {tick} replacement {actual:?}, shadow identical");
            }
        }
        let mut file = io::BufWriter::new(std::fs::File::create_new(
            output.join(format!("tick-{tick}.ppm")),
        )?);
        writeln!(file, "P6\n{} {}\n255", image.width, image.height)?;
        for y in 0..image.height {
            for x in 0..image.width {
                file.write_all(&image.pixel_rgba(x, y)[..3])?;
            }
        }
        file.flush()?;
        captures.push(image.bytes);
        shadows.push(map.depths);
    }
    let play = state.play.as_ref().unwrap();
    let impacts = play.pusher.as_ref().unwrap().impacts;
    let stats = renderer.stats();
    println!(
        "{} {:?}, {} frames, {} validation warnings, {} errors, {impacts} impacts, {} refused cues",
        stats.gpu_name,
        stats.extent,
        stats.frames_presented,
        stats.validation_warnings,
        stats.validation_errors,
        audio.cues_refused()
    );
    if !stats.validation_active
        || stats.frames_presented != 5
        || stats.validation_errors != 0
        || stats.validation_warnings != 0
        || captures[0] == captures[1]
        || shadows[0] == shadows[1]
        || impacts != 1
        || audio.cues_refused() != 0
        || !audio.status().is_active()
    {
        return Err("Pusher checks failed".into());
    }
    Ok(())
}
