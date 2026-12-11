//! The hub's window run loop — shell/renderer integration, the
//! raw-event → `HubInput` mapping, and frame pacing. Moved verbatim
//! from `hub.rs` by the dec2 C4 hub split (the #167 crossing
//! template); the parent re-exports `run_hub`, so every historical
//! `app::hub::run_hub` consumer path is unchanged.

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use engine_renderer::scene::SceneVertex;
use engine_renderer::{
    DemoScenePreference, DynamicLayers, FrameCamera, FrameSubmission, OutputTarget, RenderConfig,
    Renderer, SceneProgram,
};
use engine_shell::{
    DriverPreference, Event, InputSnapshot, KeyModifiers, Keycode, MouseButton, ShellApp,
    ShellConfig, WindowEvent, pace_until,
};

use super::edit;
use super::inspector;
use super::view::{HubView, Layout, MENU_SIZE};
use super::viewport;
use super::{Hub, PreferencesStore, ProjectPress, Screen, play_submission};

const FRAME_RATE: u32 = 60;

enum HubInput {
    Key {
        key: Keycode,
        shortcut: bool,
        repeat: bool,
    },
    Text(String),
    Pointer {
        down: bool,
        position: [f32; 2],
    },
    FocusLost,
}

impl HubInput {
    fn from_event(event: &Event, window: u32) -> Option<Self> {
        if event.get_window_id() != Some(window) {
            return None;
        }
        match event {
            Event::KeyDown {
                keycode: Some(key),
                keymod,
                repeat,
                ..
            } => {
                let shortcut = keymod.intersects(
                    KeyModifiers::LCTRLMOD
                        | KeyModifiers::RCTRLMOD
                        | KeyModifiers::LGUIMOD
                        | KeyModifiers::RGUIMOD,
                ) && !keymod
                    .intersects(KeyModifiers::LALTMOD | KeyModifiers::RALTMOD);
                Some(Self::Key {
                    key: *key,
                    shortcut,
                    repeat: *repeat,
                })
            }
            Event::TextInput { text, .. } => Some(Self::Text(text.clone())),
            Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x,
                y,
                ..
            }
            | Event::MouseButtonUp {
                mouse_btn: MouseButton::Left,
                x,
                y,
                ..
            } => Some(Self::Pointer {
                down: matches!(event, Event::MouseButtonDown { .. }),
                position: [*x, *y],
            }),
            Event::Window {
                win_event: WindowEvent::FocusLost | WindowEvent::Minimized,
                ..
            } => Some(Self::FocusLost),
            _ => None,
        }
    }
}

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
    let mut events = Vec::new();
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
    let mut playing_before = false;
    let text_input = app.window().subsystem().text_input();
    let window = app.window_id();
    let frame_interval = Duration::from_secs_f64(1.0 / f64::from(FRAME_RATE));
    let mut picker: Option<Receiver<engine_shell::dialog::PathSelection>> = None;
    let mut quit_requested = false;
    while !hub.quit {
        let target = Instant::now() + frame_interval;
        let frame_start = Instant::now();
        // The probe's geometry is the frame-start geometry (the
        // replay below re-reads the live extent/logical after the
        // poll, exactly as before this lane).
        let probe_extent = app.window().size_in_pixels();
        let probe_logical = app.window_size();
        // FA-18: the project screen re-asserts the viewport after a
        // focus reset, so the shell records that owner on edges that
        // follow a reset in the SAME poll — the owner a later poll
        // would carry once the re-assert has run.
        app.set_focus_restore_owner(if matches!(hub.screen, Screen::Project(_)) {
            Some(edit::VIEWPORT)
        } else {
            None
        });
        // FA-18: the shell cannot know whether a press would begin a
        // drag (it has no scene or camera), so the editor replays the
        // poll's edges into a SHADOW edit machine per event and arms
        // the shell's prospective-drag state from what the real
        // replay will do. The next event's cancel cause therefore
        // sees exactly the pending state a later poll would have —
        // one-poll and split-poll streams agree even for presses the
        // hub will ignore.
        let mut probe = match &hub.screen {
            Screen::Project(state) if picker.is_none() => {
                let mut probe = state.edit.clone();
                probe.begin_probe_frame();
                Some(probe)
            }
            _ => None,
        };
        let mut probe_seen = 0usize;
        let mut hud_press_edges: Vec<usize> = Vec::new();
        let probe_layout = Layout::new(probe_extent);
        app.frame_into_with_events(&mut snapshot, |event, input| {
            // The HUD-consumed press shape the run loop filters from
            // the edit machine's view (the never-fight pointer
            // half). The probe must ignore the same press, or a
            // HUD-only click would arm a phantom prospective drag.
            let hud_consumed = match event {
                Event::MouseButtonDown {
                    mouse_btn: MouseButton::Left,
                    x,
                    y,
                    ..
                } => {
                    let position = [*x, *y];
                    probe_layout
                        .button_at(&*hub, probe_logical, position)
                        .is_some()
                        || matches!(
                            &hub.screen,
                            Screen::Project(state) if state.import.is_some()
                        )
                        || (matches!(hub.screen, Screen::Project(_))
                            && probe_layout.over_project_panels(probe_logical, position))
                }
                _ => false,
            };
            events.extend(HubInput::from_event(event, window));
            if let Some(probe) = probe.as_mut() {
                let post_poll_owner = Some(input.focus_owner().unwrap_or(edit::VIEWPORT));
                let new_len = {
                    let all = input.input_edges();
                    if hud_consumed {
                        // The press edge is the last one this event
                        // appended; the edit replay drops exactly the
                        // HUD-consumed presses, not every press in
                        // the poll (the partition-independent form).
                        if let Some(last) = all.len().checked_sub(1) {
                            hud_press_edges.push(last);
                        }
                    } else {
                        probe.probe_edges(
                            &all[probe_seen..],
                            post_poll_owner,
                            probe_extent,
                            probe_logical,
                        );
                    }
                    all.len()
                };
                input.set_prospective_drag(probe.drag_in_flight());
                probe_seen = new_len;
            }
        });
        quit_requested |= snapshot.quit_requested;
        // Keep pumping SDL (including portal callbacks) while the native
        // window owns input. Its closing click or Enter must not confirm
        // the underlying form. Keep the parent alive through completion.
        // (F2, review 2026-12-10) Quit wins over the wait: check BEFORE
        // pacing so a hidden or stuck native dialog can never make the
        // app unexitable — dropping the receiver is safe (the callback's
        // send then fails harmlessly into a closed channel).
        let picker_finished = if let Some(receiver) = picker.as_ref() {
            events.clear();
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
        if quit_requested {
            break;
        }
        // The live geometry for this frame's replay and rendering
        // (re-read after the poll, as before this lane).
        let extent = app.window().size_in_pixels();
        let logical = app.window_size();
        let layout = Layout::new(extent);
        let redraw = picker_finished || !events.is_empty() || view.extent != extent;
        // M3: the probe above records which press edges were
        // HUD-consumed (button, outliner row, inspector field or
        // panel) — those edges are dropped from the machine's view
        // of the snapshot (the never-fight contract's pointer half:
        // the viewport never picks through a panel; RELEASES are
        // never dropped — a drag's button-up commits wherever the
        // pointer is, the m2c beyond-viewport discipline).
        for event in events.drain(..) {
            match event {
                HubInput::Key {
                    key,
                    shortcut,
                    repeat,
                } => hub.key(key, shortcut, repeat, app),
                HubInput::Text(text) => hub.text(&text),
                HubInput::FocusLost => {
                    hub.pressed = None;
                    // M3: focus loss abandons an in-flight inspector
                    // entry with the m2b edge (the shell already
                    // cancelled the pending interaction and cleared
                    // ownership; the state entry dies with it —
                    // nothing in flight survives a focus change).
                    // M4: a live play session discards its
                    // unconsumed input with the same discipline (the
                    // driver's pending look/jump never bursts on
                    // refocus).
                    if let Screen::Project(state) = &mut hub.screen {
                        state.inspector.end();
                        if let Some(play) = state.play.as_mut() {
                            play.clear_pending_input();
                        }
                    }
                }
                HubInput::Pointer { down, position } => {
                    if down && matches!(hub.screen, Screen::Project(_)) {
                        // The layout's hit tests at the press (the
                        // view owns the geometry; the hub decides).
                        // The group hit test rides beside the field
                        // and row tests (the ladder's step 2: the
                        // inspector's selector slots).
                        let field = layout.inspector_field_at(logical, position);
                        let row = layout.outliner_row_at(logical, position);
                        let group = layout.inspector_group_at(logical, position);
                        match hub.project_press(field, row, group) {
                            ProjectPress::BeginEntry => {
                                app.set_focus_owner(Some(inspector::INSPECTOR));
                                // The owner's own pending entry
                                // persists across a field switch
                                // (the token is per-consumer); a
                                // fresh begin succeeds, a switch
                                // keeps the existing one.
                                app.begin_interaction(inspector::INSPECTOR);
                            }
                            ProjectPress::EndEntry => {
                                app.set_focus_owner(Some(edit::VIEWPORT));
                            }
                            ProjectPress::Hud | ProjectPress::Viewport => {}
                        }
                    }
                    let button = layout.button_at(hub, logical, position);
                    if down {
                        hub.pressed = button;
                    } else if let Some(pressed) = hub.pressed.take()
                        && Some(pressed) == button
                    {
                        hub.apply(pressed);
                    }
                }
            }
            if std::mem::take(&mut hub.browse_requested)
                && let Some((kind, directory)) = hub.browse_dialog()
            {
                picker = Some(app.show_path_dialog(kind, directory));
                break;
            }
            if hub.quit {
                break;
            }
            let has_text_field = matches!(hub.screen, Screen::Path { .. } | Screen::Settings(_))
                || matches!(
                    &hub.screen,
                    Screen::Project(state)
                        if state.inspector.is_active() || state.import.is_some()
                );
            match (has_text_field, text_input.is_active(app.window())) {
                (true, false) => text_input.start(app.window()),
                (false, true) => text_input.stop(app.window()),
                _ => {}
            }
        }
        if hub.quit {
            break;
        }
        if picker.is_some() {
            // Keep the parent alive and pumping events until the dialog replies.
            continue;
        }
        // M2 stage C + M3: on the project screen the viewport owns
        // keyboard/text focus — but the re-assert now respects the
        // INSPECTOR's active ownership (an entry holds focus until
        // it commits or cancels) and reads the LIVE token, not the
        // polled snapshot (this frame's events may have transferred
        // ownership already — reading the stale snapshot would
        // displace a just-begun entry the same frame it began).
        // Only an EMPTY slot (focus loss or minimization cleared
        // it) re-asserts the viewport. Leaving the project screen
        // releases ownership — the viewport's or the inspector's —
        // abandoning any in-flight drag or entry with exactly one
        // cancel edge.
        let project_screen = matches!(hub.screen, Screen::Project(_));
        if project_screen {
            if app.focus_owner().is_none() {
                app.set_focus_owner(Some(edit::VIEWPORT));
            }
        } else if app.focus_owner().is_some() {
            app.set_focus_owner(None);
        }
        // FA-18: the edit replay judges a press AFTER a same-poll
        // focus reset by the owner the project screen just
        // re-established — the owner a later poll would carry. The
        // field is set for every frame (the shell leaves it None);
        // the edit machine consults it only after a FocusLost edge.
        snapshot.focus_owner_after_poll = app.focus_owner();
        // The edit machine steps even on minimized frames: the
        // cancel edge is per-poll and must never be missed (a
        // minimized window cancels the drag through the same edge).
        // A HUD-consumed press is dropped from the machine's view
        // of the snapshot (the pointer arbitration above).
        // M4: while a play session is live the machine is FROZEN —
        // the play surface owns the frame (the loop's play branch
        // below), and the machine's whole state holds verbatim until
        // the session stops.
        let mut translation_moved = false;
        let owned_view;
        let machine_snapshot = if hud_press_edges.is_empty() {
            &snapshot
        } else {
            owned_view = {
                let mut view = snapshot.clone();
                // The HUD-consumed presses are dropped from the
                // edit machine's view, one edge at a time — a
                // non-HUD press in the same poll keeps its drag
                // (the partition-independent form of the
                // never-fight pointer rule). The raw snapshot keeps
                // every edge (the shell's ordered stream).
                let mut index = 0usize;
                view.input_edges.retain(|edge| {
                    let keep = !(matches!(edge, engine_shell::InputEdge::Press { .. })
                        && hud_press_edges.contains(&index));
                    index += 1;
                    keep
                });
                // The legacy fallback must not resurrect a dropped
                // HUD press if it was the poll's only edge.
                view.mouse_pressed.clear();
                view
            };
            &owned_view
        };
        let playing = hub.playing();
        let split = timing.begin_frame(frame_start, !snapshot.window_minimized);
        if project_screen && let Screen::Project(state) = &mut hub.screen {
            if let Some(play) = state.play.as_mut() {
                // M4 — one playing frame, the demos' own discipline:
                // the shell snapshot maps onto the movement intent
                // (focus loss and minimization neutralize it), the
                // camera toggle takes E9's snap rule, focus loss and
                // the persistent minimized state discard unconsumed
                // input, and the fixed-step clock advances on the
                // FULL raw interval — minimized playing frames keep
                // their tick obligation exactly like the demos'.
                let mapped =
                    crate::player_demo::map_intent(&snapshot, app.is_held(Keycode::LShift));
                if snapshot.focus_lost || snapshot.window_minimized {
                    play.clear_pending_input();
                }
                if mapped.toggle_camera {
                    play.toggle_camera();
                }
                play.frame(split.sim_advance, mapped.intent);
            } else {
                let outcome = state.step_edit(machine_snapshot, extent, logical);
                translation_moved = outcome.translation_moved;
                for drive in &outcome.drives {
                    match drive {
                        edit::InteractionDrive::Begin => {
                            app.begin_interaction(edit::VIEWPORT);
                        }
                        edit::InteractionDrive::End => {
                            app.end_interaction(edit::VIEWPORT);
                        }
                    }
                }
            }
        }
        // The relative-mouse capture follows the play session's
        // transitions (mouse look while playing; the editor's
        // pointer when not — the shell's look deltas are collected
        // only while captured).
        if playing != playing_before {
            app.set_relative_mouse(playing);
            playing_before = playing;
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
