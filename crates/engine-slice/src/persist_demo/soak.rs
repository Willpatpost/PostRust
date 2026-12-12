//! Wall-clock measurements, workload gates, and durable summary publication.

use super::{PersistDemo, PublicationState};
use crate::orchestration::{CloseReport, CompletionDisposition};
use crate::sim::SimConfig;
use crate::soak_evidence::{EvidenceError, PackageVerification};
use crate::soak_scenario::{CoverageReport, PublicationTerminal, ScenarioRunReport};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The S6-C3 measured wall-clock window's state (the §6 termination
/// protocol's observational bookkeeping — never logical state).
#[derive(Debug)]
pub struct SoakMeasurement {
    pub wall_seconds: u64,
    pub start: Instant,
    /// Whether the loop ended AT the wall boundary (false = the run
    /// was interrupted by quit/frames/failure before the cutoff — an
    /// incomplete measurement, honestly reported).
    pub cutoff_reached: bool,
    pub cutoff: Option<SoakCutoff>,
    pub drain: Option<SoakDrain>,
}

/// The cutoff observations — recorded BEFORE the post-soak drain
/// advances anything (the in-window truth; phases reached during the
/// drain are post-soak catch-up, never in-window evidence).
#[derive(Debug, Clone)]
pub struct SoakCutoff {
    pub wall_duration_ms: f64,
    pub campaign_tick: u64,
    pub outstanding_debt: u32,
    /// The scripted ticks consumed INSIDE the measured window (the
    /// scenario's own counter at the cutoff — never the post-drain
    /// terminal count).
    pub scenario_tick_at_cutoff: u64,
    pub coverage: Option<CoverageReport>,
}

/// The publication workload's terminal observations (C3-F3D), read
/// from the accepted session interfaces: the in-flight pending count
/// and whether the tracked publication is still unresolved.
pub(super) fn publication_terminal(demo: &PersistDemo) -> PublicationTerminal {
    PublicationTerminal {
        pending: demo.session().pending_publications(),
        tracked_pending: matches!(
            demo.publication_state(),
            Some(PublicationState::Pending { .. })
        ),
    }
}

/// The CONFIRMED durable completions in the close's harvest (C3-F3D):
/// only `Accepted` and `Reconciled` dispositions — an attempted,
/// unpolled, unknown, failed, or canceled submission is never a
/// completed durable publication.
pub(super) fn confirmed_publications(close: &CloseReport) -> usize {
    close
        .completions
        .iter()
        .filter(|record| {
            matches!(
                record.disposition,
                CompletionDisposition::Accepted { .. } | CompletionDisposition::Reconciled { .. }
            )
        })
        .count()
}

/// The bounded post-soak drain's outcome (§6's stabilization phase).
#[derive(Debug, Clone)]
pub struct SoakDrain {
    pub deadline_secs: u64,
    pub drain_ms: f64,
    /// SIM-01: the retained-obligation counts are u64 — exact across
    /// the whole tick-rate range (the invariant gate below depends
    /// on them).
    pub outstanding_before: u64,
    pub outstanding_after: u64,
    /// The logical ticks executed during the drain — they consume the
    /// deterministic scripted inputs for ALREADY-ACCRUED logical time
    /// (post-cutoff catch-up, honestly attributable to the drain and
    /// never to the measured window).
    pub executed_ticks: u64,
    pub completed: bool,
    pub time_accounting_holds: bool,
    /// The drain's authoritative tick refusal, when one occurred
    /// (an application failure — the caller routes it through the
    /// finalization like every other tick refusal).
    pub refused: Option<String>,
}

/// C3-F2B: the drain's workload gate — a completed drain MUST also
/// hold the absolute time accounting (`ticks due == campaign clock +
/// outstanding`); a completed drain with false conservation fails the
/// gate, and an incomplete drain fails it with the honest reason.
/// Fixed-step debt stays a separate quantity from event-spine
/// obligations.
pub fn soak_drain_gate(drain: &SoakDrain) -> Option<String> {
    if let Some(refusal) = &drain.refused {
        return Some(refusal.clone());
    }
    if !drain.completed {
        return Some(format!(
            "the fixed-step debt did not drain within the stabilization deadline \
             ({}s): {} ticks remain outstanding",
            drain.deadline_secs, drain.outstanding_after
        ));
    }
    if !drain.time_accounting_holds {
        return Some(
            "the drain completed but the absolute time accounting does not hold \
             (ticks due != campaign clock + outstanding)"
                .into(),
        );
    }
    None
}

/// C3-F2A: the independent evidence verification's fail-closed gate —
/// `Ok(verified complete)` is the ONLY passing outcome; an incomplete
/// verification OR a typed verifier error fails the run with the
/// actual failure preserved (never swallowed into a `None`).
pub fn soak_evidence_verification_failure(
    verification: &Result<PackageVerification, EvidenceError>,
) -> Option<String> {
    match verification {
        Ok(package) if package.verified_complete() => None,
        Ok(package) => Some(format!(
            "the evidence package did not verify complete ({} problem(s): {})",
            package.problems.len(),
            package.problems.first().cloned().unwrap_or_default()
        )),
        Err(error) => Some(format!(
            "the independent evidence verification failed: {error:?}"
        )),
    }
}

/// The formal validation-enabled soak's configuration gate (the
/// hardware-readiness corrective's narrow rule): a soak that
/// REQUESTED the validation layer (`--validation on`) must also
/// ACHIEVE it — the renderer's transparent-fallback behavior is
/// unchanged for every other mode, but here a requested-but-
/// unavailable layer fails the soak's configuration gate (the
/// validation error/warning counts are recorded either way).
pub fn soak_validation_gate(requested: bool, active: bool) -> Option<String> {
    if requested && !active {
        return Some(
            "the validation layer was REQUESTED (--validation on) but is not ACTIVE \
             on this environment — the formal validation-enabled soak fails its \
             configuration gate"
                .into(),
        );
    }
    None
}

/// The soak summary's provenance and validation inputs (the
/// hardware-readiness corrective): the ACTUAL configured evidence
/// directory (never an inferred path), the independently verified
/// package's schema version, the verified-complete status, and the
/// validation layer's requested/achieved state with its error and
/// warning counts.
#[derive(Debug, Clone, Default)]
pub struct SoakSummaryContext {
    pub evidence_dir: Option<PathBuf>,
    pub evidence_schema: Option<String>,
    pub evidence_verified: bool,
    pub validation_requested: bool,
    pub validation_active: bool,
    pub validation_errors: u64,
    pub validation_warnings: u64,
}

/// C3-F2C: the soak summary's safe publication — written to a
/// temporary sibling and atomically renamed, so a failed write can
/// never truncate an existing accepted summary, an incomplete summary
/// is never left at the final name, and the five-stream S6-C1
/// evidence package stays untouched (the summary lives in the
/// campaign directory by design).
pub fn publish_soak_summary(
    campaign_dir: &Path,
    summary: &str,
) -> std::result::Result<PathBuf, std::io::Error> {
    let final_path = campaign_dir.join("soak-summary.json");
    let staging_path = campaign_dir.join("soak-summary.json.tmp");
    std::fs::write(&staging_path, summary)?;
    std::fs::rename(&staging_path, &final_path)?;
    Ok(final_path)
}

/// Escapes the few JSON-string metacharacters the soak summary can
/// contain (paths and labels — all otherwise plain).
fn json_escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Serializes the S6-C3 soak summary (`s6-soak-summary/2`, written
/// to the CAMPAIGN directory — the evidence package stays the pure
/// s6-evidence/2 five-stream contract, and this summary identifies
/// it: the ACTUAL configured evidence directory, the independently
/// verified package's schema version, and the verified-complete
/// status — never an inferred path). Honest fields only: measured
/// values as measured, verdicts as verdicts. The built-from
/// provenance is the build-time stamp (E5): the commit, the
/// clean/dirty/unknown tree trichotomy, and the source disclosure
/// — at /1 `git_dirty` was a boolean, which conflated an
/// UNAVAILABLE status with clean; the runtime checkout stays the
/// runbooks' independent record, separate from this binary
/// provenance.
#[allow(clippy::too_many_arguments)]
pub fn soak_summary_json(
    measurement: &SoakMeasurement,
    scenario: Option<&ScenarioRunReport>,
    close_failure: Option<&crate::orchestration::CloseFailure>,
    evidence_complete: Option<bool>,
    context: &SoakSummaryContext,
    workload_gate: Option<&str>,
    timing: &SimConfig,
    git_commit: &str,
    git_tree: &str,
    git_provenance: &str,
) -> String {
    let mut json = String::new();
    json.push_str("{\"schema\":\"s6-soak-summary/2\"");
    json.push_str(&format!(
        ",\"git_commit\":\"{}\",\"git_dirty\":\"{}\",\"git_provenance\":\"{}\"",
        json_escape(git_commit),
        json_escape(git_tree),
        json_escape(git_provenance)
    ));
    json.push_str(&format!(
        ",\"platform\":\"{}\",\"arch\":\"{}\"",
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    json.push_str(&format!(
        ",\"tick_rate_hz\":{},\"budget\":{},\"near_reserve\":\"{}\"",
        timing.tick_rate_hz,
        timing.budget,
        timing.near_reserve_description()
    ));
    json.push_str(&format!(
        ",\"wall_seconds_requested\":{},\"wall_duration_ms\":{:.3}",
        measurement.wall_seconds,
        measurement
            .cutoff
            .as_ref()
            .map_or(0.0, |cutoff| cutoff.wall_duration_ms)
    ));
    if let Some(cutoff) = &measurement.cutoff {
        json.push_str(&format!(
            ",\"cutoff_campaign_tick\":{},\"cutoff_fixed_step_debt\":{},\"cutoff_scripted_ticks_in_window\":{},\"cutoff_reached\":{}",
            cutoff.campaign_tick,
            cutoff.outstanding_debt,
            cutoff.scenario_tick_at_cutoff,
            measurement.cutoff_reached
        ));
        if let Some(coverage) = &cutoff.coverage {
            let phases: Vec<String> = coverage
                .phases
                .iter()
                .map(|phase| {
                    format!(
                        "{{\"name\":\"{}\",\"start\":{},\"end\":{},\"entered\":{},\"wall_offset_ms\":{}}}",
                        phase.name,
                        phase.start,
                        phase.end,
                        phase.entered,
                        phase.wall_offset_ms.map_or_else(|| "null".into(), |ms| format!("{ms:.3}"))
                    )
                })
                .collect();
            let horizon = scenario.map_or(0, |report| report.horizon);
            let workload_complete = scenario.map_or(0, |report| report.workload_complete_tick);
            json.push_str(&format!(
                ",\"coverage\":{{\"horizon_reached\":{},\"missing_to_horizon\":{},\"workload_complete_tick\":{},\"phases\":[{}]}}",
                coverage.horizon_reached,
                horizon.saturating_sub(cutoff.scenario_tick_at_cutoff),
                workload_complete,
                phases.join(",")
            ));
        }
    }
    if let Some(drain) = &measurement.drain {
        json.push_str(&format!(
            ",\"drain\":{{\"deadline_secs\":{},\"drain_ms\":{:.3},\"outstanding_before\":{},\"outstanding_after\":{},\"executed_ticks\":{},\"completed\":{},\"time_accounting_holds\":{}}}",
            drain.deadline_secs,
            drain.drain_ms,
            drain.outstanding_before,
            drain.outstanding_after,
            drain.executed_ticks,
            drain.completed,
            drain.time_accounting_holds
        ));
    }
    // The evidence provenance (the hardware-readiness corrective):
    // the ACTUAL configured directory, the independently verified
    // package's schema version, and the verified-complete status —
    // the summary identifies the raw evidence bundle unambiguously.
    if let Some(dir) = &context.evidence_dir {
        json.push_str(&format!(
            ",\"evidence\":{{\"dir\":\"{}\",\"schema\":\"{}\",\"verified\":{}}}",
            json_escape(&dir.display().to_string()),
            context.evidence_schema.as_deref().unwrap_or("not verified"),
            context.evidence_verified
        ));
    }
    // The validation layer's requested/achieved state with its error
    // and warning counts (the formal validation-enabled soak's
    // configuration gate inputs — recorded either way).
    json.push_str(&format!(
        ",\"validation\":{{\"requested\":{},\"active\":{},\"errors\":{},\"warnings\":{}}}",
        context.validation_requested,
        context.validation_active,
        context.validation_errors,
        context.validation_warnings
    ));
    if let Some(scenario) = scenario {
        json.push_str(&format!(
            ",\"scenario\":\"{}\",\"scenario_seed\":{},\"scripted_ticks\":{},\"horizon\":{},\"registered\":{},\"rejected\":{}",
            scenario.scenario, scenario.seed, scenario.scenario_tick, scenario.horizon,
            scenario.registered, scenario.rejected
        ));
        let cohorts: Vec<String> = scenario
            .terminal
            .cohorts
            .iter()
            .map(|cohort| {
                format!(
                    "{{\"cohort\":{},\"expected\":{},\"executed\":{},\"queued\":{},\"blocked\":{},\"held\":{},\"missing\":{},\"duplicates\":{},\"identity_evidence\":\"{}\"}}",
                    cohort.cohort,
                    cohort.expected,
                    cohort.executed,
                    cohort.queued,
                    cohort.blocked,
                    cohort.held,
                    cohort.missing,
                    cohort.duplicate_executions,
                    cohort.identity_note()
                )
            })
            .collect();
        json.push_str(&format!(
            ",\"scenario_verdict\":{},\"cohorts_drained\":{},\"cohorts\":[{}]",
            scenario.verdict_ok(),
            scenario.cohorts_drained(),
            cohorts.join(",")
        ));
    }
    if let Some(gate) = workload_gate {
        json.push_str(&format!(",\"workload_gate\":\"{}\"", json_escape(gate)));
    } else {
        json.push_str(",\"workload_gate\":\"PASS\"");
    }
    json.push_str(&format!(
        ",\"close_failure\":{},\"evidence_complete\":{}}}",
        close_failure.is_some(),
        evidence_complete.unwrap_or(true)
    ));
    json
}
