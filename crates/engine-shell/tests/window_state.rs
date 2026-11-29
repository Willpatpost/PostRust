//! E2 (project review §E2) — the window's minimized STATE across
//! event polls, through the shell's public input API.
//!
//! The shell's `minimized`/`restored` snapshot fields are per-poll
//! NOTIFICATION edges (cleared after each poll). The demo loops read
//! that edge as if it described the current window, so one minimize
//! followed by empty polls re-requests rendering, camera time, scene
//! preparation, and audio dispatch while the window is still
//! minimized — the audit's observed witness: one
//! `WindowEvent::Minimized` followed by three polls (no restore)
//! read `[true, false, false]` on the edge.
//!
//! These tests pin the fixed contract — `InputSnapshot::
//! window_minimized` carries the window's persistent state (the
//! final window event's word, in event order) — while holding the
//! notification edges EXACTLY as they are, so callers that need a
//! transition signal keep it. Synthetic events pushed through the
//! real pump dispatch through the identical production path (the
//! Stage 1 authorization: event dispatch, not physical hardware
//! input).

mod common;

use engine_shell::ShellApp;
use sdl3::event::{Event, WindowEvent};
use sdl3::keyboard::{Keycode, Mod, Scancode};

fn lock() -> std::sync::MutexGuard<'static, ()> {
    common::sdl_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn window(win_event: WindowEvent) -> Event {
    Event::Window {
        timestamp: 0,
        window_id: 0,
        win_event,
    }
}

fn key_down(key: Keycode) -> Event {
    Event::KeyDown {
        timestamp: 0,
        window_id: 0,
        keycode: Some(key),
        scancode: Some(Scancode::W),
        keymod: Mod::empty(),
        repeat: false,
        which: 0,
        raw: 0,
    }
}

fn push(app: &mut ShellApp, event: Event) {
    app.push_event(event).expect("synthetic push");
}

/// THE WITNESS (§E2, observed against the compiled shell): one
/// `WindowEvent::Minimized` followed by three polls, no restore
/// event. The notification edge read `[true, false, false]` — and
/// the demos used that edge as the window's state, so the first
/// empty poll re-requested rendering and camera time while still
/// minimized. The fixed contract: the persistent state reads
/// minimized on EVERY poll until a restore arrives.
#[test]
fn minimized_state_persists_across_empty_polls() {
    let _guard = lock();
    let mut app = common::dummy_app("e2-persistent-state");
    push(&mut app, window(WindowEvent::Minimized));
    let states: Vec<bool> = (0..3).map(|_| app.frame().window_minimized).collect();
    assert_eq!(
        states,
        [true, true, true],
        "one minimize, three polls, no restore: the window is minimized the whole way"
    );
}

/// The notification edges stay EXACTLY as they were (§E2's
/// preservation half): callers that need to KNOW a minimize happened
/// — the held-key clearing, the diagnostics — keep the per-poll
/// edge. This pins the audit's observed `[true, false, false]` shape
/// on the edge itself, so the state field can never silently replace
/// the notification surface.
#[test]
fn minimize_edges_remain_per_poll_notifications() {
    let _guard = lock();
    let mut app = common::dummy_app("e2-edge-notifications");
    push(&mut app, window(WindowEvent::Minimized));
    let edges: Vec<(bool, bool)> = (0..3)
        .map(|_| {
            let snapshot = app.frame();
            (snapshot.minimized, snapshot.restored)
        })
        .collect();
    assert_eq!(
        edges,
        [(true, false), (false, false), (false, false)],
        "the audit's observed edge shape, unchanged — edges are transitions, not state"
    );
}

/// The acceptance's first sequence: minimize → empty polls →
/// restore. The state follows the window across the whole interval,
/// and the restore ENDS it (on the restore's own poll, not later).
#[test]
fn restore_ends_the_suspended_state() {
    let _guard = lock();
    let mut app = common::dummy_app("e2-restore-ends-suspension");
    push(&mut app, window(WindowEvent::Minimized));
    let suspended: Vec<bool> = (0..2).map(|_| app.frame().window_minimized).collect();
    assert_eq!(
        suspended,
        [true, true],
        "still minimized across the empty polls"
    );
    push(&mut app, window(WindowEvent::Restored));
    let snapshot = app.frame();
    assert!(
        !snapshot.window_minimized,
        "the restore ends the suspended state on its own poll"
    );
    assert!(
        snapshot.restored && !snapshot.minimized,
        "the restore notification edge fires once"
    );
    let settled = app.frame();
    assert!(
        !settled.window_minimized && !settled.restored,
        "state and edge both settle after the transition"
    );
}

/// Both ORDERS of opposite events in one batch (the acceptance's
/// ordering case): the state is the FINAL window event's word in
/// event order, while both notification edges fire either way. The
/// edge pair alone cannot distinguish the two orders — the state
/// can, and the presentation decision follows the state.
#[test]
fn opposite_window_events_in_one_batch_keep_their_order() {
    let _guard = lock();
    let mut app = common::dummy_app("e2-batch-order");
    push(&mut app, window(WindowEvent::Minimized));
    push(&mut app, window(WindowEvent::Restored));
    let snapshot = app.frame();
    assert!(
        !snapshot.window_minimized,
        "minimize then restore in one batch: the restore is the window's final word — presented"
    );
    assert!(
        snapshot.minimized && snapshot.restored,
        "both notification edges fired either way"
    );
    push(&mut app, window(WindowEvent::Restored));
    push(&mut app, window(WindowEvent::Minimized));
    let snapshot = app.frame();
    assert!(
        snapshot.window_minimized,
        "restore then minimize in one batch: the minimize is the window's final word — suspended"
    );
    assert!(
        snapshot.minimized && snapshot.restored,
        "both notification edges fired either way"
    );
}

/// The anti-stuck-key discipline holds across the WHOLE suspended
/// interval (the preserved focus-loss/minimize clearing): keys held
/// before the minimize are cleared at the event and STAY cleared on
/// the empty polls — a minimized window receives no input, and the
/// state field must never re-arm held keys.
#[test]
fn held_input_stays_cleared_while_minimized() {
    let _guard = lock();
    let mut app = common::dummy_app("e2-held-input-cleared");
    push(&mut app, key_down(Keycode::W));
    let snapshot = app.frame();
    assert_eq!(
        snapshot.move_forward, 1,
        "the key is held before the minimize"
    );
    push(&mut app, window(WindowEvent::Minimized));
    let snapshot = app.frame();
    assert_eq!(
        snapshot.move_forward, 0,
        "the minimize clears held keys (the edge half, unchanged)"
    );
    let snapshot = app.frame();
    assert_eq!(
        snapshot.move_forward, 0,
        "nothing re-arms while the window is minimized"
    );
}
