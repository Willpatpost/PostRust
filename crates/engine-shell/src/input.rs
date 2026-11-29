//! Input-intent state machine: SDL3 events in, intents out.
//!
//! Stage 1 represents input as **intent only** — WASD movement axes,
//! mouse-look deltas, key/button edges, focus transitions, resize, and
//! quit. There is no gameplay movement, collision, camera physics, or
//! character controller here (Stage 1 authorization, exclusions).
//!
//! The state machine is deliberately **event-driven and self-owned**: it
//! never queries SDL's internal keyboard or mouse device state. This is
//! what makes synthetic-event tests meaningful — pushing an event into the
//! pump dispatches through this exact path — while honoring the Stage 1
//! authorization's warning that event injection verifies dispatch, not
//! physical hardware input.
//!
//! Focus-loss discipline: on `WindowEvent::FocusLost` every held key is
//! cleared and unconsumed mouse deltas are discarded, so stuck keys and
//! stale look deltas cannot survive a focus change; fresh input is
//! required after focus is regained.
//!
//! Key-identity contract: the intent surface is keyed by `Keycode` —
//! SDL's layout-mapped virtual key. Key events carrying only a
//! scancode (`keycode: None`, a key with no layout mapping) have no
//! intent identity and are silently dropped — presses, releases, and
//! repeats alike (CA-23: the repeat counter is a mapped-key count,
//! symmetric with the mapped-only press/release edge lists);
//! scancode-level (physical-key, layout-independent) input is out of
//! scope.

use std::collections::HashSet;

use sdl3::event::{Event, WindowEvent};
use sdl3::keyboard::Keycode;
use sdl3::mouse::MouseButton;

/// One poll's worth of input intents.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputSnapshot {
    /// WASD forward axis: +1 while W is held, -1 while S is held.
    pub move_forward: i8,
    /// WASD strafe axis: +1 while D is held, -1 while A is held.
    pub move_strafe: i8,
    /// Mouse-look delta accumulated since the previous snapshot. Collected
    /// only while relative mouse capture is on; discarded on focus loss so
    /// stale deltas never carry across frames.
    pub look_delta: (f32, f32),
    /// Keys that transitioned to pressed in this snapshot.
    pub keys_pressed: Vec<Keycode>,
    /// Keys that transitioned to released in this snapshot.
    pub keys_released: Vec<Keycode>,
    /// Key-repeat events of layout-mapped keys observed in this
    /// snapshot. Repeats are counted, never reported as fresh
    /// presses; a keycode-less (scancode-only) repeat carries no
    /// intent identity and is dropped like every other
    /// keycode-less event (CA-23).
    pub key_repeats: u32,
    /// Mouse buttons pressed in this snapshot.
    pub mouse_pressed: Vec<MouseButton>,
    /// Mouse buttons released in this snapshot.
    pub mouse_released: Vec<MouseButton>,
    /// Window resize reported in this snapshot.
    pub resized: Option<(u32, u32)>,
    /// Focus regained in this snapshot.
    pub focus_gained: bool,
    /// Focus lost in this snapshot (held keys were cleared).
    pub focus_lost: bool,
    /// Window minimized in this snapshot (held keys were cleared).
    /// Per-poll NOTIFICATION edge: it fires on the poll that drained
    /// a `Minimized` event and is cleared after — an edge-pair alone
    /// cannot tell a caller whether the window is STILL minimized.
    pub minimized: bool,
    /// Window restored from minimization in this snapshot (the same
    /// per-poll notification shape as [`Self::minimized`]).
    pub restored: bool,
    /// The window's CURRENT minimized state — the final window
    /// event's word in event order, CARRIED ACROSS POLLS (E2,
    /// project review): one `Minimized` event followed by any number
    /// of empty polls still reads minimized here, until a `Restored`
    /// event arrives. This is the presentation decision's reading
    /// (the demo loops' rendering/camera-time gate); the
    /// `minimized`/`restored` edges above remain the notification
    /// surface for callers that need to know a transition happened
    /// (the input clearing, diagnostics).
    pub window_minimized: bool,
    /// A quit was requested (window close or SDL quit); sticky once set.
    pub quit_requested: bool,
}

/// Event-driven input state.
pub struct InputState {
    /// Held-key set — membership only, never iterated: snapshot ordering
    /// comes from the order-preserving event `Vec`s, so this unordered
    /// collection cannot reach determinism-sensitive output.
    keys_held: HashSet<Keycode>,
    relative_capture: bool,
    look_delta: (f32, f32),
    keys_pressed: Vec<Keycode>,
    keys_released: Vec<Keycode>,
    key_repeats: u32,
    mouse_pressed: Vec<MouseButton>,
    mouse_released: Vec<MouseButton>,
    resized: Option<(u32, u32)>,
    focus_gained: bool,
    focus_lost: bool,
    minimized: bool,
    restored: bool,
    /// The window's persistent minimized state (E2, project review):
    /// NOT cleared at poll — it survives empty polls and holds the
    /// FINAL window event's word in event order (a minimize followed
    /// by a restore in one batch ends the batch restored).
    window_minimized: bool,
    quit_requested: bool,
}

impl Default for InputState {
    fn default() -> Self {
        Self::new()
    }
}

impl InputState {
    pub fn new() -> Self {
        InputState {
            keys_held: HashSet::new(),
            relative_capture: false,
            look_delta: (0.0, 0.0),
            keys_pressed: Vec::new(),
            keys_released: Vec::new(),
            key_repeats: 0,
            mouse_pressed: Vec::new(),
            mouse_released: Vec::new(),
            resized: None,
            focus_gained: false,
            focus_lost: false,
            minimized: false,
            restored: false,
            window_minimized: false,
            quit_requested: false,
        }
    }

    pub fn is_held(&self, key: Keycode) -> bool {
        self.keys_held.contains(&key)
    }

    /// Whether look deltas are currently collected (the shell mirrors this
    /// in SDL's window relative-mouse mode).
    pub fn relative_capture(&self) -> bool {
        self.relative_capture
    }

    pub fn set_relative_capture(&mut self, on: bool) {
        self.relative_capture = on;
    }

    pub fn quit_requested(&self) -> bool {
        self.quit_requested
    }

    /// Processes one SDL event into the accumulators.
    pub fn process(&mut self, event: &Event) {
        match event {
            Event::Quit { .. } => self.quit_requested = true,
            Event::Window { win_event, .. } => self.process_window(*win_event),
            // CA-23 (the doc/code alignment): the key-identity
            // contract governs repeats too. The match arm binds
            // `keycode: Some(key)` FIRST — a keycode-less
            // (scancode-only) event has no intent identity and falls
            // to the catch-all below, dropped whole, including its
            // repeats; the pre-fix shape incremented the repeat
            // counter before the keycode check, counting
            // identity-less events the module doc promises to
            // silently drop. Repeats are a MAPPED-KEY count,
            // symmetric with the mapped-only
            // `keys_pressed`/`keys_released` edges.
            Event::KeyDown {
                keycode: Some(key),
                repeat,
                ..
            } => {
                if *repeat {
                    self.key_repeats += 1;
                } else if self.keys_held.insert(*key) {
                    self.keys_pressed.push(*key);
                }
            }
            Event::KeyUp { keycode, .. } => {
                if let Some(key) = keycode
                    && self.keys_held.remove(key)
                {
                    self.keys_released.push(*key);
                }
            }
            Event::MouseMotion { xrel, yrel, .. } => {
                if self.relative_capture {
                    self.look_delta.0 += *xrel;
                    self.look_delta.1 += *yrel;
                }
            }
            Event::MouseButtonDown { mouse_btn, .. } => self.mouse_pressed.push(*mouse_btn),
            Event::MouseButtonUp { mouse_btn, .. } => self.mouse_released.push(*mouse_btn),
            _ => {}
        }
    }

    fn process_window(&mut self, win_event: WindowEvent) {
        match win_event {
            WindowEvent::CloseRequested => self.quit_requested = true,
            WindowEvent::Resized(width, height) => {
                self.resized = Some((width.max(0) as u32, height.max(0) as u32));
            }
            WindowEvent::FocusGained => self.focus_gained = true,
            WindowEvent::FocusLost => {
                self.focus_lost = true;
                // Anti-stuck-key and stale-delta discipline: nothing held
                // before a focus loss survives it.
                self.keys_held.clear();
                self.look_delta = (0.0, 0.0);
            }
            WindowEvent::Minimized => {
                self.minimized = true;
                // The persistent state (E2): the window IS minimized
                // from this event's position in event order until a
                // restore arrives — carried across empty polls, so a
                // later poll with no window events still reports the
                // window the demos must not present for.
                self.window_minimized = true;
                // A minimized window receives no input; apply the same
                // anti-stuck-key discipline as focus loss (Stage 2).
                self.keys_held.clear();
                self.look_delta = (0.0, 0.0);
            }
            WindowEvent::Restored => {
                self.restored = true;
                // The persistent state follows event order: a restore
                // after a minimize in the same batch ends the batch
                // restored (and a lone restore while already restored
                // changes nothing).
                self.window_minimized = false;
            }
            _ => {}
        }
    }

    /// The shell calls this between polls, before dispatching the next batch.
    /// Each drained edge list can then grow directly in the caller's storage.
    pub(crate) fn reuse_edge_buffers(&mut self, previous: &mut InputSnapshot) {
        fn reuse<T>(drained: &mut Vec<T>, previous: &mut Vec<T>) {
            debug_assert!(drained.is_empty());
            previous.clear();
            std::mem::swap(drained, previous);
        }

        reuse(&mut self.keys_pressed, &mut previous.keys_pressed);
        reuse(&mut self.keys_released, &mut previous.keys_released);
        reuse(&mut self.mouse_pressed, &mut previous.mouse_pressed);
        reuse(&mut self.mouse_released, &mut previous.mouse_released);
    }

    /// Drains the accumulators into a snapshot for this frame.
    pub fn poll(&mut self) -> InputSnapshot {
        let move_forward = i8::from(self.keys_held.contains(&Keycode::W))
            - i8::from(self.keys_held.contains(&Keycode::S));
        let move_strafe = i8::from(self.keys_held.contains(&Keycode::D))
            - i8::from(self.keys_held.contains(&Keycode::A));
        let snapshot = InputSnapshot {
            move_forward,
            move_strafe,
            look_delta: self.look_delta,
            keys_pressed: std::mem::take(&mut self.keys_pressed),
            keys_released: std::mem::take(&mut self.keys_released),
            key_repeats: self.key_repeats,
            mouse_pressed: std::mem::take(&mut self.mouse_pressed),
            mouse_released: std::mem::take(&mut self.mouse_released),
            resized: self.resized,
            focus_gained: self.focus_gained,
            focus_lost: self.focus_lost,
            minimized: self.minimized,
            restored: self.restored,
            // The persistent window state (E2): copied, never cleared —
            // it holds the final window event's word across empty
            // polls, so the presentation decision reads the window,
            // not the transition.
            window_minimized: self.window_minimized,
            quit_requested: self.quit_requested,
        };
        self.look_delta = (0.0, 0.0);
        self.key_repeats = 0;
        self.resized = None;
        self.focus_gained = false;
        self.focus_lost = false;
        self.minimized = false;
        self.restored = false;
        snapshot
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sdl3::keyboard::{Mod, Scancode};

    /// CA-23 — the repeat count follows the key-identity contract:
    /// one MAPPED repeat counts; one UNMAPPED (keycode-less) repeat
    /// is dropped whole — no counter movement, no press — exactly
    /// like an ordinary unmapped press. The pre-fix shape incremented
    /// the repeat counter BEFORE the keycode check, so the
    /// scancode-only repeat was counted while the module doc promised
    /// keycode-less events are "silently dropped"; this test fails on
    /// that pre-fix shape (the second poll would read
    /// `key_repeats: 1`).
    ///
    /// Driven through the identical production `process` branch
    /// rather than SDL's event queue: the sdl3 wrapper's queue
    /// conversion refuses `keycode: None` (`to_ll` returns None for a
    /// keyboard event without a keycode), so a keycode-less KeyDown
    /// cannot be synthesized through the pump at all — real hardware
    /// delivers such events for keys with no layout mapping, which is
    /// exactly the shape the contract covers.
    #[test]
    fn repeat_counting_follows_the_key_identity_contract() {
        let key_down = |keycode: Option<Keycode>, repeat: bool| Event::KeyDown {
            timestamp: 0,
            window_id: 0,
            keycode,
            scancode: Some(Scancode::W),
            keymod: Mod::empty(),
            repeat,
            which: 0,
            raw: 0,
        };
        let mut state = InputState::new();

        // One mapped press, then one mapped repeat — each in its own
        // snapshot, the pump cadence.
        state.process(&key_down(Some(Keycode::W), false));
        let snapshot = state.poll();
        assert_eq!(snapshot.keys_pressed, vec![Keycode::W], "the press lands");
        state.process(&key_down(Some(Keycode::W), true));
        let snapshot = state.poll();
        assert_eq!(snapshot.key_repeats, 1, "a mapped repeat counts");
        assert!(snapshot.keys_pressed.is_empty(), "a repeat is not a press");
        assert_eq!(snapshot.move_forward, 1, "the key remains held");

        // One unmapped repeat (keycode-less — the audit's witness
        // shape): no intent identity, dropped whole before the
        // counter.
        state.process(&key_down(None, true));
        let snapshot = state.poll();
        assert_eq!(
            snapshot.key_repeats, 0,
            "a keycode-less repeat is silently dropped"
        );
        assert!(snapshot.keys_pressed.is_empty());

        // One ordinary unmapped press: equally invisible — no
        // counter, no edge, and the mapped key's held state is
        // untouched.
        state.process(&key_down(None, false));
        let snapshot = state.poll();
        assert_eq!(snapshot.key_repeats, 0);
        assert!(snapshot.keys_pressed.is_empty());
        assert!(state.is_held(Keycode::W));
        assert_eq!(
            snapshot.move_forward, 1,
            "the keycode-less events changed nothing observable"
        );
    }
}
