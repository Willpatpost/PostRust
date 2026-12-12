//! perf-w2-10k-cell — the W2 `spine-10k-active` exact-cell wrapper
//! (dec2audit.md §8.5 W2; §8.6-1 "required active-work wrappers").
//!
//! THE NAMED GAP THIS CLOSES (AVAILABILITY.md, the d81f120 session):
//! the sustained-load reference matrix and the capacity envelope fix
//! their populations at [1k, 5k, 20k] (`run_reference_matrix` /
//! `run_capacity_envelope` in `crates/engine-slice/src/sustained_load.rs`)
//! — no existing CLI entry point emits the EXACT 10,000 cell. This
//! wrapper drives the SAME public cell machinery
//! (`calibrate_base_demand`, `CellSpec::base`, `run_cell_deterministic`,
//! `measure_compacted_representation`) at population 10,000 with the
//! matrix's own composition rules (measured `D_base`, the mechanical
//! skip rule, the composition-derived overlay, the recovery-horizon
//! derivation, the bounded overload horizon at population ≥ 5k), so
//! the audit row's measurement set is emitted by the routes' own
//! report printer, not re-declared here:
//!
//! - actual active chains/executions — the cells' scheduled/executed
//!   counters (the sustained codec binds routine identity to the
//!   world entity count, so at population 10,000 the chains are
//!   genuinely active; the entity-scale codec's id<1000 limitation
//!   does NOT apply to this codec);
//! - tick p50/p95/p99/max — the per-tick wall pass below (the cells
//!   sample execution per 50-tick window; the row wants per-tick);
//! - backlog — the per-lane backlog/classification lines;
//! - budget exhaustion — the failure/saturation line;
//! - memory — the cells' resident/snapshot line + the harness's own
//!   /proc resident/VmHWM census (the runner's outer /proc sampler
//!   corroborates per process);
//! - final digest — the per-cell double-run trace digest + world
//!   fingerprint (the determinism proof).
//!
//! THIN BY CONSTRUCTION: no engine source is changed and no route is
//! duplicated — the composition loop mirrors `run_reference_matrix`'s
//! per-population body verbatim (this population only), and the two
//! pieces the matrix does not expose per-tick (the wall distribution)
//! or at this population (the compacted variant, the calibration) are
//! driven through their own public entry points. The recovery-horizon
//! derivation is restated here because the upstream helper is private
//! to `sustained_load.rs`; it is a line-for-line restatement of the
//! same rule (probe arc 100 / probe horizon 600 / cap 1200), and the
//! `[horizon]` lines it prints are compared across runs by the
//! summarizer.
//!
//! Workload parameters are fixed INSIDE this route and printed in its
//! own output (the baseline runner's house rule): population 10,000,
//! budget 200 / near reserve 60, seed 1337, the three LOD scenarios,
//! warm-up 60 + 540 measured ticks for the per-tick pass. Exit is
//! nonzero on any determinism divergence (the cells assert
//! conservation internally, as the matrix does).

use std::time::Instant;

use engine_core::{Fingerprinter, LodLevel, Spine, World};
use engine_slice::npc::{NpcConfig, REGION_COUNT};
use engine_slice::sustained_load::{
    CellSpec, SustainedWorld, WorkloadClass, calibrate_base_demand, derived_horizon,
    install_sustained_schedules, lod_scenarios, measure_compacted_representation,
    measured_drain_tick, run_cell, run_cell_deterministic, steady_state_mean,
};

/// The exact cell's population — the workload this wrapper exists to
/// measure (the audit row's "10,000 genuinely active NPCs").
const POPULATION: usize = 10_000;

/// The per-tick pass's warm-up (the perf-sweep convention the
/// post-warmup line label carries: ticks 61+ are the measured set).
const WARM_UP_TICKS: u64 = 60;
/// The per-tick pass's measured horizon — 600 total, the sustained
/// cell's own default horizon, so the pass covers exactly one
/// mixed-lod cell's worth of ticks.
const MEASURED_TICKS: u64 = 540;

/// The house percentile estimator (the `sorted_percentile` shape
/// shared by the sustained-load report and `benchmark::report`):
/// sort, then the ceil(q·n)-1 index. Restated because the upstream
/// helper is private to `sustained_load.rs`.
fn sorted_percentile(values: &mut [f64], quantile: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let index = ((quantile * values.len() as f64).ceil() as usize)
        .saturating_sub(1)
        .min(values.len() - 1);
    values[index]
}

/// Resident set in bytes and the peak VmHWM in KiB, Linux only — the
/// honesty rule: `None` is reported as "unmeasured on this platform",
/// never omitted silently (the same rule `sustained_load.rs` applies
/// to its per-cell resident reading).
fn memory_census() -> (Option<u64>, Option<u64>) {
    let resident = std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|statm| {
            let mut fields = statm.split_whitespace();
            fields.next()?;
            let pages: u64 = fields.next()?.parse().ok()?;
            Some(pages * 4096)
        });
    let vmhwm = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find_map(|line| line.strip_prefix("VmHWM:"))
                .and_then(|value| value.trim_end_matches("kB").trim().parse::<u64>().ok())
        });
    (resident, vmhwm)
}

/// The recovery-horizon derivation, restated line-for-line from the
/// matrix's own rule (the upstream `derive_recovery_horizon` is
/// private to `sustained_load.rs`; its public pieces —
/// `measured_drain_tick` and `derived_horizon` — are used verbatim):
/// a 100-tick arc probe MEASURES the drain at this exact composition,
/// then the horizon is 10× the measured drain, capped at 1,200 ticks
/// for bounded pod resources (the cap is STATED whenever it binds,
/// never hidden). Compositions that do not drain within the probe get
/// the explicit bounded observation window — the backlog/age trend is
/// reported and NO complete recovery is claimed.
fn derive_recovery_horizon_at(mut spec: CellSpec, population: usize) -> CellSpec {
    const ARC_TICKS: u64 = 100;
    const PROBE_HORIZON: u64 = 600;
    const HORIZON_CAP: u64 = 1_200;
    let mut probe = spec.clone();
    probe.recovery_at = Some(ARC_TICKS);
    probe.horizon = PROBE_HORIZON;
    let probe_report = run_cell(&probe).expect("fixed benchmark workload fits v1");
    spec.recovery_at = Some(ARC_TICKS);
    match measured_drain_tick(&probe_report.windows) {
        Some(drain_end) => {
            let drain_ticks = drain_end.saturating_sub(ARC_TICKS);
            let derived = derived_horizon(drain_ticks);
            spec.horizon = derived.min(HORIZON_CAP);
            println!(
                "   [horizon] recovery @ population {population}: drain measured {drain_ticks} \
                 ticks after a {ARC_TICKS}-tick arc → derived 10× = {derived} ticks{}",
                if spec.horizon < derived {
                    format!(
                        " — CAPPED at {} for bounded pod resources (stated, not hidden)",
                        spec.horizon
                    )
                } else {
                    String::new()
                }
            );
        }
        None => {
            spec.horizon = if population >= 5_000 { 300 } else { 600 };
            println!(
                "   [horizon] recovery @ population {population}: NO complete drain within the \
                 {PROBE_HORIZON}-tick probe (the post-arc base alone meets/exceeds the budget, \
                 or drains slower than the probe) — explicit bounded observation window of {} \
                 ticks; the backlog/age trend is reported and NO complete recovery is claimed",
                spec.horizon
            );
        }
    }
    spec
}

fn main() {
    println!("=== W2 spine-10k-active — the exact 10,000-genuinely-active cell (dec2 §8.5 W2) ===");
    println!(
        "workload: SustainedWorld real routine chains bound to the world entity count at \
         population {POPULATION} (the sustained codec — every identity carries a chain), \
         budget 200 / near reserve 60, seed 1337, the matrix's composition rules at this \
         population only"
    );
    println!(
        "harness: the sustained-load cell machinery via its public entry points \
         (calibrate_base_demand / CellSpec::base / run_cell_deterministic / \
         measure_compacted_representation); no engine source changed"
    );

    let near_regions = [false; REGION_COUNT];
    let config = NpcConfig {
        seed: 1337,
        near_regions,
        region_lods_enabled: true,
        ..NpcConfig::default()
    };

    let mut run_cells = 0usize;
    let mut skipped = 0usize;

    // The matrix's per-population body (run_reference_matrix), this
    // population only: composition calibration, then the demand
    // classes with the mechanical skip rule, the mixed-lod cell on
    // the mixed scenario, and the changing-presence variant.
    for scenario in lod_scenarios() {
        let samples = calibrate_base_demand(POPULATION, &config, scenario.1, 200, 60, 200)
            .expect("fixed benchmark workload fits v1");
        let base = steady_state_mean(&samples);
        println!(
            "-- population {POPULATION} scenario {} (measured D_base {base:.1}/tick) --",
            scenario.0
        );
        for class in [
            WorkloadClass::LowDemand,
            WorkloadClass::NearSaturation,
            WorkloadClass::Overload,
            WorkloadClass::Recovery,
        ] {
            let target = f64::from(class.target_demand_per_tick(200));
            if base >= target {
                skipped += 1;
                println!(
                    "   [N/A] {}: base {base:.1} ≥ target {target:.0} — the class is undefined here (reason-coded, never padded)",
                    class.name()
                );
                continue;
            }
            let mut spec = CellSpec::base(class, POPULATION, scenario);
            spec.overlay_near = (target - base).round() as u32;
            if class == WorkloadClass::Recovery {
                spec = derive_recovery_horizon_at(spec, POPULATION);
            }
            if POPULATION >= 5_000 && class == WorkloadClass::Overload {
                // Bounded observation cost at scale (the pending scan
                // is linear in backlog); the horizon is printed per
                // cell — never a hidden cap (the matrix's own rule).
                spec.horizon = 300;
            }
            run_the_cell(&spec);
            run_cells += 1;
        }
        // Class 5 (the §5 split's subject) rides the mixed scenario.
        if scenario.0 == "mixed" {
            let spec = CellSpec::base(WorkloadClass::MixedLod, POPULATION, scenario);
            run_the_cell(&spec);
            run_cells += 1;
        }
    }
    // Class 6 (F4's scaled mechanism, labeled): harness-driven LOD
    // transitions on the mixed scenario — mixed → all-EventDriven at
    // tick 200 (the matrix's per-population closing cell).
    let mixed = lod_scenarios()[1];
    let mut spec = CellSpec::base(WorkloadClass::ChangingPresence, POPULATION, mixed);
    spec.lod_transitions = vec![(200u64, [LodLevel::EventDriven; REGION_COUNT])];
    run_the_cell(&spec);
    run_cells += 1;

    // The compacted-representation variant (F3) at this population —
    // the full-history save vs the compacted `spine-history/2` save.
    println!("-- compacted-representation variant (F3) --");
    measure_compacted_representation(POPULATION).expect("fixed benchmark workload fits v1");

    // The per-tick wall pass: the audit row's "tick p50/p95/p99/max".
    // The same construction as the mixed-lod cell above (seed, config,
    // scenario, budget/reserve), driven once more with per-tick wall
    // sampling — the cell's own report samples execution per 50-tick
    // window, so the per-tick distribution needs this pass. The
    // logical work is identical (the cell's double-run digest above
    // proves the construction's determinism); only the wall samples
    // are this pass's own.
    println!(
        "-- per-tick wall distribution (the mixed-lod construction; warm-up {WARM_UP_TICKS} + \
         {MEASURED_TICKS} measured ticks; the cell above samples per window, this pass per tick) --"
    );
    let world =
        SustainedWorld::new(POPULATION, config, mixed.1).expect("fixed benchmark workload fits v1");
    let mut spine = Spine::with_reservation(world, 200, 60);
    install_sustained_schedules(&mut spine);
    let executed_before = spine.stats().executed;
    let scheduled_before = spine.stats().scheduled;
    for _ in 0..WARM_UP_TICKS {
        spine.run_tick();
    }
    // One replacement per execution, full ledger, fixed budget.
    let executions = 200 * MEASURED_TICKS as usize;
    spine
        .try_reserve_execution_window(executions, executions)
        .expect("W2 observation window");
    let mut walls_ns: Vec<f64> = Vec::with_capacity(MEASURED_TICKS as usize);
    for _ in 0..MEASURED_TICKS {
        let start = Instant::now();
        spine.run_tick();
        walls_ns.push(start.elapsed().as_nanos() as f64);
    }
    let stats = spine.stats();
    let mut fingerprint = Fingerprinter::new();
    spine.world().fingerprint(&mut fingerprint);
    let mean = walls_ns.iter().sum::<f64>() / walls_ns.len() as f64;
    println!(
        "tick wall (ns, ticks {}+ post-warmup): min={:.0} p50={:.0} p95={:.0} p99={:.0} max={:.0} mean={:.1}",
        WARM_UP_TICKS + 1,
        walls_ns.iter().cloned().fold(f64::INFINITY, f64::min),
        sorted_percentile(&mut walls_ns.clone(), 0.50),
        sorted_percentile(&mut walls_ns.clone(), 0.95),
        sorted_percentile(&mut walls_ns.clone(), 0.99),
        walls_ns.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
        mean
    );
    println!(
        "  active-work proof: population {POPULATION} · entity_count {} · scheduled {} · \
         executed {} over the pass (warm-up {WARM_UP_TICKS} + measured {MEASURED_TICKS} ticks) — \
         the sustained codec binds routine identity to the world entity count, so the \
         chains are genuinely active (the entity-scale codec's id<1000 limitation does \
         not apply to this codec)",
        spine.world().entity_count(),
        stats.scheduled - scheduled_before,
        stats.executed - executed_before
    );
    println!(
        "  final digest (the pass's own construction): world fingerprint {} · spine state \
         fingerprint {} · save bytes {}",
        fingerprint.finish_hex(),
        spine.state_fingerprint_hex(),
        spine.save_bytes().len()
    );

    let (resident, vmhwm) = memory_census();
    println!(
        "  memory (harness census): resident {} / VmHWM {} KiB (the cells' own resident/\
         snapshot lines carry the per-cell form; the runner's outer /proc sampler \
         corroborates per process)",
        resident
            .map(|bytes| bytes.to_string())
            .unwrap_or_else(|| "unmeasured on this platform".to_string()),
        vmhwm
            .map(|kib| kib.to_string())
            .unwrap_or_else(|| "unmeasured on this platform".to_string())
    );

    println!(
        "=== W2 exact-10k cell COMPLETE: {run_cells} cells measured (each double-run) + 1 \
         compacted-representation variant + 1 per-tick wall pass, {skipped} N/A reason-coded \
         — the honest cell, never padded ==="
    );
}

/// One cell, double-run, printed by the route's own §7 report printer
/// (the matrix's exact per-cell protocol: the assert is the
/// determinism gate — a divergence fails the route).
fn run_the_cell(spec: &CellSpec) {
    let (report, _second, deterministic) =
        run_cell_deterministic(spec).expect("fixed benchmark workload fits v1");
    assert!(
        deterministic,
        "cell {}/{} diverged between runs",
        spec.class.name(),
        spec.scenario
    );
    report.print();
    println!(
        "  determinism proof: {}",
        if deterministic {
            "DOUBLE-RUN IDENTICAL"
        } else {
            "DIVERGED (hard failure)"
        }
    );
}
