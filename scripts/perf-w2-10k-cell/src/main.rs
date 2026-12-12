//! perf-w2-10k-cell — the W2 `spine-10k-active` exact-cell wrapper
//! (dec2audit.md §8.5 W2; §8.6-1 "required active-work wrappers").
//!
//! Runs the same population calibration, skip rules and double-run
//! digest checks as the 1k, 5k and 20k reference matrix. The wrapper
//! adds a compacted save comparison, per-tick timing and Linux VmHWM.
//!
//! Workload parameters are fixed INSIDE this route and printed in its
//! own output (the baseline runner's house rule): population 10,000,
//! budget 200 / near reserve 60, seed 1337, the three LOD scenarios,
//! warm-up 60 + 540 measured ticks for the per-tick pass. Exit is
//! nonzero on any determinism divergence (the cells assert
//! conservation internally, as the matrix does).

use std::time::Instant;

use engine_core::{Fingerprinter, Spine, World};
use engine_slice::sustained_load::{
    SustainedWorld, install_sustained_schedules, lod_scenarios, measure_compacted_representation,
    percentiles, reference_config, resident_bytes, run_reference_population,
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

/// Resident set in bytes and the peak VmHWM in KiB, Linux only — the
/// honesty rule: `None` is reported as "unmeasured on this platform",
/// never omitted silently (the same rule `sustained_load.rs` applies
/// to its per-cell resident reading).
fn memory_census() -> (Option<u64>, Option<u64>) {
    let resident = resident_bytes();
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

fn main() {
    println!("=== W2 spine-10k-active — the exact 10,000-genuinely-active cell (dec2 §8.5 W2) ===");
    println!(
        "workload: SustainedWorld real routine chains bound to the world entity count at \
         population {POPULATION} (the sustained codec — every identity carries a chain), \
         budget 200 / near reserve 60, seed 1337, the matrix's composition rules at this \
         population only"
    );
    let (run_cells, skipped) = run_reference_population(POPULATION, |report| {
        report.print();
        println!("  determinism proof: DOUBLE-RUN IDENTICAL");
    })
    .expect("fixed benchmark workload fits v1");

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
    let world = SustainedWorld::new(POPULATION, reference_config(), lod_scenarios()[1].1)
        .expect("fixed benchmark workload fits v1");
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
    let [median, p95, p99] = percentiles(&mut walls_ns, [0.5, 0.95, 0.99]);
    println!(
        "tick wall (ns, ticks {}+ post-warmup): min={:.0} p50={:.0} p95={:.0} p99={:.0} max={:.0} mean={:.1}",
        WARM_UP_TICKS + 1,
        walls_ns.iter().cloned().fold(f64::INFINITY, f64::min),
        median,
        p95,
        p99,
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
