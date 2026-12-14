//! FA-07X — the crossing recovery's K-slope batteries (the charter's
//! RED-first slope witness and its post-fix flatness proof).
//!
//! The measured context finding (FA-07's baseline, ratified in the
//! FA-07 decision's residual note): the crossing session recovery
//! owns 15 of the 16 per-record reads of a full fresh open
//! (54+16K records at K unrelated revisions) — the audit's
//! read-only cold walk, three more discarded medium opens, the
//! snapshot descent, two founding descents, two binding finds, and
//! the verifier's own walk, all re-deriving facts the first
//! mandatory cold walk already proved.
//!
//! The batteries measure through a counting `MediumSource` wrapping
//! the REAL SQLite store: the cold walks read through the medium's
//! INTERNAL statements (never the `CanonicalMedium` trait), so the
//! wrapper's `read_record` counter observes exactly the recovery's
//! DERIVATION reads — the per-unrelated-revision slope this lane
//! flattens — and its open counter observes how many medium handles
//! the recovery opens. The invariants protected:
//!
//! - ONE medium open per recovery (the mandatory indexed open — the
//!   write path's validation law, the FA-07 ruling's own accepted
//!   class; every additional open was a discarded re-walk of the
//!   same chain);
//! - the derivation reads beyond that one walk are a CONSTANT,
//!   never growing with unrelated history (the FA-07 anchor's
//!   flat-read law, applied to the crossing);
//! - the recovered session is byte-identical at every K (the
//!   same-authored-bytes law) — the recovered spine+director
//!   serialize to identical bytes whether 0 or 256 unrelated
//!   records sit on the chain.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use engine_core::Spine;
use engine_persist::checkpoint::{CheckpointMetadata, ReclaimedIndexEntry};
use engine_persist::{
    AppendOutcome, AuthorityMode, CanonicalMedium, ConfirmedBloom, ConfirmedLedgerDirectory, Hash,
    MediumError, PipelineError, RevisionRecord, SkipEntry, SqliteMedium, SyncTier,
};

use crate::crossing::TransitionError;
use crate::crossing::save_session;
use crate::npc::{NpcConfig, NpcWorld, install_initial_schedules};
use crate::region::{RegionConfig, RegionDirector};
use crate::store::{MediumSource, SessionStore, StoreLocation};

use super::SessionCrossing;

static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

fn scratch_root() -> PathBuf {
    let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
        "fa07x-slope-{}-{seq}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    root
}

/// Scratch cleanup is test mechanics only. Windows cannot unlink a
/// database another handle still has open, and even after every
/// owner has dropped, the OS/AV release can lag the final close.
/// Retry only that sharing violation, bounded; every other error and
/// an exhausted budget stay a hard failure.
fn remove_scratch_root(root: &Path) {
    #[cfg(windows)]
    {
        use std::time::{Duration, Instant};

        let started = Instant::now();
        let mut backoff = Duration::from_millis(10);
        loop {
            match std::fs::remove_dir_all(root) {
                Ok(()) => break,
                Err(error)
                    if error.raw_os_error() == Some(32)
                        && started.elapsed() < Duration::from_secs(2) =>
                {
                    std::thread::sleep(backoff);
                    backoff = (backoff * 2).min(Duration::from_millis(50));
                }
                Err(error) => panic!("remove scratch project {}: {error}", root.display()),
            }
        }
    }
    #[cfg(not(windows))]
    {
        if let Err(error) = std::fs::remove_dir_all(root) {
            panic!("remove scratch project {}: {error}", root.display());
        }
    }
}

/// journal.rs:312's pattern, verbatim in shape: unrelated-family
/// records appended directly to a closed project's chain.
fn append_unrelated_records(store: &Path, count: usize) {
    let mut medium = SqliteMedium::open_existing(store).unwrap();
    let mut head = medium
        .head()
        .unwrap()
        .expect("a created project has a head");
    for step in 0..count {
        let epoch = medium.read_record(&head).unwrap().epoch;
        let record = RevisionRecord::regular(head, epoch, 10_000 + step as u64)
            .with_idempotency_key(format!("postrust/test-history-noise/{step}").into_bytes());
        head = match medium.append(&record, &[], Some(head)).unwrap() {
            AppendOutcome::Accepted { id, .. } => id,
            other => panic!("the unrelated append must be accepted: {other:?}"),
        };
    }
}

/// The campaign name as the runtime's audit derives it (fixture
/// mechanics only — outside the counted source).
fn campaign_name_of(store: &Path) -> String {
    let audit = SqliteMedium::open_read_only(store).unwrap();
    let (_, _, name) = audit.campaign().expect("a created project is founded");
    name.to_owned()
}

// ------------------------------------------------ the counting source

/// The open/read counters one recovery run observes.
#[derive(Default)]
struct Counts {
    opens: AtomicU64,
    records: AtomicU64,
}

/// The review-remediation scripts (the verdict's finding witnesses):
/// one-shot mediums whose trait-level reads observe a simulated
/// reclaimed row, and whose head reads can publish a real append at
/// a chosen call (the journal-open window's drift injection).
#[derive(Default)]
struct Script {
    /// The record whose trait-level read refuses `MissingObject` —
    /// the simulated RECLAIMED row (the physical row exists; every
    /// reader through the `CanonicalMedium` trait — the walk's
    /// presence probe, the descents, the flat re-verification —
    /// observes it gone, exactly the reclaimed state).
    missing_record: Option<Hash>,
    /// Publish one unrelated append (through a side handle at the
    /// store path) IMMEDIATELY BEFORE the indexed `head()` call —
    /// the drift injection at a chosen point of the recovery's
    /// guard sequence.
    inject_before_head: Option<(usize, PathBuf)>,
    /// The head() calls observed so far.
    head_calls: usize,
}

impl Script {
    fn observe_head(&mut self) {
        self.head_calls += 1;
        if let Some((at, path)) = self.inject_before_head.clone()
            && at == self.head_calls
        {
            let mut side = SqliteMedium::open_existing(&path).unwrap();
            let head = side.head().unwrap().expect("the project has a head");
            let epoch = side.read_record(&head).unwrap().epoch;
            let record = RevisionRecord::regular(head, epoch, 90_000)
                .with_idempotency_key(b"fa07x/window-noise".to_vec());
            match side.append(&record, &[], Some(head)).unwrap() {
                AppendOutcome::Accepted { .. } => {}
                other => panic!("the window-noise append must be accepted: {other:?}"),
            }
        }
    }
}

/// The review batteries' scenario pair (the crossing battery's own
/// shape, zero ticks): the Lod-mode spine plus the director, for
/// publishing real session snapshots on hand-built chains.
fn scenario_pair() -> (Spine<NpcWorld>, RegionDirector) {
    let config = NpcConfig {
        region_lods_enabled: true,
        ..NpcConfig::default()
    };
    let mut spine = Spine::with_reservation(NpcWorld::new(config.clone()), 200, 60);
    install_initial_schedules(&mut spine, &config);
    let director = RegionDirector::new(RegionConfig::default()).unwrap();
    (spine, director)
}

/// The counting source: wraps the real store location, counting how
/// many medium handles the recovery opens and how many records it
/// reads through the `CanonicalMedium` trait (the cold walks read
/// through the provider's internal statements, so this counter sees
/// exactly the derivation reads — the slope this lane flattens).
/// The shared script carries the review batteries' one-shot
/// injections (the simulated reclaimed row; the window drift).
#[derive(Clone)]
struct CountingSource {
    location: StoreLocation,
    counts: Arc<Counts>,
    script: Arc<Mutex<Script>>,
}

impl CountingSource {
    fn plain(location: StoreLocation) -> Self {
        CountingSource {
            location,
            counts: Arc::new(Counts::default()),
            script: Arc::new(Mutex::new(Script::default())),
        }
    }

    fn open_counting(&self) -> Result<CountingMedium, MediumError> {
        self.counts.opens.fetch_add(1, Ordering::Relaxed);
        Ok(CountingMedium {
            inner: SessionStore::open(&self.location)?,
            counts: self.counts.clone(),
            script: self.script.clone(),
        })
    }
}

impl MediumSource for CountingSource {
    type Medium = CountingMedium;

    fn open_medium(&self) -> Result<CountingMedium, MediumError> {
        self.open_counting()
    }

    /// The production path the slope battery measures: the wrapped
    /// location's OWN override (the SQLite campaign database's
    /// ride-along — the index collected by the open's internal
    /// mandatory cold walk, never a second walk through the trait).
    /// The trait default (one opened medium plus one collecting walk
    /// through the medium's hash-verifying reads) remains the
    /// provider-generic form for sources without an internal walk.
    fn open_indexed(
        &self,
    ) -> Result<(CountingMedium, engine_persist::walk_index::WalkIndex), MediumError> {
        self.counts.opens.fetch_add(1, Ordering::Relaxed);
        let (medium, index) = MediumSource::open_indexed(&self.location)?;
        Ok((
            CountingMedium {
                inner: medium,
                counts: self.counts.clone(),
                script: self.script.clone(),
            },
            index,
        ))
    }
}

/// The default-walk source (the gap battery's fixture): the plain
/// counting source WITHOUT the SQLite ride-along override —
/// `open_indexed` is the TRAIT DEFAULT, so the index is collected by
/// ONE walk through the medium's own hash-verifying reads, where the
/// scripted simulated-reclaimed row IS observable (the
/// provider-generic production path — the local file medium and
/// every test source use exactly this form).
#[derive(Clone)]
struct DefaultWalkSource {
    inner: CountingSource,
}

impl MediumSource for DefaultWalkSource {
    type Medium = CountingMedium;

    fn open_medium(&self) -> Result<CountingMedium, MediumError> {
        self.inner.open_counting()
    }
}

struct CountingMedium {
    inner: SessionStore,
    counts: Arc<Counts>,
    script: Arc<Mutex<Script>>,
}

impl CanonicalMedium for CountingMedium {
    fn head(&mut self) -> Result<Option<Hash>, MediumError> {
        self.script.lock().unwrap().observe_head();
        self.inner.head()
    }

    fn append_admitted(
        &mut self,
        admitted: engine_persist::medium::AdmittedAppend,
        expected_parent: Option<Hash>,
    ) -> Result<AppendOutcome, MediumError> {
        self.inner.append_admitted(admitted, expected_parent)
    }

    fn read_record(&mut self, id: &Hash) -> Result<RevisionRecord, MediumError> {
        if self.script.lock().unwrap().missing_record == Some(*id) {
            return Err(MediumError::MissingObject { hash: *id });
        }
        self.counts.records.fetch_add(1, Ordering::Relaxed);
        self.inner.read_record(id)
    }

    fn read_object(&mut self, hash: &Hash) -> Result<Vec<u8>, MediumError> {
        self.inner.read_object(hash)
    }

    fn validate(&mut self) -> Result<engine_persist::ChainSummary, MediumError> {
        self.inner.validate()
    }

    fn reconcile_unknown(
        &mut self,
        candidate: &Hash,
    ) -> Result<engine_persist::Reconciliation, MediumError> {
        self.inner.reconcile_unknown(candidate)
    }

    fn durability_tier(&self) -> SyncTier {
        self.inner.durability_tier()
    }

    fn reclaim(
        &mut self,
        directive: &engine_persist::ReclaimDirective,
    ) -> Result<engine_persist::ReclaimOutcome, MediumError> {
        self.inner.reclaim(directive)
    }

    fn reclaim_pending(
        &mut self,
        directive: &engine_persist::ReclaimDirective,
    ) -> Result<bool, MediumError> {
        self.inner.reclaim_pending(directive)
    }

    fn checkpoint(&mut self) -> Result<(), MediumError> {
        self.inner.checkpoint()
    }

    fn begin_reclamation(
        &mut self,
        audit: &Hash,
        mk: &Hash,
        tick: u64,
    ) -> Result<engine_persist::reclaim::BeginPublicationOutcome, MediumError> {
        self.inner.begin_reclamation(audit, mk, tick)
    }

    fn verify_begin_authority(
        &mut self,
        audit: &Hash,
        mk: &Hash,
    ) -> Result<engine_persist::reclaim::BeginAuthority, MediumError> {
        self.inner.verify_begin_authority(audit, mk)
    }

    fn begin_reclamation_v2(
        &mut self,
        mk: &Hash,
        tick: u64,
    ) -> Result<engine_persist::reclaim::BeginPublicationOutcome, MediumError> {
        self.inner.begin_reclamation_v2(mk, tick)
    }

    fn verify_begin_authority_v2(
        &mut self,
        mk: &Hash,
    ) -> Result<engine_persist::reclaim::BeginAuthority, MediumError> {
        self.inner.verify_begin_authority_v2(mk)
    }

    fn observe_range_terminal_under_coordination(
        &mut self,
        expected: &engine_persist::range_completion::RangeCompletionContext,
        limits: &engine_persist::range_installation::RangeInstallationLimits,
    ) -> Result<engine_persist::range_installation::CoordinatedObservation, MediumError> {
        self.inner
            .observe_range_terminal_under_coordination(expected, limits)
    }
}

/// One measured recovery run over a closed project with `unrelated`
/// noise records on its chain: the counters and the recovered
/// session's serialized bytes.
struct Measured {
    opens: u64,
    records: u64,
    session_bytes: Vec<u8>,
}

/// THE HEAD-DRIFT FALLBACK LAW (the FA-07 anchor's theorem at every
/// serve): a stale index — built before a rogue append (the
/// journal-lock-bypass adversary class) carrying a NEWER session
/// snapshot — never serves stale facts. Every flat consumer's
/// head-drift guard degrades to its pre-index derivation, the
/// derivations read the CURRENT chain, and the recovery serves the
/// NEWEST snapshot — bit-identical to a fresh indexed recovery over
/// the same store (the indexed and fallback paths' equivalence,
/// bit-compared).
#[test]
fn fa07x_a_stale_index_drifts_to_the_walks_and_serves_the_newest_snapshot() {
    let root = scratch_root();
    let dir = root.join("project");
    let service = crate::app::ProjectService::create(&dir).unwrap();
    service.close().unwrap();
    append_unrelated_records(&dir.join("store.db"), 8);
    let name = campaign_name_of(&dir.join("store.db"));
    let store = dir.join("store.db");
    let location = StoreLocation::Database(store.clone());
    let source = CountingSource {
        location: location.clone(),
        counts: Arc::new(Counts::default()),
        script: Arc::new(Mutex::new(Script::default())),
    };
    // The stale pair: opened and indexed BEFORE the rogue append
    // (through the same counting source — the production override).
    let (medium, stale) = MediumSource::open_indexed(&source).unwrap();
    // The rogue append (the journal-lock bypass): a NEWER session
    // snapshot published directly on the chain above everything the
    // stale index walked — the recovered session's own state, one
    // deterministic tick further. (The first recovery's crossing —
    // and its journal sidecar lock — drops BEFORE the rogue append
    // and the measured recoveries.)
    let newer_bytes = {
        let (mut spine, director, _crossing) =
            SessionCrossing::recover_at(&source, &dir.join("journal.t1"), &name).unwrap();
        spine.run_tick();
        save_session(&spine, &director).unwrap()
    };
    let object = engine_persist::StoredObject::new(newer_bytes.clone()).unwrap();
    let mut rogue = SqliteMedium::open_existing(&store).unwrap();
    let head = rogue.head().unwrap().expect("the project has a head");
    let epoch = rogue.read_record(&head).unwrap().epoch;
    let record = RevisionRecord::regular(head, epoch, 0)
        .with_idempotency_key(object.hash().as_bytes().to_vec())
        .with_content_refs(vec![object.hash()]);
    match rogue
        .append(&record, std::slice::from_ref(&object), Some(head))
        .unwrap()
    {
        AppendOutcome::Accepted { .. } => {}
        other => panic!("the rogue snapshot append must be accepted: {other:?}"),
    }
    drop(rogue);
    // THE STALE RECOVERY: the pre-append index over the post-append
    // chain — every drift guard must fire, every fallback must run,
    // and the NEWEST snapshot must serve.
    let served = {
        let (recovered_spine, recovered_director, _crossing) = SessionCrossing::recover_at_over(
            &source,
            medium,
            &stale,
            &dir.join("journal.t1"),
            &name,
        )
        .expect("the drifted recovery succeeds through the fallbacks");
        save_session(&recovered_spine, &recovered_director).unwrap()
    };
    assert_eq!(
        served, newer_bytes,
        "the stale index never serves stale facts — the drift fallback \
         serves the rogue append's NEWER snapshot"
    );
    // The equivalence leg: a fresh indexed recovery over the same
    // store serves bit-identical bytes (the indexed path and the
    // forced-fallback path agree).
    let fresh = {
        let (fresh_spine, fresh_director, _crossing) =
            SessionCrossing::recover_at(&source, &dir.join("journal.t1"), &name).unwrap();
        save_session(&fresh_spine, &fresh_director).unwrap()
    };
    assert_eq!(
        served, fresh,
        "the indexed and fallback recoveries are bit-identical"
    );
    remove_scratch_root(&root);
}

fn measure_recovery_at_k(dir: &Path, unrelated: usize) -> Measured {
    append_unrelated_records(&dir.join("store.db"), unrelated);
    let name = campaign_name_of(&dir.join("store.db"));
    let counts = Arc::new(Counts::default());
    let source = CountingSource {
        location: StoreLocation::Database(dir.join("store.db")),
        counts: counts.clone(),
        script: Arc::new(Mutex::new(Script::default())),
    };
    let (spine, director, _crossing) =
        SessionCrossing::recover_at(&source, &dir.join("journal.t1"), &name)
            .expect("the recovery succeeds at every K");
    Measured {
        opens: counts.opens.load(Ordering::Relaxed),
        records: counts.records.load(Ordering::Relaxed),
        session_bytes: save_session(&spine, &director).expect("the recovered session serializes"),
    }
}

/// THE SLOPE WITNESS (RED at base, GREEN at the fix): the crossing
/// recovery opens exactly ONE medium (the mandatory indexed open —
/// the write path's validation law) and performs a CONSTANT number
/// of derivation reads through the trait beyond that walk, never
/// growing with unrelated history; the recovered session is
/// byte-identical at every K.
#[test]
fn fa07x_recovery_derivation_reads_are_flat_in_unrelated_history() {
    let mut measured = Vec::new();
    for unrelated in [0usize, 16, 256] {
        let root = scratch_root();
        let dir = root.join("project");
        let service = crate::app::ProjectService::create(&dir).unwrap();
        service.close().unwrap();
        measured.push(measure_recovery_at_k(&dir, unrelated));
        remove_scratch_root(&root);
    }
    let opens: Vec<u64> = measured.iter().map(|m| m.opens).collect();
    let reads: Vec<u64> = measured.iter().map(|m| m.records).collect();
    println!(
        "FA07X-MEASURED\topens={opens:?}\tderivation-reads={reads:?}\tsession-bytes={:?}",
        measured
            .iter()
            .map(|m| m.session_bytes.len())
            .collect::<Vec<usize>>()
    );
    assert!(
        opens.iter().all(|count| *count == 1),
        "the crossing recovery opens exactly ONE medium — the mandatory \
         indexed open; every additional open re-walked a chain the first \
         walk already proved (measured opens {opens:?} at K=0/16/256)"
    );
    assert!(
        reads.iter().all(|count| *count <= 16) && reads[1] == reads[2],
        "the crossing recovery's derivation reads beyond its one mandatory \
         walk are a CONSTANT bounded by the re-verified facts it serves, \
         never growing with unrelated history (measured {reads:?} at \
         K=0/16/256)"
    );
    let same = measured
        .iter()
        .map(|m| m.session_bytes.as_slice())
        .collect::<Vec<&[u8]>>()
        .windows(2)
        .all(|pair| pair[0] == pair[1]);
    assert!(
        same,
        "the recovered session is byte-identical at every K (lengths {:?})",
        measured
            .iter()
            .map(|m| m.session_bytes.len())
            .collect::<Vec<usize>>()
    );
}

// ------------------------------------------ the review-remediation witnesses
// (the verdict's four findings, RED-first at the pre-remediation
// head; each asserts the PRE-FIX recovery's own behavior — the
// refusal or the re-derivation the unguarded flat path skipped)

/// Verifies and appends one object-bearing record, returning its id.
fn append_with_object(
    medium: &mut SqliteMedium,
    parent: Hash,
    epoch: u64,
    tick: u64,
    object: &engine_persist::StoredObject,
    key: Vec<u8>,
) -> Hash {
    let record = RevisionRecord::regular(parent, epoch, tick)
        .with_idempotency_key(key)
        .with_content_refs(vec![object.hash()]);
    match medium
        .append(&record, std::slice::from_ref(object), Some(parent))
        .unwrap()
    {
        AppendOutcome::Accepted { id, .. } => id,
        other => panic!("the fixture append must be accepted: {other:?}"),
    }
}

/// FINDING 1 (HIGH) — the gapped chain: the walk crosses an
/// authenticated skip (the reclaimed range) while the pre-fix
/// descent follows RAW PARENTS and refuses. The indexed selection
/// must refuse EXACTLY where the parent-descent fallback refuses —
/// a session snapshot reached only THROUGH a gap is never served.
///
/// The fixture (a real chain, the default-walk source so the walk's
/// presence probe observes the simulated reclaimed row): founding →
/// S1 (a REAL session snapshot) → R1 (the record to reclaim) → MK
/// (the authenticated self-skip R1→S1). The scripted medium refuses
/// R1's trait-level reads — every walk, descent, and re-verification
/// through the medium observes the row gone, the reclaimed state.
#[test]
fn fa07x_the_indexed_snapshot_never_serves_below_a_reclaimed_gap() {
    let root = scratch_root();
    let dir = root.join("project");
    std::fs::create_dir(&dir).unwrap();
    let store = dir.join("store.db");
    let mut medium = SqliteMedium::open(&store).unwrap();
    let (spine, director) = scenario_pair();
    let snapshot =
        engine_persist::StoredObject::new(save_session(&spine, &director).unwrap()).unwrap();
    // founding → S1 (the session snapshot) → R1 (reclaimed) → MK.
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "gap-campaign", 0);
    medium.append(&founding, &[], None).unwrap();
    let s1 = append_with_object(
        &mut medium,
        founding.id(),
        0,
        1,
        &snapshot,
        snapshot.hash().as_bytes().to_vec(),
    );
    let r1 = {
        let record = RevisionRecord::regular(s1, 1, 2);
        match medium.append(&record, &[], Some(s1)).unwrap() {
            AppendOutcome::Accepted { id, .. } => id,
            other => panic!("the R1 append must be accepted: {other:?}"),
        }
    };
    let metadata = CheckpointMetadata::new(
        r1,
        s1,
        vec![SkipEntry::self_skip(s1)],
        vec![ReclaimedIndexEntry::new(None, r1, 2)],
        [7; 32],
        [9; 32],
    );
    let meta_object = engine_persist::StoredObject::new(metadata.canonical_bytes()).unwrap();
    let _mk = append_with_object(
        &mut medium,
        r1,
        2,
        3,
        &meta_object,
        b"fa07x/gap-mk".to_vec(),
    );
    drop(medium);
    // The scripted source: R1's trait-level reads refuse (the
    // reclaimed row), and the index is collected by the default
    // walk through the medium's own reads — where the gap is
    // observable.
    let source = DefaultWalkSource {
        inner: CountingSource::plain(StoreLocation::Database(store.clone())),
    };
    source.inner.script.lock().unwrap().missing_record = Some(r1);
    let error = match SessionCrossing::recover_at(&source, &dir.join("journal.t1"), "gap-campaign")
    {
        Err(error) => error,
        Ok(_) => panic!(
            "the gapped chain never serves the snapshot below the gap — the \
             recovery must refuse exactly where the parent-descent fallback \
             refuses (the pre-fix behavior: the descent's MissingObject at the \
             reclaimed R1)"
        ),
    };
    assert!(
        matches!(
            &error,
            TransitionError::JournalFailed(PipelineError::Medium(MediumError::MissingObject { hash }))
                if *hash == r1
        ),
        "the refusal is the descent's own MissingObject at the reclaimed R1 \
         (observed {error:?})"
    );
    remove_scratch_root(&root);
}

/// FINDING 2 (MEDIUM) — the multi-directory boundary record: the
/// verifier's own walk scans EVERY content reference of the
/// boundary record (the LAST directory wins; a CONFLICTING founding
/// refuses), while the indexed boundary scan broke at the FIRST
/// directory. A record referencing a matching directory AND a
/// conflicting one must refuse exactly as the walk does.
#[test]
fn fa07x_the_indexed_boundary_scan_refuses_a_conflicting_second_directory() {
    let root = scratch_root();
    let dir = root.join("project");
    std::fs::create_dir(&dir).unwrap();
    let store = dir.join("store.db");
    let mut medium = SqliteMedium::open(&store).unwrap();
    let (spine, director) = scenario_pair();
    let snapshot =
        engine_persist::StoredObject::new(save_session(&spine, &director).unwrap()).unwrap();
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "dirs-campaign", 0);
    medium.append(&founding, &[], None).unwrap();
    let s1 = append_with_object(
        &mut medium,
        founding.id(),
        0,
        1,
        &snapshot,
        snapshot.hash().as_bytes().to_vec(),
    );
    // The boundary record: a MATCHING directory (this campaign's own
    // founding) followed by a CONFLICTING one (a foreign founding) —
    // the walk's own scan refuses at the second.
    let matching = ConfirmedLedgerDirectory {
        founding: founding.id(),
        authority: AuthorityMode::Standalone,
        campaign_id: "dirs-campaign".to_owned(),
        cumulative: 0,
        previous: None,
        bloom: ConfirmedBloom::empty(),
        segments: Vec::new(),
    };
    let conflicting = ConfirmedLedgerDirectory {
        founding: Hash::from_bytes(&[3; 32]).unwrap(),
        authority: AuthorityMode::Standalone,
        campaign_id: "foreign-campaign".to_owned(),
        cumulative: 0,
        previous: None,
        bloom: ConfirmedBloom::empty(),
        segments: Vec::new(),
    };
    let matching_object =
        engine_persist::StoredObject::new(matching.canonical_bytes().unwrap()).unwrap();
    let conflicting_object =
        engine_persist::StoredObject::new(conflicting.canonical_bytes().unwrap()).unwrap();
    let record = RevisionRecord::regular(s1, 1, 2)
        .with_idempotency_key(b"fa07x/dirs-boundary".to_vec())
        .with_content_refs(vec![matching_object.hash(), conflicting_object.hash()]);
    medium
        .append(
            &record,
            &[matching_object.clone(), conflicting_object],
            Some(s1),
        )
        .unwrap();
    drop(medium);
    let source = CountingSource::plain(StoreLocation::Database(store));
    let error = match SessionCrossing::recover_at(&source, &dir.join("journal.t1"), "dirs-campaign")
    {
        Err(error) => error,
        Ok(_) => panic!(
            "a boundary record carrying a CONFLICTING second directory \
                 refuses exactly as the verifier's own walk does — the indexed \
                 scan must not stop at the first directory"
        ),
    };
    assert!(
        matches!(
            &error,
            TransitionError::JournalFailed(PipelineError::Medium(MediumError::Chain { rule }))
                if *rule == "confirmed-ledger/founding-mismatch"
        ),
        "the refusal is the walk's own conflicting-founding refusal \
         (observed {error:?})"
    );
    remove_scratch_root(&root);
}

/// FINDING 3 (MEDIUM) — the join-time head guard: the pre-fix join
/// re-derived the founding and the binding AT JOIN TIME (after the
/// journal open); the flat path derived them once at the probe. A
/// drift during the journal-open window (an unrelated append — the
/// only medium-observable edge of that window is the head read that
/// follows it) must re-derive both at the join, observable as the
/// derivation reads the recovery then performs.
#[test]
fn fa07x_a_drift_during_the_journal_open_window_rederives_at_the_join() {
    let root = scratch_root();
    let dir = root.join("project");
    let service = crate::app::ProjectService::create(&dir).unwrap();
    service.close().unwrap();
    append_unrelated_records(&dir.join("store.db"), 8);
    let name = campaign_name_of(&dir.join("store.db"));
    let source = CountingSource::plain(StoreLocation::Database(dir.join("store.db")));
    // The injection: publish one unrelated append immediately before
    // the head read that follows the journal open — the join-time
    // guard's own read in the guarded shape.
    source.script.lock().unwrap().inject_before_head = Some((4, dir.join("store.db")));
    // The crossing — and its sqlite connection and journal handle —
    // drops BEFORE the scratch cleanup (Windows cannot unlink a
    // database another handle holds; the FA-07 batteries' own
    // documented hazard).
    {
        let (_spine, _director, _crossing) =
            SessionCrossing::recover_at(&source, &dir.join("journal.t1"), &name)
                .expect("the drifted recovery succeeds through the re-derivation");
    }
    let reads = source.counts.records.load(Ordering::Relaxed);
    assert!(
        reads >= 30,
        "the drift during the journal-open window re-derives the join's \
         facts exactly as the pre-fix join did (the founding descent, the \
         binding find, and the pipeline's own walk — measured {reads} \
         derivation reads; the flat path reads 4)"
    );
    remove_scratch_root(&root);
}

/// FINDING 4 (LOW) — the founding drift fallback: a stale-unfounded
/// index over a chain founded SINCE the walk must re-derive the
/// founding (the pre-fix probe derived it from the CURRENT chain)
/// instead of refusing "unfounded" — the fail-closed shape the
/// unguarded index path produced.
#[test]
fn fa07x_a_stale_unfounded_index_over_a_since_founded_chain_rederives() {
    let root = scratch_root();
    let dir = root.join("project");
    std::fs::create_dir(&dir).unwrap();
    let store = dir.join("store.db");
    // The stale pair: opened and indexed over the EMPTY (unfounded)
    // database, before the campaign exists.
    {
        let _seed = SqliteMedium::open(&store).unwrap();
    }
    let source = CountingSource::plain(StoreLocation::Database(store.clone()));
    let (medium, stale) = MediumSource::open_indexed(&source).unwrap();
    assert!(stale.head.is_none() && stale.founding.is_none());
    // The campaign appears: a founding, a REAL session snapshot.
    let mut side = SqliteMedium::open_existing(&store).unwrap();
    let (spine, director) = scenario_pair();
    let snapshot =
        engine_persist::StoredObject::new(save_session(&spine, &director).unwrap()).unwrap();
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "drift-campaign", 0);
    side.append(&founding, &[], None).unwrap();
    append_with_object(
        &mut side,
        founding.id(),
        0,
        1,
        &snapshot,
        snapshot.hash().as_bytes().to_vec(),
    );
    drop(side);
    // THE STALE RECOVERY: the pre-fix behavior derives every fact
    // from the CURRENT chain and succeeds; the unguarded index path
    // refused "unfounded". (The crossing drops before the scratch
    // cleanup — Windows cannot unlink a database another handle
    // holds.)
    {
        let (_recovered_spine, _recovered_director, _crossing) = SessionCrossing::recover_at_over(
            &source,
            medium,
            &stale,
            &dir.join("journal.t1"),
            "drift-campaign",
        )
        .expect(
            "the stale-unfounded index re-derives the founding from the \
                 current chain — the pre-fix probe's own behavior",
        );
    }
    remove_scratch_root(&root);
}
