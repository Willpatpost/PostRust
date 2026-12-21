//! NAV-3 (§8 Phase 3): the editor viewport's navigation — the
//! orbit/pan/zoom/frame-selected camera and its focus-ownership
//! routing.
//!
//! WHAT THIS MODULE OWNS: the editor's VIEWING state as pure
//! decisions. The [`NavCamera`] is an eye/target pair BORN AT THE
//! LAYOUT CAMERA BIT-IDENTICALLY (its default is the very constants
//! the fixed camera authored, so every pre-NAV-3 camera witness —
//! the m2a projection battery, the pick fixtures — holds unchanged
//! at the un-navigated pose). The [`EditorNav`] gesture machine
//! turns raw shell events into camera operations under [`NavGates`]
//! — the never-fight summary the router in `hub::run` builds per
//! event. No window, no renderer, no hub: the decisions here are
//! pure functions of the event, the gates, and the camera.
//!
//! NAVIGATION IS VIEW STATE, NOT AUTHORED STATE (the recorded
//! ruling — see DECISIONS `#nav3-phase-3`): the camera never mints
//! an undo entry, never journals, never dirties the document, and
//! never persists to the project — orbiting is not an edit. It
//! survives play, pause, and stop BY CONSTRUCTION: the state lives
//! in the run loop's `NavRouter`, never inside the play session or
//! the project screen, and the playing frames read the SESSION
//! camera alone (`play_submission` has no nav input — the
//! independent-cameras law: the authored scene's viewing state
//! never derives from the play session's camera, and the session's
//! camera never derives from the editor's). A project (re)open
//! RESETS it to the layout camera: every project starts framed at
//! the authored view.
//!
//! THE FOCUS-OWNERSHIP LAW (channel-based, mirroring the
//! never-fight contract the edit machine already enforces): the
//! KEYBOARD gesture (F — frame-selected) refuses while any text
//! entry owns the keyboard (a live inspector entry, the import
//! form), while the play surface owns input (a live session,
//! running OR paused), or while a crate drag is in flight. The
//! POINTER gestures (middle-drag orbit/pan, the wheel) refuse
//! while a pointer interaction is in flight (a crate drag — the
//! gesture owns the pointer), while a surface owns the pointer (a
//! live play session, the import modal, the native file picker), or
//! while the press lands over editor chrome; an orbit/pan START
//! additionally requires the viewport's focus ownership, judged by
//! the same EFFECTIVE owner the edit drag uses (a press after a
//! same-poll focus reset runs under the owner the hub re-asserts).
//! A live text entry does NOT own the pointer's middle button or
//! wheel — a different channel (typing F while an entry is live
//! types F; orbiting while an entry is live orbits). Window focus
//! loss and minimization cancel a live gesture (the shell's
//! nothing-survives-focus-loss discipline).
//!
//! THE GESTURE MAP (the recorded Phase-3 choice): middle-drag
//! ORBITS (the world follows the hand — the same grab semantics
//! the crate drag has: the point under the cursor stays under the
//! cursor), Shift+middle PANS (the camera translates
//! screen-parallel, the world following the hand again), the WHEEL
//! ZOOMS (multiplicative on the orbit distance, clamped to the
//! near/far budget), and F FRAMES THE SELECTION — the frame bounds
//! are the PICK bounds (what the frame shows is what the pick
//! selects): the mesh-placed object frames its mesh's world AABB,
//! the box-rendered object its crate box.
//!
//! DETERMINISM: the camera math is bit-portable end to end (the
//! INPUTDET landing): the aim derivation rides
//! `viewport::editor_aim` (engine-core's `atan2`/`hypot`), the
//! half-fov the portable `tan` quotient, the orbit distance the
//! exact-widened `f64` root, and the zoom ratio the FDLIBM
//! `powf` — the same bits on every platform, debug and release —
//! view state only: the save, fingerprint, and replay surfaces
//! never read these bits, and the witnesses (the pose-literal
//! battery in `app::input_math`, the navigation battery below)
//! pin computed values.

use engine_shell::{Event, KeyModifiers, Keycode, MouseButton, MouseWheelDirection, WindowEvent};

use crate::app::viewport::{self, EDITOR_EYE, EDITOR_TARGET};
use crate::math::{camera_forward, camera_right, camera_rotation};

/// A full half-window drag (400 px at the launch size) sweeps a
/// quarter turn around the target — the orbit rate.
const ORBIT_RADIANS_PER_PIXEL: f32 = std::f32::consts::FRAC_PI_2 / 400.0;
/// The turntable never crosses the pole: the aim pitch stays inside
/// ±89°, so the (yaw, pitch) parameterization stays well away from
/// the degenerate straight-up/straight-down aim where yaw loses
/// meaning.
const PITCH_LIMIT: f32 = 89.0_f32.to_radians();
/// One wheel notch steps the orbit distance by 10% (in on wheel-up,
/// out on wheel-down); fractional notches (trackpads) scale through
/// the same ratio.
const ZOOM_STEP_PER_NOTCH: f32 = 0.9;
/// The orbit distance stays inside the projection's budget: never
/// closer than half a metre (the near plane is 0.1 and the room's
/// own geometry would clip at arm's length anyway), never farther
/// than the far plane's headroom allows (100 m far, the room's
/// diagonal ~15 m).
const MIN_ORBIT_DISTANCE: f32 = 0.5;
const MAX_ORBIT_DISTANCE: f32 = 48.0;
/// The frame-selected breathing room: the framed bounds fill 80% of
/// the vertical field of view (the margin keeps the silhouette off
/// the viewport edge).
const FRAME_MARGIN: f32 = 1.25;

/// The editor's navigation camera: an eye and the target it orbits.
/// The default IS the layout camera — the same constants
/// [`viewport::editor_view_projection`] authored before navigation
/// existed, bit-for-bit — so an un-navigated frame renders and picks
/// exactly as it always did. Every operation derives the current
/// aim from `target − eye` (the one tested conversion,
/// [`crate::app::viewport::editor_aim`], the editor path's own)
/// and re-places
/// the eye; the state itself stays the eye/target pair, never a
/// derived spherical form, so no operation's round-trip can drift
/// the un-navigated pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::app) struct NavCamera {
    eye: [f32; 3],
    target: [f32; 3],
}

impl Default for NavCamera {
    fn default() -> Self {
        Self {
            eye: EDITOR_EYE,
            target: EDITOR_TARGET,
        }
    }
}

impl NavCamera {
    /// The eye the editor frame renders from (and the pick ray
    /// casts from).
    pub(in crate::app) fn eye(&self) -> [f32; 3] {
        self.eye
    }

    /// The orbit target.
    pub(in crate::app) fn target(&self) -> [f32; 3] {
        self.target
    }

    /// The current aim as (yaw, pitch) — the one tested
    /// offset-to-orientation conversion, over `target − eye`: the
    /// EDITOR aim seam (bit-portable `atan2`/`hypot`, shared with
    /// the pick ray and the projection — never a second derivation).
    fn aim(&self) -> (f32, f32) {
        let offset: [f32; 3] = std::array::from_fn(|axis| self.target[axis] - self.eye[axis]);
        viewport::editor_aim(offset)
    }

    /// The orbit distance — the eye/target separation, on the
    /// exact-widened `f64` root (the same portable route
    /// `engine_core::hypot` rides: the f32 squares widen exactly,
    /// the sum rounds once in f64, the root is IEEE-exact, the
    /// narrowing rounds once — bit-portable on every platform).
    fn distance(&self) -> f32 {
        let offset: [f32; 3] = std::array::from_fn(|axis| self.target[axis] - self.eye[axis]);
        ((offset[0] as f64 * offset[0] as f64
            + offset[1] as f64 * offset[1] as f64
            + offset[2] as f64 * offset[2] as f64)
            .sqrt()) as f32
    }

    /// Re-places the eye at `distance` along the aim opposite the
    /// look direction: `target − look(yaw, pitch) · distance`, the
    /// exact inverse of the aim's own derivation.
    fn place(&mut self, yaw: f32, pitch: f32, distance: f32) {
        let forward = camera_forward(yaw, pitch, 0.0);
        self.eye = std::array::from_fn(|axis| self.target[axis] - forward[axis] * distance);
    }

    /// ORBITS: the world follows the hand. A rightward drag rotates
    /// the aim left around the target (the grabbed world point moves
    /// right on screen, exactly as the crate drag's grabbed point
    /// does); a downward drag raises the camera over the target (the
    /// grabbed point moves down). The aim pitch clamps at the pole.
    pub(in crate::app) fn orbit(&mut self, dx: f32, dy: f32) {
        let (yaw, pitch) = self.aim();
        let yaw = yaw + dx * ORBIT_RADIANS_PER_PIXEL;
        let pitch = (pitch + dy * ORBIT_RADIANS_PER_PIXEL).clamp(-PITCH_LIMIT, PITCH_LIMIT);
        self.place(yaw, pitch, self.distance());
    }

    /// PANS: the camera translates screen-parallel with the world
    /// following the hand — rightward drag moves the camera left
    /// along its right axis, downward drag moves it up along its
    /// up axis, both eye and target together (the aim never
    /// changes). The step scales with the orbit distance and the
    /// vertical field of view at the window's pixel height: the
    /// world point under the cursor tracks the cursor's own pixels
    /// at the target's depth.
    pub(in crate::app) fn pan(&mut self, dx: f32, dy: f32, extent: (u32, u32)) {
        if extent.1 == 0 {
            return;
        }
        let (yaw, pitch) = self.aim();
        let right = camera_right(yaw, pitch, 0.0);
        let rotation = camera_rotation(yaw, pitch, 0.0);
        let up = [rotation[1][0], rotation[1][1], rotation[1][2]];
        // The shared portable half-fov — the projection's and the
        // pick's own value (`viewport::editor_half_fov`, one tested
        // place for the whole editor path).
        let half = viewport::editor_half_fov();
        let world_per_pixel = 2.0 * self.distance() * half / extent.1 as f32;
        for axis in 0..3 {
            let step = (-right[axis] * dx + up[axis] * dy) * world_per_pixel;
            self.eye[axis] += step;
            self.target[axis] += step;
        }
    }

    /// ZOOMS: the orbit distance scales multiplicatively — wheel-up
    /// (positive notches) pulls in by the step ratio, wheel-down
    /// pushes out — clamped to the projection's distance budget. A
    /// flipped-direction wheel (natural-scrolling devices) inverts
    /// the notches before they scale; zero and non-finite notches
    /// hold the camera. The ratio rides the bit-portable
    /// `engine_core::powf` (the FDLIBM route — the fractional
    /// notches trackpads send were the last host-libm call on the
    /// editor's input path). Returns the CLAMPED distance the zoom
    /// placed at — the clamp's own output, bit-exact at the budget's
    /// bounds (N3, handoff-21814363: the exact-parameter pin the
    /// zoom witness asserts; the caller ignores it today, the
    /// battery is its consumer).
    pub(in crate::app) fn zoom(&mut self, notches: f32) -> f32 {
        if !notches.is_finite() || notches == 0.0 {
            return self
                .distance()
                .clamp(MIN_ORBIT_DISTANCE, MAX_ORBIT_DISTANCE);
        }
        let (yaw, pitch) = self.aim();
        let distance = (self.distance() * engine_core::powf(ZOOM_STEP_PER_NOTCH, notches))
            .clamp(MIN_ORBIT_DISTANCE, MAX_ORBIT_DISTANCE);
        self.place(yaw, pitch, distance);
        distance
    }

    /// FRAMES `bounds`: the target moves to the bounds' center and
    /// the orbit distance to the bounds' half-extent over the
    /// vertical half-fov, with the frame margin's breathing room —
    /// the aim (yaw/pitch) KEEPS its direction, so framing re-centers
    /// and re-scales the view without re-aiming it. The frame bounds
    /// are the pick bounds (the router's `selected_world_bounds`
    /// derives them from the same visible extent the pick tests).
    pub(in crate::app) fn frame(&mut self, min: [f32; 3], max: [f32; 3]) {
        let center = [
            (min[0] + max[0]) * 0.5,
            (min[1] + max[1]) * 0.5,
            (min[2] + max[2]) * 0.5,
        ];
        let radius = (max[0] - min[0]).max(max[1] - min[1]).max(max[2] - min[2]) * 0.5;
        let half = viewport::editor_half_fov();
        let distance = if radius > 0.0 && half > 0.0 {
            (radius / half * FRAME_MARGIN).clamp(MIN_ORBIT_DISTANCE, MAX_ORBIT_DISTANCE)
        } else {
            MIN_ORBIT_DISTANCE
        };
        let (yaw, pitch) = self.aim();
        self.target = center;
        self.place(yaw, pitch, distance);
    }
}

/// One live pointer navigation gesture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NavGesture {
    Orbit,
    Pan,
}

/// The never-fight summary the router builds per event — which
/// surface owns which channel at this event's position. All fields
/// are the hub's own state read out where the router sits; the
/// navigation decisions never reach back into the hub.
#[derive(Debug)]
pub(in crate::app) struct NavGates {
    /// The project screen is up (navigation exists nowhere else).
    pub(in crate::app) project_screen: bool,
    /// A play session is live (running OR paused — the play surface
    /// owns input for the session's whole life).
    pub(in crate::app) play_live: bool,
    /// A modal form is live (import or bind — the modal owns the
    /// screen).
    pub(in crate::app) modal_live: bool,
    /// An inspector entry is live (it owns the KEYBOARD channel).
    pub(in crate::app) entry_live: bool,
    /// A crate drag is in flight (it owns the pointer AND the
    /// working translation).
    pub(in crate::app) drag_in_flight: bool,
    /// The native file picker owns input until its reply.
    pub(in crate::app) picker_live: bool,
    /// The gesture's press landed over editor chrome (the panels'
    /// hit-test — chrome owns pointer presses).
    pub(in crate::app) over_chrome: bool,
    /// The viewport EFFECTIVELY owns focus: the live owner, or the
    /// owner the hub's per-event re-assert establishes after a
    /// focus reset (the same effective-owner rule the edit drag's
    /// press applies — a press after a same-poll reset runs under
    /// the re-asserted viewport).
    pub(in crate::app) viewport_owned: bool,
    /// A Shift key is held (the pan modifier).
    pub(in crate::app) shift_held: bool,
    /// The window's renderer-pixel extent (the pan's
    /// pixels-to-world scale).
    pub(in crate::app) extent: (u32, u32),
    /// The frame-selected target's world bounds — computed by the
    /// router for fresh F presses alone (the pick-bounds law); the
    /// decision stays here.
    pub(in crate::app) selected_bounds: Option<([f32; 3], [f32; 3])>,
}

/// The editor's navigation state: the camera, the live gesture, and
/// the per-frame decision outputs the router drains.
#[derive(Debug, Default)]
pub(in crate::app) struct EditorNav {
    camera: NavCamera,
    gesture: Option<NavGesture>,
    moved: bool,
    refusal: Option<&'static str>,
}

/// The frame-selected refusal's correction path: nothing is
/// selected, so there is nothing to frame.
const FRAME_SELECTS_NOTHING: &str = "Select an object to frame it.";

impl EditorNav {
    /// The current camera — what the editing frame renders from and
    /// the edit machine's pick casts through (the router pushes it
    /// per event).
    pub(in crate::app) fn camera(&self) -> NavCamera {
        self.camera
    }

    /// Whether a pointer navigation gesture is live — the flag the
    /// router pushes beside the camera so the edit machine's press
    /// refuses while navigation owns the pointer.
    pub(in crate::app) fn gesture_active(&self) -> bool {
        self.gesture.is_some()
    }

    /// Takes the "the camera moved this poll" edge (the battery's
    /// own readout; the run loop needs no rebuild flag — the frame
    /// submits every iteration, and no HUD element reads the
    /// camera).
    #[cfg(test)]
    pub(in crate::app) fn take_moved(&mut self) -> bool {
        std::mem::take(&mut self.moved)
    }

    /// Takes the last decision's refusal, if the gesture's
    /// correction path should surface (the router writes it into
    /// the hub's error line — the same place every other editor
    /// refusal surfaces).
    pub(in crate::app) fn take_refusal(&mut self) -> Option<&'static str> {
        self.refusal.take()
    }

    /// Resets to the layout camera — the project-(re)open rule:
    /// every project starts framed at the authored view. A live
    /// gesture cannot survive the screen change (its release never
    /// arrives under a different screen), so the reset drops it.
    pub(in crate::app) fn reset(&mut self) {
        self.camera = NavCamera::default();
        self.gesture = None;
        self.moved = false;
        self.refusal = None;
    }

    /// The POINTER channel is free for a gesture START: the project
    /// screen is up, no play session or import modal owns the
    /// screen, no crate drag owns the pointer, the picker is
    /// closed, the press is not over chrome, and the viewport
    /// effectively owns focus.
    fn pointer_free(gates: &NavGates) -> bool {
        gates.project_screen
            && !gates.play_live
            && !gates.modal_live
            && !gates.drag_in_flight
            && !gates.picker_live
            && !gates.over_chrome
            && gates.viewport_owned
    }

    /// The WHEEL channel is free: the pointer rules minus the
    /// focus-owner requirement (the wheel is a discrete command, not
    /// an interaction claim — it takes no press, so it claims no
    /// ownership) and minus the text-entry exclusion (a live entry
    /// owns the keyboard, not the wheel). The chrome rule STAYS: a
    /// panel's region owns all pointer input over it, the wheel
    /// included (an outliner scroll is the panel's own gesture to
    /// claim later — never a scene zoom).
    fn wheel_free(gates: &NavGates) -> bool {
        gates.project_screen
            && !gates.play_live
            && !gates.modal_live
            && !gates.drag_in_flight
            && !gates.picker_live
            && !gates.over_chrome
    }

    /// The KEYBOARD channel is free for the frame-selected key: the
    /// project screen is up, no text entry owns the keyboard (the
    /// entry and the import form would receive the F as text), no
    /// play session owns input, no drag is in flight, the picker is
    /// closed, and the key is a PLAIN F (no Ctrl/Cmd/Alt/Shift —
    /// those combinations stay with their owners). The live-gesture
    /// exclusion lives at the call site (a live gesture owns input;
    /// F waits for its release).
    fn frame_free(gates: &NavGates, keymod: KeyModifiers) -> bool {
        gates.project_screen
            && !gates.play_live
            && !gates.modal_live
            && !gates.entry_live
            && !gates.drag_in_flight
            && !gates.picker_live
            && !keymod.intersects(
                KeyModifiers::LCTRLMOD
                    | KeyModifiers::RCTRLMOD
                    | KeyModifiers::LGUIMOD
                    | KeyModifiers::RGUIMOD
                    | KeyModifiers::LALTMOD
                    | KeyModifiers::RALTMOD
                    | KeyModifiers::LSHIFTMOD
                    | KeyModifiers::RSHIFTMOD,
            )
    }

    /// One raw event at its position in the shell's stream: the
    /// focus-ownership decisions of the module doc, applied in the
    /// event's own order. Focus loss and minimization cancel a live
    /// gesture; a middle press starts orbit or (Shift) pan when the
    /// pointer channel is free; the matching release ends it;
    /// motion drives the live gesture's camera op; the wheel zooms
    /// when the wheel channel is free; a fresh plain F frames the
    /// selected object's bounds or refuses with the correction path.
    /// The channels a LIVE gesture needs to keep the pointer: the
    /// same takeover set a gesture START refuses (play, import,
    /// picker, a crate drag) — a gesture that began legitimately
    /// ENDS at the first event under a taken channel (the play
    /// surface owns input for the session's whole life, not for
    /// gesture STARTS alone). Chrome and focus ownership do NOT
    /// cancel mid-gesture: the gesture holds its own start
    /// conditions (the release-over-chrome law — a world drag
    /// releases over a panel), and a keyboard entry never owned the
    /// pointer channels.
    fn gesture_channels(gates: &NavGates) -> bool {
        gates.project_screen
            && !gates.play_live
            && !gates.modal_live
            && !gates.drag_in_flight
            && !gates.picker_live
    }

    pub(in crate::app) fn observe(&mut self, event: &Event, gates: &NavGates) {
        // The takeover cancel rides every event's head: a live
        // gesture whose channel was taken ends BEFORE this event's
        // motion applies — the camera holds from the takeover's
        // first frame, and the gesture never resurrects (a fresh
        // press re-arms it).
        if self.gesture.is_some() && !Self::gesture_channels(gates) {
            self.gesture = None;
        }
        match event {
            Event::Window {
                win_event: WindowEvent::FocusLost | WindowEvent::Minimized,
                ..
            } => {
                // The shell's nothing-survives-focus-loss discipline:
                // a gesture whose release never arrives (the window
                // stopped taking input) must not keep consuming
                // motion.
                self.gesture = None;
            }
            Event::MouseButtonDown {
                mouse_btn: MouseButton::Middle,
                ..
            } => {
                if Self::pointer_free(gates) {
                    self.gesture = Some(if gates.shift_held {
                        NavGesture::Pan
                    } else {
                        NavGesture::Orbit
                    });
                }
            }
            Event::MouseButtonUp {
                mouse_btn: MouseButton::Middle,
                ..
            } => {
                self.gesture = None;
            }
            Event::MouseMotion { xrel, yrel, .. } => {
                let Some(gesture) = self.gesture else {
                    return;
                };
                let (dx, dy) = (*xrel, *yrel);
                // A zero-delta motion never touches the camera (the
                // aim round-trip must not drift the resting pose),
                // and a non-finite delta holds it (the same
                // finiteness discipline the drag's candidate holds).
                if dx == 0.0 && dy == 0.0 {
                    return;
                }
                if !dx.is_finite() || !dy.is_finite() {
                    return;
                }
                match gesture {
                    NavGesture::Orbit => self.camera.orbit(dx, dy),
                    NavGesture::Pan => self.camera.pan(dx, dy, gates.extent),
                }
                self.moved = true;
            }
            Event::MouseWheel { y, direction, .. } => {
                if !Self::wheel_free(gates) {
                    return;
                }
                let flipped = matches!(*direction, MouseWheelDirection::Flipped);
                let notches = if flipped { -*y } else { *y };
                if notches.is_finite() && notches != 0.0 {
                    self.camera.zoom(notches);
                    self.moved = true;
                }
            }
            Event::KeyDown {
                keycode: Some(Keycode::F),
                keymod,
                repeat: false,
                ..
            }
                // A live gesture owns input (F waits for its
                // release); a failed guard falls to the catch-all
                // below exactly as the refused branch did.
                if self.gesture.is_none() && Self::frame_free(gates, *keymod) =>
            {
                match gates.selected_bounds {
                    Some((min, max)) => {
                        self.camera.frame(min, max);
                        self.moved = true;
                    }
                    None => self.refusal = Some(FRAME_SELECTS_NOTHING),
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_shell::InputState;

    /// One triple's raw bits — the bit-identity assertions' own
    /// read (arrays carry no `to_bits`).
    fn bits(triple: [f32; 3]) -> [u32; 3] {
        triple.map(f32::to_bits)
    }

    /// The battery's window: the launch extent (pixels == points).
    const EXTENT: (u32, u32) = (780, 460);

    /// The gates of a free editing viewport (the router's own
    /// summary for an unoccupied project screen).
    fn free_gates() -> NavGates {
        NavGates {
            project_screen: true,
            play_live: false,
            modal_live: false,
            entry_live: false,
            drag_in_flight: false,
            picker_live: false,
            over_chrome: false,
            viewport_owned: true,
            shift_held: false,
            extent: EXTENT,
            selected_bounds: None,
        }
    }

    fn middle_down() -> Event {
        Event::MouseButtonDown {
            timestamp: 0,
            window_id: 1,
            which: 0,
            mouse_btn: MouseButton::Middle,
            clicks: 1,
            x: 390.0,
            y: 230.0,
        }
    }

    fn middle_up() -> Event {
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

    fn motion(dx: f32, dy: f32) -> Event {
        Event::MouseMotion {
            timestamp: 0,
            window_id: 1,
            which: 0,
            mousestate: engine_shell::MouseState::from_sdl_state(0),
            x: 390.0,
            y: 230.0,
            xrel: dx,
            yrel: dy,
        }
    }

    fn wheel(y: f32) -> Event {
        Event::MouseWheel {
            timestamp: 0,
            window_id: 1,
            which: 0,
            x: 0.0,
            y,
            direction: MouseWheelDirection::Normal,
            mouse_x: 390.0,
            mouse_y: 230.0,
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

    fn focus_lost() -> Event {
        Event::Window {
            timestamp: 0,
            window_id: 1,
            win_event: WindowEvent::FocusLost,
        }
    }

    /// The un-navigated camera IS the layout camera, bit-for-bit —
    /// every pre-NAV-3 camera witness holds at the default pose.
    #[test]
    fn the_default_camera_is_the_layout_camera_bit_for_bit() {
        let camera = NavCamera::default();
        assert_eq!(bits(camera.eye()), bits(EDITOR_EYE));
        assert_eq!(bits(camera.target()), bits(EDITOR_TARGET));
    }

    /// ORBIT follows the hand: a rightward drag rotates the aim left
    /// (the grabbed world point moves right), a downward drag raises
    /// the camera over the target; the target never moves; a
    /// resting motion (zero deltas) never touches the eye.
    #[test]
    fn orbit_rotates_the_aim_and_never_moves_the_target() {
        let mut nav = EditorNav::default();
        let target = nav.camera().target();
        nav.observe(&middle_down(), &free_gates());
        nav.observe(&motion(80.0, 0.0), &free_gates());
        nav.observe(&motion(0.0, 60.0), &free_gates());
        nav.observe(&middle_up(), &free_gates());
        assert!(nav.take_moved(), "the gesture moved the camera");
        let camera = nav.camera();
        assert_eq!(camera.target(), target, "orbit holds the target");
        assert_ne!(bits(camera.eye()), bits(EDITOR_EYE));
        // The aim moved LEFT for the rightward drag and UP for the
        // downward drag (the world follows the hand): the yaw delta
        // is positive and the pitch delta positive, through the one
        // tested conversion.
        let offset: [f32; 3] = std::array::from_fn(|axis| target[axis] - camera.eye()[axis]);
        let (yaw, pitch) = viewport::editor_aim(offset);
        let (base_yaw, base_pitch) = viewport::editor_aim(std::array::from_fn(|axis| {
            EDITOR_TARGET[axis] - EDITOR_EYE[axis]
        }));
        assert!(yaw > base_yaw, "a rightward drag rotates the aim left");
        assert!(
            pitch > base_pitch,
            "a downward drag raises the camera over the target"
        );
        // A resting motion after the release touches nothing.
        nav.observe(&motion(0.0, 0.0), &free_gates());
        assert!(!nav.take_moved());
        assert_eq!(bits(nav.camera().eye()), bits(camera.eye()));
    }

    /// The orbit's pitch clamps at the pole: no drag walks the aim
    /// past the limit, however long the gesture runs.
    #[test]
    fn orbit_pitch_clamps_at_the_pole() {
        let mut camera = NavCamera::default();
        for _ in 0..64 {
            camera.orbit(0.0, 400.0);
        }
        let offset: [f32; 3] =
            std::array::from_fn(|axis| camera.target()[axis] - camera.eye()[axis]);
        let (_, pitch) = viewport::editor_aim(offset);
        assert!(pitch <= PITCH_LIMIT, "the pitch stays inside the limit");
        assert!(pitch > 0.0, "the drag raised the camera first");
    }

    /// PAN translates eye and target together, screen-parallel: the
    /// aim and the orbit distance never change, and a rightward
    /// drag moves the camera LEFT along its right axis (the world
    /// follows the hand).
    #[test]
    fn pan_translates_eye_and_target_together_keeping_the_aim() {
        let mut nav = EditorNav::default();
        let before = nav.camera();
        let mut gates = free_gates();
        gates.shift_held = true;
        nav.observe(&middle_down(), &gates);
        nav.observe(&motion(120.0, -40.0), &gates);
        nav.observe(&middle_up(), &gates);
        let after = nav.camera();
        assert!(nav.take_moved());
        let offset = |camera: NavCamera| -> [f32; 3] {
            std::array::from_fn(|axis| camera.target()[axis] - camera.eye()[axis])
        };
        // The aim is preserved to the round-trip's ulp: adding the
        // same step to eye and target does not preserve their
        // difference bit-exactly in f32 (the recorded view-state
        // residual — sub-ulp of atan2, invisible at any zoom).
        let (yaw, pitch) = viewport::editor_aim(offset(after));
        let (base_yaw, base_pitch) = viewport::editor_aim(offset(before));
        assert!((yaw - base_yaw).abs() < 1e-5, "pan keeps the yaw");
        assert!((pitch - base_pitch).abs() < 1e-5, "pan keeps the pitch");
        // The camera moved left along its right axis (the -dx law).
        let right = camera_right(base_yaw, base_pitch, 0.0);
        let step: [f32; 3] = std::array::from_fn(|axis| after.eye()[axis] - before.eye()[axis]);
        let along_right = step[0] * right[0] + step[1] * right[1] + step[2] * right[2];
        assert!(
            along_right < 0.0,
            "a rightward drag moves the camera left along its right axis"
        );
    }

    /// ZOOM scales the orbit distance multiplicatively and clamps at
    /// the budget's ends; wheel-up pulls IN. N3 (handoff-21814363 —
    /// the #309 test-strength restoration, superseding the "no
    /// teeth lost" judgment): the CLAMPED PARAMETER is pinned
    /// EXACTLY (`zoom` returns the clamp's own output — the bound's
    /// bits, never a tolerance), the POST-PLACEMENT POSE is pinned
    /// bit-exactly against the placement's own inputs (the aim the
    /// zoom read BEFORE placing, captured at the caller, and the
    /// returned clamped parameter, re-composed through `place`'s own
    /// fixed-order arithmetic — `camera_forward` rides the
    /// bit-portable FDLIBM `sin_cos`, so the expected pose is
    /// deterministic on every platform with no aim round-trip and no
    /// host bit-luck), and the post-placement SEPARATION is pinned
    /// to the honest value set INCLUDING BOTH NEIGHBORS of the
    /// bound: `place` puts the eye at `target − forward · clamped`
    /// with one rounding per axis, so the recomputed separation can
    /// land one representable step off the clamped parameter in
    /// either direction. At 0.5 — a power-of-two binade boundary —
    /// the spacing below (2⁻²⁵) is HALF the spacing above (2⁻²⁴):
    /// one ulp upward covers TWO representable steps below the
    /// boundary, which is why a one-ulp tolerance reads as weakened
    /// and why the exactness lives on the parameter (the clamp's
    /// output) with the separation enumerated over its honest set
    /// (the arithmetic reason is recorded in DECISIONS; a removed or
    /// inverted clamp saturates orders of magnitude away and fails
    /// every pin below).
    #[test]
    fn zoom_scales_the_distance_and_clamps_at_the_budget() {
        // The pose a `place` at `distance` on THIS aim produces —
        // place's own arithmetic, recomposed on the placement's own
        // inputs (bit-identical by construction: the same ops in the
        // same order over the same values).
        let placed_pose = |camera: &NavCamera, aim: (f32, f32), distance: f32| {
            let forward = camera_forward(aim.0, aim.1, 0.0);
            std::array::from_fn(|axis| camera.target()[axis] - forward[axis] * distance)
        };
        let neighbors = |value: f32| {
            [
                f32::from_bits(value.to_bits() - 1),
                value,
                f32::from_bits(value.to_bits() + 1),
            ]
        };
        let mut camera = NavCamera::default();
        let base = camera.distance();
        let pulled = camera.zoom(1.0);
        assert!(pulled < base, "wheel-up pulls in");
        // THE NEAR CLAMP: saturate, then pin the parameter, the
        // pose, and the separation's honest set.
        let mut parameter = pulled;
        for _ in 0..256 {
            parameter = camera.zoom(1.0);
        }
        assert_eq!(
            parameter.to_bits(),
            MIN_ORBIT_DISTANCE.to_bits(),
            "the near clamp's parameter is exactly 0.5 (the clamp's own output)"
        );
        let aim = camera.aim();
        parameter = camera.zoom(1.0);
        assert_eq!(
            parameter.to_bits(),
            MIN_ORBIT_DISTANCE.to_bits(),
            "the saturated zoom keeps returning the bound exactly"
        );
        assert_eq!(
            bits(camera.eye()),
            bits(placed_pose(&camera, aim, MIN_ORBIT_DISTANCE)),
            "the near-clamped eye is the exact clamped parameter's placement"
        );
        let closest = camera.distance();
        assert!(
            neighbors(MIN_ORBIT_DISTANCE)
                .map(f32::to_bits)
                .contains(&closest.to_bits()),
            "the near-clamped separation is the bound or one of its two neighbors: {closest}"
        );
        // THE FAR CLAMP: saturate outward, then the same three pins.
        let mut parameter = camera.zoom(-1.0);
        for _ in 0..512 {
            parameter = camera.zoom(-1.0);
        }
        assert_eq!(
            parameter.to_bits(),
            MAX_ORBIT_DISTANCE.to_bits(),
            "the far clamp's parameter is exactly 48.0"
        );
        let aim = camera.aim();
        parameter = camera.zoom(-1.0);
        assert_eq!(
            parameter.to_bits(),
            MAX_ORBIT_DISTANCE.to_bits(),
            "the saturated zoom keeps returning the bound exactly"
        );
        assert_eq!(
            bits(camera.eye()),
            bits(placed_pose(&camera, aim, MAX_ORBIT_DISTANCE)),
            "the far-clamped eye is the exact clamped parameter's placement"
        );
        let farthest = camera.distance();
        assert!(
            neighbors(MAX_ORBIT_DISTANCE)
                .map(f32::to_bits)
                .contains(&farthest.to_bits()),
            "the far-clamped separation is the bound or one of its two neighbors: {farthest}"
        );
    }

    /// FRAMES bounds: the target centers on the bounds, the aim
    /// keeps its direction, and the distance covers the bounds'
    /// half-extent over the vertical half-fov with the margin.
    #[test]
    fn frame_centers_the_target_and_scales_the_distance() {
        let mut camera = NavCamera::default();
        let (base_yaw, base_pitch) = {
            let offset = std::array::from_fn(|axis| camera.target()[axis] - camera.eye()[axis]);
            viewport::editor_aim(offset)
        };
        let min = [2.0, 0.0, 2.0];
        let max = [4.0, 2.0, 4.0];
        camera.frame(min, max);
        assert_eq!(camera.target(), [3.0, 1.0, 3.0], "the target centers");
        // The aim keeps its direction to the re-placement's ulp (the
        // same recorded round-trip residual as pan's).
        let offset: [f32; 3] =
            std::array::from_fn(|axis| camera.target()[axis] - camera.eye()[axis]);
        let (yaw, pitch) = viewport::editor_aim(offset);
        assert!((yaw - base_yaw).abs() < 1e-5, "framing keeps the aim's yaw");
        assert!(
            (pitch - base_pitch).abs() < 1e-5,
            "framing keeps the aim's pitch"
        );
        let distance =
            (offset[0] * offset[0] + offset[1] * offset[1] + offset[2] * offset[2]).sqrt();
        let half = viewport::editor_half_fov();
        assert_eq!(
            distance,
            (1.0 / half * FRAME_MARGIN).clamp(MIN_ORBIT_DISTANCE, MAX_ORBIT_DISTANCE)
        );
    }

    /// The FOCUS-OWNERSHIP refusals, per channel: a drag in flight,
    /// a live play session (paused included), the import modal, and
    /// the native picker own ALL channels (the pointer and the
    /// keyboard both); chrome owns the POINTER channels over its
    /// region (the gesture AND the wheel — an outliner scroll is
    /// the panel's own gesture to claim later, never a scene zoom);
    /// a non-viewport focus owner owns the gesture START and the
    /// keyboard (F), but not the wheel (a discrete command that
    /// claims no interaction); a live text entry owns the KEYBOARD
    /// alone (F types into it; the pointer channels stay free). A
    /// live gesture owns input: F waits for its release. Focus loss
    /// cancels a live gesture: the motion after it orbits nothing.
    #[test]
    fn every_occupied_channel_refuses_its_gesture() {
        let gesture_refused = |gates: &NavGates| {
            let mut nav = EditorNav::default();
            nav.observe(&middle_down(), gates);
            nav.observe(&motion(80.0, 0.0), gates);
            !nav.take_moved()
        };
        let wheel_refused = |gates: &NavGates| {
            let mut nav = EditorNav::default();
            nav.observe(&wheel(1.0), gates);
            !nav.take_moved()
        };
        let f_refused = |gates: &NavGates| {
            let mut nav = EditorNav::default();
            nav.observe(&key_f(), gates);
            !nav.take_moved()
        };
        for (name, gates) in [
            (
                "a drag in flight owns the pointer",
                NavGates {
                    drag_in_flight: true,
                    ..free_gates()
                },
            ),
            (
                "the play session owns input, paused included",
                NavGates {
                    play_live: true,
                    ..free_gates()
                },
            ),
            (
                "a modal form owns the screen",
                NavGates {
                    modal_live: true,
                    ..free_gates()
                },
            ),
            (
                "the native picker owns input",
                NavGates {
                    picker_live: true,
                    ..free_gates()
                },
            ),
            (
                "chrome owns the pointer channels over its region",
                NavGates {
                    over_chrome: true,
                    ..free_gates()
                },
            ),
        ] {
            assert!(gesture_refused(&gates), "{name}");
            assert!(wheel_refused(&gates), "{name}");
            assert!(f_refused(&gates), "{name}");
        }
        // A non-viewport focus owner: the gesture START and the
        // keyboard refuse; the wheel stays free (it claims no
        // interaction — a discrete command, never a press).
        let gates = NavGates {
            viewport_owned: false,
            ..free_gates()
        };
        assert!(
            gesture_refused(&gates),
            "a non-viewport focus owner does not start a gesture"
        );
        assert!(f_refused(&gates), "a non-viewport owner owns the keyboard");
        assert!(!wheel_refused(&gates), "the wheel claims no interaction");
        // A live text entry owns the KEYBOARD alone: F types into it
        // (the entry's own flow), while the pointer channels stay
        // free beside it.
        let gates = NavGates {
            entry_live: true,
            ..free_gates()
        };
        assert!(f_refused(&gates), "the entry owns the F key");
        assert!(
            !gesture_refused(&gates),
            "the gesture is the pointer's channel"
        );
        assert!(!wheel_refused(&gates), "the wheel is the pointer's channel");
        // A live gesture owns input: F waits for its release.
        let mut nav = EditorNav::default();
        nav.observe(&middle_down(), &free_gates());
        nav.observe(&key_f(), &free_gates());
        assert!(
            !nav.take_moved(),
            "a live gesture owns input; F waits for its release"
        );
        // Focus loss cancels the gesture: the motion after it holds.
        let mut nav = EditorNav::default();
        nav.observe(&middle_down(), &free_gates());
        nav.observe(&focus_lost(), &free_gates());
        nav.observe(&motion(80.0, 0.0), &free_gates());
        assert!(!nav.take_moved(), "focus loss cancels the gesture");
        assert!(!nav.gesture_active());
    }

    /// The frame-selected refusal: F with nothing selected surfaces
    /// the correction path and holds the camera.
    #[test]
    fn frame_selected_with_nothing_selected_refuses_with_the_correction_path() {
        let mut nav = EditorNav::default();
        nav.observe(&key_f(), &free_gates());
        assert!(!nav.take_moved());
        assert_eq!(nav.take_refusal(), Some(FRAME_SELECTS_NOTHING));
    }

    /// The reset-on-open rule: reset returns the camera to the
    /// layout default and drops any live gesture.
    #[test]
    fn reset_returns_the_layout_camera_and_drops_the_gesture() {
        let mut nav = EditorNav::default();
        nav.observe(&middle_down(), &free_gates());
        nav.observe(&motion(80.0, 0.0), &free_gates());
        nav.observe(&wheel(1.0), &free_gates());
        nav.take_moved();
        nav.reset();
        assert!(!nav.gesture_active());
        assert_eq!(nav.camera(), NavCamera::default());
    }

    /// A Shift press mid-gesture does not flip the live gesture (the
    /// modifier is read at the press, the gesture's own start), and
    /// the InputState's shift read the router feeds matches the
    /// shell's held-key discipline.
    #[test]
    fn the_pan_modifier_is_read_at_the_press() {
        let mut gates = free_gates();
        let mut nav = EditorNav::default();
        nav.observe(&middle_down(), &gates);
        gates.shift_held = true;
        nav.observe(&motion(0.0, 60.0), &gates);
        // The gesture began as orbit: the pan modifier arrived late.
        let offset: [f32; 3] =
            std::array::from_fn(|axis| nav.camera().target()[axis] - nav.camera().eye()[axis]);
        let (_, pitch) = viewport::editor_aim(offset);
        let (_, base_pitch) = viewport::editor_aim(std::array::from_fn(|axis| {
            EDITOR_TARGET[axis] - EDITOR_EYE[axis]
        }));
        assert!(
            pitch != base_pitch,
            "the late shift kept the orbit gesture (pitch moved)"
        );
        // The InputState the router reads holds Shift exactly while
        // the key is down — the shell's own discipline.
        let mut input = InputState::new();
        input.process(&Event::KeyDown {
            timestamp: 0,
            window_id: 1,
            keycode: Some(Keycode::LShift),
            scancode: None,
            keymod: KeyModifiers::LSHIFTMOD,
            repeat: false,
            which: 0,
            raw: 0,
        });
        assert!(input.is_held(Keycode::LShift));
    }
}
