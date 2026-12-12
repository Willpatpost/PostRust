//! Slice 0 integration demonstration (`--demo-persist`): ONE
//! authoritative, persistently-orchestrated campaign behind the
//! existing Vulkan render loop. This module composes — never
//! reimplements — the accepted mechanisms: the SDL3 shell and camera,
//! the Vulkan renderer, the fixed-step simulation discipline of
//! [`crate::sim::SimDriver`] (mirrored here because the authoritative
//! state now lives inside [`OrchestratedSession`], which owns the
//! spine and director), the RegionDirector presence semantics, the
//! PP-B1 SQLite store location, and the PP-B4 orchestrated session
//! (the worker-backed crossing, the optional snapshot publications,
//! the required canonical confirmations, and the graceful durable
//! close).
//!
//! **The integration contract (the GO's five behaviors):**
//!
//! *A — start or recover a campaign.* The store is the explicit
//! `StoreLocation::Database` form (the owner-ratified SQLite
//! provider); a first launch founds and immediately publishes a
//! recovery anchor; a relaunch recovers from the durable state alone.
//! Corrupt, incompatible, divergent, or unverifiable state fails
//! closed with the typed diagnostic — this module never overwrites,
//! never founds over an existing campaign, and never invents a
//! replacement.
//!
//! *B — one authoritative simulation.* There is exactly one
//! [`OrchestratedSession`]; the render loop derives everything
//! read-only through [`PersistDemo::session`] (the same downstream
//! discipline the pipeline-free render demo applies to its own
//! driver). The app owns only the fixed-step timing: the accumulator
//! and bounded catch-up mirror `SimDriver::advance` exactly —
//! wall-clock time never enters logical state, and outstanding
//! obligations are retained and reported, never discarded. The time
//! accounting is ABSOLUTE across sessions: the recovered starting
//! clock is included, so `ticks_due_total == campaign clock +
//! outstanding` holds for founded, recovered, recovered-with-
//! outstanding, and stalled-frame runs alike.
//!
//! *C — one deliberate player action.* `Space` starts a bounded
//! PRESENCE EXCURSION on the camera's region: the region the player
//! stands in is driven through the accepted PP-B4 consequence
//! lifecycle — the durable deactivation (its NPCs' accrued uncommitted
//! consequential signals captured under the T1 journal before the
//! discard), the required canonical confirmation (the `Confirmed`
//! receipt, attributed to the TARGET's actual consequence identities
//! only — unrelated same-ticket regional captures are never claimed),
//! and the reactivation (the captures applied as exactly-once
//! credits, verified against the action's actual captured delta
//! BEFORE completion is reported). An action whose target does not
//! reactivate stays honestly `AwaitingReactivation` — durably
//! confirmed, credits not yet applied, never claimed complete. An
//! empty-capture excursion completes honestly as a zero-consequence
//! no-op. One action at a time: a press during an active or unsettled
//! excursion is refused without changing the active action's target
//! or attribution.
//!
//! *D — truthful persistence state.* The overlay reports the actual
//! lifecycle: the action's phase, the capture counts, the tracked
//! publication (pending-unverified / `Accepted` with the provider
//! tier / stale / unknown / failed / canceled — each its own label),
//! the required-confirmation outcomes, and the absolute time
//! accounting. Nothing is ever called "saved" without a verified
//! receipt.
//!
//! *E — quit and restart.* EVERY exit path after the campaign opened
//! — normal and application-failed alike — runs the single
//! [`PersistDemo::finalize`] site: the accepted graceful close (the
//! final required snapshot with readback verification, the SQLite WAL
//! TRUNCATE lifecycle checkpoint, the settled required confirmations
//! — `failure == None` is the only complete success), with the
//! original application error preserved and the close outcome
//! reported independently; a failed close is never represented as
//! successful. A relaunch recovers exactly — no input replay, no
//! duplicated consequence.

use crate::crossing::TransitionError;
use crate::math::ExactWindowStats;
use crate::npc::{NPC_COUNT, NpcConfig, NpcWorld, REGION_COUNT, install_initial_schedules};
use crate::orchestration::{
    CloseReport, OrchestratedSession, PublicationHandle, PublicationOutcome, SessionPhase,
    SubmitRefusal,
};
use crate::presentation_options::{PresentModePreference, ValidationPreference};
use crate::region::{
    RegionConfig, RegionDirector, stage4_config_fingerprint_hex, stage4_state_fingerprint_hex,
};
use crate::sim::{FixedStepClock, SimConfig};
use crate::soak_evidence::{
    EvidenceCollector, EvidenceConfig, EvidenceOutcome, EvidenceRecord, PersistenceKind,
    PersistenceSample, RegionSample, TickSample, lod_ordinal,
};
use crate::soak_scenario::{SoakScenario, SoakScenarioId, burst_payload};
use crate::store::{SessionStore, StoreLocation};
use engine_core::{EventClass, EventSpec, LodLevel, PresenceSample, Schedule, Spine, Tick};
use engine_persist::{
    AuthorityMode, CanonicalMedium, CommitOutcome, ConsequenceId, Hash, RevisionRecord, SyncTier,
    T1Journal, UnknownReason,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

mod headless;
#[cfg(feature = "presentation")]
mod presentation;
mod soak;

pub use headless::{HeadlessReport, run_persist_demo_headless};
#[cfg(feature = "presentation")]
pub use presentation::run_persist_demo;
pub use soak::{
    SoakCutoff, SoakDrain, SoakMeasurement, SoakSummaryContext, publish_soak_summary,
    soak_drain_gate, soak_evidence_verification_failure, soak_summary_json, soak_validation_gate,
};

/// The demonstration campaign's identity (the founding record's
/// campaign id — one campaign per directory).
pub const CAMPAIGN_ID: &str = "slice0-integration-demo";

/// The demonstration's fixed initial presence: the camera start
/// position mapped onto the region plane (region 0's plate), so a
/// fresh campaign opens with region 0 Full and the far side of the
/// ring demoting exactly as the graphical run's first frames do —
/// and the headless path, the twin comparison, and the graphical
/// path all begin from the same deterministic input.
pub const DEMO_PRESENCE: PresenceSample = PresenceSample {
    position: (100.0, 9.0),
    velocity: (0.0, 0.0),
};

/// The deliberate action's excursion length (ticks): the region is
/// held at its antipodal presence for exactly this many tick
/// boundaries — long enough for the durable deactivation, the T1
/// capture, and the required confirmation to complete — before the
/// live presence (the camera) resumes.
pub const EXCURSION_TICKS: u64 = 3;

/// Where the demonstration campaign's durable state lives: the SQLite
/// database (the canonical chain) and the T1 journal beside it.
#[derive(Debug, Clone)]
pub struct CampaignPaths {
    pub database: PathBuf,
    pub journal: PathBuf,
}

impl CampaignPaths {
    pub fn new(campaign_dir: &Path) -> Self {
        CampaignPaths {
            database: campaign_dir.join("campaign.db"),
            journal: campaign_dir.join("journal.t1"),
        }
    }
}

/// Demo options; CLI parsing lives in the binary.
#[derive(Debug, Clone)]
pub struct DemoOptions {
    /// The campaign directory (created if absent; the database and
    /// journal live inside it — outside the tracked repository).
    pub campaign_dir: PathBuf,
    /// CPU pacing target for the graphical loop. 0 = uncapped.
    pub fps: u32,
    /// Auto-quit after N presented frames (smoke runs).
    pub frames: Option<u64>,
    pub overlay: bool,
    pub validation: ValidationPreference,
    pub present: PresentModePreference,
    /// Run the demonstration headlessly (no GPU, no window): the same
    /// campaign lifecycle, tick discipline, action, publication, and
    /// close, driven by the fixed [`DEMO_PRESENCE`] — the
    /// development-workspace and CI evidence path (graphical
    /// verification belongs to physical hardware).
    pub headless: bool,
    /// Headless mode: the exact number of fixed ticks to run.
    pub headless_ticks: u64,
    /// Headless mode: the tick index at which the deliberate action
    /// fires (None = no action this run).
    pub action_at: Option<u64>,
    /// Test-only (the HOLD-1 regression's controlled seam): poison the
    /// persistence worker at this tick index — the next tick refuses
    /// through the composed gate, exercising the application error
    /// path's finalization deterministically. Never set by the binary.
    #[doc(hidden)]
    pub poison_at_tick: Option<u64>,
    /// Test-only (the S6-C4 stage 1-A deterministic interruption
    /// seam): hard-exit (reserved code 9) at the COMPLETED logical-tick
    /// boundary whose campaign clock reaches this value — after the
    /// tick's crossings, confirmation, and evidence emission, BEFORE
    /// any graceful close, final publication, or destructor-based
    /// settlement. A controlled hard exit at a coherent boundary —
    /// unlike SIGKILL or power loss it cannot land mid-operation,
    /// mid-fsync, or mid-install, so it cannot produce torn writes or
    /// partial installs; it exercises the recovery REPLAY over a
    /// coherent-but-unpublished campaign state (the crash-window
    /// matrix stays with the process-kill tests). Exposed through the
    /// binary's hidden `--abort-after-tick` for the cross-platform
    /// interrupted-run regressions.
    #[doc(hidden)]
    pub abort_at_tick: Option<u64>,
    /// Test-only (the s6_soak late-window determinism seam — the
    /// 2026-11-23 macOS flake's principled fix, CURRENT-STATUS §8
    /// — that doc swept 2026-11-28, recoverable at `ba46501`):
    /// park the I/O worker INSIDE the scripted publication's append
    /// at this scenario tick — the publication is admitted and its
    /// append job started (past the poison and cancellation
    /// boundaries) but its store execution never begins, so nothing
    /// of the transaction is durable. Paired with `--abort-after-
    /// tick` past it, the hard exit lands with the publication
    /// PROVABLY in flight on every runner — the deterministic
    /// replacement for the flaky "the pure-sim ticks between always
    /// outrun the fsync" timing assumption (a 726 ms runner stall
    /// disproved it: run 45104773498 recovered at 3300 where the
    /// test pins 3054). Never set by the binary's documented
    /// surface; exposed through the hidden flag for the interrupted-
    /// run regression only. (dec2 F-31) The arming is test-support
    /// only — a default build refuses the flag before the campaign
    /// opens rather than silently running an un-parked experiment.
    #[doc(hidden)]
    pub park_publication_at_tick: Option<u64>,
    /// S6-C1 observational evidence collection (opt-in; `None` is the
    /// default — zero cost, zero behavior change): when set, the run
    /// carries a [`EvidenceCollector`] whose bounded non-blocking
    /// streams record the full-run measurements, finalized through
    /// the single finalization site AFTER the graceful close — a
    /// failed evidence package never bypasses it.
    pub evidence: Option<EvidenceConfig>,
    /// Test-only (the S6-C1 error-path regression's controlled seam):
    /// arm the evidence writer's fail-writes fault before the run so
    /// the writer fails deterministically mid-campaign. Never set by
    /// the binary.
    #[doc(hidden)]
    pub evidence_fail_writes: bool,
    /// S6-C3: the versioned, logical-tick-indexed soak scenario
    /// (opt-in; `None` is the default — normal interactive behavior
    /// is unchanged). Headless mode is the accelerated logical
    /// replay; graphical mode requires `soak_wall_seconds` (the
    /// integrated soak).
    pub scenario: Option<SoakScenarioId>,
    /// S6-C3: the scenario seed override (None = the canonical
    /// [`STAGE6_SCENARIO_SEED`](crate::soak_scenario::STAGE6_SCENARIO_SEED)).
    pub scenario_seed: Option<u64>,
    /// S6-C3: the measured wall-clock window of the integrated
    /// graphical soak in seconds (None = no wall boundary; the loop
    /// runs until quit/frames/failure exactly as before).
    pub soak_wall_seconds: Option<u64>,
    /// S6-C3: the bounded post-soak stabilization deadline in seconds
    /// (None = [`crate::soak_scenario::DEFAULT_STABILIZATION_DEADLINE_SECS`]).
    pub stabilization_deadline_secs: Option<u64>,
}

/// One advance step's outcome (observational, mirrors `SimStep`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DemoStep {
    pub executed_ticks: u32,
    /// Due ticks accrued but not yet executed — a retained obligation
    /// that drains when catch-up capacity allows (never discarded).
    /// u64 (SIM-01): exact across the whole tick-rate range.
    pub outstanding_ticks: u64,
    pub campaign_tick: Tick,
    /// True when the requested elapsed time exceeded the remaining
    /// supported time domain and was clamped to the boundary —
    /// reported, never silent (mirrors `SimStep::domain_clamped`).
    pub domain_clamped: bool,
}

/// The region whose plate the presence stands on (the deliberate
/// action's target — deterministic given the config and presence).
pub fn nearest_region(config: &RegionConfig, presence: &PresenceSample) -> usize {
    let mut best = (0usize, f64::INFINITY);
    for (region, &(cx, cy)) in config.centers.iter().enumerate() {
        let dx = cx - presence.position.0;
        let dy = cy - presence.position.1;
        let distance = dx * dx + dy * dy;
        if distance < best.1 {
            best = (region, distance);
        }
    }
    best.0
}

/// The deliberate action's excursion presence: the target region's
/// antipode — maximally far from that region (a guaranteed Dormant
/// target through the accepted LOD thresholds) while standing on the
/// opposite region's plate.
pub fn region_antipode(config: &RegionConfig, region: usize) -> PresenceSample {
    let (cx, cy) = config.centers[region];
    PresenceSample {
        position: (-cx, -cy),
        velocity: (0.0, 0.0),
    }
}

/// The region's NPCs' uncommitted consequential signals (the scratch
/// the excursion's deactivation will capture).
pub fn region_signal_sum(world: &NpcWorld, region: usize) -> u64 {
    (0..NPC_COUNT)
        .filter(|npc| npc % REGION_COUNT == region)
        .map(|npc| world.pending_signals()[npc])
        .sum()
}

/// The region's NPCs' committed consequential credits (the durable
/// state the reactivation's exactly-once application grows).
pub fn region_credit_sum(world: &NpcWorld, region: usize) -> u64 {
    (0..NPC_COUNT)
        .filter(|npc| npc % REGION_COUNT == region)
        .map(|npc| world.credits()[npc])
        .sum()
}

/// The deliberate action's attribution state (HOLD-3: the honest,
/// target-attributed lifecycle — an unrelated regional confirmation is
/// never claimed, and completed credit application is reported only
/// after the target actually reactivated and the applied change
/// matched the captured delta).
#[derive(Debug, Clone)]
pub enum ActionPhase {
    /// The excursion is running (the target region recorded).
    Excursion,
    /// The target's deactivation captured nothing (an empty-scratch
    /// deactivation journals nothing, by the accepted rule) — the
    /// action completed honestly as a zero-consequence no-op. A
    /// same-ticket receipt for OTHER regions' captures is never
    /// attributed.
    ZeroCapture,
    /// The target's capture is durably confirmed (the receipt's
    /// TARGET-REGION identities only); the target has not yet
    /// reactivated — the credits are NOT yet applied. An honest
    /// pending state, never claimed complete; it completes at the
    /// target's next reactivation.
    AwaitingReactivation { keys: usize, revision: Hash },
    /// The target reactivated and the captured delta was applied as
    /// credits — the applied change verified against the action's
    /// actual captured delta.
    Applied { keys: usize, revision: Hash },
    /// Attribution could not be verified honestly (an unknown or
    /// stale confirmation, or an applied credit change that did not
    /// match the captured delta) — incomplete, never claimed
    /// complete.
    Incomplete { reason: String },
}

impl ActionPhase {
    /// Whether a subsequent deliberate action may begin: only the
    /// settled states (an active excursion or an unreactivated
    /// capture refuses a new press).
    pub fn is_terminal(&self) -> bool {
        !matches!(
            self,
            ActionPhase::Excursion | ActionPhase::AwaitingReactivation { .. }
        )
    }
}

/// One deliberate action's full record: the target region, the
/// excursion window, the captured-delta expectation, and the honest
/// attribution state.
#[derive(Debug, Clone)]
pub struct ActionRecord {
    pub region: usize,
    /// The tick index the excursion started at (each accepted action's
    /// independent identity for start/completion reporting).
    pub started_at: u64,
    pub excursion_ticks: u64,
    /// The target region's uncommitted signal scratch at the action's
    /// start — the captured-delta expectation the completion verifies
    /// the applied credits against.
    pub captured_delta: u64,
    pub credits_before: u64,
    pub phase: ActionPhase,
    /// `Some` once the action's credit outcome is observed (the
    /// applied sum for a completed application; the unchanged sum for
    /// a zero-capture no-op) — never claimed before it happens.
    pub credits_after: Option<u64>,
}

impl ActionRecord {
    /// The overlay/print form — the truthful progressive states, never
    /// claiming confirmation or application before it is observed.
    pub fn describe(&self) -> String {
        let phase = match &self.phase {
            ActionPhase::Excursion => "excursion running".to_string(),
            ActionPhase::ZeroCapture => {
                "zero-capture no-op (nothing captured, nothing applied)".to_string()
            }
            ActionPhase::AwaitingReactivation { keys, revision } => format!(
                "confirmed {keys} keys @ {revision} — awaiting the target's reactivation (credits NOT yet applied)"
            ),
            ActionPhase::Applied { keys, revision } => {
                format!("applied {keys} keys @ {revision}")
            }
            ActionPhase::Incomplete { reason } => format!("INCOMPLETE — {reason}"),
        };
        let credits_after = self
            .credits_after
            .map(|credits| credits.to_string())
            .unwrap_or_else(|| "…".into());
        format!(
            "excursion r{} @ tick {} ({} ticks) — captured-delta {} · {} · credits {}→{}",
            self.region,
            self.started_at,
            self.excursion_ticks,
            self.captured_delta,
            phase,
            self.credits_before,
            credits_after
        )
    }
}

/// The tracked publication's honest state — the truthful display
/// surface. Never a "saved" claim without the verified `Accepted`
/// receipt; refused, stale, unknown, failed, and canceled are each
/// their own label.
#[derive(Debug, Clone)]
pub enum PublicationState {
    /// Admitted, outcome not yet verified by the application.
    Pending { candidate: Hash },
    /// The provider accepted the revision — the only confirmed state.
    Accepted { revision: Hash, tier: SyncTier },
    /// The stale capture was refused by the CAS — never rebased.
    Stale {
        revision: Hash,
        observed: Option<Hash>,
    },
    /// The disposition could not be verified — never interpreted.
    Unknown {
        revision: Hash,
        reason: UnknownReason,
    },
    /// A definite medium failure — nothing installed.
    Failed { detail: String },
    /// Canceled before the job started — a definite non-event.
    Canceled { revision: Hash },
}

impl PublicationState {
    pub fn is_pending(&self) -> bool {
        matches!(self, PublicationState::Pending { .. })
    }

    /// The truthful overlay label (the word "ACCEPTED" appears only
    /// for the verified receipt; every other class names itself).
    pub fn label(&self) -> String {
        match self {
            PublicationState::Pending { candidate } => {
                format!("pending (unverified) content {candidate}")
            }
            PublicationState::Accepted { revision, tier } => {
                format!("ACCEPTED {revision} ({tier:?})")
            }
            PublicationState::Stale { revision, .. } => {
                format!("STALE — refused, never rebased {revision}")
            }
            PublicationState::Unknown { revision, .. } => {
                format!("UNKNOWN — unverifiable, never confirmed {revision}")
            }
            PublicationState::Failed { detail } => format!("FAILED — {detail}"),
            PublicationState::Canceled { revision } => format!("canceled {revision}"),
        }
    }
}

/// The per-frame truthful persistence status (the overlay's input).
#[derive(Debug, Clone)]
pub struct PersistenceStatus {
    pub founded: bool,
    pub tick: Tick,
    /// False under maintenance or closing (authoritative progression
    /// suspended — displayed, never hidden).
    pub phase_active: bool,
    pub worker_healthy: bool,
    pub tier: SyncTier,
    pub pending_publications: usize,
    pub publication: Option<PublicationState>,
    /// The tracked publication's capture tick — the honest pending
    /// provenance (when the unverified state was captured).
    pub publication_capture_tick: Option<u64>,
    /// The last nonblocking-admission refusal (Busy/Stale/…), if any.
    pub last_refusal: Option<SubmitRefusal>,
    /// The last capture failure, if any (a typed surface, displayed).
    pub last_capture_error: Option<String>,
    /// T1-captured consequential deltas awaiting canonical
    /// confirmation (the director ledger's pending lane).
    pub captures_pending: u64,
    /// Applied captures — committed exactly once at reactivations.
    pub captures_applied: u64,
    /// The last canonically confirmed revision (an `Accepted`
    /// publication or a `Confirmed` required confirmation).
    pub confirmed_revision: Option<Hash>,
    /// The last required-confirmation outcome's label.
    pub last_commit: Option<String>,
    pub action: Option<ActionRecord>,
}

/// The borrowed form of [`PersistenceStatus`] — the per-frame overlay
/// reads this instead of cloning the owned snapshot's strings, the
/// tracked publication state, and the action record every frame (the
/// once-per-run summary and the tests keep the owned form).
pub struct PersistenceStatusView<'a> {
    pub founded: bool,
    pub tick: Tick,
    pub phase_active: bool,
    pub worker_healthy: bool,
    pub tier: SyncTier,
    pub pending_publications: usize,
    pub publication: Option<&'a PublicationState>,
    pub publication_capture_tick: Option<u64>,
    pub last_refusal: Option<SubmitRefusal>,
    pub last_capture_error: Option<&'a str>,
    pub captures_pending: u64,
    pub captures_applied: u64,
    pub confirmed_revision: Option<Hash>,
    pub last_commit: Option<&'a str>,
    pub action: Option<&'a ActionRecord>,
}

/// The launch report: what this application start did with the
/// campaign (founded + anchored, or recovered — and from what state).
#[derive(Debug, Clone)]
pub struct LaunchReport {
    pub founded: bool,
    pub database: PathBuf,
    pub journal: PathBuf,
    /// A fresh campaign's recovery-anchor revision (published and
    /// verified at open, so the campaign is recoverable from the
    /// moment it starts).
    pub anchor_revision: Option<Hash>,
    /// A recovered campaign's restored clock (the absolute time
    /// accounting's starting offset).
    pub recovered_at_tick: Option<Tick>,
    /// A recovered campaign's restored stage-4 fingerprint.
    pub recovered_fingerprint: Option<String>,
    /// A recovered campaign's restored stage-4 behavioral-configuration
    /// fingerprint (SIM-05): the authoritative Stage 4 comparison is
    /// state PLUS behavior.
    pub recovered_config_fingerprint: Option<String>,
}

struct TrackedPublication {
    handle: PublicationHandle,
    /// The capture's simulation tick — the pending display's honest
    /// provenance (when the unverified state was captured).
    capture_tick: u64,
    /// The admission instant (S6-C1): the completion-latency
    /// measurement's start — admission-to-observed-completion, the
    /// latency the authority thread actually experiences (queue +
    /// append + fsync + readback), never the worker's interior.
    submitted_at: Instant,
    state: PublicationState,
}

/// The deliberate action's in-progress excursion state.
struct ExcursionState {
    region: usize,
    remaining: u64,
}

/// The application-level finalization outcome (HOLD-1): the preserved
/// application failure (None on normal exit), the graceful close's
/// honest report, and (when evidence collection was enabled) the
/// evidence package's own verdict — combined so the original error
/// stays visible, the close outcome is reported independently, a
/// failed close is never represented as successful, and an incomplete
/// evidence package is a failed run without ever having bypassed the
/// close.
pub struct Finalization {
    pub application_failure: Option<String>,
    pub close: CloseReport,
    /// The evidence collector's verdict (S6-C1) — `None` when the run
    /// collected no evidence (the default).
    pub evidence: Option<EvidenceOutcome>,
}

impl Finalization {
    /// The combined outcome: `Err` iff anything failed — the original
    /// application error first, the close outcome stated
    /// independently, the evidence verdict last; never a success
    /// claim over a failed close or a lost-evidence run.
    pub fn combined(&self) -> Result<(), String> {
        let close_failure = self
            .close
            .failure
            .as_ref()
            .map(|failure| format!("{failure:?}"));
        let base = match (&self.application_failure, close_failure) {
            (None, None) => Ok(()),
            (Some(application), None) => Err(format!(
                "{application}; the graceful close COMPLETED (final {}, checkpoint {}, settled {})",
                self.close
                    .final_revision
                    .map(|revision| revision.to_string())
                    .unwrap_or_else(|| "none".into()),
                self.close.lifecycle_checkpoint,
                self.close.required_settled
            )),
            (None, Some(close)) => Err(format!(
                "the close did not complete: {close} — the campaign remains recoverable from its durable state"
            )),
            (Some(application), Some(close)) => Err(format!(
                "{application}; AND the close did not complete: {close} — the verified evidence stands; \
                 the campaign remains recoverable from its durable state"
            )),
        };
        let evidence_failure = self
            .evidence
            .as_ref()
            .filter(|outcome| !outcome.is_complete())
            .map(|outcome| {
                format!(
                    "the evidence package is incomplete ({} samples, first failure: {})",
                    outcome.total_samples(),
                    outcome.failure.as_deref().unwrap_or("counts mismatched")
                )
            });
        match (base, evidence_failure) {
            (Ok(()), None) => Ok(()),
            (Ok(()), Some(evidence)) => Err(format!(
                "{evidence}; the graceful close COMPLETED independently (final {}, checkpoint {}, settled {})",
                self.close
                    .final_revision
                    .map(|revision| revision.to_string())
                    .unwrap_or_else(|| "none".into()),
                self.close.lifecycle_checkpoint,
                self.close.required_settled
            )),
            (Err(existing), None) => Err(existing),
            (Err(existing), Some(evidence)) => Err(format!("{existing}; AND {evidence}")),
        }
    }

    /// The close's extracted summary (report-safe).
    pub fn close_summary(&self) -> CloseSummary {
        CloseSummary::of(&self.close)
    }
}

/// The graceful close's extracted summary (report-safe: the failure
/// as its display form).
#[derive(Debug, Clone)]
pub struct CloseSummary {
    pub final_revision: Option<Hash>,
    pub final_tier: Option<SyncTier>,
    pub lifecycle_checkpoint: bool,
    pub required_settled: bool,
    pub completions: usize,
    pub failure: Option<String>,
}

impl CloseSummary {
    fn of(report: &CloseReport) -> Self {
        CloseSummary {
            final_revision: report.final_revision,
            final_tier: report.final_tier,
            lifecycle_checkpoint: report.lifecycle_checkpoint,
            required_settled: report.required_settled,
            completions: report.completions.len(),
            failure: report
                .failure
                .as_ref()
                .map(|failure| format!("{failure:?}")),
        }
    }
}

/// The required canonical confirmation outcome's truthful label.
fn commit_label(outcome: &CommitOutcome) -> String {
    match outcome {
        CommitOutcome::Confirmed(receipt) => {
            format!(
                "confirmed {} keys @ {}",
                receipt.keys.len(),
                receipt.revision
            )
        }
        CommitOutcome::NothingPending => "nothing pending".to_string(),
        CommitOutcome::Unknown { revision, .. } => {
            format!("UNKNOWN {revision} (re-drive required)")
        }
        CommitOutcome::StaleParent { observed } => {
            format!("stale parent (observed {observed:?})")
        }
    }
}

/// Builds the demonstration's fresh scenario — exactly the
/// `SimDriver::with_regions` construction (the LOD-enabled workload,
/// the reserved spine, the installed routine chains, the director,
/// and the initial presence application) — shared by the session's
/// fresh-open path and the integration tests' never-persisted twin,
/// so both run byte-identical logical work.
pub fn demo_scenario(
    timing: &SimConfig,
    initial_presence: &[PresenceSample],
) -> Result<(Spine<NpcWorld>, RegionDirector), String> {
    let config = NpcConfig {
        region_lods_enabled: true,
        ..NpcConfig::default()
    };
    let mut spine = Spine::with_reservation(
        NpcWorld::new(config.clone()),
        timing.budget,
        timing.effective_near_reserve(),
    );
    install_initial_schedules(&mut spine, &config);
    let mut director = RegionDirector::new(RegionConfig::default())
        .map_err(|error| format!("the default region configuration: {error:?}"))?;
    director.apply(&mut spine, initial_presence);
    Ok((spine, director))
}

/// The integrated demonstration driver: ONE orchestrated, persisted
/// authoritative session plus the application-owned fixed-step
/// timing (the accumulator and bounded catch-up mirror
/// `SimDriver::advance`; the orchestrated session itself has no
/// accumulator — the caller owns the cadence).
pub struct PersistDemo {
    session: OrchestratedSession,
    timing: SimConfig,
    /// The fixed-step time/debt contract (SIM-01, the project-review
    /// simulation audit) — the SAME `sim::FixedStepClock` the
    /// `SimDriver` owns: the accepted rate, the elapsed-time domain,
    /// the retained debt, the per-call bounded grant, and the
    /// headless accounting. The duplicated narrowed arithmetic this
    /// driver used to carry (its own `period_ns`/`accumulator_ns`
    /// with u32 casts) is gone; each successfully advanced tick is
    /// charged exactly once at its commit boundary inside `run_ticks`.
    clock: FixedStepClock,
    /// The campaign clock at this session's start (0 for a fresh
    /// founding; the recovered clock for a relaunch) — the absolute
    /// time-accounting offset (HOLD-2).
    start_tick: u64,
    /// (X4 F-1, adopted) The rolling per-tick `session.tick` duration
    /// window — the shared `ExactWindowStats` fixed-capacity ring
    /// (E12's landed public helper; the identical nearest-rank
    /// percentile definition, one cached sort per observed sample
    /// instead of clone-and-sort per read). Rolling 600 samples;
    /// never fingerprinted, never an evidence schema field.
    tick_ms_history: ExactWindowStats,
    /// The separately named COMPLETE-boundary measurement (the S6-C4
    /// corrective's instrumentation): the authoritative tick PLUS its
    /// capture-bearing confirmation and action lifecycle — the full
    /// `run_ticks` per-tick work — measured independently of `tick_ms`
    /// (whose existing meaning — the `session.tick` call alone — is
    /// preserved exactly). Rolling 600 samples, percentile-read like
    /// `tick_ms_history` (the same `ExactWindowStats` ring — the X4
    /// F-1 adoption); never fingerprinted, never an evidence
    /// schema field (the confirmation latency already lives in the
    /// persistence evidence family).
    boundary_ms_history: ExactWindowStats,
    /// Complete boundary duration for every tick that changed region LOD.
    region_boundaries: engine_core::timing::TimingSamples,
    /// The FULL-RUN maximum complete-boundary duration and its
    /// campaign tick (the S6-C4 review corrective): unlike the
    /// rolling 600-tick window — whose percentiles lose an early
    /// hitch once ~600 ordinary ticks follow — the full-run maximum
    /// survives to the terminal report (a late-run summary can never
    /// hide an early stall). Never fingerprinted; observational only.
    boundary_max_ms: f64,
    boundary_max_tick: u64,
    /// The presence the next tick boundary consumes — explicit
    /// simulation input, never wall-clock (the graphical loop feeds
    /// the camera; the headless path feeds the fixed demo presence).
    presence: Vec<PresenceSample>,
    founded: bool,
    action: Option<ActionRecord>,
    /// The deliberate action's in-progress excursion (the presence
    /// override while active).
    excursion: Option<ExcursionState>,
    publication: Option<TrackedPublication>,
    last_refusal: Option<SubmitRefusal>,
    last_capture_error: Option<String>,
    last_commit: Option<String>,
    confirmed_revision: Option<Hash>,
    /// The S6-C1 evidence collector (opt-in; `None` by default —
    /// every emission site is guarded by it, so an absent collector
    /// is zero cost and zero behavior change).
    evidence: Option<EvidenceCollector>,
    /// The S6-C3 tick-indexed scenario driver (opt-in; `None` by
    /// default — every hook is guarded, so an absent scenario is zero
    /// cost and zero behavior change).
    scenario: Option<SoakScenario>,
    /// Test-only (the s6_soak late-window determinism seam — see
    /// [`DemoOptions::park_publication_at_tick`]): the scenario tick
    /// whose scripted publication parks the worker inside its append.
    /// (dec2 F-31) The field, the setter, and the arming below exist
    /// only under the test-support feature — the worker's fault
    /// machinery is compiled out of production binaries.
    #[cfg(feature = "test-support")]
    park_publication_at_tick: Option<u64>,
}

impl PersistDemo {
    fn empty(session: OrchestratedSession, timing: SimConfig) -> Self {
        let start_tick = session.clock().as_u64();
        PersistDemo {
            session,
            clock: FixedStepClock::new(timing.tick_rate_hz, timing.max_catchup_per_frame),
            timing,
            start_tick,
            tick_ms_history: ExactWindowStats::with_capacity(600),
            boundary_ms_history: ExactWindowStats::with_capacity(600),
            region_boundaries: engine_core::timing::TimingSamples::default(),
            boundary_max_ms: 0.0,
            boundary_max_tick: 0,
            presence: vec![DEMO_PRESENCE],
            founded: false,
            action: None,
            excursion: None,
            publication: None,
            last_refusal: None,
            last_capture_error: None,
            last_commit: None,
            confirmed_revision: None,
            evidence: None,
            scenario: None,
            #[cfg(feature = "test-support")]
            park_publication_at_tick: None,
        }
    }

    /// Attaches the S6-C3 scenario driver (opt-in): from this point
    /// every executed logical tick first consumes the scenario's
    /// scripted inputs (presence, bursts, action, publication),
    /// applied per tick inside `run_ticks` — never per rendered
    /// frame, so frame cadence cannot change logical behavior.
    pub fn attach_scenario(&mut self, scenario: SoakScenario) {
        self.scenario = Some(scenario);
    }

    /// Test-only (the s6_soak late-window determinism seam — see
    /// [`DemoOptions::park_publication_at_tick`]): the scenario tick
    /// whose scripted publication parks the worker inside its append.
    /// (dec2 F-31) Test-support only, like the field it sets.
    #[cfg(feature = "test-support")]
    #[doc(hidden)]
    pub fn park_publication_at(&mut self, tick: u64) {
        self.park_publication_at_tick = Some(tick);
    }

    /// The attached scenario driver (read-only; `None` when no
    /// scenario runs).
    pub fn scenario(&self) -> Option<&SoakScenario> {
        self.scenario.as_ref()
    }

    /// The attached scenario driver (mutable — the runner's
    /// measurement-origin and checkpoint interactions).
    pub fn scenario_mut(&mut self) -> Option<&mut SoakScenario> {
        self.scenario.as_mut()
    }

    /// S6-C3 §6: the bounded post-soak stabilization drain — the
    /// ALREADY-ACCRUED fixed-step debt settled through the accepted
    /// tick path with NO additional wall-time accrual
    /// (`advance(Duration::ZERO)` — the pinned no-new-time drain
    /// primitive), under a separately configurable bounded deadline.
    /// A debt that cannot drain by the deadline is reported honestly
    /// (`completed == false`, the remainder in `outstanding_after`)
    /// — never silently discarded, never a manufactured success; a
    /// refusing tick surfaces as `refused` (the caller routes it
    /// through the single finalization site like every application
    /// failure).
    pub fn drain_bounded(&mut self, deadline_secs: u64) -> SoakDrain {
        let deadline = Duration::from_secs(deadline_secs);
        let drain_start = Instant::now();
        let outstanding_before = self.outstanding_ticks();
        let mut completed = true;
        let mut refused = None;
        while self.outstanding_ticks() > 0 {
            if drain_start.elapsed() >= deadline {
                completed = false;
                break;
            }
            if let Err(error) = self.advance(Duration::ZERO) {
                completed = false;
                refused = Some(format!("the drain's authoritative tick refused: {error:?}"));
                break;
            }
        }
        let time_accounting_holds =
            self.ticks_due_total() == self.session.clock().as_u64() + self.outstanding_ticks();
        let outstanding_after = self.outstanding_ticks();
        SoakDrain {
            deadline_secs,
            drain_ms: drain_start.elapsed().as_secs_f64() * 1000.0,
            outstanding_before,
            executed_ticks: outstanding_before.saturating_sub(outstanding_after),
            outstanding_after,
            completed,
            time_accounting_holds,
            refused,
        }
    }

    /// Opens or recovers the campaign at `campaign_dir` (behavior *A*).
    /// An unfounded database founds a fresh campaign and immediately
    /// publishes the verified recovery anchor; a founded database
    /// recovers from the durable state alone. Corrupt, divergent, or
    /// unverifiable state fails closed with the typed diagnostic —
    /// never an overwrite, never a replacement campaign.
    pub fn open_or_recover(
        campaign_dir: &Path,
        timing: SimConfig,
    ) -> Result<(Self, LaunchReport), String> {
        std::fs::create_dir_all(campaign_dir).map_err(|error| {
            format!(
                "create the campaign directory {}: {error}",
                campaign_dir.display()
            )
        })?;
        let paths = CampaignPaths::new(campaign_dir);
        let location = StoreLocation::Database(paths.database.clone());
        let mut store = SessionStore::open(&location).map_err(|error| {
            format!(
                "open the campaign store {}: {error} — refusing to touch the durable state",
                location.display_path()
            )
        })?;
        let head = store.head().map_err(|error| {
            format!(
                "read the campaign head {}: {error} — refusing to touch the durable state",
                location.display_path()
            )
        })?;
        if head.is_some() {
            // An existing campaign: recover from the durable state.
            drop(store);
            let session = OrchestratedSession::recover(&location, &paths.journal, CAMPAIGN_ID)
                .map_err(|error| {
                    format!(
                        "recover the campaign at {}: {error:?} — the durable state is untouched",
                        location.display_path()
                    )
                })?;
            let report = LaunchReport {
                founded: false,
                database: paths.database,
                journal: paths.journal,
                anchor_revision: None,
                recovered_at_tick: Some(session.clock()),
                recovered_fingerprint: Some(stage4_state_fingerprint_hex(
                    session.spine(),
                    session.director(),
                )),
                recovered_config_fingerprint: Some(stage4_config_fingerprint_hex(
                    session.spine(),
                    session.director(),
                )),
            };
            let mut demo = Self::empty(session, timing);
            demo.presence = vec![DEMO_PRESENCE];
            Ok((demo, report))
        } else {
            // A fresh campaign: found (the pre-worker discipline), build
            // the scenario, open the orchestrated session, and publish
            // the verified recovery anchor so the campaign is
            // recoverable from the moment it starts.
            store
                .append(
                    &RevisionRecord::founding(AuthorityMode::Standalone, CAMPAIGN_ID, 0),
                    &[],
                    None,
                )
                .map_err(|error| format!("found the campaign: {error}"))?;
            drop(store);
            let presence = vec![DEMO_PRESENCE];
            let (spine, director) = demo_scenario(&timing, &presence)?;
            let journal = T1Journal::open(&paths.journal).map_err(|error| {
                format!(
                    "open the campaign journal {}: {error}",
                    paths.journal.display()
                )
            })?;
            let mut session =
                OrchestratedSession::open(spine, director, &location, journal, CAMPAIGN_ID)
                    .map_err(|error| format!("open the orchestrated session: {error:?}"))?;
            let capture = session
                .capture_snapshot()
                .map_err(|error| format!("capture the recovery anchor: {error:?}"))?;
            let handle = session
                .submit_publication(capture)
                .map_err(|refusal| format!("submit the recovery anchor: {refusal:?}"))?;
            let anchor = match session.wait_publication(handle) {
                Some(PublicationOutcome::Accepted { revision, .. }) => revision,
                other => {
                    return Err(format!(
                        "the recovery anchor did not verify: {other:?} — the campaign is not recoverable; refusing to run"
                    ));
                }
            };
            let report = LaunchReport {
                founded: true,
                database: paths.database,
                journal: paths.journal,
                anchor_revision: Some(anchor),
                recovered_at_tick: None,
                recovered_fingerprint: None,
                recovered_config_fingerprint: None,
            };
            let mut demo = Self::empty(session, timing);
            demo.founded = true;
            demo.presence = presence;
            Ok((demo, report))
        }
    }

    /// Sets the presence the next tick boundary consumes (explicit
    /// simulation input — the graphical loop feeds the camera here;
    /// the deliberate action's excursion overrides it while active).
    pub fn set_presence(&mut self, presence: Vec<PresenceSample>) {
        self.presence = presence;
    }

    /// The single-sample form of [`Self::set_presence`] — the common
    /// graphical-loop case (one live camera per frame) reuses the
    /// retained vector's capacity instead of allocating a fresh
    /// one-element `Vec` every frame.
    pub fn set_presence_sample(&mut self, sample: PresenceSample) {
        self.presence.clear();
        self.presence.push(sample);
    }

    /// The demonstration's fixed-step timing configuration.
    pub fn config(&self) -> SimConfig {
        self.timing
    }

    /// Read-only access to the one authoritative session.
    pub fn session(&self) -> &OrchestratedSession {
        &self.session
    }

    /// Attaches the S6-C1 evidence collector. The loops create it
    /// BEFORE the campaign opens (so recovery is timed), then hand it
    /// here; every emission site afterwards is guarded by it.
    pub fn attach_evidence(&mut self, collector: EvidenceCollector) {
        self.evidence = Some(collector);
    }

    /// Emits any pre-open transition entries (S6-C1 HOLD-4): the
    /// scenario construction's founding demotions are real
    /// transitions at boundary tick 0 — emitted before the first
    /// tick's drain so the log never mixes founding work into a
    /// tick's records.
    pub fn emit_founding_transitions(&mut self) {
        let Some(ev) = self.evidence.as_ref() else {
            return;
        };
        for entry in self.session.take_transition_evidence() {
            ev.produce(EvidenceRecord::Region(RegionSample {
                tick: entry.tick.as_u64(),
                wall_offset_ms: ev.wall_offset_ms(),
                region: u64::from(entry.region as u16),
                from_level: lod_ordinal(entry.from),
                to_level: lod_ordinal(entry.to),
                applied: entry.applied,
                kind: entry.kind,
                scope: entry.scope,
                duration_ms: entry.duration_ms,
            }));
        }
    }

    /// The attached evidence collector, when collection is enabled.
    pub fn evidence(&self) -> Option<&EvidenceCollector> {
        self.evidence.as_ref()
    }

    /// The campaign clock at this session's start (the absolute
    /// time-accounting offset — 0 for a fresh founding, the recovered
    /// clock for a relaunch).
    pub fn start_tick(&self) -> u64 {
        self.start_tick
    }

    /// Accrued due-but-unexecuted ticks right now (retained
    /// obligation — reported, never discarded) — u64 (SIM-01):
    /// exact across the whole tick-rate range, never a wrapped u32.
    pub fn outstanding_ticks(&self) -> u64 {
        self.clock.outstanding()
    }

    /// The session-relative ticks due (this process only — the
    /// advanced-time and headless executions). Saturating only
    /// beyond the documented u64 domain (the `SimDriver`/player
    /// precedent — never a wrap).
    pub fn session_ticks_due(&self) -> u64 {
        self.clock.ticks_due_total()
    }

    /// The ABSOLUTE campaign ticks due since founding (HOLD-2): the
    /// recovered starting clock plus this session's due ticks — so
    /// `ticks_due_total == campaign clock + outstanding` holds for a
    /// founded campaign, a recovered campaign, a recovered campaign
    /// with retained catch-up obligations, and a long or stalled
    /// graphical frame alike (the no-discard invariant across
    /// sessions, never a false equation).
    pub fn ticks_due_total(&self) -> u64 {
        self.start_tick.saturating_add(self.session_ticks_due())
    }

    /// Advances the authoritative session by elapsed monotonic time —
    /// the `SimDriver::advance` discipline through the same
    /// `sim::FixedStepClock` contract (SIM-01): wide due counts, the
    /// grant capped in the wide type before its u32 conversion,
    /// elapsed time beyond the supported domain clamped and reported.
    /// The debt settlement is PER TICK at each tick's commit boundary
    /// inside `run_ticks` — a mid-batch failure can no longer leave
    /// the batch's earlier successful ticks in the clock AND in the
    /// accrued debt (the double-charge shape the audit witnessed).
    pub fn advance(&mut self, elapsed: Duration) -> Result<DemoStep, TransitionError> {
        let step = self.clock.advance_ns(elapsed.as_nanos());
        self.run_ticks(step.granted, true)?;
        Ok(DemoStep {
            executed_ticks: step.granted,
            outstanding_ticks: self.clock.outstanding(),
            campaign_tick: self.session.clock(),
            domain_clamped: step.domain_clamped,
        })
    }

    /// Runs exactly `ticks` fixed ticks — the headless deterministic
    /// path (no real-time input at all; these ticks never settle
    /// accrued time debt). The full u64 width is consumed in
    /// u32-bounded chunks (SIM-01: the old `ticks as u32` narrowing
    /// executed zero ticks for a 2³² request), and each tick's
    /// headless accounting is charged at its commit boundary inside
    /// `run_ticks` — exactly once per successfully advanced tick.
    pub fn run_headless(&mut self, ticks: u64) -> Result<(), TransitionError> {
        let mut remaining = ticks;
        while remaining > 0 {
            let chunk = remaining.min(u64::from(u32::MAX)) as u32;
            self.run_ticks(chunk, false)?;
            remaining -= u64::from(chunk);
        }
        Ok(())
    }

    fn run_ticks(&mut self, ticks: u32, settles_debt: bool) -> Result<(), TransitionError> {
        // The fixed-step debt observable at the batch boundary (S6-C1):
        // the accumulator's due count as this batch begins. Per-tick
        // samples report it decrementing as the batch executes; the
        // headless path's free ticks never settle accrued debt.
        // SIM-01: the wide count — the per-tick settlement below keeps
        // it exact even when a later tick in the batch fails.
        let due_now = self.clock.outstanding();
        for index in 0..ticks {
            // S6-C3: the tick-indexed scenario hook — every scripted
            // input is computed and applied per LOGICAL tick (never
            // per rendered frame): the scripted presence replaces the
            // frame-sampled camera for this tick; the scheduled bursts
            // go through the accepted `schedule_event` boundary with
            // `due = the upcoming campaign tick + the scripted
            // offset` (never a late arrival by construction); the
            // scripted action and publication fire through the
            // accepted lifecycles. The excursion antipode below still
            // overrides the scripted presence while an action's
            // excursion is active.
            if let Some(step) = self.scenario.as_mut().map(|scenario| scenario.step()) {
                // The scripted presence replaces the frame-sampled
                // camera for this tick — through the retained-capacity
                // single-sample form (no fresh Vec per scripted tick).
                self.set_presence_sample(step.presence);
                let upcoming = self.session.clock().as_u64() + 1;
                for burst in step.bursts {
                    let spec = EventSpec::new(
                        EventClass::new(burst.region),
                        Schedule::AtLogicalTime {
                            due: Tick(upcoming + burst.due_offset),
                        },
                        burst_payload(burst.cohort, burst.index),
                    )
                    .in_field(burst.field);
                    let result = self.session.schedule_event(spec);
                    if let Some(scenario) = self.scenario.as_mut() {
                        scenario.record_scheduled(burst.cohort, burst.index, result);
                    }
                }
                if step.fire_action {
                    let observed = match self.excursion() {
                        Ok(record) => (true, record.describe(), record.started_at),
                        Err(message) => (false, message, 0),
                    };
                    if let Some(scenario) = self.scenario.as_mut() {
                        scenario.record_action(
                            step.scenario_tick,
                            observed.0,
                            observed.1,
                            observed.2,
                        );
                    }
                }
                if step.fire_publication {
                    // Test-only (the s6_soak late-window determinism
                    // seam — DemoOptions::park_publication_at_tick):
                    // arm the worker's append park BEFORE this
                    // publication's append is submitted, so the job
                    // the worker next dispatches parks INSIDE its
                    // dispatch (past the poison and cancellation
                    // boundaries, before any store execution) — the
                    // publication admitted and started, nothing of
                    // its transaction durable. The five ticks to the
                    // paired hard exit provably need no blocking
                    // worker dependency (the original test's own
                    // passing state held the worker busy inside this
                    // same append for the whole window — the fsync
                    // always outlasted the pure-sim ticks), so the
                    // parked case cannot deadlock: the exit kills
                    // the parked worker with the process.
                    // (dec2 F-31) The arming is test-support only;
                    // the machinery it arms is compiled out of
                    // production binaries (a default build REFUSES
                    // the flag before the campaign opens — see
                    // run_persist_demo_headless).
                    #[cfg(feature = "test-support")]
                    if self.park_publication_at_tick == Some(step.scenario_tick) {
                        self.session
                            .fault_control()
                            .set(crate::worker::WorkerFault::ParkExecutingAppend);
                    }
                    self.publish();
                    if let Some(scenario) = self.scenario.as_mut() {
                        scenario.record_publication(step.scenario_tick);
                    }
                }
            }
            // The effective presence: the deliberate action's excursion
            // override while active (the region held at its antipode),
            // the caller's presence otherwise. Computed BEFORE the
            // excursion state advances (the tick consumes this
            // presence).
            let antipode = match &self.excursion {
                Some(excursion) if excursion.remaining > 0 => Some(region_antipode(
                    self.session.director().config(),
                    excursion.region,
                )),
                _ => None,
            };
            let during_excursion = antipode.is_some();
            let excursion_target = self.excursion.as_ref().map(|excursion| excursion.region);
            // SLICE-13: the tick consumes the presence BY REFERENCE —
            // the rare excursion branch passes its single sample
            // (slice::from_ref), the common branch passes the live
            // presence without the per-tick whole-set clone this
            // replaced. The slice CONTENT is identical on both arms
            // (the same samples the cloned Vec carried), so the
            // simulation inputs — and every output downstream — are
            // bit-identical.
            let start = Instant::now();
            let report = match antipode {
                Some(sample) => self.session.tick(std::slice::from_ref(&sample))?,
                None => self.session.tick(&self.presence)?,
            };
            // SIM-01 (the project-review simulation audit): this tick
            // COMMITTED — `session.tick` returned Ok, the campaign
            // clock advanced — so its time accounting is charged HERE,
            // exactly once, at the commit boundary. The old
            // batch-level settlement (after every fallible tick
            // returned) left this tick in the clock AND in the accrued
            // debt whenever a LATER tick in the same batch failed; the
            // post-failure drain then re-executed it as a phantom
            // tick and the clock ran past `ticks_due_total`.
            if settles_debt {
                self.clock.settle_one();
            } else {
                self.clock.charge_headless_tick();
            }
            let tick_ms = start.elapsed().as_secs_f64() * 1000.0;
            // (X4 F-1) The ring bounds itself — no manual drain.
            self.tick_ms_history.push(tick_ms);
            // The COMPLETE-boundary sample (the S6-C4 instrumentation):
            // the same `start`, elapsed AFTER the confirmation and the
            // action lifecycle — the full per-tick `run_ticks` work,
            // including any capture-bearing canonical confirmation
            // that `tick_ms` alone structurally excludes. Recorded
            // when the loop body reaches the emission point below.
            // The excursion state advances AFTER the tick consumed its
            // presence: the far window counts down, and the first
            // post-excursion tick (the live presence again — the
            // reactivation) clears it.
            let clear_excursion = match &mut self.excursion {
                Some(excursion) if excursion.remaining > 0 => {
                    excursion.remaining -= 1;
                    false
                }
                Some(_) => true,
                None => false,
            };
            if clear_excursion {
                self.excursion = None;
            }
            // The target's ACTUAL capture-bearing transition (HOLD-3):
            // the attribution gate — only a deactivation OF THE TARGET
            // during the excursion attributes the confirmation that
            // follows; any other regional transition is background
            // work the action never claims.
            let target_deactivated = during_excursion
                && excursion_target.is_some_and(|region| {
                    report.regions_transitioned.contains(&region)
                        && self.session.region_level(region) == LodLevel::Dormant
                });
            let transitioned = !report.regions_transitioned.is_empty();
            if transitioned {
                // A capture-bearing boundary occurred: drive the
                // required canonical confirmation (the tests'
                // discipline — T1 durability precedes it, and the
                // outcome label lands in the overlay).
                let commit_start = Instant::now();
                let outcome = self.session.commit_canonical()?;
                let confirmation_ms = commit_start.elapsed().as_secs_f64() * 1000.0;
                let label = commit_label(&outcome);
                let revision = if let CommitOutcome::Confirmed(receipt) = &outcome {
                    self.confirmed_revision = Some(receipt.revision);
                    Some(receipt.revision.to_string())
                } else {
                    None
                };
                self.emit_persistence(
                    PersistenceKind::Confirmation,
                    Some(confirmation_ms),
                    label.clone(),
                    revision,
                );
                self.last_commit = Some(label);
                if target_deactivated {
                    self.attribute_action_confirmation(&outcome);
                }
            }
            self.refresh_action();
            // S6-C3 C3-F3C: the action lifecycle's terminal outcome,
            // matched to its scripted attempt through `started_at` —
            // only the APPLIED-with-credits completion counts
            // complete (a pending, refused, awaiting, or zero-capture
            // action is recorded honestly and never passes the
            // workload gate).
            let action_terminal = self.action.as_ref().and_then(|action| {
                if !action.phase.is_terminal() {
                    return None;
                }
                let applied = matches!(action.phase, ActionPhase::Applied { .. });
                Some((action.started_at, applied, action.describe()))
            });
            if let Some((started_at, applied, outcome)) = action_terminal
                && let Some(scenario) = self.scenario.as_mut()
            {
                scenario.complete_action(started_at, applied, outcome);
            }
            self.emit_tick_evidence(tick_ms, &report, index, due_now, settles_debt);
            // S6-C3 C3-F1: the controlled light checkpoint, captured
            // ONLY AFTER the boundary tick has actually executed (and
            // its confirmation and action lifecycle processed) — the
            // recorded state is the state AFTER precisely N intended
            // logical ticks, with the actual campaign clock, scenario
            // tick, and fixed-step debt at that boundary, so a failed
            // authoritative tick (the `?` above) can never be
            // represented as a completed checkpoint. The O(1)
            // whole-campaign conservation identity plus the
            // per-cohort live states (the full ledger scan belongs to
            // finalization, never the per-tick path).
            if self
                .scenario
                .as_ref()
                .is_some_and(|scenario| scenario.id().is_checkpoint(report.tick.as_u64()))
            {
                let debt_now = if settles_debt {
                    // SIM-01: the per-tick settlement above keeps this
                    // exactly `due_now − (index + 1)`; computed wide.
                    due_now
                        .saturating_sub(u64::from(index) + 1)
                        .min(u64::from(u32::MAX)) as u32
                } else {
                    // The headless path never settles accrued debt.
                    // X2 coordination note: the checkpoint's debt
                    // observable stays u32 (the evidence schema's
                    // field); the wide count saturates at the schema
                    // boundary — in-domain values are unchanged.
                    self.clock.outstanding().min(u64::from(u32::MAX)) as u32
                };
                let checkpoint = self
                    .scenario
                    .as_ref()
                    .map(|scenario| scenario.checkpoint(&self.session, debt_now, false));
                if let (Some(scenario), Some(checkpoint)) = (&mut self.scenario, checkpoint) {
                    scenario.record_checkpoint(checkpoint);
                }
            }
            // The COMPLETE-boundary sample (the S6-C4 instrumentation):
            // elapsed from the same `start` as `tick_ms`, but AFTER
            // the confirmation, the action lifecycle, and the
            // checkpoint observation — the full per-tick work, with
            // any capture-bearing canonical confirmation included that
            // `tick_ms` (the `session.tick` call alone, its existing
            // meaning preserved) structurally excludes.
            let boundary_duration = start.elapsed();
            if transitioned {
                self.region_boundaries.record(boundary_duration);
            }
            let boundary_ms = boundary_duration.as_secs_f64() * 1000.0;
            // (X4 F-1) The ring bounds itself — no manual drain.
            self.boundary_ms_history.push(boundary_ms);
            if boundary_ms > self.boundary_max_ms {
                self.boundary_max_ms = boundary_ms;
                self.boundary_max_tick = report.tick.as_u64();
            }
        }
        Ok(())
    }

    /// S6-C1 (observational, never on the logical path): the per-tick
    /// evidence — the spine/lane counter snapshots, the tick's
    /// duration, the fixed-step debt, and the per-transition region
    /// records drained from the director's evidence log (each with
    /// its own duration, kind, and boundary scope — the HOLD-4
    /// correction: never a tick aggregate, never an install phase
    /// mislabeled as a full crossing).
    fn emit_tick_evidence(
        &mut self,
        tick_ms: f64,
        report: &crate::orchestration::TickReport,
        index: u32,
        due_now: u64,
        settles_debt: bool,
    ) {
        let Some(ev) = self.evidence.as_ref() else {
            return;
        };
        let spine = self.session.spine();
        let stats = spine.stats();
        let totals = spine.lane_totals();
        let outstanding = if settles_debt {
            due_now.saturating_sub(u64::from(index) + 1)
        } else {
            due_now
        };
        let tick = report.tick.as_u64();
        ev.produce(EvidenceRecord::Tick(TickSample {
            tick,
            wall_offset_ms: ev.wall_offset_ms(),
            tick_ms,
            ticks_due_total: self.ticks_due_total(),
            // X2 coordination note (SIM-01): the evidence schema's
            // u32 field saturates at the boundary — the driver's own
            // accounting above stays wide; in-domain values are
            // byte-identical.
            outstanding_ticks: outstanding.min(u64::from(u32::MAX)) as u32,
            executed: stats.executed,
            scheduled: stats.scheduled,
            late_arrivals: stats.late_arrivals,
            late_executions: stats.late_executions,
            blocked_transitions: stats.blocked_transitions,
            invalid_dropped: stats.invalid_dropped,
            budget_exhausted_ticks: stats.budget_exhausted_ticks,
            near_pending: spine.near_pending_count() as u32,
            far_pending: spine.far_pending_count() as u32,
            blocked: spine.blocked_count() as u32,
            held: spine.held_count() as u32,
            near_executed_total: totals.near_executed,
            far_executed_total: totals.far_executed,
            near_backlogged_ticks: totals.near_backlogged_ticks,
            far_backlogged_ticks: totals.far_backlogged_ticks,
            processed_through: spine.processed_through().map(|tick| tick.as_u64()),
            max_executed_due: spine.max_executed_due().map(|tick| tick.as_u64()),
            transitioned_regions: report
                .regions_transitioned
                .iter()
                .map(|region| u64::from(*region as u16))
                .collect(),
        }));
        // The drained per-transition records: this tick's transitions
        // with their individual durations and scopes (the drain is
        // the evidence path's only surface over the director's log; a
        // session that errors mid-tick leaves that tick's entries in
        // the bounded log — an errored run never carries them).
        for entry in self.session.take_transition_evidence() {
            ev.produce(EvidenceRecord::Region(RegionSample {
                tick: entry.tick.as_u64(),
                wall_offset_ms: ev.wall_offset_ms(),
                region: u64::from(entry.region as u16),
                from_level: lod_ordinal(entry.from),
                to_level: lod_ordinal(entry.to),
                applied: entry.applied,
                kind: entry.kind,
                scope: entry.scope,
                duration_ms: entry.duration_ms,
            }));
        }
    }

    /// S6-C1 (observational): one application-boundary persistence
    /// record — the latency families stay separate (capture,
    /// admission, busy, completion, confirmation, close, recovery),
    /// never conflated.
    fn emit_persistence(
        &self,
        kind: PersistenceKind,
        latency_ms: Option<f64>,
        outcome: String,
        revision: Option<String>,
    ) {
        let Some(ev) = self.evidence.as_ref() else {
            return;
        };
        ev.produce(EvidenceRecord::Persistence(PersistenceSample {
            kind,
            wall_offset_ms: ev.wall_offset_ms(),
            tick: self.session.clock().as_u64(),
            latency_ms,
            outcome,
            revision,
        }));
    }

    /// HOLD-3: attribute the action's confirmation to the TARGET's
    /// actual captured identities only. The receipt is filtered
    /// against the target's expected consequence ids (its region,
    /// the deactivation's episode, its NPCs) — unrelated same-ticket
    /// regional captures are never claimed; an empty-capture target
    /// completes honestly as a no-op regardless of the receipt.
    fn attribute_action_confirmation(&mut self, outcome: &CommitOutcome) {
        let Some(action) = &self.action else { return };
        if !matches!(action.phase, ActionPhase::Excursion) {
            return;
        }
        let region = action.region;
        let captured_delta = action.captured_delta;
        if captured_delta == 0 {
            // The target's deactivation captured nothing: journals
            // nothing by the accepted rule — completed as an honest
            // no-op (the observed, unchanged credits); the
            // same-ticket receipt (other regions' captures) is NEVER
            // attributed.
            let credits_after = region_credit_sum(self.session.spine().world(), region);
            if let Some(action) = self.action.as_mut() {
                action.phase = ActionPhase::ZeroCapture;
                action.credits_after = Some(credits_after);
            }
            return;
        }
        let episode = self.session.director().states()[region].episode;
        let expected: HashSet<ConsequenceId> = (0..NPC_COUNT)
            .filter(|npc| npc % REGION_COUNT == region)
            .map(|npc| ConsequenceId::new(region as u32, episode, npc as u32))
            .collect();
        let phase = match outcome {
            CommitOutcome::Confirmed(receipt) => {
                let keys = receipt
                    .keys
                    .iter()
                    .copied()
                    .filter(|key| expected.contains(key))
                    .count();
                if keys > 0 {
                    ActionPhase::AwaitingReactivation {
                        keys,
                        revision: receipt.revision,
                    }
                } else {
                    ActionPhase::Incomplete {
                        reason: "the confirmed batch carried no identities for the target region"
                            .into(),
                    }
                }
            }
            CommitOutcome::Unknown { revision, .. } => ActionPhase::Incomplete {
                reason: format!(
                    "the target's confirmation is UNKNOWN ({revision}) — never interpreted as confirmed"
                ),
            },
            CommitOutcome::StaleParent { observed } => ActionPhase::Incomplete {
                reason: format!("the target's confirmation hit a stale parent ({observed:?})"),
            },
            CommitOutcome::NothingPending => ActionPhase::Incomplete {
                reason: "nothing pending at the target's capture-bearing boundary — \
                         the capture did not journal as expected"
                    .into(),
            },
        };
        if let Some(action) = self.action.as_mut() {
            action.phase = phase;
        }
    }

    /// THE deliberate player action (behavior *C*): starts a bounded
    /// presence excursion on the region the presence stands in — the
    /// region is driven through the accepted consequence lifecycle
    /// (durable deactivation with its NPCs' uncommitted signals
    /// captured under T1, the required canonical confirmation, and
    /// the reactivation applying the captures as exactly-once
    /// credits). No new event is injected; the effect flows entirely
    /// through the existing consequence mechanism.
    ///
    /// The admission rule (the overlapping-action corrective): ONE
    /// deliberate action at a time — a press during an active
    /// excursion, or while the previous action's captured
    /// consequences still await their target's reactivation, is
    /// refused WITHOUT changing the active action's target or
    /// attribution.
    pub fn excursion(&mut self) -> Result<ActionRecord, String> {
        if !self.session.healthy() {
            return Err(
                "the persistence worker is down — the action refuses (fail closed)".to_string(),
            );
        }
        if self.excursion.is_some() {
            return Err(
                "an excursion is already active — one deliberate action at a time \
                 (the press is refused without changing the active action's target or state)"
                    .to_string(),
            );
        }
        if let Some(action) = &self.action
            && !action.phase.is_terminal()
        {
            return Err(
                "the previous action has not settled — its captured consequences await \
                 the target's reactivation; one deliberate action at a time"
                    .to_string(),
            );
        }
        let region = nearest_region(
            self.session.director().config(),
            self.presence.first().unwrap_or(&DEMO_PRESENCE),
        );
        let (captured_delta, credits_before) = {
            let world = self.session.spine().world();
            (
                region_signal_sum(world, region),
                region_credit_sum(world, region),
            )
        };
        let record = ActionRecord {
            region,
            started_at: self.session.clock().as_u64(),
            excursion_ticks: EXCURSION_TICKS,
            captured_delta,
            credits_before,
            phase: ActionPhase::Excursion,
            credits_after: None,
        };
        self.excursion = Some(ExcursionState {
            region,
            remaining: EXCURSION_TICKS,
        });
        self.action = Some(record.clone());
        Ok(record)
    }

    /// The tracked action record (read-only).
    pub fn action(&self) -> Option<&ActionRecord> {
        self.action.as_ref()
    }

    fn refresh_action(&mut self) {
        let Some(action) = self.action.as_ref() else {
            return;
        };
        // The decision is computed read-only first (the two-phase
        // borrow discipline); the mutation applies it below.
        enum Decision {
            None,
            ZeroCapture {
                credits_after: u64,
            },
            Applied {
                keys: usize,
                revision: Hash,
                credits_now: u64,
            },
            Incomplete {
                reason: String,
            },
        }
        let decision = match &action.phase {
            ActionPhase::Excursion => {
                if self.excursion.is_some() {
                    // Still running — nothing to observe yet.
                    Decision::None
                } else {
                    // The excursion returned without the target's
                    // deactivation (e.g., the target was already
                    // dormant): nothing was captured — an honest no-op
                    // with the observed (unchanged) credits.
                    Decision::ZeroCapture {
                        credits_after: region_credit_sum(
                            self.session.spine().world(),
                            action.region,
                        ),
                    }
                }
            }
            ActionPhase::AwaitingReactivation { keys, revision } => {
                // Completed credit application ONLY after the target
                // actually reactivated AND the applied change matched
                // the captured delta — verified, never assumed; while
                // the target stays dormant the state is honestly
                // pending.
                if self.session.region_level(action.region) == LodLevel::Dormant {
                    Decision::None
                } else {
                    let credits_now =
                        region_credit_sum(self.session.spine().world(), action.region);
                    let applied = credits_now.saturating_sub(action.credits_before);
                    if applied == action.captured_delta {
                        Decision::Applied {
                            keys: *keys,
                            revision: *revision,
                            credits_now,
                        }
                    } else {
                        Decision::Incomplete {
                            reason: format!(
                                "the applied credit change ({applied}) did not match the \
                                 captured delta ({})",
                                action.captured_delta
                            ),
                        }
                    }
                }
            }
            ActionPhase::ZeroCapture
            | ActionPhase::Applied { .. }
            | ActionPhase::Incomplete { .. } => Decision::None,
        };
        match decision {
            Decision::None => {}
            Decision::ZeroCapture { credits_after } => {
                if let Some(action) = self.action.as_mut() {
                    action.phase = ActionPhase::ZeroCapture;
                    action.credits_after = Some(credits_after);
                }
            }
            Decision::Applied {
                keys,
                revision,
                credits_now,
            } => {
                if let Some(action) = self.action.as_mut() {
                    action.phase = ActionPhase::Applied { keys, revision };
                    action.credits_after = Some(credits_now);
                }
                // The action's consequence is confirmed through the
                // required canonical confirmation (the receipt);
                // publish the snapshot (optional, nonblocking) so the
                // world state's own canonical representation also
                // proceeds — the overlay polls it.
                self.publish();
            }
            Decision::Incomplete { reason } => {
                if let Some(action) = self.action.as_mut() {
                    action.phase = ActionPhase::Incomplete { reason };
                }
            }
        }
    }

    /// Captures and submits one optional snapshot publication
    /// (nonblocking admission — a refusal is recorded truthfully and
    /// never an error; the close's required final snapshot guarantees
    /// durability regardless).
    pub fn publish(&mut self) {
        let capture_start = Instant::now();
        let capture = match self.session.capture_snapshot() {
            Ok(capture) => capture,
            Err(error) => {
                let message = format!("capture refused: {error:?}");
                self.emit_persistence(
                    PersistenceKind::Capture,
                    Some(capture_start.elapsed().as_secs_f64() * 1000.0),
                    message.clone(),
                    None,
                );
                self.last_capture_error = Some(message);
                return;
            }
        };
        self.emit_persistence(
            PersistenceKind::Capture,
            Some(capture_start.elapsed().as_secs_f64() * 1000.0),
            "captured".into(),
            None,
        );
        let candidate = capture.content_identity();
        let capture_tick = capture.tick();
        let submit_start = Instant::now();
        match self.session.submit_publication(capture) {
            Ok(handle) => {
                self.emit_persistence(
                    PersistenceKind::Admission,
                    Some(submit_start.elapsed().as_secs_f64() * 1000.0),
                    "admitted".into(),
                    None,
                );
                self.publication = Some(TrackedPublication {
                    handle,
                    capture_tick,
                    submitted_at: Instant::now(),
                    state: PublicationState::Pending { candidate },
                });
                self.last_refusal = None;
            }
            Err(refusal) => {
                self.emit_persistence(
                    PersistenceKind::Busy,
                    Some(submit_start.elapsed().as_secs_f64() * 1000.0),
                    format!("{refusal:?}"),
                    None,
                );
                self.last_refusal = Some(refusal);
            }
        }
    }

    fn pending_handle(&self) -> Option<PublicationHandle> {
        let tracked = self.publication.as_ref()?;
        tracked.state.is_pending().then_some(tracked.handle)
    }

    /// Polls the tracked publication (nonblocking) — the truthful
    /// outcome lands in the status.
    pub fn poll(&mut self) {
        let Some(handle) = self.pending_handle() else {
            return;
        };
        if let Some(outcome) = self.session.poll_publication(handle) {
            self.record_outcome(outcome);
        }
    }

    /// Waits for the tracked publication's completion (blocking — the
    /// headless paths).
    pub fn wait_current(&mut self) {
        let Some(handle) = self.pending_handle() else {
            return;
        };
        if let Some(outcome) = self.session.wait_publication(handle) {
            self.record_outcome(outcome);
        }
    }

    fn record_outcome(&mut self, outcome: PublicationOutcome) {
        // S6-C1: the completion latency — admission (the tracked
        // publication's `submitted_at`) to this observed terminal
        // state, the latency the authority thread actually
        // experiences (queue + append + fsync + readback).
        let completion_latency_ms = self
            .publication
            .as_ref()
            .map(|tracked| tracked.submitted_at.elapsed().as_secs_f64() * 1000.0);
        let state = match outcome {
            PublicationOutcome::Accepted { revision, tier } => {
                self.confirmed_revision = Some(revision);
                PublicationState::Accepted { revision, tier }
            }
            PublicationOutcome::Stale { revision, observed } => {
                PublicationState::Stale { revision, observed }
            }
            PublicationOutcome::Unknown { revision, reason } => {
                PublicationState::Unknown { revision, reason }
            }
            PublicationOutcome::Failed { error, .. } => PublicationState::Failed {
                detail: error.to_string(),
            },
            PublicationOutcome::Canceled { revision } => PublicationState::Canceled { revision },
        };
        let label = state.label();
        let revision = match &state {
            PublicationState::Accepted { revision, .. }
            | PublicationState::Stale { revision, .. }
            | PublicationState::Unknown { revision, .. }
            | PublicationState::Canceled { revision } => Some(revision.to_string()),
            _ => None,
        };
        if let Some(tracked) = self.publication.as_mut() {
            tracked.state = state;
        }
        self.emit_persistence(
            PersistenceKind::Completion,
            completion_latency_ms,
            label,
            revision,
        );
    }

    /// The tracked publication's state (read-only).
    pub fn publication_state(&self) -> Option<&PublicationState> {
        self.publication.as_ref().map(|tracked| &tracked.state)
    }

    /// The per-frame truthful persistence status (behavior *D*).
    pub fn status(&self) -> PersistenceStatus {
        let session = &self.session;
        let ledger = session.director().ledger();
        PersistenceStatus {
            founded: self.founded,
            tick: session.clock(),
            phase_active: session.phase() == SessionPhase::Active,
            worker_healthy: session.healthy(),
            tier: session.worker_tier(),
            pending_publications: session.pending_publications(),
            publication: self
                .publication
                .as_ref()
                .map(|tracked| tracked.state.clone()),
            publication_capture_tick: self
                .publication
                .as_ref()
                .map(|tracked| tracked.capture_tick),
            last_refusal: self.last_refusal,
            last_capture_error: self.last_capture_error.clone(),
            captures_pending: ledger.pending_total(),
            captures_applied: ledger.applied_count() as u64,
            confirmed_revision: self.confirmed_revision,
            last_commit: self.last_commit.clone(),
            action: self.action.clone(),
        }
    }

    /// The per-frame borrowed form of [`Self::status`] — identical
    /// fields, zero clones (the overlay's input; the owned snapshot
    /// stays for the once-per-run summary and the tests).
    pub fn status_view(&self) -> PersistenceStatusView<'_> {
        let session = &self.session;
        let ledger = session.director().ledger();
        PersistenceStatusView {
            founded: self.founded,
            tick: session.clock(),
            phase_active: session.phase() == SessionPhase::Active,
            worker_healthy: session.healthy(),
            tier: session.worker_tier(),
            pending_publications: session.pending_publications(),
            publication: self.publication.as_ref().map(|tracked| &tracked.state),
            publication_capture_tick: self
                .publication
                .as_ref()
                .map(|tracked| tracked.capture_tick),
            last_refusal: self.last_refusal,
            last_capture_error: self.last_capture_error.as_deref(),
            captures_pending: ledger.pending_total(),
            captures_applied: ledger.applied_count() as u64,
            confirmed_revision: self.confirmed_revision,
            last_commit: self.last_commit.as_deref(),
            action: self.action.as_ref(),
        }
    }

    /// Observational per-tick orchestrated-boundary duration
    /// percentiles (milliseconds) — the composed gate + transitions +
    /// spine execution as one timed unit, under its own label (never
    /// presented as bare spine time).
    pub fn tick_ms_percentile(&self, quantile: f64) -> f64 {
        // (X4 F-1) The shared ring's cached nearest-rank percentile —
        // the IDENTICAL definition the clone-and-sort form held.
        self.tick_ms_history.percentile(quantile)
    }

    pub fn tick_sample_count(&self) -> usize {
        self.tick_ms_history.len()
    }

    /// The COMPLETE-boundary duration percentiles (the S6-C4
    /// instrumentation): the authoritative tick PLUS its
    /// capture-bearing confirmation and action lifecycle — the full
    /// per-tick `run_ticks` work — under its own separately named
    /// measurement (the confirmation latency already lives in the
    /// persistence evidence family; this surfaces the composed
    /// boundary in the run summaries, where `tick_ms` alone
    /// structurally excludes the confirmation).
    pub fn boundary_ms_percentile(&self, quantile: f64) -> f64 {
        // (X4 F-1) The shared ring's cached nearest-rank percentile —
        // the IDENTICAL definition the clone-and-sort form held.
        self.boundary_ms_history.percentile(quantile)
    }

    pub fn boundary_sample_count(&self) -> usize {
        self.boundary_ms_history.len()
    }

    /// The FULL-RUN maximum complete-boundary duration and its
    /// campaign tick (survives past the rolling window — an early
    /// hitch is never lost to later ordinary ticks).
    pub fn boundary_max(&self) -> (f64, u64) {
        (self.boundary_max_ms, self.boundary_max_tick)
    }

    /// THE single finalization site (HOLD-1): attempt the accepted
    /// graceful close on EVERY exit path after the campaign opened —
    /// normal and application-failed alike — exactly once (the
    /// session is consumed; the structure cannot double-close), with
    /// the original application error preserved alongside the
    /// independent close outcome. The close itself is the accepted
    /// `OrchestratedSession::close` verbatim (the final required
    /// snapshot with readback verification, the SQLite WAL TRUNCATE
    /// lifecycle checkpoint, the settled required confirmations —
    /// `failure == None` the only complete success).
    pub fn finalize(mut self, application_failure: Option<String>) -> Finalization {
        // S6-C1: the evidence collector finalizes AFTER the close — a
        // writer failure can never bypass it — with the close's own
        // duration recorded first (while the writer still runs). The
        // close duration is measured separately from every other
        // latency family (n=1 per run: the full close sequence).
        let evidence = self.evidence.take();
        let closing_tick = self.session.clock().as_u64();
        let close_start = Instant::now();
        let close = self.session.close();
        let close_ms = close_start.elapsed().as_secs_f64() * 1000.0;
        if let Some(ev) = &evidence {
            ev.produce(EvidenceRecord::Persistence(PersistenceSample {
                kind: PersistenceKind::Close,
                wall_offset_ms: ev.wall_offset_ms(),
                tick: closing_tick,
                latency_ms: Some(close_ms),
                outcome: if close.failure.is_none() {
                    "complete".into()
                } else {
                    format!("{:?}", close.failure)
                },
                revision: close.final_revision.map(|revision| revision.to_string()),
            }));
        }
        let evidence_outcome = evidence.map(|ev| ev.finalize());
        Finalization {
            application_failure,
            close,
            evidence: evidence_outcome,
        }
    }
}
