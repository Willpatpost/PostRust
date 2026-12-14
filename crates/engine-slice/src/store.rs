//! The PP-B1 provider-selection seam: the explicit store location and
//! the medium union that lets the REAL Stage 5 persistence and
//! recovery paths (the B3 pipeline, the B4/B5 crossing lifecycle) run
//! against either provider behind the unchanged `CanonicalMedium`
//! contract. **No silent selection ever occurs**: the existing
//! directory-based constructors keep the `LocalFileMedium` behavior
//! byte-identical; the SQLite provider is engaged only through the
//! explicit `StoreLocation::Database` form (or a caller that has
//! already migrated) — a fresh database is never silently opened when
//! an existing campaign should have been recovered or migrated (the
//! crossing's open/recover always read the location's actual head
//! first, and a SQLite database at a fresh path IS unfounded until the
//! crossing's founding append runs — the same first-open semantics as
//! the file medium).

use std::path::PathBuf;

#[cfg(feature = "sqlite")]
use engine_persist::SqliteMedium;
use engine_persist::{
    AppendOutcome, CanonicalMedium, ChainSummary, LocalFileMedium, MediumError, Reconciliation,
    RevisionRecord, SyncTier,
};

/// Where a campaign's canonical store lives — the explicit provider
/// selection (PP-B1's integration seam; the design's "an explicit
/// provider option").
#[derive(Debug, Clone)]
pub enum StoreLocation {
    /// The legacy file-backed store root (the `LocalFileMedium`
    /// layout: `HEAD`, `HEAD.lock`, `objects/`, `quarantine/`).
    Directory(PathBuf),
    /// The SQLite campaign database (one database per campaign, WAL +
    /// `synchronous=FULL` — the ratified D-PP-1 production provider).
    Database(PathBuf),
}

impl StoreLocation {
    /// The path's display form (diagnostics).
    pub fn display_path(&self) -> String {
        match self {
            StoreLocation::Directory(path) => path.display().to_string(),
            StoreLocation::Database(path) => path.display().to_string(),
        }
    }
}

/// The canonical-medium SOURCE — PP-B4 checkpoint 1's ownership seam:
/// what the crossing opens its per-operation medium handles FROM. The
/// legacy instantiation is the [`StoreLocation`] itself (fresh direct
/// provider handles — exactly the accepted behavior); a future
/// orchestrated instantiation supplies the single I/O worker's proxy
/// source, so every in-session canonical access — the snapshot
/// publications, the checkpoint SK/MK walks, the reclamation, the
/// rotation rebuild, and the lifecycle checkpoint — routes through
/// the one injected medium instead of reopening independent provider
/// handles. `Clone` because the crossing owns its source from a
/// borrowed constructor argument, exactly as it cloned the store
/// location before.
pub trait MediumSource: Clone {
    /// The medium type this source opens.
    type Medium: CanonicalMedium;

    /// Opens one per-operation medium handle. Each provider's own
    /// coordination is per-operation, so additional handles serialize
    /// safely alongside one another (the accepted discipline); the
    /// future worker instantiation's "handles" are queue proxies to
    /// the one serialization point.
    fn open_medium(&self) -> Result<Self::Medium, MediumError>;

    /// (FA-07X) Opens ONE medium together with the walk index of its
    /// own mandatory cold walk — the crossing recovery's flat
    /// entrance. The default composes the generic builder over any
    /// provider's handle (one opened medium plus ONE collecting walk
    /// through the medium's hash-verifying reads); a provider whose
    /// open already carries an internal cold walk overrides this to
    /// ride that walk (the SQLite campaign database — zero additional
    /// reads). The index is session memory only: nothing persisted,
    /// nothing forged, nothing trusted across processes.
    fn open_indexed(
        &self,
    ) -> Result<(Self::Medium, engine_persist::walk_index::WalkIndex), MediumError> {
        let mut medium = self.open_medium()?;
        let index = engine_persist::walk_index::collect_session_index(&mut medium)?;
        Ok((medium, index))
    }

    /// Whether the source's medium path is usable for AUTHORITATIVE
    /// progression (PP-B4 checkpoint 2's poison surface). The default
    /// is always true — a store location cannot die; the worker-backed
    /// source reports its shared health cell, so a dead or poisoned
    /// worker fails every authoritative crossing operation closed
    /// (journal-only deactivations included) until fresh recovery.
    fn alive(&self) -> bool {
        true
    }
}

impl MediumSource for StoreLocation {
    type Medium = SessionStore;

    fn open_medium(&self) -> Result<SessionStore, MediumError> {
        SessionStore::open(self)
    }

    /// (FA-07X) The SQLite override: the index rides the open's OWN
    /// mandatory cold walk (the FA-07 ruling's sanctioned validation
    /// law for every write-path open) — ONE walk, both products. The
    /// existing-only form preserves the read-only audit's
    /// missing-database refusal door exactly (the recovery's medium:
    /// a missing database refuses, never silently re-created — the
    /// create-if-absent `open_medium` stays the bootstrap's door).
    fn open_indexed(
        &self,
    ) -> Result<(SessionStore, engine_persist::walk_index::WalkIndex), MediumError> {
        match self {
            StoreLocation::Directory(root) => {
                let mut medium = LocalFileMedium::open(root.clone())?;
                let index = engine_persist::walk_index::collect_session_index(&mut medium)?;
                Ok((SessionStore::Local(medium), index))
            }
            StoreLocation::Database(path) => {
                #[cfg(feature = "sqlite")]
                {
                    let (medium, index) = SqliteMedium::open_existing_with_index(path.clone())?;
                    Ok((SessionStore::Sqlite(medium), index))
                }
                #[cfg(not(feature = "sqlite"))]
                {
                    Err(MediumError::SqliteNotBuilt {
                        detail: format!(
                            "the campaign location {} names the SQLite database \
                             provider, which this build excludes — rebuild with \
                             engine-persist's `sqlite` feature (the default); \
                             refusing, never a silent local downgrade",
                            path.display()
                        ),
                    })
                }
            }
        }
    }
}

/// The medium union: the `CanonicalMedium` contract over either
/// provider, by direct delegation. The pipeline and the crossing
/// operate on this type unchanged — the provider choice is made once,
/// at the location.
pub enum SessionStore {
    /// The reference implementation (the file medium).
    Local(LocalFileMedium),
    /// The production provider (PP-B1, the owner-ratified D-PP-1).
    /// (D-EE-10 item 4) Present only under the `sqlite` feature —
    /// DEFAULT ON; a --no-default-features build carries the local
    /// medium only.
    #[cfg(feature = "sqlite")]
    Sqlite(SqliteMedium),
}

impl SessionStore {
    /// Opens the store at the location (the provider selection is the
    /// location's shape — never inferred from content, never silent).
    /// (D-EE-10 item 4, the owner's fail-visible rule) A
    /// `StoreLocation::Database` selection in a build without the
    /// `sqlite` feature refuses with the typed
    /// [`MediumError::SqliteNotBuilt`] naming the missing feature —
    /// **NEVER a silent downgrade to the local file medium** (the
    /// weaker durability tier can never stand in for the transactional
    /// one the location demands).
    pub fn open(location: &StoreLocation) -> Result<Self, MediumError> {
        match location {
            StoreLocation::Directory(root) => {
                Ok(SessionStore::Local(LocalFileMedium::open(root.clone())?))
            }
            StoreLocation::Database(path) => {
                #[cfg(feature = "sqlite")]
                {
                    Ok(SessionStore::Sqlite(SqliteMedium::open(path.clone())?))
                }
                #[cfg(not(feature = "sqlite"))]
                {
                    Err(MediumError::SqliteNotBuilt {
                        detail: format!(
                            "the campaign location {} names the SQLite database \
                             provider, which this build excludes — rebuild with \
                             engine-persist's `sqlite` feature (the default); \
                             refusing, never a silent local downgrade",
                            path.display()
                        ),
                    })
                }
            }
        }
    }

    /// The location this store was opened from (the fresh-handle
    /// publications and the recovery re-open reuse it).
    pub fn location(&self) -> StoreLocation {
        match self {
            SessionStore::Local(medium) => StoreLocation::Directory(PathBuf::from(medium.root())),
            #[cfg(feature = "sqlite")]
            SessionStore::Sqlite(medium) => StoreLocation::Database(medium.db_path().to_path_buf()),
        }
    }

    /// The graceful lifecycle boundary: the ratified `TRUNCATE`
    /// checkpoint for the SQLite provider; a no-op for the file
    /// medium (its every publication already fsyncs by the nine-step
    /// contract). Failures are typed, never swallowed.
    pub fn checkpoint(&mut self) -> Result<(), MediumError> {
        match self {
            SessionStore::Local(_) => Ok(()),
            #[cfg(feature = "sqlite")]
            SessionStore::Sqlite(medium) => medium.checkpoint_truncate(),
        }
    }
}

impl CanonicalMedium for SessionStore {
    fn head(&mut self) -> Result<Option<engine_persist::Hash>, MediumError> {
        match self {
            SessionStore::Local(medium) => medium.head(),
            #[cfg(feature = "sqlite")]
            SessionStore::Sqlite(medium) => medium.head(),
        }
    }

    fn append_admitted(
        &mut self,
        admitted: engine_persist::medium::AdmittedAppend,
        expected_parent: Option<engine_persist::Hash>,
    ) -> Result<AppendOutcome, MediumError> {
        // The receipt's dispatch through the store: the value is
        // UNFORGEABLE (constructed only inside engine-persist after
        // its verification) — the forwarding is pure delegation.
        match self {
            SessionStore::Local(medium) => medium.append_admitted(admitted, expected_parent),
            #[cfg(feature = "sqlite")]
            SessionStore::Sqlite(medium) => medium.append_admitted(admitted, expected_parent),
        }
    }

    fn read_record(&mut self, id: &engine_persist::Hash) -> Result<RevisionRecord, MediumError> {
        match self {
            SessionStore::Local(medium) => medium.read_record(id),
            #[cfg(feature = "sqlite")]
            SessionStore::Sqlite(medium) => medium.read_record(id),
        }
    }

    fn read_object(&mut self, hash: &engine_persist::Hash) -> Result<Vec<u8>, MediumError> {
        match self {
            SessionStore::Local(medium) => medium.read_object(hash),
            #[cfg(feature = "sqlite")]
            SessionStore::Sqlite(medium) => medium.read_object(hash),
        }
    }

    /// (PERSIST-17, the p17 follow-up lane) The walk-core form's
    /// dispatch through the store: the pure delegation to the
    /// selected provider's `read_object_unlocked` — the production
    /// commit-path walks reach the lock-free form ONLY through this
    /// override (the trait's default would route them back through
    /// the locking `read_object`). The wrapper holds no coordination
    /// of its own; the unlocked form's legality is the caller's
    /// (the generic walk cores' single-writer discipline) and the
    /// provider's override (the local file medium's lock-free load;
    /// the SQLite provider's reads carry no per-object coordination,
    /// so its inherited default keeps exactly its behavior).
    fn read_object_unlocked(
        &mut self,
        hash: &engine_persist::Hash,
    ) -> Result<Vec<u8>, MediumError> {
        match self {
            SessionStore::Local(medium) => medium.read_object_unlocked(hash),
            #[cfg(feature = "sqlite")]
            SessionStore::Sqlite(medium) => medium.read_object_unlocked(hash),
        }
    }

    fn validate(&mut self) -> Result<ChainSummary, MediumError> {
        match self {
            SessionStore::Local(medium) => medium.validate(),
            #[cfg(feature = "sqlite")]
            SessionStore::Sqlite(medium) => medium.validate(),
        }
    }

    fn reconcile_unknown(
        &mut self,
        candidate: &engine_persist::Hash,
    ) -> Result<Reconciliation, MediumError> {
        match self {
            SessionStore::Local(medium) => medium.reconcile_unknown(candidate),
            #[cfg(feature = "sqlite")]
            SessionStore::Sqlite(medium) => medium.reconcile_unknown(candidate),
        }
    }

    fn durability_tier(&self) -> SyncTier {
        match self {
            SessionStore::Local(medium) => medium.durability_tier(),
            #[cfg(feature = "sqlite")]
            SessionStore::Sqlite(medium) => medium.durability_tier(),
        }
    }

    /// (V2-W, W3A) The union medium delegates to the selected
    /// provider — the SQLite-backed store reports the runtime
    /// `SQLITE_MAX_LENGTH`, the local-backed store the compile-time
    /// object bound.
    fn effective_object_byte_limit(&mut self) -> Result<u64, MediumError> {
        match self {
            SessionStore::Local(medium) => medium.effective_object_byte_limit(),
            #[cfg(feature = "sqlite")]
            SessionStore::Sqlite(medium) => medium.effective_object_byte_limit(),
        }
    }

    fn reclaim(
        &mut self,
        directive: &engine_persist::ReclaimDirective,
    ) -> Result<engine_persist::ReclaimOutcome, MediumError> {
        match self {
            SessionStore::Local(medium) => medium.reclaim(directive),
            #[cfg(feature = "sqlite")]
            SessionStore::Sqlite(medium) => medium.reclaim(directive),
        }
    }

    fn reclaim_pending(
        &mut self,
        directive: &engine_persist::ReclaimDirective,
    ) -> Result<bool, MediumError> {
        match self {
            SessionStore::Local(medium) => medium.reclaim_pending(directive),
            #[cfg(feature = "sqlite")]
            SessionStore::Sqlite(medium) => medium.reclaim_pending(directive),
        }
    }

    fn checkpoint(&mut self) -> Result<(), MediumError> {
        SessionStore::checkpoint(self)
    }

    fn begin_reclamation(
        &mut self,
        audit: &engine_persist::Hash,
        mk: &engine_persist::Hash,
        tick: u64,
    ) -> Result<engine_persist::reclaim::BeginPublicationOutcome, MediumError> {
        // (OC-C3 CP-1) The direct-source routing of the trusted
        // begin admission — the provider's own accepted
        // implementation, unchanged.
        match self {
            SessionStore::Local(medium) => medium.begin_reclamation(audit, mk, tick),
            #[cfg(feature = "sqlite")]
            SessionStore::Sqlite(medium) => medium.begin_reclamation(audit, mk, tick),
        }
    }

    fn begin_reclamation_v2(
        &mut self,
        mk: &engine_persist::Hash,
        tick: u64,
    ) -> Result<engine_persist::reclaim::BeginPublicationOutcome, MediumError> {
        // (V2X-CP2) The direct-source routing of the trusted V2
        // plan-bound begin admission — the provider's own
        // implementation, unchanged.
        match self {
            SessionStore::Local(medium) => medium.begin_reclamation_v2(mk, tick),
            #[cfg(feature = "sqlite")]
            SessionStore::Sqlite(medium) => medium.begin_reclamation_v2(mk, tick),
        }
    }

    fn verify_begin_authority_v2(
        &mut self,
        mk: &engine_persist::Hash,
    ) -> Result<engine_persist::reclaim::BeginAuthority, MediumError> {
        // (V2X-CP2) The direct-source routing of the retained-evidence
        // V2 begin authority.
        match self {
            SessionStore::Local(medium) => medium.verify_begin_authority_v2(mk),
            #[cfg(feature = "sqlite")]
            SessionStore::Sqlite(medium) => medium.verify_begin_authority_v2(mk),
        }
    }

    fn observe_range_terminal_under_coordination(
        &mut self,
        expected: &engine_persist::range_completion::RangeCompletionContext,
        limits: &engine_persist::range_installation::RangeInstallationLimits,
    ) -> Result<engine_persist::range_installation::CoordinatedObservation, MediumError> {
        // (V2X-CP3-B-P2A-C5b) The direct-source routing of the
        // provider-coordinated Range-terminal observation.
        match self {
            SessionStore::Local(medium) => {
                medium.observe_range_terminal_under_coordination(expected, limits)
            }
            #[cfg(feature = "sqlite")]
            SessionStore::Sqlite(medium) => {
                medium.observe_range_terminal_under_coordination(expected, limits)
            }
        }
    }

    fn verify_begin_authority(
        &mut self,
        audit: &engine_persist::Hash,
        mk: &engine_persist::Hash,
    ) -> Result<engine_persist::reclaim::BeginAuthority, MediumError> {
        // (OC-C3 CP-1) The direct-source routing of the
        // installed-begin durability authority.
        match self {
            SessionStore::Local(medium) => medium.verify_begin_authority(audit, mk),
            #[cfg(feature = "sqlite")]
            SessionStore::Sqlite(medium) => medium.verify_begin_authority(audit, mk),
        }
    }
}

#[cfg(all(test, not(feature = "sqlite")))]
mod store_selection_tests {
    use super::*;

    /// (D-EE-10 item 4, the owner's fail-visible rule) The
    /// local-only build's provider-selection refusal: a
    /// `StoreLocation::Database` selection FAILS VISIBLY with the
    /// typed [`MediumError::SqliteNotBuilt`] naming the missing
    /// `sqlite` feature — never a silent downgrade to the local
    /// file medium, never a fresh local store opened in its place.
    /// This test exists ONLY in the --no-default-features
    /// configuration (the CI local-only leg executes it by name);
    /// under the default feature set the SQLite arm is the code
    /// under test and the refusal is unreachable.
    #[test]
    fn store_selection_refuses_database_without_the_sqlite_feature() {
        let database = std::env::temp_dir().join("s7-ee10-sqlite-not-built-refusal.db");
        match SessionStore::open(&StoreLocation::Database(database.clone())) {
            Err(MediumError::SqliteNotBuilt { detail }) => {
                assert!(
                    detail.contains("sqlite"),
                    "the refusal names the missing feature: {detail}"
                );
                assert!(
                    detail.contains("local downgrade"),
                    "the refusal states the no-silent-downgrade rule: {detail}"
                );
                assert!(
                    detail.contains(&database.display().to_string()),
                    "the refusal names the refusing location: {detail}"
                );
                // The refusal is loud end-to-end: the Display form
                // names the feature too (the operator's fix).
                let shown = format!("{}", MediumError::SqliteNotBuilt { detail });
                assert!(shown.contains("`sqlite` feature is disabled"), "{shown}");
            }
            Ok(store) => panic!(
                "the database selection must refuse typed in a local-only build, \
                 never open or silently downgrade — a store opened at {}",
                store.location().display_path()
            ),
            Err(other) => panic!(
                "the refusal must be the typed SqliteNotBuilt, never another \
                 failure form: {other}"
            ),
        }
        // And nothing was opened: the typed refusal is the
        // fail-closed outcome (no store handle, no side effect).
        assert!(!database.exists());
    }
}

/// (PERSIST-17's p17 follow-up lane, test-build-only) The
/// wrapper-media dispatch witness's counting proxy: a medium that
/// wraps another and counts which object-read FORM the walked cores
/// issue — the locking `read_object` (the audit's per-object
/// HEAD.lock shape) versus `read_object_unlocked` (the walk-core
/// lock-free form). The proxy's own `read_object_unlocked` is the
/// WRAPPER SHAPE the engine-slice media land: a pure one-line
/// delegation to the wrapped medium's unlocked form. The
/// provider-side lock-freedom below that delegation is pinned
/// engine-persist-side (the cfg(test) census counter on
/// `LocalFileMedium` — not visible cross-crate); what this proxy
/// witnesses is the ROUTING: a walk driven through the wrapper
/// must issue its object reads through the unlocked form, never
/// the locking one.
#[cfg(test)]
pub(crate) mod unlock_dispatch_tests {
    use super::*;
    use engine_persist::medium::AdmittedAppend;
    use engine_persist::range_completion::RangeCompletionContext;
    use engine_persist::range_installation::{CoordinatedObservation, RangeInstallationLimits};
    use engine_persist::reclaim::{
        BeginAuthority, BeginPublicationOutcome, ReclaimDirective, ReclaimOutcome,
    };
    use engine_persist::{AuthorityMode, Hash, StoredObject};

    /// The counting wrapper (see the module doc): every operation
    /// delegates; the two object-read forms are counted.
    pub(crate) struct CountingProxy<M> {
        pub(crate) inner: M,
        pub(crate) locking_reads: u64,
        pub(crate) unlocked_reads: u64,
    }

    impl<M: CanonicalMedium> CountingProxy<M> {
        pub(crate) fn over(inner: M) -> Self {
            CountingProxy {
                inner,
                locking_reads: 0,
                unlocked_reads: 0,
            }
        }
    }

    impl<M: CanonicalMedium> CanonicalMedium for CountingProxy<M> {
        fn head(&mut self) -> Result<Option<Hash>, MediumError> {
            self.inner.head()
        }

        fn append_admitted(
            &mut self,
            admitted: AdmittedAppend,
            expected_parent: Option<Hash>,
        ) -> Result<AppendOutcome, MediumError> {
            self.inner.append_admitted(admitted, expected_parent)
        }

        fn read_record(&mut self, id: &Hash) -> Result<RevisionRecord, MediumError> {
            self.inner.read_record(id)
        }

        fn read_object(&mut self, hash: &Hash) -> Result<Vec<u8>, MediumError> {
            self.locking_reads += 1;
            self.inner.read_object(hash)
        }

        /// The WRAPPER SHAPE the engine-slice media land: the pure
        /// one-line delegation to the wrapped medium's lock-free
        /// form (the wrapper holds no coordination of its own).
        fn read_object_unlocked(&mut self, hash: &Hash) -> Result<Vec<u8>, MediumError> {
            self.unlocked_reads += 1;
            self.inner.read_object_unlocked(hash)
        }

        fn validate(&mut self) -> Result<ChainSummary, MediumError> {
            self.inner.validate()
        }

        fn reconcile_unknown(&mut self, candidate: &Hash) -> Result<Reconciliation, MediumError> {
            self.inner.reconcile_unknown(candidate)
        }

        fn durability_tier(&self) -> SyncTier {
            self.inner.durability_tier()
        }

        fn reclaim(&mut self, directive: &ReclaimDirective) -> Result<ReclaimOutcome, MediumError> {
            self.inner.reclaim(directive)
        }

        fn reclaim_pending(&mut self, directive: &ReclaimDirective) -> Result<bool, MediumError> {
            self.inner.reclaim_pending(directive)
        }

        fn begin_reclamation(
            &mut self,
            audit: &Hash,
            mk: &Hash,
            tick: u64,
        ) -> Result<BeginPublicationOutcome, MediumError> {
            self.inner.begin_reclamation(audit, mk, tick)
        }

        fn verify_begin_authority(
            &mut self,
            audit: &Hash,
            mk: &Hash,
        ) -> Result<BeginAuthority, MediumError> {
            self.inner.verify_begin_authority(audit, mk)
        }

        fn begin_reclamation_v2(
            &mut self,
            mk: &Hash,
            tick: u64,
        ) -> Result<BeginPublicationOutcome, MediumError> {
            self.inner.begin_reclamation_v2(mk, tick)
        }

        fn verify_begin_authority_v2(&mut self, mk: &Hash) -> Result<BeginAuthority, MediumError> {
            self.inner.verify_begin_authority_v2(mk)
        }

        fn observe_range_terminal_under_coordination(
            &mut self,
            expected: &RangeCompletionContext,
            limits: &RangeInstallationLimits,
        ) -> Result<CoordinatedObservation, MediumError> {
            self.inner
                .observe_range_terminal_under_coordination(expected, limits)
        }
    }

    /// One deterministic content object (the fixture payload).
    pub(crate) fn census_object(index: u64) -> StoredObject {
        let domain = format!("engine-persist/p17-census-{index}/1");
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(domain.len() as u64).to_le_bytes());
        bytes.extend_from_slice(domain.as_bytes());
        bytes.extend_from_slice(b"a deterministic payload");
        StoredObject::new(bytes).unwrap()
    }

    pub(crate) fn census_founding(campaign: &str) -> RevisionRecord {
        RevisionRecord::founding(AuthorityMode::Standalone, campaign, 0)
            .with_idempotency_key(b"p17-census-founding".to_vec())
            .with_content_refs(vec![census_object(0).hash()])
    }

    pub(crate) fn census_regular(parent: Hash, parent_epoch: u64, index: u64) -> RevisionRecord {
        RevisionRecord::regular(parent, parent_epoch, index)
            .with_idempotency_key(format!("p17-census-record-{index}").into_bytes())
            .with_content_refs(vec![census_object(index).hash()])
    }

    /// Seeds a store with a founding plus three regulars THROUGH the
    /// supplied medium (the wrapper's own publication surface — the
    /// production commit path's shape).
    pub(crate) fn seed_campaign<M: CanonicalMedium>(medium: &mut M, campaign: &str) -> Hash {
        let founding = census_founding(campaign);
        let mut head = match medium.append(&founding, &[census_object(0)], None).unwrap() {
            AppendOutcome::Accepted { id, .. } => id,
            other => panic!("the fixture founding must be accepted: {other:?}"),
        };
        for (epoch, index) in (1u64..=3).enumerate() {
            let record = census_regular(head, epoch as u64, index);
            head = match medium
                .append(&record, &[census_object(index)], Some(head))
                .unwrap()
            {
                AppendOutcome::Accepted { id, .. } => id,
                other => panic!("the fixture append must be accepted: {other:?}"),
            };
        }
        head
    }

    pub(crate) fn census_root(label: &str) -> PathBuf {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("p17-store-{label}-{}-{seq}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create the census store root");
        path
    }

    /// The store-dispatch witness: a walked core driven through the
    /// REAL [`SessionStore`] (the production commit-path medium)
    /// must issue its object reads through the unlocked form — the
    /// locking-form count at the wrapper boundary stays ZERO. RED
    /// at the pre-override tree: the walk's object reads route
    /// through `read_object` (the audit's per-object lock).
    #[test]
    fn the_store_dispatches_walk_object_reads_unlocked() {
        let root = census_root("store");
        let mut store = SessionStore::open(&StoreLocation::Directory(root.join("store"))).unwrap();
        seed_campaign(&mut store, "p17-store-census");
        let expected_founding = census_founding("p17-store-census").id();
        let mut proxy = CountingProxy::over(store);
        let founding = engine_persist::reclaim::founding_identity_medium(&mut proxy).unwrap();
        assert_eq!(
            founding, expected_founding,
            "the wrapped descent finds the chain's founding"
        );
        assert_eq!(
            proxy.locking_reads, 0,
            "the walk through the store dispatch issues ZERO locking-form \
             object reads — the production commit path reaches the lock-free \
             form through the wrapper"
        );
        assert_eq!(
            proxy.unlocked_reads, 4,
            "one unlocked object read per walked record (the founding plus \
             three regulars)"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
