use std::path::PathBuf;

use engine_core::{CompactionError, HistoryKind};

use engine_persist::{Hash, MediumError, PipelineError, RecoveryError};

use crate::npc::REGION_COUNT;

/// The typed transition failure surface (§5.5.1 case 7): pre-durable
/// failures are retryable soft aborts (nothing was mutated); a
/// phase-5 defensive-validation failure is a detected
/// plan-vs-live incompatibility — a bug, not a runtime condition —
/// whose correct response is the fail-closed session halt (stop
/// authoritative progression, preserve state, report the evidence),
/// never "continue with the region unchanged."
#[derive(Debug)]
pub enum TransitionError {
    /// Phases 3–4 (persist/verify): the journal write or its
    /// verification failed — PRE-durable: the pre-transition state is
    /// intact (nothing was mutated), the partial journal records are
    /// inert by construction, and a later boundary may retry with
    /// identical keys (the episode frontier advances only on durable
    /// commit).
    JournalFailed(PipelineError),
    /// Phase 5 (install): the staged-commit discipline's defensive
    /// validation failed — the prepared plan does not match the live
    /// state (an obligation moved, the episode advanced, a ledger key
    /// already present, a scratch mismatch, or a short suspension
    /// count). This is the fail-closed halt signal.
    InstallIncompatible { region: usize, detail: &'static str },
    /// The chain holds no session snapshot — nothing to recover from
    /// (a founding-only store, or the snapshots were never
    /// published).
    NoSnapshot,
    /// The NEWEST chain-reachable session snapshot is recognizable
    /// but invalid — a session-domain object that fails its restore
    /// gates. This is corruption of the newest authoritative session
    /// state: fail closed, never a silent fallback to an older
    /// snapshot (which would resurrect stale authoritative state).
    CorruptSnapshot(&'static str),
    /// The B3 reconcile rejected the recovered state (a Contract B
    /// incompatibility or a coherence failure) — fail closed with the
    /// evidence.
    Recovery(RecoveryError),
    /// The spine-history compaction refused the requested window
    /// (PP-B2 — nothing to summarize, or the retained window exceeds
    /// the ledger length).
    Compaction(CompactionError),
    /// The coherent activation refusal surfaced BY THE ORCHESTRATED
    /// TICK (PP-B4 checkpoint 3's C3-F4): the director's staged
    /// application refused coherently — the region remains safely
    /// dormant (the checkpoint retained, the held obligations intact,
    /// nothing journaled, nothing half-promoted) and the tick refused
    /// BEFORE the clock advanced. A RETRYABLE soft abort — the
    /// `JournalFailed` class, never the `InstallIncompatible` halt:
    /// the transitions already completed this tick stand (each
    /// individually durable), and the next boundary retries (the
    /// level check skips what completed). Constructed only by
    /// [`crate::orchestration::OrchestratedSession::tick`]; the
    /// crossing's own `activate` preserves the legacy
    /// Ok-on-coherent-refusal semantics for the pipeline-free
    /// callers.
    ActivationRefused { region: usize },
    /// The session-phase refusal (PP-B4 checkpoint 4): a maintenance
    /// compound is active, or the session is Closing — new
    /// authoritative ticks, scheduling, and optional admissions
    /// refuse until the phase returns Active. Nothing ran; the
    /// durable state is untouched. The detail names the phase
    /// ("maintenance-active" or "closing"). Constructed only by the
    /// orchestrated session.
    PhaseRefused { detail: &'static str },
    /// The recovery's allocation-evidence refusal (the S6-C4 stage
    /// 1-A frontier guard): an actionable post-snapshot deactivation
    /// plan references an event identity at or beyond the recovered
    /// snapshot's allocation frontier — the lost session allocated
    /// and executed that identity range after the snapshot, and
    /// that history was never durably saved, so no coherent
    /// identity-preserving reconstruction exists. Refused BEFORE
    /// any inferred mutation or install; the durable campaign state
    /// is untouched; the covering-publication protocol (the C
    /// design) is the durable remedy. Distinguishable from
    /// [`Self::InstallIncompatible`] (a live-state mismatch the
    /// replay COULD have handled) and from
    /// [`Self::RecoveryInvalid`] (a reconstructed state the strict
    /// save/restore contract refuses).
    RecoveryInsufficient {
        region: usize,
        identity: u64,
        frontier: u64,
    },
    /// The recovery's final reconstructed-state validation refusal:
    /// the replayed state fails the engine's own strict
    /// session save/restore roundtrip — the same integrity contract
    /// that would refuse the snapshot after publication. Refused
    /// BEFORE any authoritative progression or canonical
    /// publication; never normalized, repaired, or published. The
    /// detail carries the decoder's own diagnostic.
    RecoveryInvalid { detail: String },
    /// The C1 covering prerequisite's refusal (the recovery-coverage
    /// checkpoint): a nonempty consequential deactivation's T1
    /// capture was refused because its covering snapshot could not
    /// be established — the publication failed, went unknown (and
    /// the reconciliation could not verify the installation), went
    /// stale past the single retry, or the serialized state failed
    /// the strict roundtrip validation. Refused BEFORE the T1
    /// capture and the destructive install: nothing journaled, the
    /// region state unchanged, the crossing coherently retryable.
    /// The uncertain append candidate's revision identity (when one
    /// exists) is carried for the existing reconciliation contract —
    /// never a guessed acceptance, never an unverified append
    /// treated as covered.
    CoveringRefused {
        detail: String,
        candidate: Option<Hash>,
    },
}

/// The explicit session compaction's report (PP-B2 — the GO's §2/§3
/// composition: the spine-history cut plus the consequence-lane
/// summarization, one explicit operation, never a silent default).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionCompaction {
    /// The spine's history representation after the compaction (the
    /// subsequent snapshot publication takes the `spine-history/2`
    /// form through the spine's own save dispatch).
    pub history: HistoryKind,
    /// The lane summary's per-region boundary actually established
    /// (the highest fully-applied-and-confirmed contiguous episode
    /// per region; monotonic across successive compactions).
    pub lane_boundary: [u64; REGION_COUNT],
    /// The number of consequence identities summarized out of the
    /// retained applied lane.
    pub summarized_identities: u64,
    /// The total summarized applied amount (now carried in the
    /// per-NPC conservation aggregates).
    pub summarized_amount: u64,
}

/// The SK/MK checkpoint publication's report (PP-B3, D-PP-4's
/// two-revision composition).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointReport {
    /// The snapshot-publication revision SK (the compacted session
    /// snapshot, published through the existing path).
    pub sk: Hash,
    /// The checkpoint-metadata revision MK (SK's immediate child,
    /// referencing the permanent metadata object).
    pub mk: Hash,
    /// The reclaimable range this checkpoint indexes — the
    /// non-confirming session-snapshot publications between the
    /// boundary (the prior MK or the founding) and SK, in descent
    /// order (newest first).
    pub range: Vec<Hash>,
    /// The skip-table size (the self-retirement entry included).
    pub skips: u64,
    /// The range digest commitment (the previously-verified
    /// commitment over the range's record bytes).
    pub range_digest: [u8; 32],
}

/// The two-phase reclamation's report (PP-B3, D-PP-4's
/// verify-before-reclaim protocol).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReclamationReport {
    /// The audit revision on the chain (the reclamation-ledger/1
    /// object's identity — installed before any delete, the
    /// restart's recognition point).
    pub ledger: Hash,
    /// The checkpoint whose range was reclaimed (its metadata object
    /// is permanent — the exact identities, keys, epochs, and skips).
    pub mk: Hash,
    /// The retired snapshot (reclaimed together with its range — the
    /// whole-revision unit).
    pub sk: Hash,
    /// The eligible record count (the checkpoint's index length).
    pub eligible_records: u64,
    /// The objects removed BY THIS CALL (idempotent — a restart
    /// reports only what remained).
    pub removed_objects: u64,
    /// The journal files removed (empty when no rotation preceded —
    /// the legacy journal IS the active one then, never touched).
    pub journal_files: Vec<PathBuf>,
}

impl From<PipelineError> for TransitionError {
    fn from(error: PipelineError) -> Self {
        TransitionError::JournalFailed(error)
    }
}

impl From<MediumError> for TransitionError {
    fn from(error: MediumError) -> Self {
        TransitionError::JournalFailed(PipelineError::Medium(error))
    }
}
