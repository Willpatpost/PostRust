//! SIM-07 (the project-review simulation audit, §SIM-07) — the
//! frame-grouping battery: the playable demo's gameplay outcome must
//! not depend on how one total elapsed interval is GROUPED into
//! `advance_frame` calls. All headless: no SDL, no GPU, no process
//! spawns — the witnesses drive the exact shared progression code the
//! interactive loop routes through (`PlayableDemo::advance_frame`).
//!
//! The defect these tests were written against (fail-first): the
//! frame path advanced EVERY due movement tick and then evaluated the
//! interaction and the goal-pad contact ONCE against the frame's
//! final position — so a catch-up batch could carry the player across
//! the goal pad (or past a toggle moment) with the only evaluation
//! landing outside the trigger, while the same elapsed time split
//! into one-tick frames completed the scenario. The fix interleaves
//! the gameplay transition after EACH executed movement step (the
//! C3-R1 `advance_observed` composition the combat and encounter
//! demos already run), latches the interact edge until a tick
//! consumes it, and installs the gate-toggle world change before the
//! batch's NEXT movement step.

use std::time::Duration;

use engine_core::MoveIntent;
use engine_slice::playable_demo::{PlayableDemo, gatehouse_world};
use engine_slice::player_demo::DEMO_TICK_HZ;

/// One fixed tick at the demo's 60 Hz rate (the nanosecond period).
const TICK: Duration = Duration::from_nanos(16_666_666);

fn idle() -> MoveIntent {
    MoveIntent::default()
}

/// Places the player grounded with zero look angles (the libm-free
/// class: yaw and pitch exactly zero) at the given feet position.
fn grounded_at(demo: &mut PlayableDemo, position: [f32; 3]) {
    let state = demo.driver.state_mut();
    state.position = position;
    state.velocity = [0.0; 3];
    state.yaw = 0.0;
    state.pitch = 0.0;
    state.on_ground = true;
}

/// The switch-approach stance (the playable-world battery's idiom):
/// on the platform, dead ahead of the switch, in range and cone with
/// a clear line of sight.
fn at_switch(demo: &mut PlayableDemo) {
    grounded_at(demo, [0.0, 1.2 + engine_core::player::SKIN, -4.4]);
}

/// THE AUDIT'S EIGHT-TICK WITNESS: two instances grounded at
/// [-0.1, 0, -21.1], both holding `MoveIntent { strafe: 1, sprint:
/// true }` for eight ticks of 16,666,666 ns — one split across eight
/// 1-tick frames, one grouped into a single 8-tick frame. The goal
/// pad's contact circle (center [0.8, -22], radius 1.0) is entered
/// around x ≈ 0.36 and left around x ≈ 1.24: the split frames sample
/// x = 0.5 inside it on tick 3, while the grouped frame's single
/// frame-end evaluation landed at x = 1.5, past it — identical
/// sampled input, identical movement, a DIFFERENT discrete gameplay
/// outcome caused purely by frame grouping. The completion outcome
/// (and the movement itself) must be grouping-independent.
#[test]
fn the_same_elapsed_time_completes_identically_regardless_of_frame_grouping() {
    let strafe_sprint = MoveIntent {
        strafe: 1,
        sprint: true,
        ..idle()
    };

    // The split path: eight 1-tick frames (the reference test's
    // cadence — tests/playable_world.rs drives exactly one tick per
    // frame).
    let mut split = PlayableDemo::new();
    grounded_at(&mut split, [-0.1, 0.0, -21.1]);
    for _ in 0..8 {
        split.advance_frame(TICK, strafe_sprint, false);
    }
    assert_eq!(
        split.gatehouse.complete,
        Some(3),
        "the audit's witness: the split frames register completion at tick 3"
    );
    assert_eq!(
        split.tick_index(),
        8,
        "the split path executed every due tick"
    );

    // The grouped path: ONE call for the same total elapsed time.
    let mut grouped = PlayableDemo::new();
    grounded_at(&mut grouped, [-0.1, 0.0, -21.1]);
    let step = grouped.advance_frame(8 * TICK, strafe_sprint, false);
    assert_eq!(
        u64::from(step.executed_ticks),
        8,
        "the grouped frame executes the same eight ticks (the catch-up bound)"
    );
    assert_eq!(
        step.outstanding_ticks, 0,
        "nothing retained — the two paths owe the same ticks"
    );
    assert_eq!(
        grouped.gatehouse.complete,
        Some(3),
        "the defect: the grouped frame's only evaluation landed at x = 1.5, \
         past the pad — the same elapsed time must complete identically"
    );
    assert_eq!(
        grouped.gatehouse.complete, split.gatehouse.complete,
        "the completion outcome is a function of elapsed time and input, \
         never of frame grouping"
    );

    // The movement itself was already grouping-independent (the
    // audit measured both at [1.5000002, 0, -21.1]) — pinned so a
    // future composition change that breaks EITHER half is caught.
    assert_eq!(
        split.driver.state().position,
        [1.5000002, 0.0, -21.1],
        "the split path's measured final position (the audit's witness)"
    );
    assert_eq!(
        grouped.driver.state().position,
        split.driver.state().position,
        "identical movement regardless of grouping (bit-for-bit)"
    );

    // The completion event timestamps the consuming tick in both
    // groupings (the live path's increment-first labels).
    let (split_tick, split_line) = split.gatehouse.events.last().expect("the GOAL event");
    let (grouped_tick, grouped_line) = grouped.gatehouse.events.last().expect("the GOAL event");
    assert!(split_line.contains("GOAL") && grouped_line.contains("GOAL"));
    assert_eq!(split_tick, grouped_tick);
}

/// A press on a frame that executes NO tick (frames outpacing the
/// 60 Hz tick rate) runs NO gameplay transition and BUFFERS the press
/// to the next executed tick — input is never dropped, and never
/// consumed at a frame boundary that is not a logical tick (the
/// encounter/combat demos' ratified T3 form; the defect applied the
/// interaction at the frame boundary against a non-advancing state).
#[test]
fn a_press_on_a_zero_tick_frame_is_latched_until_a_tick_consumes_it() {
    let half = Duration::from_nanos(8_333_333); // half a period: no tick due
    let mut demo = PlayableDemo::new();
    at_switch(&mut demo);

    let step = demo.advance_frame(half, idle(), true);
    assert_eq!(
        u64::from(step.executed_ticks),
        0,
        "the half-tick frame executes no logical tick"
    );
    assert!(
        demo.gatehouse.events.is_empty(),
        "the defect: a zero-tick frame consumed the press at the frame \
         boundary — the press must latch until a tick consumes it"
    );
    assert!(!demo.gatehouse.switch_on, "nothing happened yet");

    // The completing half-frame executes the tick; the latched press
    // lands on it (this frame itself carries NO fresh press).
    let step = demo.advance_frame(half, idle(), false);
    assert_eq!(u64::from(step.executed_ticks), 1);
    assert!(
        demo.gatehouse.switch_on,
        "the latched press toggled the switch on the next executed tick"
    );
    assert_eq!(demo.gatehouse.events.len(), 1, "one press, one event");
    let (tick, line) = &demo.gatehouse.events[0];
    assert!(line.contains("switch toggled"), "the event: {line}");
    assert_eq!(
        *tick, 1,
        "the press timestamps the consuming tick (the increment-first labels)"
    );
}

/// A press on a multi-tick catch-up frame lands on the batch's FIRST
/// executed tick — never deferred to the frame end (the defect
/// timestamped the switch event at the batch's LAST tick label,
/// 8). The world swap is in force after the frame.
#[test]
fn a_press_on_a_catch_up_batch_lands_on_its_first_executed_tick() {
    let mut demo = PlayableDemo::new();
    at_switch(&mut demo);

    let step = demo.advance_frame(8 * TICK, idle(), true);
    assert_eq!(
        u64::from(step.executed_ticks),
        8,
        "the demo's production catch-up bound grants the whole batch"
    );
    assert!(demo.gatehouse.switch_on, "the switch toggled");
    assert_eq!(demo.gatehouse.events.len(), 1, "one press, one event");
    let (tick, line) = &demo.gatehouse.events[0];
    assert!(line.contains("switch toggled"), "the event: {line}");
    assert_eq!(
        *tick, 1,
        "the press resolves at the batch's FIRST tick (the defect: 8)"
    );
    assert_eq!(demo.tick_index(), 8, "the batch advanced the logical clock");
    // The opened gate left the collision world (the swap survives the
    // frame).
    assert!(
        demo.driver
            .world()
            .segment_hit([0.0, 1.5, -9.0], [0.0, 1.5, -10.5], 0.0)
            .is_none(),
        "the gate collider left the world"
    );
}

/// A gate toggle changes collision geometry for the SUBSEQUENT steps
/// of the SAME catch-up batch (the audit's world-change hazard): the
/// switch press on the batch's first tick opens the gate, and the
/// batch's remaining ticks must move through the OPENED mouth — with
/// the defect (the world swapped only at the frame end) the whole
/// batch collided with the closed gate and stopped at its face.
///
/// The demo's production catch-up bound (8 ticks ≈ 1.6 m of sprint)
/// cannot span the switch→gate distance (~5 m) inside one granted
/// batch, so the driver is rebuilt — same state, config, and world —
/// under the PUBLIC `with_catchup` constructor with a wider bound:
/// the seam's mid-batch world-change contract is bound-independent,
/// and the production bound is exercised by the test above.
///
/// The stance clears the switch pillar (which stands ON the
/// centerline by design — the scripted run detours around it): the
/// player walks the x = −0.6 line, whose 0.35 m box half-width
/// stays west of the pillar's −0.15 face, while the switch at the
/// batch's first tick (z = −4.35) remains in range (0.89 m < 2.5 m)
/// and inside the 45° cone (dot 0.734 ≥ 0.7071) with a clear line
/// above the pillar's 2.6 m top.
#[test]
fn a_gate_toggled_on_the_first_tick_of_a_catch_up_batch_governs_the_following_steps() {
    let mut demo = PlayableDemo::new();
    grounded_at(&mut demo, [-0.6, 1.2 + engine_core::player::SKIN, -4.15]);
    demo.driver = engine_core::PlayerDriver::with_catchup(
        *demo.driver.state(),
        *demo.driver.config(),
        gatehouse_world(false),
        DEMO_TICK_HZ,
        40,
    );

    let sprint_forward = MoveIntent {
        forward: 1,
        sprint: true,
        ..idle()
    };
    let step = demo.advance_frame(40 * TICK, sprint_forward, true);
    assert_eq!(
        u64::from(step.executed_ticks),
        40,
        "the widened bound grants the whole batch"
    );

    assert!(demo.gatehouse.switch_on, "the switch toggled");
    assert_eq!(demo.gatehouse.events.len(), 1, "one press, one event");
    assert_eq!(
        demo.gatehouse.events[0].0, 1,
        "the toggle is the batch's first tick"
    );

    // The gate mouth spans z ∈ [-10, -9.5]. With the world change
    // installed between the batch's steps, the player passes the
    // mouth (the measured end is z = -12.15, past the far face);
    // with the defect the closed gate blocked the batch at its near
    // face (z ≈ -9.15) and the swap arrived only afterwards.
    assert!(
        demo.driver.state().position[2] <= -10.0,
        "the opened gate governed the batch's subsequent steps — the \
         player passed the mouth: z = {}",
        demo.driver.state().position[2]
    );
    // The world swap is also visible after the frame.
    assert!(
        demo.driver
            .world()
            .segment_hit([0.0, 1.5, -9.0], [0.0, 1.5, -10.5], 0.0)
            .is_none(),
        "the gate collider left the world"
    );
}
