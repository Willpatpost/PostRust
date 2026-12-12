//! The P2 sustained-load CI regressions (Cycle 1, SEAT B): the
//! deterministic, logical subset of the amended acceptance matrix —
//! no wall-clock thresholds in CI, no crash-test-seams dependency,
//! platform-uniform (Linux-only memory sampling stays report-side).
//! The exact expected values derive from the measured composition
//! table (1k-mixed real-chain base ≈ 84/tick; 1k-full ≈ 154/tick)
//! and from the pure-synthetic instrument's arithmetic
//! (`population: 0` — demand is exactly the overlay).

mod common;
use engine_core::{Decoder, Diagnostics, Encoder, Level, LodLevel, SaveError, SaveWorld, Spine};
use engine_slice::npc::NpcConfig;

use engine_slice::npc::REGION_COUNT;
use engine_slice::sustained_load::{
    CellSpec, LaneVerdict, MAX_ENTITY_COUNT, SustainedWorld, WorkloadClass, WorkloadError,
    classify, derived_horizon, install_sustained_schedules, lod_scenarios, measured_drain_tick,
    run_cell, run_cell_deterministic, sustained_routine_parts, sustained_routine_payload,
};

/// The runner's stated cadence-budget policy (period 6): near budget
/// 12, far budget 144 — the classify() inputs the slice assertions
/// reuse.
const NEAR_CADENCE_BUDGET: u64 = 12;
const FAR_CADENCE_BUDGET: u64 = 144;

/// §8.2a — the classifier's overload measurement: a synthetic
/// workload with a KNOWN growth rate (30/tick demand against budget
/// 20 → the backlog grows at exactly 10 overdue events per logical
/// tick) must classify Overloaded with that measured rate in
/// per-LOGICAL-TICK units (R2: never a per-window 500). Demand
/// source: the pure-synthetic instrument (population 0 — no chains,
/// demand is exactly the overlay; the spine's own ledger accounting
/// is the oracle).
#[test]
fn classifier_overload_measures_known_growth_rate() {
    let mut spec = CellSpec::base(WorkloadClass::Overload, 0, lod_scenarios()[0]);
    spec.budget = 20;
    spec.reserve = 8;
    spec.overlay_near = 30;
    spec.horizon = 250;
    let report = run_cell(&spec).unwrap();
    let slope = report.classification.near_overdue_slope;
    assert!(
        (slope - 10.0).abs() < 0.5,
        "the rate must be ≈10 overdue events per LOGICAL TICK (measured {slope})"
    );
    assert_eq!(report.classification.near, LaneVerdict::Overloaded);
    assert_eq!(
        report.executed, 5_000,
        "execution is budget-capped at exactly 20/tick × 250 ticks"
    );
    assert!(
        report.late_executions > 0,
        "the deferred identities run late"
    );
    assert!(report.conservation_holds);
    let last = report.windows.last().expect("windowed");
    assert!(
        last.near_overdue > 0,
        "the growth is demonstrated, not hidden"
    );
}

/// R2 — gradual unsustainability: a genuinely positive but small
/// long-run growth rate (21/tick demand against budget 20 → exactly
/// +1 overdue event per logical tick) must classify Overloaded with
/// that measured rate — never mislabeled Sustainable because a
/// window-unit threshold swallowed the gradual growth.
#[test]
fn classifier_gradual_overload_reports_small_positive_rate() {
    let mut spec = CellSpec::base(WorkloadClass::Overload, 0, lod_scenarios()[0]);
    spec.budget = 20;
    spec.reserve = 8;
    spec.overlay_near = 21;
    spec.horizon = 250;
    let report = run_cell(&spec).unwrap();
    let slope = report.classification.near_overdue_slope;
    assert!(
        (slope - 1.0).abs() < 0.2,
        "the gradual rate must report ≈1 overdue event per logical tick (measured {slope})"
    );
    assert_eq!(report.classification.near, LaneVerdict::Overloaded);
    let last = report.windows.last().expect("windowed");
    assert!(last.near_overdue > 0, "the backlog grows without bound");
    assert!(report.conservation_holds);
}

/// §8.2b — the classifier's recovery measurement: the overload arc
/// (30/tick for 100 ticks) then demand falls to zero; the backlog
/// (exactly 1,000 events) drains at 20/tick, every scheduled event
/// executes exactly once, conservation holds throughout, and the
/// verdict sequence across the arc is Overloaded → Recovering →
/// Sustainable.
#[test]
fn classifier_recovery_drains_with_conservation() {
    let mut spec = CellSpec::base(WorkloadClass::Recovery, 0, lod_scenarios()[0]);
    spec.budget = 20;
    spec.reserve = 8;
    spec.overlay_near = 30;
    spec.recovery_at = Some(100);
    spec.horizon = 300;
    let report = run_cell(&spec).unwrap();
    assert_eq!(report.scheduled, 3_000, "30/tick × 100 ticks");
    assert_eq!(
        report.executed, 3_000,
        "the arc drains fully: every scheduled identity executes exactly once"
    );
    let last = report.windows.last().expect("windowed");
    assert_eq!(last.near_overdue, 0, "zero overdue backlog at the end");
    assert_eq!(last.pending_near, 0, "zero pending at the end");
    assert!(report.conservation_holds);
    assert_eq!(
        classify(
            &report.windows[0..2],
            NEAR_CADENCE_BUDGET,
            FAR_CADENCE_BUDGET
        )
        .near,
        LaneVerdict::Overloaded,
        "the arc's overload phase classifies overloaded"
    );
    assert_eq!(
        classify(
            &report.windows[1..3],
            NEAR_CADENCE_BUDGET,
            FAR_CADENCE_BUDGET
        )
        .near,
        LaneVerdict::Recovering,
        "the drain phase classifies recovering"
    );
    assert_eq!(
        classify(
            &report.windows[3..],
            NEAR_CADENCE_BUDGET,
            FAR_CADENCE_BUDGET
        )
        .near,
        LaneVerdict::Sustainable,
        "the post-drain steady state classifies sustainable"
    );
    assert_eq!(
        measured_drain_tick(&report.windows),
        Some(150),
        "backlog 1,000 at tick 100 drains at 20/tick → zero at tick 150"
    );
}

/// §8.2c (the restated guard) — the class-1 cell at 1k-mixed: real
/// chains (measured D_base ≈ 84/tick) plus a 16/tick near overlay ≈
/// the 0.5× budget target. The guard is ZERO OVERDUE BACKLOG (§5 —
/// not raw pending, which legitimately holds the designed pipeline
/// depth), zero budget exhaustion, zero lateness, both lanes
/// Sustainable.
#[test]
fn classifier_low_demand_is_zero_backlog() {
    let mut spec = CellSpec::base(WorkloadClass::LowDemand, 1_000, lod_scenarios()[1]);
    spec.overlay_near = 16;
    spec.horizon = 300;
    let report = run_cell(&spec).unwrap();
    for (index, window) in report.windows.iter().enumerate() {
        assert_eq!(window.near_overdue, 0, "window {index}: no near overdue");
        assert_eq!(window.far_overdue, 0, "window {index}: no far overdue");
        assert_eq!(
            window.near_backlogged, 0,
            "window {index}: no near backlogged ticks"
        );
        assert_eq!(
            window.far_backlogged, 0,
            "window {index}: no far backlogged ticks"
        );
        assert_eq!(window.budget_exhausted, 0, "window {index}: no exhaustion");
    }
    assert_eq!(report.late_executions, 0, "nothing runs late");
    assert_eq!(report.budget_exhausted_ticks, 0);
    assert_eq!(report.classification.near, LaneVerdict::Sustainable);
    assert_eq!(report.classification.far, LaneVerdict::Sustainable);
    let last = report.windows.last().expect("windowed");
    assert!(
        last.pending_far > 0,
        "far pending is the designed pipeline depth (not-yet-due), never backlog"
    );
    assert!(report.conservation_holds);
}

/// §8.3 — the §5 split end-to-end: the 1k-mixed base with an
/// injected near-lane excess (130/tick overlay → total ≈ 214/tick >
/// the 200 budget) must classify the NEAR lane overloaded (real
/// backlog: overdue grows, near-backlogged ticks accrue) while the
/// FAR lane stays at its designed cadence (zero overdue, zero
/// far-backlogged ticks, its pending is the designed pipeline depth)
/// — reported as separate lane series, never summed.
#[test]
fn mixed_lod_split_far_cadence_vs_near_backlog() {
    let mut spec = CellSpec::base(WorkloadClass::MixedLod, 1_000, lod_scenarios()[1]);
    spec.overlay_near = 130;
    spec.horizon = 300;
    let report = run_cell(&spec).unwrap();
    assert_eq!(
        report.classification.near,
        LaneVerdict::Overloaded,
        "the injected near excess is real backlog"
    );
    assert_eq!(
        report.classification.far,
        LaneVerdict::Sustainable,
        "the far lanes' low execution rate is BY DESIGN (§5)"
    );
    let last = report.windows.last().expect("windowed");
    assert!(last.near_overdue > 0, "near overdue backlog exists");
    assert!(last.far_overdue == 0, "far overdue backlog is zero");
    assert!(report.near_backlogged_ticks > 0);
    assert_eq!(
        report.far_backlogged_ticks, 0,
        "far never backlogs under the near excess"
    );
    assert!(
        last.pending_far > 0,
        "far pending remains the designed pipeline depth"
    );
    assert!(report.conservation_holds);
}

// The repeatability proof only applies to worlds the checkpoint can
// represent. Check the complete ID space, including both known aliases.
fn verify_v1_admission() {
    let lods = lod_scenarios()[1].1;
    for entity in 0..MAX_ENTITY_COUNT {
        let word = sustained_routine_payload(entity, 123).unwrap();
        assert_eq!(sustained_routine_parts(word), Some((entity, 123)));
    }
    for entity in [65_536, 131_072, usize::MAX] {
        assert_eq!(sustained_routine_payload(entity, 0), None);
    }
    let mut edge = Spine::new(
        SustainedWorld::new(65_536, NpcConfig::default(), lods).unwrap(),
        200,
    );
    install_sustained_schedules(&mut edge);
    assert_eq!(edge.pending_count(), 65_536);
    assert_eq!(edge.stats().scheduled, 65_536);
    let restored =
        Spine::<SustainedWorld>::restore(&edge.save_bytes(), Diagnostics::new(Level::Error))
            .unwrap();
    assert_eq!(edge.save_bytes(), restored.save_bytes());
    let bad = CellSpec::base(WorkloadClass::MixedLod, 65_537, lod_scenarios()[1]);
    assert!(matches!(
        run_cell(&bad),
        Err(WorkloadError::Population(65_537))
    ));

    let mut invalid = Encoder::new();
    invalid.write_u64(1337);
    invalid.write_u64(6);
    invalid.write_u64(65_537);
    assert!(matches!(
        SustainedWorld::restore(&mut Decoder::new(invalid.as_bytes())),
        Err(SaveError::Limit {
            kind: "entity count",
            value: 65_537,
            max: 65_536,
            ..
        })
    ));

    for (cfg, expected) in [
        (
            NpcConfig {
                commitment_window: 3,
                ..NpcConfig::default()
            },
            WorkloadError::CommitmentWindow(3),
        ),
        (
            NpcConfig {
                simplify_factor: 3,
                ..NpcConfig::default()
            },
            WorkloadError::SimplifyFactor(3),
        ),
        (
            NpcConfig {
                activity_period: u64::MAX,
                ..NpcConfig::default()
            },
            WorkloadError::ActivityPeriod(u64::MAX),
        ),
    ] {
        // A later transition can activate either multiplier even from Full.
        assert_eq!(
            SustainedWorld::new(64, cfg, [LodLevel::Full; REGION_COUNT]).err(),
            Some(expected)
        );
    }
}

fn verify_v1_continuation() {
    let config = NpcConfig {
        seed: 1337,
        activity_period: 2,
        ..NpcConfig::default()
    };
    let world = SustainedWorld::new(64, config, [LodLevel::EventDriven; REGION_COUNT]).unwrap();
    let mut original = Spine::with_reservation(world, 200, 60);
    install_sustained_schedules(&mut original);
    original.run_ticks(10);
    let mut resumed =
        Spine::<SustainedWorld>::restore(&original.save_bytes(), Diagnostics::new(Level::Error))
            .unwrap();
    for tick in 11..=70 {
        let lod = match tick {
            11..=25 => LodLevel::EventDriven,
            26..=40 => LodLevel::Simplified,
            41..=55 => LodLevel::Full,
            _ => LodLevel::Dormant,
        };
        for s in [&mut original, &mut resumed] {
            s.world_mut().set_region_lods([lod; REGION_COUNT]);
            s.run_tick();
        }
        assert_eq!(
            original.state_fingerprint_hex(),
            resumed.state_fingerprint_hex(),
            "tick {tick}"
        );
        assert_eq!(original.save_bytes(), resumed.save_bytes(), "tick {tick}");
    }
}

/// §8.4 — the double-run determinism proof at CI scale: every class,
/// 1k population, two independent constructions of the same
/// specification — byte-identical trace digests and world
/// fingerprints (the same proof the reference matrix runs at every
/// population).
#[test]
fn double_run_determinism_all_classes() {
    verify_steady_state_window(false);
    verify_steady_state_window(true);
    verify_v1_admission();
    verify_v1_continuation();
    let classes = [
        WorkloadClass::LowDemand,
        WorkloadClass::NearSaturation,
        WorkloadClass::Overload,
        WorkloadClass::Recovery,
        WorkloadClass::MixedLod,
        WorkloadClass::ChangingPresence,
    ];
    for class in classes {
        let mut spec = CellSpec::base(class, 1_000, lod_scenarios()[1]);
        spec.horizon = 150;
        match class {
            WorkloadClass::LowDemand => spec.overlay_near = 16,
            WorkloadClass::NearSaturation => spec.overlay_near = 116,
            WorkloadClass::Overload => spec.overlay_near = 316,
            WorkloadClass::Recovery => {
                spec.overlay_near = 216;
                spec.recovery_at = Some(60);
                spec.horizon = 200;
            }
            WorkloadClass::MixedLod => {}
            WorkloadClass::ChangingPresence => {
                spec.lod_transitions = vec![(75u64, [LodLevel::EventDriven; REGION_COUNT])];
            }
        }
        let (_first, _second, deterministic) = run_cell_deterministic(&spec).unwrap();
        assert!(
            deterministic,
            "class {} must be double-run identical",
            class.name()
        );
    }
}

/// F6 — the horizon derivation anchors per population: the
/// pure-synthetic population's drain is exactly 50 ticks (backlog
/// 1,000 at 20/tick) → horizon 500; the 1k-mixed population's own
/// drain (base ≈ 84/tick continuing after the arc) is measured on
/// ITS arc and derives its own horizon — never one global drain time.
#[test]
fn horizon_derivation_from_measured_drain() {
    use engine_slice::sustained_load::percentiles;
    assert_eq!(percentiles(&mut [], [0.50, 0.99]), [0.0; 2]);
    assert_eq!(
        percentiles(&mut [3.0, 1.0, 4.0, 2.0], [0.0, 0.50, 0.51, 0.99, 1.0]),
        [1.0, 2.0, 3.0, 4.0, 4.0]
    );
    let mut synthetic = CellSpec::base(WorkloadClass::Recovery, 0, lod_scenarios()[0]);
    synthetic.budget = 20;
    synthetic.reserve = 8;
    synthetic.overlay_near = 30;
    synthetic.recovery_at = Some(100);
    synthetic.horizon = 300;
    let synthetic_report = run_cell(&synthetic).unwrap();
    let synthetic_drain =
        measured_drain_tick(&synthetic_report.windows).expect("the synthetic arc drains");
    assert_eq!(synthetic_drain, 150);
    assert_eq!(derived_horizon(synthetic_drain - 100), 500);

    let mut mixed = CellSpec::base(WorkloadClass::Recovery, 1_000, lod_scenarios()[1]);
    mixed.overlay_near = 216;
    mixed.recovery_at = Some(100);
    mixed.horizon = 400;
    let mixed_report = run_cell(&mixed).unwrap();
    let mixed_drain = measured_drain_tick(&mixed_report.windows).expect("the 1k arc drains");
    assert!(
        mixed_drain > 100,
        "the 1k drain completes after the arc (measured: {mixed_drain})"
    );
    assert!(
        derived_horizon(mixed_drain) >= 10 * (mixed_drain - 100),
        "the derived horizon is at least 10× this population's measured drain"
    );
    assert!(mixed_report.conservation_holds);
}

/// C2-P2 (Cycle 2, C1): sustainability at the MEASURED budget — the
/// 5k-mixed composition, genuinely overdue at the 200 baseline (the
/// archived envelope evidence), is sustained at its measured minimum
/// budget 800 (reserve 240, the 30% ratio): zero overdue on both
/// lanes, zero lateness, both lanes Sustainable — the budget binds,
/// not the CPU. CI-scale horizon 300 (bounded; the full-horizon
/// before/after evidence is the archived envelope run).
#[test]
fn sustainability_at_measured_budget() {
    let mut spec = CellSpec::base(WorkloadClass::NearSaturation, 5_000, lod_scenarios()[1]);
    spec.budget = 800;
    spec.reserve = 240;
    spec.horizon = 300;
    let (report, _second, deterministic) = run_cell_deterministic(&spec).unwrap();
    assert!(
        deterministic,
        "the envelope-budget cell is double-run identical"
    );
    let last = report.windows.last().expect("windowed");
    assert_eq!(
        last.near_overdue, 0,
        "zero near overdue at the measured budget"
    );
    assert_eq!(
        last.far_overdue, 0,
        "zero far overdue at the measured budget"
    );
    assert_eq!(report.late_executions, 0, "nothing runs late");
    assert_eq!(report.classification.near, LaneVerdict::Sustainable);
    assert_eq!(report.classification.far, LaneVerdict::Sustainable);
    assert!(report.conservation_holds);
}

/// C2-P2 (Cycle 2, C1): near-lane starvation-freedom HOLDS at the
/// raised budget/reserve — the b3 logic at the envelope parameters:
/// under a far flood (900/tick) at budget 800 / reserve 240, the near
/// lane's demand (60/tick, within its reserve) executes fully every
/// tick (zero near overdue, zero near-backlogged ticks) while the far
/// lane honestly overloads (demand 900 vs capacity 800: far executes
/// 740/tick, the far backlog grows, and it is classified overloaded —
/// never hidden).
#[test]
fn near_starvation_freedom_at_raised_budget() {
    let mut spec = CellSpec::base(WorkloadClass::Overload, 0, lod_scenarios()[0]);
    spec.budget = 800;
    spec.reserve = 240;
    spec.overlay_near = 60;
    spec.overlay_far = 900;
    spec.horizon = 200;
    let (report, _second, deterministic) = run_cell_deterministic(&spec).unwrap();
    assert!(
        deterministic,
        "the starvation-freedom cell is double-run identical"
    );
    for (index, window) in report.windows.iter().enumerate() {
        assert_eq!(window.near_overdue, 0, "window {index}: near never starves");
        assert_eq!(
            window.near_backlogged, 0,
            "window {index}: near never backlogs"
        );
    }
    assert_eq!(report.near_backlogged_ticks, 0);
    let last = report.windows.last().expect("windowed");
    assert!(
        last.far_overdue > 0,
        "the far flood's backlog is demonstrated, not hidden"
    );
    assert_eq!(report.classification.near, LaneVerdict::Sustainable);
    assert_eq!(report.classification.far, LaneVerdict::Overloaded);
    assert_eq!(
        report.executed, 160_000,
        "execution is budget-capped at exactly 800/tick × 200 ticks"
    );
    assert!(report.conservation_holds);
}

// The audited W2 workload, including the same warm-up and both
// retention policies. Only the measured pass receives capacity hints.
fn verify_steady_state_window(bounded: bool) {
    use engine_core::spine::{ConsequenceFreedom, RetentionPolicy};
    use std::num::NonZeroU64;
    let run = |reserve: bool| {
        let cfg = NpcConfig {
            seed: 1337,
            near_regions: [false; REGION_COUNT],
            region_lods_enabled: true,
            ..NpcConfig::default()
        };
        let world = SustainedWorld::new(10_000, cfg, lod_scenarios()[1].1).unwrap();
        let mut spine = Spine::with_reservation(world, 200, 60);
        if bounded {
            let window = NonZeroU64::new(256).unwrap();
            spine.set_retention_policy(
                RetentionPolicy::new(window, window),
                ConsequenceFreedom::permanently_free(),
            );
        }
        install_sustained_schedules(&mut spine);
        spine.run_ticks(60);
        if reserve {
            spine
                .try_reserve_execution_window(if bounded { 0 } else { 108_000 }, 108_000)
                .unwrap();
            let measured = common::HostAllocScope::new();
            spine.run_ticks(540);
            assert_eq!(
                measured.count(),
                0,
                "sustained steady state, bounded={bounded}"
            );
        } else {
            spine.run_ticks(540);
        }
        assert_eq!(spine.stats().executed, 120_000);
        spine.save_bytes()
    };
    assert!(run(false) == run(true));
}
