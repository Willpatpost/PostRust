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
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use engine_persist::{
    AppendOutcome, CanonicalMedium, Hash, MediumError, RevisionRecord, SqliteMedium, SyncTier,
};

use crate::crossing::save_session;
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

/// The counting source: wraps the real store location, counting how
/// many medium handles the recovery opens and how many records it
/// reads through the `CanonicalMedium` trait (the cold walks read
/// through the provider's internal statements, so this counter sees
/// exactly the derivation reads — the slope this lane flattens).
#[derive(Clone)]
struct CountingSource {
    location: StoreLocation,
    counts: Arc<Counts>,
}

impl MediumSource for CountingSource {
    type Medium = CountingMedium;

    fn open_medium(&self) -> Result<CountingMedium, MediumError> {
        self.counts.opens.fetch_add(1, Ordering::Relaxed);
        Ok(CountingMedium {
            inner: SessionStore::open(&self.location)?,
            counts: self.counts.clone(),
        })
    }

    /// The production path the battery measures: the wrapped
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
            },
            index,
        ))
    }
}

struct CountingMedium {
    inner: SessionStore,
    counts: Arc<Counts>,
}

impl CanonicalMedium for CountingMedium {
    fn head(&mut self) -> Result<Option<Hash>, MediumError> {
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
