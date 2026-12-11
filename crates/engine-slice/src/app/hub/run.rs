//! The desktop editor window integrates ordered input, native dialogs, and rendering.

mod editor_input;

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use engine_renderer::scene::SceneVertex;
use engine_renderer::{
    DemoScenePreference, DynamicLayers, FrameCamera, FrameSubmission, OutputTarget, RenderConfig,
    Renderer, SceneProgram,
};
use engine_shell::{
    DriverPreference, Event, InputSnapshot, Keycode, ShellApp, ShellConfig, pace_until,
};

use super::view::{HubView, Layout, MENU_SIZE};
use super::viewport;
use super::{Hub, PreferencesStore, Screen, play_submission};
use editor_input::{EditorInput, Geometry};

const FRAME_RATE: u32 = 60;

/// Opens the desktop hub and closes the active campaign before returning.
pub fn run_hub() -> Result<(), String> {
    let mut app = ShellApp::new(ShellConfig {
        title: "PostRust".to_owned(),
        width: MENU_SIZE.0,
        height: MENU_SIZE.1,
        target_fps: FRAME_RATE,
        driver: DriverPreference::Real,
    })?;
    let mut renderer = Renderer::new(
        app.window(),
        RenderConfig {
            demo_scene: DemoScenePreference::Omitted,
            ..Default::default()
        },
    )
    .map_err(|error| format!("Open project hub renderer. {error}"))?;
    let mut hub = Hub::new(PreferencesStore::local());
    let result = run_window(&mut app, &mut renderer, &mut hub);
    let close = hub.close_project();
    result.and(close)
}

fn run_window(app: &mut ShellApp, renderer: &mut Renderer, hub: &mut Hub) -> Result<(), String> {
    let mut snapshot = InputSnapshot::default();
    let mut view = HubView::default();
    // The editor room, attached ONCE at the first project screen —
    // the same reference content for every project, so a later
    // assetless project reuses the live attach (the crate's
    // per-project translation rides the frame's world layer
    // instead). The m3r lit-material integration (the owner's
    // §3.1 decided ruling, the 2026-12-01 directive §2a): the room
    // attaches as its [`engine_renderer::SceneDescription`] through
    // `attach_scene` — the ADMITTED LIT-TEXTURED `LitVertex` route
    // — and every project-screen frame declares the dry lit scene
    // half (the day-preset light; see `viewport::project_submission`).
    // The mesh and the concrete albedo upload ONCE at this attach,
    // retained through swapchain/pipeline replacement, and the
    // crate still rides the per-frame world layer — BOTH halves
    // draw on the one frame (the frame recorder's dynamic-region
    // draw on scene-backed frames, `engine_renderer`'s
    // `vulkan::frame`). M5 (the m5c lane): when a project's scene
    // references imported static meshes, the handle below moves to
    // the PLACED COMPOSITION — the room merged with the meshes,
    // attached through `attach_program` (one scene per renderer;
    // the editor's dry frame runs none of the scene-binding
    // families, so the swappable replacement shape holds) — and
    // the crate's world layer empties (the crate-mesh replacement).
    let mut room: Option<engine_renderer::SceneHandle> = None;
    // M5: the program form the live attach holds — the dedup base
    // for the screen's compositions (an assetless project's room
    // form is byte-equal across projects, so the m3r
    // once-per-renderer reuse holds through the equality; a placed
    // composition attaches at its staleness events only).
    let mut attached: Option<SceneProgram> = None;
    // The project screen's crate, rebuilt when the view redraws or
    // the edit machine's working translation moves — live through a
    // drag, restored by a cancel, kept by a save (the interactive
    // gizmo; the terminal scaffold remains the headless route).
    // During play the crate is CONSTANT (the session derives from
    // the working translation at play-start and the machine is
    // frozen — authored data is immutable during play), so the
    // playing frame's rebuilds below reuse these bytes untouched.
    let mut crate_vertices = Vec::<SceneVertex>::new();
    // The M4 playing frame's world layer — the constant crate plus
    // the per-frame third-person player proxy, composed into ONE
    // retained buffer (the F-02 capacity-reuse discipline; cleared
    // and refilled every playing frame, never grown warm).
    let mut play_world = Vec::<SceneVertex>::new();
    // The play session's frame timing: the fixed-step movement clock
    // advances on the full raw frame interval (the demos' discipline
    // — rendering never gates the tick; minimized periods accrue).
    let mut timing = crate::frame_timing::FrameTiming::new();
    // The relative-mouse capture follows the play session (mouse
    // look while playing; the editor's pointer when not).
    let mut captured = false;
    let text_input = app.window().subsystem().text_input();
    let clipboard = app.window().subsystem().clipboard();
    let clipboard_text = || {
        clipboard
            .clipboard_text()
            .map_err(|error| error.to_string())
    };
    let window = app.window_id();
    let sdl_window = app.window().clone();
    let read_content_scale = || {
        // SDL's display scale includes drawable density. Layout already
        // applies that density when it converts points to pixels.
        let scale = sdl_window.display_scale() / sdl_window.pixel_density();
        if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        }
    };
    let mut geometry = Geometry {
        extent: app.window().size_in_pixels(),
        logical: app.window_size(),
        content_scale: read_content_scale(),
    };
    let mut editor_input = EditorInput::default();
    let frame_interval = Duration::from_secs_f64(1.0 / f64::from(FRAME_RATE));
    let mut picker: Option<Receiver<engine_shell::dialog::PathSelection>> = None;
    let mut quit_requested = false;
    while !hub.quit {
        let target = Instant::now() + frame_interval;
        let frame_start = Instant::now();
        editor_input.begin(hub);
        let browse_open = picker.is_some();
        app.frame_into_with_events(&mut snapshot, |event, input| {
            if matches!(
                event,
                Event::Display { .. } | Event::Window { .. } | Event::Unknown { .. }
            ) {
                let content_scale = read_content_scale();
                editor_input.redraw |= content_scale != geometry.content_scale;
                geometry.content_scale = content_scale;
            }
            if event.get_window_id() == Some(window) && !hub.quit && !input.quit_requested() {
                // The focus-owner re-assert rides every event through
                // route_event, picker or not; only the router half is
                // gated while a native dialog owns input.
                geometry = editor_input.route_event(
                    event,
                    input,
                    geometry,
                    hub,
                    &clipboard_text,
                    browse_open,
                );
            }
        });
        quit_requested |= snapshot.quit_requested;
        let picker_finished = if let Some(receiver) = picker.as_ref() {
            let selection = match receiver.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Disconnected) => {
                    Err("The file browser closed unexpectedly.".to_owned())
                }
                Err(TryRecvError::Empty) => {
                    if quit_requested {
                        break;
                    }
                    pace_until(target);
                    continue;
                }
            };
            picker = None;
            hub.finish_browse(selection);
            true
        } else {
            false
        };
        if hub.quit || quit_requested {
            break;
        }
        if std::mem::take(&mut hub.browse_requested)
            && let Some((kind, directory)) = hub.browse_dialog()
        {
            // Picker input belongs to the native dialog until its reply.
            picker = Some(app.show_path_dialog(kind, directory));
            continue;
        }
        let wants_text = hub.path_focused() || hub.inspector_active();
        match (wants_text, text_input.is_active(app.window())) {
            (true, false) => text_input.start(app.window()),
            (false, true) => text_input.stop(app.window()),
            _ => {}
        }
        let extent = app.window().size_in_pixels();
        let live_geometry = Geometry {
            extent,
            logical: app.window_size(),
            content_scale: read_content_scale(),
        };
        let redraw = picker_finished
            || editor_input.redraw
            || view.extent != extent
            || live_geometry != geometry;
        geometry = live_geometry;
        let layout = geometry.layout();
        let translation_moved = editor_input.moved;
        let project_screen = matches!(hub.screen, Screen::Project(_));
        let playing = hub.playing();
        let split = timing.begin_frame(frame_start, !snapshot.window_minimized);
        if let Screen::Project(state) = &mut hub.screen
            && let Some(play) = state.play.as_mut()
        {
            let mapped = crate::player_demo::map_intent(&snapshot, app.is_held(Keycode::LShift));
            if snapshot.focus_lost || snapshot.window_minimized {
                play.clear_pending_input();
            }
            if mapped.toggle_camera {
                play.toggle_camera();
            }
            play.frame(split.sim_advance, mapped.intent);
        }
        // While paused the pointer can operate the visible preview controls.
        let capture = hub.play_running();
        if capture != captured {
            app.set_relative_mouse(capture);
            captured = capture;
        }
        if snapshot.window_minimized || extent.0 == 0 || extent.1 == 0 {
            // Preserve pending visual updates through any number of minimized polls.
            if redraw {
                view.extent = (0, 0);
            }
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        if project_screen && room.is_none() {
            room = Some(
                renderer
                    .attach_scene(viewport::room_description())
                    .map_err(|error| format!("Attach the editor room. {error}"))?,
            );
            attached = Some(viewport::room_description().into_program());
        }
        // M5: the placed composition — the screen offers a program
        // exactly when its composition moved past the live attach
        // (open, import, a committed edit, an undo/redo restore):
        // event frequency, never per frame (the resident
        // upload-once discipline holds — the mesh's bytes ride the
        // attach, and the per-frame world layer drops to empty
        // while placed). A compose refusal (a missing or corrupt
        // asset, a source that no longer parses) surfaces through
        // the error line with the crate-mesh fallback rendered.
        if project_screen && let Screen::Project(state) = &mut hub.screen {
            if let Some(program) = state.composed_program()
                && attached.as_ref() != Some(&program)
            {
                room = Some(
                    renderer
                        .attach_program(program.clone())
                        .map_err(|error| format!("Attach the placed mesh. {error}"))?,
                );
                attached = Some(program);
            }
            if let Some(error) = state.take_refusal() {
                hub.error = Some(error);
            }
        }
        if redraw || translation_moved || playing {
            view.build(layout, hub);
            // M4: the readout is LIVE while playing — the tick
            // counter and the player state change every frame, so
            // playing frames always rebuild the HUD (the crate's
            // own layer is constant during play — see below).
        }
        if redraw || translation_moved {
            // The crate re-emits at the edit machine's WORKING
            // translation (m2a's per-frame authoring rule): a drag
            // moves it live, a cancel restores it, a save keeps it.
            // Rebuilds ride redraw OR a moved translation — a drag
            // frame can carry no hub-mapped event at all (motion
            // is pointer-position state, not a HubInput). During
            // play neither fires (the machine is frozen), so the
            // crate's layer keeps the bytes it had at play-start —
            // the derived translation, exactly what the session
            // collides. M5 (the crate-mesh replacement): while a
            // placed composition holds at the working translation
            // the layer EMPTIES (the imported mesh renders in the
            // attached scene instead); the box returns as the
            // live edit GIZMO while the working translation is
            // ahead of the composition (the drag's visible, pickable
            // target — the mesh re-attaches at the commit) and as
            // the FALLBACK while no composition holds (the
            // un-replaced crate-mesh path, or a refused compose).
            crate_vertices = if let Screen::Project(state) = &hub.screen {
                if state.crate_gizmo() {
                    viewport::crate_world_vertices(state.edit.translation())
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };
        }
        let submission = if playing {
            // M4 — one playing frame's submission: the world layer
            // composes the constant crate plus the per-frame
            // third-person player proxy (from the SAME presented
            // read as the camera, E9's body-proxy rule) into the
            // one retained buffer.
            let Screen::Project(state) = &hub.screen else {
                unreachable!("playing implies the project screen")
            };
            let play = state.play.as_ref().expect("playing implies the session");
            play_world.clear();
            play_world.extend_from_slice(&crate_vertices);
            if play.third_person() {
                let presented = play.presented();
                let config = play.config();
                engine_renderer::scene::push_box(
                    &mut play_world,
                    [
                        presented.position[0] - config.radius,
                        presented.position[1],
                        presented.position[2] - config.radius,
                    ],
                    config.radius * 2.0,
                    config.height,
                    PLAYER_PROXY_COLOR,
                );
            }
            let aspect = extent.0 as f32 / extent.1 as f32;
            play_submission(aspect, extent, &play_world, &view.vertices, play)
        } else if project_screen {
            let aspect = extent.0 as f32 / extent.1 as f32;
            viewport::project_submission(aspect, extent, &crate_vertices, &view.vertices)
        } else {
            FrameSubmission {
                camera: FrameCamera {
                    view_proj: [
                        [1.0, 0.0, 0.0, 0.0],
                        [0.0, 1.0, 0.0, 0.0],
                        [0.0, 0.0, 1.0, 0.0],
                        [0.0, 0.0, 0.0, 1.0],
                    ],
                    eye: [0.0; 3],
                },
                output: OutputTarget {
                    window_size: extent,
                },
                layers: DynamicLayers {
                    hud: &view.vertices,
                    ..Default::default()
                },
                scene: None,
            }
        };
        let frame = renderer
            .submit_frame(submission)
            .map_err(|error| format!("Render project hub. {error}"))?;
        if !frame.presented && !frame.deferred && !frame.present_out_of_date {
            return Err(format!("Project hub presentation failed. {frame:?}"));
        }
        pace_until(target);
    }
    Ok(())
}

/// The playing frame's player-proxy color — the demos' own
/// player-proxy convention (`player_demo`'s third-person body box).
const PLAYER_PROXY_COLOR: [f32; 3] = [0.20, 0.80, 0.35];
