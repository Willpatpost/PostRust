//! Deterministic campaign replay and the headless launch and close report.

use super::soak::{confirmed_publications, publication_terminal};
use super::{
    ActionRecord, CloseSummary, DemoOptions, LaunchReport, PersistDemo, PublicationState,
    region_credit_sum, region_signal_sum,
};
use crate::region::stage4_state_fingerprint_hex;
use crate::sim::SimConfig;
use crate::soak_evidence::{
    EvidenceCollector, EvidenceOutcome, EvidenceRecord, PersistenceKind, PersistenceSample,
};
use crate::soak_scenario::{STAGE6_SCENARIO_SEED, ScenarioRunReport, SoakScenario};
use engine_core::Tick;
use std::time::Instant;

/// The headless run's complete report — the integration tests'
/// assertion surface and the development-workspace evidence.
#[derive(Debug, Clone)]
pub struct HeadlessReport {
    pub launch: LaunchReport,
    /// The preserved application-level failure from the run's loop
    /// (None when the ticks and action ran clean) — HOLD-1: the error
    /// that triggered the finalization, never swallowed.
    pub application_failure: Option<String>,
    pub action: Option<ActionRecord>,
    pub action_publication: Option<PublicationState>,
    pub closed_at_tick: Tick,
    /// The ABSOLUTE campaign ticks due at close (the recovered
    /// starting clock included — HOLD-2's conservation input).
    pub closed_ticks_due: u64,
    /// The retained outstanding catch-up obligations at close.
    pub closed_outstanding: u64,
    /// The stage-4 state fingerprint at close (before the close's own
    /// snapshot — the state the close then durably represents).
    pub closed_fingerprint: String,
    /// The action region's (signals, credits) sums at close — the
    /// durable-outcome witness for the deliberate consequence.
    pub closed_region: Option<(usize, u64, u64)>,
    /// The S6-C4 complete-boundary observations (the separately
    /// named measurement: the authoritative tick PLUS its
    /// capture-bearing confirmation and action lifecycle — where
    /// `tick_ms` alone structurally excludes the confirmation).
    pub boundary_p50: f64,
    pub boundary_p95: f64,
    pub boundary_max: f64,
    pub boundary_samples: usize,
    /// The FULL-RUN maximum complete-boundary duration and its
    /// campaign tick (survives past the rolling window).
    pub boundary_run_max: f64,
    pub boundary_run_max_tick: u64,
    pub close: CloseSummary,
    /// The evidence package's verdict (S6-C1) — `None` when the run
    /// collected no evidence.
    pub evidence: Option<EvidenceOutcome>,
    /// The S6-C3 scenario's end-of-run report — `None` when no
    /// scenario ran.
    pub scenario: Option<ScenarioRunReport>,
}

impl HeadlessReport {
    /// Whether a requested evidence package failed its verdict (a
    /// visible failure, never a passing report over lost evidence).
    pub fn evidence_failed(&self) -> bool {
        self.evidence
            .as_ref()
            .is_some_and(|outcome| !outcome.is_complete())
    }

    /// Whether the scenario's hard gates failed (conservation at
    /// every checkpoint, the zero-silent-drop verdict).
    pub fn scenario_failed(&self) -> bool {
        self.scenario
            .as_ref()
            .is_some_and(|report| !report.verdict_ok())
    }

    /// The CLI evidence print (also used by the tests' failure
    /// messages).
    pub fn print(&self) {
        println!("Slice 0 integration demonstration — headless report");
        println!(
            "  campaign: {} · db {} · journal {}",
            if self.launch.founded {
                "founded"
            } else {
                "recovered"
            },
            self.launch.database.display(),
            self.launch.journal.display()
        );
        if let Some(anchor) = self.launch.anchor_revision {
            println!("  recovery anchor: {anchor}");
        }
        if let (Some(tick), fingerprint, config) = (
            self.launch.recovered_at_tick,
            self.launch.recovered_fingerprint.as_deref(),
            self.launch.recovered_config_fingerprint.as_deref(),
        ) {
            println!(
                "  recovered at tick {} · restored fingerprint {} · restored cfg {}",
                tick.as_u64(),
                fingerprint.unwrap_or("?"),
                config.unwrap_or("?")
            );
        }
        if let Some(failure) = &self.application_failure {
            println!("  APPLICATION FAILURE (preserved): {failure}");
        }
        if let Some(action) = &self.action {
            println!("  action: {}", action.describe());
        }
        if let Some(publication) = &self.action_publication {
            println!("  action publication: {}", publication.label());
        }
        if let Some((region, signals, credits)) = &self.closed_region {
            println!("  closed action region r{region}: signals {signals} · credits {credits}");
        }
        println!(
            "  complete boundary time (tick + confirmation + action lifecycle): p50 {:.3} ms · p95 {:.3} ms · max {:.3} ms ({} samples)",
            self.boundary_p50, self.boundary_p95, self.boundary_max, self.boundary_samples
        );
        println!(
            "  full-run boundary max {:.3} ms at campaign tick {} (survives the rolling window)",
            self.boundary_run_max, self.boundary_run_max_tick
        );
        println!(
            "  closed at tick {} · ticks due {} · outstanding {} · conservation {} · stage4 fingerprint {}",
            self.closed_at_tick.as_u64(),
            self.closed_ticks_due,
            self.closed_outstanding,
            self.closed_ticks_due == self.closed_at_tick.as_u64() + self.closed_outstanding,
            self.closed_fingerprint
        );
        println!(
            "  close: final {} · checkpoint {} · required settled {} · failure {:?}",
            self.close
                .final_revision
                .map(|revision| revision.to_string())
                .unwrap_or_else(|| "none".into()),
            self.close.lifecycle_checkpoint,
            self.close.required_settled,
            self.close.failure
        );
        if let Some(outcome) = &self.evidence {
            println!(
                "  evidence: {} samples · verdict {}",
                outcome.total_samples(),
                if outcome.is_complete() {
                    "COMPLETE"
                } else {
                    "INCOMPLETE"
                }
            );
        }
        if let Some(scenario) = &self.scenario {
            println!(
                "  scenario: {} · seed {} · scripted ticks {}/{} · registered {} · rejected {}",
                scenario.scenario,
                scenario.seed,
                scenario.scenario_tick,
                scenario.horizon,
                scenario.registered,
                scenario.rejected
            );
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
            for failure in scenario.verdict_failures() {
                println!("    scenario gate: FAIL — {failure}");
            }
            println!(
                "  scenario verdict: {} (the full workload against the versioned \
                 expectations, the identity-level exact-once proof, the completed \
                 action cycles, and the publication workload)",
                if scenario.verdict_ok() {
                    "PASS"
                } else {
                    "FAIL"
                }
            );
        }
    }
}

/// Runs the demonstration headlessly: the same campaign lifecycle,
/// tick discipline, action, publication, and close over the fixed
/// [`DEMO_PRESENCE`](super::DEMO_PRESENCE) (the deliberate action's excursion overrides it
/// while active) — the deterministic evidence path (no GPU, no
/// window; graphical verification belongs to physical hardware).
/// Errors after the campaign opened (a refused tick or action) do
/// NOT bypass the close: the run finalizes through the single site
/// and the report carries the preserved application failure
/// alongside the independent close outcome.
pub fn run_persist_demo_headless(options: DemoOptions) -> Result<HeadlessReport, String> {
    // (dec2 F-31) The park seam's ARMING is test-support only — the
    // worker's fault machinery is compiled out of production builds.
    // A default build REFUSES the hidden flag VISIBLY, before
    // anything opens (the same fail-closed rule as the integrated-
    // soak check in the graphical twin): the flag exists to hold the
    // scripted publication provably in flight, and silently running
    // an un-parked experiment would corrupt exactly the recovery
    // window the interrupted-run regression pins.
    #[cfg(not(feature = "test-support"))]
    if options.park_publication_at_tick.is_some() {
        return Err(
            "--park-publication-at-tick requires a test-support build: the worker's \
             deterministic park seam is compiled out of production binaries (dec2 F-31)"
                .into(),
        );
    }
    let timing = SimConfig::default();
    // S6-C1: the collector starts BEFORE the campaign opens — the
    // open/recovery boundary is the first latency family. A start
    // failure is a visible error before any session exists (nothing
    // to close); an open failure after the collector started
    // finalizes the (empty) evidence package before returning.
    let collector = match options.evidence.clone() {
        Some(config) => Some(
            EvidenceCollector::start(config)
                .map_err(|error| format!("start the evidence collector: {error}"))?,
        ),
        None => None,
    };
    if let Some(evidence) = &collector
        && options.evidence_fail_writes
    {
        evidence.fault_control().set_fail_writes(true);
    }
    let open_start = Instant::now();
    let (mut demo, launch) = match PersistDemo::open_or_recover(&options.campaign_dir, timing) {
        Ok(opened) => opened,
        Err(error) => {
            if let Some(evidence) = collector {
                let _ = evidence.finalize();
            }
            return Err(error);
        }
    };
    if let Some(evidence) = collector {
        evidence.note_metadata("mode", "headless");
        evidence.note_metadata("platform", std::env::consts::OS);
        evidence.note_metadata("headless_ticks", &options.headless_ticks.to_string());
        // E5: the BINARY's build provenance — the build-time stamp
        // from build.rs, never a runtime checkout query (the
        // runbooks verify the runtime checkout independently before
        // the run, keeping the two records separate). The values
        // are the honest trichotomy (clean / dirty / unknown) plus
        // the source disclosure: the manifest either identifies the
        // built revision or explicitly discloses that it cannot.
        evidence.note_metadata("git_commit", env!("S7_GIT_COMMIT"));
        evidence.note_metadata("git_dirty", env!("S7_GIT_DIRTY"));
        evidence.note_metadata("git_provenance", env!("S7_GIT_PROVENANCE"));
        if let Some(id) = options.scenario {
            evidence.note_metadata("scenario", id.as_str());
            evidence.note_metadata(
                "scenario_seed",
                &options
                    .scenario_seed
                    .unwrap_or(STAGE6_SCENARIO_SEED)
                    .to_string(),
            );
        }
        evidence.produce(EvidenceRecord::Persistence(PersistenceSample {
            kind: PersistenceKind::Recovery,
            wall_offset_ms: evidence.wall_offset_ms(),
            tick: demo.start_tick(),
            latency_ms: Some(open_start.elapsed().as_secs_f64() * 1000.0),
            outcome: if launch.founded {
                "founded+anchor".into()
            } else {
                "recovered".into()
            },
            revision: launch.anchor_revision.map(|revision| revision.to_string()),
        }));
        demo.attach_evidence(evidence);
    }
    demo.emit_founding_transitions();
    // S6-C3: the accelerated headless replay — the same tick-indexed
    // scenario driving the same campaign lifecycle (the deterministic
    // evidence path; the graphical integrated soak is the wall-clock
    // mode, and physical verification belongs to the rig).
    if let Some(id) = options.scenario {
        demo.attach_scenario(SoakScenario::new(
            id,
            options.scenario_seed.unwrap_or(STAGE6_SCENARIO_SEED),
            demo.session().director().config().centers,
        ));
    }
    // The s6_soak late-window determinism seam (see DemoOptions).
    // (dec2 F-31) The seam's consumption is test-support only; a
    // default build refused the flag before the campaign opened, so
    // this branch is unreachable there.
    #[cfg(feature = "test-support")]
    if let Some(tick) = options.park_publication_at_tick {
        demo.park_publication_at(tick);
    }
    let mut application_failure: Option<String> = None;
    for tick_index in 0..options.headless_ticks {
        if options.scenario.is_none() && options.action_at == Some(tick_index) {
            match demo.excursion() {
                Ok(record) => println!("action @ tick {tick_index}: {}", record.describe()),
                Err(message) => {
                    application_failure = Some(format!(
                        "the action refused at tick {tick_index}: {message}"
                    ));
                    break;
                }
            }
        }
        // The HOLD-1 regression's controlled seam: poison the worker
        // at the named tick — the next tick refuses through the
        // composed gate, exercising the error path's finalization
        // deterministically (never set by the binary).
        if options.poison_at_tick == Some(tick_index) {
            demo.session().poison();
        }
        if let Err(error) = demo.run_headless(1) {
            application_failure = Some(format!("tick {tick_index} refused: {error:?}"));
            break;
        }
        // The S6-C4 deterministic interruption seam (see
        // DemoOptions::abort_at_tick): the controlled hard exit at
        // the COMPLETED tick boundary whose campaign clock reaches
        // the target — reserved code 9, no graceful close, no final
        // publication, no destructor-based settlement (never set
        // outside the interrupted-run regressions).
        if options.abort_at_tick == Some(demo.session().clock().as_u64()) {
            std::process::exit(9);
        }
    }
    // Complete the tracked publication (the headless paths' blocking
    // wait) before reading the evidence — the report's publication
    // state must be the verified outcome, not an unpolled pending.
    demo.wait_current();
    // The scenario's end-of-run report, read before the finalization
    // consumes the session (the terminal accounting needs the live
    // spine).
    let mut scenario = demo.scenario().map(|scenario| {
        let terminal = scenario.terminal_accounting(demo.session());
        let publications = publication_terminal(&demo);
        scenario.run_report(terminal, publications)
    });
    // The evidence, read before the finalization consumes the session.
    let action = demo.action().cloned();
    let action_publication = demo.publication_state().cloned();
    let closed_at_tick = demo.session().clock();
    let closed_ticks_due = demo.ticks_due_total();
    let closed_outstanding = demo.outstanding_ticks();
    let closed_fingerprint =
        stage4_state_fingerprint_hex(demo.session().spine(), demo.session().director());
    let closed_region = demo.action().map(|record| {
        let world = demo.session().spine().world();
        (
            record.region,
            region_signal_sum(world, record.region),
            region_credit_sum(world, record.region),
        )
    });
    // The S6-C4 complete-boundary observations, read before the
    // finalization consumes the driver (the separately named
    // measurement: the tick + its capture-bearing confirmation +
    // the action lifecycle — where `tick_ms` alone structurally
    // excludes the confirmation).
    let boundary_p50 = demo.boundary_ms_percentile(0.50);
    let boundary_p95 = demo.boundary_ms_percentile(0.95);
    let boundary_max = demo.boundary_ms_percentile(1.00);
    let boundary_samples = demo.boundary_sample_count();
    let (boundary_run_max, boundary_run_max_tick) = demo.boundary_max();
    // THE SINGLE FINALIZATION SITE (HOLD-1) — every path.
    let finalization = demo.finalize(application_failure);
    // C3-F3D: the publication workload's durable-completion proof —
    // the close's harvest, counting only the CONFIRMED dispositions.
    if let Some(report) = &mut scenario {
        report.publication_completions = Some(confirmed_publications(&finalization.close));
    }
    let close = finalization.close_summary();
    Ok(HeadlessReport {
        launch,
        application_failure: finalization.application_failure.clone(),
        action,
        action_publication,
        closed_at_tick,
        closed_ticks_due,
        closed_outstanding,
        closed_fingerprint,
        closed_region,
        boundary_p50,
        boundary_p95,
        boundary_max,
        boundary_samples,
        boundary_run_max,
        boundary_run_max_tick,
        close,
        evidence: finalization.evidence,
        scenario,
    })
}
