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
use super::{Hub, PreferencesStore, Screen, play_submission, push_play_crate};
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

pub(super) fn update_scene(
    state: &mut super::ProjectScreen,
    attached: &mut Option<SceneProgram>,
    attach: impl FnOnce(SceneProgram) -> Result<(), String>,
) -> Result<(), String> {
    if let Some(program) = state.composed_program()
        && attached.as_ref() != Some(&program)
    {
        attach(program.clone())?;
        *attached = Some(program);
    }
    Ok(())
}

fn run_window(app: &mut ShellApp, renderer: &mut Renderer, hub: &mut Hub) -> Result<(), String> {
    let mut snapshot = InputSnapshot::default();
    let mut view = HubView::default();
    // Keeps the last successfully attached scene across project switches.
    let mut attached: Option<SceneProgram> = None;
    // The project screen's crate, rebuilt when the view redraws or
    // the edit machine's working translation moves — live through a
    // drag, restored by a cancel, kept by a save (the interactive
    // gizmo; the terminal scaffold remains the headless route).
    // This is the EDITING frame's crate: the play session derives
    // its own dynamic body from the working translation at
    // play-start (the machine is frozen — authored data is
    // immutable during play), and the playing frame reads THAT
    // body's live box through `play_world` below, never these bytes.
    let mut crate_vertices = Vec::<SceneVertex>::new();
    // The M4 playing frame's world layer — the session's DYNAMIC
    // crate box (the fallback box, at the body's current read) plus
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
        if let Screen::Project(state) = &mut hub.screen {
            update_scene(state, &mut attached, |program| {
                renderer
                    .attach_program(program)
                    .map_err(|error| format!("Attach the editor scene. {error}"))?;
                Ok(())
            })?;
            if let Some(error) = state.take_refusal() {
                hub.error = Some(error);
            }
        }
        if redraw || translation_moved || playing {
            view.build(layout, hub);
            // M4: the readout is LIVE while playing — the tick
            // counter, the player state, and the dynamic crate's box
            // change as ticks execute, so playing frames always
            // rebuild the HUD and the play world below.
        }
        if redraw || translation_moved {
            // The EDITING frame's world layer re-emits EVERY
            // authored object's box — the multi-object visible
            // representation (Phase 1's authoring arc): one
            // 36-vertex crate box per object at its current
            // translation, the HELD object's at its WORKING pose
            // (m2a's per-frame authoring rule: a drag moves it
            // live, a cancel restores it, a save keeps it). The M5
            // mesh-replacement law rides the composition's anchor:
            // while a placed composition holds AT the first
            // object's current translation, THAT object's box
            // suppresses (its imported mesh renders in the attached
            // scene instead); every other object's box always
            // renders. Rebuilds ride redraw OR a moved translation
            // — a drag frame can carry no hub-mapped event at all
            // (motion is pointer-position state, not a HubInput).
            // The PLAYING frame never reads these bytes: it composes
            // the session's dynamic crate box below.
            if let Screen::Project(state) = &hub.screen {
                // The per-object box-suppression (the M5
                // mesh-replacement law's Phase-1 form): an object's
                // box hides while its placed mesh holds at its
                // CURRENT pose; the selected object's box highlights
                // (the chrome accent — the pick's visible
                // representation).
                let held = state.edit.held();
                let working = state.edit.translation();
                let selected = state.outliner.selected();
                let objects = state.service.objects();
                let holds = |id: u64| {
                    state
                        .current_translation(id)
                        .is_some_and(|pose| state.placement_holds(id, pose))
                };
                viewport::rebuild_objects_world_vertices(
                    &mut crate_vertices,
                    objects,
                    held,
                    working,
                    selected,
                    &holds,
                );
            } else {
                crate_vertices.clear();
            }
        }
        let submission = if playing {
            // M4/R4-1c — one playing frame's submission: the world
            // layer composes the DYNAMIC crate box — the session
            // body's CURRENT translation (the fallback box reads
            // the same seam the player's mirror does, so the
            // rendered crate is exactly the crate the solver and
            // the player collide), while no placed composition
            // holds — plus the per-frame third-person player proxy
            // (from the SAME presented read as the camera, E9's
            // body-proxy rule) into the one retained buffer. A
            // placed M5 mesh renders from the attached authored
            // scene at its authored transform; composing that mesh
            // with the play-time body transform is the recorded
            // renderer-contract follow-up (the fallback box is this
            // rung's visible dynamic crate).
            let Screen::Project(state) = &hub.screen else {
                unreachable!("playing implies the project screen")
            };
            let play = state.play.as_ref().expect("playing implies the session");
            push_play_crate(&mut play_world, state, play);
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
