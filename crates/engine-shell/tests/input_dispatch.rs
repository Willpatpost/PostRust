//! Stage 1 input tests — synthetic-event dispatch through the real event
//! path (Stage 1 authorization, item 4).
//!
//! These verify the input state machine and the application loop. They do
//! NOT verify physical hardware input: pushing an event dispatches it, but
//! does not update SDL's device state. GUI/hardware evidence is separate
//! (see docs/TECH-ARCHITECTURE §6, Stage 1 record; that doc was swept
//! 2026-11-28, recoverable at `ba46501`).

mod common;
#[path = "common/host_alloc.rs"]
mod host_alloc;

use std::time::Duration;

use engine_shell::input::{CaptureTransition, RelativeCapture};
use engine_shell::{InputEdge, InputSnapshot, QuitReason, ShellApp};
use sdl3::event::{Event, WindowEvent};
use sdl3::keyboard::{Keycode, Mod, Scancode};
use sdl3::mouse::{MouseButton, MouseState};

fn lock() -> std::sync::MutexGuard<'static, ()> {
    common::sdl_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn scancode_for(key: Keycode) -> Scancode {
    match key {
        Keycode::W => Scancode::W,
        Keycode::A => Scancode::A,
        Keycode::S => Scancode::S,
        Keycode::D => Scancode::D,
        Keycode::Escape => Scancode::Escape,
        _ => Scancode::Unknown,
    }
}

fn key_down(key: Keycode, repeat: bool) -> Event {
    Event::KeyDown {
        timestamp: 0,
        window_id: 0,
        keycode: Some(key),
        scancode: Some(scancode_for(key)),
        keymod: Mod::empty(),
        repeat,
        which: 0,
        raw: 0,
    }
}

fn key_up(key: Keycode) -> Event {
    Event::KeyUp {
        timestamp: 0,
        window_id: 0,
        keycode: Some(key),
        scancode: Some(scancode_for(key)),
        keymod: Mod::empty(),
        repeat: false,
        which: 0,
        raw: 0,
    }
}

fn window_event(win_event: WindowEvent) -> Event {
    Event::Window {
        timestamp: 0,
        window_id: 0,
        win_event,
    }
}

fn motion(x: f32, y: f32, xrel: f32, yrel: f32) -> Event {
    Event::MouseMotion {
        timestamp: 0,
        window_id: 0,
        which: 0,
        mousestate: MouseState::from_sdl_state(0),
        x,
        y,
        xrel,
        yrel,
    }
}

fn button_down(button: MouseButton) -> Event {
    Event::MouseButtonDown {
        timestamp: 0,
        window_id: 0,
        which: 0,
        mouse_btn: button,
        clicks: 1,
        x: 17.0,
        y: 24.0,
    }
}

fn button_up(button: MouseButton) -> Event {
    Event::MouseButtonUp {
        timestamp: 0,
        window_id: 0,
        which: 0,
        mouse_btn: button,
        clicks: 1,
        x: 18.0,
        y: 25.0,
    }
}

/// Push one synthetic event, then pump one frame.
fn dispatch(app: &mut ShellApp, event: Event) -> InputSnapshot {
    app.push_event(event).expect("synthetic push");
    app.frame()
}

fn drive_capture(
    app: &mut ShellApp,
    capture: &mut RelativeCapture,
    active: bool,
    focused: bool,
    snapshot: &InputSnapshot,
) -> CaptureTransition {
    let transition = capture.update(active, focused, snapshot);
    if transition != CaptureTransition::Unchanged {
        app.set_relative_mouse(capture.captured());
    }
    transition
}

#[test]
fn wasd_axes_and_key_edges() {
    let _guard = lock();
    let mut app = common::dummy_app("wasd");

    let snap = dispatch(&mut app, key_down(Keycode::W, false));
    assert_eq!(snap.move_forward, 1);
    assert_eq!(snap.keys_pressed, vec![Keycode::W]);
    assert!(app.is_held(Keycode::W));

    let snap = dispatch(&mut app, key_down(Keycode::S, false));
    assert_eq!(snap.move_forward, 0, "W and S cancel");

    let snap = dispatch(&mut app, key_up(Keycode::W));
    assert_eq!(snap.move_forward, -1);
    assert_eq!(snap.keys_released, vec![Keycode::W]);

    let snap = dispatch(&mut app, key_down(Keycode::D, false));
    assert_eq!(snap.move_strafe, 1);

    let snap = dispatch(&mut app, key_down(Keycode::A, false));
    assert_eq!(snap.move_strafe, 0, "D and A cancel");
}

#[test]
fn key_repeats_are_counted_not_repressed() {
    let _guard = lock();
    let mut app = common::dummy_app("repeat");

    dispatch(&mut app, key_down(Keycode::W, false));
    let snap = dispatch(&mut app, key_down(Keycode::W, true));
    assert_eq!(snap.key_repeats, 1);
    assert!(
        snap.keys_pressed.is_empty(),
        "a repeat is not a fresh press"
    );
    assert_eq!(snap.move_forward, 1, "the key remains held");
}

// CA-23's unmapped-repeat cases (keycode-less KeyDown events) live in
// the library battery as inline `input` tests: the sdl3 wrapper's
// queue conversion refuses `keycode: None` (`to_ll` returns None for
// a keyboard event without a keycode), so those shapes cannot be
// synthesized through SDL's event queue at all — the state machine is
// driven directly through the identical production `process` branch
// there, while this file keeps the full pump-path coverage for every
// pushable shape.
//
// The M2 extension follows the same split: `TextInput` events are
// equally unwrappable (`to_ll`'s catch-all returns None), and the
// focus-ownership/cancellation surface is CONSUMER-side state
// (`set_focus_owner`/`begin_interaction`/`end_interaction`) with no
// SDL event shape at all — both live in the library battery as
// inline `input` tests. This file covers the pushable half of the M2
// surface: the absolute pointer position (motion and button events
// carry window coordinates through the real pump).

#[test]
fn look_deltas_require_relative_capture_and_do_not_accumulate() {
    let _guard = lock();
    let mut app = common::dummy_app("look");

    let snap = dispatch(&mut app, motion(0.0, 0.0, 9.0, 9.0));
    assert_eq!(
        snap.look_delta,
        (0.0, 0.0),
        "deltas are ignored while uncaptured"
    );

    app.set_relative_mouse(true);
    assert!(app.relative_mouse());
    let snap = dispatch(&mut app, motion(0.0, 0.0, 3.5, -2.0));
    assert_eq!(snap.look_delta, (3.5, -2.0));
    let snap = dispatch(&mut app, motion(0.0, 0.0, 1.0, 1.0));
    assert_eq!(
        snap.look_delta,
        (1.0, 1.0),
        "deltas are consumed per snapshot"
    );

    app.set_relative_mouse(false);
    let snap = dispatch(&mut app, motion(0.0, 0.0, 9.0, 9.0));
    assert_eq!(
        snap.look_delta,
        (0.0, 0.0),
        "capture release gates deltas again"
    );
}

#[test]
fn focus_loss_clears_held_keys_and_pending_deltas() {
    let _guard = lock();
    let mut app = common::dummy_app("focus-loss");
    app.set_relative_mouse(true);

    let snap = dispatch(&mut app, key_down(Keycode::W, false));
    assert_eq!(snap.move_forward, 1);

    app.push_event(motion(0.0, 0.0, 2.0, 2.0))
        .expect("push motion");
    app.push_event(window_event(WindowEvent::FocusLost))
        .expect("push focus loss");
    let snap = app.frame();
    assert!(snap.focus_lost);
    assert_eq!(
        snap.look_delta,
        (0.0, 0.0),
        "pending deltas are discarded on focus loss"
    );
    assert!(
        !app.is_held(Keycode::W),
        "held keys are cleared on focus loss"
    );
    let snap = app.frame();
    assert_eq!(snap.move_forward, 0);
}

#[test]
fn focus_regain_requires_a_fresh_press() {
    let _guard = lock();
    let mut app = common::dummy_app("focus-regain");

    dispatch(&mut app, key_down(Keycode::W, false));
    dispatch(&mut app, window_event(WindowEvent::FocusLost));
    let snap = dispatch(&mut app, window_event(WindowEvent::FocusGained));
    assert!(snap.focus_gained);
    assert_eq!(
        snap.move_forward, 0,
        "focus regain does not resurrect held keys"
    );

    let snap = dispatch(&mut app, key_down(Keycode::W, false));
    assert_eq!(snap.move_forward, 1, "a fresh press works after regain");

    // Keep relative mode requested to model events queued before the
    // consumer can release capture at the end of a poll.
    app.set_relative_mouse(true);
    use WindowEvent::{FocusGained, FocusLost, Minimized, Restored};
    for (loss, partial, recovery) in [
        (FocusLost, Restored, FocusGained),
        (Minimized, FocusGained, Restored),
    ] {
        for event in [
            window_event(loss),
            key_down(Keycode::W, false),
            motion(1.0, 2.0, 8.0, 9.0),
        ] {
            app.push_event(event).unwrap();
        }
        let inactive = app.frame();
        assert_eq!(inactive.move_forward, 0);
        assert!(inactive.keys_pressed.is_empty());
        assert_eq!(inactive.look_delta, (0.0, 0.0));

        // A restore cannot grant keyboard focus or vice versa. Only
        // events after the actual recovery in this poll reach Play.
        for event in [
            window_event(partial),
            key_down(Keycode::W, false),
            key_down(Keycode::W, true),
            motion(3.0, 4.0, 8.0, 9.0),
            window_event(recovery),
            key_down(Keycode::D, false),
            motion(5.0, 6.0, 2.0, -3.0),
        ] {
            app.push_event(event).unwrap();
        }
        let active = app.frame();
        assert_eq!(active.keys_pressed, [Keycode::D]);
        assert_eq!(active.key_repeats, 1);
        assert_eq!((active.move_forward, active.move_strafe), (0, 1));
        assert_eq!(active.look_delta, (2.0, -3.0));
        assert!(!app.is_held(Keycode::W));
        assert_eq!(app.frame().move_forward, 0);
    }
}

#[test]
fn resize_is_reported_once() {
    let _guard = lock();
    let mut app = common::dummy_app("resize");

    let snap = dispatch(&mut app, window_event(WindowEvent::Resized(1024, 768)));
    assert_eq!(snap.resized, Some((1024, 768)));
    let snap = app.frame();
    assert_eq!(snap.resized, None, "resize is reported once");
}

#[test]
fn close_request_quits_stickily() {
    let _guard = lock();
    let mut app = common::dummy_app("close");

    let snap = dispatch(&mut app, window_event(WindowEvent::CloseRequested));
    assert!(snap.quit_requested);
    let snap = app.frame();
    assert!(snap.quit_requested, "quit is sticky once requested");
}

#[test]
fn sdl_quit_event_quits() {
    let _guard = lock();
    let mut app = common::dummy_app("sdl-quit");

    let snap = dispatch(&mut app, Event::Quit { timestamp: 0 });
    assert!(snap.quit_requested);
}

#[test]
fn mouse_button_edges_are_reported() {
    let _guard = lock();
    let mut app = common::dummy_app("mouse-edges");

    let snap = dispatch(&mut app, button_down(MouseButton::Left));
    assert_eq!(snap.mouse_pressed, vec![MouseButton::Left]);
    let snap = dispatch(&mut app, button_up(MouseButton::Left));
    assert_eq!(snap.mouse_released, vec![MouseButton::Left]);
}

/// M2 absolute pointer position: motion and button events carry
/// their window coordinates into the snapshot, the latest
/// positioned event wins, and an empty poll CARRIES the position
/// forward (persistent state, the `window_minimized` pattern —
/// the gizmo's hover hit-testing reads it every frame, not only
/// on the events' own frame). The coordinates are SDL's window
/// coordinates verbatim; the conversion to renderer pixels is
/// the consumer's extent/logical ratio (the hub's `button_at`
/// precedent — the shell reports, the panel converts).
#[test]
fn absolute_pointer_position_tracks_motion_and_buttons() {
    let _guard = lock();
    let mut app = common::dummy_app("pointer");

    let snap = dispatch(&mut app, motion(100.0, 200.0, 0.0, 0.0));
    assert_eq!(snap.pointer_position, Some((100.0, 200.0)));
    let snap = dispatch(&mut app, button_down(MouseButton::Left));
    assert_eq!(
        snap.pointer_position,
        Some((17.0, 24.0)),
        "button events carry their position"
    );
    let snap = dispatch(&mut app, button_up(MouseButton::Left));
    assert_eq!(snap.pointer_position, Some((18.0, 25.0)));
    let snap = app.frame();
    assert_eq!(
        snap.pointer_position,
        Some((18.0, 25.0)),
        "an empty poll carries the position forward"
    );
}

/// M2 "dragging beyond the viewport" (the CPU-side half): the
/// position is never clamped to the window — SDL's
/// out-of-window coordinates (a drag held past the edge; the
/// dummy window here is 640×480) pass through verbatim, so the
/// gizmo's hit math sees the honest pointer wherever the drag
/// wanders. The physical beyond-viewport drag is the owner's rig
/// leg; this witness pins the dispatch truth that leg exercises.
#[test]
fn pointer_position_is_unclamped_beyond_the_window_bounds() {
    let _guard = lock();
    let mut app = common::dummy_app("pointer-beyond");

    let snap = dispatch(&mut app, motion(-40.0, 1000.0, 0.0, 0.0));
    assert_eq!(
        snap.pointer_position,
        Some((-40.0, 1000.0)),
        "left of and below the window, unclamped"
    );
    let snap = dispatch(&mut app, motion(2000.0, -5.0, 0.0, 0.0));
    assert_eq!(
        snap.pointer_position,
        Some((2000.0, -5.0)),
        "right of and above the window, unclamped"
    );
    let snap = app.frame();
    assert_eq!(
        snap.pointer_position,
        Some((2000.0, -5.0)),
        "carried across the empty poll"
    );
}

#[test]
fn paced_loop_runs_and_stops_via_callback() {
    let _guard = lock();
    let mut app = common::dummy_app("loop-callback");
    let mut frames = 0;
    let summary = app.run(|_, _| {
        frames += 1;
        if frames >= 10 {
            engine_shell::LoopControl::Quit
        } else {
            engine_shell::LoopControl::Continue
        }
    });
    assert_eq!(summary.frames, 10);
    assert_eq!(summary.quit_reason, QuitReason::Callback);
    assert_eq!(summary.frame_stats.count, 10);
    assert!(
        summary.wall_duration >= Duration::from_millis(150),
        "pacing must actually sleep: {:?}",
        summary.wall_duration
    );
}

#[test]
fn paced_loop_stops_on_close_request() {
    let _guard = lock();
    let mut app = common::dummy_app("loop-close");
    app.push_event(window_event(WindowEvent::CloseRequested))
        .expect("push close");
    let summary = app.run(|_, _| engine_shell::LoopControl::Continue);
    assert_eq!(summary.quit_reason, QuitReason::Requested);
    assert_eq!(summary.frames, 1, "the close is honored by the first frame");
}

#[test]
fn final_frame_is_not_paced_after_the_quit_decision() {
    // SHELL-08 (nov29audit): the loop paces (sleeps toward the next
    // frame's absolute target) AFTER the quit decision — a run that
    // quits on its first frame still sleeps a full frame target for
    // a frame never presented, so the wall duration and the final
    // interval include a sleep no consumer observes. The quit
    // decision must be the loop's last act. Wall-clock evidence, the
    // same class the paced-loop assertions above use: at a 10 FPS
    // target (100 ms) the paced exit sleeps to the 100 ms mark while
    // the unpaced exit ends at the one frame's pump+callback work —
    // an order-of-magnitude margin, not a threshold race.
    let _guard = lock();
    let mut app = ShellApp::new(engine_shell::ShellConfig {
        title: "shell08-exit-pace".to_string(),
        width: 640,
        height: 480,
        target_fps: 10,
        driver: engine_shell::DriverPreference::Dummy,
    })
    .expect("dummy-driver shell must initialize in headless environments");
    let summary = app.run(|_, _| engine_shell::LoopControl::Quit);
    assert_eq!(summary.frames, 1, "the callback quits on the first frame");
    assert!(
        summary.wall_duration < Duration::from_millis(100),
        "the final frame must not be paced after the quit decision: {:?}",
        summary.wall_duration
    );
}

#[test]
fn close_request_is_reported_as_requested_when_callback_quits() {
    // Stage 1 corrective pass, review finding 3: when the frame callback
    // quits upon observing a close request, the reported cause must be
    // QuitReason::Requested, not Callback.
    let _guard = lock();
    let mut app = common::dummy_app("quit-reason");
    app.push_event(window_event(WindowEvent::CloseRequested))
        .expect("push close");
    let summary = app.run(|_, snap| {
        if snap.quit_requested {
            engine_shell::LoopControl::Quit
        } else {
            engine_shell::LoopControl::Continue
        }
    });
    assert_eq!(summary.quit_reason, QuitReason::Requested);
}

#[test]
fn focus_transitions_are_recorded_in_diagnostics() {
    // Stage 1 corrective pass, review finding 4: focus loss/regain are
    // recorded through the shell's diagnostics; core input behavior is
    // unchanged. SDL itself may enqueue window events (e.g. an initial
    // focus-gain) when a window is created, so the queue is drained
    // BEFORE diagnostics are enabled — only the synthetic transitions
    // below are then recorded.
    let _guard = lock();
    let mut app = common::dummy_app("focus-diag");
    app.frame(); // drain SDL-generated window events
    app.set_diag_level(engine_shell::Level::Info);
    app.push_event(window_event(WindowEvent::FocusLost))
        .expect("push focus lost");
    app.push_event(window_event(WindowEvent::FocusGained))
        .expect("push focus gained");
    let snap = app.frame();
    assert!(snap.focus_lost);
    assert!(snap.focus_gained);
    let records = app.diagnostics().records();
    assert_eq!(records.len(), 2);
    assert!(records[0].message.contains("focus lost"));
    assert!(records[1].message.contains("focus regained"));
}

/// Counts only Rust allocations inside the frame pump. SDL event injection,
/// snapshot checks and reporting all run outside the measuring window.
#[test]
fn warmed_input_frame_allocation_census() {
    let _guard = lock();
    let mut app = common::dummy_app("input allocation census");
    let mut snapshot = InputSnapshot::default();
    for (key_edge, cycles) in [(false, 0), (true, 0), (false, 1), (false, 32)] {
        let mut totals = (0, 0);
        // A press/release pair warms held-key membership and both edge directions.
        for frame in 0..34 {
            if key_edge {
                let event = if frame % 2 == 0 {
                    key_down(Keycode::W, false)
                } else {
                    key_up(Keycode::W)
                };
                app.push_event(event).unwrap();
            }
            for _ in 0..cycles {
                for event in [
                    key_down(Keycode::W, false),
                    button_down(MouseButton::Left),
                    key_up(Keycode::W),
                    button_up(MouseButton::Left),
                ] {
                    app.push_event(event).unwrap();
                }
            }
            let scope = host_alloc::HostAllocScope::new();
            app.frame_into(&mut snapshot);
            let (count, bytes) = scope.totals();
            drop(scope);
            if frame >= 2 {
                totals.0 += count;
                totals.1 += bytes;
            }
            let pressed = usize::from(key_edge && frame % 2 == 0);
            let released = usize::from(key_edge && frame % 2 == 1);
            assert_eq!(snapshot.keys_pressed.len(), cycles + pressed);
            assert_eq!(snapshot.keys_released.len(), cycles + released);
            assert_eq!(snapshot.mouse_pressed.len(), cycles);
            assert_eq!(snapshot.mouse_released.len(), cycles);
        }
        eprintln!(
            "single key edge={key_edge}, mixed cycles={cycles}: 32 frames, {totals:?} (allocations, requested bytes)"
        );
        assert_eq!(totals, (0, 0));
    }
}

#[test]
fn reusing_an_edited_snapshot_preserves_event_order_and_frame_boundaries() {
    let _guard = lock();
    let mut app = common::dummy_app("reusable input");
    app.frame();
    app.set_relative_mouse(true);
    app.push_event(key_down(Keycode::W, false)).unwrap();
    let retained = app.frame();
    let mut snapshot = retained.clone();

    // Application mappers can change any public field between polls.
    snapshot.keys_pressed.push(Keycode::Escape);
    snapshot.mouse_released.push(MouseButton::Right);
    snapshot.quit_requested = true;
    for event in [
        key_down(Keycode::D, false),
        key_down(Keycode::A, false),
        key_down(Keycode::A, true),
        key_up(Keycode::D),
        key_up(Keycode::W),
        button_down(MouseButton::Right),
        button_down(MouseButton::Left),
        button_up(MouseButton::Left),
        button_up(MouseButton::Right),
        motion(0.0, 0.0, 5.0, -1.0),
        window_event(WindowEvent::FocusLost),
        window_event(WindowEvent::FocusGained),
        window_event(WindowEvent::Minimized),
        window_event(WindowEvent::Restored),
        window_event(WindowEvent::Resized(321, 123)),
        motion(0.0, 0.0, 2.0, -3.0),
    ] {
        app.push_event(event).unwrap();
    }
    let mut observed_buttons = Vec::new();
    app.frame_into_with_events(&mut snapshot, |event, _input| match event {
        Event::MouseButtonDown {
            mouse_btn, x, y, ..
        } => {
            observed_buttons.push((true, *mouse_btn, *x, *y));
        }
        Event::MouseButtonUp {
            mouse_btn, x, y, ..
        } => {
            observed_buttons.push((false, *mouse_btn, *x, *y));
        }
        _ => {}
    });
    assert_eq!(
        observed_buttons,
        [
            (true, MouseButton::Right, 17.0, 24.0),
            (true, MouseButton::Left, 17.0, 24.0),
            (false, MouseButton::Left, 18.0, 25.0),
            (false, MouseButton::Right, 18.0, 25.0),
        ]
    );
    assert_eq!(
        snapshot,
        InputSnapshot {
            keys_pressed: vec![Keycode::D, Keycode::A],
            keys_released: vec![Keycode::D, Keycode::W],
            key_repeats: 1,
            mouse_pressed: vec![MouseButton::Right, MouseButton::Left],
            mouse_released: vec![MouseButton::Left, MouseButton::Right],
            // The same events in their SDL order (FA-18): the two
            // presses, the two releases, then the two motions.
            input_edges: vec![
                InputEdge::Press {
                    button: MouseButton::Right,
                    position: (17.0, 24.0),
                    focus_owner: None,
                },
                InputEdge::Press {
                    button: MouseButton::Left,
                    position: (17.0, 24.0),
                    focus_owner: None,
                },
                InputEdge::Release {
                    button: MouseButton::Left,
                    position: (18.0, 25.0),
                    focus_owner: None,
                },
                InputEdge::Release {
                    button: MouseButton::Right,
                    position: (18.0, 25.0),
                    focus_owner: None,
                },
                InputEdge::Motion {
                    position: (0.0, 0.0),
                    focus_owner: None,
                },
                InputEdge::FocusLost,
                InputEdge::FocusLost,
                InputEdge::Motion {
                    position: (0.0, 0.0),
                    focus_owner: None,
                },
            ],
            look_delta: (2.0, -3.0),
            // The batch's last positioned event — the motion trailing
            // the resize — leaves the pointer at its coordinates,
            // carried into the next polls (the M2 absolute-position
            // contract; the pre-M2 pin predates the field).
            pointer_position: Some((0.0, 0.0)),
            resized: Some((321, 123)),
            focus_lost: true,
            focus_gained: true,
            minimized: true,
            restored: true,
            ..InputSnapshot::default()
        }
    );
    app.push_event(Event::Quit { timestamp: 0 }).unwrap();
    for _ in 0..2 {
        app.frame_into(&mut snapshot);
        assert_eq!(
            snapshot,
            InputSnapshot {
                quit_requested: true,
                pointer_position: Some((0.0, 0.0)),
                ..InputSnapshot::default()
            }
        );
    }
    assert_eq!(retained.keys_pressed, [Keycode::W]);
    assert_eq!(retained.move_forward, 1);
}

#[test]
fn relative_capture_tracks_focus_minimize_and_play_transitions() {
    let _guard = lock();
    let mut app = common::dummy_app("relative-capture-transitions");
    let mut capture = RelativeCapture::default();
    let idle = InputSnapshot::default();

    assert!(!app.relative_mouse());
    assert_eq!(
        drive_capture(&mut app, &mut capture, true, true, &idle),
        CaptureTransition::Captured
    );
    assert!(app.relative_mouse());
    assert!(capture.focused() && capture.captured());
    assert_eq!(
        drive_capture(&mut app, &mut capture, true, true, &idle),
        CaptureTransition::Unchanged
    );

    let resized = InputSnapshot {
        resized: Some((1920, 1080)),
        ..InputSnapshot::default()
    };
    assert_eq!(
        drive_capture(&mut app, &mut capture, true, true, &resized),
        CaptureTransition::Unchanged,
        "resize alone does not change capture"
    );

    let lost = InputSnapshot {
        focus_lost: true,
        ..InputSnapshot::default()
    };
    assert_eq!(
        drive_capture(&mut app, &mut capture, true, false, &lost),
        CaptureTransition::Released,
        "focus loss releases capture even while Play is active"
    );
    assert!(!app.relative_mouse());
    assert!(!capture.focused() && !capture.captured());
    assert_eq!(
        drive_capture(&mut app, &mut capture, true, false, &idle),
        CaptureTransition::Unchanged,
        "an empty unfocused poll must not recapture"
    );
    assert!(!app.relative_mouse());

    let gained = InputSnapshot {
        focus_gained: true,
        ..InputSnapshot::default()
    };
    assert_eq!(
        drive_capture(&mut app, &mut capture, true, true, &gained),
        CaptureTransition::Captured
    );
    assert!(app.relative_mouse());

    let minimized = InputSnapshot {
        minimized: true,
        window_minimized: true,
        ..InputSnapshot::default()
    };
    assert_eq!(
        drive_capture(&mut app, &mut capture, true, true, &minimized),
        CaptureTransition::Released
    );
    assert!(!app.relative_mouse());
    let still_minimized = InputSnapshot {
        window_minimized: true,
        ..InputSnapshot::default()
    };
    assert_eq!(
        drive_capture(&mut app, &mut capture, true, true, &still_minimized),
        CaptureTransition::Unchanged,
        "persistent minimization keeps capture released"
    );
    assert!(!app.relative_mouse());

    let restored = InputSnapshot {
        restored: true,
        window_minimized: false,
        ..InputSnapshot::default()
    };
    assert_eq!(
        drive_capture(&mut app, &mut capture, true, true, &restored),
        CaptureTransition::Captured
    );
    assert!(app.relative_mouse());

    assert_eq!(
        drive_capture(&mut app, &mut capture, false, true, &idle),
        CaptureTransition::Released,
        "pause releases capture"
    );
    assert_eq!(
        drive_capture(&mut app, &mut capture, false, true, &idle),
        CaptureTransition::Unchanged,
        "a paused step keeps capture released"
    );
    assert_eq!(
        drive_capture(&mut app, &mut capture, true, true, &idle),
        CaptureTransition::Captured,
        "resume recaptures while focused"
    );
    assert_eq!(
        drive_capture(&mut app, &mut capture, false, true, &idle),
        CaptureTransition::Released,
        "stop releases capture"
    );
    assert!(!app.relative_mouse());
}

#[test]
fn relative_capture_lost_releases_do_not_rearm_or_stick() {
    let _guard = lock();
    let mut app = common::dummy_app("relative-capture-lost-releases");
    let mut capture = RelativeCapture::default();
    let idle = InputSnapshot::default();
    assert_eq!(
        drive_capture(&mut app, &mut capture, true, true, &idle),
        CaptureTransition::Captured
    );

    let pressed = dispatch(&mut app, key_down(Keycode::W, false));
    assert_eq!(pressed.move_forward, 1);
    let button = dispatch(&mut app, button_down(MouseButton::Left));
    assert_eq!(button.mouse_pressed, vec![MouseButton::Left]);

    let lost = dispatch(&mut app, window_event(WindowEvent::FocusLost));
    assert!(lost.focus_lost);
    assert_eq!(lost.move_forward, 0);
    assert!(!app.is_held(Keycode::W));
    assert_eq!(
        drive_capture(&mut app, &mut capture, true, false, &lost),
        CaptureTransition::Released
    );
    assert!(!app.relative_mouse());

    let key_release = dispatch(&mut app, key_up(Keycode::W));
    assert!(
        key_release.keys_released.is_empty(),
        "the focus reset already cleared the held key"
    );
    assert_eq!(
        drive_capture(&mut app, &mut capture, true, false, &key_release),
        CaptureTransition::Unchanged,
        "a lost key release cannot recapture"
    );
    assert!(!app.relative_mouse());

    let mouse_release = dispatch(&mut app, button_up(MouseButton::Left));
    assert_eq!(mouse_release.mouse_released, vec![MouseButton::Left]);
    assert_eq!(
        drive_capture(&mut app, &mut capture, true, false, &mouse_release),
        CaptureTransition::Unchanged,
        "a lost button release cannot recapture or stick a held button"
    );
    assert!(!app.relative_mouse());

    let gained = dispatch(&mut app, window_event(WindowEvent::FocusGained));
    assert_eq!(
        drive_capture(&mut app, &mut capture, true, true, &gained),
        CaptureTransition::Captured
    );
    assert!(app.relative_mouse());
    assert_eq!(app.frame().move_forward, 0, "regain needs a fresh press");
    let fresh = dispatch(&mut app, key_down(Keycode::W, false));
    assert_eq!(fresh.move_forward, 1, "a fresh press works after regain");
}

#[test]
fn relative_capture_uses_the_callers_final_focus_for_opposite_event_orders() {
    let _guard = lock();
    let mut app = common::dummy_app("relative-capture-event-order");
    let mut capture = RelativeCapture::default();
    let idle = InputSnapshot::default();
    assert_eq!(
        drive_capture(&mut app, &mut capture, true, true, &idle),
        CaptureTransition::Captured
    );

    let both = InputSnapshot {
        focus_lost: true,
        focus_gained: true,
        ..InputSnapshot::default()
    };
    assert_eq!(
        drive_capture(&mut app, &mut capture, true, false, &both),
        CaptureTransition::Released,
        "the caller's final lost state wins without inferring event order"
    );
    assert_eq!(
        drive_capture(&mut app, &mut capture, true, true, &both),
        CaptureTransition::Captured,
        "the caller's final gained state wins without inferring event order"
    );
}
