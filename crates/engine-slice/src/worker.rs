//! PP-B4 checkpoint 2: the campaign's single canonical I/O worker.
//!
//! One dedicated thread per active campaign owns the ONE `SessionStore`
//! connection (the only provider open — opened at spawn, moved into the
//! thread; the proxies never open another) and executes jobs FIFO from
//! one bounded queue. The [`WorkerMedium`] proxy implements
//! [`CanonicalMedium`] by sending each operation as a job and blocking
//! on its private one-slot reply channel: a reply is deposited without
//! a reader, so an abandoned receiver is a typed send failure the
//! worker ignores — it never blocks on a dead caller. The
//! [`WorkerSource`] is the worker-backed [`MediumSource`]: every handle
//! it opens is a queue proxy, never a provider connection.
//!
//! THE FAILURE DISCIPLINE (the preflight's accepted outcome table):
//! an admission failure (the queue's receiver is gone) and any
//! side-effect-free read's transport loss are DEFINITE for the request
//! they name, typed [`MediumError::WorkerUnavailable`], and poison the
//! session; but a lost reply on an APPEND is never a definite failure
//! — the append may have committed, so the proxy synthesizes
//! `AppendOutcome::Unknown { reason: WorkerReplyLost }`, preserving the
//! candidate's identity for reconciliation. Worker death (any exit
//! path, including a panic unwind) flips the shared health cell
//! instantly — readable without a blocking request — and every
//! authoritative crossing operation refuses through the source's
//! `alive` gate: the session is poisoned, never silently restarted;
//! fresh recovery reestablishes trustworthy state.
//!
//! The queue capacity is a PROVISIONAL engineering default (64), not a
//! ratified performance target.
//!
//! **(P3-L7, B13) The admission instrumentation:** every admitted
//! job carries its admission instant and its frozen operation
//! class; the loop's dequeue stamps the second boundary, and every
//! terminal path (reply sent or deliberately dropped by a fault
//! seam) records the queue-wait vs service-time split into the one
//! per-session [`engine_persist::worker_stats::WorkerStatsCell`]
//! BEFORE its reply action — so a caller that observed a reply
//! always sees the job counted. The counters are observational
//! only (never serialized, never a fingerprint input, no ordering
//! decision consults them; a fresh worker resumes at defaults),
//! and the panic/hard-exit arms record nothing (an unfinished job
//! has no sample). The exposure is
//! [`IoWorker::worker_stats`]/[`WorkerSource::worker_stats`] — the
//! measurement surface the B13 deferred-confirmation question is
//! answered from.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, RecvError, SyncSender, TrySendError, sync_channel};
// (dec2 F-31) The fault-control machinery's synchronization imports
// exist only under the test-support feature (see the types below).
#[cfg(feature = "test-support")]
use std::sync::{Condvar, Mutex};
use std::thread::{self, JoinHandle};
#[cfg(feature = "test-support")]
use std::time::Duration;
use std::time::Instant;

use engine_persist::{
    AppendOutcome, CanonicalMedium, ChainSummary, Hash, MediumError, ObjectClass, Reconciliation,
    RevisionRecord, StoredObject, SyncTier, UnknownReason, WorkerOpClass, WorkerStats,
    WorkerStatsCell,
};

use crate::store::{MediumSource, SessionStore, StoreLocation};

/// The provisional queue-capacity default (an engineering default per
/// the GO, not a ratified performance target).
pub const DEFAULT_QUEUE_CAPACITY: usize = 64;

// ------------------------------------------------------------ the protocol

/// One queued canonical-medium operation. `Send` by construction —
/// the payload types are the engine's plain value types (the
/// checkpoint-1 portability record).
pub enum MediumOp {
    Head,
    Append {
        record: RevisionRecord,
        objects: Vec<StoredObject>,
        expected_parent: Option<Hash>,
    },
    /// The K2-C1 corrective's verified composite publication: the
    /// UNFORGEABLE receipt (constructed only inside engine-persist
    /// after its admission) riding the queue — the worker neither
    /// builds nor weakens it.
    AdmittedAppend {
        admitted: engine_persist::medium::AdmittedAppend,
        expected_parent: Option<Hash>,
    },
    ReadRecord {
        id: Hash,
    },
    ReadObject {
        hash: Hash,
    },
    /// (PERSIST-17, the p17 follow-up lane) The walk-core object
    /// read through the queue: the SAME hash-verified load as
    /// [`MediumOp::ReadObject`] WITHOUT the provider's per-object
    /// coordination — the walked cores' lock-free form (safe under
    /// the single-writer discipline; the worker executes jobs
    /// serially, so the read never overlaps the worker's own
    /// publications).
    ReadObjectUnlocked {
        hash: Hash,
    },
    /// The verified classification of a stored content object (the
    /// S6-C4 read-path corrective): the worker performs the SAME
    /// full-object hash verification as `ReadObject` and returns only
    /// the small classification — the byte transfer to the caller is
    /// eliminated, the verification is not.
    ClassifyObject {
        hash: Hash,
    },
    Validate,
    ReconcileUnknown {
        candidate: Hash,
    },
    Reclaim {
        directive: engine_persist::ReclaimDirective,
    },
    ReclaimPending {
        directive: engine_persist::ReclaimDirective,
    },
    /// (OC-C3 CP-1) The trusted begin admission through the queue —
    /// identity references only; the provider derives and verifies
    /// everything (no raw or unrestricted begin-installation route
    /// ever exists on this transport).
    BeginReclamation {
        audit: Hash,
        mk: Hash,
        tick: u64,
    },
    /// (OC-C3 CP-1) The installed-begin durability authority through
    /// the queue — the provider's own verification and grade
    /// establishment.
    VerifyBeginAuthority {
        audit: Hash,
        mk: Hash,
    },
    /// (V2X-CP2) The trusted V2 plan-bound begin admission through
    /// the queue — identity references only.
    BeginReclamationV2 {
        mk: Hash,
        tick: u64,
    },
    /// (V2X-CP2) The retained-evidence V2 begin authority through
    /// the queue.
    VerifyBeginAuthorityV2 {
        mk: Hash,
    },
    /// (V2X-CP3-B-P2A-C5b) The provider-coordinated Range-terminal
    /// observation through the queue — the expected context and
    /// limits values only (both Copy; the observation is read-only).
    ObserveRangeTerminal {
        expected: engine_persist::range_completion::RangeCompletionContext,
        limits: engine_persist::range_installation::RangeInstallationLimits,
    },
    Checkpoint,
    /// The maintenance FIFO barrier (PP-B4 checkpoint 4): a no-op
    /// job whose reply, by FIFO position, proves every previously
    /// admitted canonical job executed AND replied — the maintenance
    /// lease's settlement evidence.
    Barrier,
}

/// The worker's reply for one executed operation.
#[derive(Debug)]
pub enum WorkerReply {
    Head(Option<Hash>),
    Append(AppendOutcome),
    ReadRecord(RevisionRecord),
    ReadObject(Vec<u8>),
    ClassifyObject(ObjectClass),
    Validate(ChainSummary),
    Reconcile(Reconciliation),
    Reclaim(engine_persist::ReclaimOutcome),
    ReclaimPending(bool),
    BeginReclamation(engine_persist::reclaim::BeginPublicationOutcome),
    VerifyBeginAuthority(engine_persist::reclaim::BeginAuthority),
    BeginReclamationV2(engine_persist::reclaim::BeginPublicationOutcome),
    VerifyBeginAuthorityV2(engine_persist::reclaim::BeginAuthority),
    ObserveRangeTerminal(engine_persist::range_installation::CoordinatedObservation),
    Checkpoint,
    /// A queued job was canceled before it started (the optional-
    /// publication token, PP-B4 checkpoint 3) — a definite non-event:
    /// nothing was executed.
    Canceled,
    /// The maintenance barrier's no-op reply (PP-B4 checkpoint 4):
    /// every previously admitted job has executed and replied.
    Barrier,
}

/// One queued job with its private bounded completion slot: exactly
/// one reply is deposited per slot (capacity 1 — the worker's send
/// never blocks); an abandoned receiver makes that send fail, which
/// the worker ignores.
///
/// (P3-L7, B13) The job additionally carries its admission
/// instrumentation: the shared per-session stats cell, the
/// admission-call instant, and the frozen operation class — the
/// queue-wait vs service-time separation the deferred-confirmation
/// question is answered from. All observational: nothing here is
/// serialized, digested, or consulted by any ordering decision (the
/// byte-identity proof in `pp_b4_worker` pins that the
/// worker-mediated store and journal are identical to the direct
/// provider's with the instrumentation live).
struct Job {
    op: MediumOp,
    /// The optional-publication cancellation token (PP-B4 checkpoint 3):
    /// checked ONCE before execution — a canceled queued job is skipped
    /// (a definite non-event); a job already executing runs to its
    /// completion boundary regardless.
    cancel: Option<Arc<AtomicBool>>,
    reply: SyncSender<Result<WorkerReply, MediumError>>,
    /// (P3-L7) The shared per-session stats cell (a clone — the
    /// worker thread, the handle, and the sources all observe one
    /// set of counters).
    stats: WorkerStatsCell,
    /// (P3-L7) The admission-call instant, stamped just before the
    /// bounded send: under a saturated queue the recorded queue wait
    /// therefore DELIBERATELY includes the bounded-send admission
    /// backpressure, because that is the caller-experienced wait
    /// the deferral question decomposes (the design's §4
    /// "admission-wait"; the class doc in
    /// `engine_persist::worker_stats` states the same boundary).
    admitted_at: Instant,
    /// (P3-L7) The operation's frozen stats class.
    class: WorkerOpClass,
}

impl Job {
    /// Admits one job: freezes the stats class and stamps the
    /// admission instant (the send call follows immediately). The
    /// ONLY construction path — every admission site (the proxy's
    /// requests and the handle's probe/optional/required
    /// submissions) routes through here, so no job can escape
    /// instrumentation and no site can forget the stamp.
    fn admit(
        op: MediumOp,
        cancel: Option<Arc<AtomicBool>>,
        reply: SyncSender<Result<WorkerReply, MediumError>>,
        stats: WorkerStatsCell,
    ) -> Self {
        let class = class_of(&op);
        Job {
            op,
            cancel,
            reply,
            stats,
            admitted_at: Instant::now(),
            class,
        }
    }
}

/// (P3-L7) The transport's operation→stats-class mapping onto the
/// frozen [`WorkerOpClass`] set. The transport owns this mapping
/// because it owns the operation type; the class set itself is
/// frozen in engine-persist so the rig's tables stay comparable
/// across runs.
fn class_of(op: &MediumOp) -> WorkerOpClass {
    match op {
        MediumOp::Head => WorkerOpClass::Head,
        MediumOp::Append { .. } | MediumOp::AdmittedAppend { .. } => WorkerOpClass::Append,
        MediumOp::ReadRecord { .. }
        | MediumOp::ReadObject { .. }
        // (PERSIST-17, the p17 follow-up lane) the walk-core
        // unlocked read: the same transport class as the locking
        // read (a read job — the rig's tables stay comparable).
        | MediumOp::ReadObjectUnlocked { .. }
        | MediumOp::ClassifyObject { .. } => WorkerOpClass::Read,
        MediumOp::Validate => WorkerOpClass::Validate,
        MediumOp::ReconcileUnknown { .. } => WorkerOpClass::Reconcile,
        MediumOp::Reclaim { .. }
        | MediumOp::ReclaimPending { .. }
        | MediumOp::BeginReclamation { .. }
        | MediumOp::VerifyBeginAuthority { .. }
        | MediumOp::BeginReclamationV2 { .. }
        | MediumOp::VerifyBeginAuthorityV2 { .. }
        | MediumOp::ObserveRangeTerminal { .. } => WorkerOpClass::Reclaim,
        MediumOp::Checkpoint => WorkerOpClass::Checkpoint,
        MediumOp::Barrier => WorkerOpClass::Barrier,
    }
}

/// One job's reply channel (the bounded completion slot): the worker
/// deposits exactly one result (capacity 1 — the send never blocks;
/// an abandoned receiver is a typed send failure the worker ignores).
type ReplySlot = (
    SyncSender<Result<WorkerReply, MediumError>>,
    Receiver<Result<WorkerReply, MediumError>>,
);

fn completion_slot() -> ReplySlot {
    sync_channel(1)
}

// -------------------------------------------------------- the fault control

// (dec2 F-31, the CD-03 `test-support` feature — the crash-test-seams
// precedent applied here) Everything in this section exists ONLY
// under engine-slice's test-support feature: the production build
// compiles neither the fault vocabulary, nor the control, nor the
// park latch, and the worker loop below never consults a fault cell
// (the deterministic path is untouched — the fingerprint/save pins
// hold byte-identical with the feature off). The arming tests carry
// the matching cfg; the heavy-shard commands and the macOS
// whole-battery leg enable the feature alongside crash-test-seams.

/// The job kinds the after-faults key on.
#[cfg(feature = "test-support")]
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobKind {
    Append,
    Reconcile,
    ReadObject,
}

/// Test-only deterministic fault control — PER WORKER INSTANCE (the
/// established per-instance seam pattern of `JournalFaultControl`; no
/// process-global statics, so parallel tests never collide). Exists
/// only under the test-support feature.
#[cfg(feature = "test-support")]
#[doc(hidden)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum WorkerFault {
    /// No fault armed.
    #[default]
    None,
    /// Panic before executing the next job (the thread dies; the
    /// health cell flips through the drop guard).
    PanicNext,
    /// Execute the next job of this kind NORMALLY, then panic before
    /// the job that follows it (the death lands inside the caller's
    /// readback phase).
    PanicAfter(JobKind),
    /// Sleep before each job while armed (the stall used to observe
    /// serialization and bounded-queue behavior).
    StallEach { ms: u64 },
    /// The next append returns a DEFINITE pre-commit error without
    /// touching the store (the medium's own pre-commit class, relayed
    /// — nothing installed; the direct-retry contract applies).
    FailAppendPreCommit,
    /// The next append EXECUTES against the store (it may commit) but
    /// its reply is never sent — the proxy must surface
    /// `Unknown { WorkerReplyLost }`.
    LoseAppendReply,
    /// The next append executes, then the process hard-exits (exit
    /// 13) before the reply — the real-child after-commit arm.
    ExitAfterAppendPreReply,
    /// The process hard-exits (exit 14) before executing the next job
    /// — the real-child definite never-started arm.
    ExitBeforeNextJob,
    /// Park the worker BEFORE executing the next job until
    /// `release_park` — the deterministic synchronization barrier (the
    /// timed stall's replacement).
    ParkNext,
    /// Park INSIDE the append path, AFTER the poison and cancellation
    /// boundaries — the job is already executing (the
    /// poison-during-executing-append case).
    ParkExecutingAppend,
    /// The next append job is SKIPPED (it never touches the store)
    /// and its reply dropped, the worker staying healthy — the
    /// lost-reply-with-a-genuinely-not-installed-candidate case for
    /// the close's required final publication (C4-F2's regression D:
    /// the reconciliation must prove the absence, never guess).
    DropAppendWithoutExecution,
    /// The next `count` append jobs are SKIPPED (they never touch the
    /// store) with their replies dropped, the worker staying healthy
    /// — the MULTI-SHOT definite-not-installed seam (each skipped
    /// append decrements the count; zero disarms): the close's
    /// bounded settlement discipline proven at its honest failure
    /// boundary (C4-R3's regression D — the first required submission
    /// AND its bounded retry both verified-absent).
    DropNextAppends { count: u32 },
    /// The next ReconcileUnknown job is NOT executed against the
    /// store — the worker synthesizes the typed `Unverifiable`
    /// outcome as its reply (one-shot, the worker healthy): the
    /// deterministic end-to-end seam for the maintenance/close
    /// gates' unverifiable-reconciliation refusals (the final
    /// validation checkpoint's evidence-limitation A — no production
    /// API widened, the provider's own fault machinery untouched).
    UnverifiableNextReconcile,
    /// The next Checkpoint job PANICS before execution (the thread
    /// dies; the request fails with the worker-dead error) — the
    /// death lands between the verified final publication and the
    /// lifecycle checkpoint: the checkpoint-failure report-contract
    /// seam (the C4-R2 walk's content-object reads invalidated the
    /// earlier ReadObject-timing construction).
    PanicBeforeCheckpoint,
    /// (OC-C3 CP-1) The next BeginReclamation job EXECUTES against
    /// the store (it may publish) but its reply is never sent — the
    /// proxy must surface the begin-admission uncertain class (the
    /// mirror of LoseAppendReply for the trusted begin transport;
    /// test-only, one-shot, the worker healthy).
    LoseBeginReply,
}

/// The shared per-instance fault setter/getter, plus the one-shot park
/// latch the park faults wait on — test-support only, like every item
/// in this section.
#[cfg(feature = "test-support")]
#[doc(hidden)]
#[derive(Clone, Default)]
pub struct WorkerFaultControl {
    fault: Arc<Mutex<WorkerFault>>,
    park: Arc<ParkLatch>,
}

/// The park latch (the deterministic synchronization barrier): parks
/// until released — one-shot (each test uses a fresh control; the
/// release is never re-armed). The ENTRY flag flips when the worker
/// parks (before waiting) — the deterministic replacement for
/// timing-based "the worker holds the job" assumptions (the
/// final-validation checkpoint's determinism audit: the tests wait on
/// the actual event, never a guessed duration).
#[cfg(feature = "test-support")]
#[doc(hidden)]
#[derive(Default)]
struct ParkLatch {
    entered: AtomicBool,
    released: Mutex<bool>,
    notified: Condvar,
}

#[cfg(feature = "test-support")]
impl WorkerFaultControl {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&self, fault: WorkerFault) {
        *self.fault.lock().expect("the worker fault lock") = fault;
    }

    pub fn clear(&self) {
        *self.fault.lock().expect("the worker fault lock") = WorkerFault::None;
    }

    /// Releases the park latch — the barrier's open signal (every
    /// parked worker wakes).
    pub fn release_park(&self) {
        let mut released = self.park.released.lock().expect("the worker park latch");
        *released = true;
        self.park.notified.notify_all();
    }

    /// Whether the worker has ENTERED the park — the deterministic
    /// "the job has started" barrier (wait on this instead of sleeping
    /// a guessed duration; the flag flips before the parked wait).
    #[doc(hidden)]
    pub fn park_entered(&self) -> bool {
        self.park.entered.load(Ordering::Acquire)
    }

    fn current(&self) -> WorkerFault {
        self.fault.lock().expect("the worker fault lock").clone()
    }

    fn park_until_released(&self) {
        self.park.entered.store(true, Ordering::Release);
        let mut released = self.park.released.lock().expect("the worker park latch");
        while !*released {
            released = self
                .park
                .notified
                .wait(released)
                .expect("the worker park latch");
        }
    }
}

/// The typed nonblocking-admission refusal for an optional operation
/// (PP-B4 checkpoint 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrySubmitError {
    /// The bounded queue is at capacity — nothing was admitted (no
    /// append); retry or regenerate at the next boundary.
    QueueFull,
    /// The worker is unavailable (poisoned or exited) — nothing was
    /// admitted.
    Unavailable,
}

// ------------------------------------------------------------- the health

const HEALTH_ALIVE: u8 = 0;
const HEALTH_DEAD: u8 = 1;

/// The health cell shared between the worker thread, the handle, the
/// source, and the crossing's authority gate: `ALIVE` until any exit
/// path — normal drain, or a panic unwind — flips `DEAD` through the
/// thread's drop guard. Readable without a blocking request.
#[derive(Clone)]
struct Health(Arc<AtomicU8>);

impl Health {
    fn alive(&self) -> bool {
        self.0.load(Ordering::Relaxed) == HEALTH_ALIVE
    }

    fn dead(&self) {
        self.0.store(HEALTH_DEAD, Ordering::Relaxed);
    }
}

// ---------------------------------------------------------- the worker loop

/// Flips the shared health cell to DEAD on ANY exit path — including
/// a panic unwind (the guard drops during unwinding).
struct DeathGuard(Health);

impl Drop for DeathGuard {
    fn drop(&mut self) {
        self.0.dead();
    }
}

fn worker_loop(
    rx: Receiver<Job>,
    mut store: SessionStore,
    health: Health,
    #[cfg(feature = "test-support")] fault: WorkerFaultControl,
) {
    let _guard = DeathGuard(health.clone());
    for job in rx {
        // (P3-L7, B13) The dequeue instant — the boundary between
        // this job's queue wait and its service time. Every
        // terminal path below (reply sent, or reply deliberately
        // dropped by a fault seam) records the split IMMEDIATELY
        // BEFORE its reply action, so a caller that observed the
        // reply always sees the job counted; the panic and
        // hard-exit arms record nothing — an unfinished job has no
        // sample (the observational-honesty rule in
        // `engine_persist::worker_stats`).
        let dequeued_at = Instant::now();
        // (dec2 F-31) The fault-dispatch arms — test-support only; the
        // production loop never consults the fault cell (with no fault
        // armed every arm below is a pass-through, so gating them out
        // is behavior-preserving — the fingerprint/save pins hold).
        #[cfg(feature = "test-support")]
        match fault.current() {
            WorkerFault::None
            | WorkerFault::PanicAfter(_)
            | WorkerFault::FailAppendPreCommit
            | WorkerFault::LoseAppendReply
            | WorkerFault::DropAppendWithoutExecution
            | WorkerFault::DropNextAppends { .. }
            | WorkerFault::UnverifiableNextReconcile
            | WorkerFault::ExitAfterAppendPreReply
            | WorkerFault::LoseBeginReply => {}
            WorkerFault::PanicNext => {
                panic!("canonical-io-worker: injected fault (PanicNext)")
            }
            WorkerFault::ExitBeforeNextJob => std::process::exit(14),
            WorkerFault::StallEach { ms } => thread::sleep(Duration::from_millis(ms)),
            WorkerFault::ParkNext => fault.park_until_released(),
            WorkerFault::ParkExecutingAppend => {}
            WorkerFault::PanicBeforeCheckpoint => {
                if let MediumOp::Checkpoint = job.op {
                    fault.clear();
                    panic!("canonical-io-worker: injected fault (PanicBeforeCheckpoint)");
                }
            }
        }
        // THE POISON EXECUTION BOUNDARY (C2-F2): a job admitted before the
        // poison but not yet started is refused HERE with the DEFINITE typed
        // error (the refusal is deterministic — the job never ran, never the
        // uncertain Unknown class), while a job that already began executing
        // completes normally. The poisoned worker keeps draining — refuse
        // and reply — so stop/join remain clean.
        if !health.alive() {
            job.stats.record(job.class, job.admitted_at, dequeued_at);
            let _ = job.reply.send(Err(MediumError::WorkerUnavailable {
                detail:
                    "the I/O worker is poisoned — the job was refused at the execution boundary"
                        .to_owned(),
            }));
            continue;
        }
        // THE CANCELLATION BOUNDARY (PP-B4 checkpoint 3): a queued
        // publication canceled before start is skipped — a DEFINITE
        // non-event (no append); a job already past this point runs to
        // its completion boundary regardless (a possibly committed
        // outcome is never erased).
        if let Some(cancel) = job.cancel.as_ref()
            && cancel.load(Ordering::Relaxed)
        {
            job.stats.record(job.class, job.admitted_at, dequeued_at);
            let _ = job.reply.send(Ok(WorkerReply::Canceled));
            continue;
        }
        // (dec2 F-31) The begin-admission fault seam — test-support
        // only (the arm below; the production loop reaches the append
        // faults' absence and the execution boundary directly).
        #[cfg(feature = "test-support")]
        if let MediumOp::BeginReclamation { .. } = job.op
            && fault.current() == WorkerFault::LoseBeginReply
        {
            // (OC-C3 CP-1) The begin admission EXECUTES (it may
            // publish); the reply is never sent — the caller's
            // uncertain class (resolved only by the idempotent
            // re-submission).
            fault.clear();
            let _ = execute(&mut store, job.op);
            job.stats.record(job.class, job.admitted_at, dequeued_at);
            drop(job.reply);
            continue;
        }
        // (dec2 F-31) The append fault seams — test-support only (the
        // whole armed-append match; the production loop executes every
        // admitted append directly).
        #[cfg(feature = "test-support")]
        if let MediumOp::Append { .. } | MediumOp::AdmittedAppend { .. } = job.op {
            match fault.current() {
                WorkerFault::FailAppendPreCommit => {
                    fault.clear();
                    job.stats.record(job.class, job.admitted_at, dequeued_at);
                    let _ = job.reply.send(Err(MediumError::Io {
                        op: "io-worker append (injected pre-commit fault)",
                        path: String::new(),
                        source: std::io::Error::other("injected pre-commit failure"),
                    }));
                    continue;
                }
                WorkerFault::LoseAppendReply => {
                    fault.clear();
                    // The append EXECUTES (it may commit); the reply is never
                    // sent — the caller must reconcile the uncertain class.
                    let _ = execute(&mut store, job.op);
                    job.stats.record(job.class, job.admitted_at, dequeued_at);
                    drop(job.reply);
                    continue;
                }
                WorkerFault::DropAppendWithoutExecution => {
                    fault.clear();
                    // The append NEVER EXECUTES (nothing installed) and the
                    // reply is dropped, the worker staying healthy — the
                    // caller must reconcile the uncertain class to the
                    // VERIFIED absence (C4-F2's regression D).
                    job.stats.record(job.class, job.admitted_at, dequeued_at);
                    drop(job.reply);
                    continue;
                }
                WorkerFault::DropNextAppends { count } => {
                    if count <= 1 {
                        fault.clear();
                    } else {
                        fault.set(WorkerFault::DropNextAppends { count: count - 1 });
                    }
                    // Each armed append NEVER EXECUTES (nothing installed)
                    // and its reply is dropped, the worker staying healthy —
                    // the caller must reconcile the uncertain class to the
                    // VERIFIED absence (the count disarms at zero).
                    job.stats.record(job.class, job.admitted_at, dequeued_at);
                    drop(job.reply);
                    continue;
                }
                WorkerFault::ExitAfterAppendPreReply => {
                    let _ = execute(&mut store, job.op);
                    std::process::exit(13);
                }
                // Park INSIDE the executing append — past the poison and
                // cancellation boundaries (the job has started).
                WorkerFault::ParkExecutingAppend => fault.park_until_released(),
                _ => {}
            }
        }
        // THE UNVERIFIABLE RECONCILIATION SEAM (the final-validation
        // checkpoint's evidence limitation A): the next
        // ReconcileUnknown job is NOT executed — the typed
        // `Unverifiable` outcome is synthesized as the reply, exactly
        // what a provider could not establish. The caller's gate must
        // refuse on it, never converting the uncertainty into a
        // confirmation (Installed) or a verified absence
        // (NotInstalled) — the isolated per-worker test-only
        // passthrough, no production API widened. (dec2 F-31) The seam
        // is test-support only.
        #[cfg(feature = "test-support")]
        if let MediumOp::ReconcileUnknown { .. } = job.op
            && matches!(fault.current(), WorkerFault::UnverifiableNextReconcile)
        {
            fault.clear();
            job.stats.record(job.class, job.admitted_at, dequeued_at);
            let _ = job
                .reply
                .send(Ok(WorkerReply::Reconcile(Reconciliation::Unverifiable {
                    reason: "injected test fault (UnverifiableNextReconcile)".to_owned(),
                })));
            continue;
        }
        // (dec2 F-31) The after-fault key computation — test-support
        // only (job_kind feeds the PanicAfter arming below; with the
        // feature off the loop executes and replies directly).
        #[cfg(feature = "test-support")]
        let executed_kind = job_kind(&job.op);
        let reply = execute(&mut store, job.op);
        job.stats.record(job.class, job.admitted_at, dequeued_at);
        // An abandoned receiver fails this send; the worker ignores it and
        // never blocks (one reply per one-slot channel).
        let _ = job.reply.send(reply);
        #[cfg(feature = "test-support")]
        if let Some(kind) = executed_kind
            && matches!(fault.current(), WorkerFault::PanicAfter(armed) if armed == kind)
        {
            fault.set(WorkerFault::PanicNext);
        }
    }
}

fn execute(store: &mut SessionStore, op: MediumOp) -> Result<WorkerReply, MediumError> {
    match op {
        MediumOp::Head => store.head().map(WorkerReply::Head),
        MediumOp::Append {
            record,
            objects,
            expected_parent,
        } => store
            .append(&record, &objects, expected_parent)
            .map(WorkerReply::Append),
        MediumOp::AdmittedAppend {
            admitted,
            expected_parent,
        } => store
            .append_admitted(admitted, expected_parent)
            .map(WorkerReply::Append),
        MediumOp::ReadRecord { id } => store.read_record(&id).map(WorkerReply::ReadRecord),
        MediumOp::ReadObject { hash } => store.read_object(&hash).map(WorkerReply::ReadObject),
        // (PERSIST-17, the p17 follow-up lane) The walk-core form:
        // the store's own unlocked dispatch (the SessionStore
        // override) — never the worker re-deriving anything.
        MediumOp::ReadObjectUnlocked { hash } => store
            .read_object_unlocked(&hash)
            .map(WorkerReply::ReadObject),
        MediumOp::ClassifyObject { hash } => store
            .classify_object(&hash)
            .map(WorkerReply::ClassifyObject),
        MediumOp::Validate => store.validate().map(WorkerReply::Validate),
        MediumOp::ReconcileUnknown { candidate } => store
            .reconcile_unknown(&candidate)
            .map(WorkerReply::Reconcile),
        MediumOp::Reclaim { directive } => store.reclaim(&directive).map(WorkerReply::Reclaim),
        MediumOp::ReclaimPending { directive } => store
            .reclaim_pending(&directive)
            .map(WorkerReply::ReclaimPending),
        MediumOp::BeginReclamation { audit, mk, tick } => store
            .begin_reclamation(&audit, &mk, tick)
            .map(WorkerReply::BeginReclamation),
        MediumOp::VerifyBeginAuthority { audit, mk } => store
            .verify_begin_authority(&audit, &mk)
            .map(WorkerReply::VerifyBeginAuthority),
        MediumOp::BeginReclamationV2 { mk, tick } => store
            .begin_reclamation_v2(&mk, tick)
            .map(WorkerReply::BeginReclamationV2),
        MediumOp::VerifyBeginAuthorityV2 { mk } => store
            .verify_begin_authority_v2(&mk)
            .map(WorkerReply::VerifyBeginAuthorityV2),
        MediumOp::ObserveRangeTerminal { expected, limits } => store
            .observe_range_terminal_under_coordination(&expected, &limits)
            .map(WorkerReply::ObserveRangeTerminal),
        MediumOp::Checkpoint => store.checkpoint().map(|()| WorkerReply::Checkpoint),
        MediumOp::Barrier => Ok(WorkerReply::Barrier),
    }
}

/// (dec2 F-31) The after-faults' op classifier — test-support only,
/// like the vocabulary it feeds.
#[cfg(feature = "test-support")]
fn job_kind(op: &MediumOp) -> Option<JobKind> {
    match op {
        MediumOp::Append { .. } | MediumOp::AdmittedAppend { .. } => Some(JobKind::Append),
        MediumOp::ReconcileUnknown { .. } => Some(JobKind::Reconcile),
        MediumOp::ReadObject { .. } | MediumOp::ReadObjectUnlocked { .. } => {
            Some(JobKind::ReadObject)
        }
        MediumOp::ClassifyObject { .. } => Some(JobKind::ReadObject),
        _ => None,
    }
}

// ----------------------------------------------------------- the proxy

/// The queue-proxy [`CanonicalMedium`]: every operation is one job on
/// the campaign's single queue; the handle is a channel sender, NEVER
/// a provider connection. The cached [`SyncTier`] was read from the
/// actual provider at spawn and is reported synchronously, truthfully,
/// with no worker round trip. The shared health cell enforces the
/// terminal-poison admission contract (C2-F2): a poisoned or exited
/// worker refuses every NEW operation at the handle itself — EXISTING
/// proxy handles included, not only newly created ones.
pub struct WorkerMedium {
    tx: SyncSender<Job>,
    tier: SyncTier,
    health: Health,
    stats: WorkerStatsCell,
}

impl WorkerMedium {
    fn request(&mut self, op: MediumOp) -> Result<WorkerReply, MediumError> {
        // THE TERMINAL-POISON ADMISSION CONTRACT (C2-F2): a poisoned (or
        // exited) worker refuses every NEW operation at the handle itself —
        // existing proxy handles included. Nothing is admitted, so this is
        // a definite non-event, never the uncertain Unknown class.
        if !self.health.alive() {
            return Err(MediumError::WorkerUnavailable {
                detail: "the I/O worker is unavailable (poisoned or exited) — admission refused"
                    .to_owned(),
            });
        }
        let (reply, slot) = completion_slot();
        if self
            .tx
            .send(Job::admit(op, None, reply, self.stats.clone()))
            .is_err()
        {
            return Err(MediumError::WorkerUnavailable {
                detail: "the I/O worker's queue is closed (the worker exited)".to_owned(),
            });
        }
        slot.recv()
            .map_err(|RecvError| MediumError::WorkerUnavailable {
                detail: "the I/O worker died before replying".to_owned(),
            })?
    }
}

impl CanonicalMedium for WorkerMedium {
    fn head(&mut self) -> Result<Option<Hash>, MediumError> {
        match self.request(MediumOp::Head)? {
            WorkerReply::Head(head) => Ok(head),
            other => unreachable!("the head request returned {other:?}"),
        }
    }

    fn append_admitted(
        &mut self,
        admitted: engine_persist::medium::AdmittedAppend,
        expected_parent: Option<Hash>,
    ) -> Result<AppendOutcome, MediumError> {
        // The K2-C1 corrective's worker transport: the UNFORGEABLE
        // receipt rides the bounded queue inside the job — the
        // worker neither builds nor weakens it; the same health,
        // cancellation, reply-loss, and Unknown semantics as every
        // append job.
        // The same terminal-poison admission gate (C2-F2): a definite
        // refusal BEFORE anything is admitted — the job never started,
        // so this is never the uncertain Unknown class.
        if !self.health.alive() {
            return Err(MediumError::WorkerUnavailable {
                detail: "the I/O worker is unavailable (poisoned or exited) — admission refused"
                    .to_owned(),
            });
        }
        let op = MediumOp::AdmittedAppend {
            admitted,
            expected_parent,
        };
        let (reply, slot) = completion_slot();
        if self
            .tx
            .send(Job::admit(op, None, reply, self.stats.clone()))
            .is_err()
        {
            return Err(MediumError::WorkerUnavailable {
                detail: "the I/O worker's queue is closed (the worker exited)".to_owned(),
            });
        }
        match slot.recv() {
            Ok(result) => match result {
                Ok(WorkerReply::Append(outcome)) => Ok(outcome),
                Ok(other) => unreachable!("the admitted append returned {other:?}"),
                Err(error) => Err(error),
            },
            // THE UNCERTAIN CLASS (the exact legacy append semantics):
            // the job was admitted; the worker died (or its reply was
            // lost) after the append MAY have executed. Never a
            // definite failure — the candidate's identity is preserved
            // upstream by the pipeline's retained pending attempt.
            Err(_) => Ok(AppendOutcome::Unknown {
                reason: UnknownReason::WorkerReplyLost,
            }),
        }
    }

    fn begin_reclamation(
        &mut self,
        audit: &Hash,
        mk: &Hash,
        tick: u64,
    ) -> Result<engine_persist::reclaim::BeginPublicationOutcome, MediumError> {
        // (OC-C3 CP-1) The queue-backed trusted begin admission —
        // the same admission gate and reply-loss discipline as the
        // admitted append: a refusal BEFORE admission is a definite
        // non-event; a reply lost AFTER admission is NEVER a
        // definite failure (the begin MAY have been published) —
        // the typed uncertain class, resolved only by the caller's
        // re-submission (the deterministic MK-bound key makes the
        // admission idempotent: never-executed resolves Accepted,
        // executed resolves DuplicateVerified — no second
        // independent publication, no guessed outcome).
        if !self.health.alive() {
            return Err(MediumError::WorkerUnavailable {
                detail: "the I/O worker is unavailable (poisoned or exited) — admission refused"
                    .to_owned(),
            });
        }
        let op = MediumOp::BeginReclamation {
            audit: *audit,
            mk: *mk,
            tick,
        };
        let (reply, slot) = completion_slot();
        if self
            .tx
            .send(Job::admit(op, None, reply, self.stats.clone()))
            .is_err()
        {
            return Err(MediumError::WorkerUnavailable {
                detail: "the I/O worker's queue is closed (the worker exited)".to_owned(),
            });
        }
        match slot.recv() {
            Ok(result) => match result {
                Ok(WorkerReply::BeginReclamation(outcome)) => Ok(outcome),
                Ok(other) => unreachable!("the begin request returned {other:?}"),
                Err(error) => Err(error),
            },
            Err(_) => Err(MediumError::Chain {
                rule: "begin-admission/worker-reply-uncertain",
            }),
        }
    }

    fn verify_begin_authority(
        &mut self,
        audit: &Hash,
        mk: &Hash,
    ) -> Result<engine_persist::reclaim::BeginAuthority, MediumError> {
        // (OC-C3 CP-1) The queue-backed installed-begin authority —
        // the same discipline: a possibly-executed verification
        // whose reply was lost is NEVER reported as an acknowledged
        // result (the uncertain class; the caller re-submits and
        // the provider re-establishes the grade under its own
        // coordination — never a guessed acknowledgment).
        if !self.health.alive() {
            return Err(MediumError::WorkerUnavailable {
                detail: "the I/O worker is unavailable (poisoned or exited) — admission refused"
                    .to_owned(),
            });
        }
        let op = MediumOp::VerifyBeginAuthority {
            audit: *audit,
            mk: *mk,
        };
        let (reply, slot) = completion_slot();
        if self
            .tx
            .send(Job::admit(op, None, reply, self.stats.clone()))
            .is_err()
        {
            return Err(MediumError::WorkerUnavailable {
                detail: "the I/O worker's queue is closed (the worker exited)".to_owned(),
            });
        }
        match slot.recv() {
            Ok(result) => match result {
                Ok(WorkerReply::VerifyBeginAuthority(authority)) => Ok(authority),
                Ok(other) => unreachable!("the authority request returned {other:?}"),
                Err(error) => Err(error),
            },
            Err(_) => Err(MediumError::Chain {
                rule: "begin-authority/worker-reply-uncertain",
            }),
        }
    }

    fn begin_reclamation_v2(
        &mut self,
        mk: &Hash,
        tick: u64,
    ) -> Result<engine_persist::reclaim::BeginPublicationOutcome, MediumError> {
        // (V2X-CP2) The queue-backed trusted V2 plan-bound begin
        // admission — the same admission gate and reply-loss
        // discipline as the V1: a refusal BEFORE admission is a
        // definite non-event; a reply lost AFTER admission is NEVER
        // a definite failure (the typed uncertain class, resolved
        // only by the caller's re-submission — the deterministic
        // MK-bound key makes the admission idempotent).
        if !self.health.alive() {
            return Err(MediumError::WorkerUnavailable {
                detail: "the I/O worker is unavailable (poisoned or exited) — admission refused"
                    .to_owned(),
            });
        }
        let op = MediumOp::BeginReclamationV2 { mk: *mk, tick };
        let (reply, slot) = completion_slot();
        if self
            .tx
            .send(Job::admit(op, None, reply, self.stats.clone()))
            .is_err()
        {
            return Err(MediumError::WorkerUnavailable {
                detail: "the I/O worker's queue is closed (the worker exited)".to_owned(),
            });
        }
        match slot.recv() {
            Ok(result) => match result {
                Ok(WorkerReply::BeginReclamationV2(outcome)) => Ok(outcome),
                Ok(other) => unreachable!("the v2 begin request returned {other:?}"),
                Err(error) => Err(error),
            },
            Err(_) => Err(MediumError::Chain {
                rule: "v2-begin-admission/worker-reply-uncertain",
            }),
        }
    }

    fn verify_begin_authority_v2(
        &mut self,
        mk: &Hash,
    ) -> Result<engine_persist::reclaim::BeginAuthority, MediumError> {
        // (V2X-CP2) The queue-backed retained-evidence V2 begin
        // authority — the same discipline (a lost reply is the
        // uncertain class, never a guessed acknowledgment).
        if !self.health.alive() {
            return Err(MediumError::WorkerUnavailable {
                detail: "the I/O worker is unavailable (poisoned or exited) — admission refused"
                    .to_owned(),
            });
        }
        let op = MediumOp::VerifyBeginAuthorityV2 { mk: *mk };
        let (reply, slot) = completion_slot();
        if self
            .tx
            .send(Job::admit(op, None, reply, self.stats.clone()))
            .is_err()
        {
            return Err(MediumError::WorkerUnavailable {
                detail: "the I/O worker's queue is closed (the worker exited)".to_owned(),
            });
        }
        match slot.recv() {
            Ok(result) => match result {
                Ok(WorkerReply::VerifyBeginAuthorityV2(authority)) => Ok(authority),
                Ok(other) => unreachable!("the v2 authority request returned {other:?}"),
                Err(error) => Err(error),
            },
            Err(_) => Err(MediumError::Chain {
                rule: "v2-begin-authority/worker-reply-uncertain",
            }),
        }
    }

    fn observe_range_terminal_under_coordination(
        &mut self,
        expected: &engine_persist::range_completion::RangeCompletionContext,
        limits: &engine_persist::range_installation::RangeInstallationLimits,
    ) -> Result<engine_persist::range_installation::CoordinatedObservation, MediumError> {
        // (V2X-CP3-B-P2A-C5b) The queue-backed provider-coordinated
        // observation — the same discipline (a lost reply is the
        // uncertain class, never a guessed observation).
        if !self.health.alive() {
            return Err(MediumError::WorkerUnavailable {
                detail: "the I/O worker is unavailable (poisoned or exited) — observation refused"
                    .to_owned(),
            });
        }
        let op = MediumOp::ObserveRangeTerminal {
            expected: *expected,
            limits: *limits,
        };
        let (reply, slot) = completion_slot();
        if self
            .tx
            .send(Job::admit(op, None, reply, self.stats.clone()))
            .is_err()
        {
            return Err(MediumError::WorkerUnavailable {
                detail: "the I/O worker's queue is closed (the worker exited)".to_owned(),
            });
        }
        match slot.recv() {
            Ok(result) => match result {
                Ok(WorkerReply::ObserveRangeTerminal(observation)) => Ok(observation),
                Ok(other) => unreachable!("the observation request returned {other:?}"),
                Err(error) => Err(error),
            },
            Err(_) => Err(MediumError::Chain {
                rule: "range-observation/worker-reply-uncertain",
            }),
        }
    }

    fn read_record(&mut self, id: &Hash) -> Result<RevisionRecord, MediumError> {
        match self.request(MediumOp::ReadRecord { id: *id })? {
            WorkerReply::ReadRecord(record) => Ok(record),
            other => unreachable!("the read-record request returned {other:?}"),
        }
    }

    fn read_object(&mut self, hash: &Hash) -> Result<Vec<u8>, MediumError> {
        match self.request(MediumOp::ReadObject { hash: *hash })? {
            WorkerReply::ReadObject(bytes) => Ok(bytes),
            other => unreachable!("the read-object request returned {other:?}"),
        }
    }

    /// (PERSIST-17, the p17 follow-up lane) The walk-core form
    /// through the queue: the unlocked read rides the same
    /// admission, health, and reply discipline as every read job —
    /// the worker executes it against the store's own unlocked
    /// dispatch (the SessionStore override → the provider's
    /// lock-free load). The proxy holds no coordination of its own;
    /// the unlocked form's legality is the caller's (the generic
    /// walk cores' single-writer discipline), and the worker's
    /// serial execution means the read never overlaps the worker's
    /// own publications.
    fn read_object_unlocked(&mut self, hash: &Hash) -> Result<Vec<u8>, MediumError> {
        match self.request(MediumOp::ReadObjectUnlocked { hash: *hash })? {
            WorkerReply::ReadObject(bytes) => Ok(bytes),
            other => unreachable!("the unlocked read-object request returned {other:?}"),
        }
    }

    fn classify_object(&mut self, hash: &Hash) -> Result<ObjectClass, MediumError> {
        match self.request(MediumOp::ClassifyObject { hash: *hash })? {
            WorkerReply::ClassifyObject(class) => Ok(class),
            other => unreachable!("the classify request returned {other:?}"),
        }
    }

    fn validate(&mut self) -> Result<ChainSummary, MediumError> {
        match self.request(MediumOp::Validate)? {
            WorkerReply::Validate(summary) => Ok(summary),
            other => unreachable!("the validate request returned {other:?}"),
        }
    }

    fn reconcile_unknown(&mut self, candidate: &Hash) -> Result<Reconciliation, MediumError> {
        match self.request(MediumOp::ReconcileUnknown {
            candidate: *candidate,
        })? {
            WorkerReply::Reconcile(reconciliation) => Ok(reconciliation),
            other => unreachable!("the reconcile request returned {other:?}"),
        }
    }

    fn durability_tier(&self) -> SyncTier {
        self.tier
    }

    fn reclaim(
        &mut self,
        directive: &engine_persist::ReclaimDirective,
    ) -> Result<engine_persist::ReclaimOutcome, MediumError> {
        match self.request(MediumOp::Reclaim {
            directive: directive.clone(),
        })? {
            WorkerReply::Reclaim(count) => Ok(count),
            other => unreachable!("the reclaim request returned {other:?}"),
        }
    }

    fn reclaim_pending(
        &mut self,
        directive: &engine_persist::ReclaimDirective,
    ) -> Result<bool, MediumError> {
        match self.request(MediumOp::ReclaimPending {
            directive: directive.clone(),
        })? {
            WorkerReply::ReclaimPending(pending) => Ok(pending),
            other => unreachable!("the reclaim-pending request returned {other:?}"),
        }
    }

    /// The lifecycle boundary is EXPLICITLY routed through the worker
    /// (never the trait's default no-op): the worker's provider applies
    /// its own policy — the ratified WAL `TRUNCATE` for SQLite, the
    /// no-op for the file medium (whose publications already fsync).
    fn checkpoint(&mut self) -> Result<(), MediumError> {
        match self.request(MediumOp::Checkpoint)? {
            WorkerReply::Checkpoint => Ok(()),
            other => unreachable!("the checkpoint request returned {other:?}"),
        }
    }
}

// ----------------------------------------------------------- the source

/// The worker-backed [`MediumSource`] (PP-B4 checkpoint 2): cloneable;
/// every handle it opens is a queue proxy — never an independent
/// provider connection. `alive` reports the shared health cell, so a
/// dead or poisoned worker fails every authoritative crossing
/// operation closed through the source gate.
#[derive(Clone)]
pub struct WorkerSource {
    tx: SyncSender<Job>,
    tier: SyncTier,
    health: Health,
    stats: WorkerStatsCell,
}

impl WorkerSource {
    /// (P3-L7, B13) The worker transport's observability surface —
    /// the queue-wait vs service-time split per job kind (see
    /// [`engine_persist::worker_stats`]): read-only derived state,
    /// never serialized, never a fingerprint input, session-scoped
    /// (a fresh worker after recovery resumes at defaults). The
    /// source-level accessor so the crossing/orchestration layer —
    /// which holds the cloneable source, not the handle — can read
    /// the same counters the rig's measurement captures.
    pub fn worker_stats(&self) -> WorkerStats {
        self.stats.snapshot()
    }
}

impl MediumSource for WorkerSource {
    type Medium = WorkerMedium;

    fn open_medium(&self) -> Result<WorkerMedium, MediumError> {
        Ok(WorkerMedium {
            tx: self.tx.clone(),
            tier: self.tier,
            health: self.health.clone(),
            stats: self.stats.clone(),
        })
    }

    fn alive(&self) -> bool {
        self.health.alive()
    }
}

// ------------------------------------------------------------- the handle

/// The campaign's single canonical I/O worker: the handle owns the
/// thread's join, its queue admission, its health cell, and the test
/// fault control (the latter only under the test-support feature).
/// Spawn opens the ONE provider connection (moved into the thread)
/// and reads the truthful [`SyncTier`] from it.
pub struct IoWorker {
    tx: Option<SyncSender<Job>>,
    health: Health,
    tier: SyncTier,
    #[cfg(feature = "test-support")]
    fault: WorkerFaultControl,
    handle: Option<JoinHandle<()>>,
    stats: WorkerStatsCell,
}

impl IoWorker {
    /// Spawns the worker over the campaign location with the
    /// provisional default queue capacity (the production entrance —
    /// no fault control exists in this shape).
    #[cfg(not(feature = "test-support"))]
    pub fn spawn(location: &StoreLocation) -> Result<Self, MediumError> {
        Self::spawn_inner(location, DEFAULT_QUEUE_CAPACITY)
    }

    /// Spawns the worker over the campaign location with the
    /// provisional default queue capacity, arming a fresh fault
    /// control (the test-support shape's default entrance —
    /// behaviorally identical to the production spawn with no fault
    /// set).
    #[cfg(feature = "test-support")]
    pub fn spawn(location: &StoreLocation) -> Result<Self, MediumError> {
        Self::spawn_inner(location, DEFAULT_QUEUE_CAPACITY, WorkerFaultControl::new())
    }

    /// The fault-controlled spawn (test-only surface — the
    /// test-support feature; the production build carries neither the
    /// machinery nor this entrance).
    #[cfg(feature = "test-support")]
    #[doc(hidden)]
    pub fn spawn_with_faults(
        location: &StoreLocation,
        capacity: usize,
        fault: WorkerFaultControl,
    ) -> Result<Self, MediumError> {
        Self::spawn_inner(location, capacity, fault)
    }

    /// The one spawn body (both entrances delegate here; the fault
    /// cell threads through only under test-support).
    fn spawn_inner(
        location: &StoreLocation,
        capacity: usize,
        #[cfg(feature = "test-support")] fault: WorkerFaultControl,
    ) -> Result<Self, MediumError> {
        // The ONE provider connection — opened here, moved into the thread;
        // the proxies never open another.
        let store = SessionStore::open(location)?;
        let tier = store.durability_tier();
        let (tx, rx) = sync_channel(capacity);
        let cell = Arc::new(AtomicU8::new(HEALTH_ALIVE));
        // (P3-L7) The one per-session stats cell — cloned into the
        // sources, the proxies, and every admitted job (the worker
        // thread is the only recorder).
        let stats = WorkerStatsCell::new();
        let handle = thread::Builder::new()
            .name("canonical-io-worker".to_owned())
            .spawn({
                let health = Health(cell.clone());
                #[cfg(feature = "test-support")]
                let fault = fault.clone();
                move || {
                    #[cfg(feature = "test-support")]
                    {
                        worker_loop(rx, store, health, fault)
                    }
                    #[cfg(not(feature = "test-support"))]
                    {
                        worker_loop(rx, store, health)
                    }
                }
            })
            .map_err(|error| MediumError::Io {
                op: "io-worker spawn",
                path: location.display_path(),
                source: error,
            })?;
        Ok(IoWorker {
            tx: Some(tx),
            health: Health(cell),
            tier,
            #[cfg(feature = "test-support")]
            fault,
            handle: Some(handle),
            stats,
        })
    }

    /// The worker-backed source (cloneable; each `open_medium` is a
    /// queue proxy to the one serialization point).
    pub fn source(&self) -> Result<WorkerSource, MediumError> {
        match &self.tx {
            Some(tx) => Ok(WorkerSource {
                tx: tx.clone(),
                tier: self.tier,
                health: self.health.clone(),
                stats: self.stats.clone(),
            }),
            None => Err(MediumError::WorkerUnavailable {
                detail: "the I/O worker is stopped".to_owned(),
            }),
        }
    }

    /// Whether the worker thread is alive — readable WITHOUT a
    /// blocking worker request (the shared health cell; any exit
    /// path, including a panic, flips it through the drop guard).
    pub fn healthy(&self) -> bool {
        self.health.alive()
    }

    /// The cached durability tier, read from the actual provider at
    /// spawn (truthful; never a round trip).
    pub fn tier(&self) -> SyncTier {
        self.tier
    }

    /// (P3-L7, B13) The worker transport's observability surface —
    /// the queue-wait vs service-time split per job kind (see
    /// [`engine_persist::worker_stats`], the
    /// `CommitPipeline::retention_stats` precedent for the class
    /// discipline): read-only derived state, never serialized,
    /// never a fingerprint input, and session-scoped — the counters
    /// start at defaults at spawn, so a fresh worker opened after
    /// recovery resumes at zeros (timings are never replayed). The
    /// rig's §4-workload-4 capture reads the [`std::fmt::Display`]
    /// form of this snapshot (the frozen `worker-transport/` lines).
    pub fn worker_stats(&self) -> WorkerStats {
        self.stats.snapshot()
    }

    /// POISON the session: mark the worker unusable for authoritative
    /// progression — every crossing operation refuses through the
    /// source's `alive` gate, journal-only deactivations included.
    /// Idempotent; the thread itself is unaffected (it drains
    /// harmlessly). Worker deaths flip the same cell automatically.
    pub fn poison(&self) {
        self.health.dead();
    }

    /// STOP: close this handle's admission (drops its queue sender).
    /// The worker exits once every other sender — the sources and
    /// proxies — is dropped; `join` waits for that exit.
    pub fn stop(&mut self) {
        self.tx = None;
    }

    /// JOIN: stop, then wait for the thread's exit (all sources and
    /// proxies must already be dropped). A panicked worker surfaces as
    /// the typed unavailable error.
    pub fn join(mut self) -> Result<(), MediumError> {
        self.stop();
        match self.handle.take() {
            Some(handle) => handle.join().map_err(|_| MediumError::WorkerUnavailable {
                detail: "the I/O worker thread panicked".to_owned(),
            }),
            None => Ok(()),
        }
    }

    /// Test-only: submit one raw job and receive its reply receiver
    /// (the abandoned-receiver and queue-saturation evidence; also the
    /// fixture's foreign-writer path).
    #[doc(hidden)]
    pub fn submit_probe(
        &self,
        op: MediumOp,
    ) -> Result<Receiver<Result<WorkerReply, MediumError>>, MediumError> {
        let (reply, slot) = completion_slot();
        match &self.tx {
            Some(tx) => tx
                .send(Job::admit(op, None, reply, self.stats.clone()))
                .map(|()| slot)
                .map_err(|_| MediumError::WorkerUnavailable {
                    detail: "the I/O worker's queue is closed (the worker exited)".to_owned(),
                }),
            None => Err(MediumError::WorkerUnavailable {
                detail: "the I/O worker is stopped".to_owned(),
            }),
        }
    }

    /// The OPTIONAL-operation admission (PP-B4 checkpoint 3): a
    /// health-checked NONBLOCKING try-send — a full or unavailable
    /// queue returns the typed refusal WITHOUT any canonical action
    /// (nothing was admitted, nothing appended). The cancellation
    /// token is checked once by the worker before execution starts.
    pub fn try_submit(
        &self,
        op: MediumOp,
        cancel: Option<Arc<AtomicBool>>,
    ) -> Result<Receiver<Result<WorkerReply, MediumError>>, TrySubmitError> {
        if !self.healthy() {
            return Err(TrySubmitError::Unavailable);
        }
        let (reply, slot) = completion_slot();
        let job = Job::admit(op, cancel, reply, self.stats.clone());
        match &self.tx {
            Some(tx) => match tx.try_send(job) {
                Ok(()) => Ok(slot),
                Err(TrySendError::Full(_)) => Err(TrySubmitError::QueueFull),
                Err(TrySendError::Disconnected(_)) => Err(TrySubmitError::Unavailable),
            },
            None => Err(TrySubmitError::Unavailable),
        }
    }

    /// The REQUIRED-operation admission (PP-B4 checkpoint 4): a
    /// health-checked BLOCKING send — required work WAITS for queue
    /// room (the worker keeps draining, so admission terminates) and
    /// is never dropped, unlike the optional `try_submit`. The
    /// maintenance FIFO barrier and the graceful close's final
    /// snapshot publication ride this path; a full queue is waited
    /// out, an unavailable worker the typed refusal. The job is
    /// never cancelable (no token).
    pub fn submit_required(
        &self,
        op: MediumOp,
    ) -> Result<Receiver<Result<WorkerReply, MediumError>>, MediumError> {
        if !self.healthy() {
            return Err(MediumError::WorkerUnavailable {
                detail: "the I/O worker is unavailable (poisoned or exited) — required \
                         admission refused"
                    .to_owned(),
            });
        }
        let (reply, slot) = completion_slot();
        let job = Job::admit(op, None, reply, self.stats.clone());
        match &self.tx {
            Some(tx) => tx
                .send(job)
                .map(|()| slot)
                .map_err(|_| MediumError::WorkerUnavailable {
                    detail: "the I/O worker's queue is closed (the worker exited)".to_owned(),
                }),
            None => Err(MediumError::WorkerUnavailable {
                detail: "the I/O worker is stopped".to_owned(),
            }),
        }
    }

    /// Test-only: the per-instance fault control (the test-support
    /// feature; the production build carries neither the machinery
    /// nor this accessor).
    #[cfg(feature = "test-support")]
    #[doc(hidden)]
    pub fn fault_control(&self) -> WorkerFaultControl {
        self.fault.clone()
    }
}

/// (PERSIST-17's p17 follow-up lane, test-build-only) The
/// queue-proxy dispatch witness: the production commit path's
/// walked cores reach the lock-free object-read form through the
/// [`WorkerMedium`] proxy — the counting proxy (the same wrapper
/// the store-dispatch witness uses, over a REAL spawned worker)
/// must observe the walk issuing its object reads through the
/// unlocked form, never the locking one. RED at the pre-override
/// tree: the walk's object reads ride the queue as `ReadObject`
/// jobs (the provider's per-object locking form).
#[cfg(test)]
mod unlock_dispatch_tests {
    use super::IoWorker;
    use crate::store::unlock_dispatch_tests::{
        CountingProxy, census_founding, census_root, seed_campaign,
    };
    use crate::store::{MediumSource, StoreLocation};

    #[test]
    fn the_worker_proxy_dispatches_walk_object_reads_unlocked() {
        let root = census_root("worker");
        let worker = IoWorker::spawn(&StoreLocation::Directory(root.join("store"))).unwrap();
        // The seeding rides the queue itself — the production
        // publication shape (every append one admitted job).
        {
            let mut seeding = worker.source().unwrap().open_medium().unwrap();
            seed_campaign(&mut seeding, "p17-worker-census");
        }
        let expected_founding = census_founding("p17-worker-census").id();
        // A fresh queue-proxy handle (the crossing's per-operation
        // medium shape), wrapped by the counting proxy.
        let medium = worker.source().unwrap().open_medium().unwrap();
        let mut proxy = CountingProxy::over(medium);
        let founding = engine_persist::reclaim::founding_identity_medium(&mut proxy).unwrap();
        assert_eq!(
            founding, expected_founding,
            "the wrapped descent finds the chain's founding through the queue"
        );
        assert_eq!(
            proxy.locking_reads, 0,
            "the walk through the worker proxy issues ZERO locking-form \
             object reads — the production commit path reaches the lock-free \
             form through the queue transport"
        );
        assert_eq!(
            proxy.unlocked_reads, 4,
            "one unlocked object read per walked record (the founding plus \
             three regulars)"
        );
        drop(proxy);
        worker.join().unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }
}
