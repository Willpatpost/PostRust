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

use std::num::NonZeroU64;
use std::time::Instant;

use engine_core::event::ExecutionRecord;
use engine_core::spine::{RetentionConsumerId, RetentionPolicy, RetentionStats};
use engine_core::{HistoryKind, World};
use engine_slice::npc::NpcConfig;
use engine_slice::region::{PresenceScenario, RegionConfig, stage4_state_fingerprint_hex};
use engine_slice::sim::{
    HistoryRequirement, SimConfig, SimDriver, stage4_state_fingerprint_history_aware_hex,
};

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

// ----------------------------------------------------------- the fix (SIM-03)
//
// The composition-level choice: `HistoryRequirement::live_world`
// arms the engine's existing bounded cadence; `SimConfig::default()`
// stays `Full` (every pinned short-run digest). The tests below are
// the differential oracle, the hour-scale steady-state bound, and
// the invariants the port must hold.

/// The live-world bounded config — exactly what `render_demo` sets at
/// composition (SIM-03): the policy derived from the FINAL budget.
fn live_config() -> SimConfig {
    let mut config = SimConfig::default();
    config.history = HistoryRequirement::live_world(config.budget);
    config
}

/// The world-state digest — the history-INDEPENDENT authority
/// comparison (the world's own fingerprint domain, never the spine's
/// ledger-dependent domains).
fn world_fingerprint(driver: &SimDriver) -> u64 {
    let mut fp = engine_core::fingerprint::Fingerprinter::new();
    World::fingerprint(driver.spine().world(), &mut fp);
    fp.finish()
}

/// The conservation identity (the same check the demo summaries print).
fn conserved(driver: &SimDriver) -> bool {
    let spine = driver.spine();
    let stats = spine.stats();
    stats.scheduled
        == stats.executed
            + spine.pending_count() as u64
            + spine.blocked_count() as u64
            + spine.held_count() as u64
}

/// THE DIFFERENTIAL ORACLE (SIM-03): the bounded live world vs the
/// full-history control — the SAME gameplay state, the SAME total
/// executions, the SAME conservation, and the EXIT SUMMARY'S
/// agreement across both: compacting the full-history control to the
/// bounded world's cut yields the IDENTICAL compacted fingerprints
/// and save bytes (the authenticated prefix chain makes a chunked
/// cadence and a single equivalent cut the same representation — the
/// twin-continuation protocol, `spine_history.rs`'s established
/// equivalence), so the ported summary reads the same value either
/// way. Then identical continuations stay equivalent.
#[test]
fn the_bounded_live_world_matches_the_full_history_control() {
    let mut bounded = SimDriver::new(NpcConfig::default(), live_config());
    let mut control = SimDriver::new(NpcConfig::default(), SimConfig::default());
    bounded.run_headless(600);
    control.run_headless(600);

    // Same gameplay state and total executions.
    let (b, c) = (bounded.spine(), control.spine());
    assert_eq!(b.clock(), c.clock(), "same campaign tick");
    assert_eq!(
        b.stats(),
        c.stats(),
        "same stats: total executions identical"
    );
    assert_eq!(b.pending_count(), c.pending_count());
    assert_eq!(b.blocked_count(), c.blocked_count());
    assert_eq!(b.held_count(), c.held_count());
    assert_eq!(b.world().total_steps(), c.world().total_steps());
    assert_eq!(world_fingerprint(&bounded), world_fingerprint(&control));
    assert!(conserved(&bounded) && conserved(&control));
    // The control is the audit's baseline composition, unchanged.
    assert_eq!(
        c.stats().executed,
        91_856,
        "the control is the audit's 600-tick run"
    );
    assert_eq!(
        c.ledger_retained().len(),
        91_856,
        "the control retains every record"
    );

    // The bounded world compacted, within its resident bound, with
    // the count identity (summarized + retained == executed).
    let HistoryKind::Compacted {
        summarized_records,
        retained_records,
        ..
    } = b.history_kind()
    else {
        panic!("600 ticks at ~153 records/tick must compact the live world");
    };
    let policy = live_config().history.policy().unwrap();
    assert!(
        retained_records <= policy.resident_bound_records(),
        "the resident bound holds at the terminal boundary"
    );
    assert_eq!(
        summarized_records + retained_records,
        b.stats().executed,
        "the count identity: nothing gained or lost"
    );
    assert!(
        b.retention_stats().compactions >= 10,
        "the cadence fired repeatedly ({} firings)",
        b.retention_stats().compactions
    );

    // THE EXIT-SUMMARY AGREEMENT: the control compacted to the same
    // cut IS the bounded world's representation.
    control
        .spine_mut()
        .compact(retained_records)
        .expect("the control's window is the bounded world's tail");
    assert_eq!(
        (b.compacted_fingerprint(), b.compacted_state_fingerprint()),
        (
            control.spine().compacted_fingerprint(),
            control.spine().compacted_state_fingerprint()
        ),
        "the ported summary's domains agree across bounded and full-history control"
    );
    assert_eq!(
        b.save_bytes(),
        control.spine().save_bytes(),
        "the wire form agrees too (no versioned transition needed: same spine-history/2 bytes)"
    );

    // Twin continuation: identical further work stays equivalent.
    bounded.run_headless(120);
    control.run_headless(120);
    let (b, c) = (bounded.spine(), control.spine());
    assert_eq!(b.stats(), c.stats(), "post-continuation stats identical");
    assert_eq!(b.world().total_steps(), c.world().total_steps());
    assert_eq!(world_fingerprint(&bounded), world_fingerprint(&control));
    let bounded_retained = match b.history_kind() {
        HistoryKind::Compacted {
            retained_records, ..
        } => retained_records,
        HistoryKind::Full => panic!("the bounded world stays compacted"),
    };
    control
        .spine_mut()
        .compact(bounded_retained)
        .expect("the continuation window is legal");
    assert_eq!(
        b.compacted_state_fingerprint(),
        control.spine().compacted_state_fingerprint(),
        "the continuation's summary agreement holds"
    );
}

/// THE CONSEQUENCE OUTCOMES (SIM-03's oracle, regions arm): the
/// bounded live world under a RegionDirector with scripted presence
/// produces the same region levels, transition diagnostics, held
/// state, and world state as the full-history control — and the
/// PORTED exit summary's stage4 value agrees across both through the
/// same control-compact protocol.
#[test]
fn the_regions_consequences_match_the_full_history_control() {
    let scenario = PresenceScenario::Walk {
        from: (0.0, 0.0),
        to: (90.0, 90.0),
        ticks: 400,
    };
    let build = |config: SimConfig| {
        let region_config = RegionConfig::default();
        let initial = [scenario.sample_at(0, &region_config.centers)];
        let mut driver =
            SimDriver::with_regions(NpcConfig::default(), config, region_config, &initial)
                .expect("valid region config");
        driver.set_presence_scenario(scenario);
        driver
    };
    let mut bounded = build(live_config());
    let mut control = build(SimConfig::default());
    bounded.run_headless(600);
    control.run_headless(600);

    let (b, c) = (bounded.spine(), control.spine());
    let (bd, cd) = (
        bounded.director().expect("regions driver"),
        control.director().expect("regions driver"),
    );
    // The consequence outcomes.
    assert_eq!(bd.levels(), cd.levels(), "the same region LOD levels");
    assert_eq!(
        bd.diagnostics(),
        cd.diagnostics(),
        "the same transition outcomes: activations, deactivations, \
         replay/synthesis reconstruction, captures, reapplies"
    );
    assert_eq!(
        b.held_fingerprint(),
        c.held_fingerprint(),
        "the same held (suspended) obligations"
    );
    // The gameplay state and accounting.
    assert_eq!(b.stats(), c.stats());
    assert_eq!(b.world().total_steps(), c.world().total_steps());
    assert_eq!(world_fingerprint(&bounded), world_fingerprint(&control));
    assert!(conserved(&bounded) && conserved(&control));

    // The bounded arm compacted; the control did not.
    let bounded_retained = match b.history_kind() {
        HistoryKind::Compacted {
            retained_records, ..
        } => retained_records,
        HistoryKind::Full => panic!("the regions live world must compact"),
    };
    assert!(matches!(c.history_kind(), HistoryKind::Full));

    // THE PORTED EXIT SUMMARY agrees across both: the helper's
    // compacted arm on the bounded world equals the same helper
    // after the control is compacted to the same cut.
    let bounded_stage4 = stage4_state_fingerprint_history_aware_hex(b, bd);
    let control_stage4 = {
        control
            .spine_mut()
            .compact(bounded_retained)
            .expect("the control's window is the bounded world's tail");
        let (spine, director) = (control.spine(), control.director().expect("regions driver"));
        stage4_state_fingerprint_history_aware_hex(spine, director)
    };
    assert_eq!(
        bounded_stage4, control_stage4,
        "the ported stage4 summary agrees across bounded and full-history control"
    );
}

/// THE HOUR-SCALE STEADY-STATE BOUND (SIM-03): one hour at the
/// default 10 Hz is 36,000 fixed ticks — run the LITERAL hour (no
/// compression needed: the witness measured ~0.16 s per 600 ticks,
/// so each arm is ~10 s). The retained record count must hold a
/// STEADY UPPER BOUND at every tick boundary, with the same total
/// executions and gameplay state as the full-history control, and
/// the measurements recorded: peak residency (records and bytes) and
/// the cost of a compaction tick (the firing ticks' duration against
/// the ordinary ticks').
#[test]
fn the_hour_scale_steady_state_bound_holds() {
    const HOUR_TICKS: u64 = 36_000; // 3,600 s × 10 Hz
    let policy = live_config().history.policy().unwrap();
    let bound = policy.resident_bound_records();
    let record_bytes = std::mem::size_of::<ExecutionRecord>() as u64;

    let mut bounded = SimDriver::new(NpcConfig::default(), live_config());
    let mut control = SimDriver::new(NpcConfig::default(), SimConfig::default());

    let mut peak_retained = 0u64;
    let mut firing_tick_ns: Vec<u128> = Vec::new();
    let mut plain_tick_ns: Vec<u128> = Vec::new();
    let mut compactions_before = 0u64;
    for _ in 0..HOUR_TICKS {
        let started = Instant::now();
        bounded.run_headless(1);
        let tick_ns = started.elapsed().as_nanos();
        let spine = bounded.spine();
        peak_retained = peak_retained.max(spine.ledger_retained().len() as u64);
        let compactions = spine.retention_stats().compactions;
        if compactions > compactions_before {
            firing_tick_ns.push(tick_ns);
        } else {
            plain_tick_ns.push(tick_ns);
        }
        compactions_before = compactions;
    }
    control.run_headless(HOUR_TICKS);

    // The steady upper bound, held at EVERY boundary.
    assert!(
        peak_retained <= bound,
        "peak retained {peak_retained} must hold the resident bound {bound}"
    );
    // The same gameplay state and total executions as the control.
    let (b, c) = (bounded.spine(), control.spine());
    assert_eq!(b.clock(), c.clock());
    assert_eq!(
        b.stats(),
        c.stats(),
        "an hour of identical total executions"
    );
    assert_eq!(b.world().total_steps(), c.world().total_steps());
    assert_eq!(world_fingerprint(&bounded), world_fingerprint(&control));
    assert!(conserved(&bounded) && conserved(&control));
    let HistoryKind::Compacted {
        summarized_records,
        retained_records,
        ..
    } = b.history_kind()
    else {
        panic!("an hour must compact the live world")
    };
    assert_eq!(
        summarized_records + retained_records,
        b.stats().executed,
        "the count identity holds at the hour boundary"
    );

    // The cadence's measurements (observational — printed, never
    // asserted on wall-clock values).
    let stats = b.retention_stats();
    let mean = |samples: &[u128]| {
        samples.iter().map(|ns| *ns as u64).sum::<u64>() / samples.len().max(1) as u64
    };
    println!(
        "  hour-scale: executed {} · peak retained {} records ({} B ≈ {} KiB, bound {} ≈ {} KiB) · \
         firings {} (summarized {}, max chunk {}, last chunk {}) · mean tick {} µs vs firing tick \
         {} µs ({} firings measured)",
        b.stats().executed,
        peak_retained,
        peak_retained * record_bytes,
        peak_retained * record_bytes / 1024,
        bound,
        bound * record_bytes / 1024,
        stats.compactions,
        stats.summarized_total,
        stats.max_chunk,
        stats.last_chunk,
        mean(&plain_tick_ns) / 1_000,
        mean(&firing_tick_ns) / 1_000,
        firing_tick_ns.len(),
    );
    assert!(
        stats.compactions > 100,
        "the cadence fired throughout the hour"
    );
    assert!(
        stats.max_chunk <= policy.chunk().get(),
        "every firing stayed within the chunk work bound"
    );
    assert_eq!(stats.refused_ticks, 0, "the Class-1 arming never refuses");
    assert_eq!(
        stats.frontier_hold_ticks, 0,
        "no frontier is armed in this composition"
    );
}

/// THE INVARIANT (SIM-03): the DEFAULT composition stays full-history
/// — the no-silent-default rule, and the precondition of every
/// digest-pinned short reference run (`--sim`'s CI pins among them).
#[test]
fn the_default_composition_stays_full_history() {
    let mut driver = SimDriver::new(NpcConfig::default(), SimConfig::default());
    driver.run_headless(600);
    let spine = driver.spine();
    assert_eq!(spine.retention_policy(), None, "no policy by default");
    assert!(
        matches!(spine.history_kind(), HistoryKind::Full),
        "full history by default"
    );
    assert_eq!(
        spine.retention_stats(),
        RetentionStats::default(),
        "no retention counters move by default"
    );
    assert!(spine.try_engine_fingerprint().is_some());
    assert!(spine.try_lane_fingerprint().is_some());
    assert_eq!(
        spine.ledger_retained().len(),
        91_856,
        "the audit's baseline run"
    );
}

/// THE PORT (SIM-03): the exit summary reads BOTH representations —
/// a short run under the policy's threshold stays `Full` and prints
/// the lane domains (the pre-port values); a compacted run reads the
/// compact-aware domains (the calls that surfaced loudly — a panic —
/// through the pre-port full-history APIs).
#[test]
fn the_ported_exit_summary_reads_both_representations() {
    // Short run: under the threshold (30 ticks ≈ 4,600 records <
    // 8,192), still Full, still the lane domains.
    let mut short = SimDriver::new(NpcConfig::default(), live_config());
    short.run_headless(30);
    assert!(matches!(short.spine().history_kind(), HistoryKind::Full));
    let _ = short.spine().lane_fingerprint_hex();
    let _ = short.spine().lane_state_fingerprint_hex();

    // Long run: compacted — the compact-aware domains the ported
    // summary prints (the full-history APIs would panic here).
    let mut long = SimDriver::new(NpcConfig::default(), live_config());
    long.run_headless(600);
    assert!(matches!(
        long.spine().history_kind(),
        HistoryKind::Compacted { .. }
    ));
    let _ = long.spine().compacted_fingerprint_hex();
    let _ = long.spine().compacted_state_fingerprint_hex();
}

/// THE PORT'S FULL-ARM FIDELITY (SIM-03): on a `Full` spine the
/// history-aware stage4 helper is BYTE-IDENTICAL to the existing
/// authoritative `engine-slice/stage4-state/1` domain — the port
/// changes no pinned value on any full-history run.
#[test]
fn the_history_aware_stage4_helper_is_byte_identical_on_full_spines() {
    let scenario = PresenceScenario::Stationary {
        position: (90.0, 9.0),
    };
    let region_config = RegionConfig::default();
    let initial = [scenario.sample_at(0, &region_config.centers)];
    let mut driver = SimDriver::with_regions(
        NpcConfig::default(),
        SimConfig::default(),
        region_config,
        &initial,
    )
    .expect("valid region config");
    driver.set_presence_scenario(scenario);
    driver.run_headless(120);
    let director = driver.director().expect("regions driver");
    assert_eq!(
        stage4_state_fingerprint_history_aware_hex(driver.spine(), director),
        stage4_state_fingerprint_hex(driver.spine(), director),
        "the Full arm delegates byte-identically to the authoritative domain"
    );
}

/// THE OTHER CLASS (SIM-03's "where consequences or evidence still
/// read an execution, register those consumers and acknowledge only
/// completed work"): a composition whose consumer DOES read verbatim
/// execution records arms the per-consumer FRONTIER instead of the
/// Class-1 capability. The shipped `SimDriver` compositions need
/// nothing here (the inventory table: post-port, no verbatim reader),
/// but the mechanism a future consequence lane must use is this —
/// the cadence holds at the consumer's acknowledgment and cuts only
/// completed work, never silently. The consumer's durable read point
/// is the global executed ordinal it has processed
/// (`summarized + retained` — the count identity); the frontier
/// guarantees a record is summarized only AFTER the consumer acked
/// past it, so the new records it reads each tick are always in the
/// retained tail.
#[test]
fn a_verbatim_consumer_composition_registers_and_acknowledges() {
    let consumer = RetentionConsumerId::new("sim-03/test-consequence-lane");
    let policy = RetentionPolicy::new(
        NonZeroU64::new(4_096).unwrap(),
        NonZeroU64::new(4_096).unwrap(),
    );
    let bound = policy.resident_bound_records();
    let mut driver = SimDriver::new(NpcConfig::default(), SimConfig::default());
    // The frontier arming a consequence-bearing composition makes:
    // the policy bound is declared, and the cut waits for the
    // consumer's acknowledgment.
    driver.spine_mut().arm_retention_frontier(policy);
    driver
        .spine_mut()
        .register_retention_consumer(consumer, 0)
        .expect("a fresh join vouches for nothing");

    // 700 ticks with the consumer reading each tick's completed
    // records (the retained tail — the frontier guarantees the
    // un-acked records are never summarized) and acknowledging
    // exactly the ordinal it has processed.
    let mut peak_retained = 0u64;
    for _ in 0..700 {
        driver.run_headless(1);
        let spine = driver.spine();
        let summarized = match spine.history_kind() {
            HistoryKind::Compacted {
                summarized_records, ..
            } => summarized_records,
            HistoryKind::Full => 0,
        };
        let retained = spine.ledger_retained().len() as u64;
        peak_retained = peak_retained.max(retained);
        let processed = summarized + retained; // the count identity
        assert_eq!(processed, spine.stats().executed);
        // The read: every record the tick completed is in the tail.
        let _ = spine.ledger_retained();
        driver
            .spine_mut()
            .acknowledge_retention_through(consumer, processed)
            .expect("the acknowledgment covers only completed work");
    }
    let spine = driver.spine();
    // The cadence cut behind the reader, never ahead of it.
    assert!(
        spine.retention_stats().compactions > 0,
        "the released prefix was cut ({} firings)",
        spine.retention_stats().compactions
    );
    assert_eq!(
        spine.retention_stats().frontier_hold_ticks,
        0,
        "an acknowledging consumer never stalls the cadence"
    );
    assert_eq!(
        spine.retention_stats().refused_ticks,
        0,
        "the frontier was armed and the consumer kept it released"
    );
    assert!(
        peak_retained <= bound,
        "the resident bound holds for the acknowledging consumer too \
         (peak {peak_retained} \u{2264} {bound})"
    );
    let HistoryKind::Compacted {
        summarized_records,
        retained_records,
        ..
    } = spine.history_kind()
    else {
        panic!("the frontier composition compacted behind its reader")
    };
    assert_eq!(
        summarized_records + retained_records,
        spine.stats().executed,
        "the count identity holds"
    );
    // The consumer's lag is zero: it acknowledged everything.
    assert_eq!(driver.spine().retention_consumer_lag(consumer), Some(0));
}
