//! The PERSIST-17 follow-up lock census (the p17 lane, the
//! owner-ratified 2026-12-01 evening directive §2b): every walk
//! core this lane converts asserts here that its OBJECT reads take
//! HEAD.lock ZERO times — the census counter
//! [`crate::local::LOCKING_OBJECT_READS`] (thread-attributed,
//! counted, never timed) stays at zero across each scoped walk,
//! exactly as na18's `the_migration_copy_walk_takes_no_object_locks`
//! pins the migration's chain copy at the same counter. The battery
//! extends that witness pattern to this lane's converted cores: the
//! founding descent (reclaim/discovery), the survivor walk
//! (reclaim/execution), the recovery discovery through the
//! [`crate::reclaim::MediumReads`] adapter (the generic-medium
//! reader seam recovery_discovery's walks ride), the session-anchor
//! descent, the confirmed-ledger cold walks (residency), and — the
//! shape the engine-slice wrapper media land — a wrapper medium
//! whose `read_object_unlocked` is a pure one-line delegation
//! (the wrapper-dispatch witness: a wrapper that delegates reaches
//! the provider's lock-free form; one that does not keeps the
//! locking default).
//!
//! The battery also carries the READ_RECORD twin's measured record
//! (the audit named only the object-read shape): the walk cores'
//! record reads still route through the coordinated per-record
//! form, pinned as the documented current cost — the unlocked
//! record-read surface (a `read_record_unlocked` trait method plus
//! its walk-core call-site conversions) is the p17 FLAG for the
//! owner, never a forced conversion here; the census
//! [`crate::local::LOCKING_RECORD_READS`] is the measurement.

use std::path::{Path, PathBuf};

use engine_core::Encoder;

use crate::hash::Hash;
use crate::journal::TransactionId;
use crate::local::{LOCKING_OBJECT_READS, LOCKING_RECORD_READS, LocalFileMedium};
use crate::medium::{AppendOutcome, CanonicalMedium, MediumError, StoredObject};
use crate::record::{AuthorityMode, RevisionRecord};

use crate::consequence::ConsequenceId;
use crate::residency::{
    AuthoredConfirmedLedger, ColdLedger, ConfirmedBloom, ConfirmedLedgerDirectory,
    ConfirmedLedgerEntry, ConfirmedLedgerSegment, ConfirmedLedgerSegmentRef,
};

struct TestDir(PathBuf);

impl TestDir {
    fn new(label: &str) -> Self {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("p17-census-{label}-{}-{seq}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create test root");
        TestDir(path)
    }

    fn store(&self) -> PathBuf {
        self.0.join("store")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn object(index: u64) -> StoredObject {
    let mut enc = Encoder::new();
    enc.write_str("sektor7/engine-persist/census-test/1");
    enc.write_bytes(&index.to_le_bytes());
    StoredObject::new(enc.into_bytes()).unwrap()
}

fn founding_record(campaign: &str) -> RevisionRecord {
    RevisionRecord::founding(AuthorityMode::Standalone, campaign, 0)
        .with_idempotency_key(b"census-founding".to_vec())
        .with_content_refs(vec![object(0).hash()])
}

fn regular_record(parent: Hash, parent_epoch: u64, index: u64) -> RevisionRecord {
    RevisionRecord::regular(parent, parent_epoch, index)
        .with_idempotency_key(format!("census-record-{index}").into_bytes())
        .with_content_refs(vec![object(index).hash()])
}

fn append_accepted<M: CanonicalMedium>(
    medium: &mut M,
    record: &RevisionRecord,
    objects: &[StoredObject],
    expected: Option<Hash>,
) -> Hash {
    match medium.append(record, objects, expected).unwrap() {
        AppendOutcome::Accepted { id, .. } => id,
        other => panic!("the fixture append must be accepted, got {other:?}"),
    }
}

/// A plain chain (a founding plus `regulars` regular records, each
/// referencing its own content object) — the minimal store every
/// walked core in this battery opens over.
fn seeded_store(root: &Path, campaign: &str, regulars: u64) -> LocalFileMedium {
    let mut medium = LocalFileMedium::open(root).unwrap();
    let founding = founding_record(campaign);
    let mut head = append_accepted(&mut medium, &founding, &[object(0)], None);
    for (epoch, index) in (1..=regulars).enumerate() {
        let record = regular_record(head, epoch as u64, index);
        head = append_accepted(&mut medium, &record, &[object(index)], Some(head));
    }
    medium
}

fn reset_object_census() {
    LOCKING_OBJECT_READS.with(|count| count.set(0));
}

fn object_locks_taken() -> u64 {
    LOCKING_OBJECT_READS.with(|count| count.get())
}

/// The founding descent (reclaim/discovery's
/// `founding_identity_medium` — the crossing's production
/// commit-path shape): every record's first content object is read
/// for the checkpoint-metadata skip-table tracking, so at the
/// audited tree each step of the descent acquired HEAD.lock per
/// object.
#[test]
fn the_founding_descent_takes_no_object_locks() {
    let dir = TestDir::new("founding");
    let mut medium = seeded_store(&dir.store(), "census-founding", 3);
    reset_object_census();
    let founding = crate::reclaim::founding_identity_medium(&mut medium).unwrap();
    let locks = object_locks_taken();
    assert_eq!(
        founding,
        founding_record("census-founding").id(),
        "the descent finds the chain's founding"
    );
    assert_eq!(
        locks, 0,
        "the founding descent's object reads are lock-free — no per-object \
         HEAD.lock acquisition"
    );
}

/// The survivor walk (reclaim/execution's `survivor_objects` — the
/// completion verification's partition input, called by the
/// crossing's maintenance path): the per-record object buffer loads
/// each walked record's content objects through the medium's
/// object-read form.
#[test]
fn the_survivor_walk_takes_no_object_locks() {
    let dir = TestDir::new("survivor");
    let mut medium = seeded_store(&dir.store(), "census-survivor", 3);
    let exclusion = std::collections::BTreeSet::new();
    reset_object_census();
    let survivors = crate::reclaim::survivor_objects(&mut medium, &exclusion).unwrap();
    let locks = object_locks_taken();
    assert_eq!(
        survivors.len(),
        8,
        "every walked record plus every referenced content object (the founding \
         plus three regulars)"
    );
    assert_eq!(
        locks, 0,
        "the survivor walk's object reads are lock-free — no per-object \
         HEAD.lock acquisition"
    );
}

/// The recovery discovery through the generic-medium reader seam:
/// `discover_recovery_evidence` over [`crate::reclaim::MediumReads`]
/// (the adapter the recovery-side classification and the range
/// observation's discovery stage ride) reads every consulted
/// record's first content object for the domain peek — the adapter's
/// object arm is the converted site.
#[test]
fn the_recovery_discovery_takes_no_object_locks() {
    let dir = TestDir::new("discovery");
    let mut medium = seeded_store(&dir.store(), "census-discovery", 3);
    let head = medium.head().unwrap().unwrap();
    let mut reads = crate::reclaim::MediumReads::new(&mut medium);
    reset_object_census();
    let discovery = crate::recovery_discovery::discover_recovery_evidence(
        &mut reads,
        &head,
        &crate::recovery_discovery::DiscoveryLimits::default_limits(),
    )
    .unwrap();
    let locks = object_locks_taken();
    assert!(
        !discovery.records.is_empty(),
        "the discovery walked the chain's records"
    );
    assert_eq!(
        locks, 0,
        "the recovery discovery's object reads through the reader seam are \
         lock-free — no per-object HEAD.lock acquisition"
    );
}

/// The session-anchor descent (`latest_session_anchor` — the
/// rotation's authority derivation): every record's first content
/// object is read for the snapshot-family recognition. The fixture
/// chain carries no session snapshot (the walk's `Ok(None)` arm);
/// the per-record first-object read is the converted site either
/// way — the recognition read happens before any snapshot decoding.
#[test]
fn the_session_anchor_descent_takes_no_object_locks() {
    let dir = TestDir::new("anchor");
    let mut medium = seeded_store(&dir.store(), "census-anchor", 3);
    reset_object_census();
    let anchor = crate::session_anchor::latest_session_anchor(&mut medium).unwrap();
    let locks = object_locks_taken();
    assert!(anchor.is_none(), "the fixture chain carries no snapshot");
    assert_eq!(
        locks, 0,
        "the session-anchor descent's object reads are lock-free — no \
         per-object HEAD.lock acquisition"
    );
}

/// The WRAPPER-DISPATCH shape (the engine-slice media's form, the
/// production commit-path's only route to the lock-free reads): a
/// wrapper medium whose `read_object_unlocked` is a pure one-line
/// delegation to the provider. A walk driven through the wrapper
/// must reach the provider's lock-free form — the census at the
/// provider stays zero; a wrapper that FAILS to delegate (the
/// trait's default routes through the wrapper's locking
/// `read_object`) keeps the per-object lock, which is exactly the
/// teeth this witness's shape gives (remove the delegation → the
/// census counts again).
#[test]
fn the_wrapper_delegation_shape_reaches_the_lock_free_form() {
    let dir = TestDir::new("wrapper");
    let medium = seeded_store(&dir.store(), "census-wrapper", 3);
    let mut wrapper = DelegatingWrapper { inner: medium };
    reset_object_census();
    let founding = crate::reclaim::founding_identity_medium(&mut wrapper).unwrap();
    let locks = object_locks_taken();
    assert_eq!(
        founding,
        founding_record("census-wrapper").id(),
        "the wrapped descent finds the chain's founding"
    );
    assert_eq!(
        locks, 0,
        "the wrapper's one-line unlocked delegation reaches the provider's \
         lock-free form — no per-object HEAD.lock acquisition"
    );
}

/// The confirmed-ledger cold walks (residency — the eviction
/// boundary's cold evidence): the directory-chain row collection
/// (`collect_covered_rows` — the recovery restore's input) and the
/// authorship's write-once reuse arm (`author_confirmed_ledger`
/// with an empty delta — the interrupted-authorship retry's
/// verified standing publication) read the ledger's segment and
/// directory objects through the medium's object-read form.
#[test]
fn the_ledger_cold_walks_take_no_object_locks() {
    let dir = TestDir::new("ledger");
    let mut medium = seeded_store(&dir.store(), "census-ledger", 1);
    // The hand-built cold fixture: two ledger generations (a
    // directory chain) with one segment each, every object stored
    // on the chain by a boundary record naming all four — the
    // rotation's published shape, minimized to the walked objects.
    let row = ConfirmedLedgerEntry {
        id: ConsequenceId::new(1, 1, 1),
        transaction: TransactionId(Hash::ZERO),
        effect: Hash::ZERO,
        revision: Hash::ZERO,
        epoch: 1,
    };
    let segment_object = |row: &ConfirmedLedgerEntry| {
        let segment = ConfirmedLedgerSegment {
            entries: vec![row.clone()],
        };
        StoredObject::new(segment.canonical_bytes().unwrap()).unwrap()
    };
    let first_segment = segment_object(&row);
    let first_directory = ConfirmedLedgerDirectory {
        founding: founding_record("census-ledger").id(),
        authority: AuthorityMode::Standalone,
        campaign_id: "census-ledger".into(),
        cumulative: 1,
        previous: None,
        bloom: ConfirmedBloom::empty(),
        segments: vec![ConfirmedLedgerSegmentRef {
            hash: first_segment.hash(),
            entries: 1,
            first: row.id,
            last: row.id,
        }],
    };
    let first_directory_object =
        StoredObject::new(first_directory.canonical_bytes().unwrap()).unwrap();
    let second_segment = segment_object(&row);
    let second_directory = ConfirmedLedgerDirectory {
        founding: founding_record("census-ledger").id(),
        authority: AuthorityMode::Standalone,
        campaign_id: "census-ledger".into(),
        cumulative: 2,
        previous: Some(first_directory_object.hash()),
        bloom: ConfirmedBloom::empty(),
        segments: vec![ConfirmedLedgerSegmentRef {
            hash: second_segment.hash(),
            entries: 1,
            first: row.id,
            last: row.id,
        }],
    };
    let second_directory_object =
        StoredObject::new(second_directory.canonical_bytes().unwrap()).unwrap();
    let boundary_record = {
        let head = medium.head().unwrap().unwrap();
        let epoch = medium.read_record(&head).unwrap().epoch;
        RevisionRecord::regular(head, epoch, 7)
            .with_idempotency_key(b"census-ledger-boundary".to_vec())
            .with_content_refs(vec![
                second_directory_object.hash(),
                second_segment.hash(),
                first_directory_object.hash(),
                first_segment.hash(),
            ])
    };
    let expected_parent = medium.head().unwrap();
    let boundary = append_accepted(
        &mut medium,
        &boundary_record,
        &[
            second_directory_object.clone(),
            second_segment.clone(),
            first_directory_object.clone(),
            first_segment.clone(),
        ],
        expected_parent,
    );
    let cold = ColdLedger {
        boundary,
        directory_hash: second_directory_object.hash(),
        directory: second_directory,
    };
    // The recovery restore's row collection: both generations'
    // segments plus the previous directory object are read.
    reset_object_census();
    let rows = crate::residency::collect_covered_rows(&mut medium, Some(&cold)).unwrap();
    let collection_locks = object_locks_taken();
    assert_eq!(rows.len(), 2, "one row per generation's segment");
    assert_eq!(
        collection_locks, 0,
        "the ledger row collection's segment and directory reads are lock-free"
    );
    // The authorship's write-once reuse: the empty-delta retry reads
    // the installed boundary record and verifies the standing
    // directory object's bytes hash to its identity.
    reset_object_census();
    let delta = std::collections::BTreeMap::new();
    let authored = crate::residency::author_confirmed_ledger(
        &mut medium,
        &delta,
        Some(&cold),
        (
            founding_record("census-ledger").id(),
            AuthorityMode::Standalone,
            "census-ledger",
        ),
    )
    .unwrap();
    let reuse_locks = object_locks_taken();
    assert!(matches!(authored, Some(AuthoredConfirmedLedger { .. })));
    assert_eq!(
        reuse_locks, 0,
        "the authorship reuse arm's installed-directory read is lock-free"
    );
}

/// (The read_record twin's measured record — green by design; the
/// measurement IS the disposition, the PERSIST-15 precedent.) The
/// walk cores' RECORD reads still route through the coordinated
/// per-record form: `read_record` acquires and releases HEAD.lock
/// per record — the same per-call shape the audit named on
/// `read_object` and did not name here. This pin is the documented
/// current cost on a representative converted walk (the founding
/// descent over a founding plus three regulars: 4 stepped records,
/// each read once for the step plus once for the parent-present
/// probe EXCEPT the parentless founding — 4 + 3 = 7 coordinated
/// record reads; the OBJECT reads beside them are the lock-free
/// form this lane landed). The unlocked record-read surface is the
/// p17 flag for the owner: a `read_record_unlocked` trait method
/// (the na18 shape) plus its walk-core call-site conversions —
/// never a forced one-line conversion of the coordinated method
/// itself, whose lock IS its coordination contract for every
/// non-walk caller.
#[test]
fn the_walk_record_reads_still_take_the_coordinated_lock() {
    let dir = TestDir::new("record-twin");
    let mut medium = seeded_store(&dir.store(), "census-twin", 3);
    reset_object_census();
    LOCKING_RECORD_READS.with(|count| count.set(0));
    let founding = crate::reclaim::founding_identity_medium(&mut medium).unwrap();
    let record_locks = LOCKING_RECORD_READS.with(|count| count.get());
    let object_locks = object_locks_taken();
    assert_eq!(
        founding,
        founding_record("census-twin").id(),
        "the descent finds the chain's founding"
    );
    assert_eq!(
        record_locks, 7,
        "the twin's measured cost on this walk: one coordinated record read \
         per step plus one per parent-present probe, except the parentless \
         founding (4 records, 4 + 3)"
    );
    assert_eq!(
        object_locks, 0,
        "the object reads beside them are the lock-free form this lane landed"
    );
}

/// The wrapper-dispatch shape under test: EVERY operation delegates
/// to the provider; `read_object_unlocked` is the one-line
/// delegation the engine-slice wrapper media land (the default
/// would route through this wrapper's locking `read_object`).
struct DelegatingWrapper {
    inner: LocalFileMedium,
}

impl CanonicalMedium for DelegatingWrapper {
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
        self.inner.read_object(hash)
    }

    /// The WRAPPER SHAPE the engine-slice media land: the pure
    /// one-line delegation to the provider's lock-free form (the
    /// wrapper holds no coordination of its own; the unlocked
    /// form's legality is the caller's — the walk cores'
    /// single-writer discipline — and the provider's override).
    fn read_object_unlocked(&mut self, hash: &Hash) -> Result<Vec<u8>, MediumError> {
        self.inner.read_object_unlocked(hash)
    }

    fn validate(&mut self) -> Result<crate::medium::ChainSummary, MediumError> {
        self.inner.validate()
    }

    fn reconcile_unknown(
        &mut self,
        candidate: &Hash,
    ) -> Result<crate::medium::Reconciliation, MediumError> {
        self.inner.reconcile_unknown(candidate)
    }

    fn durability_tier(&self) -> crate::medium::SyncTier {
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
