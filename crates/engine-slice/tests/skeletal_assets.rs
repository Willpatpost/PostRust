//! (E10: this battery drives the presentation surface — the SDL
//! shell, the Vulkan renderer, the render census, or the graphical
//! campaign route — and compiles only under the default-on
//! `presentation` feature. The headless configuration builds it as
//! an EMPTY test binary; every headless battery lives in the
//! feature-independent files.)
#![cfg(feature = "presentation")]

//! R8's crowd-loop measurement battery (project-review campaign,
//! "admit skeletal assets once and retain their bind data"): runs
//! the ACTUAL production pose loops — the locomotion crowd's
//! per-tick `advance_batch → corner_instances_into →
//! evaluate_population_poses_locomotion` sequence (the corner
//! demo's `step_plain` body) and the scripted corner's per-frame
//! `evaluate_population_poses` — and measures, through the
//! animation core's R8 audit seams
//! (`engine_animation::bind_construction_count` /
//! `skin_matrix_evaluation_count`):
//!
//! - BIND CONSTRUCTION COUNT: exactly ONE construction for the
//!   process-retained admitted rig at first use, and ZERO per
//!   batch/frame afterward (the pre-fix corner step reconstructed
//!   the skeleton and its inverse bind once per evaluation batch —
//!   once per presented frame on the scripted path).
//! - PER-CHARACTER WORK: exactly ONE pose→skin-matrix evaluation
//!   per WALKING character per tick (the standers share the cached
//!   rest block and evaluate nothing), with the per-tick timing
//!   printed for the report (measured, never asserted — the counts
//!   are the deterministic claims).
//!
//! This is a SEPARATE TEST BINARY on purpose: the counters are
//! process-wide, and the engine-slice lib battery's own oracle
//! tests construct binds directly — process isolation keeps the
//! exact-count assertions meaningful.

use engine_animation::asset::humanoid_admitted_rig;
use engine_animation::{
    SkinBind, bind_construction_count, humanoid_skeleton, skin_matrix_evaluation_count,
};
use engine_slice::corner_population::{
    Block, Phase, WALK_STRIDE_SECONDS, corner_npc_tints, corner_population_phases,
    evaluate_population_poses,
};
use engine_slice::corner_routes::{
    corner_instances_into, corner_population_locomotion, evaluate_population_poses_locomotion,
};
use std::time::Instant;

/// The demo clock's tick (the fixed-timestep accumulator's own dt —
/// the crowd steps at exactly 1/60).
const DEMO_DT: f32 = 1.0 / 60.0;

/// Serializes the tests that measure the process-wide audit seams —
/// cargo runs a binary's tests in parallel, and the counters belong
/// to the whole process (poison-tolerant: a panicked holder must
/// not cascade).
static MEASUREMENT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn the_crowd_loop_constructs_no_binds_and_one_skin_per_walking_character() {
    let _guard = MEASUREMENT_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let (routes, mut states, present) = corner_population_locomotion();
    let tints = corner_npc_tints();
    // The crowd's own pre-sized instance buffer (LocomotionCrowd's
    // construction shape: 24 slots, refilled in place every tick).
    let mut instances = Vec::new();
    instances.resize(
        states.len(),
        engine_renderer::proxy_instances::ProxyInstance {
            transform: engine_renderer::proxy_instances::InstanceTransform {
                pos: [0.0, 0.0, 0.0],
                turn: 0,
                scale: 0.0,
            },
            tint: [0.0, 0.0, 0.0],
            alpha: 1.0,
            pose_index: 0,
        },
    );
    let mut poses: Vec<Block> = Vec::new();

    // Warm the admitted rig (the process's FIRST pose evaluation
    // constructs it — exactly once, ever).
    evaluate_population_poses_locomotion(&states, &mut poses);
    let binds_before = bind_construction_count();
    let skins_before = skin_matrix_evaluation_count();

    // The ACTUAL crowd loop — the corner demo's step_plain body, the
    // same three production calls in the same order, for 240 ticks
    // (four sim seconds at the demo clock).
    const TICKS: usize = 240;
    let mut total_walkers: u64 = 0;
    let start = Instant::now();
    for _ in 0..TICKS {
        engine_core::npc_locomotion::advance_batch(
            &routes,
            &mut states,
            &present,
            DEMO_DT,
            None,
            0.3,
            1.75,
        );
        let walkers = states.iter().filter(|state| state.speed != 0.0).count();
        corner_instances_into(&states, &tints, &mut instances);
        let skins_at_tick = skin_matrix_evaluation_count();
        evaluate_population_poses_locomotion(&states, &mut poses);
        // PER-CHARACTER WORK: one skin evaluation per walking
        // character, exactly (the standers share the cached rest
        // block and add nothing).
        assert_eq!(
            skin_matrix_evaluation_count() - skins_at_tick,
            walkers as u64,
            "one skin evaluation per walking character (the standers ride the rest block)"
        );
        // The palette shape the instance list's pose indices select.
        let any_stander = states.iter().any(|state| state.speed == 0.0);
        assert_eq!(
            poses.len(),
            walkers + usize::from(any_stander),
            "the palette is [rest?] + one block per walker"
        );
        total_walkers += walkers as u64;
    }
    let elapsed = start.elapsed();

    // BIND CONSTRUCTION COUNT: zero across the whole run — the
    // admitted rig is retained, not reconstructed per batch.
    assert_eq!(
        bind_construction_count(),
        binds_before,
        "no inverse-bind reconstruction across {TICKS} crowd ticks (R8: admit once, retain)"
    );
    // And the total per-character work is exactly the walkers
    // walked (no hidden evaluations).
    assert_eq!(
        skin_matrix_evaluation_count() - skins_before,
        total_walkers,
        "total skin evaluations == total walking character-ticks"
    );
    // The measurement line for the report (measured, never asserted).
    println!(
        "CROWD_MEASUREMENT ticks={TICKS} total={elapsed:?} per_tick={:?} ns_per_character_tick={}",
        elapsed / TICKS as u32,
        elapsed.as_nanos() as u64 / total_walkers.max(1)
    );
}

#[test]
fn the_scripted_corner_frames_share_the_admitted_rig() {
    let _guard = MEASUREMENT_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let phases = corner_population_phases();
    let walkers = phases
        .iter()
        .filter(|phase| matches!(phase, Phase::Walk(_)))
        .count();
    let mut poses: Vec<Block> = Vec::new();

    // Warm (the rig may already be retained from the crowd test in
    // this process — either way, nothing new may construct below).
    evaluate_population_poses(0, &phases, &mut poses);
    let binds_before = bind_construction_count();
    let skins_before = skin_matrix_evaluation_count();

    // The scripted corner's per-frame evaluation: two full stride
    // cycles (132 frames at 60 Hz).
    for k in 0..132u64 {
        let skins_at_frame = skin_matrix_evaluation_count();
        evaluate_population_poses(k, &phases, &mut poses);
        assert_eq!(
            skin_matrix_evaluation_count() - skins_at_frame,
            walkers as u64,
            "frame {k}: one skin evaluation per walking entry"
        );
    }
    assert_eq!(
        bind_construction_count(),
        binds_before,
        "no inverse-bind reconstruction across 132 presented frames (was once per frame)"
    );
    assert_eq!(
        skin_matrix_evaluation_count() - skins_before,
        132 * walkers as u64,
        "total skin evaluations == frames x walkers"
    );
}

#[test]
fn the_admitted_rig_is_retained_and_bit_identical_to_fresh_construction() {
    let _guard = MEASUREMENT_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    // Retention: the same rig, by pointer, across pose evaluations.
    let rig = humanoid_admitted_rig();
    let (_, states, _) = corner_population_locomotion();
    let mut poses: Vec<Block> = Vec::new();
    evaluate_population_poses_locomotion(&states, &mut poses);
    evaluate_population_poses_locomotion(&states, &mut poses);
    assert!(
        std::ptr::eq(rig, humanoid_admitted_rig()),
        "the admitted rig is the same allocation across evaluations"
    );
    // Bit-identity: the retained bind equals a FRESH compatibility
    // construction over the same fixture (the retention changed no
    // bytes — what the per-batch reconstruction used to produce).
    let fresh = SkinBind::from_skeleton(&humanoid_skeleton());
    assert_eq!(
        rig.bind.inverse_binds(),
        fresh.inverse_binds(),
        "the retained bind is bit-identical to the from-scratch construction"
    );
    // The stride the loop samples at is the fixture's own.
    assert_eq!(WALK_STRIDE_SECONDS, 1.1);
}
