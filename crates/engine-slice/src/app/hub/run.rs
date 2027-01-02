//! The desktop editor window integrates ordered input, native dialogs, and rendering.

mod editor_input;

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use engine_renderer::scene::SceneVertex;
use engine_renderer::{
    DemoScenePreference, DynamicLayers, FrameCamera, FrameSubmission, OutputTarget, RenderConfig,
    Renderer, SceneBounds, SceneProgram,
};
use engine_shell::input::{CaptureTransition, RelativeCapture};
use engine_shell::{
    DriverPreference, Event, InputSnapshot, InputState, KeyModifiers, Keycode, MouseButton,
    ShellApp, ShellConfig, WindowEvent, pace_until,
};

use crate::app::edit;
use crate::app::nav::{EditorNav, NavCamera, NavGates};

use super::composition::{object_references, read_placed_mesh, static_mesh_references};
use super::gizmo;
use super::view::{HubView, Layout, MENU_SIZE};
use super::viewport;
use super::{Hub, PreferencesStore, ProjectScreen, Screen, play_submission, push_play_crate};
use editor_input::{EditorInput, Geometry};

const FRAME_RATE: u32 = 60;

/// The run loop's input composition (NAV-3): the editor input
/// router and the viewport's navigation state machine in one
/// frame-scoped owner, so the battery drives EXACTLY the
/// composition the window loop drives. The navigation state lives
/// HERE — never inside the play session, never inside the project
/// screen — which is the authoring-preservation law by construction:
/// play, pause, and stop cannot touch what they cannot reach, and
/// the playing frames read the SESSION camera alone
/// ([`play_submission`] takes no camera argument — the
/// independent-cameras law's structural half). A project (re)open
/// resets the camera to the layout default (every project starts
/// framed at the authored view).
#[derive(Default)]
struct NavRouter {
    editor_input: EditorInput,
    nav: EditorNav,
    capture: RelativeCapture,
    // The two snapshot focus edges cannot say which arrived last.
    window_unfocused: bool,
    /// The project-screen transition tracker (the reset-on-open
    /// rule's own state — see [`Self::observe_screen`]).
    was_project: bool,
}

impl NavRouter {
    fn update_capture(
        &mut self,
        hub: &Hub,
        snapshot: &InputSnapshot,
        picker_open: bool,
    ) -> CaptureTransition {
        let active = hub.play_running()
            && !hub.quit
            && !snapshot.quit_requested
            && !picker_open
            && !hub.browse_requested;
        self.capture
            .update(active, !self.window_unfocused, snapshot)
    }

    /// One frame's input batch begins (the editor router's own
    /// begin, unchanged).
    fn begin(&mut self, hub: &mut Hub) {
        self.editor_input.begin(hub);
    }

    /// Marks a redraw (the loop's scale-change observation — the
    /// editor router's own flag through the wrapper).
    fn note_redraw(&mut self) {
        self.editor_input.redraw = true;
    }

    /// The editor router's redraw flag.
    fn redraw(&self) -> bool {
        self.editor_input.redraw
    }

    /// The editor router's working-translation movement flag.
    fn translation_moved(&self) -> bool {
        self.editor_input.moved
    }

    /// Takes the navigation decision's refusal, if the last
    /// gesture's correction path should surface.
    fn take_nav_refusal(&mut self) -> Option<&'static str> {
        self.nav.take_refusal()
    }

    /// The loop's per-frame screen observation: the project-screen
    /// TRANSITION resets the navigation camera (every project
    /// starts framed at the layout view — a close followed by a
    /// reopen included; staying on the project screen through play,
    /// pause, and stop never fires it, which is the
    /// authoring-preservation law's other half).
    fn observe_screen(&mut self, hub: &Hub) {
        let project = matches!(hub.screen, Screen::Project(_));
        if project && !self.was_project {
            self.nav.reset();
        }
        self.was_project = project;
    }

    /// The current navigation camera (the submission renders through
    /// it; the default is the layout camera, bit-identical).
    fn nav_camera(&self) -> NavCamera {
        self.nav.camera()
    }

    /// One event at the run loop's closure position — the NAV-3
    /// composition: the navigation decision FIRST (the camera moves
    /// at the event's own position), the camera push to the edit
    /// machine at that same position (the pick follows the
    /// navigated pose exactly as rendering does, event-ordered),
    /// then the editor router's own routing unchanged. The push
    /// rides every event the machine could pick through; a
    /// navigation gesture's pointer ownership rides beside it, so
    /// the machine's press refuses while a gesture is live (the
    /// never-fight contract's navigation half).
    fn route(
        &mut self,
        event: &Event,
        input: &mut InputState,
        geometry: Geometry,
        hub: &mut Hub,
        clipboard_text: &impl Fn() -> Result<String, String>,
        picker_open: bool,
    ) -> Geometry {
        if let Event::Window { win_event, .. } = event {
            match win_event {
                WindowEvent::FocusLost => self.window_unfocused = true,
                WindowEvent::FocusGained => self.window_unfocused = false,
                _ => {}
            }
        }
        self.nav.observe(
            event,
            &Self::gates(event, input, geometry, hub, picker_open),
        );
        if let Screen::Project(state) = &mut hub.screen {
            state
                .edit
                .set_view_camera(self.nav.camera(), self.nav.gesture_active());
        }
        self.editor_input
            .route_event(event, input, geometry, hub, clipboard_text, picker_open)
    }

    /// The never-fight summary for one event: the hub's channel
    /// states read out where the router sits, the press's chrome
    /// hit-test, the effective viewport ownership (the live owner,
    /// or the owner the editor router's per-event re-assert
    /// establishes after a focus reset — the re-assert runs inside
    /// `route_event` below, so a press at this position is judged by
    /// what it establishes, the same effective-owner rule the edit
    /// drag applies), and the frame-selected bounds for a fresh F
    /// press alone.
    fn gates(
        event: &Event,
        input: &InputState,
        geometry: Geometry,
        hub: &Hub,
        picker_open: bool,
    ) -> NavGates {
        let project = matches!(hub.screen, Screen::Project(_));
        let (play_live, modal_live, entry_live, drag_in_flight) = match &hub.screen {
            Screen::Project(state) => (
                state.play.is_some(),
                state.import.is_some() || state.bind.is_some(),
                state.inspector.is_active(),
                state.edit.drag_in_flight(),
            ),
            _ => (false, false, false, false),
        };
        let viewport_owned = input.focus_owner() == Some(edit::VIEWPORT)
            || (input.focus_owner().is_none() && project && !picker_open);
        // The chrome hit-test for the POINTER gestures the router
        // feeds: the middle press at its press position, the WHEEL at
        // its own cursor position (the pr288 MEDIUM — the wheel is
        // pointer input over chrome like any press; a panel's region
        // owns it).
        let over_chrome = match event {
            Event::MouseButtonDown {
                mouse_btn: MouseButton::Middle,
                x,
                y,
                ..
            } => geometry.layout().chrome_at(hub, geometry.logical, [*x, *y]),
            Event::MouseWheel {
                mouse_x, mouse_y, ..
            } => geometry
                .layout()
                .chrome_at(hub, geometry.logical, [*mouse_x, *mouse_y]),
            _ => false,
        };
        let picker_live = picker_open || hub.browse_requested;
        // The frame-eligible PREFILTER (the pr288 LOW-2): the bounds
        // derivation runs only for a fresh F the channel summary
        // already reads as eligible — the plain-key check plus the
        // free channels; the DECISION stays nav.rs's `frame_free`
        // (which alone adds the live-gesture bit the router cannot
        // see — a prefilter-passing F under a live gesture computes
        // bounds and refuses, the documented residual waste).
        let frame_eligible = project
            && !play_live
            && !modal_live
            && !entry_live
            && !drag_in_flight
            && !picker_live
            && !keymod_holds_shortcuts(event);
        let selected_bounds = if let Event::KeyDown {
            keycode: Some(Keycode::F),
            repeat: false,
            ..
        } = event
            && frame_eligible
        {
            match &hub.screen {
                Screen::Project(state) => selected_world_bounds(state),
                _ => None,
            }
        } else {
            None
        };
        NavGates {
            project_screen: project,
            play_live,
            modal_live,
            entry_live,
            drag_in_flight,
            picker_live,
            over_chrome,
            viewport_owned,
            shift_held: input.is_held(Keycode::LShift) || input.is_held(Keycode::RShift),
            extent: geometry.extent,
            selected_bounds,
        }
    }
}

/// Whether a key event carries a shortcut modifier (the
/// frame-eligible prefilter's plain-key check — the same modifier
/// set nav.rs's `frame_free` refuses).
fn keymod_holds_shortcuts(event: &Event) -> bool {
    matches!(
        event,
        Event::KeyDown { keymod, .. } if keymod.intersects(
            KeyModifiers::LCTRLMOD
                | KeyModifiers::RCTRLMOD
                | KeyModifiers::LGUIMOD
                | KeyModifiers::RGUIMOD
                | KeyModifiers::LALTMOD
                | KeyModifiers::RALTMOD
                | KeyModifiers::LSHIFTMOD
                | KeyModifiers::RSHIFTMOD,
        )
    )
}

/// The frame-selected target's world bounds — the PICK-BOUNDS law:
/// what the frame shows is what the pick selects. A mesh-placed
/// object (its placement holding at its current pose — the
/// box-suppression condition the editing frame itself consults)
/// frames its MESH's world AABB, the visible extent the placement
/// renders (the composition's own bounds law: mesh bounds + the
/// placement translation); every other object frames its crate box
/// (the pick's own slab target). A refused mesh read falls back to
/// the box (the frame still serves the visible extent); `None` for
/// no selection or a stale id (the refusal names the correction
/// path).
fn selected_world_bounds(state: &ProjectScreen) -> Option<([f32; 3], [f32; 3])> {
    let id = state.outliner.selected()?;
    let translation = state.current_translation(id)?;
    let objects = state.service.objects();
    let held = state.edit.held();
    let working = state.edit.translation();
    if !state.placement_holds(id, translation) {
        return viewport::object_world_box(objects, held, working, state.edit.pending_poses(), id);
    }
    let object = objects.iter().find(|object| object.id == id)?;
    let mut bounds: Option<([f32; 3], [f32; 3])> = None;
    let references = object_references(&state.service, object);
    for reference in static_mesh_references(&references) {
        let Ok(mesh) = read_placed_mesh(&state.service, reference) else {
            continue;
        };
        let min = std::array::from_fn(|axis| mesh.bounds.min[axis] + translation[axis]);
        let max = std::array::from_fn(|axis| mesh.bounds.max[axis] + translation[axis]);
        bounds = Some(match bounds {
            None => (min, max),
            Some((mut low, mut high)) => {
                for axis in 0..3 {
                    low[axis] = low[axis].min(min[axis]);
                    high[axis] = high[axis].max(max[axis]);
                }
                (low, high)
            }
        });
    }
    bounds.or_else(|| {
        viewport::object_world_box(objects, held, working, state.edit.pending_poses(), id)
    })
}

/// Opens the desktop hub and closes the active campaign before returning.
pub fn run_hub() -> Result<(), String> {
    let shell = ShellConfig {
        title: "PostRust".to_owned(),
        width: MENU_SIZE.0,
        height: MENU_SIZE.1,
        target_fps: FRAME_RATE,
        driver: DriverPreference::Real,
    };
    let render = RenderConfig {
        demo_scene: DemoScenePreference::Omitted,
        ..Default::default()
    };
    let mut presentation = crate::presentation::Presentation::open_with_diagnostic(
        shell,
        render,
        |_| Ok(()),
        |error| format!("Open project hub renderer. {error}"),
    )?;
    let (app, renderer, _) = presentation.parts();
    let mut hub = Hub::new(PreferencesStore::local());
    let result = run_window(app, renderer, &mut hub);
    hub.finish_window(result)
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

/// The attached bounds expanded only by this frame's dynamic-world casters.
/// Strict comparisons keep empty and contained worlds bit-identical,
/// including signed-zero endpoints; foreground and HUD never participate.
fn preview_bounds(program: &SceneProgram, world: &[SceneVertex]) -> SceneBounds {
    let mut bounds = program.bounds;
    for vertex in world {
        for axis in 0..3 {
            if vertex.pos[axis] < bounds.min[axis] {
                bounds.min[axis] = vertex.pos[axis];
            }
            if vertex.pos[axis] > bounds.max[axis] {
                bounds.max[axis] = vertex.pos[axis];
            }
        }
    }
    bounds
}

/// Both edit and play use the attached bounds expanded by the current
/// dynamic world. The default dry frame stays identical until the author
/// requests a preview.
pub(super) fn preview_lighting(frame: &mut FrameSubmission<'_>, program: &SceneProgram) {
    let bounds = preview_bounds(program, frame.layers.world);
    if let Some(scene) = frame.scene.as_mut() {
        scene.shadows = Some(engine_renderer::ShadowFrame {
            bias: crate::lighting::SCENE_SHADOW_BIAS,
            bounds,
        });
    }
}

/// Audio receives edges after fixed stepping and never feeds the simulation.
pub(super) fn advance_play(
    play: &mut crate::app::play::PlaySession,
    elapsed: Duration,
    intent: engine_core::MoveIntent,
    audio: Option<&mut engine_shell::Audio>,
) {
    let before = play.pusher.as_ref().map_or(0, |p| p.impacts);
    play.frame(elapsed, intent);
    if let (Some(actor), Some(device)) = (&play.pusher, audio) {
        for _ in before..actor.impacts {
            device.play(engine_shell::Cue::Impact);
        }
    }
}

fn run_window(app: &mut ShellApp, renderer: &mut Renderer, hub: &mut Hub) -> Result<(), String> {
    let mut audio = None;
    let mut pose_scratch =
        engine_animation::gltf_skin::SkinEvalScratch::new(engine_animation::HUMANOID_JOINTS);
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
    let mut router = NavRouter {
        window_unfocused: !app.window().has_input_focus(),
        ..NavRouter::default()
    };
    let frame_interval = Duration::from_secs_f64(1.0 / f64::from(FRAME_RATE));
    let mut picker: Option<Receiver<engine_shell::dialog::PathSelection>> = None;
    let mut quit_requested = false;
    while !hub.quit {
        let target = Instant::now() + frame_interval;
        let frame_start = Instant::now();
        router.begin(hub);
        let browse_open = picker.is_some();
        app.frame_into_with_events(&mut snapshot, |event, input| {
            if matches!(
                event,
                Event::Display { .. } | Event::Window { .. } | Event::Unknown { .. }
            ) {
                let content_scale = read_content_scale();
                if content_scale != geometry.content_scale {
                    router.note_redraw();
                    geometry.content_scale = content_scale;
                }
            }
            if event.get_window_id() == Some(window) && !hub.quit && !input.quit_requested() {
                // The focus-owner re-assert rides every event through
                // route (the editor router's own head), picker or not;
                // only the router half is gated while a native dialog
                // owns input. NAV-3: the navigation decision and the
                // camera push ride the same event position FIRST —
                // see `NavRouter::route`.
                geometry = router.route(event, input, geometry, hub, &clipboard_text, browse_open);
            }
        });
        // Apply the final batch decision even on a picker or minimized frame.
        match router.update_capture(hub, &snapshot, browse_open) {
            CaptureTransition::Captured => app.set_relative_mouse(true),
            CaptureTransition::Released => app.set_relative_mouse(false),
            CaptureTransition::Unchanged => {}
        }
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
        // NAV-3: the screen observation resets the navigation camera
        // at every project (re)open (see `NavRouter::observe_screen`),
        // and the navigation decisions' refusals surface in the hub's
        // error line — the same place every other editor refusal
        // surfaces (the frame-selected correction path).
        router.observe_screen(hub);
        if let Some(text) = router.take_nav_refusal() {
            hub.error = Some(text.to_owned());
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
            || router.redraw()
            || view.extent != extent
            || live_geometry != geometry;
        geometry = live_geometry;
        let layout = geometry.layout();
        // (GIZMO-2's compose: the flag now covers the whole working
        // transform — the router's own accessor, its shape final,
        // keeps its name.)
        let transform_moved = router.translation_moved();
        let project_screen = matches!(hub.screen, Screen::Project(_));
        let playing = hub.playing();
        let split = timing.begin_frame(frame_start, !snapshot.window_minimized);
        if let Screen::Project(state) = &mut hub.screen
            && let Some(play) = state.play.as_mut()
        {
            let mapped = if snapshot.focus_lost
                || snapshot.minimized
                || router.window_unfocused
                || snapshot.window_minimized
            {
                play.clear_pending_input();
                crate::player_controls::MappedInput::default()
            } else {
                crate::player_controls::map_intent(&snapshot, app.is_held(Keycode::LShift))
            };
            if mapped.toggle_camera {
                play.toggle_camera();
            }
            if play.pusher.is_some() && audio.is_none() {
                let device = engine_shell::Audio::initialize(app.platform());
                if let engine_shell::AudioStatus::Silent { reason } = device.status() {
                    hub.error = Some(format!("Audio unavailable: {reason}"));
                }
                audio = Some(device);
            }
            advance_play(play, split.sim_advance, mapped.intent, audio.as_mut());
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
                    .release_preview_shadows()
                    .map_err(|error| format!("Release the previous preview. {error}"))?;
                renderer
                    .attach_program(program)
                    .map_err(|error| format!("Attach the editor scene. {error}"))?;
                Ok(())
            })?;
            if let Some(error) = state.take_refusal() {
                hub.error = Some(error);
            }
        }
        if redraw || transform_moved || playing {
            view.build(layout, hub);
            // M4: the readout is LIVE while playing — the tick
            // counter, the player state, and the dynamic crate's box
            // change as ticks execute, so playing frames always
            // rebuild the HUD and the play world below.
        }
        if redraw || transform_moved {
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
                        .composition
                        .player
                        .as_ref()
                        .is_some_and(|(player, _)| *player == id)
                        || state
                            .current_translation(id)
                            .is_some_and(|pose| state.placement_holds(id, pose))
                };
                viewport::rebuild_objects_world_vertices(
                    &mut crate_vertices,
                    objects,
                    held,
                    working,
                    state.edit.pending_poses(),
                    selected,
                    &holds,
                );
                // GIZMO-2: the selected object's gizmo renders on the
                // world layer beside its box — the visible, pickable
                // handle form for the current mode and frame (the
                // machine's working rotation drives the LOCAL
                // frame's basis, live through a rotation gesture —
                // the frame's own visible feedback). Hidden while a
                // play session or a modal form (import or bind) owns
                // the screen (the never-fight halves) and on the
                // grounded machine (nothing is selected to carry a
                // gizmo).
                if state.play.is_none()
                    && state.import.is_none()
                    && state.bind.is_none()
                    && state.edit.selected()
                    && !state.edit.grounded()
                    && let Some(world) = state.current_translation(state.edit.held())
                {
                    gizmo::push_gizmo(
                        &mut crate_vertices,
                        state.edit.gizmo_mode(),
                        &state.edit.gizmo_basis(),
                        gizmo::gizmo_pivot(world),
                        state.edit.drag_handle(),
                    );
                }
            } else {
                crate_vertices.clear();
            }
        }
        let mut submission = if playing {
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
            if play.third_person() && play.pusher.is_none() {
                let presented = play.presented();
                let config = play.config();
                engine_renderer::scene::push_box(
                    &mut play_world,
                    presented.position,
                    config.radius * 2.0,
                    config.height,
                    PLAYER_PROXY_COLOR,
                );
            }
            let aspect = extent.0 as f32 / extent.1 as f32;
            play_submission(aspect, extent, &play_world, &view.vertices, play)
        } else if project_screen {
            let aspect = extent.0 as f32 / extent.1 as f32;
            viewport::project_submission(
                router.nav_camera(),
                aspect,
                extent,
                &crate_vertices,
                &view.vertices,
            )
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
        if let Screen::Project(state) = &hub.screen
            && state.preview_shadows
            && let Some(program) = attached.as_ref()
        {
            preview_lighting(&mut submission, program);
        }
        let figure = if let Screen::Project(state) = &hub.screen {
            super::pusher_view::Figure::for_screen(state, &mut pose_scratch)?
        } else {
            None
        };
        if let Some(figure) = &figure {
            figure.submit(&mut submission);
        }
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

#[cfg(test)]
mod tests {
    use super::editor_input::Geometry;
    use super::*;
    use crate::app::hub::battery::tests::{pointer_pixel, scratch_root, test_hub};
    use crate::app::hub::{Action, ProjectChoice};
    use crate::app::nav::NavCamera;
    use crate::app::viewport;
    use engine_shell::{KeyModifiers, MouseButton, MouseState, MouseWheelDirection};

    /// The battery's window: the launch extent (renderer pixels ==
    /// SDL points — the router's own test precedent).
    const EXTENT: (u32, u32) = MENU_SIZE;

    const LAUNCH: Geometry = Geometry {
        extent: (780, 460),
        logical: (780, 460),
        content_scale: 1.0,
    };

    /// One run-loop frame's closure shape, through the NAV ROUTER:
    /// the shell processes the event into `input`, then the router
    /// takes it — the navigation decision and the camera push at
    /// the event's position, then the editor router — exactly the
    /// composition `run_window`'s closure drives.
    fn pump(
        router: &mut NavRouter,
        input: &mut InputState,
        geometry: &mut Geometry,
        hub: &mut Hub,
        event: Event,
    ) {
        input.process(&event);
        *geometry = router.route(&event, input, *geometry, hub, &|| Ok(String::new()), false);
    }

    /// One frame's post-batch step (the loop's own order): the
    /// screen transition's navigation reset and the refusal
    /// surfacing.
    fn frame_end(router: &mut NavRouter, hub: &mut Hub) {
        router.observe_screen(hub);
        if let Some(text) = router.take_nav_refusal() {
            hub.error = Some(text.to_owned());
        }
    }

    /// A hub with a project open, the router and shell state the
    /// loop holds, and the viewport owning focus (the project
    /// screen's re-asserted owner).
    fn editor() -> (std::path::PathBuf, Hub, NavRouter, InputState, Geometry) {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Workshop").to_str().unwrap());
        hub.apply(Action::Confirm);
        let mut router = NavRouter::default();
        let mut input = InputState::new();
        input.set_focus_owner(Some(edit::VIEWPORT));
        // The loop's baseline: the real `run_window` holds its router
        // from the FIRST frame (the Home screen), so the
        // project-open transition the helper just made through the
        // hub has already been observed by the time events route.
        // Establishing `was_project` here joins the loop mid-session
        // exactly as a frame at the open would have left it —
        // without this, the helper's first `frame_end` would see a
        // spurious transition and reset the camera the fixture is
        // about to navigate.
        router.observe_screen(&hub);
        (root, hub, router, input, LAUNCH)
    }

    fn middle(down: bool) -> Event {
        if down {
            Event::MouseButtonDown {
                timestamp: 0,
                window_id: 1,
                which: 0,
                mouse_btn: MouseButton::Middle,
                clicks: 1,
                x: 390.0,
                y: 230.0,
            }
        } else {
            Event::MouseButtonUp {
                timestamp: 0,
                window_id: 1,
                which: 0,
                mouse_btn: MouseButton::Middle,
                clicks: 1,
                x: 390.0,
                y: 230.0,
            }
        }
    }

    fn motion(dx: f32, dy: f32) -> Event {
        Event::MouseMotion {
            timestamp: 0,
            window_id: 1,
            which: 0,
            mousestate: MouseState::from_sdl_state(0),
            x: 390.0,
            y: 230.0,
            xrel: dx,
            yrel: dy,
        }
    }

    fn wheel(y: f32) -> Event {
        wheel_at(y, [390.0, 230.0])
    }

    fn wheel_at(y: f32, point: [f32; 2]) -> Event {
        Event::MouseWheel {
            timestamp: 0,
            window_id: 1,
            which: 0,
            x: 0.0,
            y,
            direction: MouseWheelDirection::Normal,
            mouse_x: point[0],
            mouse_y: point[1],
            integer_x: 0,
            integer_y: 0,
        }
    }

    fn key_f() -> Event {
        Event::KeyDown {
            timestamp: 0,
            window_id: 1,
            keycode: Some(Keycode::F),
            scancode: None,
            keymod: KeyModifiers::empty(),
            repeat: false,
            which: 0,
            raw: 0,
        }
    }

    /// One triple's raw bits — the bit-identity assertions' own
    /// read (arrays carry no `to_bits`).
    fn bits(triple: [f32; 3]) -> [u32; 3] {
        triple.map(f32::to_bits)
    }

    fn text(text: &str) -> Event {
        Event::TextInput {
            timestamp: 0,
            window_id: 1,
            text: text.to_owned(),
        }
    }

    fn left(down: bool, point: [f32; 2]) -> Event {
        if down {
            Event::MouseButtonDown {
                timestamp: 0,
                window_id: 1,
                which: 0,
                mouse_btn: MouseButton::Left,
                clicks: 1,
                x: point[0],
                y: point[1],
            }
        } else {
            Event::MouseButtonUp {
                timestamp: 0,
                window_id: 1,
                which: 0,
                mouse_btn: MouseButton::Left,
                clicks: 1,
                x: point[0],
                y: point[1],
            }
        }
    }

    /// A world point's renderer pixel through a NAVIGATED camera —
    /// the battery's `pointer_pixel` generalized over the pose (the
    /// same column-major clip product, inverted to pixels).
    fn pointer_pixel_for(camera: NavCamera, point: [f32; 3]) -> [f32; 2] {
        let extent = MENU_SIZE;
        let aspect = extent.0 as f32 / extent.1 as f32;
        let view_proj = viewport::view_projection_for(&camera, aspect);
        let mut clip = [0.0f32; 4];
        for row in 0..4 {
            clip[row] = view_proj[0][row] * point[0]
                + view_proj[1][row] * point[1]
                + view_proj[2][row] * point[2]
                + view_proj[3][row];
        }
        [
            (clip[0] / clip[3] + 1.0) * 0.5 * extent.0 as f32,
            (1.0 - clip[1] / clip[3]) * 0.5 * extent.1 as f32,
        ]
    }

    /// The un-navigated router's camera is the layout camera,
    /// bit-for-bit — every pre-NAV-3 camera witness holds through
    /// the router's own composition.
    #[test]
    fn the_router_is_born_at_the_layout_camera() {
        let (root, mut hub, mut router, mut input, mut geometry) = editor();
        // A frame with an idle event batch changes nothing.
        pump(
            &mut router,
            &mut input,
            &mut geometry,
            &mut hub,
            motion(0.0, 0.0),
        );
        frame_end(&mut router, &mut hub);
        let camera = router.nav_camera();
        assert_eq!(bits(camera.eye()), bits(viewport::EDITOR_EYE));
        assert_eq!(bits(camera.target()), bits(viewport::EDITOR_TARGET));
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// ORBIT through the live router: the world follows the hand
    /// (the eye moves, the target never does), and the camera the
    /// frame SUBMITS is the navigated one — the submission's
    /// view-projection rides the router's pose.
    #[test]
    fn orbit_follows_the_hand_through_the_run_loop_router() {
        let (root, mut hub, mut router, mut input, mut geometry) = editor();
        let target = router.nav_camera().target();
        for event in [middle(true), motion(200.0, 0.0), middle(false)] {
            pump(&mut router, &mut input, &mut geometry, &mut hub, event);
        }
        frame_end(&mut router, &mut hub);
        let camera = router.nav_camera();
        assert_ne!(
            bits(camera.eye()),
            bits(viewport::EDITOR_EYE),
            "the orbit moved the eye"
        );
        assert_eq!(camera.target(), target, "the orbit held the target");
        let aspect = EXTENT.0 as f32 / EXTENT.1 as f32;
        assert_ne!(
            viewport::view_projection_for(&camera, aspect),
            viewport::editor_view_projection(aspect),
            "the submission's view-projection follows the navigated pose"
        );
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// THE PICK FOLLOWS THE NAVIGATED CAMERA: after a quarter-turn
    /// orbit, a press at the crate's NEW screen position (derived
    /// through the navigated camera's own projection) selects and
    /// drags it — the click lands where the author sees the crate.
    #[test]
    fn the_pick_follows_the_navigated_camera() {
        let (root, mut hub, mut router, mut input, mut geometry) = editor();
        for event in [middle(true), motion(200.0, 0.0), middle(false)] {
            pump(&mut router, &mut input, &mut geometry, &mut hub, event);
        }
        let camera = router.nav_camera();
        // The fixture's precondition: the orbit genuinely moved the
        // camera (the witness's own teeth — a pick that ignored the
        // camera would pass vacuously against an unmoved pose).
        assert_ne!(
            bits(camera.eye()),
            bits(viewport::EDITOR_EYE),
            "the fixture navigated before pressing"
        );
        // Where the crate's center lands under the navigated pose.
        let crate_point = pointer_pixel_for(camera, [0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray_for(&camera, crate_point, EXTENT);
        assert!(
            viewport::ray_hits_crate(origin, direction, [0.0, 0.0, 0.0]),
            "the fixture's press aims at the crate under the navigated camera"
        );
        pump(
            &mut router,
            &mut input,
            &mut geometry,
            &mut hub,
            left(true, crate_point),
        );
        let Screen::Project(state) = &hub.screen else {
            panic!("the project must remain open");
        };
        assert!(state.edit.selected(), "the press selected the crate");
        assert!(state.edit.drag_in_flight(), "the press armed the drag");
        pump(
            &mut router,
            &mut input,
            &mut geometry,
            &mut hub,
            left(false, crate_point),
        );
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A left press during a live orbit refuses the drag — the
    /// navigation gesture owns the pointer (the never-fight
    /// contract's navigation half), and no undo entry mints.
    #[test]
    fn a_left_press_during_a_live_orbit_refuses_the_drag() {
        let (root, mut hub, mut router, mut input, mut geometry) = editor();
        let crate_point = pointer_pixel([0.0, 0.5, 0.0]);
        pump(
            &mut router,
            &mut input,
            &mut geometry,
            &mut hub,
            middle(true),
        );
        pump(
            &mut router,
            &mut input,
            &mut geometry,
            &mut hub,
            left(true, crate_point),
        );
        pump(
            &mut router,
            &mut input,
            &mut geometry,
            &mut hub,
            motion(60.0, 0.0),
        );
        pump(
            &mut router,
            &mut input,
            &mut geometry,
            &mut hub,
            left(false, crate_point),
        );
        pump(
            &mut router,
            &mut input,
            &mut geometry,
            &mut hub,
            middle(false),
        );
        frame_end(&mut router, &mut hub);
        let Screen::Project(state) = &hub.screen else {
            panic!("the project must remain open");
        };
        assert!(
            !state.edit.drag_in_flight(),
            "the press during the orbit never armed a drag"
        );
        assert_eq!(state.undo_depth(), 0, "no undo entry minted");
        assert!(
            bits(router.nav_camera().eye()) != bits(viewport::EDITOR_EYE),
            "the orbit itself kept moving the camera"
        );
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Navigation refuses while a crate drag is in flight — the
    /// gesture in progress owns the pointer — and resumes after the
    /// release.
    #[test]
    fn navigation_refuses_while_the_crate_drag_is_in_flight() {
        let (root, mut hub, mut router, mut input, mut geometry) = editor();
        let crate_point = pointer_pixel([0.0, 0.5, 0.0]);
        pump(
            &mut router,
            &mut input,
            &mut geometry,
            &mut hub,
            left(true, crate_point),
        );
        assert!(
            matches!(&hub.screen, Screen::Project(state) if state.edit.drag_in_flight()),
            "the fixture armed the drag"
        );
        for event in [middle(true), motion(200.0, 0.0), middle(false), wheel(1.0)] {
            pump(&mut router, &mut input, &mut geometry, &mut hub, event);
        }
        assert_eq!(
            bits(router.nav_camera().eye()),
            bits(viewport::EDITOR_EYE),
            "the drag in flight owns the pointer"
        );
        pump(
            &mut router,
            &mut input,
            &mut geometry,
            &mut hub,
            left(false, crate_point),
        );
        for event in [middle(true), motion(200.0, 0.0), middle(false)] {
            pump(&mut router, &mut input, &mut geometry, &mut hub, event);
        }
        assert_ne!(
            bits(router.nav_camera().eye()),
            bits(viewport::EDITOR_EYE),
            "the release returned the pointer; the orbit resumed"
        );
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// F is the KEYBOARD's to give: while an inspector entry is
    /// live the F types into the draft and never frames — and the
    /// wheel (the pointer's channel) still zooms beside it.
    #[test]
    fn f_types_into_a_live_entry_and_never_frames() {
        let (root, mut hub, mut router, mut input, mut geometry) = editor();
        // Select the crate, then begin an entry on the translation
        // group's X field (the panel's own press flow).
        let crate_point = pointer_pixel([0.0, 0.5, 0.0]);
        pump(
            &mut router,
            &mut input,
            &mut geometry,
            &mut hub,
            left(true, crate_point),
        );
        pump(
            &mut router,
            &mut input,
            &mut geometry,
            &mut hub,
            left(false, crate_point),
        );
        let field = geometry.layout().inspector_field(0).center();
        for event in [left(true, field), left(false, field)] {
            pump(&mut router, &mut input, &mut geometry, &mut hub, event);
        }
        assert!(
            matches!(&hub.screen, Screen::Project(state) if state.inspector.is_active()),
            "the field press began the entry"
        );
        for event in [key_f(), text("F")] {
            pump(&mut router, &mut input, &mut geometry, &mut hub, event);
        }
        let Screen::Project(state) = &hub.screen else {
            panic!("the project must remain open");
        };
        assert_eq!(state.inspector.draft(), "F", "the entry received the F");
        assert_eq!(
            bits(router.nav_camera().eye()),
            bits(viewport::EDITOR_EYE),
            "the entry owned the keyboard; nothing framed"
        );
        pump(&mut router, &mut input, &mut geometry, &mut hub, wheel(1.0));
        assert_ne!(
            bits(router.nav_camera().eye()),
            bits(viewport::EDITOR_EYE),
            "the wheel is the pointer's channel — it zooms beside the entry"
        );
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// FRAME-SELECTED through the router: F with a selection frames
    /// the selected object's pick bounds (the crate box's center),
    /// and F with nothing selected surfaces the correction path in
    /// the hub's error line.
    #[test]
    fn frame_selected_frames_the_selection_and_refuses_without_one() {
        let (root, mut hub, mut router, mut input, mut geometry) = editor();
        // Nothing selected: the machine holds the first object but
        // the outliner's slot is empty until a selection names one.
        pump(&mut router, &mut input, &mut geometry, &mut hub, key_f());
        frame_end(&mut router, &mut hub);
        assert_eq!(
            router.nav_camera().target(),
            viewport::EDITOR_TARGET,
            "nothing framed without a selection"
        );
        assert_eq!(
            hub.error.as_deref(),
            Some("Select an object to frame it."),
            "the correction path surfaces in the error line"
        );
        // The error line holds until the next hub gesture clears it
        // (the hub's own convention — a successful frame is not a
        // hub action); the fixture clears it as that gesture would.
        hub.error = None;
        // Select the crate, then frame: the target centers on the
        // crate box's center ([0, 0.5, 0] at the born translation).
        let crate_point = pointer_pixel([0.0, 0.5, 0.0]);
        for event in [left(true, crate_point), left(false, crate_point), key_f()] {
            pump(&mut router, &mut input, &mut geometry, &mut hub, event);
        }
        frame_end(&mut router, &mut hub);
        assert_eq!(
            router.nav_camera().target(),
            [0.0, 0.5, 0.0],
            "the frame centered the crate box"
        );
        assert_ne!(
            bits(router.nav_camera().eye()),
            bits(viewport::EDITOR_EYE),
            "the frame re-placed the eye at the framing distance"
        );
        assert!(hub.error.is_none(), "the framed press cleared nothing");
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn la01_outside_world_expands_only_world_bounds() {
        let program = viewport::room_description().into_program();
        let mut world = Vec::new();
        engine_renderer::scene::push_box(&mut world, [100.0, 0.0, 0.0], 2.0, 3.0, [0.5; 3]);
        let mut foreground = Vec::new();
        engine_renderer::scene::push_box(&mut foreground, [10_000.0, 0.0, 0.0], 2.0, 3.0, [1.0; 3]);
        let hud = [engine_renderer::overlay::OverlayVertex {
            pos: [10_000.0, 10_000.0],
            col: [1.0; 4],
            uv: [0.0; 2],
        }];
        let mut frame =
            viewport::project_submission(NavCamera::default(), 1.0, (512, 512), &world, &hud);
        let view_proj = frame.camera.view_proj;
        frame.layers.foreground = Some(engine_renderer::SceneLayer {
            vertices: &foreground,
            view_proj: &view_proj,
        });

        preview_lighting(&mut frame, &program);

        let shadows = frame.scene.unwrap().shadows.unwrap();
        assert_eq!(shadows.bias.constant.to_bits(), 0.0015_f32.to_bits());
        assert_eq!(shadows.bias.slope_scale.to_bits(), 0.002_f32.to_bits());
        let bounds = shadows.bounds;
        assert_eq!(bounds.min, program.bounds.min);
        assert_eq!(
            bounds.max,
            [101.0, 3.0, 4.0],
            "only the dynamic world may expand the F8 cascade; foreground/HUD stay excluded"
        );
    }

    #[test]
    fn la01_empty_contained_and_signed_zero_bounds_are_bit_identical() {
        let program = viewport::room_description().into_program();
        let mut empty =
            viewport::project_submission(NavCamera::default(), 1.0, (512, 512), &[], &[]);
        preview_lighting(&mut empty, &program);
        assert_eq!(
            empty.scene.unwrap().shadows.unwrap().bounds,
            program.bounds,
            "the existing empty-world contract is unchanged"
        );

        let mut contained_world = Vec::new();
        engine_renderer::scene::push_box(&mut contained_world, [0.0; 3], 1.0, 1.0, [0.5; 3]);
        let mut contained = viewport::project_submission(
            NavCamera::default(),
            1.0,
            (512, 512),
            &contained_world,
            &[],
        );
        preview_lighting(&mut contained, &program);
        let contained_bounds = contained.scene.unwrap().shadows.unwrap().bounds;
        assert_eq!(bits(contained_bounds.min), bits(program.bounds.min));
        assert_eq!(bits(contained_bounds.max), bits(program.bounds.max));

        let mut signed = program.clone();
        signed.bounds.min = [-0.0, -0.0, -0.0];
        signed.bounds.max = [0.0, 0.0, 0.0];
        let zero_world = [
            SceneVertex {
                pos: [-0.0, 0.0, -0.0],
                col: [0.0; 3],
            },
            SceneVertex {
                pos: [0.0, -0.0, 0.0],
                col: [0.0; 3],
            },
        ];
        let mut zero =
            viewport::project_submission(NavCamera::default(), 1.0, (512, 512), &zero_world, &[]);
        preview_lighting(&mut zero, &signed);
        let zero_bounds = zero.scene.unwrap().shadows.unwrap().bounds;
        assert_eq!(bits(zero_bounds.min), bits(signed.bounds.min));
        assert_eq!(bits(zero_bounds.max), bits(signed.bounds.max));
    }

    /// THE AUTHORING-STATE PRESERVATION WITNESS (the charter's
    /// Phase-3 preservation shape): the navigated camera, the
    /// selection, and the working translation survive play, pause,
    /// a paused step, and stop BIT-IDENTICALLY — and while the
    /// session is live (running or paused) the play surface owns
    /// input: the orbit refuses.
    #[test]
    fn the_authoring_state_survives_play_pause_step_and_stop() {
        let (root, mut hub, mut router, mut input, mut geometry) = editor();
        let mut toggle = key_f();
        if let Event::KeyDown { keycode, .. } = &mut toggle {
            *keycode = Some(Keycode::F8);
        }
        pump(
            &mut router,
            &mut input,
            &mut geometry,
            &mut hub,
            toggle.clone(),
        );
        assert!(matches!(&hub.screen, Screen::Project(state) if state.preview_shadows));
        assert_ne!(
            hub.key_route(Keycode::F8, false, true),
            super::super::KeyRoute::ToggleShadows
        );
        // Select the crate and orbit past the layout pose.
        let crate_point = pointer_pixel([0.0, 0.5, 0.0]);
        for event in [left(true, crate_point), left(false, crate_point)] {
            pump(&mut router, &mut input, &mut geometry, &mut hub, event);
        }
        for event in [middle(true), motion(120.0, 30.0), wheel(1.0), middle(false)] {
            pump(&mut router, &mut input, &mut geometry, &mut hub, event);
        }
        let navigated = router.nav_camera();
        let Screen::Project(state) = &hub.screen else {
            panic!("the project must remain open");
        };
        let selected = state.outliner.selected();
        let working = state.edit.translation();
        assert!(selected.is_some(), "the fixture selected the crate");
        assert_ne!(
            bits(navigated.eye()),
            bits(viewport::EDITOR_EYE),
            "the fixture navigated past the layout pose"
        );
        // Play: the session derives from the working translation;
        // the play surface owns input while it lives.
        hub.apply(Action::Play);
        assert!(hub.playing());
        // Drive the same per-event route and post-poll capture decision as
        // the window, including opposite focus events within a single poll.
        use CaptureTransition::{Captured, Released, Unchanged};
        use WindowEvent::{FocusGained, FocusLost, Minimized, Restored};
        for (events, expected) in [
            (&[][..], Captured),
            (&[FocusGained, FocusLost], Released),
            (&[], Unchanged),
            (&[FocusLost, FocusGained], Captured),
            (&[Minimized], Released),
            (&[], Unchanged),
            (&[Restored], Captured),
        ] {
            router.begin(&mut hub);
            for &win_event in events {
                let event = Event::Window {
                    timestamp: 0,
                    window_id: 1,
                    win_event,
                };
                pump(&mut router, &mut input, &mut geometry, &mut hub, event);
            }
            if expected == Released {
                let mut pause = key_f();
                if let Event::KeyDown { keycode, .. } = &mut pause {
                    *keycode = Some(Keycode::P);
                }
                pump(&mut router, &mut input, &mut geometry, &mut hub, pause);
                assert!(hub.play_running(), "inactive press paused Play: {events:?}");
                assert!(!input.is_held(Keycode::P));
            }
            assert_eq!(
                router.update_capture(&hub, &input.poll(), false),
                expected,
                "{events:?}"
            );
        }
        assert_eq!(router.update_capture(&hub, &input.poll(), true), Released);
        assert_eq!(router.update_capture(&hub, &input.poll(), false), Captured);
        let Screen::Project(state) = &hub.screen else {
            panic!()
        };
        assert!(state.preview_shadows);
        let mut frame = play_submission(1.0, (512, 512), &[], &[], state.play.as_ref().unwrap());
        let program = viewport::room_description().into_program();
        preview_lighting(&mut frame, &program);
        let bounds = frame.scene.unwrap().shadows.unwrap().bounds;
        assert_eq!(bounds, program.bounds);
        pump(&mut router, &mut input, &mut geometry, &mut hub, toggle);
        assert!(matches!(&hub.screen, Screen::Project(state) if !state.preview_shadows));
        for event in [
            middle(true),
            motion(200.0, 0.0),
            middle(false),
            wheel(-1.0),
            key_f(),
        ] {
            pump(&mut router, &mut input, &mut geometry, &mut hub, event);
        }
        assert_eq!(
            bits(router.nav_camera().eye()),
            bits(navigated.eye()),
            "the running session owns input; the camera holds"
        );
        // Pause (the session still owns input — not the editor), one
        // paused step, then stop: the authored state returns exactly.
        hub.apply(Action::Pause);
        assert_eq!(router.update_capture(&hub, &input.poll(), false), Released);
        hub.apply(Action::Pause);
        assert_eq!(router.update_capture(&hub, &input.poll(), false), Captured);
        hub.apply(Action::Pause);
        assert_eq!(router.update_capture(&hub, &input.poll(), false), Released);
        for event in [middle(true), motion(200.0, 0.0), middle(false)] {
            pump(&mut router, &mut input, &mut geometry, &mut hub, event);
        }
        assert_eq!(
            bits(router.nav_camera().eye()),
            bits(navigated.eye()),
            "the paused session still owns input"
        );
        hub.apply(Action::Step);
        assert_eq!(router.update_capture(&hub, &input.poll(), false), Unchanged);
        hub.apply(Action::Stop);
        assert_eq!(router.update_capture(&hub, &input.poll(), false), Unchanged);
        let Screen::Project(state) = &hub.screen else {
            panic!("stop returns the project screen");
        };
        assert_eq!(
            state.outliner.selected(),
            selected,
            "the selection survived the session"
        );
        assert_eq!(
            state.edit.translation(),
            working,
            "the working translation survived the session"
        );
        assert_eq!(
            bits(router.nav_camera().eye()),
            bits(navigated.eye()),
            "the navigated camera survived the session bit-identically"
        );
        // The editor surface resumes: the orbit works again.
        hub.apply(Action::Play);
        assert_eq!(router.update_capture(&hub, &input.poll(), false), Captured);
        hub.apply(Action::Stop);
        assert_eq!(router.update_capture(&hub, &input.poll(), false), Released);
        for event in [middle(true), motion(60.0, 0.0), middle(false)] {
            pump(&mut router, &mut input, &mut geometry, &mut hub, event);
        }
        assert_ne!(
            bits(router.nav_camera().eye()),
            bits(navigated.eye()),
            "the stop returned the pointer; the orbit resumed"
        );
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The reset-on-open rule through the loop's own screen
    /// observation: closing and reopening the project returns the
    /// layout camera.
    #[test]
    fn closing_and_reopening_a_project_resets_the_camera() {
        let (root, mut hub, mut router, mut input, mut geometry) = editor();
        for event in [middle(true), motion(200.0, 0.0), middle(false)] {
            pump(&mut router, &mut input, &mut geometry, &mut hub, event);
        }
        frame_end(&mut router, &mut hub);
        assert_ne!(bits(router.nav_camera().eye()), bits(viewport::EDITOR_EYE));
        hub.apply(Action::Close);
        frame_end(&mut router, &mut hub);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Second").to_str().unwrap());
        hub.apply(Action::Confirm);
        frame_end(&mut router, &mut hub);
        assert_eq!(
            bits(router.nav_camera().eye()),
            bits(viewport::EDITOR_EYE),
            "the reopened project starts at the layout camera"
        );
        // A failing loop must still release the real writer for the
        // next window, and a secondary close failure must remain visible.
        assert_eq!(
            hub.finish_window(Err("device lost".into())),
            Err("device lost".into())
        );
        assert!(matches!(hub.screen, Screen::Home));
        hub.opened_project(crate::app::ProjectService::open(&root.join("Second")));
        assert!(matches!(hub.screen, Screen::Project(_)), "{:?}", hub.error);
        hub.finish_window(Ok(())).unwrap();

        use crate::app::hub::project::window_outcome;
        assert_eq!(
            window_outcome(Err("device lost".into()), Err("close failed".into())),
            Err("device lost\nclose failed".into())
        );
        assert_eq!(
            window_outcome(Ok(()), Err("close failed".into())),
            Err("close failed".into())
        );
        crate::presentation::check_lifetime();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// PR-288 MEDIUM, RED-first: the wheel is POINTER input — a
    /// panel's region owns it over the viewport (DECISIONS
    /// #NAV3-PHASE-3 ruling 4: "a panel's region owns all pointer
    /// input over it, the wheel included"). A wheel over the
    /// outliner panel must refuse; the same wheel over the viewport
    /// zooms.
    #[test]
    fn the_wheel_refuses_over_chrome_through_the_router() {
        let (root, mut hub, mut router, mut input, mut geometry) = editor();
        let outliner = geometry.layout().outliner().center();
        assert!(
            geometry
                .layout()
                .chrome_at(&hub, geometry.logical, outliner),
            "the fixture's wheel point is over the outliner panel"
        );
        pump(
            &mut router,
            &mut input,
            &mut geometry,
            &mut hub,
            wheel_at(1.0, outliner),
        );
        assert_eq!(
            bits(router.nav_camera().eye()),
            bits(viewport::EDITOR_EYE),
            "the outliner's region owns the wheel over it — the scene does not zoom"
        );
        pump(&mut router, &mut input, &mut geometry, &mut hub, wheel(1.0));
        assert_ne!(
            bits(router.nav_camera().eye()),
            bits(viewport::EDITOR_EYE),
            "the same wheel over the viewport zooms"
        );
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// PR-288 LOW-1, RED-first: a live gesture ENDS when another
    /// surface takes the pointer — an orbit in flight when the play
    /// session starts holds the camera from the session's first
    /// frame (the play surface owns input for the session's whole
    /// life, not for gesture STARTS alone), and the gesture does
    /// not resurrect after the stop (a fresh press re-arms it).
    #[test]
    fn a_live_orbit_ends_when_the_play_session_takes_the_pointer() {
        let (root, mut hub, mut router, mut input, mut geometry) = editor();
        pump(
            &mut router,
            &mut input,
            &mut geometry,
            &mut hub,
            middle(true),
        );
        pump(
            &mut router,
            &mut input,
            &mut geometry,
            &mut hub,
            motion(60.0, 0.0),
        );
        let orbiting = router.nav_camera();
        assert_ne!(
            bits(orbiting.eye()),
            bits(viewport::EDITOR_EYE),
            "the fixture's orbit is live"
        );
        // The session takes the pointer (the Play press is a chrome
        // press routed through the hub's button path, not the nav
        // machine): from the session's first frame the camera holds.
        hub.apply(Action::Play);
        assert!(hub.playing());
        pump(
            &mut router,
            &mut input,
            &mut geometry,
            &mut hub,
            motion(200.0, 0.0),
        );
        assert_eq!(
            bits(router.nav_camera().eye()),
            bits(orbiting.eye()),
            "the live session owns the pointer; the orbit's motion holds"
        );
        hub.apply(Action::Stop);
        // The gesture was CANCELLED at the takeover, not suspended:
        // motion after the stop does not resurrect it, but a fresh
        // press re-arms navigation exactly as before.
        pump(
            &mut router,
            &mut input,
            &mut geometry,
            &mut hub,
            motion(200.0, 0.0),
        );
        assert_eq!(
            bits(router.nav_camera().eye()),
            bits(orbiting.eye()),
            "the cancelled gesture does not resurrect after the stop"
        );
        for event in [middle(true), motion(60.0, 0.0), middle(false)] {
            pump(&mut router, &mut input, &mut geometry, &mut hub, event);
        }
        assert_ne!(
            bits(router.nav_camera().eye()),
            bits(orbiting.eye()),
            "a fresh press re-arms navigation after the stop"
        );
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }
}
