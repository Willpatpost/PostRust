use super::*;
use crate::consequence::{AwardCheckpoint, Coverage, OccurrenceSpan};
use crate::envelope::{CounterValues, SignalLane, SourceBaseline};
use crate::fault::{FaultAction, FaultControl, FaultPoint};
use crate::local::LocalFileMedium;
use engine_core::Encoder;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

struct TestDir(PathBuf);

impl TestDir {
    fn new(label: &str) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("s7-p3-unit-{}-{label}-{seq}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create test root");
        TestDir(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn store(&self) -> PathBuf {
        self.0.join("store")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Idempotently founds the campaign store (the founding is the
/// application's setup act, never a per-commit decision).
fn ensure_founded(dir: &TestDir) {
    let mut medium = LocalFileMedium::open(dir.store()).unwrap();
    if medium.head().unwrap().is_some() {
        return;
    }
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "pipeline-campaign", 0);
    match medium.append(&founding, &[], None).unwrap() {
        AppendOutcome::Accepted { .. } => {}
        other => panic!("the founding must accept: {other:?}"),
    }
}

fn clean_medium(dir: &TestDir) -> LocalFileMedium {
    ensure_founded(dir);
    LocalFileMedium::open(dir.store()).unwrap()
}

struct Boundary {
    position: SourcePosition,
    classification: DurabilityClass,
    dependencies: Vec<TransactionId>,
    frontier: Vec<FrontierEntry>,
    plan: Vec<u8>,
}

fn boundary(index: u64) -> Boundary {
    Boundary {
        position: SourcePosition {
            head: None,
            tick: 100 + index,
        },
        classification: DurabilityClass::DurableEligible,
        dependencies: Vec::new(),
        frontier: vec![FrontierEntry {
            region: 1,
            episode: index,
        }],
        plan: format!("plan-{index}").into_bytes(),
    }
}

fn fresh_pipeline(dir: &TestDir) -> CommitPipeline<LocalFileMedium> {
    let journal = T1Journal::open(dir.path().join("journal.t1")).unwrap();
    CommitPipeline::open(clean_medium(dir), journal).unwrap()
}

#[cfg(any(unix, windows))]
#[test]
fn capture_reconciles_after_operating_system_sync_error() {
    let dir = TestDir::new("os-sync-error");
    let path = dir.path().join("journal.t1");
    let mut journal = T1Journal::create_bound_generation(
        &path,
        &crate::hash::hash_object(b"founding"),
        &crate::hash::hash_object(b"root"),
    )
    .unwrap();
    // Windows rejects FlushFileBuffers on a read-only handle. Unix rejects
    // fsync on a socket. Both exercise File::sync_all's actual error path.
    #[cfg(windows)]
    let handle = fs::File::open(&path).unwrap();
    #[cfg(unix)]
    let handle = {
        let (socket, _peer) = std::os::unix::net::UnixStream::pair().unwrap();
        fs::File::from(std::os::fd::OwnedFd::from(socket))
    };
    assert!(handle.sync_all().is_err());
    let barriers = journal.sync_count();
    journal.use_handle_for_next_sync(handle);
    let mut pipeline = CommitPipeline::open(clean_medium(&dir), journal).unwrap();
    pipeline.stage(staged_envelope(1)).unwrap();
    let b = boundary(1);
    let receipt = pipeline
        .capture(
            b.position,
            b.classification,
            b.dependencies,
            b.frontier,
            b.plan,
        )
        .unwrap();
    assert!(receipt.reconciled);
    assert_eq!(pipeline.journal().sync_count(), barriers + 1);
    assert!(pipeline.journal().is_committed(receipt.journal.id));
    capture_index(&mut pipeline, 2);
}

fn capture_index(pipeline: &mut CommitPipeline<LocalFileMedium>, index: u64) -> TransactionId {
    pipeline.stage(staged_envelope(index)).unwrap();
    let boundary = boundary(index);
    let receipt = pipeline
        .capture(
            boundary.position,
            boundary.classification,
            boundary.dependencies,
            boundary.frontier,
            boundary.plan,
        )
        .unwrap();
    assert!(!receipt.reconciled);
    receipt.journal.id
}

fn staged_envelope(index: u64) -> ConsequenceEnvelope {
    ConsequenceEnvelope::capture(
        ConsequenceId::new(1, index, 1),
        vec![ClassifiedSpan {
            span: OccurrenceSpan::new(2 * (index - 1), 2 * index).unwrap(),
            class: DurabilityClass::DurableEligible,
        }],
        SignalLane::Captured,
        CounterValues::default(),
        SourceBaseline {
            counters: CounterValues::default(),
            award: AwardCheckpoint {
                durable: Coverage::new(),
                provisional: Coverage::new(),
            },
        },
        SourcePosition {
            head: None,
            tick: 100 + index,
        },
    )
    .unwrap()
}

// ------------------------------------------------------------ the flow

/// (nov29audit PERSIST-10) The capture path's clone census: one
/// capture of a staged batch must deep-clone the envelope batch
/// ZERO times — the audit's finding had the staged batch cloned
/// TWICE per capture (the pipeline's `staged.clone()` building
/// the append input, then the journal's
/// `input.envelopes.clone()` retaining the committed state); the
/// prescribed shape moves the batch (the append takes `&mut` and
/// drains into the committed state, the capture moves
/// `mem::take`), so neither site may copy it. The census is
/// COUNTED (clone calls per capture), never timed — the RENDER-07
/// discipline. RED at the audited tree: both counters fired once
/// per capture.
#[test]
fn capture_deep_clones_the_staged_batch_zero_times() {
    let dir = TestDir::new("p10-clone-census");
    let mut pipeline = fresh_pipeline(&dir);
    for index in 1..=8u64 {
        pipeline.stage(staged_envelope(index)).unwrap();
    }
    crate::journal::STAGED_BATCH_CLONES.with(|count| count.set(0));
    crate::journal::COMMITTED_BATCH_CLONES.with(|count| count.set(0));
    let boundary_input = boundary(1);
    let receipt = pipeline
        .capture(
            boundary_input.position,
            boundary_input.classification,
            boundary_input.dependencies,
            boundary_input.frontier,
            boundary_input.plan,
        )
        .unwrap();
    assert!(!receipt.reconciled);
    let staged_clones = crate::journal::STAGED_BATCH_CLONES.with(|count| count.get());
    let committed_clones = crate::journal::COMMITTED_BATCH_CLONES.with(|count| count.get());
    assert_eq!(
        (staged_clones, committed_clones),
        (0, 0),
        "the staged envelope batch moves through the capture boundary — \
         no site may deep-clone it"
    );
    // The capture itself stays exactly correct: every staged key
    // is journaled under the receipt's transaction.
    for index in 1..=8u64 {
        let status = pipeline.status(ConsequenceId::new(1, index, 1)).unwrap();
        assert_eq!(status.phase, KeyPhase::JournaledT1);
        assert_eq!(status.transaction, Some(receipt.journal.id));
    }
}

#[test]
fn stage_capture_commit_confirms_end_to_end() {
    let dir = TestDir::new("end-to-end");
    let mut pipeline = fresh_pipeline(&dir);
    for index in 1..=3u64 {
        pipeline.stage(staged_envelope(index)).unwrap();
        assert_eq!(
            pipeline
                .status(ConsequenceId::new(1, index, 1))
                .unwrap()
                .phase,
            KeyPhase::InMemory
        );
    }
    let boundary = boundary(1);
    let receipt = pipeline
        .capture(
            boundary.position,
            boundary.classification,
            boundary.dependencies,
            boundary.frontier,
            boundary.plan,
        )
        .unwrap();
    for index in 1..=3u64 {
        assert_eq!(
            pipeline
                .status(ConsequenceId::new(1, index, 1))
                .unwrap()
                .phase,
            KeyPhase::JournaledT1
        );
        assert_eq!(
            pipeline
                .status(ConsequenceId::new(1, index, 1))
                .unwrap()
                .transaction,
            Some(receipt.journal.id)
        );
    }

    let CommitOutcome::Confirmed(confirmation) = pipeline.commit_canonical().unwrap() else {
        panic!("expected confirmation");
    };
    assert_eq!(confirmation.keys.len(), 3);
    assert_eq!(confirmation.epoch, 1, "founding epoch 0 + one revision");
    assert_eq!(confirmation.authority, AuthorityMode::Standalone);
    assert_eq!(confirmation.label, ConfirmationLabel::T3LocalStandalone);
    assert_eq!(confirmation.label.to_string(), "T3-local (standalone)");
    for index in 1..=3u64 {
        let id = ConsequenceId::new(1, index, 1);
        assert_eq!(
            pipeline.status(id).unwrap().phase,
            KeyPhase::InConfirmedChain
        );
        assert!(pipeline.is_confirmed(id));
        // The per-key coverage evidence — individually tracked,
        // never a batch aggregate alone.
        assert_eq!(
            pipeline.confirmed_coverage(id).unwrap(),
            staged_envelope(index).sub_spans.as_slice()
        );
    }
    // The chain holds founding + one revision; re-committing is a
    // no-op.
    assert_eq!(
        pipeline.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );
    let mut check = LocalFileMedium::open(dir.store()).unwrap();
    assert_eq!(check.validate().unwrap().records, 2);
}

#[test]
fn t1_pending_until_genuine_t3() {
    let dir = TestDir::new("t1-pending");
    let mut pipeline = fresh_pipeline(&dir);
    capture_index(&mut pipeline, 1);
    // Journaled (T1) — durable and replayable, but NOT confirmed:
    // the chain holds only the founding revision.
    assert_eq!(
        pipeline.status(ConsequenceId::new(1, 1, 1)).unwrap().phase,
        KeyPhase::JournaledT1
    );
    assert!(!pipeline.is_confirmed(ConsequenceId::new(1, 1, 1)));
    let mut check = LocalFileMedium::open(dir.store()).unwrap();
    assert_eq!(check.validate().unwrap().records, 1);
    // The confirmation flips the phase only through the verified
    // chain inclusion.
    let CommitOutcome::Confirmed(_) = pipeline.commit_canonical().unwrap() else {
        panic!("expected confirmation");
    };
    assert_eq!(
        pipeline.status(ConsequenceId::new(1, 1, 1)).unwrap().phase,
        KeyPhase::InConfirmedChain
    );
}

#[test]
fn confirmation_rejects_mismatched_attempts() {
    let dir = TestDir::new("confirm-invalid");
    let mut pipeline = fresh_pipeline(&dir);
    let transaction = capture_index(&mut pipeline, 1);
    let CommitOutcome::Confirmed(confirmation) = pipeline.commit_canonical().unwrap() else {
        panic!("expected confirmation");
    };
    // The real batch object is content-addressed — rebuilding the
    // same entries reproduces the exact on-chain bytes (and
    // therefore the same hash), so a doctored attempt against it
    // reaches the individual validation rather than a missing
    // object.
    let real = ConsequenceBatch {
        entries: vec![BatchEntry {
            id: ConsequenceId::new(1, 1, 1),
            transaction,
            coverage: staged_envelope(1).sub_spans.clone(),
            effect: staged_envelope(1).effect_commitment().unwrap(),
        }],
    };
    let object = StoredObject::new(real.canonical_bytes().unwrap()).unwrap();
    // (a) The coverage lies about what was attempted — the
    // individual validation must catch it and never report a
    // false T3.
    let mut keys = BTreeMap::new();
    keys.insert(
        ConsequenceId::new(1, 1, 1),
        (
            vec![ClassifiedSpan {
                span: OccurrenceSpan::new(99, 100).unwrap(),
                class: DurabilityClass::DurableEligible,
            }],
            transaction,
            staged_envelope(1).effect_commitment().unwrap(),
        ),
    );
    let attempt = PendingAttempt {
        record: RevisionRecord::regular(confirmation.revision, confirmation.epoch, 101),
        batch_hash: object.hash(),
        keys,
        ticks: BTreeMap::new(),
    };
    assert!(matches!(
        pipeline.verifier.confirm(&attempt),
        Err(PipelineError::ConfirmationInvalid {
            detail: "payload-mismatch-in-confirmed-batch"
        })
    ));
    // (b) A key the confirmed batch never carried.
    let mut keys = BTreeMap::new();
    keys.insert(
        ConsequenceId::new(1, 1, 1),
        (
            staged_envelope(1).sub_spans.clone(),
            transaction,
            staged_envelope(1).effect_commitment().unwrap(),
        ),
    );
    keys.insert(
        ConsequenceId::new(1, 5, 1),
        (
            staged_envelope(5).sub_spans.clone(),
            transaction,
            staged_envelope(5).effect_commitment().unwrap(),
        ),
    );
    let batch_hash = object.hash();
    let attempt = PendingAttempt {
        record: RevisionRecord::regular(confirmation.revision, confirmation.epoch, 101),
        batch_hash,
        keys,
        ticks: BTreeMap::new(),
    };
    assert!(matches!(
        pipeline.verifier.confirm(&attempt),
        Err(PipelineError::ConfirmationInvalid {
            detail: "batch-key-set-mismatch"
        })
    ));
}

#[test]
fn unknown_installed_reconciles_to_confirmed() {
    let dir = TestDir::new("unknown-installed");
    // The store is founded through a clean instance; the
    // pipeline's medium carries the fault — the rename happens,
    // the acknowledgment is lost.
    ensure_founded(&dir);
    let journal = T1Journal::open(dir.path().join("journal.t1")).unwrap();
    let medium = LocalFileMedium::open_with(
        dir.store(),
        Some(FaultControl::new().arm(FaultPoint::AfterHeadRename, FaultAction::InjectError)),
    )
    .unwrap();
    let mut pipeline = CommitPipeline::open(medium, journal).unwrap();
    capture_index(&mut pipeline, 1);
    let CommitOutcome::Unknown { revision, .. } = pipeline.commit_canonical().unwrap() else {
        panic!("expected unknown");
    };
    assert_eq!(
        pipeline.status(ConsequenceId::new(1, 1, 1)).unwrap().phase,
        KeyPhase::JournaledT1,
        "an unknown outcome is never a confirmation"
    );
    // A new attempt is refused until the unknown is resolved
    // (identity exactness).
    assert!(matches!(
        pipeline.commit_canonical(),
        Err(PipelineError::AttemptUnresolved { revision: pending }) if pending == revision
    ));
    let ReconcileOutcome::Confirmed(confirmation) = pipeline.reconcile_pending().unwrap() else {
        panic!("expected installed confirmation");
    };
    assert_eq!(confirmation.revision, revision);
    assert_eq!(
        pipeline.status(ConsequenceId::new(1, 1, 1)).unwrap().phase,
        KeyPhase::InConfirmedChain
    );
    let mut check = LocalFileMedium::open(dir.store()).unwrap();
    assert_eq!(check.validate().unwrap().records, 2);
}

#[test]
fn unknown_absent_retries_idempotently() {
    let dir = TestDir::new("unknown-absent");
    // Founded through a clean instance; the pipeline's medium
    // fails before the rename — Unknown, not installed.
    ensure_founded(&dir);
    let journal = T1Journal::open(dir.path().join("journal.t1")).unwrap();
    let medium = LocalFileMedium::open_with(
        dir.store(),
        Some(FaultControl::new().arm(FaultPoint::HeadTmpWritten, FaultAction::InjectError)),
    )
    .unwrap();
    let mut pipeline = CommitPipeline::open(medium, journal).unwrap();
    capture_index(&mut pipeline, 1);
    let CommitOutcome::Unknown { .. } = pipeline.commit_canonical().unwrap() else {
        panic!("expected unknown");
    };
    assert_eq!(
        pipeline.reconcile_pending().unwrap(),
        ReconcileOutcome::NotInstalled
    );
    // The retry on the still-faulted medium is ambiguous again —
    // retained, never guessed.
    let CommitOutcome::Unknown { .. } = pipeline.retry_pending().unwrap() else {
        panic!("expected the retry to stay ambiguous on the faulted medium");
    };
    assert_eq!(
        pipeline.reconcile_pending().unwrap(),
        ReconcileOutcome::NotInstalled
    );
    // Recovery through a clean instance: the same content
    // identity (the same batch bytes, hash, and idempotency key)
    // installs exactly once — no duplicate revision, no duplicate
    // effect.
    drop(pipeline);
    let mut recovered = fresh_pipeline(&dir);
    let CommitOutcome::Confirmed(_) = recovered.commit_canonical().unwrap() else {
        panic!("expected confirmation");
    };
    assert_eq!(
        recovered.status(ConsequenceId::new(1, 1, 1)).unwrap().phase,
        KeyPhase::InConfirmedChain
    );
    let mut check = LocalFileMedium::open(dir.store()).unwrap();
    assert_eq!(check.validate().unwrap().records, 2, "one revision only");
}

/// (P3-L3) The readback-losing medium (the pending-retention test
/// seam): after the first ACCEPTED append, the NEXT `read_object`
/// fails ONCE with the worker-death class — the reply the
/// transport loses after append admission, surfacing exactly
/// inside the confirmation procedure's readback walk.
/// Classification stays provider-side (delegated, never routed
/// through the failing read) so the failure lands on the batch
/// readback the confirmation performs.
struct ReadbackLosingMedium<M: CanonicalMedium> {
    inner: M,
    lose_next_readback: bool,
}

impl<M: CanonicalMedium> ReadbackLosingMedium<M> {
    fn over(inner: M) -> Self {
        ReadbackLosingMedium {
            inner,
            lose_next_readback: false,
        }
    }
}

impl<M: CanonicalMedium> CanonicalMedium for ReadbackLosingMedium<M> {
    fn head(&mut self) -> Result<Option<Hash>, MediumError> {
        self.inner.head()
    }
    fn append_admitted(
        &mut self,
        admitted: crate::medium::AdmittedAppend,
        expected_parent: Option<Hash>,
    ) -> Result<AppendOutcome, MediumError> {
        let outcome = self.inner.append_admitted(admitted, expected_parent)?;
        if matches!(outcome, AppendOutcome::Accepted { .. }) {
            self.lose_next_readback = true;
        }
        Ok(outcome)
    }
    fn read_record(&mut self, id: &Hash) -> Result<RevisionRecord, MediumError> {
        self.inner.read_record(id)
    }
    fn read_object(&mut self, hash: &Hash) -> Result<Vec<u8>, MediumError> {
        if self.lose_next_readback {
            self.lose_next_readback = false;
            return Err(MediumError::WorkerUnavailable {
                detail: "readback lost after append admission".to_owned(),
            });
        }
        self.inner.read_object(hash)
    }
    fn classify_object(&mut self, hash: &Hash) -> Result<ObjectClass, MediumError> {
        self.inner.classify_object(hash)
    }
    fn validate(&mut self) -> Result<crate::medium::ChainSummary, MediumError> {
        self.inner.validate()
    }
    fn reconcile_unknown(&mut self, candidate: &Hash) -> Result<Reconciliation, MediumError> {
        self.inner.reconcile_unknown(candidate)
    }
    fn durability_tier(&self) -> SyncTier {
        self.inner.durability_tier()
    }
    fn reclaim(
        &mut self,
        directive: &crate::reclaim::ReclaimDirective,
    ) -> Result<crate::reclaim::ReclaimOutcome, MediumError> {
        self.inner.reclaim(directive)
    }
    fn reclaim_pending(
        &mut self,
        directive: &crate::reclaim::ReclaimDirective,
    ) -> Result<bool, MediumError> {
        self.inner.reclaim_pending(directive)
    }
    fn begin_reclamation(
        &mut self,
        audit: &Hash,
        mk: &Hash,
        tick: u64,
    ) -> Result<crate::reclaim::BeginPublicationOutcome, MediumError> {
        self.inner.begin_reclamation(audit, mk, tick)
    }
    fn verify_begin_authority(
        &mut self,
        audit: &Hash,
        mk: &Hash,
    ) -> Result<crate::reclaim::BeginAuthority, MediumError> {
        self.inner.verify_begin_authority(audit, mk)
    }
    fn begin_reclamation_v2(
        &mut self,
        mk: &Hash,
        tick: u64,
    ) -> Result<crate::reclaim::BeginPublicationOutcome, MediumError> {
        self.inner.begin_reclamation_v2(mk, tick)
    }
    fn verify_begin_authority_v2(
        &mut self,
        mk: &Hash,
    ) -> Result<crate::reclaim::BeginAuthority, MediumError> {
        self.inner.verify_begin_authority_v2(mk)
    }
    fn observe_range_terminal_under_coordination(
        &mut self,
        expected: &crate::range_completion::RangeCompletionContext,
        limits: &crate::range_installation::RangeInstallationLimits,
    ) -> Result<crate::range_installation::CoordinatedObservation, MediumError> {
        self.inner
            .observe_range_terminal_under_coordination(expected, limits)
    }
}

/// (P3-L3) The single retained copy survives a failed readback:
/// the confirmation takes the candidate OUT of the pending slot
/// for the verification and restores it on every failure — a
/// worker-death readback after an ACCEPTED append still maps to
/// `Unknown{WorkerReplyLost}` with the attempt retained (never a
/// discarded unresolved obligation), the slot still refuses a new
/// submission, and the retry confirms the installed attempt
/// through the recovered readback.
#[test]
fn readback_failure_retains_the_single_pending_copy() {
    let dir = TestDir::new("readback-retention");
    ensure_founded(&dir);
    let journal = T1Journal::open(dir.path().join("journal.t1")).unwrap();
    let medium = ReadbackLosingMedium::over(LocalFileMedium::open(dir.store()).unwrap());
    let mut pipeline = CommitPipeline::open(medium, journal).unwrap();
    capture_index_on(&mut pipeline, 1);
    // The append is ACCEPTED; the confirmation's readback loses
    // the reply — the exact window the retained copy exists for.
    let revision = match pipeline.commit_canonical().unwrap() {
        CommitOutcome::Unknown {
            revision,
            reason: UnknownReason::WorkerReplyLost,
        } => revision,
        other => panic!("expected the worker-reply-lost Unknown, observed {other:?}"),
    };
    // The failed verification RESTORED the single retained copy —
    // the unresolved obligation is still observable and still
    // refuses a new submission.
    assert_eq!(pipeline.verifier.pending_revision(), Some(revision));
    assert!(matches!(
        pipeline.commit_canonical(),
        Err(PipelineError::AttemptUnresolved { revision: pending }) if pending == revision
    ));
    // The append WAS installed: the retry's walk confirms it
    // through the recovered readback, and the slot clears only on
    // that verified confirmation.
    let CommitOutcome::Confirmed(receipt) = pipeline.retry_pending().unwrap() else {
        panic!("expected the retry to confirm the installed attempt");
    };
    assert_eq!(receipt.keys, vec![ConsequenceId::new(1, 1, 1)]);
    assert_eq!(pipeline.verifier.pending_revision(), None);
    assert!(pipeline.is_confirmed(ConsequenceId::new(1, 1, 1)));
    assert_eq!(
        pipeline.status(ConsequenceId::new(1, 1, 1)).unwrap().phase,
        KeyPhase::InConfirmedChain
    );
    let mut check = LocalFileMedium::open(dir.store()).unwrap();
    assert_eq!(check.validate().unwrap().records, 2, "one revision only");
}

#[test]
fn stale_parent_rebases_preserving_identity() {
    let dir = TestDir::new("stale-rebase");
    // Two pipelines over one store, separate journals. B opens
    // before A commits, so B appends against the founding — the
    // stale-parent path.
    let journal_a = T1Journal::open(dir.path().join("journal-a.t1")).unwrap();
    let mut a = CommitPipeline::open(clean_medium(&dir), journal_a).unwrap();
    let journal_b = T1Journal::open(dir.path().join("journal-b.t1")).unwrap();
    let mut b = CommitPipeline::open(clean_medium(&dir), journal_b).unwrap();

    capture_index(&mut a, 1);
    let CommitOutcome::Confirmed(confirmation_a) = a.commit_canonical().unwrap() else {
        panic!("expected A confirmed");
    };

    // B stages its own identity (a different episode) and commits
    // against its verified head (the founding) — stale.
    pipeline_stage_b(&mut b, 2);
    let CommitOutcome::Confirmed(confirmation_b) = b.commit_canonical().unwrap() else {
        panic!("expected B confirmed through the rebase");
    };
    assert_ne!(confirmation_a.revision, confirmation_b.revision);
    // The per-key identity and coverage survived the rebase
    // unchanged.
    let id = ConsequenceId::new(1, 2, 1);
    assert_eq!(b.status(id).unwrap().phase, KeyPhase::InConfirmedChain);
    assert_eq!(
        b.confirmed_coverage(id).unwrap(),
        staged_envelope(2).sub_spans.as_slice()
    );
    // B's re-walk also collected A's keys (the chain's committed
    // set is global).
    assert!(b.is_confirmed(ConsequenceId::new(1, 1, 1)));
    let mut check = LocalFileMedium::open(dir.store()).unwrap();
    assert_eq!(check.validate().unwrap().records, 3, "founding + A + B");
}

fn pipeline_stage_b(pipeline: &mut CommitPipeline<LocalFileMedium>, index: u64) {
    pipeline.stage(staged_envelope(index)).unwrap();
    let boundary = boundary(index);
    pipeline
        .capture(
            boundary.position,
            boundary.classification,
            boundary.dependencies,
            boundary.frontier,
            boundary.plan,
        )
        .unwrap();
}

#[test]
fn foreign_confirmation_never_duplicates() {
    let dir = TestDir::new("foreign-confirmed");
    // A commits key k1; B — with its own journal holding the SAME
    // deterministic identity — commits after A: the re-walk finds
    // k1 already chain-confirmed, so B confirms without
    // re-submitting (no duplicate revision, no duplicate effect).
    let journal_a = T1Journal::open(dir.path().join("journal-a.t1")).unwrap();
    let mut a = CommitPipeline::open(clean_medium(&dir), journal_a).unwrap();
    let journal_b = T1Journal::open(dir.path().join("journal-b.t1")).unwrap();
    let mut b = CommitPipeline::open(clean_medium(&dir), journal_b).unwrap();

    capture_index(&mut a, 1);
    let CommitOutcome::Confirmed(_) = a.commit_canonical().unwrap() else {
        panic!("expected A confirmed");
    };
    pipeline_stage_b(&mut b, 1);
    let CommitOutcome::Confirmed(receipt) = b.commit_canonical().unwrap() else {
        panic!("expected the foreign confirmation");
    };
    assert_eq!(receipt.revision, a_head(&dir), "the confirming chain tip");
    assert_eq!(
        b.status(ConsequenceId::new(1, 1, 1)).unwrap().phase,
        KeyPhase::InConfirmedChain
    );
    let mut check = LocalFileMedium::open(dir.store()).unwrap();
    assert_eq!(
        check.validate().unwrap().records,
        2,
        "no duplicate revision"
    );
}

fn a_head(dir: &TestDir) -> Hash {
    let mut medium = LocalFileMedium::open(dir.store()).unwrap();
    medium.head().unwrap().expect("founded")
}

#[test]
fn duplicate_identity_reuse_fails_closed() {
    let dir = TestDir::new("duplicate-reuse");
    let mut pipeline = fresh_pipeline(&dir);
    capture_index(&mut pipeline, 1);
    // A different envelope under the same identity — conflicting
    // reuse.
    let mut conflicting = staged_envelope(2);
    conflicting.id = ConsequenceId::new(1, 1, 1);
    assert!(matches!(
        pipeline.stage(conflicting),
        Err(PipelineError::ConflictingReuse { .. })
    ));
    // A byte-identical restage is a no-op.
    let staged = pipeline.authority.staged.len();
    pipeline.stage(staged_envelope(2)).unwrap();
    assert_eq!(pipeline.authority.staged.len(), staged + 1);
    let before = pipeline.authority.staged.len();
    pipeline.stage(staged_envelope(2)).unwrap();
    assert_eq!(
        pipeline.authority.staged.len(),
        before,
        "the identical restage is a no-op"
    );

    // Two journal transactions claiming one identity (built
    // directly through the journal — the pipeline is dropped
    // first: the journal's flock is held for the instance
    // lifetime) fail the batch collection.
    drop(pipeline);
    let mut raw = T1Journal::open(dir.path().join("journal.t1")).unwrap();
    let boundary = boundary(9);
    let mut input = TransactionInput {
        envelopes: vec![staged_envelope(1)],
        position: boundary.position,
        classification: boundary.classification,
        dependencies: boundary.dependencies,
        frontier: boundary.frontier,
        plan: b"plan-other".to_vec(),
    };
    raw.append_transaction(&mut input).unwrap();
    drop(raw);
    let mut pipeline = fresh_pipeline(&dir);
    assert!(matches!(
        pipeline.commit_canonical(),
        Err(PipelineError::ConflictingReuse { .. })
    ));
}

#[test]
fn canceled_transactions_are_excluded_from_the_batch() {
    let dir = TestDir::new("canceled-excluded");
    let mut pipeline = fresh_pipeline(&dir);
    let first = capture_index(&mut pipeline, 1);
    let second = capture_index(&mut pipeline, 2);
    pipeline
        .cancel_transaction(first, CancellationReason::ApplicationPolicy, b"policy")
        .unwrap();
    let CommitOutcome::Confirmed(confirmation) = pipeline.commit_canonical().unwrap() else {
        panic!("expected confirmation");
    };
    assert_eq!(confirmation.keys, vec![ConsequenceId::new(1, 2, 1)]);
    assert_eq!(
        pipeline.status(ConsequenceId::new(1, 1, 1)).unwrap().phase,
        KeyPhase::JournaledT1,
        "the canceled transaction's key stays T1-pending, never submitted"
    );
    assert!(pipeline.is_confirmed(ConsequenceId::new(1, 2, 1)));
    assert!(!pipeline.is_confirmed(ConsequenceId::new(1, 1, 1)));
    let _ = second;
}

#[test]
fn mark_applied_tracks_pending_vs_confirmed() {
    let dir = TestDir::new("applied-pending");
    let mut pipeline = fresh_pipeline(&dir);
    // Applying an unstaged key is refused (durable-before-discard).
    pipeline.stage(staged_envelope(1)).unwrap();
    assert!(matches!(
        pipeline.mark_applied(&[ConsequenceId::new(1, 1, 1)]),
        Err(PipelineError::AppliedBeforeJournal { .. })
    ));
    assert!(matches!(
        pipeline.mark_applied(&[ConsequenceId::new(9, 9, 9)]),
        Err(PipelineError::UnknownKey { .. })
    ));
    let boundary = boundary(1);
    pipeline
        .capture(
            boundary.position,
            boundary.classification,
            boundary.dependencies,
            boundary.frontier,
            boundary.plan,
        )
        .unwrap();
    // The effect exists in live state while the canonical commit
    // is pending — never conflated with durability.
    pipeline
        .mark_applied(&[ConsequenceId::new(1, 1, 1)])
        .unwrap();
    assert_eq!(
        pipeline.status(ConsequenceId::new(1, 1, 1)).unwrap().phase,
        KeyPhase::AppliedToLivePending
    );
    assert!(!pipeline.is_confirmed(ConsequenceId::new(1, 1, 1)));
    let CommitOutcome::Confirmed(_) = pipeline.commit_canonical().unwrap() else {
        panic!("expected confirmation");
    };
    assert_eq!(
        pipeline.status(ConsequenceId::new(1, 1, 1)).unwrap().phase,
        KeyPhase::InConfirmedChain
    );
}

#[test]
fn reopen_derives_statuses_from_chain_and_journal() {
    let dir = TestDir::new("reopen");
    let mut pipeline = fresh_pipeline(&dir);
    capture_index(&mut pipeline, 1);
    capture_index(&mut pipeline, 2);
    let CommitOutcome::Confirmed(_) = pipeline.commit_canonical().unwrap() else {
        panic!("expected confirmation");
    };
    capture_index(&mut pipeline, 3);
    // Staged-but-uncaptured keys are honestly lost across
    // sessions (P0-5).
    pipeline.stage(staged_envelope(4)).unwrap();
    drop(pipeline);

    let reopened = fresh_pipeline(&dir);
    assert_eq!(
        reopened.status(ConsequenceId::new(1, 1, 1)).unwrap().phase,
        KeyPhase::InConfirmedChain
    );
    assert_eq!(
        reopened.status(ConsequenceId::new(1, 2, 1)).unwrap().phase,
        KeyPhase::InConfirmedChain
    );
    assert_eq!(
        reopened.status(ConsequenceId::new(1, 3, 1)).unwrap().phase,
        KeyPhase::JournaledT1
    );
    assert!(reopened.status(ConsequenceId::new(1, 4, 1)).is_none());
    assert!(reopened.is_confirmed(ConsequenceId::new(1, 1, 1)));
}

#[test]
fn medium_failure_leaves_commits_pending() {
    let dir = TestDir::new("medium-failure");
    ensure_founded(&dir);
    let journal = T1Journal::open(dir.path().join("journal.t1")).unwrap();
    let medium = LocalFileMedium::open_with(
        dir.store(),
        Some(FaultControl::new().arm(FaultPoint::BeforeLock, FaultAction::InjectError)),
    )
    .unwrap();
    let mut pipeline = CommitPipeline::open(medium, journal).unwrap();
    capture_index(&mut pipeline, 1);
    // A pre-window medium failure is a clean error — the commit
    // stays pending and the gates hold.
    assert!(matches!(
        pipeline.commit_canonical(),
        Err(PipelineError::Medium(_))
    ));
    assert_eq!(
        pipeline.status(ConsequenceId::new(1, 1, 1)).unwrap().phase,
        KeyPhase::JournaledT1
    );
    // Recovery through a clean medium instance confirms.
    drop(pipeline);
    let mut recovered = fresh_pipeline(&dir);
    let CommitOutcome::Confirmed(_) = recovered.commit_canonical().unwrap() else {
        panic!("expected confirmation");
    };
}

#[test]
fn conflicting_canonical_identities_across_batches_rejected() {
    // The review's finding: two valid canonical batches claiming
    // the SAME ConsequenceId — the exact-provenance standard
    // rejects the second, never overwriting the first revision's
    // evidence. The normal pipeline flow cannot produce the
    // conflict (the stale-path re-walk filters confirmed keys
    // before any re-submission), so the second batch is a
    // hand-crafted valid revision — exactly the defensive scope
    // of the walk's contract: ANY valid chain.
    let dir = TestDir::new("canonical-conflict");
    ensure_founded(&dir);
    let identity = ConsequenceId::new(1, 1, 1);
    // The first canonical batch, through the pipeline.
    let journal = T1Journal::open(dir.path().join("journal-a.t1")).unwrap();
    let mut writer =
        CommitPipeline::open(LocalFileMedium::open(dir.store()).unwrap(), journal).unwrap();
    let transaction = capture_index(&mut writer, 1);
    let CommitOutcome::Confirmed(first) = writer.commit_canonical().unwrap() else {
        panic!("expected the first confirmation");
    };
    assert_eq!(first.keys, vec![identity]);
    let confirming = first.revision;
    let head_epoch = first.epoch;
    drop(writer);
    // The conflicting second batch: a valid revision on top of
    // the confirming one, carrying the same identity under a
    // different coverage (a different content hash — the medium
    // accepts it; only the pipeline's provenance standard
    // rejects the claim).
    let batch = ConsequenceBatch {
        entries: vec![BatchEntry {
            id: identity,
            transaction,
            coverage: vec![ClassifiedSpan {
                span: OccurrenceSpan::new(2, 4).unwrap(),
                class: DurabilityClass::DurableEligible,
            }],
            effect: staged_envelope(1).effect_commitment().unwrap(),
        }],
    };
    let batch_bytes = batch.canonical_bytes().unwrap();
    let batch_object = StoredObject::new(batch_bytes).unwrap();
    let batch_hash = batch_object.hash();
    let record = RevisionRecord::regular(confirming, head_epoch, 0)
        .with_idempotency_key(batch_hash.as_bytes().to_vec())
        .with_content_refs(vec![batch_hash]);
    let mut medium = LocalFileMedium::open(dir.store()).unwrap();
    match medium
        .append(
            &record,
            std::slice::from_ref(&batch_object),
            Some(confirming),
        )
        .unwrap()
    {
        AppendOutcome::Accepted { .. } => {}
        other => panic!("the conflicting revision must append: {other:?}"),
    }
    drop(medium);
    // A fresh pipeline over the conflicted chain fails closed at
    // its session-open walk — the second batch's claim on the
    // identity is rejected, the first's evidence preserved.
    let journal = T1Journal::open(dir.path().join("journal-b.t1")).unwrap();
    let error = match CommitPipeline::open(LocalFileMedium::open(dir.store()).unwrap(), journal) {
        Ok(_) => panic!("the conflicted chain must fail the open"),
        Err(error) => error,
    };
    assert!(
        matches!(
            &error,
            PipelineError::CanonicalIdentityConflict {
                id,
                first_revision,
                second_revision: _,
            } if *id == identity && *first_revision == confirming
        ),
        "the conflicting canonical identity fails closed: {error}"
    );
}

#[test]
fn foreign_receipt_reports_the_confirming_revision_not_the_head() {
    // The review's finding: the foreign receipt must report each
    // key's ACTUAL confirming revision and epoch — never the
    // current (unrelated, later) HEAD. Writer B confirms the
    // identity at revision R1; an unrelated revision R2 lands on
    // top; writer A's stale-path re-walk then returns the foreign
    // confirmation — which must name R1, not R2.
    let dir = TestDir::new("foreign-receipt");
    ensure_founded(&dir);
    let identity = ConsequenceId::new(1, 1, 1);
    // Writer A journals the identity and does NOT commit.
    let journal_a = T1Journal::open(dir.path().join("journal-a.t1")).unwrap();
    let mut writer_a =
        CommitPipeline::open(LocalFileMedium::open(dir.store()).unwrap(), journal_a).unwrap();
    capture_index(&mut writer_a, 1);
    // Writer B (a separate journal) confirms the identity at R1.
    let journal_b = T1Journal::open(dir.path().join("journal-b.t1")).unwrap();
    let mut writer_b =
        CommitPipeline::open(LocalFileMedium::open(dir.store()).unwrap(), journal_b).unwrap();
    capture_index(&mut writer_b, 1);
    let CommitOutcome::Confirmed(foreign) = writer_b.commit_canonical().unwrap() else {
        panic!("expected writer B's confirmation");
    };
    assert_eq!(foreign.keys, vec![identity]);
    let confirming = foreign.revision;
    let confirming_epoch = foreign.epoch;
    // An unrelated revision lands on top of the confirming one.
    capture_index(&mut writer_b, 2);
    let CommitOutcome::Confirmed(unrelated) = writer_b.commit_canonical().unwrap() else {
        panic!("expected the unrelated confirmation");
    };
    assert_ne!(unrelated.revision, confirming);
    drop(writer_b);
    // Writer A's commit: the parent is stale (the head moved past
    // the confirming revision); the suffix re-walk finds the
    // identity confirmed by R1 — the foreign receipt names R1
    // and its epoch, never the unrelated HEAD.
    let CommitOutcome::Confirmed(receipt) = writer_a.commit_canonical().unwrap() else {
        panic!("expected the foreign confirmation");
    };
    assert_eq!(receipt.keys, vec![identity]);
    assert_eq!(receipt.revision, confirming);
    assert_eq!(receipt.epoch, confirming_epoch);
    assert_ne!(receipt.revision, unrelated.revision);
}

#[test]
fn foreign_confirmation_with_conflicting_coverage_fails_closed() {
    // The re-review's finding: remaining_keys previously skipped
    // an attempted identity merely because it existed in the
    // confirmed map. Competing writers claiming the same identity
    // under DIFFERENT coverage: the foreign confirmation does not
    // satisfy the local attempt — exact-provenance equivalence
    // fails closed, never silently absorbed.
    let dir = TestDir::new("foreign-coverage-conflict");
    ensure_founded(&dir);
    let identity = ConsequenceId::new(1, 1, 1);
    // Writer A journals the identity with coverage (0, 2].
    let journal_a = T1Journal::open(dir.path().join("journal-a.t1")).unwrap();
    let mut writer_a =
        CommitPipeline::open(LocalFileMedium::open(dir.store()).unwrap(), journal_a).unwrap();
    writer_a.stage(staged_envelope(1)).unwrap();
    let boundary_a = boundary(1);
    writer_a
        .capture(
            boundary_a.position,
            boundary_a.classification,
            boundary_a.dependencies,
            boundary_a.frontier,
            boundary_a.plan,
        )
        .unwrap();
    // Writer B (a separate journal) claims the same identity under
    // DIFFERENT coverage (2, 4] and confirms it.
    let journal_b = T1Journal::open(dir.path().join("journal-b.t1")).unwrap();
    let mut writer_b =
        CommitPipeline::open(LocalFileMedium::open(dir.store()).unwrap(), journal_b).unwrap();
    writer_b
        .stage(
            ConsequenceEnvelope::capture(
                identity,
                vec![ClassifiedSpan {
                    span: OccurrenceSpan::new(2, 4).unwrap(),
                    class: DurabilityClass::DurableEligible,
                }],
                SignalLane::Captured,
                CounterValues::default(),
                SourceBaseline {
                    counters: CounterValues::default(),
                    award: AwardCheckpoint {
                        durable: Coverage::new(),
                        provisional: Coverage::new(),
                    },
                },
                SourcePosition {
                    head: None,
                    tick: 110,
                },
            )
            .unwrap(),
        )
        .unwrap();
    let boundary_b = boundary(1);
    writer_b
        .capture(
            boundary_b.position,
            boundary_b.classification,
            boundary_b.dependencies,
            boundary_b.frontier,
            boundary_b.plan,
        )
        .unwrap();
    let CommitOutcome::Confirmed(_) = writer_b.commit_canonical().unwrap() else {
        panic!("expected writer B's confirmation");
    };
    drop(writer_b);
    // Writer A's commit: the stale-path re-walk finds the identity
    // confirmed under a DIFFERENT coverage — the local attempt
    // conflicts with the canonical entry: fail closed.
    let error = writer_a.commit_canonical().unwrap_err();
    assert!(
        matches!(
            &error,
            PipelineError::ConfirmedProvenanceMismatch { id } if *id == identity
        ),
        "the conflicting coverage fails closed: {error}"
    );
}

#[test]
fn foreign_confirmation_with_conflicting_transaction_fails_closed() {
    // The same identity and coverage, but a DIFFERENT producing
    // transaction (a different plan): the canonical entry is not
    // the local attempt — exact provenance fails closed, never
    // silently absorbed.
    let dir = TestDir::new("foreign-transaction-conflict");
    ensure_founded(&dir);
    let identity = ConsequenceId::new(1, 1, 1);
    // Writer A journals the identity under plan-1.
    let journal_a = T1Journal::open(dir.path().join("journal-a.t1")).unwrap();
    let mut writer_a =
        CommitPipeline::open(LocalFileMedium::open(dir.store()).unwrap(), journal_a).unwrap();
    writer_a.stage(staged_envelope(1)).unwrap();
    let boundary_a = boundary(1);
    writer_a
        .capture(
            boundary_a.position,
            boundary_a.classification,
            boundary_a.dependencies,
            boundary_a.frontier,
            boundary_a.plan,
        )
        .unwrap();
    // Writer B claims the same identity + the same coverage under
    // a different plan (a different producing transaction) and
    // confirms it.
    let journal_b = T1Journal::open(dir.path().join("journal-b.t1")).unwrap();
    let mut writer_b =
        CommitPipeline::open(LocalFileMedium::open(dir.store()).unwrap(), journal_b).unwrap();
    writer_b.stage(staged_envelope(1)).unwrap();
    let boundary_b = boundary(2);
    writer_b
        .capture(
            boundary_b.position,
            boundary_b.classification,
            boundary_b.dependencies,
            boundary_b.frontier,
            boundary_b.plan,
        )
        .unwrap();
    let CommitOutcome::Confirmed(_) = writer_b.commit_canonical().unwrap() else {
        panic!("expected writer B's confirmation");
    };
    drop(writer_b);
    // Writer A's commit: the producing transaction differs — the
    // local attempt conflicts with the canonical entry: fail
    // closed.
    let error = writer_a.commit_canonical().unwrap_err();
    assert!(
        matches!(
            &error,
            PipelineError::ConfirmedProvenanceMismatch { id } if *id == identity
        ),
        "the conflicting transaction fails closed: {error}"
    );
}

#[test]
fn foreign_confirmation_with_matching_ids_but_conflicting_effects_fails_closed() {
    // The third re-review's finding: `TransactionId` + occurrence
    // coverage is insufficient to prove effect equivalence — the
    // same identity, span, classification, and plan (the same
    // content-blind TransactionId inputs) admits two valid
    // uniform lanes (+2 pending vs +2 captured). A foreign
    // confirmation carrying the same transaction and coverage
    // but a DIFFERENT consequential effect does not satisfy the
    // local attempt: exact effect provenance fails closed.
    let dir = TestDir::new("foreign-effect-conflict");
    ensure_founded(&dir);
    let identity = ConsequenceId::new(1, 1, 1);
    // Writer A journals the identity with the pending lane —
    // byte-identical to staged_envelope(1) but for the lane.
    let journal_a = T1Journal::open(dir.path().join("journal-a.t1")).unwrap();
    let mut writer_a =
        CommitPipeline::open(LocalFileMedium::open(dir.store()).unwrap(), journal_a).unwrap();
    writer_a
        .stage(
            ConsequenceEnvelope::capture(
                identity,
                vec![ClassifiedSpan {
                    span: OccurrenceSpan::new(0, 2).unwrap(),
                    class: DurabilityClass::DurableEligible,
                }],
                SignalLane::Pending,
                CounterValues::default(),
                SourceBaseline {
                    counters: CounterValues::default(),
                    award: AwardCheckpoint {
                        durable: Coverage::new(),
                        provisional: Coverage::new(),
                    },
                },
                SourcePosition {
                    head: None,
                    tick: 101,
                },
            )
            .unwrap(),
        )
        .unwrap();
    let boundary_a = boundary(1);
    writer_a
        .capture(
            boundary_a.position,
            boundary_a.classification,
            boundary_a.dependencies,
            boundary_a.frontier,
            boundary_a.plan,
        )
        .unwrap();
    // Writer B claims the same identity, span, class, and plan —
    // the same TransactionId and coverage — under the captured
    // lane, and confirms it.
    let journal_b = T1Journal::open(dir.path().join("journal-b.t1")).unwrap();
    let mut writer_b =
        CommitPipeline::open(LocalFileMedium::open(dir.store()).unwrap(), journal_b).unwrap();
    writer_b.stage(staged_envelope(1)).unwrap();
    let boundary_b = boundary(1);
    writer_b
        .capture(
            boundary_b.position,
            boundary_b.classification,
            boundary_b.dependencies,
            boundary_b.frontier,
            boundary_b.plan,
        )
        .unwrap();
    let CommitOutcome::Confirmed(_) = writer_b.commit_canonical().unwrap() else {
        panic!("expected writer B's confirmation");
    };
    drop(writer_b);
    // Writer A's commit: the stale-path re-walk finds the
    // identity confirmed under the same transaction and coverage
    // but a DIFFERENT effect commitment — the local attempt
    // conflicts with the canonical entry: fail closed.
    let error = writer_a.commit_canonical().unwrap_err();
    assert!(
        matches!(
            &error,
            PipelineError::ConfirmedProvenanceMismatch { id } if *id == identity
        ),
        "the conflicting effect fails closed: {error}"
    );
}

#[test]
fn nothing_pending_and_unfounded() {
    let dir = TestDir::new("nothing-pending");
    let mut pipeline = fresh_pipeline(&dir);
    assert_eq!(
        pipeline.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );
    capture_index(&mut pipeline, 1);
    let CommitOutcome::Confirmed(_) = pipeline.commit_canonical().unwrap() else {
        panic!("expected confirmation");
    };
    assert_eq!(
        pipeline.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );

    // An unfounded medium never reaches submission.
    let dir2 = TestDir::new("unfounded");
    let journal = T1Journal::open(dir2.path().join("journal.t1")).unwrap();
    let mut unfounded =
        CommitPipeline::open(LocalFileMedium::open(dir2.store()).unwrap(), journal).unwrap();
    capture_index(&mut unfounded, 1);
    assert!(matches!(
        unfounded.commit_canonical(),
        Err(PipelineError::UnfoundedMedium)
    ));
}

#[test]
fn empty_boundary_capture_is_journal_only() {
    let dir = TestDir::new("empty-boundary");
    let mut pipeline = fresh_pipeline(&dir);
    let boundary = boundary(7);
    let receipt = pipeline
        .capture(
            boundary.position,
            boundary.classification,
            boundary.dependencies,
            boundary.frontier,
            boundary.plan,
        )
        .unwrap();
    assert_eq!(receipt.journal.record_count, 0, "a frontier-only boundary");
    assert_eq!(
        pipeline.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );
}

// ------------------------------------------------------- batch codec

#[test]
fn batch_codec_round_trips_and_rejects_corruption() {
    let batch = ConsequenceBatch {
        entries: vec![
            BatchEntry {
                id: ConsequenceId::new(1, 2, 3),
                transaction: TransactionId(Hash::from_bytes(&[7u8; 32]).unwrap()),
                coverage: vec![
                    ClassifiedSpan {
                        span: OccurrenceSpan::new(0, 2).unwrap(),
                        class: DurabilityClass::DurableEligible,
                    },
                    ClassifiedSpan {
                        span: OccurrenceSpan::new(5, 7).unwrap(),
                        class: DurabilityClass::EncounterProvisional,
                    },
                ],
                effect: Hash::from_bytes(&[11u8; 32]).unwrap(),
            },
            BatchEntry {
                id: ConsequenceId::new(1, 2, 4),
                transaction: TransactionId(Hash::from_bytes(&[9u8; 32]).unwrap()),
                coverage: Vec::new(),
                effect: Hash::from_bytes(&[13u8; 32]).unwrap(),
            },
        ],
    };
    let bytes = batch.canonical_bytes().unwrap();
    assert_eq!(ConsequenceBatch::decode(&bytes).unwrap(), batch);
    // The class-homogeneous partition boundary: cross-class
    // adjacent sub-spans are legitimate (a mixed aggregate — the
    // encounter envelope's shape); same-class adjacent spans
    // would have composed.
    let partitioned = ConsequenceBatch {
        entries: vec![BatchEntry {
            id: ConsequenceId::new(1, 2, 3),
            transaction: TransactionId(Hash::from_bytes(&[7u8; 32]).unwrap()),
            coverage: vec![
                ClassifiedSpan {
                    span: OccurrenceSpan::new(0, 2).unwrap(),
                    class: DurabilityClass::DurableEligible,
                },
                ClassifiedSpan {
                    span: OccurrenceSpan::new(2, 4).unwrap(),
                    class: DurabilityClass::EncounterProvisional,
                },
            ],
            effect: Hash::from_bytes(&[21u8; 32]).unwrap(),
        }],
    };
    let bytes = partitioned.canonical_bytes().unwrap();
    assert_eq!(ConsequenceBatch::decode(&bytes).unwrap(), partitioned);
    let mut composed = partitioned;
    composed.entries[0].coverage[1].class = DurabilityClass::DurableEligible;
    assert!(composed.canonical_bytes().is_err());
    // Truncation at every boundary, trailing bytes, a wrong
    // schema, and descending entries all fail closed.
    for cut in 0..bytes.len() {
        assert!(ConsequenceBatch::decode(&bytes[..cut]).is_err());
    }
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(ConsequenceBatch::decode(&trailing).is_err());
    let mut wrong_schema = bytes.clone();
    wrong_schema[8 + CONSEQUENCE_BATCH_DOMAIN.len()] = 9;
    assert!(ConsequenceBatch::decode(&wrong_schema).is_err());
    let mut descending = batch.clone();
    descending.entries.reverse();
    assert!(descending.canonical_bytes().is_err());
}

// ---------------------------------------- the S6-C4 read-path corrective

/// A counting medium wrapper (the S6-C4 test seam): every
/// `read_object` and `classify_object` is counted per content
/// hash, distinguishing the CALLER-VISIBLE byte transfer (the
/// bytes read_object returns) from the implied internal read
/// volume (the classified lengths — each classification performs
/// the full verified read provider-side). A reduction in the
/// transfer is never misreported as a reduction in the physical
/// reads.
struct CountingMedium<M: CanonicalMedium> {
    inner: M,
    read_calls: std::collections::HashMap<Hash, u32>,
    read_bytes: u64,
    classify_calls: std::collections::HashMap<Hash, u32>,
    classify_volume: u64,
}

impl<M: CanonicalMedium> CountingMedium<M> {
    fn wrap(inner: M) -> Self {
        CountingMedium {
            inner,
            read_calls: std::collections::HashMap::new(),
            read_bytes: 0,
            classify_calls: std::collections::HashMap::new(),
            classify_volume: 0,
        }
    }
}

impl<M: CanonicalMedium> CanonicalMedium for CountingMedium<M> {
    fn head(&mut self) -> Result<Option<Hash>, MediumError> {
        self.inner.head()
    }
    fn append_admitted(
        &mut self,
        admitted: crate::medium::AdmittedAppend,
        expected_parent: Option<Hash>,
    ) -> Result<AppendOutcome, MediumError> {
        self.inner.append_admitted(admitted, expected_parent)
    }
    fn read_record(&mut self, id: &Hash) -> Result<RevisionRecord, MediumError> {
        self.inner.read_record(id)
    }
    fn read_object(&mut self, hash: &Hash) -> Result<Vec<u8>, MediumError> {
        let bytes = self.inner.read_object(hash)?;
        *self.read_calls.entry(*hash).or_insert(0) += 1;
        self.read_bytes += bytes.len() as u64;
        Ok(bytes)
    }
    fn classify_object(&mut self, hash: &Hash) -> Result<ObjectClass, MediumError> {
        let class = self.inner.classify_object(hash)?;
        *self.classify_calls.entry(*hash).or_insert(0) += 1;
        self.classify_volume += class.length;
        Ok(class)
    }
    fn validate(&mut self) -> Result<crate::medium::ChainSummary, MediumError> {
        self.inner.validate()
    }
    fn reconcile_unknown(&mut self, candidate: &Hash) -> Result<Reconciliation, MediumError> {
        self.inner.reconcile_unknown(candidate)
    }
    fn durability_tier(&self) -> SyncTier {
        self.inner.durability_tier()
    }
    fn reclaim(
        &mut self,
        directive: &crate::reclaim::ReclaimDirective,
    ) -> Result<crate::reclaim::ReclaimOutcome, MediumError> {
        self.inner.reclaim(directive)
    }
    fn reclaim_pending(
        &mut self,
        directive: &crate::reclaim::ReclaimDirective,
    ) -> Result<bool, MediumError> {
        self.inner.reclaim_pending(directive)
    }
    fn begin_reclamation(
        &mut self,
        audit: &Hash,
        mk: &Hash,
        tick: u64,
    ) -> Result<crate::reclaim::BeginPublicationOutcome, MediumError> {
        // (OC-C3 CP-1) The counting wrapper's plain delegation
        // (no read-accounting on the begin path).
        self.inner.begin_reclamation(audit, mk, tick)
    }

    fn verify_begin_authority(
        &mut self,
        audit: &Hash,
        mk: &Hash,
    ) -> Result<crate::reclaim::BeginAuthority, MediumError> {
        // (OC-C3 CP-1) The counting wrapper's plain delegation.
        self.inner.verify_begin_authority(audit, mk)
    }

    fn begin_reclamation_v2(
        &mut self,
        mk: &Hash,
        tick: u64,
    ) -> Result<crate::reclaim::BeginPublicationOutcome, MediumError> {
        // (V2X-CP2) The counting wrapper's plain delegation (no
        // read-accounting on the begin path).
        self.inner.begin_reclamation_v2(mk, tick)
    }

    fn verify_begin_authority_v2(
        &mut self,
        mk: &Hash,
    ) -> Result<crate::reclaim::BeginAuthority, MediumError> {
        // (V2X-CP2) The counting wrapper's plain delegation.
        self.inner.verify_begin_authority_v2(mk)
    }

    fn observe_range_terminal_under_coordination(
        &mut self,
        expected: &crate::range_completion::RangeCompletionContext,
        limits: &crate::range_installation::RangeInstallationLimits,
    ) -> Result<crate::range_installation::CoordinatedObservation, MediumError> {
        // (V2X-CP3-B-P2A-C5b) The counting wrapper's plain
        // delegation (read-only; no read-accounting on the
        // observation path).
        self.inner
            .observe_range_terminal_under_coordination(expected, limits)
    }
}

/// One publication revision's content object: a well-formed
/// domain-tagged NON-batch payload (the session-snapshot shape —
/// a domain string distinct from every batch or
/// checkpoint-metadata domain, followed by filler).
fn publication_object(index: u64, size: usize) -> StoredObject {
    let mut enc = Encoder::new();
    enc.write_str(&format!("s6c4-publication-clone-{index}"));
    enc.write_bytes(&vec![index as u8; size]);
    StoredObject::new(enc.into_bytes()).unwrap()
}

fn append_publication<M: CanonicalMedium>(
    medium: &mut M,
    parent: Option<Hash>,
    index: u64,
    epoch: u64,
    size: usize,
) -> Hash {
    let object = publication_object(index, size);
    let parent = parent.expect("the chain is founded before the cluster");
    let record =
        RevisionRecord::regular(parent, epoch, 100 + index).with_content_refs(vec![object.hash()]);
    match medium.append(&record, &[object], Some(parent)).unwrap() {
        AppendOutcome::Accepted { id, .. } => id,
        other => panic!("the publication must accept: {other:?}"),
    }
}

/// A publication cluster over a founded medium: `count` snapshot
/// revisions appended to the chain (the deferred-walk shape the
/// hardware finding reproduced), each with a well-formed
/// domain-tagged non-batch content object of `size` bytes.
fn append_publications<M: CanonicalMedium>(medium: &mut M, count: u64, size: usize) {
    let mut parent = medium.head().unwrap();
    for index in 1..=count {
        // The parent's epoch: the founding is epoch 0, each
        // publication's own epoch is parent + 1.
        parent = Some(append_publication(medium, parent, index, index - 1, size));
    }
}

/// The staged capture + boundary fixture over ANY medium (the
/// `capture_index` helper's medium-generic form).
fn capture_index_on<M: CanonicalMedium>(
    pipeline: &mut CommitPipeline<M>,
    index: u64,
) -> TransactionId {
    pipeline.stage(staged_envelope(index)).unwrap();
    let boundary = boundary(index);
    let receipt = pipeline
        .capture(
            boundary.position,
            boundary.classification,
            boundary.dependencies,
            boundary.frontier,
            boundary.plan,
        )
        .unwrap();
    assert!(!receipt.reconciled);
    receipt.journal.id
}

/// The stored file path of a content object in the local medium
/// (the `objects/<hex>` layout).
fn object_file(dir: &TestDir, object: &StoredObject) -> std::path::PathBuf {
    dir.store().join("objects").join(object.hash().hex())
}

/// The S6-C4 corrective's read-amplification gate: after a
/// publication cluster, the confirmation's chain walk verifies
/// every referenced object (the classification counts) but
/// transfers only the CONSUMED content (the batch) — the
/// caller-visible read volume excludes the snapshot bodies, and
/// no object is classified more than once within the walk.
#[test]
fn verified_classification_verifies_each_object_once_per_walk() {
    let dir = TestDir::new("s6c4-amplification");
    let mut medium = CountingMedium::wrap(clean_medium(&dir));
    // The publication cluster: three large snapshot revisions on
    // the chain (the deferred-walk shape the hardware finding
    // reproduced).
    append_publications(&mut medium, 3, 24 * 1024);
    // The pending consequence + the confirmation.
    let journal = T1Journal::open(dir.path().join("journal.t1")).unwrap();
    let mut pipeline = CommitPipeline::open(medium, journal).unwrap();
    capture_index_on(&mut pipeline, 1);
    let outcome = pipeline.commit_canonical().unwrap();
    let CommitOutcome::Confirmed(receipt) = outcome else {
        panic!("the commit must confirm: {outcome:?}")
    };
    assert_eq!(receipt.keys.len(), 1);
    // Every referenced object was verified EXACTLY once per
    // examination walk (the cold open walk and the commit walk
    // each classify each object they examine at most once).
    assert!(
        pipeline
            .verifier
            .medium
            .classify_calls
            .values()
            .all(|count| *count == 1),
        "no object classified more than once per walk: {:?}",
        pipeline.verifier.medium.classify_calls
    );
    // The classification covered the three snapshots (the
    // internal verified reads) — the implied internal volume is
    // honest, NOT zero.
    assert!(pipeline.verifier.medium.classify_volume >= 3 * 24 * 1024);
    // The caller-visible transfer excludes the snapshot bodies:
    // only the consequence batch (small) was read back in full.
    assert!(
        pipeline.verifier.medium.read_bytes < 8 * 1024,
        "the snapshot bodies must not transfer to the caller: {} bytes",
        pipeline.verifier.medium.read_bytes
    );
    assert_eq!(pipeline.verifier.medium.read_calls.len(), 1);
}

/// The deferred-walk shape done properly (the hardware finding's
/// exact structure): the pipeline opens over the founded chain,
/// THEN a concurrent writer appends publication revisions, and
/// the next confirmation's incremental walk examines them.
fn open_then_publish(
    dir: &TestDir,
    publications: u64,
    size: usize,
) -> CommitPipeline<LocalFileMedium> {
    let journal = T1Journal::open(dir.path().join("journal.t1")).unwrap();
    let pipeline = CommitPipeline::open(clean_medium(dir), journal).unwrap();
    let mut writer = clean_medium(dir);
    append_publications(&mut writer, publications, size);
    pipeline
}

/// The strict integrity guarantee: a corrupted snapshot object —
/// corrupted BEYOND any domain prefix, mid-body — is detected AT
/// the walk that examines it (the classification's full-object
/// hash check, never a prefix-only read).
#[test]
fn corrupted_snapshot_detected_at_the_first_examination() {
    let dir = TestDir::new("s6c4-corrupt-first");
    let mut pipeline = open_then_publish(&dir, 2, 16 * 1024);
    // Corrupt the newest snapshot's stored bytes on disk,
    // mid-body (the domain prefix stays intact).
    let target = publication_object(2, 16 * 1024);
    let path = object_file(&dir, &target);
    let mut bytes = fs::read(&path).unwrap();
    let mid = bytes.len() / 2;
    bytes[mid] = bytes[mid].wrapping_add(1);
    fs::write(&path, bytes).unwrap();
    capture_index_on(&mut pipeline, 1);
    let error = pipeline.commit_canonical().unwrap_err();
    assert!(
        error.to_string().contains("hash") || error.to_string().contains("Hash"),
        "the corrupted object is detected at the walk: {error}"
    );
}

/// The corruption-between-walks guarantee: an object referenced
/// by a revision that a LATER walk examines for the first time,
/// corrupted after the earlier walk, is detected by that later
/// walk (the memo is walk-local — every walk re-verifies what it
/// examines; no session-wide cache exists).
#[test]
fn corruption_between_walks_detected_by_the_second_walk() {
    let dir = TestDir::new("s6c4-corrupt-second");
    let mut pipeline = open_then_publish(&dir, 1, 16 * 1024);
    capture_index_on(&mut pipeline, 1);
    let outcome = pipeline.commit_canonical().unwrap();
    assert!(matches!(outcome, CommitOutcome::Confirmed { .. }));
    // A second publication appended after the first walk — its
    // object corrupted before the second walk examines it. (The
    // parent is the first confirmation: epoch 2 of the chain.)
    let mut writer = clean_medium(&dir);
    let head = writer.head().unwrap();
    append_publication(&mut writer, head, 2, 2, 16 * 1024);
    let target = publication_object(2, 16 * 1024);
    let path = object_file(&dir, &target);
    let mut bytes = fs::read(&path).unwrap();
    let mid = bytes.len() / 2;
    bytes[mid] = bytes[mid].wrapping_add(1);
    fs::write(&path, bytes).unwrap();
    capture_index_on(&mut pipeline, 2);
    let error = pipeline.commit_canonical().unwrap_err();
    assert!(
        error.to_string().contains("hash") || error.to_string().contains("Hash"),
        "the second walk detects the intervening corruption: {error}"
    );
}

/// A missing referenced object fails the walk closed (the
/// classification's existence check — the existing
/// `MissingObject`, through the new path).
#[test]
fn missing_referenced_object_fails_the_walk() {
    let dir = TestDir::new("s6c4-missing");
    let mut pipeline = open_then_publish(&dir, 2, 16 * 1024);
    let target = publication_object(1, 16 * 1024);
    fs::remove_file(object_file(&dir, &target)).unwrap();
    capture_index_on(&mut pipeline, 1);
    let error = pipeline.commit_canonical().unwrap_err();
    assert!(
        error.to_string().contains("missing") || error.to_string().contains("Missing"),
        "the missing object fails the walk: {error}"
    );
}

// ------------------------------------------------ the 1-A split composition
//
// The five focused proofs that the authority/verifier composition
// produces the same decisions and outputs as the accepted
// single-struct pipeline — each drives the HALVES explicitly
// (the future actor's exact protocol: derive the immutable
// request on the authority, process it in the verifier, promote
// from the verifier's post-operation truth), then checks the
// facade over the same state agrees.

/// A captured transaction subsequently canceled before any
/// canonical submission is never collected, never submitted, and
/// stays T1-pending — through the explicit composition and the
/// facade alike.
#[test]
fn split_composition_captured_then_canceled_never_submitted() {
    let dir = TestDir::new("split-canceled");
    let journal = T1Journal::open(dir.path().join("journal.t1")).unwrap();
    let mut authority = CommitAuthority::open(journal);
    let verifier = CommitVerifier::open(clean_medium(&dir)).unwrap();
    authority.promote_from(&verifier);
    authority.stage(staged_envelope(1)).unwrap();
    let boundary = boundary(1);
    let receipt = authority
        .capture(
            boundary.position,
            boundary.classification,
            boundary.dependencies,
            boundary.frontier,
            boundary.plan,
        )
        .unwrap();
    authority
        .cancel_transaction(
            receipt.journal.id,
            CancellationReason::ApplicationPolicy,
            b"policy",
        )
        .unwrap();
    // The authority's actionable derivation excludes the canceled
    // transaction: nothing to submit.
    let keys = authority.collect_actionable(&verifier).unwrap();
    assert!(keys.is_empty(), "the canceled capture is not actionable");
    // The facade over the SAME halves agrees — and the canceled
    // key's phase never advances past T1.
    let mut pipeline = CommitPipeline {
        authority,
        verifier,
    };
    assert!(matches!(
        pipeline.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    ));
    assert_eq!(
        pipeline.status(ConsequenceId::new(1, 1, 1)).unwrap().phase,
        KeyPhase::JournaledT1,
        "the canceled transaction's key stays T1-pending, never submitted"
    );
}

/// Multiple actionable transactions compose into one batch
/// through the split; two journal transactions claiming ONE
/// identity fail the collection closed — the halves and the
/// facade produce the same decisions.
#[test]
fn split_composition_overlapping_and_conflicting_transactions() {
    let dir = TestDir::new("split-overlap");
    let mut pipeline = fresh_pipeline(&dir);
    // Two actionable transactions (adjacent coverages, distinct
    // identities): the explicit derivation collects BOTH and
    // freezes BOTH producing transactions' ticks into the
    // request.
    capture_index(&mut pipeline, 1);
    capture_index(&mut pipeline, 2);
    let keys = pipeline
        .authority
        .collect_actionable(&pipeline.verifier)
        .unwrap();
    assert_eq!(keys.len(), 2);
    let ticks = pipeline.authority.transaction_ticks(&keys);
    assert_eq!(
        ticks.len(),
        2,
        "each producing transaction's tick is frozen"
    );
    let CommitOutcome::Confirmed(receipt) = pipeline.commit_canonical().unwrap() else {
        panic!("expected confirmation");
    };
    assert_eq!(
        receipt.keys,
        vec![ConsequenceId::new(1, 1, 1), ConsequenceId::new(1, 2, 1)]
    );
    assert!(pipeline.is_confirmed(ConsequenceId::new(1, 1, 1)));
    assert!(pipeline.is_confirmed(ConsequenceId::new(1, 2, 1)));

    // Conflicting identities: a second journal transaction
    // claiming an already-captured (unconfirmed) identity — built
    // directly through the journal (the pipeline is dropped
    // first: the journal's flock is held for the instance
    // lifetime). Both the authority's derivation and the facade
    // fail closed.
    capture_index(&mut pipeline, 3);
    drop(pipeline);
    let mut raw = T1Journal::open(dir.path().join("journal.t1")).unwrap();
    let boundary = boundary(9);
    let mut input = TransactionInput {
        envelopes: vec![staged_envelope(3)],
        position: boundary.position,
        classification: boundary.classification,
        dependencies: boundary.dependencies,
        frontier: boundary.frontier,
        plan: b"plan-other".to_vec(),
    };
    raw.append_transaction(&mut input).unwrap();
    drop(raw);
    let mut pipeline = fresh_pipeline(&dir);
    assert!(matches!(
        pipeline.authority.collect_actionable(&pipeline.verifier),
        Err(PipelineError::ConflictingReuse { .. })
    ));
    assert!(matches!(
        pipeline.commit_canonical(),
        Err(PipelineError::ConflictingReuse { .. })
    ));
}

/// A retained unknown attempt survives the failed verification
/// (the lost acknowledgment) in the VERIFIER half — visible
/// through the halves, refusing new submissions — and the retry
/// re-derives the record from the FROZEN request ticks (the
/// verifier is journal-blind; the retained snapshot must carry
/// everything).
#[test]
fn split_composition_unknown_attempt_survives_and_retries_from_frozen_ticks() {
    let dir = TestDir::new("split-unknown-retry");
    // Founded through a clean instance; the pipeline's medium
    // fails BEFORE the rename — Unknown, nothing installed.
    ensure_founded(&dir);
    let journal = T1Journal::open(dir.path().join("journal.t1")).unwrap();
    let medium = LocalFileMedium::open_with(
        dir.store(),
        Some(FaultControl::new().arm(FaultPoint::HeadTmpWritten, FaultAction::InjectError)),
    )
    .unwrap();
    let mut pipeline = CommitPipeline::open(medium, journal).unwrap();
    capture_index(&mut pipeline, 1);
    let revision = match pipeline.commit_canonical().unwrap() {
        CommitOutcome::Unknown { revision, .. } => revision,
        other => panic!("expected Unknown, observed {other:?}"),
    };
    // The attempt is RETAINED in the verifier half — never
    // dropped by the failed verification.
    assert_eq!(pipeline.verifier.pending_revision(), Some(revision));
    // A new submission is refused while the attempt is
    // unresolved (identity exactness) — through the facade AND
    // the verifier's own submit.
    assert!(matches!(
        pipeline.commit_canonical(),
        Err(PipelineError::AttemptUnresolved { revision: pending }) if pending == revision
    ));
    assert!(matches!(
        pipeline.verifier.submit(CommitRequest {
            keys: BTreeMap::new(),
            ticks: BTreeMap::new(),
        }),
        Err(PipelineError::AttemptUnresolved { revision: pending }) if pending == revision
    ));
    // The verified absence, then the retry FROM THE RETAINED
    // ATTEMPT: on the still-faulted medium the retry stays
    // ambiguous — and the re-derived record is IDENTITY-STABLE
    // (the same parent, epoch, and FROZEN request ticks re-derive
    // the identical record bytes — the verifier is journal-blind;
    // the retained snapshot carries everything).
    assert_eq!(
        pipeline.reconcile_pending().unwrap(),
        ReconcileOutcome::NotInstalled
    );
    match pipeline.retry_pending().unwrap() {
        CommitOutcome::Unknown {
            revision: retried, ..
        } => {
            assert_eq!(
                retried, revision,
                "the retry re-derives the identical record from the frozen ticks"
            );
        }
        other => {
            panic!("expected the retry to stay ambiguous on the faulted medium: {other:?}")
        }
    }
    // The attempt SURVIVED the second failed verification too —
    // never dropped, never confirmed.
    assert_eq!(pipeline.verifier.pending_revision(), Some(revision));
    assert_eq!(
        pipeline.reconcile_pending().unwrap(),
        ReconcileOutcome::NotInstalled
    );
    // Recovery through a clean instance (the crash-recovery
    // shape): the same content identity installs exactly once —
    // the same journal evidence, one revision.
    drop(pipeline);
    let mut recovered = fresh_pipeline(&dir);
    let CommitOutcome::Confirmed(confirmation) = recovered.commit_canonical().unwrap() else {
        panic!("expected confirmation");
    };
    assert_eq!(confirmation.keys, vec![ConsequenceId::new(1, 1, 1)]);
    assert_eq!(
        recovered.status(ConsequenceId::new(1, 1, 1)).unwrap().phase,
        KeyPhase::InConfirmedChain
    );
    let mut check = LocalFileMedium::open(dir.store()).unwrap();
    assert_eq!(check.validate().unwrap().records, 2, "one revision only");
}

/// No confirmation exists before the full individual-key
/// verification: a lying attempt (a coverage the confirmed batch
/// never carried) fails the per-key validation through the
/// verifier half, and the authority's tracked phase never
/// advances — never a false T3.
#[test]
fn split_composition_no_receipt_before_individual_key_verification() {
    let dir = TestDir::new("split-no-false-receipt");
    let mut pipeline = fresh_pipeline(&dir);
    let transaction = capture_index(&mut pipeline, 1);
    let CommitOutcome::Confirmed(confirmation) = pipeline.commit_canonical().unwrap() else {
        panic!("expected confirmation");
    };
    // A second captured key stays pending while the lying attempt
    // is rejected — the honest key is never conflated.
    let pending = capture_index(&mut pipeline, 2);
    let _ = pending;
    // The lying attempt: the identity the confirmed batch DID
    // carry, but with a coverage it never did.
    let real = ConsequenceBatch {
        entries: vec![BatchEntry {
            id: ConsequenceId::new(1, 1, 1),
            transaction,
            coverage: vec![ClassifiedSpan {
                span: OccurrenceSpan::new(0, 2).unwrap(),
                class: DurabilityClass::DurableEligible,
            }],
            effect: staged_envelope(1).effect_commitment().unwrap(),
        }],
    };
    let object = StoredObject::new(real.canonical_bytes().unwrap()).unwrap();
    let mut keys = BTreeMap::new();
    keys.insert(
        ConsequenceId::new(1, 1, 1),
        (
            vec![ClassifiedSpan {
                span: OccurrenceSpan::new(99, 100).unwrap(),
                class: DurabilityClass::DurableEligible,
            }],
            transaction,
            staged_envelope(1).effect_commitment().unwrap(),
        ),
    );
    let attempt = PendingAttempt {
        record: RevisionRecord::regular(confirmation.revision, confirmation.epoch, 101),
        batch_hash: object.hash(),
        keys,
        ticks: BTreeMap::new(),
    };
    // The individual validation fails closed through the verifier
    // half — no Confirmed receipt, no promotion on the authority
    // side.
    assert!(matches!(
        pipeline.verifier.confirm(&attempt),
        Err(PipelineError::ConfirmationInvalid {
            detail: "payload-mismatch-in-confirmed-batch"
        })
    ));
    assert_eq!(
        pipeline.status(ConsequenceId::new(1, 2, 1)).unwrap().phase,
        KeyPhase::JournaledT1,
        "the honestly captured key is never promoted by a rejected attempt"
    );
    assert!(!pipeline.is_confirmed(ConsequenceId::new(1, 2, 1)));
}

/// The explicit composition protocol end-to-end: the authority
/// derives the immutable request, the verifier processes it to a
/// verified Confirmed, and the authority's promote_from advances
/// every tracked key to InConfirmedChain at exactly the
/// confirming revision — the facade's semantics, driven by hand.
#[test]
fn split_composition_promotes_confirmed_keys_after_verification() {
    let dir = TestDir::new("split-promotion");
    let journal = T1Journal::open(dir.path().join("journal.t1")).unwrap();
    let mut authority = CommitAuthority::open(journal);
    let mut verifier = CommitVerifier::open(clean_medium(&dir)).unwrap();
    authority.promote_from(&verifier);
    // Two captured keys, one reported applied to live state (the
    // pending-vs-confirmed distinction survives the split).
    authority.stage(staged_envelope(1)).unwrap();
    let first = boundary(1);
    authority
        .capture(
            first.position,
            first.classification,
            first.dependencies,
            first.frontier,
            first.plan,
        )
        .unwrap();
    authority.stage(staged_envelope(2)).unwrap();
    let second = boundary(2);
    authority
        .capture(
            second.position,
            second.classification,
            second.dependencies,
            second.frontier,
            second.plan,
        )
        .unwrap();
    authority
        .mark_applied(&[ConsequenceId::new(1, 1, 1)])
        .unwrap();
    assert_eq!(
        authority.status(ConsequenceId::new(1, 1, 1)).unwrap().phase,
        KeyPhase::AppliedToLivePending
    );
    // The composition: derive → submit → promote.
    let keys = authority.collect_actionable(&verifier).unwrap();
    assert_eq!(keys.len(), 2);
    let ticks = authority.transaction_ticks(&keys);
    let CommitOutcome::Confirmed(receipt) = verifier.submit(CommitRequest { keys, ticks }).unwrap()
    else {
        panic!("expected confirmation");
    };
    assert_eq!(
        receipt.keys,
        vec![ConsequenceId::new(1, 1, 1), ConsequenceId::new(1, 2, 1)]
    );
    assert_eq!(
        verifier.completed_walks(),
        2,
        "the open walk plus the confirmation walk"
    );
    authority.promote_from(&verifier);
    // Both keys promoted at exactly the confirming revision.
    for id in [ConsequenceId::new(1, 1, 1), ConsequenceId::new(1, 2, 1)] {
        let status = authority.status(id).unwrap();
        assert_eq!(status.phase, KeyPhase::InConfirmedChain);
        assert_eq!(status.revision, Some(receipt.revision));
        assert!(verifier.is_confirmed(id));
    }
    // A SECOND promotion pass is idempotent (the facade runs it
    // after every operation).
    authority.promote_from(&verifier);
    assert_eq!(
        authority.status(ConsequenceId::new(1, 1, 1)).unwrap().phase,
        KeyPhase::InConfirmedChain
    );
}

// (F-14) The construction-boundary regression at the commit
// pipeline's canonical append: the non-enforcing provider model
// (a crafted well-formed head record at epoch u64::MAX — see
// crate::medium::epoch_audit_media) sets the pipeline's
// walk-derived verified epoch to the saturation, and the commit
// refuses TYPED at the construction boundary — never the
// constructor's debug panic or the release wrap — with nothing
// published to the real store beneath.
#[test]
fn the_commit_refuses_a_saturated_verified_epoch_typed() {
    let dir = TestDir::new("f14-pipeline");
    ensure_founded(&dir);
    let medium = LocalFileMedium::open(dir.store()).unwrap();
    let wrapped = crate::medium::epoch_audit_media::MaxEpochHeadMedium::over(medium);
    let journal = T1Journal::open(dir.path().join("journal-f14.t1")).unwrap();
    let mut pipeline = CommitPipeline::open(wrapped, journal).unwrap();
    capture_index_on(&mut pipeline, 1);
    let error = pipeline.commit_canonical().unwrap_err();
    assert!(
        matches!(
            error,
            PipelineError::Medium(MediumError::Chain {
                rule: "epoch-regression"
            })
        ),
        "the saturated verified epoch refuses the commit typed: {error:?}"
    );
    // Nothing was published: the real store beneath the wrapper
    // still holds only the founding.
    let mut check = LocalFileMedium::open(dir.store()).unwrap();
    assert_eq!(check.validate().unwrap().records, 1, "the founding only");
}

// ------------------------------------------ P3-L6: the retention lane

/// (P3-L6) The multi-envelope capture fixture: one staged
/// transaction carrying `count` envelopes — distinct identities
/// (the npc field varies), per-identity occurrence coverage, all
/// under the one capture boundary. The shed fixture's settlement
/// granularity: one transaction's confirmation settles `count`
/// identities at once (a transaction may carry up to
/// `MAX_JOURNAL_ENVELOPES` envelopes).
fn staged_envelopes(index: u64, count: u64) -> Vec<ConsequenceEnvelope> {
    (1..=count)
        .map(|npc| {
            ConsequenceEnvelope::capture(
                ConsequenceId::new(1, index, npc as u32),
                vec![ClassifiedSpan {
                    span: OccurrenceSpan::new(2 * (npc - 1), 2 * npc).unwrap(),
                    class: DurabilityClass::DurableEligible,
                }],
                SignalLane::Captured,
                CounterValues::default(),
                SourceBaseline {
                    counters: CounterValues::default(),
                    award: AwardCheckpoint {
                        durable: Coverage::new(),
                        provisional: Coverage::new(),
                    },
                },
                SourcePosition {
                    head: None,
                    tick: 100 + index,
                },
            )
            .unwrap()
        })
        .collect()
}

/// The staged fixture's expected per-identity coverage (the
/// span-exact form the re-derivation must reproduce).
fn expected_span(npc: u64) -> Vec<ClassifiedSpan> {
    vec![ClassifiedSpan {
        span: OccurrenceSpan::new(2 * (npc - 1), 2 * npc).unwrap(),
        class: DurabilityClass::DurableEligible,
    }]
}

/// The multi-envelope capture: stages `count` envelopes under one
/// boundary and journals them as one transaction.
fn capture_many(
    pipeline: &mut CommitPipeline<LocalFileMedium>,
    index: u64,
    count: u64,
) -> TransactionId {
    for envelope in staged_envelopes(index, count) {
        pipeline.stage(envelope).unwrap();
    }
    let boundary = boundary(index);
    let receipt = pipeline
        .capture(
            boundary.position,
            boundary.classification,
            boundary.dependencies,
            boundary.frontier,
            boundary.plan,
        )
        .unwrap();
    receipt.journal.id
}

/// (P3-L6, test 1) THE WATERMARK'S OBSERVATIONAL SCALING: as the
/// settled history grows, the per-commit actionable-scan cost
/// stays FLAT — proportional to the unsettled window (the new
/// transaction's own envelope plus the one settlement proof for
/// the transaction the previous commit confirmed), never the
/// total history behind the mark. The pre-watermark scan examined
/// EVERY journal envelope on EVERY commit (iteration i paid i —
/// the quadratic total the watermark removes). The foreign
/// settlement is asserted at the same scale: another writer's
/// byte-identical capture confirms this pipeline's next
/// transaction, and the scan after it settles the LOCAL
/// transaction from the foreign evidence — the existing
/// foreign-receipt semantics, now also the watermark's advance.
#[test]
fn settled_watermark_keeps_the_per_commit_scan_flat_as_history_grows() {
    let dir = TestDir::new("l6-watermark-flat");
    let mut pipeline = fresh_pipeline(&dir);
    const HISTORY: u64 = 120;
    let mut max_scan_delta = 0u64;
    for index in 1..=HISTORY {
        capture_index(&mut pipeline, index);
        let before = pipeline.retention_stats().actionable_scan_envelopes;
        let CommitOutcome::Confirmed(receipt) = pipeline.commit_canonical().unwrap() else {
            panic!("iteration {index} must confirm");
        };
        assert_eq!(receipt.keys, vec![ConsequenceId::new(1, index, 1)]);
        let delta = pipeline.retention_stats().actionable_scan_envelopes - before;
        max_scan_delta = max_scan_delta.max(delta);
    }
    assert!(
        max_scan_delta <= 2,
        "the per-commit scan cost must stay flat against the settled \
         history's growth: {max_scan_delta}"
    );
    // The trailing confirmation settles at the next scan (the
    // settlement proof runs in the collect that FOLLOWS the
    // confirming commit): one more commit — nothing pending —
    // advances the mark over the full history.
    assert_eq!(
        pipeline.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );
    let stats = pipeline.retention_stats();
    // LINEAR cumulative work, not quadratic: the whole history's
    // scan work is a small multiple of the transaction count
    // (the pre-watermark total was HISTORY*(HISTORY+1)/2 = 7,260).
    assert!(
        stats.actionable_scan_envelopes <= 4 * HISTORY,
        "the cumulative scan work must be linear in the history: {}",
        stats.actionable_scan_envelopes
    );
    assert_eq!(stats.journal_transactions, HISTORY);
    assert_eq!(stats.settled_watermark, HISTORY);
    assert_eq!(stats.settled_transactions(), HISTORY);
    assert_eq!(stats.unsettled_transactions, 0);
    assert_eq!(stats.tracked_keys, HISTORY, "the dedup membership");
    assert!(!stats.exceeds_rotation_cadence);

    // THE FOREIGN SETTLEMENT: writer B (its own journal over the
    // same store) captures the SAME deterministic identity
    // byte-identically (the same content-derived TransactionId)
    // and confirms it; this pipeline's commit then confirms
    // through the foreign receipt — no new revision of its own —
    // and the scan after it settles the local transaction.
    capture_index(&mut pipeline, HISTORY + 1);
    let journal_b = T1Journal::open(dir.path().join("journal-b.t1")).unwrap();
    let mut writer_b = CommitPipeline::open(clean_medium(&dir), journal_b).unwrap();
    pipeline_stage_b(&mut writer_b, HISTORY + 1);
    let CommitOutcome::Confirmed(foreign) = writer_b.commit_canonical().unwrap() else {
        panic!("writer B must confirm");
    };
    assert_eq!(foreign.keys, vec![ConsequenceId::new(1, HISTORY + 1, 1)]);
    drop(writer_b);
    let before_records = {
        let mut check = LocalFileMedium::open(dir.store()).unwrap();
        check.validate().unwrap().records
    };
    let CommitOutcome::Confirmed(receipt) = pipeline.commit_canonical().unwrap() else {
        panic!("the foreign confirmation must satisfy the local attempt");
    };
    assert_eq!(receipt.revision, foreign.revision);
    assert_eq!(receipt.keys, vec![ConsequenceId::new(1, HISTORY + 1, 1)]);
    let mut check = LocalFileMedium::open(dir.store()).unwrap();
    assert_eq!(
        check.validate().unwrap().records,
        before_records,
        "the foreign confirmation installs no new revision"
    );
    assert_eq!(
        pipeline.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );
    let stats = pipeline.retention_stats();
    assert_eq!(
        stats.settled_watermark,
        HISTORY + 1,
        "the foreign confirmation settles the local transaction"
    );
    assert_eq!(stats.unsettled_transactions, 0);
}

/// (P3-L6, test 2) THE FAIL-CLOSED HOLD: an unconfirmed
/// transaction holds the watermark — the mark cannot advance past
/// it, its key is re-collected on EVERY commit attempt (never
/// silently dropped), and the per-commit scan pays only the
/// unsettled window (the settled history behind the mark is never
/// revisited — the pre-watermark scan re-examined all 41
/// envelopes on every attempt). The hold is never a deadlock:
/// through a clean medium the held transaction confirms and the
/// mark advances.
#[test]
fn unconfirmed_transaction_holds_the_watermark_fail_closed() {
    let dir = TestDir::new("l6-watermark-held");
    // The settled history on a clean medium first; the fault is
    // armed on the held pipeline's own instance (the
    // medium-failure pattern: the fault hits the append, never
    // the journal-side collect).
    let mut pipeline = fresh_pipeline(&dir);
    const HISTORY: u64 = 40;
    for index in 1..=HISTORY {
        capture_index(&mut pipeline, index);
        let CommitOutcome::Confirmed(_) = pipeline.commit_canonical().unwrap() else {
            panic!("iteration {index} must confirm");
        };
    }
    drop(pipeline);
    let journal = T1Journal::open(dir.path().join("journal.t1")).unwrap();
    let medium = LocalFileMedium::open_with(
        dir.store(),
        Some(FaultControl::new().arm(FaultPoint::BeforeLock, FaultAction::InjectError)),
    )
    .unwrap();
    let mut held = CommitPipeline::open(medium, journal).unwrap();
    // The unconfirmed hole: captured after the settled history,
    // never confirmed (every canonical append faults — a
    // definite pre-commit failure that retains no pending
    // attempt, so every attempt re-collects).
    capture_index(&mut held, HISTORY + 1);
    let mut max_delta = 0u64;
    for attempt in 1..=8u64 {
        let before = held.retention_stats().actionable_scan_envelopes;
        assert!(
            matches!(held.commit_canonical(), Err(PipelineError::Medium(_))),
            "attempt {attempt} must fail on the faulted medium"
        );
        let delta = held.retention_stats().actionable_scan_envelopes - before;
        if attempt == 1 {
            // The session's first scan re-derives the watermark
            // (O(journal) once — the honest open tradition): the
            // 40 settlement proofs plus the held transaction's
            // envelope.
            assert_eq!(delta, HISTORY + 1);
        } else {
            max_delta = max_delta.max(delta);
        }
    }
    assert_eq!(
        max_delta, 1,
        "the held window's per-commit cost is the unconfirmed \
         transaction's envelope alone — never the settled history"
    );
    let stats = held.retention_stats();
    assert_eq!(stats.journal_transactions, HISTORY + 1);
    assert_eq!(
        stats.settled_watermark, HISTORY,
        "the mark is HELD at the unconfirmed transaction"
    );
    assert_eq!(stats.settled_transactions(), HISTORY);
    assert_eq!(stats.unsettled_transactions, 1);
    assert_eq!(
        stats.actionable_scan_transactions,
        HISTORY + 1 + 7,
        "the first scan's 41 transaction visits plus one per held attempt"
    );
    // The held key keeps being collected — never silently
    // dropped, never promoted.
    assert_eq!(
        held.status(ConsequenceId::new(1, HISTORY + 1, 1))
            .unwrap()
            .phase,
        KeyPhase::JournaledT1
    );
    // The hold is not a deadlock: through a clean medium the held
    // transaction confirms and the mark advances past it.
    drop(held);
    let mut recovered = fresh_pipeline(&dir);
    let CommitOutcome::Confirmed(receipt) = recovered.commit_canonical().unwrap() else {
        panic!("the held transaction confirms through the clean medium");
    };
    assert_eq!(receipt.keys, vec![ConsequenceId::new(1, HISTORY + 1, 1)]);
    assert_eq!(
        recovered.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );
    let stats = recovered.retention_stats();
    assert_eq!(stats.settled_watermark, HISTORY + 1);
    assert_eq!(stats.unsettled_transactions, 0);
}

/// (P3-L6, test 3) THE COVERAGE SHED: past the documented
/// retention bound, settled producers' entries shed their
/// coverage detail — the dedup membership NEVER drops
/// (`is_confirmed`, the producing transaction, the
/// conflicting-reuse refusal all survive), in-session provenance
/// queries REFUSE the shed detail, and a fresh open RE-DERIVES
/// every entry's byte-exact coverage from the chain (the recovery
/// composition's path). 1,400 settled identities against the
/// 1,024 bound: 376 shed, the grace window retains the rest.
#[test]
fn settled_coverage_sheds_past_the_documented_bound_keeping_membership() {
    let dir = TestDir::new("l6-coverage-shed");
    let mut pipeline = fresh_pipeline(&dir);
    const PER_TRANSACTION: u64 = 140;
    const TRANSACTIONS: u64 = 10;
    const TOTAL: u64 = PER_TRANSACTION * TRANSACTIONS;
    for index in 1..=TRANSACTIONS {
        capture_many(&mut pipeline, index, PER_TRANSACTION);
        let CommitOutcome::Confirmed(receipt) = pipeline.commit_canonical().unwrap() else {
            panic!("transaction {index} must confirm");
        };
        assert_eq!(receipt.keys.len() as u64, PER_TRANSACTION);
    }
    // The last transaction settles at the next scan.
    assert_eq!(
        pipeline.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );
    let stats = pipeline.retention_stats();
    assert_eq!(stats.confirmed_keys, TOTAL);
    assert_eq!(stats.settled_transactions(), TRANSACTIONS);
    assert_eq!(stats.settled_watermark, TRANSACTIONS);
    // THE BOUND: 1,400 eligible − 1,024 retained = 376 shed (the
    // oldest settlements first — the FIFO's front).
    assert_eq!(
        stats.shed_coverage_entries,
        TOTAL - SETTLED_COVERAGE_RETAINED as u64
    );
    assert_eq!(
        stats.retained_settled_coverage,
        SETTLED_COVERAGE_RETAINED as u64
    );
    // The shed identities: transaction 1's settlement batch (the
    // FIFO's front) — membership retained, detail refused.
    let shed_id = ConsequenceId::new(1, 1, 1);
    assert!(pipeline.is_confirmed(shed_id), "the membership never drops");
    assert_eq!(
        pipeline.confirmed_transaction(shed_id),
        pipeline
            .journal()
            .transactions()
            .first()
            .map(|transaction| transaction.id),
        "the producing transaction is kept"
    );
    assert_eq!(
        pipeline.confirmed_coverage(shed_id),
        None,
        "the shed detail refuses in-session (it re-derives at open)"
    );
    // A conflicting re-stage of a shed identity still fails
    // closed — the identity authority (keys) is never dropped.
    let mut conflicting = staged_envelopes(99, 1).pop().unwrap();
    conflicting.id = shed_id;
    assert!(matches!(
        pipeline.stage(conflicting),
        Err(PipelineError::ConflictingReuse { .. })
    ));
    // A retained identity (the newest settlement) answers with
    // the full coverage — the grace window.
    let retained_id = ConsequenceId::new(1, TRANSACTIONS, 1);
    assert!(pipeline.is_confirmed(retained_id));
    assert_eq!(
        pipeline.confirmed_coverage(retained_id).unwrap(),
        expected_span(1).as_slice()
    );
    // The export omits the shed detail, keeps the retained —
    // reported in the stats, never silent.
    let evidence = pipeline.confirmed_evidence().unwrap();
    assert_eq!(evidence.len(), SETTLED_COVERAGE_RETAINED);
    assert!(!evidence.contains_key(&shed_id));
    assert!(evidence.contains_key(&retained_id));
    // THE RE-DERIVATION: a fresh open re-collects every batch
    // entry with full coverage — byte-exact against the staged
    // fixture, for shed and retained identities alike (the
    // recovery composition's exact path).
    drop(pipeline);
    let mut fresh = fresh_pipeline(&dir);
    for (index, npc) in [
        (1u64, 1u64),
        (1, PER_TRANSACTION),
        (5, 64),
        (TRANSACTIONS, 1),
    ] {
        let id = ConsequenceId::new(1, index, npc as u32);
        assert!(fresh.is_confirmed(id));
        assert_eq!(
            fresh.confirmed_coverage(id).unwrap(),
            expected_span(npc).as_slice(),
            "the open walk re-derives the coverage exactly as before"
        );
    }
    assert_eq!(fresh.confirmed_evidence().unwrap().len() as u64, TOTAL);
    assert_eq!(fresh.retention_stats().shed_coverage_entries, 0);
}

/// (P3-L6, test 4) THE SHED REFUSAL (fail-closed): an identity
/// whose producing transaction is only PARTIALLY confirmed — one
/// envelope chain-confirmed by a foreign batch carrying the exact
/// provenance, the other still unconfirmed — is NEVER
/// shed-eligible: the entry keeps its full coverage, and the
/// exact-provenance comparisons that consult it (the stale-rebase
/// remaining-keys filter) keep succeeding. A shed keyed on
/// confirmation alone would empty the coverage and turn this
/// commit into a false ConfirmedProvenanceMismatch.
#[test]
fn partially_settled_producer_retains_coverage_for_exact_provenance() {
    let dir = TestDir::new("l6-shed-refusal");
    ensure_founded(&dir);
    let id_a = ConsequenceId::new(1, 1, 1);
    let id_b = ConsequenceId::new(1, 1, 2);
    // Writer A captures ONE transaction carrying both envelopes —
    // the partially-settlable producer.
    let journal_a = T1Journal::open(dir.path().join("journal-a.t1")).unwrap();
    let mut writer_a =
        CommitPipeline::open(LocalFileMedium::open(dir.store()).unwrap(), journal_a).unwrap();
    let transaction = capture_many(&mut writer_a, 1, 2);
    // THE PARTIAL FOREIGN BATCH: a valid canonical revision on
    // the founding carrying ONLY id_a, under the journal
    // envelope's exact provenance (the same producing
    // transaction, coverage, and effect commitment) — a foreign
    // writer's legitimate partial confirmation (a batch need not
    // carry every key of a transaction; the medium does not know
    // journals — the hand-crafted-valid-revision pattern the
    // canonical-conflict battery uses).
    let envelope_a = &staged_envelopes(1, 2)[0];
    let batch = ConsequenceBatch {
        entries: vec![BatchEntry {
            id: id_a,
            transaction,
            coverage: envelope_a.sub_spans.clone(),
            effect: envelope_a.effect_commitment().unwrap(),
        }],
    };
    let batch_object = StoredObject::new(batch.canonical_bytes().unwrap()).unwrap();
    let batch_hash = batch_object.hash();
    let mut medium = LocalFileMedium::open(dir.store()).unwrap();
    let founding_head = medium.head().unwrap().expect("founded");
    let record = RevisionRecord::regular(founding_head, 0, 100)
        .with_idempotency_key(batch_hash.as_bytes().to_vec())
        .with_content_refs(vec![batch_hash]);
    match medium
        .append(
            &record,
            std::slice::from_ref(&batch_object),
            Some(founding_head),
        )
        .unwrap()
    {
        AppendOutcome::Accepted { .. } => {}
        other => panic!("the partial foreign revision must append: {other:?}"),
    }
    drop(medium);
    // A's commit: the actionable scan sees both keys unconfirmed
    // (A's verified head predates the foreign revision); the
    // append meets the advanced head — the stale re-walk learns
    // the partial foreign confirmation — and the rebase's
    // remaining-keys filter checks id_a's entry against the
    // local attempt's EXACT provenance, coverage included: the
    // comparison the shed must have refused to empty (id_a's
    // producer is unsettled — id_b is still unconfirmed).
    let CommitOutcome::Confirmed(receipt) = writer_a.commit_canonical().unwrap() else {
        panic!("the partial foreign confirmation must satisfy id_a exactly");
    };
    assert_eq!(
        receipt.keys,
        vec![id_b],
        "only the unconfirmed key is submitted"
    );
    // The refusal's evidence: BOTH entries carry their full
    // coverage — nothing was eligible (the producer T1 is
    // unsettled at the settlement check).
    assert!(writer_a.is_confirmed(id_a));
    assert!(writer_a.is_confirmed(id_b));
    assert_eq!(
        writer_a.confirmed_coverage(id_a).unwrap(),
        expected_span(1).as_slice(),
        "the partially-settled producer's entry retains its coverage"
    );
    assert_eq!(
        writer_a.confirmed_coverage(id_b).unwrap(),
        expected_span(2).as_slice()
    );
    let stats = writer_a.retention_stats();
    assert_eq!(stats.shed_coverage_entries, 0);
    assert_eq!(stats.retained_settled_coverage, 0);
    assert_eq!(stats.unsettled_transactions, 1);
    // The settlement completes at the next scan (both envelopes
    // now confirmed under exact provenance) — the identities
    // become eligible and are RETAINED within the documented
    // bound: the coverage still answers in-session.
    assert_eq!(
        writer_a.commit_canonical().unwrap(),
        CommitOutcome::NothingPending
    );
    let stats = writer_a.retention_stats();
    assert_eq!(stats.settled_watermark, 1);
    assert_eq!(stats.settled_transactions(), 1);
    assert_eq!(stats.retained_settled_coverage, 2);
    assert_eq!(stats.shed_coverage_entries, 0);
    assert_eq!(
        writer_a.confirmed_coverage(id_a).unwrap(),
        expected_span(1).as_slice(),
        "within the bound the settled detail is retained"
    );
    // The store: founding + the partial foreign revision + A's
    // id_b revision — the foreign partial confirmation installed
    // exactly once, A's rebase exactly once.
    let mut check = LocalFileMedium::open(dir.store()).unwrap();
    assert_eq!(check.validate().unwrap().records, 3);
}
