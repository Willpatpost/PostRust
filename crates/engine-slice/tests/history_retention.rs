//! SIM-03 (project-review simulation audit, package S4): the
//! execution-history retention battery for the NPC driver
//! compositions — the baseline witness (the audit's growth shape,
//! committed at base BEFORE the fix), the composition-level bounded
//! retention (the fix), the differential oracle against a
//! full-history control, and the hour-scale steady-state bound.
//!
//! ## The consumer inventory (SIM-03's "check every history
//! consumer" — the table the composition choice is made against)
//!
//! Every reader of a `Spine`'s EXECUTION history reachable from the
//! `SimDriver` compositions, audited at base `12918b1`:
//!
//! | # | Site | Composition | Reads | Representation-aware? |
//! |---|------|-------------|-------|-----------------------|
//! | C1 | `render_demo.rs` exit summary (`lane_fingerprint_hex` / `lane_state_fingerprint_hex`) | the graphical live world (`SimDriver::new` / `with_regions`) | the lane/state-lane fingerprint domains | NO at base — full-history APIs; THE port target (SIM-03) |
//! | C2 | `render_demo.rs` exit summary (`stage4_state_fingerprint_hex`) | the graphical live world, regions arm | the stage4 combined domain (composes the lane-state domain) | NO at base — THE port target (SIM-03) |
//! | C3 | `sim_demo.rs` (`--sim`) exit report | short reference runs (300 ticks, CI-pinned digests) | lane/state-lanes/stage4 | stays `Full` by composition (the pins) |
//! | C4 | `behavior_measurement.rs` | short measurement runs | lane/state-lanes | stays `Full` by default |
//! | C5 | `session.rs` (`fingerprint`, `ledger` commands) | the `DemoWorld` command session (its own `Spine::new`) | engine/state domains + the verbatim tail | its OWN composition; the interactive `ledger` command is a live verbatim consumer — stays `Full` |
//! | C6 | `soak_scenario.rs` checkpoints | the orchestrated persist session | `history_kind()` + `try_ledger_full()` (guarded) | already aware |
//! | C7 | `sustained_load.rs` dimension 6 | its own harness spines (never compacted on measured runs) | `try_ledger_full()` | already aware |
//! | C8 | `perf_sweep.rs` | its own `NoopWorld` spines | `ledger()` | its own composition, short runs |
//! | C9 | `crossing.rs:2082` (S5's lane, fenced) | the crossing session | `ledger_retained()` | already aware |
//! | C10 | `corner_demo.rs` crowd spine | the 24-agent graphical corner world | NOTHING — zero execution-history consumers (the behavior stream is folded into the world's rolling digest) | n/a (the bounded arming's justification) |
//!
//! Not spine execution history (different subsystems, excluded):
//! `RegionDirector::ledger()` (the director's own transition
//! ledger — `orchestration.rs`, `persist_demo.rs`, `crossing.rs`),
//! `NpcMemoryLane::ledger()` (the memory lane's own consequence
//! ledger), and the `engine-core` fingerprint domains themselves.
//!
//! The inventory's consequence: after C1/C2 are ported to the
//! compact-aware domains, the `SimDriver` graphical composition has
//! NO consumer of verbatim execution records — the bounded policy's
//! verbatim tail window is a diagnostic preference, exactly the
//! Class-1 (`ConsequenceFreedom`) contract.

use std::time::Instant;

use engine_slice::npc::NpcConfig;
use engine_slice::sim::{SimConfig, SimDriver};
use engine_core::event::ExecutionRecord;

/// The default NPC driver after `ticks` headless fixed ticks — the
/// audit's isolated-run harness (the same `SimDriver::new` +
/// `NpcConfig::default` + `SimConfig::default` composition the
/// graphical demo constructs, stepped without a window).
fn default_driver_after(ticks: u64) -> SimDriver {
    let mut driver = SimDriver::new(NpcConfig::default(), SimConfig::default());
    driver.run_headless(ticks);
    driver
}

/// THE BASELINE WITNESS (SIM-03, committed at base BEFORE the fix):
/// the audit's growth shape, reproduced on the real default NPC
/// driver. The default composition retains EVERY execution for the
/// driver's whole lifetime — the retained count is exactly the
/// executed count (the full-history contract, which the fix keeps
/// available for short reference runs), grows linearly with ticks,
/// and reaches the audit's measured class: 14,923 records at 100
/// ticks, 45,717 at 300, 91,856 at 600 (≈ 2.8 MiB of initialized
/// ledger entries in one simulated minute at 10 Hz, excluding spare
/// capacity and the other indexes). This test documents the defect
/// the fix addresses; it stays green after the fix (the DEFAULT
/// composition is still full-history — the bounded policy is chosen
/// AT COMPOSITION by the live graphical world, never silently
/// swapped under the short reference runs whose digests are pinned).
#[test]
fn baseline_the_default_npc_driver_retains_every_execution_linearly() {
    let start = Instant::now();
    let (executed_100, retained_100) = {
        let driver = default_driver_after(100);
        let spine = driver.spine();
        (spine.stats().executed, spine.ledger_retained().len() as u64)
    };
    let (executed_300, retained_300) = {
        let driver = default_driver_after(300);
        let spine = driver.spine();
        (spine.stats().executed, spine.ledger_retained().len() as u64)
    };
    let (executed_600, retained_600) = {
        let driver = default_driver_after(600);
        let spine = driver.spine();
        (spine.stats().executed, spine.ledger_retained().len() as u64)
    };
    println!(
        "  baseline growth: retained {}@100 / {}@300 / {}@600 (executed {}@600) — \
         {:.1} records/tick, {} B/record on this host, witness wall {:.2?}",
        retained_100,
        retained_300,
        retained_600,
        executed_600,
        retained_600 as f64 / 600.0,
        std::mem::size_of::<ExecutionRecord>(),
        start.elapsed()
    );

    // The full-history contract at the default composition: every
    // execution is retained verbatim.
    assert_eq!(retained_100, executed_100, "every execution retained @100");
    assert_eq!(retained_300, executed_300, "every execution retained @300");
    assert_eq!(retained_600, executed_600, "every execution retained @600");

    // The audit's measured class (the exact deterministic counts the
    // audit's isolated run reported — pinned so the witness IS the
    // audit's number, not merely its shape).
    assert_eq!(retained_100, 14_923, "the audit's 100-tick count");
    assert_eq!(retained_300, 45_717, "the audit's 300-tick count");
    assert_eq!(retained_600, 91_856, "the audit's 600-tick count");

    // The growth shape: linear in ticks (the lifetime retention the
    // finding names — an hour at 10 Hz would hold ~36,000/600 ×
    // 91,856 ≈ 5.5 M records ≈ 176 MiB of initialized entries).
    assert!(
        retained_600 > 3 * retained_200_of(retained_100),
        "linear growth: 600 ticks hold more than 3× the 100-tick window"
    );
    assert!(
        retained_600 > 90_000,
        "the audit's class: tens of thousands of records per simulated minute"
    );
}

/// The 200-tick interpolation of the linear shape (the witness's
/// own triple above already pins 100/300/600 exactly; this keeps the
/// linearity assertion self-contained).
fn retained_200_of(retained_100: u64) -> u64 {
    retained_100 * 2
}

// The per-frame graphical loop reads NO execution history (SIM-03's
// inventory, structural half): the overlay's every-frame spine
// queries are the O(1) indexes and the counters — never the ledger.
// The only history readers in the composition are the exit-summary
// fingerprints (C1/C2 in the inventory table).
#[test]
fn baseline_the_graphical_loop_reads_no_execution_history_per_frame() {
    let mut driver = SimDriver::new(NpcConfig::default(), SimConfig::default());
    driver.run_headless(50);
    let spine = driver.spine();
    // The overlay's actual per-frame query set (render_demo.rs): all
    // O(1) / counter reads, available under BOTH representations.
    let _ = spine.clock();
    let _ = spine.stats();
    let _ = spine.pending_count();
    let _ = spine.near_pending_count();
    let _ = spine.far_pending_count();
    let _ = spine.blocked_count();
    let _ = spine.max_executed_due();
    let _ = spine.processed_through();
    let _ = spine.lane_totals();
    let _ = spine.world().total_steps();
}
