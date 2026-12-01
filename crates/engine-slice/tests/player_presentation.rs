//! E9 — render motion smoothly between authoritative ticks: the
//! application-level witnesses over the demos' presentation seams.
//! Pure CPU, no shell or renderer: the `PlayerDriver` advances on
//! its fixed 60 Hz movement tick while the probes sample the
//! PRESENTED camera pose at display frame spacing — the audit's
//! sample-repetition observation, made a test.
//!
//! The probes are feature-independent (the E10 headless
//! configuration builds and runs them too): only the seam functions
//! and the public engine-core surfaces are exercised.
//!
//! M4 (the roadmap's translation-interpolation fix): the battery
//! extends to the two seams the E9 landing left unadopted — S7's
//! flag #4 (reports/review-s7-857e2f9.md): the playable and combat
//! demos' live camera reads, `PlayableDemo::camera_pose` and
//! `CombatDemo::camera_pose`, the poses their interactive loops
//! submit every frame.

use std::time::Duration;

use engine_core::{MoveIntent, PlayerDriver, PlayerState, camera_pose};
use engine_slice::combat_demo::CombatDemo;
use engine_slice::playable_demo::PlayableDemo;
use engine_slice::player_demo::{
    DEMO_TICK_HZ, demo_collision_world, demo_player_config, presented_player_state,
};

/// The 60 Hz movement tick's period at nanosecond resolution — the
/// driver's own arithmetic (`1_000_000_000 / 60`, truncated), so the
/// probe's fractions are the live loop's fractions.
const TICK_PERIOD_NS: u64 = 16_666_666;

/// One 240 Hz display frame at nanosecond resolution
/// (1e9 / 240 = 4,166,666.67 → 4,166,667, nearest): four frames per
/// movement tick — the audit's probe spacing.
const FRAME_240HZ_NS: u64 = 4_166_667;

/// One 144 Hz display frame (1e9 / 144 = 6,944,444.4 → 6,944,444).
const FRAME_144HZ_NS: u64 = 6_944_444;

fn demo_driver() -> PlayerDriver {
    PlayerDriver::new(
        PlayerState::spawn([0.0, 2.0, 9.0]),
        demo_player_config(),
        demo_collision_world(),
        DEMO_TICK_HZ,
    )
}

/// Settles the fall from spawn (bounded — a fall that never lands
/// must fail the test, not hang it), then pre-walks ONE forward tick
/// so the presentation's interpolation window is MOVING when the
/// probe starts sampling (a resting window is degenerate — its two
/// endpoints are equal — and would legitimately repeat samples).
fn settled_walking_driver() -> PlayerDriver {
    let mut driver = demo_driver();
    let idle = MoveIntent::default();
    for _ in 0..600 {
        driver.run_headless(1, |_| idle);
        if driver.state().on_ground {
            break;
        }
    }
    assert!(
        driver.state().on_ground,
        "the player never landed within 600 ticks"
    );
    let forward = MoveIntent { forward: 1, ..idle };
    driver.advance(Duration::from_nanos(TICK_PERIOD_NS), forward);
    driver
}

/// The audit's probe: sample the presented camera pose once per
/// display frame while the player walks forward, and count DISTINCT
/// camera positions. One leading display frame brings the loop to
/// STEADY STATE first, then the initial sample plus one per advance
/// are counted.
fn count_distinct_presented_camera_positions(frame_ns: u64, advances: u64) -> (usize, usize) {
    let mut driver = settled_walking_driver();
    let forward = MoveIntent {
        forward: 1,
        ..MoveIntent::default()
    };
    let frame = Duration::from_nanos(frame_ns);
    // The steady-state leading frame advances into the live tick window.
    driver.advance(frame, forward);
    let mut samples = 0usize;
    let mut distinct = 0usize;
    let mut seen: Vec<[f32; 3]> = Vec::new();
    let mut sample = |driver: &PlayerDriver| {
        samples += 1;
        let pose = camera_pose(&presented_player_state(driver), driver.config());
        if !seen.contains(&pose.position) {
            seen.push(pose.position);
            distinct += 1;
        }
    };
    sample(&driver);
    for _ in 0..advances {
        driver.advance(frame, forward);
        sample(&driver);
    }
    (samples, distinct)
}

/// 24 evenly spaced 240 Hz advances (after the steady-state leading
/// frame) span six 60 Hz movement ticks, so the tick-quantized read
/// the audit observed records SEVEN distinct positions — the
/// sample-repetition defect (E9's native probe). The presentation
/// contract: a DISTINCT sub-tick pose per displayed frame — all 25
/// samples distinct (the initial plus one per advance).
#[test]
fn presented_camera_positions_all_distinct_at_240hz() {
    let (samples, distinct) = count_distinct_presented_camera_positions(FRAME_240HZ_NS, 24);
    assert_eq!(
        samples, 25,
        "the audit probe's shape: the initial sample plus 24 evenly \
         spaced 240 Hz advances"
    );
    assert_eq!(
        distinct, samples,
        "the audit's sample-repetition defect: only {distinct} distinct \
         camera positions in {samples} presented frames at 240 Hz over the \
         60 Hz movement tick (the native probe recorded seven distinct in \
         24, including the initial)"
    );
}

/// The same contract at 144 Hz (the acceptance bar's middle cadence:
/// 60/144/240): every displayed frame presents a distinct camera
/// position while the movement tick stays 60 Hz.
#[test]
fn presented_camera_positions_all_distinct_at_144hz() {
    let (samples, distinct) = count_distinct_presented_camera_positions(FRAME_144HZ_NS, 24);
    assert_eq!(samples, 25);
    assert_eq!(
        distinct, samples,
        "only {distinct} distinct camera positions in {samples} presented \
         frames at 144 Hz over the 60 Hz movement tick"
    );
}

/// The probe's spacing arithmetic, pinned so the witnesses cannot
/// silently drift from the audit's cadence: four 240 Hz frames per
/// tick (with the 2 ns/period quantization the driver's truncated
/// period implies), and the 24-advance run spanning six ticks — the
/// seven-distinct-in-24 shape the audit observed at base.
#[test]
fn probe_spacing_matches_the_movement_tick_arithmetic() {
    assert_eq!(TICK_PERIOD_NS, 1_000_000_000u64 / 60);
    assert_eq!(4 * FRAME_240HZ_NS, TICK_PERIOD_NS + 2);
    assert_eq!(
        24 * FRAME_240HZ_NS / TICK_PERIOD_NS,
        6,
        "24 evenly spaced 240 Hz advances span six movement ticks"
    );
    assert_eq!(24 * FRAME_240HZ_NS % TICK_PERIOD_NS, 12);
}

// ======== M4: the playable and combat seams (the translation
// interpolation fix) ========
//
// The two seams the E9 landing left unadopted (lane-review-s7's
// flag #4): the playable and combat demos' live camera reads. The
// witnesses below pin the SAME contract the player_demo probes
// above pin — a DISTINCT sub-tick camera pose per displayed frame —
// at the exact methods the interactive loops submit every frame.

/// Settles the playable demo's spawn fall and pre-walks ONE moving
/// tick, so the interpolation window is moving when the witnesses
/// sample (the player_demo probe's own settle shape — a resting
/// window's two endpoints are equal).
fn settled_walking_playable() -> PlayableDemo {
    let mut demo = PlayableDemo::new();
    let idle = MoveIntent::default();
    for _ in 0..600 {
        demo.tick(idle, false);
        if demo.driver.state().on_ground {
            break;
        }
    }
    assert!(
        demo.driver.state().on_ground,
        "the player never landed within 600 ticks"
    );
    let forward = MoveIntent { forward: 1, ..idle };
    demo.advance_frame(Duration::from_nanos(TICK_PERIOD_NS), forward, false);
    demo
}

/// Settles the combat demo's spawn fall and pre-walks ONE moving
/// tick (the same shape, on the arena's clear centerline).
fn settled_walking_combat() -> CombatDemo {
    let mut demo = CombatDemo::new();
    let idle = MoveIntent::default();
    for _ in 0..600 {
        demo.tick(idle, false);
        if demo.driver.state().on_ground {
            break;
        }
    }
    assert!(
        demo.driver.state().on_ground,
        "the player never landed within 600 ticks"
    );
    let forward = MoveIntent { forward: 1, ..idle };
    demo.advance_frame(Duration::from_nanos(TICK_PERIOD_NS), forward, false);
    demo
}

/// M4 WITNESS (the playable seam): mid-fraction — three quarters of
/// a tick after the pre-walk, no tick due — the LIVE camera read
/// (`PlayableDemo::camera_pose`, the pose the interactive loop
/// submits every frame) presents a pose STRICTLY BETWEEN the two
/// tick poses on the walking axis, never the tick-quantized current
/// pose. First person (the spawn mode), so the read is the presented
/// eye: position + eye height, obstruction-free by construction.
#[test]
fn the_playable_camera_presents_sub_tick_between_tick_poses() {
    let mut demo = settled_walking_playable();
    let previous = *demo.driver.previous_state();
    let current = *demo.driver.state();
    assert!(
        current.position[2] < previous.position[2],
        "the pre-walk tick moved forward (−z) — the window is moving"
    );
    let ticks_before = demo.driver.executed_ticks_total();

    demo.advance_frame(
        Duration::from_nanos(3 * (TICK_PERIOD_NS / 4)),
        MoveIntent::default(),
        false,
    );
    assert_eq!(
        demo.driver.executed_ticks_total(),
        ticks_before,
        "the fractional advance fired no tick"
    );
    let pose = demo.camera_pose();
    assert!(
        pose.position[2] < previous.position[2],
        "the presented camera moved past the previous tick pose (got \
         {}, the window walks from {} toward {})",
        pose.position[2],
        previous.position[2],
        current.position[2]
    );
    assert!(
        pose.position[2] > current.position[2],
        "the presented camera sits strictly between the two tick poses \
         — a tick-quantized read would sit exactly at the current one \
         ({} vs {})",
        pose.position[2],
        current.position[2]
    );
}

/// M4 WITNESS (the combat seam): the same contract at the combat
/// demo's live camera read (`CombatDemo::camera_pose`) — mid-fraction
/// the pose walks strictly between the two tick poses.
#[test]
fn the_combat_camera_presents_sub_tick_between_tick_poses() {
    let mut demo = settled_walking_combat();
    let previous = *demo.driver.previous_state();
    let current = *demo.driver.state();
    assert!(current.position[2] < previous.position[2]);
    let ticks_before = demo.driver.executed_ticks_total();

    demo.advance_frame(
        Duration::from_nanos(3 * (TICK_PERIOD_NS / 4)),
        MoveIntent::default(),
        false,
    );
    assert_eq!(
        demo.driver.executed_ticks_total(),
        ticks_before,
        "the fractional advance fired no tick"
    );
    let pose = demo.camera_pose();
    assert!(pose.position[2] < previous.position[2]);
    assert!(
        pose.position[2] > current.position[2],
        "the presented camera sits strictly between the two tick poses \
         — a tick-quantized read would sit exactly at the current one \
         ({} vs {})",
        pose.position[2],
        current.position[2]
    );
}

/// The playable seam's cadence probe (the player_demo probe's own
/// shape, at the seam the interactive loop actually reads): sample
/// `PlayableDemo::camera_pose` once per 240 Hz display frame while
/// the player walks the courtyard's clear centerline — every
/// displayed frame presents a DISTINCT camera position over the
/// 60 Hz movement tick.
#[test]
fn playable_camera_positions_all_distinct_at_240hz() {
    let mut demo = settled_walking_playable();
    let forward = MoveIntent {
        forward: 1,
        ..MoveIntent::default()
    };
    let frame = Duration::from_nanos(FRAME_240HZ_NS);
    demo.advance_frame(frame, forward, false);
    let mut samples = 0usize;
    let mut distinct = 0usize;
    let mut seen: Vec<[f32; 3]> = Vec::new();
    let mut sample = |demo: &PlayableDemo| {
        samples += 1;
        let pose = demo.camera_pose();
        if !seen.contains(&pose.position) {
            seen.push(pose.position);
            distinct += 1;
        }
    };
    sample(&demo);
    for _ in 0..24 {
        demo.advance_frame(frame, forward, false);
        sample(&demo);
    }
    assert_eq!(samples, 25);
    assert_eq!(
        distinct, samples,
        "only {distinct} distinct camera positions in {samples} \
         presented frames at 240 Hz over the 60 Hz movement tick — \
         the seam read is tick-quantized (the movement-feel defect \
         the roadmap's M4 line names)"
    );
}

/// M4 WITNESS (the unregression proof for the SDL render gates,
/// made headless): the render gates read the seam at SCRIPTED-SETTLED
/// states (`PlayableDemo::tick` loops, as `render_scene_separation`
/// settles its playable view) — and the E9 present-and-hold rule
/// makes the presented read EQUAL the authoritative tick pose there,
/// bit-for-bit, so the fix cannot disturb those captures (this pod
/// carries no Vulkan loader; the leg's own gate runs in CI).
#[test]
fn the_scripted_settled_playable_seam_read_is_pose_identical_to_the_raw_read() {
    let mut demo = PlayableDemo::new();
    for _ in 0..200 {
        demo.tick(MoveIntent::default(), false);
        if demo.driver.state().on_ground {
            break;
        }
    }
    let raw = *demo.driver.state();
    let pose = demo.camera_pose();
    let expected =
        engine_core::camera_pose_obstructed(&raw, demo.driver.config(), demo.driver.world());
    assert_eq!(pose.position, expected.position);
    assert_eq!(pose.yaw, expected.yaw);
    assert_eq!(pose.pitch, expected.pitch);
    assert_eq!(pose.roll, expected.roll);
}

/// The combat seam's cadence probe: the same 240 Hz distinctness
/// over `CombatDemo::camera_pose`, walking the arena's clear
/// centerline.
#[test]
fn combat_camera_positions_all_distinct_at_240hz() {
    let mut demo = settled_walking_combat();
    let forward = MoveIntent {
        forward: 1,
        ..MoveIntent::default()
    };
    let frame = Duration::from_nanos(FRAME_240HZ_NS);
    demo.advance_frame(frame, forward, false);
    let mut samples = 0usize;
    let mut distinct = 0usize;
    let mut seen: Vec<[f32; 3]> = Vec::new();
    let mut sample = |demo: &CombatDemo| {
        samples += 1;
        let pose = demo.camera_pose();
        if !seen.contains(&pose.position) {
            seen.push(pose.position);
            distinct += 1;
        }
    };
    sample(&demo);
    for _ in 0..24 {
        demo.advance_frame(frame, forward, false);
        sample(&demo);
    }
    assert_eq!(samples, 25);
    assert_eq!(
        distinct, samples,
        "only {distinct} distinct camera positions in {samples} \
         presented frames at 240 Hz over the 60 Hz movement tick"
    );
}
