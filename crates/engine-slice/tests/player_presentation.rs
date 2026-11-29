//! E9 — render motion smoothly between authoritative ticks: the
//! application-level witnesses over the demo's presentation seam
//! (`player_demo::presented_player_state`). Pure CPU, no shell or
//! renderer: the `PlayerDriver` advances on its fixed 60 Hz movement
//! tick while the probe samples the PRESENTED camera pose at display
//! frame spacing — the audit's sample-repetition observation, made a
//! test.
//!
//! The probes are feature-independent (the E10 headless
//! configuration builds and runs them too): only the seam function
//! and the public engine-core surfaces are exercised.

use std::time::Duration;

use engine_core::{MoveIntent, PlayerDriver, PlayerState, camera_pose};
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
    driver.run_headless(1, |_| forward);
    driver
}

/// The audit's probe: sample the presented camera pose once per
/// display frame while the player walks forward, and count DISTINCT
/// camera positions. One leading display frame brings the loop to
/// STEADY STATE first (the probe samples a running render loop, not
/// the launch instant: at an exact tick boundary the accumulator
/// rule correctly presents the just-completed tick's pose VERBATIM,
/// and the first post-boundary sample 2 ns later legitimately rounds
/// to the same f32 pose — a resolution artifact of co-locating those
/// two instants, not sample repetition), then the initial sample
/// plus one per advance are counted.
fn count_distinct_presented_camera_positions(frame_ns: u64, advances: u64) -> (usize, usize) {
    let mut driver = settled_walking_driver();
    let forward = MoveIntent {
        forward: 1,
        ..MoveIntent::default()
    };
    let frame = Duration::from_nanos(frame_ns);
    // The steady-state leading frame: the accumulator leaves the
    // exact tick boundary so every sampled fraction is interior.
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
