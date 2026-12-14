//! The commit pipeline (`pipeline.rs`, the fourth of the six Batch 3
//! modules) — the five-state durability model's per-key view over the
//! T1 journal and the canonical medium (§4.2–4.3, §5.5).
//!
//! **The per-key phases** (the GO's four statuses, one lattice):
//! `InMemory` (staged accrual during play — no I/O touches this
//! path) → `JournaledT1` (the boundary capture journaled and fsynced
//! — durable, replayable) → `AppliedToLivePending` (the application
//! reports the effect in the live authoritative state while the
//! canonical commit is pending — never conflated with durability) →
//! `InConfirmedChain` (canonically confirmed). An effect may exist in
//! live state while its canonical commit is pending; that is never
//! presented as durability.
//!
//! **Canonical confirmation (the rule, never relaxed):** a
//! consequence is confirmed iff (1) the revision carrying its
//! `consequence-batch/2` content object is **included in the verified
//! chain** — re-read and hash-verified through the medium, never a
//! bare `Accepted`, never inferred from time, local receipts,
//! counter matches, T1 fsync, or caches; (2) the batch object is read
//! back **by its content identity** and **every `ConsequenceId` is
//! individually validated** — present, with exactly the attempted
//! occurrence coverage and producing transaction, and no unattempted
//! keys; and (3) the chain walk placed each key at the confirming
//! revision. Merely storing a batch object or confirming its
//! aggregate revision is **insufficient** — a mismatch is
//! [`PipelineError::ConfirmationInvalid`], never a false T3.
//!
//! **The canonical batch (requirement A):** the multi-key batch is a
//! versioned `consequence-batch/2` content object referenced via the
//! revision's `content_refs` — carrying the complete validated key
//! set with per-consequence occurrence coverage — never an opaque
//! batch idempotency key. The revision's idempotency key **is** the
//! batch's content hash (chain-unique, enforced by the medium), so a
//! stale-parent rebase or an idempotent retry of the same logical
//! batch can never double-install. Duplicate keys across revisions
//! never duplicate: chain-confirmed keys are never re-batched, and a
//! conflicting identity reuse fails closed.
//!
//! **Stale parents and Unknown outcomes:** the pipeline appends
//! against its own verified head (the trusted-cursor model — the
//! session's view, not a fresh read). A `RejectedStaleParent` means
//! another writer advanced the chain: the pipeline re-walks the
//! observed suffix (determining the now-confirmed keys — a key
//! confirmed by another writer's batch is confirmed, never
//! re-submitted), rebases the remaining keys **with identical
//! per-key identities and coverages** on the observed parent, and
//! retries once; a second rejection retains the attempt for
//! [`Self::retry_pending`](CommitPipeline::retry_pending). An `Unknown` outcome retains the exact
//! revision, record bytes, and key set; [`Self::reconcile_pending`](CommitPipeline::reconcile_pending)
//! resolves it under the medium's lock — `Installed` still requires
//! the full read-back walk and individual validation before
//! confirmation; `NotInstalled` is retry-safe under the same content
//! identity; `Unverifiable` stays pending, never falsely confirmed.
//!
//! **Honesty:** the confirmation receipt carries the exact revision,
//! the verified chain position (epoch), every individually validated
//! key, the actual provider tier, and the authority mode **from the
//! founding record** (never assumed): standalone campaigns label
//! `T3-local (standalone)` — never bare T3; shared campaigns confirm
//! via the shared medium. Windows carries the process-crash tier,
//! never presented as power-loss durability. The chain walk is
//! O(new revisions) per commit (the session-open walk is O(chain),
//! documented honestly — never per tick); staging performs no I/O;
//! the pipeline never decides gameplay policy.
//!
//! **The settled-transaction watermark and coverage shedding
//! (P3-L6, A22-persist):** the per-commit actionable scan is
//! proportional to the UNSETTLED window, never the total history.
//! The authority tracks per-transaction settledness — a journal
//! transaction is *settled* when it is durably canceled (never
//! actionable again — cancellations are append-only) or when EVERY
//! envelope it captured is chain-confirmed under exact provenance
//! (the same producing transaction, coverage, and effect commitment
//! the scan itself verifies). Settlements are recorded as a monotone
//! prefix mark (the watermark — every transaction below it is
//! settled, never revisited) plus a settled-bitmap for out-of-order
//! settlements above the mark. The ordering proof: the journal is
//! append-only within a generation and a transaction's envelope set
//! is fixed at capture ([`CommitAuthority::stage`] refuses tracked
//! identities), the confirmed map is insert-only (a conflicting
//! claim fails the walk closed), and confirmation is monotone — so
//! the exact-provenance check that established a settlement would
//! succeed identically on every later scan; skipping it is
//! decision-equivalent, and a settled transaction's keys can never
//! become actionable again. **Fail-closed:** the watermark can never
//! advance past an unconfirmed transaction — the mark holds at the
//! earliest unsettled transaction, its keys are re-collected on
//! every commit (never silently dropped), and the held state is
//! reported in [`CommitPipeline::retention_stats`], never silently
//! accepted. A fresh open re-derives the watermark lazily at the
//! first actionable scan (O(journal) once per session — the same
//! honest-cost tradition as the session-open chain walk).
//!
//! **The coverage shed:** the per-key coverage detail
//! (`ConfirmedEntry.coverage`) of a chain-confirmed identity is dead
//! weight once its producing journal transaction is settled — the
//! actionable scan skips settled transactions, and the retained
//! pending attempts only ever carry keys whose producers are
//! UNSETTLED (an attempt is collected from an unsettled transaction,
//! and no further collection runs while the attempt is unresolved),
//! so the exact-provenance comparisons that consult coverage never
//! reach a settled producer's entry; a foreign or duplicate claim on
//! a settled identity fails on the producing-transaction arm before
//! coverage is compared. The shed therefore drops the coverage Vec
//! of settled producers' entries — keeping the identity, the
//! producing transaction, the effect commitment, the confirming
//! revision, and the epoch: **the dedup membership is NEVER dropped**
//! (`is_confirmed`, `confirmed_keys`, the conflicting-reuse refusal,
//! the receipts, and the promotions all survive unchanged). The shed
//! is eligibility-gated (only settled producers — anything unproven
//! is retained, fail-closed) and bounded to
//! [`SETTLED_COVERAGE_RETAINED`] retained entries (the documented
//! grace window for post-confirmation provenance queries). A shed
//! identity's coverage **re-derives from the chain**: a freshly
//! opened pipeline's session walk re-collects every batch entry with
//! full coverage — the recovery composition runs over exactly that
//! fresh open (the crossing's recovery driver opens the pipeline
//! before consuming `confirmed_evidence`), so recovery never depends
//! on shed detail; in-session, [`CommitVerifier::confirmed_coverage`]
//! and [`CommitVerifier::confirmed_evidence`] honestly refuse the
//! shed detail (reported in the retention stats, never silent).
//!
//! **The compaction cadence:** rotation+reclamation is ALREADY the
//! compaction point for the journal-side retention — the rotation's
//! authenticated classification (rotation.rs) retires canceled and
//! confirmed-and-subsumed transactions, re-anchoring only the
//! unsettled survivors into a fresh generation, and the reopened
//! pipeline reseeds its dedup keys and watermark from the smaller
//! journal. The engine's contribution to the cadence is the
//! documented threshold ([`ROTATION_CADENCE_TRANSACTIONS`]) and the
//! [`CommitPipeline::retention_stats`] surface that reports a
//! generation exceeding it: the growth is REPORTED (the application
//! layer's maintenance reads the stats and invokes the rotation),
//! never silently accepted, and never auto-triggered (the rotation
//! stays the explicit maintenance action under the single-writer
//! discipline).
//!
//! **(CA-17 stage 2, D-EE-11 item 3) The historical-identity
//! eviction and the cold path (T13+T14 coordinated):** the
//! confirmed map's residency is bounded by UNRESOLVED OBLIGATIONS,
//! never the lifetime consequence count. Each rotation authors a
//! confirmed ledger onto the chain (the `residency` module's design
//! record and mechanism — a per-generation delta of directory +
//! sorted bounded segments naming what publication wrote: identity →
//! producing transaction, effect commitment, confirming revision,
//! epoch; a fixed-size cumulative membership sketch; the coverage
//! detail deliberately stays in the batches, the chain's own
//! per-key authority); the session walk stops batch collection at
//! the newest reachable ledger (the founding arrives from the
//! directory; the medium's own cold walk remains the ancestry
//! verifier below); and the post-rotation sweep evicts every entry
//! no unresolved obligation pins. The cold path
//! ([`CommitPipeline::cold_confirmed`]) answers evicted identities
//! on demand: a sketch negative is PROOF of absence (no false
//! negatives exist — the bounded miss), a positive pays the exact
//! segment lookup with the STRICT point verification (the named
//! revision read back, its batch's claim matched exactly — a
//! mismatch is [`PipelineError::ColdEvidenceMismatch`], never a
//! false confirmation). The open/commit/rotation restage paths load
//! every identity an unresolved obligation references BEFORE any
//! view derivation — the duplicate-consequence defense. Chains with
//! no ledger (every pre-eviction save) keep the complete map and
//! the probe-descent cold path, byte-identical to before (the
//! differential battery's no-ledger corpora). The reclaim-side
//! coordination: the reclamation survivor closure expands ledger
//! objects (directory → segments → previous chain) so reclamation
//! never deletes the cold membership evidence.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;

use engine_core::SaveError;

use crate::checkpoint::{CHECKPOINT_METADATA_DOMAIN, CheckpointMetadata};
use crate::consequence::ConsequenceId;
use crate::envelope::{ClassifiedSpan, ConsequenceEnvelope, DurabilityClass, SourcePosition};
use crate::hash::Hash;
use crate::journal::{
    CancellationReason, FrontierEntry, JournalError, JournalReceipt, T1Journal, TransactionId,
    TransactionInput, WriteReconciliation,
};
use crate::medium::{
    AppendOutcome, CanonicalMedium, MediumError, ObjectClass, Reconciliation, StoredObject,
    SyncTier, UnknownReason,
};
use crate::record::{AuthorityMode, RecordKind, RevisionRecord};
use crate::recovery::ConfirmedEvidence;
use crate::walk_index::WalkIndex;

mod batch;
pub use batch::{
    BatchEntry, CONSEQUENCE_BATCH_DOMAIN, CONSEQUENCE_BATCH_SCHEMA, ConsequenceBatch,
    MAX_BATCH_ENTRIES, MAX_BATCH_SPANS,
};

/// (P3-L6, A22-persist) The documented settled-coverage retention
/// bound: the number of shed-ELIGIBLE confirmed entries (settled
/// producers' identities) whose coverage detail is retained past
/// eligibility — the grace window for in-session post-confirmation
/// provenance queries. Entries beyond the bound shed their coverage
/// Vec (the identity, producing transaction, effect commitment,
/// revision, and epoch are ALWAYS kept — the dedup membership is
/// never dropped); the shed detail re-derives from the chain at the
/// next session open (the walk's full batch collection). The bound
/// exists so the shed only ever trades detail that has actually
/// accumulated: two orders above the largest observed single-commit
/// key set at the current scale (the E-8 memory-lane flushes are
/// tens of keys against `MAX_BATCH_ENTRIES`'s 65,536 ceiling).
/// **`[ASSUMPTION]`** pending the owner-rig retention data point at
/// the intended first-game scale (the design supplies the mechanism,
/// not the number — the P3 §6 unresolved-questions discipline).
pub const SETTLED_COVERAGE_RETAINED: usize = 1 << 10;

/// (CA-17 stage 2, D-EE-11 item 3) The documented restage-cache
/// retention bound: the number of cold-restaged confirmed entries
/// retained in the resident map beyond the unresolved-obligation
/// pins (the tracked keys, the pending attempt, the shed grace) —
/// the LRU window for repeated cold queries. The pins themselves
/// are keyed by UNRESOLVED OBLIGATIONS, never lifetime count; this
/// bound exists so a query-heavy session cannot grow the map
/// without bound through restaging alone. **[ASSUMPTION:
/// pod-measured, rig calibration pending]** — the same order as
/// [`SETTLED_COVERAGE_RETAINED`]'s grace window, pending the
/// owner-rig retention data point at the intended first-game scale.
pub const CONFIRMED_RESTAGED_RETAINED: usize = 1 << 10;

/// (P3-L6, A22-persist) The documented rotation-cadence threshold:
/// the committed-transaction count at which a journal generation is
/// REPORTED as exceeding the cadence
/// ([`CommitPipeline::retention_stats`]'s
/// `exceeds_rotation_cadence`). The rotation itself is never
/// auto-triggered — it stays the explicit maintenance action under
/// the single-writer discipline (rotation.rs), and this constant is
/// the documented default the application layer's maintenance reads:
/// without maintenance available, the growth is reported in the
/// stats, never silently accepted. The order matches the long-journal
/// fixture scale the P3 design names (~5,000 settled transactions).
/// **`[ASSUMPTION]`** pending the owner-rig data point at the intended
/// first-game scale (the design supplies the mechanism, not the
/// threshold).
pub const ROTATION_CADENCE_TRANSACTIONS: u64 = 1 << 12;

/// The per-key phase lattice (the GO's four statuses).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyPhase {
    /// Staged in memory only, before the journal write — never
    /// guaranteed across a crash, never claimed to be.
    InMemory,
    /// Journaled and fsynced (T1) — durable and replayable; pending
    /// canonical confirmation.
    JournaledT1,
    /// The application reports the effect in the live authoritative
    /// state while the canonical commit is pending.
    AppliedToLivePending,
    /// Individually validated inside the verified canonical chain.
    InConfirmedChain,
}

/// One key's pipeline view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyStatus {
    pub phase: KeyPhase,
    /// The journal transaction that captured the key.
    pub transaction: Option<TransactionId>,
    /// The chain revision that confirmed it.
    pub revision: Option<Hash>,
}

/// The capture boundary's receipt (returned only after the journal's
/// fsync — requirement C; a reconciled capture recovered a valid
/// committed frame without a fabricated acknowledgment).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureReceipt {
    pub journal: JournalReceipt,
    pub reconciled: bool,
}

/// What a canonical commit produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommitOutcome {
    /// Every key individually validated inside the verified chain.
    Confirmed(ConfirmationReceipt),
    /// No actionable, unconfirmed journaled keys existed.
    NothingPending,
    /// The append's outcome is uncertain — the exact revision, record
    /// bytes, and key set are retained; reconcile via
    /// [`CommitPipeline::reconcile_pending`].
    Unknown {
        revision: Hash,
        reason: UnknownReason,
    },
    /// The rebase-and-retry was rejected stale again — the attempt is
    /// retained for [`CommitPipeline::retry_pending`].
    StaleParent { observed: Option<Hash> },
}

/// What reconciling a retained unknown attempt established.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReconcileOutcome {
    /// Installed **and** fully verified (the read-back walk plus the
    /// individual per-key validation) — confirmed.
    Confirmed(ConfirmationReceipt),
    /// Not installed — the attempt is retained; an idempotent retry
    /// under the same content identity is safe.
    NotInstalled,
    /// Verification could not establish the result — the attempt
    /// stays pending, never falsely confirmed.
    Unverifiable { reason: String },
    /// No retained attempt exists — nothing to reconcile.
    NothingPending,
}

/// The confirmation receipt — the exact revision, the verified chain
/// position, every individually validated key, the actual tier, and
/// the authority mode from the founding record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmationReceipt {
    pub revision: Hash,
    pub epoch: u64,
    pub keys: Vec<ConsequenceId>,
    pub tier: SyncTier,
    pub authority: AuthorityMode,
    pub label: ConfirmationLabel,
}

/// The honest confirmation label (§3.3 — no silent mode
/// presentations).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmationLabel {
    /// A standalone campaign's local canonical confirmation —
    /// legitimate, never presented as replication or power-loss
    /// protection.
    T3LocalStandalone,
    /// A shared campaign confirmed through the shared medium.
    SharedCanonical,
}

impl fmt::Display for ConfirmationLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfirmationLabel::T3LocalStandalone => write!(f, "T3-local (standalone)"),
            ConfirmationLabel::SharedCanonical => write!(f, "shared canonical"),
        }
    }
}

/// Typed pipeline failures.
#[derive(Debug)]
pub enum PipelineError {
    Medium(MediumError),
    Journal(JournalError),
    Format(SaveError),
    /// The campaign store is unfounded — the founding record is the
    /// application's setup act, never a per-commit decision.
    UnfoundedMedium,
    /// A tracked identity re-staged or re-journaled with different
    /// content — conflicting reuse fails closed.
    ConflictingReuse {
        id: ConsequenceId,
    },
    /// The journal boundary aborted before the commit record —
    /// nothing durable was written; the staged set is retained and
    /// the retry is safe.
    CaptureAborted,
    /// An unresolved canonical attempt exists — reconcile or retry it
    /// before starting a new one (identity exactness).
    AttemptUnresolved {
        revision: Hash,
    },
    /// An untracked key was reported applied.
    UnknownKey {
        id: ConsequenceId,
    },
    /// An unstaged, unjournaled key was reported applied to live
    /// state — authoritative application before durability violates
    /// durable-before-discard.
    AppliedBeforeJournal {
        id: ConsequenceId,
    },
    /// The confirmed batch failed individual per-key validation —
    /// never a false T3.
    ConfirmationInvalid {
        detail: &'static str,
    },
    /// Conflicting reuse of a `ConsequenceId` across valid canonical
    /// batches: two chain revisions claim the same identity. The
    /// exact-provenance standard rejects the second — fail closed,
    /// never overwriting the first revision's evidence, never
    /// guessing which is authoritative.
    CanonicalIdentityConflict {
        id: ConsequenceId,
        first_revision: Hash,
        second_revision: Hash,
    },
    /// Foreign-confirmed keys span distinct confirming revisions —
    /// one honest receipt cannot report them; fail closed rather
    /// than misreport any key's provenance.
    ForeignProvenanceDivergent {
        id: ConsequenceId,
        first_revision: Hash,
        second_revision: Hash,
    },
    /// The local attempt's provenance conflicts with the canonical
    /// entry claiming the identity — a different producing
    /// transaction or occurrence coverage. Exact-provenance
    /// equivalence is required before a foreign confirmation
    /// satisfies the local attempt; a mismatch fails closed, never
    /// silently absorbed.
    ConfirmedProvenanceMismatch {
        id: ConsequenceId,
    },
    /// (CA-17 stage 2) The rotation-authored cold ledger's row
    /// failed its STRICT point verification — the named confirming
    /// revision is readable but does not claim the identity, or
    /// claims it with a different producing transaction, effect
    /// commitment, or epoch than the ledger row names. A
    /// hand-crafted or damaged ledger can never fabricate a
    /// confirmation; the restage fails closed, never a false T3.
    ColdEvidenceMismatch {
        id: ConsequenceId,
        detail: String,
    },
}

impl fmt::Display for PipelineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PipelineError::Medium(error) => write!(f, "canonical medium failure: {error}"),
            PipelineError::Journal(error) => write!(f, "journal failure: {error}"),
            PipelineError::Format(error) => write!(f, "pipeline format failure: {error}"),
            PipelineError::UnfoundedMedium => {
                write!(
                    f,
                    "the canonical medium is unfounded — found the campaign first"
                )
            }
            PipelineError::ConflictingReuse { id } => {
                write!(f, "conflicting reuse of consequence identity {id}")
            }
            PipelineError::CaptureAborted => write!(
                f,
                "the capture boundary aborted before the commit record — retry-safe"
            ),
            PipelineError::AttemptUnresolved { revision } => write!(
                f,
                "an unresolved canonical attempt ({revision}) exists — reconcile it first"
            ),
            PipelineError::UnknownKey { id } => {
                write!(f, "key {id} is not tracked by the pipeline")
            }
            PipelineError::AppliedBeforeJournal { id } => write!(
                f,
                "key {id} was reported applied before it was journaled — \
                 durable-before-discard violated"
            ),
            PipelineError::ConfirmationInvalid { detail } => write!(
                f,
                "canonical confirmation failed individual validation ({detail}) — \
                 never a false T3"
            ),
            PipelineError::CanonicalIdentityConflict {
                id,
                first_revision,
                second_revision,
            } => write!(
                f,
                "consequence identity {id} is claimed by two valid canonical batches \
                 ({first_revision} and {second_revision}) — conflicting reuse fails \
                 closed"
            ),
            PipelineError::ForeignProvenanceDivergent {
                id,
                first_revision,
                second_revision,
            } => write!(
                f,
                "foreign-confirmed keys span distinct confirming revisions \
                 ({first_revision} and {second_revision}, first at {id}) — one \
                 honest receipt cannot report them"
            ),
            PipelineError::ConfirmedProvenanceMismatch { id } => write!(
                f,
                "the local attempt for consequence identity {id} conflicts with \
                 the canonical entry claiming it — exact provenance is required, \
                 a mismatch fails closed"
            ),
            PipelineError::ColdEvidenceMismatch { id, detail } => write!(
                f,
                "the cold ledger's row for consequence identity {id} failed its \
                 point verification ({detail}) — never a false confirmation"
            ),
        }
    }
}

impl std::error::Error for PipelineError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PipelineError::Medium(error) => Some(error),
            PipelineError::Journal(error) => Some(error),
            PipelineError::Format(error) => Some(error),
            _ => None,
        }
    }
}

impl From<MediumError> for PipelineError {
    fn from(error: MediumError) -> Self {
        PipelineError::Medium(error)
    }
}

impl From<JournalError> for PipelineError {
    fn from(error: JournalError) -> Self {
        PipelineError::Journal(error)
    }
}

/// One chain-confirmed key's evidence (the suppression authority):
/// the exact coverage, the producing transaction, the effect
/// commitment binding the confirmed consequence to its actual
/// authoritative effects, and the confirming revision with its epoch
/// — the full provenance the receipt reports and the conflict checks
/// compare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmedEntry {
    pub coverage: Vec<ClassifiedSpan>,
    pub transaction: TransactionId,
    pub effect: Hash,
    pub revision: Hash,
    pub epoch: u64,
}

/// The read-only confirmed-evidence view the actionable-key
/// derivation, the remaining-keys filter, and the key-phase promotion
/// run over. The verifier's truth map implements it (the synchronous
/// facade passes the verifier itself); a future actor composition
/// passes a receipt-fed mirror instead — over-inclusion is always
/// corrected by the verifier's own filter, never trusted from the
/// view.
pub trait ConfirmedView {
    /// The chain-confirmed evidence for one identity, if any.
    fn confirmed(&self, id: &ConsequenceId) -> Option<&ConfirmedEntry>;
}

/// One attempted key's exact-provenance evidence: the occurrence
/// coverage, the producing transaction, and the envelope's effect
/// commitment (identity-level equality is content-blind; the
/// commitment binds the actual authoritative effects — the tuple the
/// foreign-confirmation and confirmed-recovery equivalence compares).
pub type AttemptedKey = (Vec<ClassifiedSpan>, TransactionId, Hash);

/// One immutable commit request: the actionable keys' frozen evidence
/// plus the journal-derived position ticks — everything the
/// submission derives from the journal, so the verifier itself is
/// journal-blind (the authority half remains the journal's sole
/// owner).
#[derive(Clone)]
pub struct CommitRequest {
    /// The actionable, unconfirmed journaled keys: identity →
    /// (coverage, producing transaction, effect commitment).
    pub keys: BTreeMap<ConsequenceId, AttemptedKey>,
    /// The producing transactions' journal position ticks (a
    /// transaction's position is fixed at capture, so the frozen
    /// snapshot equals any later live lookup).
    pub ticks: BTreeMap<TransactionId, u64>,
}

/// A retained canonical attempt — the exact revision, the batch's
/// content identity, and the per-key identities (the batch bytes
/// re-derive deterministically from the keys; never rebuilt from
/// guesswork).
#[derive(Clone)]
struct PendingAttempt {
    record: RevisionRecord,
    batch_hash: Hash,
    /// The attempted per-key evidence: identity → (coverage,
    /// producing transaction, effect commitment).
    keys: BTreeMap<ConsequenceId, AttemptedKey>,
    /// The producing transactions' journal position ticks, frozen at
    /// submission (the retry's re-derivation uses the retained
    /// snapshot — identical to a live lookup by position
    /// immutability).
    ticks: BTreeMap<TransactionId, u64>,
}

/// The authority-owned half of the commit pipeline: the T1 journal,
/// the staged in-memory accrual, and the per-key phase tracking.
/// Journal-only — no medium I/O lives here. This is the half a future
/// verification actor leaves on the authority thread.
pub struct CommitAuthority {
    journal: T1Journal,
    /// The staged in-memory accrual — no I/O touches this path; a
    /// crash loses it honestly (P0-5).
    staged: Vec<ConsequenceEnvelope>,
    keys: BTreeMap<ConsequenceId, KeyStatus>,
    /// (P3-L6) THE SETTLED-TRANSACTION WATERMARK — the monotone prefix
    /// mark: every `journal.transactions()[..watermark]` is settled
    /// (durably canceled, or every envelope chain-confirmed under the
    /// exact provenance a scan verified) and is never revisited by
    /// the actionable scan. The mark only ever advances through a
    /// settled transaction — an unconfirmed transaction HOLDS it
    /// (fail-closed: the unsettled window keeps paying for it, and
    /// its keys keep being collected, never silently dropped).
    settled_watermark: usize,
    /// (P3-L6) The settled-bitmap: transactions settled OUT of order
    /// (at or above the mark — e.g. a canceled transaction behind an
    /// unconfirmed hole). The mark absorbs an entry (removing it)
    /// exactly when it advances past it.
    settled_above: HashSet<TransactionId>,
    /// (P3-L6) The envelope identities of the transactions the
    /// actionable scans settled since the last drain — the coverage
    /// shed's eligibility input, consumed by the facade's
    /// post-commit composition. A direct half-composition that never
    /// drains forfeits the shed for those settlements (coverage stays
    /// retained — never a correctness effect).
    newly_settled_keys: Vec<ConsequenceId>,
    /// (P3-L6) Cumulative transaction visits by the actionable scans
    /// (the observational scaling surface — see
    /// [`CommitPipeline::retention_stats`]).
    scan_transactions: u64,
    /// (P3-L6) Cumulative envelope examinations by the actionable
    /// scans — the provenance-check work the watermark bounds.
    scan_envelopes: u64,
}

/// The medium-owned half of the commit pipeline: the canonical
/// medium, the chain-derived confirmed key set (the session's
/// verified view), the trusted cursor, and the retained unresolved
/// canonical attempts. No journal access — everything journal-derived
/// arrives inside the immutable request. This is the half a future
/// verification actor owns on its own thread.
pub struct CommitVerifier<M: CanonicalMedium> {
    medium: M,
    /// The chain-derived confirmed key set (the session's verified
    /// view — rebuilt at open, extended by the walks).
    confirmed: BTreeMap<ConsequenceId, ConfirmedEntry>,
    /// (CA-17 stage 2) The cold-store boundary: the newest reachable
    /// rotation-authored confirmed ledger, when one bounds the
    /// chain. The open walk stops batch collection at this revision
    /// (the founding arrives FROM the ledger's directory; the
    /// medium's own cold walk remains the ancestry verifier below),
    /// and the resident set's eviction eligibility is exactly this
    /// coverage. `None` on a chain with no ledger — the
    /// pre-eviction compatibility shape (the full walk, the complete
    /// map, the probe-descent cold path).
    cold_ledger: Option<crate::residency::ColdLedger>,
    /// (CA-17 stage 2) The restage-origin discriminator: identities
    /// whose entries were restored from the cold store (their
    /// confirming revisions lie below the boundary — the authorship
    /// delta excludes them, already covered) and the restage LRU's
    /// membership.
    restaged_ids: HashSet<ConsequenceId>,
    /// (CA-17 stage 2) The restage LRU order (the insertion order;
    /// the bound enforcement runs in the facade, where the
    /// unresolved-obligation pins are visible).
    restaged_order: VecDeque<ConsequenceId>,
    /// (CA-17 stage 2) Cumulative restaged entries (observability).
    restaged_total: u64,
    /// (CA-17 stage 2) Cumulative evicted entries (observability).
    evicted_total: u64,
    /// (CA-17 stage 2) Cumulative cold lookups (the census's cold-miss
    /// cost observability).
    cold_lookups: u64,
    /// (CA-17 stage 2) Cumulative cold misses — the sketch-negative
    /// terminals (the bounded-miss row's numerator).
    cold_misses: u64,
    /// The founding record's identity (the ledger directory's
    /// founding-consistency check; `None` until a founding record or
    /// a ledger directory establishes it).
    founding_id: Option<Hash>,
    /// (P3-L6) The shed-eligible queue: confirmed identities whose
    /// producing journal transactions settled (the actionable scan's
    /// settlement proof), in settlement order, bounded to
    /// [`SETTLED_COVERAGE_RETAINED`] retained entries — beyond the
    /// bound the oldest entry's coverage detail sheds.
    shed_eligible: VecDeque<ConsequenceId>,
    /// (P3-L6) The shed discriminator: identities whose coverage
    /// detail was shed. An EMPTY `ConfirmedEntry.coverage` is
    /// legitimate for span-less movements — this set (never the Vec's
    /// emptiness alone) is what distinguishes a shed span-bearing
    /// entry, so the movement arm can never be confused with the shed
    /// state.
    shed_coverage: HashSet<ConsequenceId>,
    /// (P3-L6) Cumulative shed count (the observability surface).
    shed_coverage_total: u64,
    /// The last revision the walk processed (the append basis — the
    /// trusted-cursor model; `None` on an unfounded medium).
    verified_head: Option<Hash>,
    verified_epoch: u64,
    /// The authority mode and campaign id from the founding record.
    founding: Option<(AuthorityMode, String)>,
    /// The retained unresolved canonical attempt, if any.
    pending: Option<PendingAttempt>,
    tier: SyncTier,
    /// Completed walks (incremented only when `walk_chain` runs to
    /// its end). The facade promotes tracked keys exactly when this
    /// advances during an operation — today's walk-closing promotion
    /// loop ran precisely per completed walk.
    walk_rounds: u64,
}

/// The synchronous composition — behaviorally identical to the
/// accepted single-struct pipeline. Every published operation
/// delegates to the half that owns the state; the commit-family
/// operations compose: the authority derives the immutable request
/// (journal + the verifier's confirmed truth), the verifier processes
/// it (append → confirm → walk — strict full-object verification
/// throughout), and the authority promotes tracked keys from the
/// verifier's post-operation truth exactly when a walk completed. A
/// future verification actor replaces this composition's middle step
/// with a queue and a receipt; the halves themselves are unchanged.
pub struct CommitPipeline<M: CanonicalMedium> {
    authority: CommitAuthority,
    verifier: CommitVerifier<M>,
}

/// (P3-L6, A22-persist) The retention/compaction observability
/// surface — the settled-transaction watermark's position, the
/// unsettled population the per-commit actionable scan pays for, the
/// coverage-shed state, and the rotation-cadence reading. Read-only
/// derived state (never serialized, never a fingerprint input); the
/// application layer's maintenance reads it to decide the rotation
/// cadence — a generation exceeding the documented threshold is
/// REPORTED here, never silently accepted, and the rotation itself
/// stays the explicit maintenance action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionStats {
    /// The generation's committed transactions (the journal total).
    pub journal_transactions: u64,
    /// The settled-transaction watermark: every transaction below the
    /// mark is settled (canceled, or every envelope chain-confirmed
    /// under exact provenance) — the prefix the actionable scan never
    /// revisits.
    pub settled_watermark: u64,
    /// Settled transactions at or above the mark (out-of-order
    /// settlements the mark has not yet absorbed).
    pub settled_above_watermark: u64,
    /// The unsettled population the per-commit scan examines envelopes
    /// for (journal total − settled) — the window the watermark bounds
    /// the per-commit cost to.
    pub unsettled_transactions: u64,
    /// The dedup-membership size (`keys`) — the identity authority,
    /// NEVER dropped; bounded generationally by the rotation's
    /// retirement (the reopened pipeline reseeds from the smaller
    /// journal).
    pub tracked_keys: u64,
    /// The chain-confirmed membership size (`confirmed`).
    pub confirmed_keys: u64,
    /// Confirmed entries whose coverage detail was shed past the
    /// documented bound (cumulative since open).
    pub shed_coverage_entries: u64,
    /// Shed-eligible entries whose coverage is retained within the
    /// documented bound (the grace window).
    pub retained_settled_coverage: u64,
    /// Cumulative transaction visits by the actionable scans — with a
    /// watermark HELD by an unconfirmed transaction this grows with
    /// the window above the mark (the bitmap-skips are cheap but not
    /// free); the honest cost the hold reports.
    pub actionable_scan_transactions: u64,
    /// Cumulative envelope examinations by the actionable scans — the
    /// provenance-check work: flat iff the per-commit cost is
    /// proportional to the unsettled window (the observational
    /// scaling the watermark exists for).
    pub actionable_scan_envelopes: u64,
    /// Whether the generation exceeds the documented rotation-cadence
    /// threshold ([`ROTATION_CADENCE_TRANSACTIONS`]) — the reported
    /// growth the maintenance layer acts on.
    pub exceeds_rotation_cadence: bool,
    /// (CA-17) The confirmed map's ESTIMATED resident bytes — the
    /// per-identity metadata the dedup authority retains (the fixed
    /// `ConfirmedEntry` fields, the retained coverage spans, and the
    /// map's own per-entry overhead), computed by the documented
    /// formula in `CommitVerifier::confirmed_residency_bytes`. An
    /// estimate (the B15 computed-carve discipline), structurally
    /// testable: at fixed live obligations it grows LINEARLY in the
    /// confirmed history — the finding's measured shape.
    pub confirmed_residency_bytes: u64,
    /// (CA-17) The shed discriminator set's ESTIMATED resident bytes
    /// — one entry per identity whose coverage detail was shed, never
    /// bounded by anything today (the watermark bounds WORK, not
    /// residency).
    pub shed_residency_bytes: u64,
    /// (R07) The authority's tracked-key map's ESTIMATED resident
    /// bytes — the per-identity phase bookkeeping: per entry, the
    /// fixed `KeyStatus` fields, the `ConsequenceId` key, and the
    /// map's amortized per-entry node share (the CA-17 formula
    /// discipline). Linear in the generation's journaled identities
    /// at fixed live obligations; bounded generationally by the
    /// rotation's retirement (the reopened authority reseeds from the
    /// smaller journal).
    pub tracked_residency_bytes: u64,
    /// (R07) The staged accrual's ESTIMATED resident bytes — per
    /// staged envelope, the fixed struct plus the sub-span and
    /// dependency heap. Boundary-scoped (drained by the capture; a
    /// crash loses it honestly — P0-5): bounded by one capture
    /// boundary's batch, never by history.
    pub staged_residency_bytes: u64,
    /// (R07) The retained unresolved canonical attempt's ESTIMATED
    /// resident bytes — the pending slot's single retained copy (the
    /// revision record with its idempotency-key/content-ref/
    /// dependency heap, the batch content identity, the per-key
    /// evidence with the coverage heap, and the frozen ticks).
    /// Attempt-scoped: ZERO whenever no attempt is retained (the
    /// P3-L3 single-copy shape — at most one live attempt exists).
    pub pending_residency_bytes: u64,
    /// (R07) The journal's decoded committed history's ESTIMATED
    /// resident bytes — the in-memory T1 state the session holds:
    /// per committed transaction, the fixed skeleton, the COMPLETE
    /// envelopes (fixed struct + sub-span and dependency heap), the
    /// plan, the frontier, and the dependency heap; per cancellation,
    /// the record and its detail; plus the committed-index,
    /// canceled-id, and session-acknowledgment lookups (the formula
    /// lives at [`T1Journal::decoded_residency_bytes`]). Linear in
    /// the generation's committed transactions; bounded
    /// generationally by the rotation.
    pub journal_residency_bytes: u64,
    /// (CA-17 stage 2) Whether a rotation-authored confirmed ledger
    /// bounds this store's resident set (the eviction regime's
    /// observable: `false` on every pre-eviction save — the full
    /// walk, the complete map).
    pub cold_boundary: bool,
    /// (CA-17 stage 2) The cold store's cumulative covered
    /// identities (the newest ledger directory's count — the sketch's
    /// load-factor input).
    pub cold_ledger_cumulative: u64,
    /// (CA-17 stage 2) The cold membership sketch's resident bits
    /// (the FIXED budget — [`crate::residency::CONFIRMED_LEDGER_BLOOM_BITS`]
    /// when a ledger bounds the store, zero otherwise). The one
    /// history-scaled term the eviction deliberately retains: ~1.25
    /// bytes per covered identity against the map's ~200.
    pub cold_bloom_bits: u64,
    /// (CA-17 stage 2) Whether the cold membership sketch is
    /// saturated past its documented budget (under 4 bits per
    /// covered identity — REPORTED, never silently accepted; a
    /// saturated sketch costs segment reads, never correctness).
    pub cold_bloom_saturated: bool,
    /// (CA-17 stage 2) The restage cache's current population (the
    /// LRU-bounded cold-restored entries beyond the
    /// unresolved-obligation pins).
    pub restaged_entries: u64,
    /// (CA-17 stage 2) The restage cache's documented bound
    /// ([`CONFIRMED_RESTAGED_RETAINED`]).
    pub restaged_bound: u64,
    /// (CA-17 stage 2) Cumulative cold-restored entries since open
    /// (the restage path's work observability).
    pub restaged_total: u64,
    /// (CA-17 stage 2) Cumulative evicted confirmed entries since
    /// open (the eviction sweep's and the restage bound's total).
    pub evicted_confirmed_total: u64,
    /// (CA-17 stage 2) Cumulative cold lookups since open (the
    /// cold-miss cost row's denominator).
    pub cold_lookups: u64,
    /// (CA-17 stage 2) Cumulative cold misses — the sketch-negative
    /// terminals — since open (the bounded-miss row's numerator: a
    /// miss costs one head read and k hash checks, never a segment
    /// read, never a descent).
    pub cold_misses: u64,
}

impl RetentionStats {
    /// The settled population — the watermark plus the out-of-order
    /// bitmap.
    pub fn settled_transactions(&self) -> u64 {
        self.settled_watermark + self.settled_above_watermark
    }
}

impl CommitAuthority {
    /// Opens the authority half: the journal's committed transactions
    /// seed the per-key tracking (the T1 state is durable across
    /// sessions).
    pub fn open(journal: T1Journal) -> Self {
        let mut authority = CommitAuthority {
            journal,
            staged: Vec::new(),
            keys: BTreeMap::new(),
            // (P3-L6) The watermark starts at zero: settlement is
            // derived state, re-proven by the first actionable scan
            // of the session (O(journal) once — the same
            // honest-cost tradition as the verifier's session-open
            // chain walk; sessions that never commit never pay it).
            settled_watermark: 0,
            settled_above: HashSet::new(),
            newly_settled_keys: Vec::new(),
            scan_transactions: 0,
            scan_envelopes: 0,
        };
        for transaction in authority.journal.transactions() {
            for envelope in &transaction.envelopes {
                authority.keys.entry(envelope.id).or_insert(KeyStatus {
                    phase: KeyPhase::JournaledT1,
                    transaction: Some(transaction.id),
                    revision: None,
                });
            }
        }
        authority
    }

    /// The authority's journal (read-only access — the rotation's
    /// classification and the diagnostics read the durable T1
    /// state; the instance and its sidecar lock stay owned here).
    pub fn journal(&self) -> &T1Journal {
        &self.journal
    }

    /// Stages one consequential envelope — the in-memory accrual
    /// (never guaranteed across a crash). A tracked identity staged
    /// again with different content is a conflicting reuse and fails
    /// closed; a byte-identical restage is a no-op.
    pub fn stage(&mut self, envelope: ConsequenceEnvelope) -> Result<(), PipelineError> {
        envelope.canonical_bytes().map_err(PipelineError::Format)?;
        if self.keys.contains_key(&envelope.id) {
            if self.staged.iter().any(|staged| staged == &envelope) {
                return Ok(());
            }
            return Err(PipelineError::ConflictingReuse { id: envelope.id });
        }
        self.keys.insert(
            envelope.id,
            KeyStatus {
                phase: KeyPhase::InMemory,
                transaction: None,
                revision: None,
            },
        );
        self.staged.push(envelope);
        Ok(())
    }

    /// Discards staged (in-memory, uncaptured) envelopes for the given
    /// identities — the failed-boundary path: effects staged but never
    /// captured are in-memory pending only; discarding them never
    /// touches journaled or confirmed keys (P0-5 — in-memory state is
    /// honestly lost). A retried boundary re-stages identical bytes.
    pub fn discard_staged(&mut self, ids: &[ConsequenceId]) {
        self.staged.retain(|envelope| !ids.contains(&envelope.id));
        for id in ids {
            if let Some(status) = self.keys.get(id)
                && status.phase == KeyPhase::InMemory
            {
                self.keys.remove(id);
            }
        }
    }

    /// The capture boundary: journals the staged consequences as one
    /// T1 transaction (the receipt returns only after the journal's
    /// fsync). An ambiguous commit outcome is reconciled immediately
    /// — reread and verified, never guessed; the recovery of a valid
    /// committed frame is **not** a fabricated acknowledgment. An
    /// aborted capture is retry-safe with the staged set retained.
    pub fn capture(
        &mut self,
        position: SourcePosition,
        classification: DurabilityClass,
        dependencies: Vec<TransactionId>,
        frontier: Vec<FrontierEntry>,
        plan: Vec<u8>,
    ) -> Result<CaptureReceipt, PipelineError> {
        // (nov29audit PERSIST-10) The staged batch MOVES into the
        // append input (`mem::take` — the audit's fix: no deep
        // clone). On every failure path it is restored intact —
        // the abort is retry-safe with the staged set retained,
        // exactly the pre-fix contract — and on success it lives on
        // as the journal's committed state through the append's own
        // move. The staged identities are snapshotted for the
        // post-commit key-phase update: the ids the drain below
        // iterated, now that the envelopes themselves belong to the
        // journal.
        let mut input = TransactionInput {
            envelopes: std::mem::take(&mut self.staged),
            position,
            classification,
            dependencies,
            frontier,
            plan,
        };
        let staged_ids: Vec<ConsequenceId> =
            input.envelopes.iter().map(|envelope| envelope.id).collect();
        let receipt = match self.journal.append_transaction(&mut input) {
            Ok(receipt) => CaptureReceipt {
                journal: receipt,
                reconciled: false,
            },
            Err(JournalError::AmbiguousCommit { .. }) => {
                // The input is intact here — the ambiguous window
                // returns before the committed-state move — so
                // reconciliation sees the attempted payload exactly
                // as before.
                let reconciled = match self.journal.reconcile_write(&input) {
                    Ok(WriteReconciliation::Committed { receipt }) => receipt,
                    Ok(WriteReconciliation::NotCommitted) => {
                        self.staged = std::mem::take(&mut input.envelopes);
                        return Err(PipelineError::CaptureAborted);
                    }
                    // A different consequential payload is committed
                    // under this identity — the attempt is NOT durable
                    // and can never be: fail closed, never retry as
                    // though it were the same attempt.
                    Ok(WriteReconciliation::ConflictingPayload { id }) => {
                        self.staged = std::mem::take(&mut input.envelopes);
                        return Err(PipelineError::Journal(JournalError::ConflictingPayload {
                            id,
                        }));
                    }
                    Err(error) => {
                        self.staged = std::mem::take(&mut input.envelopes);
                        return Err(PipelineError::Journal(error));
                    }
                };
                CaptureReceipt {
                    journal: reconciled,
                    reconciled: true,
                }
            }
            Err(JournalError::AbortedBeforeCommit { .. }) => {
                self.staged = std::mem::take(&mut input.envelopes);
                return Err(PipelineError::CaptureAborted);
            }
            Err(other) => {
                self.staged = std::mem::take(&mut input.envelopes);
                return Err(PipelineError::Journal(other));
            }
        };
        for id in staged_ids {
            self.keys.insert(
                id,
                KeyStatus {
                    phase: KeyPhase::JournaledT1,
                    transaction: Some(receipt.journal.id),
                    revision: None,
                },
            );
        }
        Ok(receipt)
    }

    /// Appends a validated, durable, reason-coded cancellation for a
    /// journaled transaction (the authority proxies the journal —
    /// supersession is the explicit durable record, never a higher
    /// sequence).
    pub fn cancel_transaction(
        &mut self,
        target: TransactionId,
        reason: CancellationReason,
        detail: &[u8],
    ) -> Result<u64, PipelineError> {
        let sequence = self.journal.append_cancellation(target, reason, detail)?;
        Ok(sequence)
    }

    /// The application reports effects applied to the live
    /// authoritative state (the pending-vs-confirmed distinction —
    /// never conflated with durability). A key must be journaled
    /// first (durable-before-discard).
    pub fn mark_applied(&mut self, keys: &[ConsequenceId]) -> Result<(), PipelineError> {
        for id in keys {
            let Some(status) = self.keys.get(id) else {
                return Err(PipelineError::UnknownKey { id: *id });
            };
            match status.phase {
                KeyPhase::InMemory => {
                    return Err(PipelineError::AppliedBeforeJournal { id: *id });
                }
                KeyPhase::JournaledT1 => {}
                KeyPhase::AppliedToLivePending | KeyPhase::InConfirmedChain => {}
            }
        }
        for id in keys {
            if let Some(status) = self.keys.get_mut(id)
                && status.phase == KeyPhase::JournaledT1
            {
                status.phase = KeyPhase::AppliedToLivePending;
            }
        }
        Ok(())
    }

    /// One key's pipeline view.
    pub fn status(&self, id: ConsequenceId) -> Option<KeyStatus> {
        self.keys.get(&id).cloned()
    }

    /// Collects the actionable, unconfirmed journaled keys — the
    /// batch candidates — over a confirmed VIEW (the verifier's truth
    /// through the synchronous facade; a receipt-fed mirror in a
    /// future actor composition — the verifier's own remaining-keys
    /// filter corrects any over-inclusion, never trusting the view).
    /// A key claimed by two journal transactions is a conflicting
    /// reuse and fails closed.
    ///
    /// (P3-L6) THE SETTLED-TRANSACTION WATERMARK: the scan starts at
    /// the watermark (every transaction below the mark is settled and
    /// never revisited) and skips the settled-bitmap's out-of-order
    /// entries — the per-commit cost is proportional to the UNSETTLED
    /// window, not the total history. A transaction settles during
    /// the scan when it is durably canceled or when EVERY envelope is
    /// confirmed under exact provenance (the check this very scan
    /// performs — the settlement proof is per-transaction and
    /// independent, so settlements recorded before a later
    /// transaction's failure stand). Settlements accumulate into the
    /// shed-eligibility drain the facade's post-commit composition
    /// consumes; canceled settlements mark the watermark but feed no
    /// shed eligibility (a canceled transaction's keys are never
    /// confirmed — the batch excludes them). The mark advances only
    /// through settled transactions — an unconfirmed transaction
    /// HOLDS it, fail-closed.
    pub fn collect_actionable(
        &mut self,
        confirmed: &dyn ConfirmedView,
    ) -> Result<BTreeMap<ConsequenceId, AttemptedKey>, PipelineError> {
        let mut keys: BTreeMap<ConsequenceId, AttemptedKey> = BTreeMap::new();
        // The journal borrow is field-disjoint from every watermark
        // mutation below (NLL tracks the paths; no whole-self method
        // call happens while the slice is live).
        let transactions = self.journal.transactions();
        for transaction in transactions.iter().skip(self.settled_watermark) {
            self.scan_transactions += 1;
            // The settled-bitmap skip (out-of-order settlements the
            // mark has not absorbed).
            if self.settled_above.contains(&transaction.id) {
                continue;
            }
            if !self.journal.is_actionable(transaction.id) {
                // Durably canceled — permanently un-actionable
                // (cancellations are append-only): settle it for the
                // scan, no shed eligibility (its keys are never
                // confirmed).
                self.settled_above.insert(transaction.id);
                continue;
            }
            let mut settled = true;
            for envelope in &transaction.envelopes {
                self.scan_envelopes += 1;
                let effect = envelope
                    .effect_commitment()
                    .map_err(PipelineError::Format)?;
                if let Some(entry) = confirmed.confirmed(&envelope.id) {
                    // Exact provenance: the journal envelope must
                    // match the canonical entry — the same producing
                    // transaction, coverage, and EFFECT COMMITMENT
                    // (identity-level equality is content-blind; the
                    // effect commitment binds the actual authoritative
                    // effects); a mismatch is a conflicting claim,
                    // never silently skipped. A matching entry is one
                    // envelope's settlement proof — the coverage is
                    // guaranteed present here: a shed entry's producer
                    // is settled (this transaction would have been
                    // skipped), and a foreign entry naming a DIFFERENT
                    // producing transaction fails on the transaction
                    // arm before coverage is compared.
                    if entry.transaction == transaction.id
                        && entry.coverage == envelope.sub_spans
                        && entry.effect == effect
                    {
                        continue;
                    }
                    return Err(PipelineError::ConfirmedProvenanceMismatch { id: envelope.id });
                }
                settled = false;
                if keys.contains_key(&envelope.id) {
                    return Err(PipelineError::ConflictingReuse { id: envelope.id });
                }
                keys.insert(
                    envelope.id,
                    (envelope.sub_spans.clone(), transaction.id, effect),
                );
            }
            if settled {
                // THE SETTLEMENT: every envelope chain-confirmed under
                // exact provenance — the transaction's keys can never
                // become actionable again (confirmation is monotone
                // and the journal is append-only), so the scan will
                // never need to re-verify them. The identities feed
                // the shed-eligibility drain.
                self.settled_above.insert(transaction.id);
                self.newly_settled_keys
                    .extend(transaction.envelopes.iter().map(|envelope| envelope.id));
            }
        }
        // The mark advances through the settled prefix only — an
        // unconfirmed transaction holds it (fail-closed), and the
        // bitmap keeps the out-of-order settlements above it.
        while self.settled_watermark < transactions.len()
            && self
                .settled_above
                .contains(&transactions[self.settled_watermark].id)
        {
            self.settled_above
                .remove(&transactions[self.settled_watermark].id);
            self.settled_watermark += 1;
        }
        Ok(keys)
    }

    /// (P3-L6) Drains the envelope identities of the transactions the
    /// actionable scans settled since the last drain — the coverage
    /// shed's eligibility input. The facade's post-commit composition
    /// drains per commit; a direct half-composition that never drains
    /// forfeits the shed for those settlements (the coverage stays
    /// retained — never a correctness effect).
    fn take_newly_settled_keys(&mut self) -> Vec<ConsequenceId> {
        std::mem::take(&mut self.newly_settled_keys)
    }

    /// (CA-17 stage 2) The post-rotation tracked-key reseed — the
    /// map rebuilt from the rotation's RETAINED transactions exactly
    /// as a fresh open seeds it (the crossing's own post-flip reopen
    /// is idempotent with this). The retired transactions' identities
    /// leave the unresolved-obligation pin set here, making the
    /// rotation's eviction sweep real for direct persist consumers
    /// too. The phases reseed conservatively (`JournaledT1`); the
    /// caller's post-sweep promotion restores the confirmed ones.
    pub(crate) fn reseed_retained(&mut self, retained: &[crate::journal::CommittedTransaction]) {
        let mut keys = BTreeMap::new();
        for transaction in retained {
            for envelope in &transaction.envelopes {
                keys.insert(
                    envelope.id,
                    KeyStatus {
                        phase: KeyPhase::JournaledT1,
                        transaction: Some(transaction.id),
                        revision: None,
                    },
                );
            }
        }
        self.keys = keys;
        // The reseeded journal view: the watermark restarts at zero
        // (settlement is lazily re-proven by the first scan — the
        // fresh-open discipline; the settled-bitmap and the pending
        // drain reset with it).
        self.settled_watermark = 0;
        self.settled_above.clear();
        self.newly_settled_keys.clear();
    }

    /// (CA-17 stage 2) The unsettled window's identities — the
    /// actionable scan's own range (the watermark's suffix, skipping
    /// the settled-bitmap's members): the commit path's pre-restage
    /// set. Bounded by the watermark's own window discipline, never
    /// the lifetime history.
    pub(crate) fn unsettled_window_ids(&self) -> Vec<ConsequenceId> {
        let mut ids = Vec::new();
        for transaction in self
            .journal
            .transactions()
            .iter()
            .skip(self.settled_watermark)
        {
            if self.settled_above.contains(&transaction.id) {
                continue;
            }
            ids.extend(transaction.envelopes.iter().map(|envelope| envelope.id));
        }
        ids
    }

    /// The producing transactions' journal position ticks for one
    /// collected key set — everything the submission derives from the
    /// journal, frozen into the immutable request (a transaction's
    /// position is fixed at capture, so this snapshot equals any
    /// later live lookup).
    pub fn transaction_ticks(
        &self,
        keys: &BTreeMap<ConsequenceId, AttemptedKey>,
    ) -> BTreeMap<TransactionId, u64> {
        let mut ticks: BTreeMap<TransactionId, u64> = BTreeMap::new();
        for (_, transaction, _) in keys.values() {
            // (P3-L3) The committed-index lookup replaces the per-key
            // linear scan over every committed transaction
            // (O(keys × transactions) → O(keys · log transactions));
            // an identity outside the committed set still freezes
            // nothing — the same absence the linear find produced.
            if let Some(position) = self.journal.transaction_position(*transaction) {
                ticks.insert(*transaction, position.tick);
            }
        }
        ticks
    }

    /// (R07) The tracked-key map's estimated resident bytes — the
    /// CA-17 formula discipline: per entry, the `KeyStatus` fixed
    /// fields, the `ConsequenceId` key, and the map's amortized
    /// per-entry node share. An ESTIMATE (std's exact node occupancy
    /// is its own business); the structural claim — linear in the
    /// generation's journaled identities at fixed live obligations —
    /// is pinned by the residency module's R07 census test.
    pub(crate) fn tracked_residency_bytes(&self) -> u64 {
        const BTREE_ENTRY_OVERHEAD: u64 = 48;
        (std::mem::size_of::<ConsequenceId>() as u64
            + std::mem::size_of::<KeyStatus>() as u64
            + BTREE_ENTRY_OVERHEAD)
            * self.keys.len() as u64
    }

    /// (R07) The staged accrual's estimated resident bytes — per
    /// staged envelope, the fixed struct plus the sub-span and
    /// dependency heap (the same formula discipline). The
    /// boundary-scoped surface: a crash loses it honestly (P0-5), so
    /// it is bounded by one capture boundary's batch, never by
    /// history.
    pub(crate) fn staged_residency_bytes(&self) -> u64 {
        let fixed = std::mem::size_of::<ConsequenceEnvelope>() as u64;
        let span = std::mem::size_of::<ClassifiedSpan>() as u64;
        let id = std::mem::size_of::<ConsequenceId>() as u64;
        self.staged
            .iter()
            .map(|envelope| {
                fixed
                    + envelope.sub_spans.capacity() as u64 * span
                    + envelope.dependencies.capacity() as u64 * id
            })
            .sum()
    }

    /// Promotes every tracked key the view holds confirmed evidence
    /// for — today's walk-closing promotion loop, run by the facade
    /// exactly when a walk completed (idempotent; the entry's
    /// confirming revision is the validated one).
    pub fn promote_from(&mut self, confirmed: &dyn ConfirmedView) {
        for (id, status) in &mut self.keys {
            if let Some(entry) = confirmed.confirmed(id) {
                status.phase = KeyPhase::InConfirmedChain;
                status.revision = Some(entry.revision);
            }
        }
    }
}

impl<M: CanonicalMedium> ConfirmedView for CommitVerifier<M> {
    fn confirmed(&self, id: &ConsequenceId) -> Option<&ConfirmedEntry> {
        self.confirmed.get(id)
    }
}

/// The attempted keys still unconfirmed after a re-filter (the rebase
/// set — identical identities and coverages) over a confirmed VIEW. A
/// foreign confirmation satisfies the local attempt only under EXACT
/// provenance equivalence: the canonical entry must carry the
/// attempt's own producing transaction, coverage, and EFFECT
/// COMMITMENT — a mismatched transaction, coverage, or
/// consequential payload is a conflicting claim, never silently
/// absorbed.
fn remaining_keys(
    attempted: BTreeMap<ConsequenceId, AttemptedKey>,
    confirmed: &dyn ConfirmedView,
) -> Result<BTreeMap<ConsequenceId, AttemptedKey>, PipelineError> {
    let mut remaining = BTreeMap::new();
    for (id, (coverage, transaction, effect)) in attempted {
        if let Some(entry) = confirmed.confirmed(&id) {
            if entry.transaction == transaction
                && entry.coverage == coverage
                && entry.effect == effect
            {
                // Confirmed by another writer's batch carrying
                // exactly this attempt — never re-submitted; the
                // per-key status promotes.
                continue;
            }
            return Err(PipelineError::ConfirmedProvenanceMismatch { id });
        }
        remaining.insert(id, (coverage, transaction, effect));
    }
    Ok(remaining)
}

impl<M: CanonicalMedium> CommitVerifier<M> {
    /// (F4-R11-B) The verifier's canonical medium — crate-private
    /// (the session-bound rotation's binding probe).
    pub(crate) fn medium_mut(&mut self) -> &mut M {
        &mut self.medium
    }
    /// Opens the verifier: the session-open chain walk (O(chain),
    /// documented honestly — never per tick) collects every
    /// chain-confirmed key from the `consequence-batch/2` objects and
    /// establishes the founding authority.
    pub fn open(medium: M) -> Result<Self, PipelineError> {
        let mut verifier = Self::unwalked(medium)?;
        verifier.walk_chain()?;
        Ok(verifier)
    }

    /// (FA-07X) The indexed open: the verifier's session-open
    /// collection over the walk-proven [`WalkIndex`] — the SAME
    /// per-reference classification, batch decode, cold-ledger
    /// boundary detection, and founding establishment the walk's own
    /// collection performs, iterated over the content-bearing
    /// revisions the medium's mandatory cold walk already read and
    /// hash-verified (zero additional record reads — the recovery's
    /// flat shape). The head-drift guard first: the medium's
    /// observed head must still equal the walked head (the FA-07
    /// anchor's own theorem — a foreign or uncertain append between
    /// the walk and this open moves `meta.head`, and any drift runs
    /// the verifier's OWN walk, exactly the pre-index shape for
    /// every chain ever written).
    pub fn open_indexed(medium: M, index: &WalkIndex) -> Result<Self, PipelineError> {
        let mut verifier = Self::unwalked(medium)?;
        let observed = verifier.medium.head()?;
        if observed != index.head {
            verifier.walk_chain()?;
            return Ok(verifier);
        }
        verifier.collect_indexed(index)?;
        Ok(verifier)
    }

    /// The unwalked verifier skeleton both opens share.
    fn unwalked(medium: M) -> Result<Self, PipelineError> {
        let tier = medium.durability_tier();
        Ok(CommitVerifier {
            medium,
            confirmed: BTreeMap::new(),
            cold_ledger: None,
            restaged_ids: HashSet::new(),
            restaged_order: VecDeque::new(),
            restaged_total: 0,
            evicted_total: 0,
            cold_lookups: 0,
            cold_misses: 0,
            founding_id: None,
            shed_eligible: VecDeque::new(),
            shed_coverage: HashSet::new(),
            shed_coverage_total: 0,
            verified_head: None,
            verified_epoch: 0,
            founding: None,
            pending: None,
            tier,
            walk_rounds: 0,
        })
    }

    /// (FA-07X) The walk's collection pass over the indexed
    /// revisions — the mirror of [`Self::walk_chain`]'s descent and
    /// collection over pre-read records: the boundary scan
    /// (newest-first, the descent's own order) classifies each
    /// reference and stops at the cold-ledger directory exactly
    /// where the descent stopped; the collection (oldest-first, the
    /// walked chain's `rev()` order) establishes the founding and
    /// inserts every batch-confirmed key with the same
    /// exact-provenance conflict refusal. Every object the
    /// collection consumes is read back through the medium's FULL
    /// verified reads (`classify_object`, the consumed-object
    /// `read_object`) — the S6-C4 within-walk memo discipline
    /// preserved (one verified classification per object per walk).
    fn collect_indexed(&mut self, index: &WalkIndex) -> Result<(), PipelineError> {
        if index.head.is_none() {
            // The unfounded medium: the walk's own early return (no
            // collection, no completed-walk round).
            return Ok(());
        }
        let mut classified: HashMap<Hash, ObjectClass> = HashMap::new();
        // The boundary scan (newest-first — the descent's order).
        let mut boundary: Option<usize> = None;
        for (position, revision) in index.revisions.iter().enumerate() {
            if let Some(object) = revision.content_refs.first() {
                let class = self.classify_once(object, &mut classified)?;
                if class.domain.as_deref() == Some(CHECKPOINT_METADATA_DOMAIN) {
                    // The descent decoded the table for its gap
                    // crossing; the indexed collection's gaps were
                    // already crossed by the index's own walk — the
                    // decode stays as the same defensive refusal door
                    // the walk's decode was.
                    let bytes = self.read_verified(object)?;
                    CheckpointMetadata::decode(&bytes).map_err(PipelineError::Format)?;
                }
            }
            for object in &revision.content_refs {
                let class = self.classify_once(object, &mut classified)?;
                if class.domain.as_deref() != Some(crate::residency::CONFIRMED_LEDGER_DOMAIN) {
                    continue;
                }
                let bytes = self.read_verified(object)?;
                if !crate::residency::is_ledger_directory(&bytes) {
                    // A segment object: referenced by the ledger
                    // revision, hash-verified by the classification —
                    // never decoded here.
                    continue;
                }
                // (FA-07X review remediation 2) EVERY directory of the
                // boundary record is scanned — the walk's own descent
                // never stops at the first: the LAST directory wins,
                // and a CONFLICTING founding refuses exactly where
                // the walk refuses.
                let directory = crate::residency::ConfirmedLedgerDirectory::decode(&bytes)
                    .map_err(PipelineError::Format)?;
                match (&self.founding, self.founding_id) {
                    (None, _) | (_, None) => {
                        self.founding = Some((directory.authority, directory.campaign_id.clone()));
                        self.founding_id = Some(directory.founding);
                    }
                    (Some((authority, campaign)), Some(founding_id)) => {
                        if directory.authority != *authority
                            || directory.campaign_id != *campaign
                            || directory.founding != founding_id
                        {
                            return Err(PipelineError::Medium(MediumError::Chain {
                                rule: "confirmed-ledger/founding-mismatch",
                            }));
                        }
                    }
                }
                self.cold_ledger = Some(crate::residency::ColdLedger {
                    boundary: revision.id,
                    directory_hash: *object,
                    directory,
                });
                boundary = Some(position);
            }
            if boundary.is_some() {
                break;
            }
        }
        // The collection (oldest-first — the walked chain's `rev()`
        // order; the boundary record inclusive, nothing below it).
        let end = boundary.map_or(index.revisions.len(), |boundary| boundary + 1);
        for revision in index.revisions[..end].iter().rev() {
            if let Some((authority, campaign_id)) = &revision.founding {
                self.founding = Some((*authority, campaign_id.clone()));
                self.founding_id = Some(revision.id);
            }
            for content in &revision.content_refs {
                let class = self.classify_once(content, &mut classified)?;
                if class.domain.as_deref() == Some(CONSEQUENCE_BATCH_DOMAIN) {
                    let bytes = self.read_verified(content)?;
                    let batch = ConsequenceBatch::decode(&bytes).map_err(PipelineError::Format)?;
                    for entry in batch.entries {
                        if let Some(existing) = self.confirmed.get(&entry.id) {
                            // Conflicting reuse of a ConsequenceId
                            // across valid canonical batches: two
                            // chain revisions claim the same identity.
                            // The exact-provenance standard rejects
                            // the second — never overwriting the first
                            // revision's evidence, never guessing
                            // which is authoritative.
                            return Err(PipelineError::CanonicalIdentityConflict {
                                id: entry.id,
                                first_revision: existing.revision,
                                second_revision: revision.id,
                            });
                        }
                        self.confirmed.insert(
                            entry.id,
                            ConfirmedEntry {
                                coverage: entry.coverage,
                                transaction: entry.transaction,
                                effect: entry.effect,
                                revision: revision.id,
                                epoch: revision.epoch,
                            },
                        );
                    }
                }
            }
        }
        // The walked head (the per-record tracking ends at the head).
        self.verified_head = index.head;
        self.verified_epoch = index.epoch;
        // A completed walk (today's walk-closing promotion trigger —
        // the facade promotes tracked keys exactly when this
        // advances).
        self.walk_rounds += 1;
        Ok(())
    }

    /// The retained unresolved canonical attempt's revision, if any.
    pub fn pending_revision(&self) -> Option<Hash> {
        self.pending.as_ref().map(|attempt| attempt.record.id())
    }

    /// (CA-17 stage 2) The retained attempt's attempted identities —
    /// the unresolved obligations the retry and reconciliation paths
    /// must hold resident.
    pub(crate) fn pending_attempt_keys(&self) -> Vec<ConsequenceId> {
        self.pending
            .as_ref()
            .map(|attempt| attempt.keys.keys().copied().collect())
            .unwrap_or_default()
    }

    /// The trusted cursor (the last walk-processed revision — the
    /// append basis; `None` on an unfounded medium).
    pub fn verified_head(&self) -> Option<Hash> {
        self.verified_head
    }

    /// Completed walks — the facade's promotion trigger (today's
    /// walk-closing promotion loop ran precisely per completed walk).
    pub fn completed_walks(&self) -> u64 {
        self.walk_rounds
    }

    /// Processes one immutable commit request to a terminal outcome:
    /// the remaining-keys filter (exact provenance against THIS
    /// truth — a view that over-included is corrected here, never
    /// trusted), then the submit/rebase machinery.
    pub fn submit(&mut self, request: CommitRequest) -> Result<CommitOutcome, PipelineError> {
        if let Some(pending) = &self.pending {
            return Err(PipelineError::AttemptUnresolved {
                revision: pending.record.id(),
            });
        }
        let Some(parent) = self.verified_head else {
            return Err(PipelineError::UnfoundedMedium);
        };
        let attempted: Vec<ConsequenceId> = request.keys.keys().copied().collect();
        let keys = remaining_keys(request.keys, self)?;
        if keys.is_empty() {
            // Every requested key is already chain-confirmed under
            // exact provenance (a lagged view's over-inclusion,
            // corrected here — unreachable through the synchronous
            // facade, whose collection runs over this same truth and
            // reports NothingPending first).
            let receipt = self.foreign_receipt(attempted)?;
            return Ok(CommitOutcome::Confirmed(receipt));
        }
        self.submit_keys(keys, parent, &request.ticks)
    }

    /// Reconciles a retained unknown attempt under the medium's lock:
    /// `Installed` still requires the full read-back walk and the
    /// individual per-key validation before confirmation; otherwise
    /// the attempt is retained (retry-safe or unverifiable — never
    /// falsely confirmed).
    ///
    /// PP-B4 checkpoint 2's exception safety: the verification runs on
    /// a CLONE — the slot keeps the candidate until confirmation
    /// succeeds, so a readback failure (worker death included) retains
    /// it, never a discarded unresolved obligation.
    pub fn reconcile(&mut self) -> Result<ReconcileOutcome, PipelineError> {
        let Some(attempt) = self.pending.clone() else {
            return Ok(ReconcileOutcome::NothingPending);
        };
        let candidate = attempt.record.id();
        match self.medium.reconcile_unknown(&candidate)? {
            Reconciliation::Installed { .. } => {
                let CommitOutcome::Confirmed(receipt) = self.confirm(&attempt)? else {
                    unreachable!("confirm returns Confirmed or errors");
                };
                self.pending = None;
                Ok(ReconcileOutcome::Confirmed(receipt))
            }
            Reconciliation::NotInstalled { .. } => Ok(ReconcileOutcome::NotInstalled),
            Reconciliation::Unverifiable { reason } => {
                Ok(ReconcileOutcome::Unverifiable { reason })
            }
        }
    }

    /// Retries a retained attempt (after `NotInstalled`, or a stale
    /// parent): re-walks the chain first (determining keys another
    /// writer may have confirmed — never re-submitted), then
    /// re-submits the remaining per-key identities — the same record
    /// bytes when the parent still matches, the rebase (identical
    /// identities and coverages, new parent) when it does not.
    ///
    /// PP-B4 checkpoint 2's exception safety: the ORIGINAL candidate
    /// stays in the slot through every pre-submission fallible step
    /// (the walk, the remaining-keys derivation, the foreign receipt —
    /// the slot clears only after that receipt verifies); the
    /// re-submission then owns the transition — a definite pre-commit
    /// failure of candidate B leaves the original A (its
    /// `NotInstalled` disposition stands; a later retry re-derives),
    /// while any possibly-installed B REPLACES A (append_for's
    /// write-at-uncertainty-or-acceptance) and is never overwritten
    /// back.
    pub fn retry(&mut self) -> Result<CommitOutcome, PipelineError> {
        let Some(attempt) = self.pending.clone() else {
            return Ok(CommitOutcome::NothingPending);
        };
        self.walk_chain()?;
        let attempted: Vec<ConsequenceId> = attempt.keys.keys().copied().collect();
        let remaining = remaining_keys(attempt.keys, self)?;
        if remaining.is_empty() {
            // Every attempted key is now chain-confirmed (another
            // writer's batch) — confirmed without our revision. The
            // slot clears ONLY after the receipt's verification.
            let receipt = self.foreign_receipt(attempted)?;
            self.pending = None;
            return Ok(CommitOutcome::Confirmed(receipt));
        }
        let parent = self.verified_head.ok_or(PipelineError::UnfoundedMedium)?;
        self.submit_keys(remaining, parent, &attempt.ticks)
    }

    /// Whether the identity is individually validated inside the
    /// verified canonical chain (the suppression authority) — the
    /// RESIDENT form: the session's verified map.
    ///
    /// (CA-17 stage 2) Under a rotation-authored cold boundary the
    /// resident map is keyed by UNRESOLVED OBLIGATIONS (the tracked
    /// keys, the pending attempt, the shed grace, the restage LRU) —
    /// never the lifetime count — so a `false` here is the
    /// documented cold-refusal for evicted history, NOT an
    /// authoritative absence: every identity an unresolved
    /// obligation references is restaged BEFORE any view derivation
    /// (the open restage, the commit pre-restage, the rotation
    /// pre-restage — the duplicate-consequence defense), and the
    /// authoritative chain-side answer for any identity is
    /// [`Self::cold_confirmed`] (the sketch-negative fast path plus
    /// the strictly point-verified restage). On a chain with no
    /// ledger (every pre-eviction save) the map is complete and this
    /// is the full authority, exactly as before.
    pub fn is_confirmed(&self, id: ConsequenceId) -> bool {
        self.confirmed.contains_key(&id)
    }

    /// One confirmed key's exact occurrence coverage (the suppression
    /// authority's span-exact form).
    ///
    /// (P3-L6) THE SHED CONTRACT: a settled producer's identity whose
    /// coverage detail was shed past the documented bound REFUSES
    /// (`None`) in-session — the membership ([`Self::is_confirmed`])
    /// survives, and the detail RE-DERIVES from the chain at the next
    /// session open (the walk's full batch collection — the recovery
    /// composition's fresh-open path); identities within the retained
    /// bound always answer with the full coverage.
    pub fn confirmed_coverage(&self, id: ConsequenceId) -> Option<&[ClassifiedSpan]> {
        if self.shed_coverage.contains(&id) {
            return None;
        }
        self.confirmed
            .get(&id)
            .map(|entry| entry.coverage.as_slice())
    }

    /// One confirmed key's producing transaction.
    pub fn confirmed_transaction(&self, id: ConsequenceId) -> Option<TransactionId> {
        self.confirmed.get(&id).map(|entry| entry.transaction)
    }

    /// The confirmed evidence export (the recovery composition's
    /// chain-side input).
    ///
    /// (P3-L6) THE SHED CONTRACT: identities whose coverage detail was
    /// shed past the documented bound are OMITTED — an export entry
    /// must carry the complete provenance or none (an empty-coverage
    /// export would misreport a span-bearing entry as a movement).
    /// The recovery composition runs over a FRESHLY OPENED pipeline
    /// by construction (the crossing's recovery driver opens the
    /// pipeline before consuming this export; its session walk
    /// re-derives every entry with full coverage), so the recovery's
    /// accountability never depends on shed detail; the shed
    /// population is reported in [`CommitPipeline::retention_stats`],
    /// never silent.
    ///
    /// (CA-17 stage 2) THE RECOVERY RESTORE: under a cold boundary
    /// the resident map holds only the unresolved obligations and
    /// the above-boundary collection — but the recovery composition
    /// consumes the FULL covered history (the lane-summary
    /// composition gate reconstructs the summarized coverage below
    /// the compaction boundary from this export). This export
    /// therefore first RESTORES every covered identity from the cold
    /// store — the rows grouped by confirming revision, each
    /// revision read ONCE and its batches decoded ONCE (the
    /// pre-eviction open's own cost shape, paid per recovery call,
    /// never per session) — strictly point-verified, fail-closed on
    /// any mismatch. The restored entries are restage-origin (the
    /// next commit's bound sweep re-evicts them past the documented
    /// LRU): the recovery session's transient is the honest cost the
    /// recovery always paid, never a standing residency.
    pub fn confirmed_evidence(
        &mut self,
    ) -> Result<BTreeMap<ConsequenceId, ConfirmedEvidence>, PipelineError> {
        self.restore_covered_for_recovery()?;
        Ok(self
            .confirmed
            .iter()
            .filter(|(id, _)| !self.shed_coverage.contains(id))
            .map(|(id, entry)| {
                (
                    *id,
                    ConfirmedEvidence {
                        coverage: entry.coverage.clone(),
                        transaction: entry.transaction,
                        effect: entry.effect,
                    },
                )
            })
            .collect())
    }

    /// (CA-17 stage 2) THE RECOVERY RESTORE — every cold-covered
    /// identity restored into the resident map with its FULL
    /// batch-verified coverage, grouped by confirming revision (one
    /// record read and one batch decode per revision — the
    /// pre-eviction open's cost shape). A revision absent under a
    /// sanctioned reclaim gap restores its membership with the
    /// coverage REFUSED (the shed contract); any readable-but-
    /// disagreeing evidence is the typed cold-evidence refusal.
    pub(crate) fn restore_covered_for_recovery(&mut self) -> Result<(), PipelineError> {
        if self.cold_ledger.is_none() {
            return Ok(());
        }
        let rows =
            crate::residency::collect_covered_rows(&mut self.medium, self.cold_ledger.as_ref())?;
        // Group the not-yet-resident rows by confirming revision —
        // the per-revision verification reads each record and batch
        // exactly once.
        let mut by_revision: BTreeMap<Hash, Vec<crate::residency::ConfirmedLedgerEntry>> =
            BTreeMap::new();
        for row in rows {
            match self.confirmed.get(&row.id) {
                // Already resident (the open restage or an
                // above-boundary collection): the resident entry IS
                // the answer for this identity.
                Some(_) => continue,
                None => {
                    by_revision.entry(row.revision).or_default().push(row);
                }
            }
        }
        for (revision, rows) in by_revision {
            match self.medium.read_record(&revision) {
                Ok(record) => {
                    if let Some(row) = rows.first()
                        && row.epoch != record.epoch
                    {
                        return Err(PipelineError::ColdEvidenceMismatch {
                            id: row.id,
                            detail: "the named revision's epoch disagrees with the ledger row"
                                .into(),
                        });
                    }
                    // One decode pass over the revision's content
                    // objects: the per-id claim index.
                    let mut claims: BTreeMap<
                        ConsequenceId,
                        (TransactionId, Hash, Vec<ClassifiedSpan>),
                    > = BTreeMap::new();
                    for content in &record.content_refs {
                        // (nov29audit PERSIST-17) The walk-core
                        // lock-free read: chain-published content.
                        let bytes = self.medium.read_object_unlocked(content)?;
                        let batch =
                            ConsequenceBatch::decode(&bytes).map_err(PipelineError::Format)?;
                        for entry in batch.entries {
                            claims.insert(
                                entry.id,
                                (entry.transaction, entry.effect, entry.coverage),
                            );
                        }
                    }
                    for row in rows {
                        let Some((transaction, effect, coverage)) = claims.remove(&row.id) else {
                            return Err(PipelineError::ColdEvidenceMismatch {
                                id: row.id,
                                detail: "the named revision's batches do not claim the identity"
                                    .into(),
                            });
                        };
                        if transaction != row.transaction || effect != row.effect {
                            return Err(PipelineError::ColdEvidenceMismatch {
                                id: row.id,
                                detail: "the named revision's batch claim disagrees with the \
                                         ledger row"
                                    .into(),
                            });
                        }
                        self.confirmed.insert(
                            row.id,
                            ConfirmedEntry {
                                coverage,
                                transaction: row.transaction,
                                effect: row.effect,
                                revision: row.revision,
                                epoch: row.epoch,
                            },
                        );
                        if self.restaged_ids.insert(row.id) {
                            self.restaged_total += 1;
                        }
                    }
                }
                // The sanctioned-gap policy (the restage
                // verification's own): the membership stands on the
                // chain-verified ledger, the coverage is refused.
                Err(MediumError::MissingObject { .. }) => {
                    for row in rows {
                        self.confirmed.insert(
                            row.id,
                            ConfirmedEntry {
                                coverage: Vec::new(),
                                transaction: row.transaction,
                                effect: row.effect,
                                revision: row.revision,
                                epoch: row.epoch,
                            },
                        );
                        self.shed_coverage.insert(row.id);
                        if self.restaged_ids.insert(row.id) {
                            self.restaged_total += 1;
                        }
                    }
                }
                Err(other) => return Err(other.into()),
            }
        }
        Ok(())
    }

    /// Every RESIDENT chain-confirmed identity (the session's map —
    /// under a cold boundary, the unresolved obligations plus the
    /// restage LRU; the authoritative chain-side answer per identity
    /// is [`Self::cold_confirmed`]).
    pub fn confirmed_keys(&self) -> Vec<ConsequenceId> {
        self.confirmed.keys().copied().collect()
    }

    /// (CA-17) The authenticated COLD membership/producer retrieval —
    /// the chain-side answer for one identity, derived WITHOUT the
    /// in-memory confirmed map. Under the residency design's stage 2
    /// (D-EE-11 item 3), this is the COLD PATH proper: when a
    /// rotation-authored confirmed ledger bounds the store, the
    /// answer comes from the resident claim or the ledger's
    /// sketch-accelerated exact lookup with the STRICT point
    /// verification (the entry's named confirming revision is read
    /// back and its batch's claim must match — a mismatch is a typed
    /// refusal, never a false confirmation; a sketch negative is
    /// proof of absence); on a chain with NO ledger (every
    /// pre-eviction save) this is the original full descent — the
    /// compatibility path, byte-identical to before. The
    /// conflicting-reuse refusal (two chain revisions claiming the
    /// identity, resident claim against ledger claim) fails closed
    /// with the walk's own error shape. An identity whose producing
    /// revision is absent under a sanctioned reclaim gap answers
    /// with the chain-verified membership and the coverage REFUSED
    /// (the shed's own contract shape — marked in the discriminator
    /// so a span-bearing entry can never be misread as a movement).
    pub fn cold_confirmed(
        &mut self,
        id: ConsequenceId,
    ) -> Result<Option<ConfirmedEntry>, PipelineError> {
        self.cold_lookups += 1;
        let answer = crate::residency::cold_lookup(
            &mut self.medium,
            self.cold_ledger.as_ref(),
            &self.confirmed,
            &self.shed_coverage,
            id,
        )?;
        match &answer {
            None => self.cold_misses += 1,
            Some(answer) => {
                if !answer.coverage_from_batch && self.shed_coverage.insert(id) {
                    self.shed_coverage_total += 1;
                }
            }
        }
        Ok(answer.map(|answer| answer.entry))
    }

    /// (CA-17 stage 2) Whether a rotation ledger bounds this store's
    /// resident set (the eviction regime's observable).
    pub(crate) fn cold_ledger(&self) -> Option<&crate::residency::ColdLedger> {
        self.cold_ledger.as_ref()
    }

    /// (CA-17 stage 2) THE PRE-RESTAGE — one batched cold restage for
    /// the requested identities missing from the resident map: the
    /// directory chain walked once, one segment read per intersecting
    /// range, every found row strictly point-verified. This is the
    /// duplicate-consequence defense's loading step: the actionable
    /// scan and the exact-provenance filters consult the RESIDENT map
    /// (an immutable `ConfirmedView`), so every identity an
    /// unresolved obligation references must be resident BEFORE the
    /// view derivation — restaged once, then pinned by the obligation
    /// until it settles.
    pub(crate) fn restage_missing(
        &mut self,
        requested: &[ConsequenceId],
    ) -> Result<(), PipelineError> {
        if self.cold_ledger.is_none() {
            // No ledger bounds the store: nothing was ever evicted —
            // the resident map is already complete.
            return Ok(());
        }
        let missing: Vec<ConsequenceId> = requested
            .iter()
            .copied()
            .filter(|id| !self.confirmed.contains_key(id))
            .collect();
        if missing.is_empty() {
            return Ok(());
        }
        let restaged = crate::residency::restage_from_cold(
            &mut self.medium,
            self.cold_ledger.as_ref(),
            &missing,
        )?;
        for row in restaged {
            // The missing filter precedes this insert and nothing
            // mutates the map in between; the defensive arm compares
            // rather than overwrites (a divergent resident entry is a
            // typed refusal, an identical one a no-op).
            match self.confirmed.get(&row.id) {
                Some(existing) => {
                    if existing.revision != row.answer.entry.revision
                        || existing.transaction != row.answer.entry.transaction
                        || existing.effect != row.answer.entry.effect
                    {
                        return Err(PipelineError::ColdEvidenceMismatch {
                            id: row.id,
                            detail: "the restage raced a divergent resident entry".into(),
                        });
                    }
                }
                None => {
                    self.confirmed.insert(row.id, row.answer.entry);
                }
            }
            if !row.answer.coverage_from_batch {
                self.shed_coverage.insert(row.id);
            }
            if self.restaged_ids.insert(row.id) {
                self.restaged_order.push_back(row.id);
                self.restaged_total += 1;
            }
        }
        Ok(())
    }

    /// (CA-17 stage 2) THE RESTAGE-CACHE BOUND — the LRU enforcement
    /// over the restaged entries beyond the unresolved-obligation
    /// pins (the pins keep their residency by obligation; the bound
    /// exists so query-heavy sessions cannot grow the map without
    /// limit through restaging alone).
    pub(crate) fn bound_restaged_cache(&mut self, pins: &HashSet<ConsequenceId>) {
        while self.restaged_order.len() > CONFIRMED_RESTAGED_RETAINED {
            let Some(oldest) = self.restaged_order.front().copied() else {
                break;
            };
            if pins.contains(&oldest) {
                // A pinned restaged entry is not LRU-managed: the pin
                // owns its residency; the slot leaves the order.
                self.restaged_order.pop_front();
                self.restaged_ids.remove(&oldest);
                continue;
            }
            self.restaged_order.pop_front();
            self.restaged_ids.remove(&oldest);
            self.confirmed.remove(&oldest);
            self.shed_coverage.remove(&oldest);
            self.evicted_total += 1;
        }
    }

    /// (CA-17 stage 2) THE EVICTION SWEEP — after a rotation authored
    /// its ledger (every resident entry is now covered by the
    /// cumulative cold store), drop every entry no unresolved
    /// obligation pins. The membership never disappears from the
    /// system: the cold path answers it (the sketch proves absence
    /// exactly; the exact lookup restages it on demand). Returns the
    /// evicted count (the observability surface).
    pub(crate) fn evict_ledger_covered(&mut self, pins: &HashSet<ConsequenceId>) -> u64 {
        if self.cold_ledger.is_none() {
            return 0;
        }
        let evictable: Vec<ConsequenceId> = self
            .confirmed
            .keys()
            .filter(|id| !pins.contains(*id))
            .copied()
            .collect();
        let evicted = evictable.len() as u64;
        for id in evictable {
            self.confirmed.remove(&id);
            // The shed discriminator and the grace queue are moot for
            // an evicted entry (the cold-refusal contract covers it);
            // dropping them bounds those surfaces too.
            self.shed_coverage.remove(&id);
            self.shed_eligible.retain(|eligible| *eligible != id);
            if self.restaged_ids.remove(&id) {
                self.restaged_order.retain(|tracked| *tracked != id);
            }
        }
        self.evicted_total += evicted;
        evicted
    }

    /// (CA-17 stage 2) The rotation authorship's delta input — the
    /// resident entries whose confirming revisions lie above the cold
    /// boundary (the restage-origin rows are excluded: already
    /// covered below), the exact identities this generation's ledger
    /// must name.
    pub(crate) fn ledger_delta(&self) -> BTreeMap<ConsequenceId, ConfirmedEntry> {
        self.confirmed
            .iter()
            .filter(|(id, _)| !self.restaged_ids.contains(*id))
            .map(|(id, entry)| (*id, entry.clone()))
            .collect()
    }

    /// (CA-17 stage 2) The founding snapshot (the ledger directory's
    /// authorship input — the walk-derived founding, `None` on an
    /// unfounded medium).
    pub(crate) fn founding_snapshot(&self) -> Option<(Hash, AuthorityMode, String)> {
        match (self.founding_id, &self.founding) {
            (Some(founding), Some((authority, campaign_id))) => {
                Some((founding, *authority, campaign_id.clone()))
            }
            _ => None,
        }
    }

    /// (CA-17 stage 2) The rotation driver's walk entry — absorbs the
    /// freshly authored ledger revision (the boundary advances, the
    /// founding consistency check runs, the sketch becomes the cold
    /// state).
    pub(crate) fn walk_chain_for_rotation(&mut self) -> Result<(), PipelineError> {
        self.walk_chain()
    }

    /// (CA-17) The confirmed map's estimated resident bytes — the
    /// documented formula: per entry, the fixed `ConfirmedEntry`
    /// fields (`size_of::<ConfirmedEntry>()`), the retained coverage
    /// spans (`capacity × size_of::<ClassifiedSpan>()`), the
    /// `ConsequenceId` key, and the map's amortized per-entry node
    /// share. An ESTIMATE (the map's exact node occupancy is std's
    /// own business); the structural claim it exists to measure —
    /// linear growth in confirmed history at fixed live obligations
    /// — is pinned by the residency module's tests.
    pub(crate) fn confirmed_residency_bytes(&self) -> u64 {
        const BTREE_ENTRY_OVERHEAD: u64 = 48;
        let fixed = std::mem::size_of::<ConfirmedEntry>() as u64
            + std::mem::size_of::<ConsequenceId>() as u64
            + BTREE_ENTRY_OVERHEAD;
        let span = std::mem::size_of::<ClassifiedSpan>() as u64;
        self.confirmed
            .values()
            .map(|entry| fixed + entry.coverage.capacity() as u64 * span)
            .sum()
    }

    /// (CA-17) The shed discriminator set's estimated resident bytes
    /// — one slot per shed identity (the key plus the set's amortized
    /// slot overhead): unbounded in the shed population today, the
    /// finding's second growth term.
    pub(crate) fn shed_residency_bytes(&self) -> u64 {
        const HASHSET_ENTRY_OVERHEAD: u64 = 32;
        (std::mem::size_of::<ConsequenceId>() as u64 + HASHSET_ENTRY_OVERHEAD)
            * self.shed_coverage.len() as u64
    }

    /// (R07) The retained unresolved canonical attempt's estimated
    /// resident bytes — the pending slot's single retained copy (the
    /// P3-L3 write-at-uncertainty-or-acceptance shape): the revision
    /// record (with its idempotency-key, content-ref, and dependency
    /// heap), the batch content identity, the per-key evidence (the
    /// identity, the tuple's fixed fields, the map's node share, and
    /// the coverage heap), and the frozen per-transaction ticks.
    /// Attempt-scoped by construction: ZERO whenever no attempt is
    /// retained, and at most ONE live attempt exists.
    pub(crate) fn pending_residency_bytes(&self) -> u64 {
        const BTREE_ENTRY_OVERHEAD: u64 = 48;
        let Some(attempt) = &self.pending else {
            return 0;
        };
        let mut total = std::mem::size_of::<RevisionRecord>() as u64
            + Hash::WIDTH
            + attempt
                .record
                .idempotency_key
                .as_ref()
                .map_or(0, |key| key.capacity() as u64)
            + attempt.record.content_refs.capacity() as u64 * Hash::WIDTH
            + attempt.record.depends_on.capacity() as u64 * Hash::WIDTH;
        let span = std::mem::size_of::<ClassifiedSpan>() as u64;
        for (coverage, _, _) in attempt.keys.values() {
            total += std::mem::size_of::<ConsequenceId>() as u64
                + std::mem::size_of::<AttemptedKey>() as u64
                + BTREE_ENTRY_OVERHEAD
                + coverage.capacity() as u64 * span;
        }
        total += (std::mem::size_of::<TransactionId>() as u64
            + std::mem::size_of::<u64>() as u64
            + BTREE_ENTRY_OVERHEAD)
            * attempt.ticks.len() as u64;
        total
    }

    /// What `Accepted` establishes on this medium.
    pub fn sync_tier(&self) -> SyncTier {
        self.tier
    }

    /// The founding authority mode and campaign id.
    pub fn authority(&self) -> Option<(AuthorityMode, &str)> {
        self.founding
            .as_ref()
            .map(|(mode, campaign)| (*mode, campaign.as_str()))
    }

    // ---------------------------------------------------------- internals

    /// Builds the batch for `keys`, submits it against `parent`, and
    /// handles the stale-rebase once. The idempotency key is the
    /// batch's content hash — the rebase preserves per-key
    /// identities, and the medium's chain-wide key uniqueness makes a
    /// double-install unrepresentable. (P3-L3) `keys` MOVES into the
    /// retained attempt — the single key-set copy on this path — and
    /// the stale-parent re-derivation reads it back from the pending
    /// slot, exactly as `retry` does.
    fn submit_keys(
        &mut self,
        keys: BTreeMap<ConsequenceId, AttemptedKey>,
        parent: Hash,
        ticks: &BTreeMap<TransactionId, u64>,
    ) -> Result<CommitOutcome, PipelineError> {
        let (revision, outcome) = self.append_for(keys, parent, ticks)?;
        match outcome {
            AppendOutcome::Accepted { id, tier: _ } => {
                if id != revision {
                    return Err(PipelineError::ConfirmationInvalid {
                        detail: "accepted-revision-identity-mismatch",
                    });
                }
                self.confirm_retained()
            }
            AppendOutcome::RejectedStaleParent { observed } => {
                // Revalidate: the observed chain was validated by the
                // medium before the rejection; the suffix walk
                // determines the now-confirmed keys.
                self.walk_chain()?;
                // (P3-L3) The re-derivation reads the RETAINED
                // candidate — `retry`'s demonstrated shape: a clone of
                // the slot's key set feeds the fallible re-derivation,
                // so the original candidate stays in the slot through
                // every pre-rebase step (the second append_for
                // replaces it only on its own
                // write-at-uncertainty-or-acceptance).
                let retained = self
                    .pending
                    .as_ref()
                    .expect("append_for retains the candidate it just built")
                    .keys
                    .clone();
                let attempted: Vec<ConsequenceId> = retained.keys().copied().collect();
                let remaining = remaining_keys(retained, self)?;
                if remaining.is_empty() {
                    // Every attempted key is now chain-confirmed (another
                    // writer's batch) — confirmed without our revision. The
                    // exact foreign provenance verifies FIRST; the pending
                    // slot clears only after the receipt succeeds (C2-F1: a
                    // verified foreign confirmation must clear the retained
                    // candidate — never leave the caller's next
                    // commit_canonical refusing AttemptUnresolved; a
                    // fallible verification failure preserves it).
                    let receipt = self.foreign_receipt(attempted)?;
                    self.pending = None;
                    return Ok(CommitOutcome::Confirmed(receipt));
                }
                let observed_parent = observed
                    .or(self.verified_head)
                    .ok_or(PipelineError::UnfoundedMedium)?;
                let (revision, outcome) = self.append_for(remaining, observed_parent, ticks)?;
                match outcome {
                    AppendOutcome::Accepted { id, tier: _ } => {
                        if id != revision {
                            return Err(PipelineError::ConfirmationInvalid {
                                detail: "accepted-revision-identity-mismatch",
                            });
                        }
                        self.confirm_retained()
                    }
                    // The rebase was rejected again — append_for already
                    // retains the last built attempt for retry_pending.
                    AppendOutcome::RejectedStaleParent { observed } => {
                        Ok(CommitOutcome::StaleParent { observed })
                    }
                    AppendOutcome::Unknown { reason } => {
                        Ok(CommitOutcome::Unknown { revision, reason })
                    }
                }
            }
            AppendOutcome::Unknown { reason } => Ok(CommitOutcome::Unknown { revision, reason }),
        }
    }

    /// The confirmation procedure's exception-safe entry (PP-B4
    /// checkpoint 2): `confirm` runs on the slot's SINGLE retained
    /// copy — taken out for the verification and restored on every
    /// failure arm, so the pending slot keeps the candidate until
    /// verified confirmation (append_for's
    /// write-at-uncertainty-or-acceptance wrote it; the success path
    /// below is the one place the slot clears). A worker-transport
    /// failure during the readback returns `CommitOutcome::Unknown`
    /// with `WorkerReplyLost` — the append was accepted (its
    /// disposition stands) while the verification could not complete:
    /// never a definite failure, never a false confirmation. Any
    /// other readback error propagates with the candidate restored to
    /// the slot for reconciliation. (The verification window holds
    /// the taken copy; every error exit below restores it, and the
    /// only panic site inside `confirm` is the merge loop's
    /// provably-unreachable exhaustion guard — equal key counts on
    /// both sides of a sorted merge.)
    fn confirm_retained(&mut self) -> Result<CommitOutcome, PipelineError> {
        let attempt = self
            .pending
            .take()
            .expect("append_for retains the candidate before the confirmation");
        let revision = attempt.record.id();
        match self.confirm(&attempt) {
            Ok(outcome) => {
                // Verified confirmation: the single copy is consumed
                // — the slot stays cleared.
                Ok(outcome)
            }
            Err(PipelineError::Medium(MediumError::WorkerUnavailable { .. })) => {
                self.pending = Some(attempt);
                Ok(CommitOutcome::Unknown {
                    revision,
                    reason: UnknownReason::WorkerReplyLost,
                })
            }
            Err(error) => {
                self.pending = Some(attempt);
                Err(error)
            }
        }
    }

    /// Builds the batch content object and the revision record for
    /// `keys` on `parent`, and appends. The tick derives
    /// deterministically from the batched transactions' journaled
    /// positions (retry stability — carried frozen in the request and
    /// the retained attempt). (P3-L3) `keys` moves into the attempt —
    /// the single key-set copy — and the attempt MOVES into the
    /// pending slot (no clone anywhere on this path); the caller
    /// receives only the revision identity and the append outcome.
    ///
    /// THE CANDIDATE-STATE RULE (PP-B4 checkpoint 2, the preflight's
    /// four-state lifecycle): a DEFINITE pre-commit failure (the
    /// medium's own contract — and the worker proxy's discipline:
    /// uncertain dispositions arrive as `Unknown` outcomes, never
    /// errors) returns WITHOUT writing the pending slot, preserving
    /// the accepted direct-retry behavior; every outcome that leaves
    /// the candidate possibly installed (`Accepted`, `Unknown`, or a
    /// stale-parent rebase target) writes the slot BEFORE the caller
    /// takes any further fallible step, so the reconciliation
    /// identity can never be lost to a readback failure. The slot is
    /// cleared only by verified confirmation.
    fn append_for(
        &mut self,
        keys: BTreeMap<ConsequenceId, AttemptedKey>,
        parent: Hash,
        ticks: &BTreeMap<TransactionId, u64>,
    ) -> Result<(Hash, AppendOutcome), PipelineError> {
        let mut entries: Vec<BatchEntry> = Vec::with_capacity(keys.len());
        let mut tick: u64 = 0;
        for (id, (coverage, transaction, effect)) in &keys {
            entries.push(BatchEntry {
                id: *id,
                transaction: *transaction,
                coverage: coverage.clone(),
                effect: *effect,
            });
            if let Some(position) = ticks.get(transaction) {
                tick = tick.max(*position);
            }
        }
        let batch = ConsequenceBatch { entries };
        let batch_bytes = batch.canonical_bytes().map_err(PipelineError::Format)?;
        let batch_object = StoredObject::new(batch_bytes)?;
        let batch_hash = batch_object.hash();
        // The idempotency key IS the batch's content identity —
        // chain-unique, so the same logical batch can never
        // double-install however often it is retried or rebased.
        // (F-14) The construction-boundary guard: the verified epoch
        // is walk-derived from provider records — an epoch at
        // u64::MAX has no representable successor, and the typed
        // refusal precedes the constructor (the medium's append-side
        // checked linkage is the second layer).
        self.verified_epoch
            .checked_add(1)
            .ok_or(PipelineError::Medium(MediumError::Chain {
                rule: "epoch-regression",
            }))?;
        let record = RevisionRecord::regular(parent, self.verified_epoch, tick)
            .with_idempotency_key(batch_hash.as_bytes().to_vec())
            .with_content_refs(vec![batch_hash]);
        let outcome =
            self.medium
                .append(&record, std::slice::from_ref(&batch_object), Some(parent))?;
        let revision = record.id();
        // Write-at-uncertainty-or-acceptance (P3-L3's single
        // retention copy): the attempt — keys moved in, ticks frozen —
        // MOVES into the pending slot, the one copy the confirmation
        // borrows; only its revision identity returns to the caller.
        // The retained candidate precedes every further fallible step
        // (the readback included); cleared only by verified
        // confirmation.
        self.pending = Some(PendingAttempt {
            record,
            batch_hash,
            keys,
            ticks: ticks.clone(),
        });
        Ok((revision, outcome))
    }

    /// The confirmation procedure: the verified read-back walk (a
    /// bare Accepted is never confirmation), the batch read back by
    /// its content identity, and the **individual validation** of
    /// every attempted key — present, with exactly the attempted
    /// coverage and producing transaction, placed by the walk at the
    /// confirming revision, with no unattempted keys. (P3-L3) The
    /// procedure runs on a BORROW: the commit path lends the pending
    /// slot's single retained copy (via [`Self::confirm_retained`],
    /// which restores it on every failure); `reconcile` lends its
    /// retention clone.
    fn confirm(&mut self, attempt: &PendingAttempt) -> Result<CommitOutcome, PipelineError> {
        self.walk_chain()?;
        // (nov29audit PERSIST-17) The walk-core lock-free read: the
        // just-published batch, chain-included by the walk above.
        let bytes = self.medium.read_object_unlocked(&attempt.batch_hash)?;
        let batch = ConsequenceBatch::decode(&bytes).map_err(PipelineError::Format)?;
        if batch.entries.len() != attempt.keys.len() {
            return Err(PipelineError::ConfirmationInvalid {
                detail: "batch-key-set-mismatch",
            });
        }
        let revision = attempt.record.id();
        // Both attempt.keys (BTreeMap) and batch.entries (Vec) are sorted
        // by ConsequenceId. Use a single ordered merge/zip for O(N) matching
        // instead of O(N²) per-key linear search. This preserves the exact
        // per-key check order: key-missing → payload-mismatch →
        // key-not-chain-included → key-confirmed-by-different-revision.
        let mut batch_iter = batch.entries.iter().peekable();
        for (id, (coverage, transaction, effect)) in &attempt.keys {
            // Check if there are any batch entries with smaller ids (unattempted keys)
            if let Some(entry) = batch_iter.peek()
                && entry.id < *id
            {
                // Batch entry has smaller id - this is an unattempted key
                return Err(PipelineError::ConfirmationInvalid {
                    detail: "key-missing-from-confirmed-batch",
                });
            }
            // Now batch_iter.peek() is either None or has entry.id >= id
            let entry = batch_iter.next().expect("batch entries exhausted early");
            if entry.id != *id {
                // We skipped an entry or hit a larger one - key is missing
                return Err(PipelineError::ConfirmationInvalid {
                    detail: "key-missing-from-confirmed-batch",
                });
            }
            // ids match - perform validation checks in exact order
            if entry.coverage != *coverage
                || entry.transaction != *transaction
                || entry.effect != *effect
            {
                return Err(PipelineError::ConfirmationInvalid {
                    detail: "payload-mismatch-in-confirmed-batch",
                });
            }
            let Some(confirmed) = self.confirmed.get(id) else {
                return Err(PipelineError::ConfirmationInvalid {
                    detail: "key-not-chain-included",
                });
            };
            if confirmed.revision != revision {
                return Err(PipelineError::ConfirmationInvalid {
                    detail: "key-confirmed-by-different-revision",
                });
            }
        }
        // The attempted keys' phase promotion (today's in-confirm
        // loop) is the facade's post-operation promote_from — the
        // walk completed, so it runs; the entry's confirming revision
        // is the validated one.
        let (authority, _) = self
            .founding
            .as_ref()
            .ok_or(PipelineError::UnfoundedMedium)?;
        let label = match authority {
            AuthorityMode::Standalone => ConfirmationLabel::T3LocalStandalone,
            AuthorityMode::Shared => ConfirmationLabel::SharedCanonical,
        };
        Ok(CommitOutcome::Confirmed(ConfirmationReceipt {
            revision,
            epoch: attempt.record.epoch,
            keys: attempt.keys.keys().copied().collect(),
            tier: self.tier,
            authority: *authority,
            label,
        }))
    }

    /// A confirmation receipt for keys another writer's revision
    /// confirmed. Per-key exact provenance: the receipt reports the
    /// revision that ACTUALLY confirmed the keys — never the current
    /// (possibly unrelated, later) HEAD. Keys confirmed by distinct
    /// revisions cannot collapse into one honest receipt: fail
    /// closed rather than misreport any key's provenance.
    fn foreign_receipt(
        &self,
        keys: Vec<ConsequenceId>,
    ) -> Result<ConfirmationReceipt, PipelineError> {
        let (authority, _) = self
            .founding
            .as_ref()
            .ok_or(PipelineError::UnfoundedMedium)?;
        let mut confirming: Option<(Hash, u64)> = None;
        for key in &keys {
            let entry = self
                .confirmed
                .get(key)
                .ok_or(PipelineError::UnknownKey { id: *key })?;
            match confirming {
                None => confirming = Some((entry.revision, entry.epoch)),
                Some((revision, _)) if revision == entry.revision => {}
                Some((revision, _)) => {
                    return Err(PipelineError::ForeignProvenanceDivergent {
                        id: *key,
                        first_revision: revision,
                        second_revision: entry.revision,
                    });
                }
            }
        }
        let (revision, epoch) = confirming.ok_or(PipelineError::UnfoundedMedium)?;
        Ok(ConfirmationReceipt {
            revision,
            epoch,
            keys,
            tier: self.tier,
            authority: *authority,
            label: match authority {
                AuthorityMode::Standalone => ConfirmationLabel::T3LocalStandalone,
                AuthorityMode::Shared => ConfirmationLabel::SharedCanonical,
            },
        })
    }

    /// The verified chain walk: re-reads every new record
    /// (hash-verified by the medium) from the head down to the last
    /// processed revision, collects every `consequence-batch/2`
    /// entry per key (the suppression authority), and promotes
    /// tracked keys. Non-batch content objects are skipped — the
    /// store is domain-agnostic; only consequence batches carry
    /// keys. O(new revisions) within a session; O(chain) at open —
    /// never per tick. **Termination is structural, not emergent**
    /// (F-30): a visited-set refuses a cyclic medium `cycle`-typed at
    /// the first repeated revision — the descent can never loop,
    /// whatever the store's shape.
    fn walk_chain(&mut self) -> Result<(), PipelineError> {
        let Some(head) = self.medium.head()? else {
            return Ok(());
        };
        let mut chain: Vec<(Hash, RevisionRecord)> = Vec::new();
        let mut cursor = head;
        // THE COMPACTED MODE (PP-B3): an absent parent is a gap —
        // legitimate only under the most recent on-chain MK's skip
        // table (recognized by the record's first content object
        // carrying the checkpoint-metadata domain); anything else is
        // hard corruption, fail closed. The gap-aware descent lets
        // the confirmed-evidence collection reach the batches BELOW
        // reclaimed ranges through the permanent skips.
        let mut skip_table: Option<(Hash, CheckpointMetadata)> = None;
        // THE S6-C4 READ-PATH CORRECTIVE (the within-walk verified
        // classification memo): each referenced object is examined —
        // and its FULL content hash verified through the medium's
        // verified-classification operation — AT MOST ONCE per walk;
        // the same walk's later examination of the same object reuses
        // the classification. The memo is walk-local: EVERY walk
        // re-verifies every object it examines (a corruption
        // introduced between two walks is detected by the second
        // walk — the accepted timing guarantee preserved); objects
        // whose content the walk CONSUMES (consequence batches,
        // checkpoint metadata) always receive the full verified read.
        let mut classified: HashMap<Hash, ObjectClass> = HashMap::new();
        // (F-30) The descent's own termination guarantee: a revision
        // already visited refuses `cycle`-typed — the survivor walk's
        // rule, mirrored — so a crafted cyclic medium can never loop
        // here, whatever the store's shape.
        let mut seen: BTreeSet<Hash> = BTreeSet::new();
        loop {
            if !seen.insert(cursor) {
                return Err(MediumError::Chain { rule: "cycle" }.into());
            }
            if self.verified_head == Some(cursor) {
                break;
            }
            let record = self.medium.read_record(&cursor)?;
            let parent = record.parent;
            let current = cursor;
            if let Some(object) = record.content_refs.first() {
                let class = self.classify_once(object, &mut classified)?;
                if class.domain.as_deref() == Some(CHECKPOINT_METADATA_DOMAIN) {
                    let bytes = self.read_verified(object)?;
                    let metadata =
                        CheckpointMetadata::decode(&bytes).map_err(PipelineError::Format)?;
                    skip_table = Some((current, metadata));
                }
            }
            // (CA-17 stage 2) THE COLD-STORE BOUNDARY: a rotation
            // ledger revision — the recognition is BY CONTENT, never
            // by ref position (the record builder hash-sorts the
            // content refs, so the directory may sit anywhere in the
            // list; the segments carry the same domain with the
            // segment discriminator). The directory object is read
            // and strictly decoded (its founding snapshot must agree
            // with the session's own founding, or establish it when
            // the walk has not reached the root), the boundary and
            // the fixed-size membership sketch become the verifier's
            // cold state, and the descent STOPS: the batches below
            // are the ledger's covered history, not this walk's
            // collection.
            let mut ledger_directory: Option<Hash> = None;
            for object in &record.content_refs {
                let class = self.classify_once(object, &mut classified)?;
                if class.domain.as_deref() != Some(crate::residency::CONFIRMED_LEDGER_DOMAIN) {
                    continue;
                }
                let bytes = self.read_verified(object)?;
                if !crate::residency::is_ledger_directory(&bytes) {
                    // A segment object: referenced by the ledger
                    // revision, hash-verified by the classification —
                    // never decoded here.
                    continue;
                }
                ledger_directory = Some(*object);
                let directory = crate::residency::ConfirmedLedgerDirectory::decode(&bytes)
                    .map_err(PipelineError::Format)?;
                match (&self.founding, self.founding_id) {
                    (None, _) | (_, None) => {
                        self.founding = Some((directory.authority, directory.campaign_id.clone()));
                        self.founding_id = Some(directory.founding);
                    }
                    (Some((authority, campaign)), Some(founding_id)) => {
                        if directory.authority != *authority
                            || directory.campaign_id != *campaign
                            || directory.founding != founding_id
                        {
                            return Err(PipelineError::Medium(MediumError::Chain {
                                rule: "confirmed-ledger/founding-mismatch",
                            }));
                        }
                    }
                }
                self.cold_ledger = Some(crate::residency::ColdLedger {
                    boundary: current,
                    directory_hash: *object,
                    directory,
                });
            }
            if ledger_directory.is_some() {
                // The ledger revision itself joins the walked chain
                // (its directory and segments are classified and
                // hash-verified above like every referenced object);
                // the descent STOPS here — nothing below the
                // boundary is read or collected.
                chain.push((cursor, record));
                break;
            }
            chain.push((cursor, record));
            match parent {
                Some(parent) => match self.medium.read_record(&parent) {
                    Ok(_) => cursor = parent,
                    Err(MediumError::MissingObject { .. }) => {
                        let Some((owner, table)) = skip_table.as_ref() else {
                            return Err(PipelineError::Medium(MediumError::MissingObject {
                                hash: parent,
                            }));
                        };
                        let target = if current == *owner {
                            table
                                .self_skip()
                                .map(|entry| entry.nearest_retained_ancestor)
                        } else {
                            table
                                .skip_for(&current)
                                .map(|entry| entry.nearest_retained_ancestor)
                        };
                        let Some(target) = target else {
                            return Err(PipelineError::Medium(MediumError::MissingObject {
                                hash: parent,
                            }));
                        };
                        cursor = target;
                    }
                    Err(other) => return Err(other.into()),
                },
                None => break,
            }
        }
        for (id, record) in chain.into_iter().rev() {
            if let RecordKind::Founding {
                authority,
                campaign_id,
            } = &record.kind
            {
                self.founding = Some((*authority, campaign_id.clone()));
                self.founding_id = Some(id);
            }
            for content in &record.content_refs {
                let class = self.classify_once(content, &mut classified)?;
                if class.domain.as_deref() == Some(CONSEQUENCE_BATCH_DOMAIN) {
                    let bytes = self.read_verified(content)?;
                    let batch = ConsequenceBatch::decode(&bytes).map_err(PipelineError::Format)?;
                    for entry in batch.entries {
                        if let Some(existing) = self.confirmed.get(&entry.id) {
                            // Conflicting reuse of a ConsequenceId
                            // across valid canonical batches: two
                            // chain revisions claim the same identity.
                            // The exact-provenance standard rejects
                            // the second — never overwriting the first
                            // revision's evidence, never guessing
                            // which is authoritative.
                            return Err(PipelineError::CanonicalIdentityConflict {
                                id: entry.id,
                                first_revision: existing.revision,
                                second_revision: id,
                            });
                        }
                        self.confirmed.insert(
                            entry.id,
                            ConfirmedEntry {
                                coverage: entry.coverage,
                                transaction: entry.transaction,
                                effect: entry.effect,
                                revision: id,
                                epoch: record.epoch,
                            },
                        );
                    }
                }
            }
            self.verified_head = Some(id);
            self.verified_epoch = record.epoch;
        }
        // A completed walk (today's walk-closing promotion trigger —
        // the facade promotes tracked keys exactly when this
        // advances).
        self.walk_rounds += 1;
        Ok(())
    }

    /// One walk's verified classification of a referenced object,
    /// memoized within that walk (the S6-C4 read-path corrective):
    /// the FIRST examination performs the medium's verified
    /// classification — the full object bytes hash-checked against
    /// the identity, exactly as `read_object` does — and later
    /// examinations of the same object within the SAME walk reuse
    /// the result. The memo is walk-local by construction: the next
    /// walk starts empty, so every object it examines is re-verified
    /// (the corruption-between-walks timing guarantee preserved).
    fn classify_once(
        &mut self,
        hash: &Hash,
        memo: &mut HashMap<Hash, ObjectClass>,
    ) -> Result<ObjectClass, PipelineError> {
        if let Some(class) = memo.get(hash) {
            return Ok(class.clone());
        }
        let class = self.medium.classify_object(hash)?;
        memo.insert(*hash, class.clone());
        Ok(class)
    }

    /// The full verified read for an object whose content this walk
    /// CONSUMES (a consequence batch or checkpoint metadata) — never
    /// memoized, never bypassed: the complete bytes are read back and
    /// hash-verified, and the existing semantic validation runs over
    /// them exactly as before.
    fn read_verified(&mut self, hash: &Hash) -> Result<Vec<u8>, PipelineError> {
        // (nov29audit PERSIST-17) The walk-core lock-free read: the
        // batches and checkpoint metadata this walk consumes are
        // chain-published objects.
        Ok(self.medium.read_object_unlocked(hash)?)
    }

    /// (P3-L6) THE SETTLED-COVERAGE SHED: records the drained
    /// settlement identities as shed-ELIGIBLE (their producing
    /// journal transactions settled — the actionable scan's
    /// per-transaction proof), then enforces the documented retention
    /// bound: beyond [`SETTLED_COVERAGE_RETAINED`] retained entries,
    /// the oldest eligible entry's coverage Vec is dropped (the
    /// identity, producing transaction, effect commitment, revision,
    /// and epoch are ALWAYS kept — the dedup membership is never
    /// dropped). Fail-closed by construction: ONLY settled producers'
    /// identities ever enter the queue (an entry whose producer is
    /// unproven — an unsettled or partially-confirmed transaction —
    /// is never eligible and keeps its full coverage for the
    /// exact-provenance comparisons that consult it). The shed entry
    /// is marked in the discriminator set so a legitimately
    /// empty-coverage movement can never be confused with it. The
    /// detail re-derives from the chain at the next session open.
    fn shed_settled_coverage(&mut self, eligible: Vec<ConsequenceId>) {
        for id in eligible {
            self.shed_eligible.push_back(id);
        }
        while self.shed_eligible.len() > SETTLED_COVERAGE_RETAINED {
            let id = self
                .shed_eligible
                .pop_front()
                .expect("the bound check preceded the pop");
            // A settled transaction's every envelope was confirmed
            // under exact provenance (the settlement proof), and the
            // confirmed map is insert-only — the entry exists; the
            // guard is defensive shape, never a reachable skip.
            if let Some(entry) = self.confirmed.get_mut(&id) {
                entry.coverage = Vec::new();
                self.shed_coverage.insert(id);
                self.shed_coverage_total += 1;
            }
        }
    }
}

impl<M: CanonicalMedium> CommitPipeline<M> {
    /// Opens the pipeline: the journal's committed transactions seed
    /// the per-key tracking (the T1 state is durable across sessions),
    /// then the session-open chain walk (O(chain), documented honestly
    /// — never per tick; under a rotation ledger, bounded at the cold
    /// boundary — the batch collection stops there, the founding
    /// arrives from the ledger's directory, and the medium's own cold
    /// walk remains the ancestry verifier below) collects every
    /// chain-confirmed key from the `consequence-batch/2` objects,
    /// promotes them, and establishes the founding authority.
    ///
    /// (CA-17 stage 2) THE OPEN RESTAGE: the tracked identities whose
    /// entries lie below the cold boundary restage BEFORE the
    /// promotion loop — the recovery composition's
    /// `confirmed_evidence` export and the first actionable scan both
    /// run over the resident map, so a retained transaction whose
    /// confirming revision is old must be resident from the start
    /// (bounded by the active journal's tracked set; the sketch makes
    /// the never-confirmed majority one hash check each).
    pub fn open(medium: M, journal: T1Journal) -> Result<Self, PipelineError> {
        let authority = CommitAuthority::open(journal);
        let verifier = CommitVerifier::open(medium)?;
        Self::from_parts(authority, verifier)
    }

    /// (FA-07X) The indexed pipeline open: the same facade assembly
    /// as [`Self::open`] over the verifier's INDEXED collection (see
    /// [`CommitVerifier::open_indexed`] — the recovery's flat shape;
    /// the journal-derived staging, restaging, and promotion run
    /// unchanged).
    pub fn open_indexed(
        medium: M,
        journal: T1Journal,
        index: &WalkIndex,
    ) -> Result<Self, PipelineError> {
        let authority = CommitAuthority::open(journal);
        let verifier = CommitVerifier::open_indexed(medium, index)?;
        Self::from_parts(authority, verifier)
    }

    /// The facade's shared tail: the journal-derived tracked-key
    /// restage, the pin composition, and the walk-closing promotion.
    fn from_parts(
        mut authority: CommitAuthority,
        mut verifier: CommitVerifier<M>,
    ) -> Result<Self, PipelineError> {
        let tracked: Vec<ConsequenceId> = authority.keys.keys().copied().collect();
        verifier.restage_missing(&tracked)?;
        let mut pins: HashSet<ConsequenceId> = tracked.into_iter().collect();
        if let Some(attempt) = &verifier.pending {
            pins.extend(attempt.keys.keys().copied());
        }
        pins.extend(verifier.shed_eligible.iter().copied());
        verifier.bound_restaged_cache(&pins);
        authority.promote_from(&verifier);
        Ok(CommitPipeline {
            authority,
            verifier,
        })
    }

    /// The pipeline's journal (read-only access — the rotation's
    /// classification and the diagnostics read the durable T1
    /// state; the instance and its sidecar lock stay owned here).
    pub fn journal(&self) -> &T1Journal {
        self.authority.journal()
    }

    /// (F4-R11-B) The pipeline's canonical medium — crate-private:
    /// the session-bound rotation entry probes the campaign's
    /// installed binding through the pipeline's own medium (the
    /// bound identities are never caller-supplied).
    pub(crate) fn medium_mut(&mut self) -> &mut M {
        self.verifier.medium_mut()
    }

    /// Stages one consequential envelope — the in-memory accrual
    /// (never guaranteed across a crash). A tracked identity staged
    /// again with different content is a conflicting reuse and fails
    /// closed; a byte-identical restage is a no-op.
    pub fn stage(&mut self, envelope: ConsequenceEnvelope) -> Result<(), PipelineError> {
        self.authority.stage(envelope)
    }

    /// Discards staged (in-memory, uncaptured) envelopes for the given
    /// identities — the failed-boundary path: effects staged but never
    /// captured are in-memory pending only; discarding them never
    /// touches journaled or confirmed keys (P0-5 — in-memory state is
    /// honestly lost). A retried boundary re-stages identical bytes.
    pub fn discard_staged(&mut self, ids: &[ConsequenceId]) {
        self.authority.discard_staged(ids)
    }

    /// The capture boundary: journals the staged consequences as one
    /// T1 transaction (the receipt returns only after the journal's
    /// fsync). An ambiguous commit outcome is reconciled immediately
    /// — reread and verified, never guessed; the recovery of a valid
    /// committed frame is **not** a fabricated acknowledgment. An
    /// aborted capture is retry-safe with the staged set retained.
    pub fn capture(
        &mut self,
        position: SourcePosition,
        classification: DurabilityClass,
        dependencies: Vec<TransactionId>,
        frontier: Vec<FrontierEntry>,
        plan: Vec<u8>,
    ) -> Result<CaptureReceipt, PipelineError> {
        self.authority
            .capture(position, classification, dependencies, frontier, plan)
    }

    /// Appends a validated, durable, reason-coded cancellation for a
    /// journaled transaction (the pipeline proxies the journal —
    /// supersession is the explicit durable record, never a higher
    /// sequence).
    pub fn cancel_transaction(
        &mut self,
        target: TransactionId,
        reason: CancellationReason,
        detail: &[u8],
    ) -> Result<u64, PipelineError> {
        self.authority.cancel_transaction(target, reason, detail)
    }

    /// The application reports effects applied to the live
    /// authoritative state (the pending-vs-confirmed distinction —
    /// never conflated with durability). A key must be journaled
    /// first (durable-before-discard).
    pub fn mark_applied(&mut self, keys: &[ConsequenceId]) -> Result<(), PipelineError> {
        self.authority.mark_applied(keys)
    }

    /// Prepares the canonical batch from every actionable,
    /// unconfirmed journaled key and submits it against the verified
    /// head. Canceled transactions are excluded (superseded — never
    /// canonically committed); chain-confirmed keys are never
    /// re-batched.
    pub fn commit_canonical(&mut self) -> Result<CommitOutcome, PipelineError> {
        // Today's walk-closing promotion: the authority promotes
        // tracked keys exactly when a walk completed during the
        // operation (the truth only advances inside completed walks,
        // so an unchanged count means no promotion is due — today's
        // error paths before any walk promoted nothing).
        let before = self.verifier.completed_walks();
        let result = self.commit_canonical_inner();
        if self.verifier.completed_walks() != before {
            self.authority.promote_from(&self.verifier);
        }
        // (P3-L6) THE SETTLED-COVERAGE SHED composition: the
        // actionable scan's settlements (recorded even when the
        // operation later failed — each settlement proof is
        // per-transaction and independent) drain into the verifier's
        // eligibility queue, which enforces the documented retention
        // bound. The shed never touches the dedup membership; a
        // failed operation with no settlements drains nothing.
        let settled_keys = self.authority.take_newly_settled_keys();
        if !settled_keys.is_empty() {
            self.verifier.shed_settled_coverage(settled_keys);
        }
        result
    }

    fn commit_canonical_inner(&mut self) -> Result<CommitOutcome, PipelineError> {
        if let Some(revision) = self.verifier.pending_revision() {
            return Err(PipelineError::AttemptUnresolved { revision });
        }
        if self.verifier.verified_head().is_none() {
            return Err(PipelineError::UnfoundedMedium);
        }
        // (CA-17 stage 2) THE PRE-RESTAGE — the duplicate-consequence
        // defense's loading step: the unsettled window's identities
        // missing from the resident map restage from the cold store
        // BEFORE the view derivation (the scan consults the resident
        // map through the immutable `ConfirmedView`; an evicted
        // identity referenced by an unresolved obligation must be
        // resident first — restaged once here, then pinned by the
        // obligation until it settles). On a chain with no ledger
        // this is a no-op (nothing was ever evicted).
        self.pre_restage_window()?;
        let keys = self.authority.collect_actionable(&self.verifier)?;
        if keys.is_empty() {
            return Ok(CommitOutcome::NothingPending);
        }
        let ticks = self.authority.transaction_ticks(&keys);
        self.verifier.submit(CommitRequest { keys, ticks })
    }

    /// (CA-17 stage 2) The unresolved-obligation pin set — every
    /// identity the active journal tracks (the scan, the recovery
    /// composition, and the promotions all run over it), the retained
    /// pending attempt's keys, and the shed grace queue. The resident
    /// map's eviction eligibility is exactly "not pinned": the map is
    /// keyed by UNRESOLVED OBLIGATIONS, never lifetime count.
    fn obligation_pins(&self) -> HashSet<ConsequenceId> {
        let mut pins: HashSet<ConsequenceId> = self.authority.keys.keys().copied().collect();
        if let Some(attempt) = &self.verifier.pending {
            pins.extend(attempt.keys.keys().copied());
        }
        pins.extend(self.verifier.shed_eligible.iter().copied());
        pins
    }

    /// (CA-17 stage 2) The commit path's pre-restage (the unsettled
    /// window's missing identities) followed by the restage-cache
    /// bound — one cold pass per commit, bounded by the watermark's
    /// own window discipline.
    fn pre_restage_window(&mut self) -> Result<(), PipelineError> {
        let window = self.authority.unsettled_window_ids();
        self.verifier.restage_missing(&window)?;
        let pins = self.obligation_pins();
        self.verifier.bound_restaged_cache(&pins);
        Ok(())
    }

    /// Reconciles a retained unknown attempt under the medium's lock:
    /// `Installed` still requires the full read-back walk and the
    /// individual per-key validation before confirmation; otherwise
    /// the attempt is retained (retry-safe or unverifiable — never
    /// falsely confirmed).
    ///
    /// PP-B4 checkpoint 2's exception safety: the verification runs on
    /// a CLONE — the slot keeps the candidate until confirmation
    /// succeeds, so a readback failure (worker death included) retains
    /// it, never a discarded unresolved obligation.
    pub fn reconcile_pending(&mut self) -> Result<ReconcileOutcome, PipelineError> {
        // (CA-17 stage 2) The retained attempt's keys are unresolved
        // obligations — restage them before the reconciliation's
        // read-back (the cold path's resident view must hold them).
        self.pre_restage_attempt()?;
        let before = self.verifier.completed_walks();
        let result = self.verifier.reconcile();
        if self.verifier.completed_walks() != before {
            self.authority.promote_from(&self.verifier);
        }
        result
    }

    /// Retries a retained attempt (after `NotInstalled`, or a stale
    /// parent): re-walks the chain first (determining keys another
    /// writer may have confirmed — never re-submitted), then
    /// re-submits the remaining per-key identities — the same record
    /// bytes when the parent still matches, the rebase (identical
    /// identities and coverages, new parent) when it does not.
    ///
    /// PP-B4 checkpoint 2's exception safety: the ORIGINAL candidate
    /// stays in the slot through every pre-submission fallible step
    /// (the walk, the remaining-keys derivation, the foreign receipt —
    /// the slot clears only after that receipt verifies); the
    /// re-submission then owns the transition — a definite pre-commit
    /// failure of candidate B leaves the original A (its
    /// `NotInstalled` disposition stands; a later retry re-derives),
    /// while any possibly-installed B REPLACES A (append_for's
    /// write-at-uncertainty-or-acceptance) and is never overwritten
    /// back.
    pub fn retry_pending(&mut self) -> Result<CommitOutcome, PipelineError> {
        // (CA-17 stage 2) The retained attempt's keys are unresolved
        // obligations — restage them before the re-filter (the
        // remaining-keys derivation consults the resident view; an
        // evicted identity the attempt references must be resident,
        // or the re-filter would re-submit a cold-confirmed key).
        self.pre_restage_attempt()?;
        let before = self.verifier.completed_walks();
        let result = self.verifier.retry();
        if self.verifier.completed_walks() != before {
            self.authority.promote_from(&self.verifier);
        }
        result
    }

    /// (CA-17 stage 2) The retained attempt's keys restage (the
    /// unresolved-obligation loading step for the retry and
    /// reconciliation paths).
    fn pre_restage_attempt(&mut self) -> Result<(), PipelineError> {
        let attempt_keys = self.verifier.pending_attempt_keys();
        self.verifier.restage_missing(&attempt_keys)?;
        let pins = self.obligation_pins();
        self.verifier.bound_restaged_cache(&pins);
        Ok(())
    }

    /// (CA-17 stage 2, crate-private — the rotation driver's surface)
    /// Restages the active journal's tracked identities (the
    /// classification's `is_confirmed` consultations run over the
    /// resident map; a retained transaction whose confirming revision
    /// is below the cold boundary must be resident first — the
    /// conservative-retention alternative would stall compaction
    /// forever).
    pub(crate) fn restage_active_journal(&mut self) -> Result<(), PipelineError> {
        let tracked: Vec<ConsequenceId> = self.authority.keys.keys().copied().collect();
        self.verifier.restage_missing(&tracked)?;
        let pins = self.obligation_pins();
        self.verifier.bound_restaged_cache(&pins);
        Ok(())
    }

    /// (CA-17 stage 2, crate-private — the rotation driver's surface)
    /// Absorbs the freshly authored ledger revision (the walk's
    /// boundary advance).
    pub(crate) fn walk_chain_for_rotation(&mut self) -> Result<(), PipelineError> {
        self.verifier.walk_chain_for_rotation()
    }

    /// (CA-17 stage 2) The post-rotation pin reseed — the authority's
    /// tracked-key map reseeded from the rotation's RETAINED
    /// transactions (exactly the seeding a reopen performs; the
    /// crossing's own reopen is idempotent with it). The rotation's
    /// retired transactions leave the unresolved-obligation pin set
    /// HERE, so the eviction sweep that follows is real for direct
    /// persist consumers too — not only through the reopen. The
    /// phases reseed conservatively (`JournaledT1`); the post-sweep
    /// promotion restores the confirmed phases from the resident
    /// view (the retained identities' entries stayed — pinned).
    pub(crate) fn reseed_retained(&mut self, retained: &[crate::journal::CommittedTransaction]) {
        self.authority.reseed_retained(retained);
    }

    /// (CA-17 stage 2) The post-rotation promotion — the tracked
    /// keys' confirmed phases restored from the resident view (the
    /// facade's own walk-closing promotion loop, run once over the
    /// reseeded map).
    pub(crate) fn promote_tracked(&mut self) {
        self.authority.promote_from(&self.verifier);
    }

    /// (CA-17 stage 2, crate-private — the rotation driver's surface)
    /// THE EVICTION SWEEP after the rotation's ledger authorship:
    /// drops every resident entry no unresolved obligation pins (the
    /// cold store now covers them). Returns the evicted count.
    pub(crate) fn evict_ledger_covered(&mut self) -> u64 {
        let pins = self.obligation_pins();
        self.verifier.evict_ledger_covered(&pins)
    }

    /// (CA-17 stage 2, crate-private — the rotation driver's surface)
    /// The authorship delta input (this generation's above-boundary
    /// confirmations).
    pub(crate) fn ledger_delta(&self) -> BTreeMap<ConsequenceId, ConfirmedEntry> {
        self.verifier.ledger_delta()
    }

    /// (CA-17 stage 2, crate-private — the rotation driver's surface)
    /// The founding snapshot (the ledger directory's authorship
    /// input).
    pub(crate) fn founding_snapshot(&self) -> Option<(Hash, AuthorityMode, String)> {
        self.verifier.founding_snapshot()
    }

    /// (CA-17 stage 2, crate-private — the rotation driver's surface)
    /// The current cold-store boundary, if any.
    pub(crate) fn cold_ledger(&self) -> Option<&crate::residency::ColdLedger> {
        self.verifier.cold_ledger()
    }

    /// One key's pipeline view.
    pub fn status(&self, id: ConsequenceId) -> Option<KeyStatus> {
        self.authority.status(id)
    }

    /// Whether the identity is individually validated inside the
    /// verified canonical chain (the suppression authority).
    pub fn is_confirmed(&self, id: ConsequenceId) -> bool {
        self.verifier.is_confirmed(id)
    }

    /// The chain-confirmed occurrence coverage for one identity (the
    /// per-key evidence — never a batch aggregate alone).
    pub fn confirmed_coverage(&self, id: ConsequenceId) -> Option<&[ClassifiedSpan]> {
        self.verifier.confirmed_coverage(id)
    }

    /// The producing transaction for one chain-confirmed identity
    /// (the per-key provenance — the transaction whose captured
    /// effects the confirming batch installed).
    pub fn confirmed_transaction(&self, id: ConsequenceId) -> Option<TransactionId> {
        self.verifier.confirmed_transaction(id)
    }

    /// The chain-confirmed canonical evidence per identity — the
    /// recovery interface's provenance input (the coverage, producing
    /// transaction, and effect commitment; a bare identity set cannot
    /// validate journal envelopes against the canonical entries).
    /// Under a cold boundary this first RESTORES the full covered
    /// history (see [`CommitVerifier::confirmed_evidence`] — the
    /// recovery's documented one-shot cost, fail-closed on any cold
    /// evidence damage).
    pub fn confirmed_evidence(
        &mut self,
    ) -> Result<BTreeMap<ConsequenceId, ConfirmedEvidence>, PipelineError> {
        self.verifier.confirmed_evidence()
    }

    /// The confirmed key set (the pipeline's session view).
    pub fn confirmed_keys(&self) -> Vec<ConsequenceId> {
        self.verifier.confirmed_keys()
    }

    /// (CA-17) The authenticated cold membership/producer retrieval
    /// (see [`CommitVerifier::cold_confirmed`]) — the pipeline-level
    /// surface: the chain-side answer for one identity, full
    /// provenance included, without the in-memory map. O(chain) per
    /// query (the honest cold cost the residency design measures).
    pub fn cold_confirmed(
        &mut self,
        id: ConsequenceId,
    ) -> Result<Option<ConfirmedEntry>, PipelineError> {
        self.verifier.cold_confirmed(id)
    }

    /// (P3-L6) The retention/compaction observability surface — the
    /// settled-transaction watermark, the unsettled window the
    /// per-commit actionable scan pays for, the coverage-shed state,
    /// and the rotation-cadence reading (see [`RetentionStats`]).
    /// Read-only derived state: the growth a generation past the
    /// documented cadence threshold is REPORTED here for the
    /// maintenance layer's rotation decision, never silently
    /// accepted, never auto-triggered.
    pub fn retention_stats(&self) -> RetentionStats {
        let journal_transactions = self.authority.journal.transactions().len() as u64;
        let settled_above_watermark = self.authority.settled_above.len() as u64;
        let settled = self.authority.settled_watermark as u64 + settled_above_watermark;
        RetentionStats {
            journal_transactions,
            settled_watermark: self.authority.settled_watermark as u64,
            settled_above_watermark,
            unsettled_transactions: journal_transactions.saturating_sub(settled),
            tracked_keys: self.authority.keys.len() as u64,
            confirmed_keys: self.verifier.confirmed.len() as u64,
            shed_coverage_entries: self.verifier.shed_coverage_total,
            retained_settled_coverage: self.verifier.shed_eligible.len() as u64,
            actionable_scan_transactions: self.authority.scan_transactions,
            actionable_scan_envelopes: self.authority.scan_envelopes,
            exceeds_rotation_cadence: journal_transactions >= ROTATION_CADENCE_TRANSACTIONS,
            confirmed_residency_bytes: self.verifier.confirmed_residency_bytes(),
            shed_residency_bytes: self.verifier.shed_residency_bytes(),
            tracked_residency_bytes: self.authority.tracked_residency_bytes(),
            staged_residency_bytes: self.authority.staged_residency_bytes(),
            pending_residency_bytes: self.verifier.pending_residency_bytes(),
            journal_residency_bytes: self.authority.journal().decoded_residency_bytes(),
            cold_boundary: self.verifier.cold_ledger.is_some(),
            cold_ledger_cumulative: self
                .verifier
                .cold_ledger
                .as_ref()
                .map(|ledger| ledger.directory.cumulative)
                .unwrap_or(0),
            cold_bloom_bits: if self.verifier.cold_ledger.is_some() {
                crate::residency::CONFIRMED_LEDGER_BLOOM_BITS
            } else {
                0
            },
            cold_bloom_saturated: self
                .verifier
                .cold_ledger
                .as_ref()
                .is_some_and(|ledger| ledger.directory.sketch_saturated()),
            restaged_entries: self.verifier.restaged_ids.len() as u64,
            restaged_bound: CONFIRMED_RESTAGED_RETAINED as u64,
            restaged_total: self.verifier.restaged_total,
            evicted_confirmed_total: self.verifier.evicted_total,
            cold_lookups: self.verifier.cold_lookups,
            cold_misses: self.verifier.cold_misses,
        }
    }

    /// The actual durability tier of the underlying medium (the
    /// honest platform boundary — Windows carries the process-crash
    /// tier, never presented as power-loss durability).
    pub fn sync_tier(&self) -> SyncTier {
        self.verifier.sync_tier()
    }

    /// The authority mode from the founding record (never assumed).
    pub fn authority(&self) -> Option<(AuthorityMode, &str)> {
        self.verifier.authority()
    }
}

#[cfg(test)]
mod tests;
