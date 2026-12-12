//! Graphical run diagnostics and the post-close integrated soak verdict.

use super::super::{
    DemoOptions, Finalization, PersistDemo, SoakMeasurement, SoakSummaryContext,
    publish_soak_summary, soak_drain_gate, soak_evidence_verification_failure, soak_summary_json,
    soak_validation_gate,
};
use super::frames::FrameRun;
use crate::presentation_options::ValidationPreference;
use crate::region::stage4_state_fingerprint_hex;
use crate::region_render::levels_compact;
use crate::sim::SimConfig;
use crate::soak_evidence::verify_package;
use crate::soak_scenario::{ScenarioRunReport, coverage_gate_failure};
use engine_renderer::RenderStats;

pub(super) fn print_run(demo: &PersistDemo, stats: &RenderStats, run: &FrameRun) {
    let FrameRun {
        cpu_work,
        frame_intervals,
        frame_timing,
        presented,
        elapsed,
        loop_failure,
        ..
    } = run;
    if let Some(failure) = loop_failure {
        println!("--- APPLICATION FAILURE (the run exits through the finalization) ---");
        println!("  {failure}");
    }
    println!("--- run summary ---");
    println!(
        "presented {} frames over {:.1}s ({:.1} fps avg)",
        presented,
        elapsed.as_secs_f64(),
        *presented as f64 / elapsed.as_secs_f64().max(0.001)
    );
    println!(
        "cpu work (poll→present, includes Vulkan waits): p50 {:.2} ms · p95 {:.2} ms · p99 {:.2} ms · max {:.2} ms ({} samples)",
        cpu_work.percentile_ms(0.50),
        cpu_work.percentile_ms(0.95),
        cpu_work.percentile_ms(0.99),
        cpu_work.max_ms(),
        cpu_work.sample_count()
    );
    println!(
        "paced frame interval (incl. pacing sleep): p50 {:.2} ms · p95 {:.2} ms · p99 {:.2} ms · max {:.2} ms ({} samples)",
        frame_intervals.percentile_ms(0.50),
        frame_intervals.percentile_ms(0.95),
        frame_intervals.percentile_ms(0.99),
        frame_intervals.max_ms(),
        frame_intervals.sample_count()
    );
    println!(
        "gpu render (timestamps, {} samples): p50 {:.2} ms · p95 {:.2} ms · p99 {:.2} ms · max {:.2} ms",
        stats.gpu_sample_count(),
        stats.gpu_ms_p50(),
        stats.gpu_ms_p95(),
        stats.gpu_ms_p99(),
        stats.gpu_ms_max()
    );
    println!(
        "present mode {} · swapchain recreations {} · validation err/warn {}/{}",
        stats.present_mode,
        stats.swapchain_recreations,
        stats.validation_errors,
        stats.validation_warnings
    );
    if demo.region_boundaries.sample_count() > 0 {
        println!(
            "region transition boundary (includes confirmation): p95 {:.3} ms · p99 {:.3} ms · max {:.3} ms ({} ticks)",
            demo.region_boundaries.percentile_ms(0.95),
            demo.region_boundaries.percentile_ms(0.99),
            demo.region_boundaries.max_ms(),
            demo.region_boundaries.sample_count()
        );
    }

    // F-03 Step 1: dynamic-geometry truncation belongs in the run
    // summary — zero on every ordinary run; nonzero is reported with
    // the supplied/capacity context, never fatal.
    let truncation = crate::render_demo::TruncationReport::from_stats(stats);
    for line in crate::render_demo::truncation_report_lines(&truncation) {
        println!("{line}");
    }
    println!("--- simulation summary (the one authoritative session) ---");
    {
        let session = demo.session();
        let spine = session.spine();
        let sim_stats = spine.stats();
        let totals = spine.lane_totals();
        println!(
            "config: {} Hz tick rate · budget {} · near reserve {} · catch-up {}/frame",
            demo.config().tick_rate_hz,
            spine.budget(),
            demo.config().near_reserve_description(),
            demo.config().max_catchup_per_frame
        );
        // The ABSOLUTE time accounting (HOLD-2): the recovered starting
        // clock included, so the conservation equation is correct for
        // founded and recovered campaigns alike.
        println!(
            "sim time: advanced {:.1} ms this session · campaign ticks due {} = start {} + session {} (absolute, never discarded)",
            frame_timing.total_sim_advanced().as_secs_f64() * 1000.0,
            demo.ticks_due_total(),
            demo.start_tick(),
            demo.session_ticks_due()
        );
        println!(
            "conservation: due {} == campaign tick {} + outstanding {}",
            demo.ticks_due_total(),
            spine.clock(),
            demo.outstanding_ticks()
        );
        println!(
            "campaign tick {} · executed {} · late arrivals {} · late executions {}",
            spine.clock(),
            sim_stats.executed,
            sim_stats.late_arrivals,
            sim_stats.late_executions
        );
        println!(
            "backlog pending {} (near {} / far {}) · blocked {} · budget-exhausted ticks {}",
            spine.pending_count(),
            spine.near_pending_count(),
            spine.far_pending_count(),
            spine.blocked_count(),
            sim_stats.budget_exhausted_ticks
        );
        println!(
            "lanes near {} (backlogged ticks {}) · far {} (backlogged ticks {})",
            totals.near_executed,
            totals.near_backlogged_ticks,
            totals.far_executed,
            totals.far_backlogged_ticks
        );
        println!(
            "orchestrated tick time (gate + transitions + spine): p50 {:.3} ms · p95 {:.3} ms (per-tick, {} samples)",
            demo.tick_ms_percentile(0.50),
            demo.tick_ms_percentile(0.95),
            demo.tick_sample_count()
        );
        println!(
            "complete boundary time (tick + confirmation + action lifecycle): p50 {:.3} ms · p95 {:.3} ms · max {:.3} ms (per-tick, {} samples)",
            demo.boundary_ms_percentile(0.50),
            demo.boundary_ms_percentile(0.95),
            demo.boundary_ms_percentile(1.00),
            demo.boundary_sample_count()
        );
        let (run_max, run_max_tick) = demo.boundary_max();
        println!(
            "full-run boundary max {:.3} ms at campaign tick {} (survives the rolling window)",
            run_max, run_max_tick
        );
        println!(
            "watermark max_executed_due {} · processed_through {}",
            spine
                .max_executed_due()
                .map(|tick| tick.as_u64().to_string())
                .unwrap_or_else(|| "none".into()),
            spine
                .processed_through()
                .map(|tick| tick.as_u64().to_string())
                .unwrap_or_else(|| "none".into())
        );
        println!(
            "npc activity steps {} · fingerprints engine-lanes {} · state-lanes {}",
            spine.world().total_steps(),
            spine.lane_fingerprint_hex(),
            spine.lane_state_fingerprint_hex()
        );
    }
    println!("--- regions ---");
    {
        let session = demo.session();
        let director = session.director();
        let diagnostics = director.diagnostics();
        println!("  levels: {}", levels_compact(&director.levels()));
        println!(
            "  transitions: activations {} · deactivations {} · invalid {}",
            diagnostics.activations, diagnostics.deactivations, diagnostics.invalid_transitions
        );
        println!(
            "  reconstruction: activities {} · replay {} / synthesis {} · captured {} · reapplied {}",
            diagnostics.reconstructed_activities,
            diagnostics.replay_activations,
            diagnostics.synthesis_activations,
            diagnostics.captured_deltas,
            diagnostics.reapplied_deltas
        );
        println!(
            "  activation latency (observational): p50 {:.2} ms · p95 {:.2} ms · worst {:.2} ms",
            director.activation_latency_percentile(0.50),
            director.activation_latency_percentile(0.95),
            director.activation_latency_percentile(1.0)
        );
        println!(
            "  deactivation-install latency (the crossing's director install phase — the FULL \
             crossings carry their own per-transition durations in the evidence regions stream): \
             p50 {:.2} ms · p95 {:.2} ms · worst {:.2} ms",
            director.deactivation_latency_percentile(0.50),
            director.deactivation_latency_percentile(0.95),
            director.deactivation_latency_percentile(1.0)
        );
        println!(
            "  fingerprints: stage4 {} · held {}",
            stage4_state_fingerprint_hex(session.spine(), director),
            session.spine().held_fingerprint_hex()
        );
    }
    println!("--- campaign ---");
    if let Some(record) = demo.action() {
        println!("  action: {}", record.describe());
    } else {
        println!("  action: none this run (Space triggers it)");
    }
    if let Some(state) = demo.publication_state() {
        println!("  last publication: {}", state.label());
    }
    let status = demo.status();
    println!(
        "  captures: pending {} · applied {} · last commit {}",
        status.captures_pending,
        status.captures_applied,
        status.last_commit.as_deref().unwrap_or("none yet")
    );
    println!(
        "  confirmed revision: {}",
        status
            .confirmed_revision
            .map(|revision| revision.to_string())
            .unwrap_or_else(|| "none yet".into())
    );
}
pub(super) fn print_close(finalization: &Finalization) {
    let report = &finalization.close;
    println!(
        "  final revision: {}",
        report
            .final_revision
            .map(|revision| revision.to_string())
            .unwrap_or_else(|| "none (no snapshot verified)".into())
    );
    println!("  final tier: {:?}", report.final_tier);
    println!(
        "  lifecycle checkpoint: {} · required settled: {}",
        report.lifecycle_checkpoint, report.required_settled
    );
    println!("  completions: {}", report.completions.len());
    match &report.worker {
        Ok(()) => println!("  worker join: clean"),
        Err(error) => println!("  worker join: {error}"),
    }
    match &report.failure {
        None => println!(
            "  close: COMPLETE — verified final snapshot + lifecycle checkpoint + settled confirmations + clean join"
        ),
        Some(failure) => println!(
            "  close: FAILED — {failure:?} (the campaign remains recoverable from its durable state)"
        ),
    }
    if let Some(outcome) = &finalization.evidence {
        println!("--- evidence ---");
        println!("{}", outcome.summary());
    }
    if report.failure.is_none() && finalization.application_failure.is_none() {
        println!(
            "relaunch with the same --demo-persist directory to recover this campaign \
             (no input replay, no duplicated consequences)"
        );
    }
}
fn print_measurement(measurement: &SoakMeasurement, scenario_report: Option<&ScenarioRunReport>) {
    println!("--- S6-C3 integrated soak report ---");
    let cutoff = measurement.cutoff.as_ref();
    println!(
        "  measured window: requested {}s · actual {:.1}s · cutoff reached {}",
        measurement.wall_seconds,
        cutoff.map_or(0.0, |state| state.wall_duration_ms / 1000.0),
        measurement.cutoff_reached
    );
    if let Some(cutoff) = cutoff {
        // C3-F5A: the IN-WINDOW scripted count (the scenario's own
        // counter captured at the cutoff) — the terminal count,
        // including the drain's post-cutoff ticks, is reported
        // separately and never conflated with this one. The
        // missing-to-horizon count is the actual logical-tick
        // progress statement (§4 of the hardware-readiness
        // corrective).
        let horizon = scenario_report.map_or(0, |report| report.horizon);
        println!(
            "  cutoff state: campaign tick {} · fixed-step debt {} · scripted ticks \
                 {} in window · missing to horizon {} (horizon {})",
            cutoff.campaign_tick,
            cutoff.outstanding_debt,
            cutoff.scenario_tick_at_cutoff,
            horizon.saturating_sub(cutoff.scenario_tick_at_cutoff),
            horizon
        );
        if let Some(coverage) = &cutoff.coverage {
            let entered = coverage.phases.iter().filter(|phase| phase.entered).count();
            println!(
                "  coverage (in window): {}/{} phases · horizon reached {} (the \
                     horizon's final tick is structurally post-cutoff — the gate requires \
                     the workload-completeness boundary, never the horizon tick)",
                entered,
                coverage.phases.len(),
                coverage.horizon_reached
            );
            println!(
                "  coverage threshold: the workload-completeness boundary ({} ticks) \
                     is a workload-CORRECTNESS threshold — it is NOT evidence of \
                     sustained 10 Hz performance throughout the measured window; the \
                     performance tolerance is S6-C4's separate owner decision",
                scenario_report.map_or(0, |report| report.workload_complete_tick)
            );
            for phase in &coverage.phases {
                if !phase.entered {
                    println!(
                        "    phase NOT covered in window: {} (ticks {}–{})",
                        phase.name, phase.start, phase.end
                    );
                }
            }
        }
    }
    if let Some(drain) = &measurement.drain {
        println!(
            "  drain: {} → {} outstanding · {} post-cutoff ticks · {:.1} ms (deadline \
                 {}s) · completed {} · time accounting {}",
            drain.outstanding_before,
            drain.outstanding_after,
            drain.executed_ticks,
            drain.drain_ms,
            drain.deadline_secs,
            drain.completed,
            drain.time_accounting_holds
        );
        println!(
            "  drain attribution: the post-cutoff ticks consume the deterministic \
                 scripted inputs for already-accrued logical time — honestly attributed \
                 to the drain, never counted as in-window coverage"
        );
    }
    if let Some(scenario) = scenario_report {
        println!(
            "  scenario: {} · seed {} · registered {} · rejected {} · verdict {}",
            scenario.scenario,
            scenario.seed,
            scenario.registered,
            scenario.rejected,
            if scenario.verdict_ok() {
                "PASS"
            } else {
                "FAIL"
            }
        );
        for failure in scenario.verdict_failures() {
            println!("    scenario gate: FAIL — {failure}");
        }
        for cohort in &scenario.terminal.cohorts {
            println!(
                "  cohort {}: expected {} · executed {} · queued {} · blocked {} · held {} · missing {} · duplicates {} ({})",
                cohort.cohort,
                cohort.expected,
                cohort.executed,
                cohort.queued,
                cohort.blocked,
                cohort.held,
                cohort.missing,
                cohort.duplicate_executions,
                cohort.identity_note()
            );
        }
        println!(
            "  terminal scripted ticks: {}/{} (the drain's post-cutoff ticks are \
                 included in the terminal count)",
            scenario.scenario_tick, scenario.horizon
        );
    }
}
// S6-C3: the integrated soak's report and workload gate — the
// preserved measurements printed in full, the summary written
// beside the campaign (never inside the evidence package), and
// the gate composed into the run's outcome (a failed gate is a
// visible failure, never a passing report).

pub(super) fn check_soak(
    options: &DemoOptions,
    stats: &RenderStats,
    timing_config: SimConfig,
    measurement: &SoakMeasurement,
    scenario_report: Option<&ScenarioRunReport>,
    finalization: &Finalization,
) -> Option<String> {
    print_measurement(measurement, scenario_report);
    let mut soak_gate_failure: Option<String> = None;
    // C3-F2D: ALL pre-publication checks are collected BEFORE the
    // summary is written, so stdout, the summary, and the exit
    // status never contradict: the window, the drain WITH its
    // absolute time conservation, the in-window workload coverage
    // (C3-F4: the workload-completeness boundary — the horizon's
    // final tick is structurally post-cutoff), the scenario's
    // hard gates, the validation layer, and the independent
    // evidence verification. The close outcome and the in-run
    // evidence verdict compose through `finalization.combined()`
    // (recorded in the summary as facts, and in the exit through
    // the same accepted mechanism).
    if !measurement.cutoff_reached {
        soak_gate_failure = Some(
            "the measured window ended before the wall boundary (interrupted — an \
                 incomplete Stage 6 measurement)"
                .into(),
        );
    } else if let Some(failure) =
        soak_drain_gate(measurement.drain.as_ref().expect("the drain ran"))
    {
        soak_gate_failure = Some(failure);
    } else if let Some(coverage) = measurement
        .cutoff
        .as_ref()
        .and_then(|state| state.coverage.as_ref())
    {
        let workload_complete = scenario_report.map_or(0, |report| report.workload_complete_tick);
        if let Some(failure) = coverage_gate_failure(
            coverage,
            measurement
                .cutoff
                .as_ref()
                .expect("recorded with the coverage")
                .scenario_tick_at_cutoff,
            workload_complete,
        ) {
            soak_gate_failure = Some(failure);
        } else if !scenario_report.is_some_and(|report| report.verdict_ok()) {
            soak_gate_failure =
                Some("the scenario's hard gates failed (see the scenario gate lines)".into());
        }
    } else {
        soak_gate_failure = Some("the integrated soak ran without its scenario coverage".into());
    }
    // The hardware-readiness corrective's validation gates: the
    // formal validation-enabled soak must have REQUESTED the
    // layer AND achieved it (the renderer's transparent fallback
    // is unchanged for every other mode — here, requested-but-
    // unavailable fails the configuration gate); an active layer
    // with errors fails the run; the counts are recorded either
    // way.
    let validation_requested = options.validation == ValidationPreference::On;
    println!(
        "  validation: requested {} · active {} · err/warn {}/{}",
        validation_requested,
        stats.validation_active,
        stats.validation_errors,
        stats.validation_warnings
    );
    if let Some(failure) = soak_validation_gate(validation_requested, stats.validation_active) {
        if soak_gate_failure.is_none() {
            soak_gate_failure = Some(failure.clone());
        }
        println!("  workload gate: FAIL — {failure}");
    }
    if soak_gate_failure.is_none() && stats.validation_active && stats.validation_errors > 0 {
        soak_gate_failure = Some(format!(
            "the validation layer reported {} error(s) while active",
            stats.validation_errors
        ));
    }
    // §6 step 11 + C3-F2A: the INDEPENDENT package verification,
    // from disk, after the writer finalized — fail-closed on an
    // incomplete verification AND on a typed verifier error (the
    // actual failure is preserved in the diagnostics, never
    // swallowed into a None).
    let evidence_verification = options
        .evidence
        .as_ref()
        .map(|config| verify_package(&config.dir));
    let evidence_verified =
        matches!(&evidence_verification, Some(Ok(package)) if package.verified_complete());
    match &evidence_verification {
        Some(Ok(package)) if package.verified_complete() => {
            println!("  evidence package: verified complete (independently, from disk)");
        }
        Some(Ok(package)) => {
            println!(
                "  evidence package: NOT verified complete — {} problem(s)",
                package.problems.len()
            );
            for problem in package.problems.iter().take(5) {
                println!("    {problem}");
            }
        }
        Some(Err(error)) => {
            println!("  evidence package: the independent verification FAILED — {error:?}");
        }
        None => {}
    }
    if let Some(failure) = evidence_verification
        .as_ref()
        .and_then(soak_evidence_verification_failure)
        && soak_gate_failure.is_none()
    {
        soak_gate_failure = Some(failure);
    }
    // C3-F2C: the summary's safe publication — the atomic
    // tmp-then-rename protocol never truncates an existing
    // accepted summary; a failed publication is a terminal
    // diagnostic plus a failed run (the failed summary cannot
    // record its own failure), so it composes into the gate AFTER
    // the summary content is final. The summary's provenance
    // names the ACTUAL configured evidence directory and the
    // verified package's schema.
    let summary_context = SoakSummaryContext {
        evidence_dir: options.evidence.as_ref().map(|config| config.dir.clone()),
        evidence_schema: match &evidence_verification {
            Some(Ok(package)) => Some(package.schema_version.clone()),
            _ => None,
        },
        evidence_verified,
        validation_requested,
        validation_active: stats.validation_active,
        validation_errors: stats.validation_errors,
        validation_warnings: stats.validation_warnings,
    };
    let summary = soak_summary_json(
        measurement,
        scenario_report,
        finalization.close.failure.as_ref(),
        finalization
            .evidence
            .as_ref()
            .map(|outcome| outcome.is_complete()),
        &summary_context,
        soak_gate_failure.as_deref(),
        &timing_config,
        env!("S7_GIT_COMMIT"),
        env!("S7_GIT_DIRTY"),
        env!("S7_GIT_PROVENANCE"),
    );
    match publish_soak_summary(&options.campaign_dir, &summary) {
        Ok(path) => println!("  summary: {}", path.display()),
        Err(error) => {
            println!(
                "  summary: PUBLICATION FAILED — {error} (the prior accepted summary, \
                     if any, is untouched; this diagnostic is terminal because the failed \
                     summary cannot record its own failure)"
            );
            if soak_gate_failure.is_none() {
                soak_gate_failure = Some(format!("the soak summary publication failed: {error}"));
            }
        }
    }
    println!(
        "  workload gate: {}",
        if let Some(failure) = &soak_gate_failure {
            format!("FAIL — {failure}")
        } else {
            "PASS".to_string()
        }
    );

    soak_gate_failure
}
