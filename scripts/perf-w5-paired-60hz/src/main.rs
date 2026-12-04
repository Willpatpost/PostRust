//! perf-w5-paired-60hz — the W5 `persistence-roundtrip-60hz` paired
//! integrated runner (dec2audit.md §8.5 W5; §8.6-1 "required
//! active-work wrappers").
//!
//! THE NAMED GAP THIS CLOSES (AVAILABILITY.md, the d81f120 session):
//! no existing route measures save/load/publication latency WHILE a
//! 60 Hz workload is active. The existing W5 family measures the
//! boundaries in isolation (`w5-persistence`, the component
//! distributions with LocalFile and SQLite printed separately) or
//! without wall pacing (`w5-persist-demo`, the free-tick headless
//! replay whose ticks never settle accrued time debt). The graphical
//! soak pairs the presentation cadence with the campaign but needs a
//! GPU. This harness drives the SAME public campaign machinery
//! (`PersistDemo::open_or_recover` / `advance` / `poll` / `publish` /
//! `drain_bounded` / `wait_current` / `finalize`) under a harness-side
//! deadline-paced 60 frames/s loop with the campaign fixed-step clock
//! at 60 ticks/s — the graphical loop's own `FrameTiming` policy
//! (every frame advances the accumulator by the FULL raw elapsed
//! interval), so a persistence boundary that outlasts a frame's
//! budget accrues fixed-step debt that the outstanding counters and
//! the bounded drain report honestly. No engine source is changed.
//!
//! Per process (the runner's timing protocol, fresh dirs per run):
//!
//! - window 1 — a fresh campaign under the stage6-v1-short scripted
//!   scenario (the tick-indexed workload: scripted presence, bursts,
//!   the deliberate action, the scheduled publications), 900 frames
//!   @ 60 fps with the S6-C1 evidence collector attached (the
//!   designed latency-measurement surface: the per-sample
//!   capture/admission/completion/confirmation/close/recovery
//!   families), then the pinned no-new-wall-time drain
//!   (`drain_bounded`), the tracked publication's blocking
//!   completion, and the single graceful close;
//! - the recovery + zero-advance roundtrip — reopen the closed
//!   campaign (the recovery latency family), then immediately close
//!   the UNCHANGED recovered state and reopen again: the second
//!   recovery's restored stage-4 fingerprint must equal the first's
//!   (save → load → save → load preserves the state exactly), the
//!   recovered clock must equal the closed clock;
//! - window 2 — the recovered campaign continues under the same
//!   pairing (300 frames, one mid-window publication), drains, and
//!   closes again: the recovered campaign's own conservation,
//!   required-confirmation, and completion ledger.
//!
//! Every gate is a hard exit: any drain-gate/coverage/close/evidence
//! failure or equivalence divergence exits nonzero with the failure
//! named. Wall-dependent quantities (frame intervals, latencies) are
//! measured and reported as measured — never asserted identical
//! across processes; the cross-run identity set is the logical
//! outcome lines (clocks, counts, fingerprints, verdicts), which the
//! summarizer compares.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use engine_slice::orchestration::CompletionDisposition;
use engine_slice::persist_demo::{PersistDemo, PublicationState, soak_drain_gate};
use engine_slice::sim::SimConfig;
use engine_slice::soak_evidence::{EvidenceCollector, EvidenceConfig};
use engine_slice::soak_scenario::{
    PublicationTerminal, STAGE6_SCENARIO_SEED, SoakScenario, SoakScenarioId, coverage_gate_failure,
};

/// The pairing's tick rate: the campaign fixed-step clock runs at
/// 60 ticks/s against the 60 frames/s loop — nominally one tick per
/// frame, the tightest pairing, so any boundary that blocks a frame
/// directly starves ticks (the accrued debt the drain then settles).
const TICK_HZ: u32 = 60;
/// The frame loop's target cadence (the vsync stand-in on a pod with
/// no physical GPU — stated in the output, never a presentation
/// claim; the owner rig carries the presentation pairing).
const FRAME_HZ: f64 = 60.0;
/// Window 1's frame count (15 s at 60 fps — the stage6-v1-short
/// horizon of 300 scripted ticks completes well inside it, leaving
/// post-workload steady pairing in the window).
const WINDOW1_FRAMES: u32 = 900;
/// Window 2's frame count (5 s of recovered-campaign continuation).
const WINDOW2_FRAMES: u32 = 300;
/// Window 2's mid-window publication frame (the recovered campaign's
/// own capture/admission/completion/confirmation cycle).
const WINDOW2_PUBLISH_AT: u32 = 150;
/// The bounded stabilization drain's deadline (S6-C3 §6's separately
/// configurable bound; an incomplete drain is REPORTED, and the drain
/// gate fails the run).
const DRAIN_DEADLINE_SECS: u64 = 5;

/// The house percentile estimator (the `sorted_percentile` shape
/// shared by the sustained-load report and `benchmark::report`):
/// sort, then the ceil(q·n)-1 index.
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

fn stats_line(label: &str, values: &mut [f64]) -> String {
    if values.is_empty() {
        return format!("{label}: NO SAMPLES (named, never zero-filled)");
    }
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let min = values.iter().cloned().fold(f64::INFINITY, f64::min);
    let max = values.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    format!(
        "{label}: n={} p50 {:.3} / p95 {:.3} / p99 {:.3} / max {:.3} ms (mean {:.3}, min {:.3})",
        values.len(),
        sorted_percentile(values, 0.50),
        sorted_percentile(values, 0.95),
        sorted_percentile(values, 0.99),
        max,
        mean,
        min
    )
}

/// One latency family's line: the non-null sample count against the
/// family's total records (a `null` latency is counted as absent,
/// never as zero — the honesty rule).
fn family_line(kind: &str, latencies: &mut [f64], records: usize) {
    if latencies.is_empty() {
        if records == 0 {
            return;
        }
        println!(
            "  {kind}: n=0 non-null of {records} records (every latency null — named, never \
             zero-filled)"
        );
        return;
    }
    let mean = latencies.iter().sum::<f64>() / latencies.len() as f64;
    let min = latencies.iter().cloned().fold(f64::INFINITY, f64::min);
    let max = latencies.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    println!(
        "  {kind}: n={} non-null of {records} — p50 {:.3} / p95 {:.3} / p99 {:.3} / max {:.3} ms \
         (mean {:.3}, min {:.3})",
        latencies.len(),
        sorted_percentile(latencies, 0.50),
        sorted_percentile(latencies, 0.95),
        sorted_percentile(latencies, 0.99),
        max,
        mean,
        min
    );
}

/// One field of a jsonl evidence record, by name (the serializer
/// writes named fields; values are numbers, `null`, or quoted
/// strings without commas — a quoted value is returned unquoted).
fn json_field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("\"{name}\":");
    let start = line.find(&needle)? + needle.len();
    let rest = &line[start..];
    let end = rest
        .find(',')
        .or_else(|| rest.rfind('}'))
        .unwrap_or(rest.len());
    let value = rest[..end].trim();
    let value = value.strip_prefix('"').unwrap_or(value);
    Some(value.strip_suffix('"').unwrap_or(value))
}

/// The S6-C1 open/recovery sample — the first latency family of every
/// package (the headless route's own discipline: the collector starts
/// BEFORE the campaign opens, and the open boundary's duration lands
/// in the persistence stream).
fn note_open_latency(
    collector: &EvidenceCollector,
    open_ms: f64,
    tick: u64,
    founded: bool,
    anchor: Option<&str>,
) {
    collector.produce(engine_slice::soak_evidence::EvidenceRecord::Persistence(
        engine_slice::soak_evidence::PersistenceSample {
            kind: engine_slice::soak_evidence::PersistenceKind::Recovery,
            wall_offset_ms: collector.wall_offset_ms(),
            tick,
            latency_ms: Some(open_ms),
            outcome: if founded {
                "founded+anchor".into()
            } else {
                "recovered".into()
            },
            revision: anchor.map(|revision| revision.to_string()),
        },
    ));
}

/// The per-kind persistence latencies from one evidence package's
/// `persistence.jsonl` (the S6-C1 stream — the designed measurement
/// surface; `null` latencies are counted per family as absent, never
/// as zero).
fn persistence_families(dir: &Path) -> Vec<(&'static str, Vec<f64>, usize)> {
    const KINDS: [&str; 7] = [
        "recovery",
        "capture",
        "admission",
        "busy",
        "completion",
        "confirmation",
        "close",
    ];
    let mut families: Vec<(&'static str, Vec<f64>, usize)> = KINDS
        .iter()
        .map(|kind| (*kind, Vec::new(), 0usize))
        .collect();
    let text = std::fs::read_to_string(dir.join("persistence.jsonl")).unwrap_or_default();
    for line in text.lines() {
        let Some(kind) = json_field(line, "kind") else {
            continue;
        };
        let Some(slot) = families.iter_mut().find(|(name, _, _)| *name == kind) else {
            continue;
        };
        slot.2 += 1;
        if let Some(value) = json_field(line, "latency_ms")
            && value != "null"
            && let Ok(ms) = value.parse::<f64>()
        {
            slot.1.push(ms);
        }
    }
    families
}

/// The per-tick boundary durations from one evidence package's
/// `ticks.jsonl` (the orchestrated boundary — gate + transitions +
/// spine, the established label).
fn tick_boundaries(dir: &Path) -> Vec<f64> {
    let text = std::fs::read_to_string(dir.join("ticks.jsonl")).unwrap_or_default();
    text.lines()
        .filter_map(|line| json_field(line, "tick_ms"))
        .filter_map(|value| value.parse::<f64>().ok())
        .collect()
}

/// The accumulated failure set — every gate failure names itself and
/// exits nonzero at the end (the route's own output states each gate
/// inline; this only carries the verdict).
#[derive(Default)]
struct Gates {
    failures: Vec<String>,
}

impl Gates {
    fn check(&mut self, ok: bool, name: &str) {
        if ok {
            println!("  gate {name}: PASS");
        } else {
            println!("  gate {name}: FAIL");
            self.failures.push(name.to_string());
        }
    }
}

/// One deadline-paced frame window over a live campaign — the pairing
/// being measured. Each frame: wait for the frame deadline (the
/// vsync stand-in), advance the accumulator by the FULL raw elapsed
/// interval (the graphical loop's `FrameTiming` policy), poll the
/// tracked publication (the loop's persistence-poll phase), and
/// optionally publish. The frame's own wall cost (advance + poll) is
/// sampled per frame: the interference measure — a frame whose work
/// exceeds the 16.667 ms budget accrues fixed-step debt.
struct WindowStats {
    frames: u32,
    executed_ticks: u64,
    outstanding_max: u64,
    domain_clamped: u32,
    over_budget: u32,
    frame_work_ms: Vec<f64>,
    interval_ms: Vec<f64>,
}

fn wait_until(deadline: Instant) {
    const SPIN: Duration = Duration::from_micros(500);
    loop {
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        let remaining = deadline - now;
        if remaining > SPIN {
            std::thread::sleep(remaining - SPIN);
        } else {
            std::thread::yield_now();
        }
    }
}

fn run_paired_window(
    demo: &mut PersistDemo,
    frames: u32,
    publish_at: Option<u32>,
    gates: &mut Gates,
) -> WindowStats {
    let interval = Duration::from_secs_f64(1.0 / FRAME_HZ);
    let start = Instant::now();
    let mut next_deadline = start;
    let mut last_frame_start = start;
    let mut stats = WindowStats {
        frames,
        executed_ticks: 0,
        outstanding_max: 0,
        domain_clamped: 0,
        over_budget: 0,
        frame_work_ms: Vec::with_capacity(frames as usize),
        interval_ms: Vec::with_capacity(frames as usize),
    };
    for frame in 0..frames {
        next_deadline += interval;
        wait_until(next_deadline);
        let now = Instant::now();
        let elapsed = now - last_frame_start;
        last_frame_start = now;
        let work_start = Instant::now();
        let step = match demo.advance(elapsed) {
            Ok(step) => step,
            Err(error) => {
                gates.failures.push(format!(
                    "window frame {frame}: the authoritative tick refused: {error:?}"
                ));
                return stats;
            }
        };
        demo.poll();
        if publish_at == Some(frame) {
            demo.publish();
        }
        let work = work_start.elapsed();
        stats.executed_ticks += u64::from(step.executed_ticks);
        stats.outstanding_max = stats.outstanding_max.max(step.outstanding_ticks);
        stats.domain_clamped += u32::from(step.domain_clamped);
        if work > interval {
            stats.over_budget += 1;
        }
        stats.frame_work_ms.push(work.as_secs_f64() * 1000.0);
        stats.interval_ms.push(elapsed.as_secs_f64() * 1000.0);
    }
    stats
}

fn print_window(stats: &WindowStats, demo: &PersistDemo, scenario_tick: Option<u64>) {
    println!(
        "  frame loop: {} frames over {:.1} ms — interval p50 {:.3} / p95 {:.3} / p99 {:.3} / \
         max {:.3} ms · frames over the 16.667 ms budget {}/{} (the debt accrued when the \
         loop misses cadence)",
        stats.frames,
        stats.interval_ms.iter().sum::<f64>(),
        sorted_percentile(&mut stats.interval_ms.clone(), 0.50),
        sorted_percentile(&mut stats.interval_ms.clone(), 0.95),
        sorted_percentile(&mut stats.interval_ms.clone(), 0.99),
        stats
            .interval_ms
            .iter()
            .cloned()
            .fold(f64::NEG_INFINITY, f64::max),
        stats.over_budget,
        stats.frames,
    );
    println!(
        "  {}",
        stats_line(
            "frame work (advance + persistence poll)",
            &mut stats.frame_work_ms.clone()
        )
    );
    println!(
        "  campaign at cutoff: tick {} · outstanding debt {} (peak {}) · executed this window {} \
         · domain-clamped frames {}{} — observations BEFORE the drain (post-drain ticks are \
         catch-up, never in-window evidence)",
        demo.session().clock().as_u64(),
        demo.outstanding_ticks(),
        stats.outstanding_max,
        stats.executed_ticks,
        stats.domain_clamped,
        match scenario_tick {
            Some(tick) => format!(" · scripted ticks {tick}"),
            None => String::new(),
        },
    );
}

/// The pre-close observations every cycle reads BEFORE the
/// finalization consumes the session (the headless route's own rule).
struct PreClose {
    at_tick: u64,
    ticks_due: u64,
    outstanding: u64,
    state_fp: String,
    lane_fp: String,
    lane_state_fp: String,
    boundary_p50: f64,
    boundary_p95: f64,
    boundary_p99: f64,
    boundary_max: f64,
    boundary_samples: usize,
    run_max: f64,
    run_max_tick: u64,
    tick_p50: f64,
    tick_p99: f64,
}

fn pre_close(demo: &PersistDemo) -> PreClose {
    let spine = demo.session().spine();
    let (run_max, run_max_tick) = demo.boundary_max();
    PreClose {
        at_tick: demo.session().clock().as_u64(),
        ticks_due: demo.ticks_due_total(),
        outstanding: demo.outstanding_ticks(),
        state_fp: spine.state_fingerprint_hex(),
        lane_fp: spine.lane_fingerprint_hex(),
        lane_state_fp: spine.lane_state_fingerprint_hex(),
        boundary_p50: demo.boundary_ms_percentile(0.50),
        boundary_p95: demo.boundary_ms_percentile(0.95),
        boundary_p99: demo.boundary_ms_percentile(0.99),
        boundary_max: demo.boundary_ms_percentile(1.00),
        boundary_samples: demo.boundary_sample_count(),
        run_max,
        run_max_tick,
        tick_p50: demo.tick_ms_percentile(0.50),
        tick_p99: demo.tick_ms_percentile(0.99),
    }
}

fn print_pre_close(pre: &PreClose) {
    println!(
        "  closed at tick {} · ticks due {} · outstanding {} · conservation {} · spine \
         fingerprints state {} · engine-lanes {} · state-lanes {}",
        pre.at_tick,
        pre.ticks_due,
        pre.outstanding,
        pre.ticks_due == pre.at_tick + pre.outstanding,
        pre.state_fp,
        pre.lane_fp,
        pre.lane_state_fp,
    );
    println!(
        "  tick boundary (gate + transitions + spine): p50 {:.3} / p99 {:.3} ms · complete \
         boundary (tick + confirmation + action lifecycle): p50 {:.3} / p95 {:.3} / p99 {:.3} / \
         max {:.3} ms ({} samples) · full-run max {:.3} ms at campaign tick {}",
        pre.tick_p50,
        pre.tick_p99,
        pre.boundary_p50,
        pre.boundary_p95,
        pre.boundary_p99,
        pre.boundary_max,
        pre.boundary_samples,
        pre.run_max,
        pre.run_max_tick,
    );
}

fn print_close(label: &str, close: &engine_slice::orchestration::CloseReport) -> usize {
    let confirmed = close
        .completions
        .iter()
        .filter(|record| {
            matches!(
                record.disposition,
                CompletionDisposition::Accepted { .. } | CompletionDisposition::Reconciled { .. }
            )
        })
        .count();
    println!(
        "  close {label}: final {} · tier {:?} · checkpoint {} · required settled {} · failure \
         {:?} · completions confirmed {}/{} (only Accepted/Reconciled count — C3-F3D)",
        close
            .final_revision
            .map(|revision| revision.to_string())
            .unwrap_or_else(|| "none".into()),
        close.final_tier,
        close.lifecycle_checkpoint,
        close.required_settled,
        close.failure,
        confirmed,
        close.completions.len(),
    );
    confirmed
}

fn print_evidence(label: &str, evidence: &Option<engine_slice::soak_evidence::EvidenceOutcome>) {
    if let Some(outcome) = evidence {
        println!(
            "  evidence {label}: {} samples · verdict {}",
            outcome.total_samples(),
            if outcome.is_complete() {
                "COMPLETE"
            } else {
                "INCOMPLETE"
            }
        );
    }
}

/// Collects the measured bytes: the campaign's durable files (the
/// save volume) and the evidence packages' volume (the measurement
/// overhead, stated as such).
fn print_bytes(campaign_dir: &Path, evidence_root: &Path) {
    let mut campaign_total = 0u64;
    let mut campaign_files = Vec::new();
    if let Ok(entries) = std::fs::read_dir(campaign_dir) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata()
                && meta.is_file()
            {
                campaign_total += meta.len();
                campaign_files.push((entry.file_name().to_string_lossy().into_owned(), meta.len()));
            }
        }
    }
    campaign_files.sort();
    for (name, bytes) in &campaign_files {
        println!("  campaign file {name}: {bytes} B");
    }
    println!(
        "  campaign bytes: {} files · {} B total (the durable save volume; per-file digests \
         are retained by the runner)",
        campaign_files.len(),
        campaign_total
    );
    let mut evidence_total = 0u64;
    let mut evidence_files = 0usize;
    fn walk(dir: &Path, total: &mut u64, files: &mut usize) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                if let Ok(meta) = entry.metadata() {
                    if meta.is_dir() {
                        walk(&entry.path(), total, files);
                    } else {
                        *total += meta.len();
                        *files += 1;
                    }
                }
            }
        }
    }
    walk(evidence_root, &mut evidence_total, &mut evidence_files);
    println!(
        "  evidence bytes: {evidence_files} files · {evidence_total} B total (the S6-C1 \
         measurement overhead, stated as measurement — never conflated with the save volume)"
    );
}

fn usage() -> ! {
    eprintln!("usage: perf-w5-paired-60hz <campaign-dir> <evidence-dir>");
    std::process::exit(2);
}

fn main() {
    let mut args = std::env::args_os();
    let program = args.next().unwrap_or_default();
    let (Some(campaign_dir), Some(evidence_root), trailing) =
        (args.next(), args.next(), args.next())
    else {
        let _ = program;
        usage();
    };
    let None = trailing else { usage() };
    let campaign_dir = PathBuf::from(campaign_dir);
    let evidence_root = PathBuf::from(evidence_root);

    println!(
        "=== W5 persistence-roundtrip-60hz — the paired 60 Hz integrated runner (dec2 §8.5 W5) ==="
    );
    println!(
        "workload: the stage6-v1-short scripted scenario (seed {STAGE6_SCENARIO_SEED}) riding the \
         campaign fixed-step clock at {TICK_HZ} ticks/s, paired with a {FRAME_HZ:.0} frames/s \
         deadline-paced headless frame loop (each frame advances the accumulator by the FULL raw \
         elapsed interval — the graphical loop's FrameTiming policy)"
    );
    println!(
        "harness: PersistDemo via its public entry points (open_or_recover / advance / poll / \
         publish / drain_bounded / wait_current / finalize), the S6-C1 evidence collector for \
         the latency families; no engine source changed"
    );
    println!(
        "shape: window 1 {} frames (fresh campaign, the scenario workload) → drain → close → \
         recovery + zero-advance roundtrip (save→load→save→load equivalence) → window 2 {} \
         frames (the recovered campaign under the same pairing, one mid-window publication) → \
         drain → close · drain deadline {DRAIN_DEADLINE_SECS} s",
        WINDOW1_FRAMES, WINDOW2_FRAMES,
    );
    println!(
        "pairing honesty: this pod has no physical GPU — the FRAME side is this harness's own \
         deadline-paced loop (the vsync stand-in), NOT a presentation surface; the owner rig \
         carries the presentation pairing. The campaign side (ticks, persistence boundaries, \
         the fixed-step debt) is the real public machinery"
    );

    let timing = SimConfig {
        tick_rate_hz: TICK_HZ,
        ..SimConfig::default()
    };
    println!(
        "sim config: tick_rate_hz {} · budget {} · near_reserve {} · max_catchup_per_frame {} \
         (the product defaults except the paired tick rate)",
        timing.tick_rate_hz,
        timing.budget,
        timing.near_reserve_description(),
        timing.max_catchup_per_frame,
    );

    let mut gates = Gates::default();

    // The evidence root is this harness's own scratch (the collector
    // creates each package leaf exclusively, but not the parent).
    if let Err(error) = std::fs::create_dir_all(&evidence_root) {
        println!(
            "FATAL: create the evidence root {}: {error}",
            evidence_root.display()
        );
        std::process::exit(1);
    }

    // ---- window 1: found + the paired scenario window ----
    println!("-- window 1 (the paired scenario window) --");
    let ev1 = evidence_root.join("w1-scenario-window");
    let collector = match EvidenceCollector::start(EvidenceConfig::new(&ev1, "stage6-v1-short")) {
        Ok(collector) => collector,
        Err(error) => {
            println!("FATAL: start the window-1 evidence collector: {error:?}");
            std::process::exit(1);
        }
    };
    collector.note_metadata("mode", "paired-headless-60hz");
    collector.note_metadata("platform", std::env::consts::OS);
    collector.note_metadata("tick_rate_hz", &TICK_HZ.to_string());
    collector.note_metadata("frame_hz", &FRAME_HZ.to_string());
    collector.note_metadata("window1_frames", &WINDOW1_FRAMES.to_string());
    collector.note_metadata("window2_frames", &WINDOW2_FRAMES.to_string());
    collector.note_metadata("scenario", SoakScenarioId::Stage6V1Short.as_str());
    collector.note_metadata("scenario_seed", &STAGE6_SCENARIO_SEED.to_string());
    // Binary provenance is deliberately NOT restated here: the
    // runner's environment capture (git-sha.txt, binary.sha256) is
    // the independent record, per the runbooks' separation.
    let open1_start = Instant::now();
    let (mut demo, launch) = match PersistDemo::open_or_recover(&campaign_dir, timing) {
        Ok(opened) => opened,
        Err(error) => {
            println!("FATAL: open the window-1 campaign: {error}");
            let _ = collector.finalize();
            std::process::exit(1);
        }
    };
    let open1_ms = open1_start.elapsed().as_secs_f64() * 1000.0;
    println!(
        "  campaign: {} · db {} · journal {} · founding open {:.3} ms",
        if launch.founded {
            "founded"
        } else {
            "RECOVERED (unexpected for a fresh dir)"
        },
        launch.database.display(),
        launch.journal.display(),
        open1_ms,
    );
    gates.check(launch.founded, "window-1 founded a fresh campaign");
    if let Some(anchor) = launch.anchor_revision {
        println!("  recovery anchor: {anchor}");
    }
    note_open_latency(
        &collector,
        open1_ms,
        demo.start_tick(),
        launch.founded,
        launch
            .anchor_revision
            .map(|revision| revision.to_string())
            .as_deref(),
    );
    demo.attach_evidence(collector);
    demo.emit_founding_transitions();
    let centers = demo.session().director().config().centers;
    demo.attach_scenario(SoakScenario::new(
        SoakScenarioId::Stage6V1Short,
        STAGE6_SCENARIO_SEED,
        centers,
    ));

    let stats1 = run_paired_window(&mut demo, WINDOW1_FRAMES, None, &mut gates);
    let cutoff_scenario_tick = demo.scenario().map(|scenario| scenario.scenario_tick());
    print_window(&stats1, &demo, cutoff_scenario_tick);

    let drain1 = demo.drain_bounded(DRAIN_DEADLINE_SECS);
    println!(
        "  drain: {} ticks in {:.3} ms (deadline {} s) — completed {} · outstanding after {} · \
         conservation {}",
        drain1.executed_ticks,
        drain1.drain_ms,
        drain1.deadline_secs,
        drain1.completed,
        drain1.outstanding_after,
        drain1.time_accounting_holds,
    );
    match soak_drain_gate(&drain1) {
        Some(failure) => {
            println!("  gate drain (window-1): FAIL — {failure}");
            gates.failures.push("drain (window-1)".to_string());
        }
        None => println!("  gate drain (window-1): PASS"),
    }
    demo.wait_current();

    // The scenario's end-of-run report, read before the finalization
    // consumes the session (the workload gates: the versioned
    // expectations, the coverage inside the measured window).
    let scenario_report = demo.scenario().map(|scenario| {
        let terminal = scenario.terminal_accounting(demo.session());
        let publications = PublicationTerminal {
            pending: demo.session().pending_publications(),
            tracked_pending: matches!(
                demo.publication_state(),
                Some(PublicationState::Pending { .. })
            ),
        };
        scenario.run_report(terminal, publications)
    });
    let pre1 = pre_close(&demo);
    print_pre_close(&pre1);
    if let Some(report) = &scenario_report {
        println!(
            "  scenario: {} · seed {} · scripted ticks {}/{} · registered {} · rejected {} · \
             publications {} (expected {})",
            report.scenario,
            report.seed,
            report.scenario_tick,
            report.horizon,
            report.registered,
            report.rejected,
            report.publications,
            report.expected_publications,
        );
        match coverage_gate_failure(
            &report.coverage,
            cutoff_scenario_tick.unwrap_or(0),
            report.workload_complete_tick,
        ) {
            Some(failure) => {
                println!("  gate scenario-coverage (window-1): FAIL — {failure}");
                gates
                    .failures
                    .push("scenario coverage (window-1)".to_string());
            }
            None => println!("  gate scenario-coverage (window-1): PASS"),
        }
        gates.check(report.verdict_ok(), "scenario verdict (window-1)");
        for failure in report.verdict_failures() {
            println!("    scenario gate: FAIL — {failure}");
        }
    }

    let fin1 = demo.finalize(None);
    let close1_confirmed = print_close("1", &fin1.close);
    print_evidence("w1", &fin1.evidence);
    if let Some(outcome) = &fin1.evidence
        && let Some(summary) = Some(outcome.summary())
    {
        for line in summary.lines() {
            println!("    {line}");
        }
    }
    match fin1.combined() {
        Ok(()) => println!("  gate close+evidence (window-1): PASS"),
        Err(failure) => {
            println!("  gate close+evidence (window-1): FAIL — {failure}");
            gates.failures.push("close+evidence (window-1)".to_string());
        }
    }
    if let Some(report) = &scenario_report {
        gates.check(
            close1_confirmed >= report.expected_publications,
            "confirmed publications meet the scenario expectation (window-1)",
        );
    }

    // ---- the recovery + zero-advance roundtrip ----
    println!("-- recovery + the zero-advance roundtrip --");
    let ev2 = evidence_root.join("w2-roundtrip");
    let collector2 = match EvidenceCollector::start(EvidenceConfig::new(&ev2, "stage6-v1-short")) {
        Ok(collector) => collector,
        Err(error) => {
            println!("FATAL: start the roundtrip evidence collector: {error:?}");
            std::process::exit(1);
        }
    };
    collector2.note_metadata("mode", "paired-headless-60hz-recovery");
    let open2_start = Instant::now();
    let (mut demo2, launch2) = match PersistDemo::open_or_recover(&campaign_dir, timing) {
        Ok(opened) => opened,
        Err(error) => {
            println!("FATAL: reopen the campaign for recovery: {error}");
            let _ = collector2.finalize();
            std::process::exit(1);
        }
    };
    let open2_ms = open2_start.elapsed().as_secs_f64() * 1000.0;
    let recovered_at = launch2
        .recovered_at_tick
        .map(|tick| tick.as_u64())
        .unwrap_or(u64::MAX);
    println!(
        "  recovery: open {:.3} ms · recovered at tick {} · restored fingerprint {} · restored \
         cfg {}",
        open2_ms,
        recovered_at,
        launch2.recovered_fingerprint.as_deref().unwrap_or("?"),
        launch2
            .recovered_config_fingerprint
            .as_deref()
            .unwrap_or("?"),
    );
    gates.check(!launch2.founded, "the reopen recovers (never refounds)");
    gates.check(
        launch2.recovered_at_tick.map(|tick| tick.as_u64()) == Some(pre1.at_tick),
        "recovered clock == closed clock (frontier equivalence)",
    );
    note_open_latency(
        &collector2,
        open2_ms,
        demo2.start_tick(),
        launch2.founded,
        launch2
            .anchor_revision
            .map(|revision| revision.to_string())
            .as_deref(),
    );
    demo2.attach_evidence(collector2);
    demo2.emit_founding_transitions();
    // The zero-advance close: the unchanged recovered state re-saved.
    let fin2 = demo2.finalize(None);
    let _ = print_close("2 (zero-advance re-save)", &fin2.close);
    print_evidence("w2", &fin2.evidence);
    match fin2.combined() {
        Ok(()) => println!("  gate close+evidence (roundtrip re-save): PASS"),
        Err(failure) => {
            println!("  gate close+evidence (roundtrip re-save): FAIL — {failure}");
            gates
                .failures
                .push("close+evidence (roundtrip re-save)".to_string());
        }
    }
    // The window-2 collector starts BEFORE this reopen so the
    // recovery boundary — the family this window exists to measure —
    // lands in its own evidence package.
    let ev3 = evidence_root.join("w3-recovery-window");
    let collector3 = match EvidenceCollector::start(EvidenceConfig::new(&ev3, "stage6-v1-short")) {
        Ok(collector) => collector,
        Err(error) => {
            println!("FATAL: start the window-2 evidence collector: {error:?}");
            std::process::exit(1);
        }
    };
    collector3.note_metadata("mode", "paired-headless-60hz-recovered");
    let open3_start = Instant::now();
    let (mut demo3, launch3) = match PersistDemo::open_or_recover(&campaign_dir, timing) {
        Ok(opened) => opened,
        Err(error) => {
            println!("FATAL: reopen the campaign after the re-save: {error}");
            let _ = collector3.finalize();
            std::process::exit(1);
        }
    };
    let open3_ms = open3_start.elapsed().as_secs_f64() * 1000.0;
    println!(
        "  roundtrip: reopen {:.3} ms · restored fingerprint {} · restored cfg {} · recovered \
         at tick {}",
        open3_ms,
        launch3.recovered_fingerprint.as_deref().unwrap_or("?"),
        launch3
            .recovered_config_fingerprint
            .as_deref()
            .unwrap_or("?"),
        launch3
            .recovered_at_tick
            .map(|tick| tick.as_u64())
            .unwrap_or(u64::MAX),
    );
    gates.check(
        launch3.recovered_fingerprint.is_some()
            && launch3.recovered_fingerprint == launch2.recovered_fingerprint,
        "save→load→save→load preserves the stage-4 state fingerprint (roundtrip equivalence)",
    );
    gates.check(
        launch3.recovered_config_fingerprint.is_some()
            && launch3.recovered_config_fingerprint == launch2.recovered_config_fingerprint,
        "the roundtrip preserves the behavioral-configuration fingerprint (SIM-05)",
    );
    gates.check(
        launch3.recovered_at_tick == launch2.recovered_at_tick,
        "the roundtrip leaves the clock unchanged",
    );

    // ---- window 2: the recovered campaign under the pairing ----
    println!("-- window 2 (the recovered campaign under the pairing) --");
    note_open_latency(
        &collector3,
        open3_ms,
        demo3.start_tick(),
        launch3.founded,
        launch3
            .anchor_revision
            .map(|revision| revision.to_string())
            .as_deref(),
    );
    demo3.attach_evidence(collector3);
    demo3.emit_founding_transitions();
    let stats2 = run_paired_window(
        &mut demo3,
        WINDOW2_FRAMES,
        Some(WINDOW2_PUBLISH_AT),
        &mut gates,
    );
    print_window(&stats2, &demo3, None);
    let drain2 = demo3.drain_bounded(DRAIN_DEADLINE_SECS);
    println!(
        "  drain: {} ticks in {:.3} ms (deadline {} s) — completed {} · outstanding after {} · \
         conservation {}",
        drain2.executed_ticks,
        drain2.drain_ms,
        drain2.deadline_secs,
        drain2.completed,
        drain2.outstanding_after,
        drain2.time_accounting_holds,
    );
    match soak_drain_gate(&drain2) {
        Some(failure) => {
            println!("  gate drain (window-2): FAIL — {failure}");
            gates.failures.push("drain (window-2)".to_string());
        }
        None => println!("  gate drain (window-2): PASS"),
    }
    demo3.wait_current();
    let pre3 = pre_close(&demo3);
    print_pre_close(&pre3);
    let fin3 = demo3.finalize(None);
    let close3_confirmed = print_close("3", &fin3.close);
    print_evidence("w3", &fin3.evidence);
    match fin3.combined() {
        Ok(()) => println!("  gate close+evidence (window-2): PASS"),
        Err(failure) => {
            println!("  gate close+evidence (window-2): FAIL — {failure}");
            gates.failures.push("close+evidence (window-2)".to_string());
        }
    }
    gates.check(
        close3_confirmed >= 1,
        "the recovered campaign's publication confirmed",
    );

    // ---- the persistence latency families (the S6-C1 evidence) ----
    println!("-- persistence latency families (the S6-C1 evidence packages) --");
    for (label, dir) in [("window-1", &ev1), ("roundtrip", &ev2), ("window-2", &ev3)] {
        println!("  [{label}] {}", dir.display());
        let families = persistence_families(dir);
        let mut absent: Vec<&str> = Vec::new();
        for (kind, mut latencies, records) in families {
            if latencies.is_empty() && records == 0 {
                absent.push(kind);
                continue;
            }
            family_line(kind, &mut latencies, records);
        }
        if !absent.is_empty() {
            println!(
                "  (families with no records in {label}: {} — named, never zero-filled)",
                absent.join(", ")
            );
        }
        let mut ticks = tick_boundaries(dir);
        if !ticks.is_empty() {
            println!(
                "  {}",
                stats_line("tick boundary (evidence stream)", &mut ticks)
            );
        }
    }

    // ---- the measured volumes ----
    println!("-- campaign + evidence bytes --");
    print_bytes(&campaign_dir, &evidence_root);
    println!(
        "  recovery read volume: the durable state the reopens consumed — database + journal \
         bytes above (the instrumented copy/read/write microbenchmarks are the w5-persistence \
         route's own measurements, never restated here)"
    );

    if gates.failures.is_empty() {
        println!(
            "=== W5 paired-60hz COMPLETE: window 1 ({} frames, scenario) + the zero-advance \
             roundtrip + window 2 ({} frames, recovered) — every gate PASS ===",
            WINDOW1_FRAMES, WINDOW2_FRAMES,
        );
    } else {
        println!(
            "=== W5 paired-60hz FAILED: {} gate failure(s): {} ===",
            gates.failures.len(),
            gates.failures.join("; ")
        );
        std::process::exit(1);
    }
}
