//! PERSIST-03 — the snapshot-frontier battery (the project-review
//! persistence package P4): the red witnesses for the audit's two
//! costs (the per-capture whole-journal reparse, and the quadratic
//! retained completion-ID payload), the publication-scale
//! measurement, and — after the fix — the differential oracle
//! proving the live-journal frontier's captured membership EQUALS
//! the existing full scan across cancel, rotation, stale submit,
//! lost worker reply, and close, plus the settled-completion
//! acknowledgement contract.
//!
//! The witnesses deliberately assert the DESIRED properties (they
//! are red on the pre-fix tree, green on the fixed one); the
//! measurement test records capture latency, journal bytes
//! classified, and retained frontier bytes at matched workloads —
//! run with `-- --nocapture` to capture the numbers.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Instant;

use engine_core::{LodLevel, PresenceSample, Spine};
use engine_persist::{
    AuthorityMode, CancellationReason, CanonicalMedium, RevisionRecord, T1Journal, TransactionId,
    active_journal_path,
};
use engine_slice::npc::{NpcConfig, NpcWorld, install_initial_schedules};
use engine_slice::orchestration::{OrchestratedSession, PublicationOutcome};
// (dec2 F-31) The completion-vocabulary names reach only the
// fault-arming tests below; test-support only.
#[cfg(feature = "test-support")]
use engine_slice::orchestration::{CompletionAck, CompletionDisposition};
use engine_slice::region::{RegionConfig, RegionDirector};
use engine_slice::store::{SessionStore, StoreLocation};
// (dec2 F-31, the CD-03 test-support feature — the crash-test-seams
// precedent applied to the worker's fault-control machinery) The
// fault vocabulary is compile-time isolated under test-support; the
// arming tests below carry the matching cfg, so the feature-enabled
// shards run them exactly as before (the default build compiles
// them out).
#[cfg(feature = "test-support")]
use engine_slice::worker::WorkerFault;

mod common;

// ------------------------------------------------------------- fixtures

/// A temporary campaign directory (the established suite pattern).
struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let path = common::temp_root(&format!("s7-pp-b4-frontiers-{name}"));
        TestDir(path)
    }

    fn store(&self) -> PathBuf {
        self.0.join("store")
    }

    fn journal(&self) -> PathBuf {
        self.0.join("journal.t1")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The campaign location, FOUNDED pre-worker (the discipline).
fn found_location(dir: &TestDir) -> StoreLocation {
    let location = StoreLocation::Directory(dir.store());
    let mut store = SessionStore::open(&location).unwrap();
    if store.head().unwrap().is_none() {
        store
            .append(
                &RevisionRecord::founding(AuthorityMode::Standalone, "pp-b4-front", 0),
                &[],
                None,
            )
            .unwrap();
    }
    location
}

fn near_region_4() -> PresenceSample {
    PresenceSample {
        position: (-100.0, 0.0),
        velocity: (0.0, 0.0),
    }
}

fn far_from_region_4() -> PresenceSample {
    PresenceSample {
        position: (100.0, 0.0),
        velocity: (0.0, 0.0),
    }
}

fn far_presence() -> [PresenceSample; 1] {
    [far_from_region_4()]
}

fn near_presence() -> [PresenceSample; 1] {
    [near_region_4()]
}

/// The B2 fixture: 150 ticks under the near presence — region 4 live
/// and accruing, the far regions dormant since tick 0.
fn scenario_pair(ticks: u64, presence: &PresenceSample) -> (Spine<NpcWorld>, RegionDirector) {
    let config = NpcConfig {
        region_lods_enabled: true,
        ..NpcConfig::default()
    };
    let mut spine = Spine::with_reservation(NpcWorld::new(config.clone()), 200, 60);
    install_initial_schedules(&mut spine, &config);
    let mut director = RegionDirector::new(RegionConfig::default()).unwrap();
    for _ in 0..ticks {
        director.apply(&mut spine, std::slice::from_ref(presence));
        spine.run_tick();
    }
    (spine, director)
}

fn orchestrated(dir: &TestDir) -> OrchestratedSession {
    let location = found_location(dir);
    let (spine, director) = scenario_pair(150, &near_region_4());
    let journal = T1Journal::open(dir.journal()).unwrap();
    OrchestratedSession::open(spine, director, &location, journal, "pp-b4-front").unwrap()
}

/// The instrumented journal-classification total (the PERSIST-03
/// measurement surface in engine-persist).
fn classified_bytes() -> u64 {
    engine_persist::journal::classified_bytes_total()
}

/// One accrual/deactivation cycle — at least one unique committed
/// journal transaction per cycle (the deactivation captures the
/// region's freshly accrued consequential signals). The 121-tick
/// live window is the calibrated accrual span: 125 NPCs stepping at
/// the Full-LOD activity period (6) each cross a 16-step milestone
/// threshold within it, so the deactivation is capture-bearing; the
/// deterministic LOD ramp occasionally lets a boundary journal extra
/// transactions (growth, never fewer — the witnesses assert against
/// the scan's own count, never a fixed multiplicity).
fn journal_one_unique_transaction(session: &mut OrchestratedSession) {
    for _ in 0..121 {
        session.tick(&near_presence()).unwrap();
    }
    session.tick(&far_presence()).unwrap();
    assert_eq!(session.region_level(4), LodLevel::Dormant);
}

/// One publication over the CURRENT state, waited to its accepted
/// completion (the autosave workload's unit).
fn publish_and_wait(session: &mut OrchestratedSession) {
    let handle = session
        .submit_publication(session.capture_snapshot().unwrap())
        .unwrap();
    match session.wait_publication(handle).unwrap() {
        PublicationOutcome::Accepted { .. } => {}
        other => panic!("the publication must accept: {other:?}"),
    }
}

// --------------------------------------------------- the PERSIST-03 witnesses

/// WITNESS (a) — the capture's journal-read work must not scale with
/// the journal's length: at a fixed live obligation profile, growing
/// committed history (8 then 16 unique transactions) must not change
/// the journal bytes a capture classifies. The instrument
/// (`engine_persist::journal::classified_bytes_total`) counts every
/// whole-journal classification; the pre-PERSIST-03 capture parsed
/// the entire active journal per capture, so both measurements read
/// the whole file (red); the live-journal frontier serves the capture
/// with zero classifications (green). The instrument is calibrated
/// in-test: one manual `scan_file` of a nonempty journal must move
/// it.
#[test]
fn capture_journal_reads_are_constant_in_journal_length() {
    let dir = TestDir::new("witness-capture-reads");
    let mut session = orchestrated(&dir);
    // The live obligations stay fixed: the committed transactions are
    // never confirmed, so the pending lane never grows beyond the
    // first cycle's — only the JOURNAL grows.
    journal_one_unique_transaction(&mut session);
    // INSTRUMENT CALIBRATION: the manual scan of a nonempty journal
    // registers its bytes.
    let journal_len = std::fs::metadata(dir.journal()).unwrap().len();
    let calibration_before = classified_bytes();
    let scan = T1Journal::scan_file(dir.journal()).unwrap();
    assert_eq!(scan.committed.len(), 1, "one transaction journaled");
    let calibration = classified_bytes() - calibration_before;
    assert!(
        calibration * 2 >= journal_len,
        "the instrument counts the scan: {calibration} classified bytes vs a \
         {journal_len}-byte journal"
    );
    // Grow the history through six accrual cycles, then measure one
    // capture's journal classifications.
    for _ in 0..5 {
        journal_one_unique_transaction(&mut session);
    }
    let scan_small = T1Journal::scan_file(dir.journal()).unwrap();
    assert!(scan_small.committed.len() >= 6, "the history grew past six");
    let before_small = classified_bytes();
    let capture_small = session.capture_snapshot().unwrap();
    let reads_small = classified_bytes() - before_small;
    assert_eq!(
        capture_small.journal_frontier().len(),
        scan_small.committed.len(),
        "the capture names the scan's exact committed count"
    );
    // Grow the history through another six cycles — a strictly longer
    // journal at the same live profile — and measure again.
    for _ in 0..6 {
        journal_one_unique_transaction(&mut session);
    }
    let scan_large = T1Journal::scan_file(dir.journal()).unwrap();
    assert!(
        scan_large.committed.len() > scan_small.committed.len(),
        "the journal length grew"
    );
    let before_large = classified_bytes();
    let capture_large = session.capture_snapshot().unwrap();
    let reads_large = classified_bytes() - before_large;
    assert_eq!(
        capture_large.journal_frontier().len(),
        scan_large.committed.len(),
        "the capture names the scan's exact committed count"
    );
    assert!(
        reads_small == 0 && reads_large == 0,
        "PERSIST-03 witness (a): the capture reparsed the whole journal per \
         capture — {reads_small} classified bytes at {} transactions, \
         {reads_large} at {} (the frontier must serve the capture with zero \
         classifications)",
        scan_small.committed.len(),
        scan_large.committed.len(),
    );
}

/// WITNESS (b) — the retained completion-frontier payload must grow
/// LINEARLY in publications, not quadratically: with every
/// successful publication capturing a strictly growing committed set
/// (at least one additional unique transaction per publication), the
/// pre-PERSIST-03 completion ledger retained a fresh full identity
/// set per completion (the n(n+1)/2 payload the audit derived —
/// 16,016,000 bytes of IDs at 1,000 publications); the shared
/// append-only segments make the retained bytes one O(1) handle per
/// record plus the segment once. Doubling the publications must
/// therefore less-than-triple the retained frontier bytes (linear ≈
/// 2.0x, quadratic ≈ 3.9x — the structural estimate follows the
/// CA-17 formula discipline, no RSS needed).
#[test]
fn retained_completion_frontiers_grow_linearly_not_quadratically() {
    let dir = TestDir::new("witness-retained-growth");
    let mut session = orchestrated(&dir);
    // 12 publications, each over at least one additional unique
    // transaction (the autosave workload's unit).
    for _ in 0..12 {
        journal_one_unique_transaction(&mut session);
        publish_and_wait(&mut session);
    }
    let scan_12 = T1Journal::scan_file(dir.journal()).unwrap();
    assert!(
        scan_12.committed.len() >= 12,
        "the workload's premise: the frontier grows with the publications"
    );
    let retained_at_12 = session.snapshot_frontier_retained_bytes();
    // 24 publications total — the same workload doubled.
    for _ in 0..12 {
        journal_one_unique_transaction(&mut session);
        publish_and_wait(&mut session);
    }
    let scan_24 = T1Journal::scan_file(dir.journal()).unwrap();
    assert!(
        scan_24.committed.len() > scan_12.committed.len(),
        "the workload's premise: the frontier keeps growing"
    );
    let retained_at_24 = session.snapshot_frontier_retained_bytes();
    eprintln!(
        "PERSIST-03 witness (b) measured: {retained_at_12} retained frontier \
         bytes at 12 publications -> {retained_at_24} at 24 ({} transactions)",
        scan_24.committed.len()
    );
    let ratio = retained_at_24 as f64 / retained_at_12.max(1) as f64;
    assert!(
        ratio < 3.0,
        "PERSIST-03 witness (b): the retained completion-frontier payload \
         grows ~quadratically — {retained_at_12} bytes at 12 publications \
         -> {retained_at_24} at 24 (ratio {ratio:.2}; linear growth stays \
         near 2.0)"
    );
}

// ------------------------------------------------------- the scale measurement

/// The publication-count scaling, measured INDEPENDENTLY of the
/// transaction count: a fixed four-transaction journal, then three
/// publication scales (8 / 32 / 128) driven by transition-free ticks
/// (the clock advances — fresh content identities — but no journal
/// transaction is added). Asserts the frontier does not grow with
/// publications and the per-capture journal classification is
/// constant across scales; RECORDS (eprintln, `-- --nocapture`) the
/// capture latency distribution, the classified journal bytes, and
/// the peak retained frontier bytes at each scale.
#[test]
fn publication_count_scales_independently_of_transaction_count() {
    let dir = TestDir::new("publication-scale");
    let mut session = orchestrated(&dir);
    // The fixed transaction count: four accrual cycles, then the
    // count is pinned by the scan (the publication scales must not
    // move it).
    for _ in 0..4 {
        journal_one_unique_transaction(&mut session);
    }
    let oracle: BTreeSet<TransactionId> = T1Journal::scan_file(dir.journal())
        .unwrap()
        .committed
        .iter()
        .map(|transaction| transaction.id)
        .collect();
    let fixed_count = oracle.len();
    assert!(
        fixed_count >= 4,
        "the transaction count is fixed at four cycles"
    );
    let mut per_capture_reads_at_first_scale: Option<u64> = None;
    for scale in [8usize, 32, 128] {
        let mut capture_durations = Vec::with_capacity(scale);
        let mut capture_reads = 0u64;
        let retained_before = session.snapshot_frontier_retained_bytes();
        for _ in 0..scale {
            // A transition-free far tick: region 4 stays dormant, the
            // clock advances, the serialized bytes change — a fresh
            // content identity with NO new journal transaction.
            session.tick(&far_presence()).unwrap();
            let start = Instant::now();
            let reads_before = classified_bytes();
            let capture = session.capture_snapshot().unwrap();
            capture_reads += classified_bytes() - reads_before;
            capture_durations.push(start.elapsed());
            assert_eq!(
                capture.journal_frontier().len(),
                fixed_count,
                "the frontier names the fixed transaction count at every scale"
            );
            let handle = session.submit_publication(capture).unwrap();
            match session.wait_publication(handle).unwrap() {
                PublicationOutcome::Accepted { .. } => {}
                other => panic!("scale {scale}: the publication must accept: {other:?}"),
            }
        }
        let reads = capture_reads;
        let retained_after = session.snapshot_frontier_retained_bytes();
        let per_capture_reads = reads / scale as u64;
        // The independence contract: the per-capture journal work does
        // not grow with the publication count — every scale's average
        // stays within 2x of the first scale's.
        match per_capture_reads_at_first_scale {
            None => per_capture_reads_at_first_scale = Some(per_capture_reads),
            Some(first) => assert!(
                per_capture_reads <= first.max(1) * 2,
                "scale {scale}: the per-capture journal classification grew \
                 with the publication count ({first} -> {per_capture_reads})"
            ),
        }
        capture_durations.sort();
        let median = capture_durations[capture_durations.len() / 2];
        let p90 = capture_durations[(capture_durations.len() * 9) / 10];
        eprintln!(
            "PERSIST-03 scale {scale:3} publications / {fixed_count} transactions: \
             capture median {:.3}ms p90 {:.3}ms | journal bytes classified \
             {reads} ({per_capture_reads}/capture) | retained frontier bytes \
             {retained_after} (peak; grew by {})",
            median.as_secs_f64() * 1000.0,
            p90.as_secs_f64() * 1000.0,
            retained_after - retained_before,
        );
    }
}

// ------------------------------------------- the differential oracle battery

/// The scan oracle over a journal path — the pre-PERSIST-03 capture's
/// exact membership source, kept as the reference the live-journal
/// frontier must EQUAL.
fn scan_oracle(path: &std::path::Path) -> BTreeSet<TransactionId> {
    T1Journal::scan_file(path)
        .unwrap()
        .committed
        .iter()
        .map(|transaction| transaction.id)
        .collect()
}

/// ORACLE — the canceled publication: a capture whose submission is
/// canceled before the job starts is a definite non-event (the
/// journal untouched by it), and the captured membership equals the
/// scan's exactly.
#[cfg(feature = "test-support")]
#[test]
fn oracle_membership_with_a_canceled_publication() {
    let dir = TestDir::new("oracle-cancel");
    let mut session = orchestrated(&dir);
    journal_one_unique_transaction(&mut session);
    let oracle = scan_oracle(&dir.journal());
    // The capture FIRST (its observed-head read routes through the
    // single worker — arming the park before it would park the
    // capture's own medium job; the established suite pattern arms
    // after the capture).
    let capture = session.capture_snapshot().unwrap();
    session.fault_control().set(WorkerFault::ParkNext);
    let handle = session.submit_publication(capture).unwrap();
    session.cancel_publication(handle);
    session.fault_control().release_park();
    assert!(matches!(
        session.wait_publication(handle).unwrap(),
        PublicationOutcome::Canceled { .. }
    ));
    assert_eq!(
        session
            .completion_record(handle)
            .unwrap()
            .journal_frontier
            .to_set(),
        oracle,
        "the canceled publication's retained frontier equals the scan"
    );
    assert_eq!(scan_oracle(&dir.journal()), oracle, "the journal stood");
}

/// ORACLE — the committed-then-canceled transaction: membership is
/// the committed set (the scan's exact treatment), so a durably
/// canceled transaction STAYS in the captured frontier.
#[test]
fn oracle_membership_keeps_committed_then_canceled_transactions() {
    let dir = TestDir::new("oracle-canceled-tx");
    let location = found_location(&dir);
    // Session one journals one deactivation transaction, then drops
    // (the journal's sidecar lock is session-scoped — the established
    // suite pattern).
    let mut first = orchestrated(&dir);
    journal_one_unique_transaction(&mut first);
    let committed = scan_oracle(&dir.journal());
    assert_eq!(committed.len(), 1);
    let canceled_id = committed.iter().next().copied().unwrap();
    drop(first);
    // The durable cancellation, recorded through the journal's own
    // public append (the crossing.rs canceled-recovery fixture's
    // proven shape).
    {
        let mut journal = T1Journal::open(dir.journal()).unwrap();
        journal
            .append_cancellation(
                canceled_id,
                CancellationReason::ApplicationPolicy,
                b"oracle",
            )
            .unwrap();
    }
    // Session two opens over the same campaign: the capture's
    // membership includes the canceled-committed identity, exactly
    // as the scan reads it.
    let (spine, director) = scenario_pair(150, &near_region_4());
    let journal = T1Journal::open(dir.journal()).unwrap();
    let session =
        OrchestratedSession::open(spine, director, &location, journal, "pp-b4-front").unwrap();
    let oracle = scan_oracle(&dir.journal());
    assert!(oracle.contains(&canceled_id));
    let capture = session.capture_snapshot().unwrap();
    assert_eq!(
        capture.journal_frontier(),
        oracle,
        "the canceled-committed transaction stays in the membership"
    );
}

/// ORACLE — the rotation: the frontier names the ACTIVE generation's
/// committed identities (never the retired root's), and a handle
/// retained across the rotation keeps materializing the OLD
/// generation's membership (the generation-lifetime agreement with
/// PERSIST-01: the decoded segment survives the flip; the retired
/// FILE's lifetime stays the reclamation protocol's).
#[test]
fn oracle_membership_after_rotation_keeps_retired_generations_available() {
    let dir = TestDir::new("oracle-rotation");
    let mut session = orchestrated(&dir);
    // The first transaction, driven to confirmed-materialized-SUBSUMED
    // (the fa fixture's proven recipe: the confirmation, the
    // reactivation that applies the captures, the accrual run, then
    // THE ANCHOR — the checkpoint's SK/MK — so the rotation's
    // verified-anchor retirement rule keeps it in the root).
    journal_one_unique_transaction(&mut session);
    assert!(matches!(
        session.commit_canonical().unwrap(),
        engine_persist::CommitOutcome::Confirmed(_)
    ));
    for _ in 0..6 {
        session.tick(&near_presence()).unwrap();
    }
    session
        .publish_checkpoint(10)
        .expect("the anchor checkpoint");
    // The pre-rotation capture, retained across the flip.
    let pre_rotation = session.capture_snapshot().unwrap();
    let pre_oracle = scan_oracle(&dir.journal());
    assert_eq!(pre_rotation.journal_frontier(), pre_oracle);
    // One more OUTSTANDING transaction, then the rotation (the
    // subsumed retires in the root; the outstanding re-anchors into
    // the new generation).
    journal_one_unique_transaction(&mut session);
    let rotation = session.rotate_journal().expect("the rotation completes");
    assert_eq!(
        active_journal_path(&dir.journal()).unwrap(),
        rotation.new_path
    );
    // The post-rotation capture equals the ACTIVE generation's scan —
    // never the root's.
    let capture = session.capture_snapshot().unwrap();
    let active_oracle = scan_oracle(&rotation.new_path);
    let root_oracle = scan_oracle(&dir.journal());
    assert_ne!(active_oracle, root_oracle, "the sets genuinely differ");
    assert_eq!(capture.journal_frontier(), active_oracle);
    assert_ne!(capture.journal_frontier(), root_oracle);
    // The retained pre-rotation handle still materializes the retired
    // generation's membership exactly (the old segment's decoded
    // evidence, alive through the handle — a passive witness that
    // never opens or retains the retired file).
    assert_eq!(pre_rotation.journal_frontier(), pre_oracle);
    assert_eq!(
        pre_rotation.journal_frontier_witness().journal_path(),
        dir.journal()
    );
    assert_ne!(
        capture.journal_frontier_witness().journal_path(),
        dir.journal(),
        "the new capture names the new generation"
    );
}

/// ORACLE — the stale submission: a capture over state X, then a
/// journal-growing transition, then the submission — the stale
/// rejection's RETAINED completion record carries X's membership (the
/// scan at capture time), and a fresh capture carries the grown
/// journal's.
#[test]
fn oracle_membership_on_a_stale_submission() {
    let dir = TestDir::new("oracle-stale");
    let mut session = orchestrated(&dir);
    journal_one_unique_transaction(&mut session);
    let stale_capture = session.capture_snapshot().unwrap();
    let oracle_at_capture = scan_oracle(&dir.journal());
    // The head-advancing, journal-growing transition.
    journal_one_unique_transaction(&mut session);
    let oracle_after = scan_oracle(&dir.journal());
    assert_ne!(oracle_at_capture, oracle_after);
    let handle = session.submit_publication(stale_capture).unwrap();
    match session.wait_publication(handle).unwrap() {
        PublicationOutcome::Stale { .. } => {}
        other => panic!("the stale capture must reject: {other:?}"),
    }
    // The stale completion's retained frontier is the CAPTURE-time
    // membership — immutable evidence, never the grown journal's.
    assert_eq!(
        session
            .completion_record(handle)
            .unwrap()
            .journal_frontier
            .to_set(),
        oracle_at_capture
    );
    // A fresh capture names the grown journal exactly.
    let fresh = session.capture_snapshot().unwrap();
    assert_eq!(fresh.journal_frontier(), oracle_after);
}

/// ORACLE — the lost worker reply: the Unknown disposition's retained
/// record carries the capture-time membership (the possibly executed
/// append was medium-side; the journal stood).
#[cfg(feature = "test-support")]
#[test]
fn oracle_membership_on_a_lost_worker_reply() {
    let dir = TestDir::new("oracle-lost-reply");
    let mut session = orchestrated(&dir);
    journal_one_unique_transaction(&mut session);
    session.fault_control().set(WorkerFault::LoseAppendReply);
    let handle = session
        .submit_publication(session.capture_snapshot().unwrap())
        .unwrap();
    match session.wait_publication(handle).unwrap() {
        PublicationOutcome::Unknown { .. } => {}
        other => panic!("the lost reply must report Unknown: {other:?}"),
    }
    assert_eq!(
        session
            .completion_record(handle)
            .unwrap()
            .journal_frontier
            .to_set(),
        scan_oracle(&dir.journal()),
        "the unknown completion's retained frontier equals the scan"
    );
}

/// ORACLE — the close: the graceful close's completion report carries
/// every record's capture-time membership (the close's own settlement
/// may grow the journal AFTER the captures — the retained handles are
/// the evidence of what each capture saw).
#[test]
fn oracle_membership_at_close() {
    let dir = TestDir::new("oracle-close");
    let mut session = orchestrated(&dir);
    journal_one_unique_transaction(&mut session);
    let capture = session.capture_snapshot().unwrap();
    let oracle_at_capture = scan_oracle(&dir.journal());
    assert_eq!(capture.journal_frontier(), oracle_at_capture);
    let handle_a = session.submit_publication(capture).unwrap();
    assert!(matches!(
        session.wait_publication(handle_a).unwrap(),
        PublicationOutcome::Accepted { .. }
    ));
    let report = session.close();
    assert!(
        report.failure.is_none(),
        "the close succeeds: {:?}",
        report.failure
    );
    let record = report
        .completions
        .iter()
        .find(|record| record.id == handle_a.id)
        .expect("the completion survived into the close report");
    assert_eq!(
        record.journal_frontier.to_set(),
        oracle_at_capture,
        "the close report's retained frontier equals the capture-time scan"
    );
}

// --------------------------------------------- the acknowledgement contract

/// The settled-completion acknowledgement: a definite disposition is
/// removable (and only once), an unresolved Unknown is RETAINED
/// through the maintenance reconciliation that resolves it (then
/// acknowledgeable as Reconciled), the bulk form removes exactly the
/// settled set, and the paging slice reads the surviving ledger.
#[cfg(feature = "test-support")]
#[test]
fn acknowledgement_bounds_settled_completions_and_retains_unknowns() {
    let dir = TestDir::new("acknowledgement");
    let mut session = orchestrated(&dir);
    // SETTLED (Accepted): removable exactly once.
    journal_one_unique_transaction(&mut session);
    let accepted = {
        let handle = session
            .submit_publication(session.capture_snapshot().unwrap())
            .unwrap();
        assert!(matches!(
            session.wait_publication(handle).unwrap(),
            PublicationOutcome::Accepted { .. }
        ));
        handle
    };
    assert_eq!(
        session.acknowledge_completion(accepted),
        CompletionAck::Removed
    );
    assert!(session.completion_record(accepted).is_none());
    assert_eq!(
        session.acknowledge_completion(accepted),
        CompletionAck::NotFound,
        "a second acknowledgement of the same record is NotFound"
    );
    // UNRESOLVED (Unknown): never removable — retained until the
    // maintenance reconciliation resolves it. (A transition-free far
    // tick first: the unknown's append EXECUTES under
    // LoseAppendReply, so its content identity must be fresh — the
    // already-published state's key would reject duplicate and
    // reconcile to a verified absence instead of an installation.)
    session.tick(&far_presence()).unwrap();
    session.fault_control().set(WorkerFault::LoseAppendReply);
    let unknown = session
        .submit_publication(session.capture_snapshot().unwrap())
        .unwrap();
    assert!(matches!(
        session.wait_publication(unknown).unwrap(),
        PublicationOutcome::Unknown { .. }
    ));
    assert_eq!(
        session.acknowledge_completion(unknown),
        CompletionAck::UnresolvedRetained,
        "the unresolved disposition is never removable"
    );
    assert!(session.completion_record(unknown).is_some());
    // The bulk form removes exactly the settled set (a
    // transition-free far tick between the publications keeps every
    // content identity fresh — the clock is serialized state).
    journal_one_unique_transaction(&mut session);
    for _ in 0..3 {
        session.tick(&far_presence()).unwrap();
        publish_and_wait(&mut session);
    }
    let before = session.completion_records().len();
    let removed = session.acknowledge_settled_completions();
    assert_eq!(
        removed,
        before - 1,
        "only the unknown survives the bulk ack"
    );
    assert_eq!(session.completion_records().len(), 1);
    assert_eq!(
        session.completion_records()[0].id,
        unknown.id,
        "the paged ledger reads the retained unknown"
    );
    // The maintenance compound's reconciliation resolves the unknown
    // against the canonical chain (the executed append IS installed —
    // the reply was lost after execution), making it acknowledgeable.
    session.publish_checkpoint(10).expect("the checkpoint");
    match &session.completion_record(unknown).unwrap().disposition {
        CompletionDisposition::Reconciled { installed, .. } => {
            assert!(*installed, "the lost-reply append was installed");
        }
        other => panic!("the reconciliation resolved the unknown: {other:?}"),
    }
    assert_eq!(
        session.acknowledge_completion(unknown),
        CompletionAck::Removed,
        "the reconciled disposition is acknowledgeable"
    );
    assert!(session.completion_records().is_empty());
}
