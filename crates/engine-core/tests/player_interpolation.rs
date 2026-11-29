//! E9 — render motion smoothly between authoritative ticks: the
//! engine-core interpolation contract battery. Everything here is
//! pure CPU over the public player surfaces.
//!
//! The contract under test (the audit's change, CPU half):
//!
//! * the driver keeps PREVIOUS and CURRENT render transforms and
//!   exposes the fixed-step accumulator's FRACTIONAL REMAINDER;
//! * translation interpolates linearly, rotation takes the
//!   SHORTEST ARC (pinned differentially against the naive lerp on
//!   wrap-around);
//! * local first-person look makes its own latency choice
//!   (DECISION-E9-look: the freshest authoritative orientation plus
//!   the unconsumed pending look — zero presentation-added latency),
//!   while the third-person follow camera interpolates;
//! * authoritative interaction rays, replay input, and the
//!   simulation itself stay TIED TO TICKS — interpolation is a pure
//!   presentation-side read over (previous, current, alpha) and can
//!   never perturb state, traces, or hashes (pinned by the
//!   cross-cadence equality test);
//! * both poses SNAP on teleports, resets, camera-mode changes, and
//!   restore (constructor, rebuild) — no interpolation across
//!   discontinuities.

use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::time::Duration;

use engine_core::player::{interp_angle_shortest_arc, interpolate_player_state};
use engine_core::{
    CameraMode, CollisionWorld, MoveIntent, PlayerConfig, PlayerDriver, PlayerState,
};

/// The 60 Hz movement tick's period at nanosecond resolution (the
/// driver's own truncated arithmetic).
const TICK_PERIOD_NS: u64 = 16_666_666;
const QUARTER_NS: u64 = TICK_PERIOD_NS / 4;
const DEG: f32 = PI / 180.0;

fn config() -> PlayerConfig {
    PlayerConfig {
        walk_speed: 4.0,
        sprint_speed: 12.0,
        gravity: 25.0,
        jump_speed: 8.0,
        terminal_fall: 50.0,
        height: 1.7,
        radius: 0.35,
        eye_height: 1.6,
        tp_distance: 4.5,
        tp_lift: 1.2,
        tp_min_distance: 1.2,
        pitch_limit: 1.54,
        step_height: 0.0,
    }
}

/// The empty ground-plane world: the battery's kinematics stay
/// obstacle-free so every tick's motion is exactly the walked
/// distance (the interpolation ladder's arithmetic).
fn world() -> CollisionWorld {
    CollisionWorld::new(0.0)
}

fn driver_at_spawn() -> PlayerDriver {
    PlayerDriver::new(PlayerState::spawn([0.0, 2.0, 0.0]), config(), world(), 60)
}

fn idle() -> MoveIntent {
    MoveIntent::default()
}

fn forward() -> MoveIntent {
    MoveIntent {
        forward: 1,
        ..idle()
    }
}

/// Settles the fall from spawn on the ground plane (bounded), then
/// pre-walks ONE forward tick so the interpolation window is moving
/// when sub-tick fractions are read (a resting window's two
/// endpoints are equal).
fn settled_walking_driver() -> PlayerDriver {
    let mut driver = driver_at_spawn();
    for _ in 0..600 {
        driver.run_headless(1, |_| idle());
        if driver.state().on_ground {
            break;
        }
    }
    assert!(
        driver.state().on_ground,
        "the player never landed within 600 ticks"
    );
    driver.advance(Duration::from_nanos(TICK_PERIOD_NS), forward());
    driver
}

/// Maps an angle to its representative in (−π, π] — the shortest-arc
/// assertions' own arithmetic, independent of the implementation's.
fn signed_mod_tau(x: f32) -> f32 {
    let r = x.rem_euclid(TAU);
    if r > TAU / 2.0 { r - TAU } else { r }
}

/// The pure presentation read's endpoints and interior: alpha 0 is
/// the PREVIOUS pose verbatim, alpha 1 the CURRENT pose verbatim
/// (never an arithmetic almost-equal), the interior lerps
/// translation and rotation, and the non-presented fields
/// (velocity, ground contact, camera mode) come from CURRENT.
/// Non-finite, negative, or oversized alpha degrades to an endpoint
/// — a caller bug must never produce a NaN pose.
#[test]
fn pure_interpolation_endpoints_interior_and_degenerate_alpha() {
    let previous = PlayerState {
        position: [0.0, 0.0, 8.0],
        velocity: [1.0, 2.0, 3.0],
        yaw: 0.5,
        pitch: 0.2,
        on_ground: true,
        camera_mode: CameraMode::FirstPerson,
    };
    let current = PlayerState {
        position: [0.0, 0.0, 9.0],
        velocity: [-1.0, -2.0, -3.0],
        yaw: 0.7,
        pitch: 0.4,
        on_ground: false,
        camera_mode: CameraMode::FirstPerson,
    };
    assert_eq!(
        interpolate_player_state(&previous, &current, 0.0),
        previous,
        "alpha 0 is the previous pose VERBATIM"
    );
    assert_eq!(
        interpolate_player_state(&previous, &current, 1.0),
        current,
        "alpha 1 is the current pose VERBATIM"
    );
    assert_eq!(
        interpolate_player_state(&previous, &current, -0.5),
        previous
    );
    assert_eq!(interpolate_player_state(&previous, &current, 2.0), current);
    assert_eq!(
        interpolate_player_state(&previous, &current, f32::NAN),
        previous,
        "a non-finite alpha degrades to the previous pose, never NaN"
    );

    let mid = interpolate_player_state(&previous, &current, 0.5);
    assert!((mid.position[2] - 8.5).abs() < 1e-6, "translation lerps");
    assert!((mid.yaw - 0.6).abs() < 1e-6, "yaw lerps (no wrap here)");
    assert!((mid.pitch - 0.3).abs() < 1e-6, "pitch lerps (never wraps)");
    assert_eq!(mid.velocity, current.velocity, "velocity is not presented");
    assert_eq!(mid.on_ground, current.on_ground);
    assert_eq!(mid.camera_mode, current.camera_mode);
}

/// The shortest-arc differential (the audit's wrap-around case):
/// 350°→10° must rotate FORWARD through 0°, where the naive lerp
/// walks backwards through 180°; the reverse wrap mirrors it; a
/// delta beyond π but under 2π (0°→270°) takes the −90° path; and a
/// no-wrap delta is BITWISE the naive lerp (the degenerate case —
/// the player's accumulating yaw never wraps, so this is the common
/// path and must not drift by even a rounding step).
#[test]
fn rotation_takes_the_shortest_arc_not_the_naive_lerp() {
    let from = 350.0 * DEG;
    let to = 10.0 * DEG;
    let shortest = interp_angle_shortest_arc(from, to, 0.5);
    let naive = from + (to - from) * 0.5;
    assert!(
        signed_mod_tau(shortest).abs() < 1e-5,
        "350°→10° at the halfway point sits at 0°/360° (through the \
         wrap), got {}°",
        signed_mod_tau(shortest) / DEG
    );
    assert!(
        (shortest - naive).abs() > FRAC_PI_2,
        "the differential: the shortest arc and the naive lerp disagree \
         by more than a quadrant (naive walks through 180°)"
    );

    let reverse = interp_angle_shortest_arc(to, from, 0.5);
    assert!(
        signed_mod_tau(reverse).abs() < 1e-5,
        "10°→350° at the halfway point also sits at 0° (the mirrored \
         wrap), got {}°",
        signed_mod_tau(reverse) / DEG
    );

    let quarter_turn = interp_angle_shortest_arc(0.0, 270.0 * DEG, 0.5);
    assert!(
        (signed_mod_tau(quarter_turn) + 45.0 * DEG).abs() < 1e-5,
        "0°→270° takes the −90° shortest path (halfway at −45°/315°), \
         got {}°",
        signed_mod_tau(quarter_turn) / DEG
    );

    // The degenerate no-wrap case: bitwise the naive lerp.
    let (from, to, alpha) = (0.3_f32, 0.5_f32, 0.25_f32);
    assert_eq!(
        interp_angle_shortest_arc(from, to, alpha).to_bits(),
        (from + (to - from) * alpha).to_bits(),
        "a delta under π is the naive lerp, bit for bit"
    );
}

/// The fractional remainder of the fixed-step accumulator, exposed:
/// zero on a fresh driver; a quarter after a quarter-period advance;
/// monotone within a live tick window, including across the boundary
/// where the next window starts.
#[test]
fn driver_exposes_the_accumulators_fractional_remainder() {
    let mut driver = driver_at_spawn();
    assert_eq!(driver.interpolation_fraction(), 0.0, "nothing accrued yet");

    let quarter = Duration::from_nanos(QUARTER_NS);
    driver.advance(quarter, idle());
    let first = driver.interpolation_fraction();
    assert!(
        (first - 0.25).abs() < 1e-3,
        "a quarter-period advance leaves a quarter fraction, got {first}"
    );
    driver.advance(quarter, idle());
    assert!(
        driver.interpolation_fraction() > first,
        "the fraction grows monotonically within the tick window"
    );
    driver.advance(quarter, idle());
    assert_eq!(
        driver.outstanding_ticks(),
        0,
        "three quarters never make a tick due"
    );

    let mut boundary = settled_walking_driver();
    let period = Duration::from_nanos(TICK_PERIOD_NS);
    let half = period / 2;
    let mut last_z = boundary.presentation_state().position[2];
    assert_eq!(boundary.render_alpha(), 0.0);
    for _ in 0..6 {
        boundary.advance(half, forward());
        let shown_z = boundary.presentation_state().position[2];
        assert!(shown_z < last_z, "forward motion reversed or paused");
        last_z = shown_z;
    }

    boundary.run_headless(1, |_| forward());
    let scripted = boundary.presentation_state();
    assert_eq!(scripted.position, boundary.state().position);
    boundary.advance(half, forward());
    assert_eq!(boundary.presentation_state().position, scripted.position);
    boundary.advance(half, forward());
    assert_eq!(boundary.presentation_state().position, scripted.position);
    boundary.advance(half, forward());
    assert!(boundary.presentation_state().position[2] < scripted.position[2]);
}

/// While ticks are OUTSTANDING (the bounded catch-up clamp left due
/// ticks unexecuted), the render alpha pins to 1: the presentation
/// falls back to the current authoritative pose — it never
/// extrapolates ahead of the simulation. The last catch-up tick
/// resumes interpolation from the last shown pose.
#[test]
fn render_alpha_pins_to_one_while_ticks_are_outstanding() {
    let mut driver = PlayerDriver::with_catchup(
        PlayerState::spawn([0.0, 2.0, 0.0]),
        config(),
        world(),
        60,
        1,
    );
    driver.advance(
        Duration::from_nanos(3 * TICK_PERIOD_NS + QUARTER_NS),
        forward(),
    );
    assert_eq!(driver.executed_ticks_total(), 1, "the catch-up cap");
    assert_eq!(driver.outstanding_ticks(), 2, "the retained obligation");
    assert_eq!(driver.render_alpha(), 1.0);
    assert_eq!(
        driver.presentation_state(),
        *driver.state(),
        "behind the simulation the presentation is the current pose"
    );

    driver.advance(Duration::ZERO, forward());
    assert_eq!(driver.outstanding_ticks(), 1);
    let last_shown = driver.presentation_state().position[2];

    driver.advance(Duration::ZERO, forward());
    assert_eq!(driver.outstanding_ticks(), 0);
    assert_eq!(driver.previous_state().position[2], last_shown);
    assert_eq!(driver.render_alpha(), driver.interpolation_fraction());
    let resumed = driver.presentation_state().position[2];
    assert!(resumed < last_shown, "catch-up completion moves forward");
    assert!(
        resumed > driver.state().position[2],
        "live interpolation resumes"
    );
}

/// The driver-level interpolation ladder: with a moving window
/// (previous ≠ current), quarter-period advances present poses that
/// walk the window's translation quarter by quarter — strictly
/// between the two tick poses, never equal to either endpoint.
#[test]
fn presentation_interpolates_translation_sub_tick() {
    let mut driver = settled_walking_driver();
    let previous = *driver.previous_state();
    let current = *driver.state();
    assert!(
        current.position[2] < previous.position[2],
        "the pre-walk tick moved forward (−z)"
    );

    let quarter = Duration::from_nanos(QUARTER_NS);
    let settle_ticks = driver.executed_ticks_total();
    for expected in [0.25_f32, 0.5, 0.75] {
        driver.advance(quarter, forward());
        let presented = driver.presentation_state();
        let want = previous.position[2] + (current.position[2] - previous.position[2]) * expected;
        assert!(
            (presented.position[2] - want).abs() < 1e-3,
            "the sub-tick pose walks the window (expected ≈ {want}, got \
             {})",
            presented.position[2]
        );
        assert!(presented.position[2] < previous.position[2]);
        assert!(presented.position[2] > current.position[2]);
    }
    assert_eq!(
        driver.executed_ticks_total(),
        settle_ticks,
        "no tick fired during the three quarter advances (the settle and \
         pre-walk ticks only)"
    );
}

/// A camera-mode change is a presentation discontinuity: the read
/// SNAPS to the current pose (no glide across the derivation
/// switch), and the explicit `snap_presentation` pins the previous
/// pose to the current one so the next window starts clean.
#[test]
fn camera_mode_change_snaps_the_presentation() {
    let mut driver = settled_walking_driver();
    driver.advance(Duration::from_nanos(2 * QUARTER_NS), forward());
    driver.state_mut().toggle_camera_mode();
    assert_eq!(
        driver.presentation_state(),
        *driver.state(),
        "no interpolation across a camera-mode change"
    );
    driver.snap_presentation();
    assert_eq!(
        driver.previous_state(),
        driver.state(),
        "the snap pins BOTH poses at the mode change"
    );
}

/// A teleport the driver cannot see (a `state_mut` write) makes the
/// presentation GLIDE across the teleport distance — the defect the
/// snap rule closes: after `snap_presentation` both poses sit at the
/// teleport and the very next frame presents it verbatim.
#[test]
fn teleport_glides_unless_both_poses_are_snapped() {
    let mut driver = settled_walking_driver();
    driver.advance(Duration::from_nanos(2 * QUARTER_NS), forward());
    driver.state_mut().position = [5.0, 0.0, -5.0];

    let gliding = driver.presentation_state();
    assert_ne!(
        gliding.position,
        driver.state().position,
        "WITHOUT the snap the presentation interpolates across the \
         teleport (the glide the audit's snap rule forbids)"
    );
    assert_ne!(gliding.position, [5.0, 0.0, -5.0]);

    driver.snap_presentation();
    assert_eq!(driver.presentation_state(), *driver.state());
    assert_eq!(driver.previous_state().position, [5.0, 0.0, -5.0]);
}

/// Restore/rebuild semantics: a freshly constructed driver starts
/// SNAPPED — the previous pose equals the current one, so a reset
/// that rebuilds the driver (the encounter's full-round reset) never
/// interpolates from the pre-reset pose.
#[test]
fn constructor_and_restore_start_snapped() {
    let driver = driver_at_spawn();
    assert_eq!(driver.previous_state(), driver.state());
    assert_eq!(driver.presentation_state(), *driver.state());
}

/// DECISION-E9-look, first person: the presented orientation is the
/// FRESHEST authoritative orientation plus the unconsumed pending
/// look — the view responds the same frame the mouse moves, never a
/// full tick later — and when the tick finally consumes the pending
/// look, the presented orientation is CONTINUOUS across the boundary
/// (bit-equal: no double-apply, no snap). The authoritative state
/// itself is untouched by every presentation read.
#[test]
fn first_person_look_presents_pending_input_with_boundary_continuity() {
    let mut driver = settled_walking_driver();
    let (yaw0, pitch0) = (driver.state().yaw, driver.state().pitch);

    let look = MoveIntent {
        look: (0.1, 0.05),
        ..idle()
    };
    let quarter = Duration::from_nanos(QUARTER_NS);
    let settle_ticks = driver.executed_ticks_total();
    for _ in 0..3 {
        driver.advance(quarter, look);
    }
    assert_eq!(
        driver.executed_ticks_total(),
        settle_ticks,
        "no tick due during three quarter advances"
    );
    let presented = driver.presentation_state();
    assert!(
        (presented.yaw - (yaw0 + 0.3)).abs() < 1e-6,
        "the pending look is on the presentation camera the same frame"
    );
    assert!((presented.pitch - (pitch0 + 0.15)).abs() < 1e-6);
    assert_eq!(
        driver.state().yaw,
        yaw0,
        "the authoritative orientation is untouched by the read"
    );
    assert_eq!(driver.state().pitch, pitch0);

    // The fourth quarter (+2 ns) crosses the tick boundary: the tick
    // consumes the pending look and the presented orientation must
    // carry across EXACTLY.
    driver.advance(Duration::from_nanos(QUARTER_NS + 2), idle());
    let after = driver.presentation_state();
    assert_eq!(
        driver.executed_ticks_total(),
        settle_ticks + 1,
        "the boundary-crossing advance fired its tick"
    );
    assert_eq!(
        after.yaw.to_bits(),
        presented.yaw.to_bits(),
        "the presented yaw is continuous across the tick boundary"
    );
    assert_eq!(
        after.pitch.to_bits(),
        presented.pitch.to_bits(),
        "the presented pitch is continuous across the tick boundary"
    );
}

/// DECISION-E9-look, third person: the follow camera INTERPOLATES
/// the orientation between the two tick poses (smooth follow, at
/// most one tick of presentation lag — the accepted camera-follow
/// trade) and does NOT apply the pending look ahead of the tick.
#[test]
fn third_person_follow_interpolates_and_defers_pending_look() {
    let mut driver = settled_walking_driver();
    driver.state_mut().toggle_camera_mode();
    driver.snap_presentation();
    // One TP tick with a look delta: yaw 0 → 0.2.
    driver.advance(
        Duration::from_nanos(TICK_PERIOD_NS),
        MoveIntent {
            look: (0.2, 0.0),
            ..idle()
        },
    );
    let previous_yaw = driver.previous_state().yaw;
    let current_yaw = driver.state().yaw;
    assert!((current_yaw - 0.2).abs() < 1e-6);

    // Half a period later (no tick due): the halfway interpolated
    // orientation.
    driver.advance(Duration::from_nanos(2 * QUARTER_NS), idle());
    let presented = driver.presentation_state();
    assert!(
        (presented.yaw - 0.5 * (previous_yaw + current_yaw)).abs() < 1e-6,
        "the TP follow camera interpolates the orientation"
    );

    // Unconsumed look accrues; the TP presentation must NOT apply it
    // ahead of the tick (the first-person-only latency choice).
    driver.advance(
        Duration::from_nanos(QUARTER_NS),
        MoveIntent {
            look: (0.3, 0.0),
            ..idle()
        },
    );
    let still = driver.presentation_state();
    assert!(
        (still.yaw - 0.75 * current_yaw).abs() < 1e-6,
        "the TP pose keeps interpolating the window (0.75 of the tick's \
         look) and ignores the pending 0.3"
    );
}

/// The CPU acceptance bar — EQUAL final simulation state and trace
/// fingerprint under 60/144/240 Hz rendering: the same scripted
/// per-tick intents (the headless replay path — the canonical
/// tick-tied input) produce bit-identical final states and identical
/// trace fingerprints regardless of the render cadence that advanced
/// the accumulator, with the presentation read executed EVERY frame.
/// Interpolation is a pure presentation-side read: it cannot perturb
/// the simulation.
#[test]
fn equal_final_states_and_traces_across_render_rates() {
    const WALK_TICKS: u64 = 120;

    // The canonical replay arm: scripted per-tick intents, zero
    // presentation reads.
    let mut replay = driver_at_spawn();
    for _ in 0..600 {
        replay.run_headless(1, |_| idle());
        if replay.state().on_ground {
            break;
        }
    }
    let settle_ticks = replay.executed_ticks_total();
    replay.run_headless(WALK_TICKS, |_| forward());
    let replay_state = *replay.state();
    let replay_fingerprint = replay.trace_fingerprint_hex();
    assert_eq!(replay.executed_ticks_total(), settle_ticks + WALK_TICKS);

    for frame_ns in [16_666_666_u64, 6_944_444, 4_166_667] {
        let mut driver = driver_at_spawn();
        for _ in 0..600 {
            driver.run_headless(1, |_| idle());
            if driver.state().on_ground {
                break;
            }
        }
        assert_eq!(
            driver.executed_ticks_total(),
            settle_ticks,
            "the headless settle is cadence-independent"
        );

        let frame = Duration::from_nanos(frame_ns);
        let mut frames = 0_u64;
        while driver.executed_ticks_total() < settle_ticks + WALK_TICKS {
            driver.advance(frame, forward());
            // The presentation read runs on EVERY frame — the
            // perturbation proof.
            let _ = driver.presentation_state();
            frames += 1;
            assert!(frames < 100_000, "the {frame_ns} ns cadence stalled");
        }
        assert_eq!(
            *driver.state(),
            replay_state,
            "the final state is bit-identical at the {frame_ns} ns render \
             cadence"
        );
        assert_eq!(
            driver.trace_fingerprint_hex(),
            replay_fingerprint,
            "the trace fingerprint (the simulation hash) is render-cadence \
             independent"
        );
        assert_eq!(
            driver.ticks_due_total(),
            driver.executed_ticks_total() + driver.outstanding_ticks(),
            "the no-discard accounting holds at every cadence"
        );
    }
}

/// The world swap is not a teleport: the presentation's two
/// endpoints (previous, current) are untouched by `set_world`, so
/// interpolation continues across a swap (the existing
/// never-teleports invariant, extended to the presentation surface).
#[test]
fn set_world_leaves_the_presentation_endpoints_untouched() {
    let mut driver = settled_walking_driver();
    driver.advance(Duration::from_nanos(2 * QUARTER_NS), forward());
    let (previous, current) = (*driver.previous_state(), *driver.state());
    driver.set_world(world());
    assert_eq!(*driver.previous_state(), previous);
    assert_eq!(*driver.state(), current);
}
