//! PP-B1 §6.1's migration matrix: the happy path (copy, parity,
//! seal, activate, archive — the ChainSummary identical end to end),
//! the interruption points (an interrupted copy resumes from the
//! target's head; a post-seal interruption completes the activation
//! and the archive; a completed migration re-runs cleanly), the
//! fail-closed rules (a source that moved between the copy and the
//! cutover is refused at the raw recheck; a foreign target chain is
//! never merged; an unsafe directory layout is refused before
//! anything is touched; a restored older source is never merged),
//! and the seal's admission (new binaries refuse the archived
//! store) — plus the review corrective's migration-target lifecycle
//! (a pending target refuses the normal opens across the partial,
//! copy-complete, and sealed-unactivated states until the
//! transactional activation; standalone and activated databases
//! refuse the migration mode; the activation refuses a target
//! without the pending marker).

use std::path::{Path, PathBuf};

use engine_core::Encoder;

use crate::checkpoint::{CheckpointMetadata, ReclaimedIndexEntry, SkipEntry};
use crate::local::{HEAD_DOMAIN, HEAD_VERSION, LocalFileMedium, OBJECTS_DIR};
use crate::medium::{AppendOutcome, CanonicalMedium, MediumError, StoredObject, SyncTier};
use crate::migrate::{self, MigrationError};
use crate::reclaim::{
    ReclaimDirective, ReclaimUnit, ReclamationLedger, publish_reclamation_ledger,
};
use crate::record::{AuthorityMode, RevisionRecord};
use crate::sqlite::SqliteMedium;

struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "s7-pp-b1-migrate-{name}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&path).unwrap();
        TestDir(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A content object with a distinctive domain-tagged payload (the
/// index makes identities unique per record).
fn object(index: u64) -> StoredObject {
    let mut enc = Encoder::new();
    enc.write_str("sektor7/engine-persist/migration-test/1");
    enc.write_bytes(&index.to_le_bytes());
    StoredObject::new(enc.into_bytes()).unwrap()
}

fn founding_record(campaign: &str) -> RevisionRecord {
    RevisionRecord::founding(AuthorityMode::Standalone, campaign, 0)
        .with_idempotency_key(b"migration-founding".to_vec())
        .with_content_refs(vec![object(0).hash()])
}

fn regular_record(parent: crate::hash::Hash, parent_epoch: u64, index: u64) -> RevisionRecord {
    RevisionRecord::regular(parent, parent_epoch, index)
        .with_idempotency_key(format!("migration-record-{index}").into_bytes())
        .with_content_refs(vec![object(index).hash()])
}

fn append_accepted<M: CanonicalMedium>(
    medium: &mut M,
    record: &RevisionRecord,
    objects: &[StoredObject],
    expected: Option<crate::hash::Hash>,
) -> crate::hash::Hash {
    match medium.append(record, objects, expected).unwrap() {
        AppendOutcome::Accepted { id, .. } => id,
        other => panic!("the fixture append must be accepted, got {other:?}"),
    }
}

/// A legacy store with a founding plus `regulars` regular records,
/// each referencing its own content object.
fn legacy_store(root: &Path, campaign: &str, regulars: u64) -> LocalFileMedium {
    let mut medium = LocalFileMedium::open(root).unwrap();
    let founding = founding_record(campaign);
    let mut head = append_accepted(&mut medium, &founding, &[object(0)], None);
    for (epoch, index) in (1..=regulars).enumerate() {
        let record = regular_record(head, epoch as u64, index);
        head = append_accepted(&mut medium, &record, &[object(index)], Some(head));
    }
    medium
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to_child = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &to_child);
        } else {
            std::fs::copy(entry.path(), &to_child).unwrap();
        }
    }
}

#[test]
fn happy_path_migrates_seals_and_archives() {
    let dir = TestDir::new("happy");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let journal = dir.0.join("journal.t1");
    let mut legacy = legacy_store(&legacy_root, "happy-campaign", 3);
    let expected = legacy.validate().unwrap();
    drop(legacy);
    let report = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap();
    assert_eq!(report.copied, 4, "the founding plus three regulars");
    assert_eq!(report.target_summary, expected, "the ChainSummary parity");
    assert_eq!(
        report.source_summary.as_ref().unwrap(),
        &expected,
        "the report carries the validated source summary"
    );
    assert!(!report.resumed);
    let archive = report.archived_to.as_ref().unwrap();
    assert!(archive.is_dir());
    assert!(
        !legacy_root.exists(),
        "the legacy root moved out of the way"
    );
    assert!(
        archive.join("MIGRATED").is_file(),
        "the seal traveled with it"
    );
    // The seal's admission: a new binary refuses the archived store.
    assert!(matches!(
        LocalFileMedium::open(archive),
        Err(MediumError::Sealed { .. })
    ));
    // The target validates and the campaign identity carried over.
    let mut target = SqliteMedium::open(&target_db).unwrap();
    assert_eq!(target.validate().unwrap(), expected);
    assert_eq!(
        target.campaign().map(|(_, _, id)| id.to_owned()),
        Some("happy-campaign".to_owned())
    );
    // The checklist is the operator's own verification list — the
    // tool never claims gameplay eligibility.
    assert_eq!(report.operator_checklist().len(), 4);
}

#[test]
fn interrupted_copy_resumes_from_the_target_head() {
    let dir = TestDir::new("resume");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let journal = dir.0.join("journal.t1");
    let mut legacy = legacy_store(&legacy_root, "resume-campaign", 4);
    let expected = legacy.validate().unwrap();
    drop(legacy);
    // THE INTERRUPTED COPY: only the founding plus the first two
    // regulars made it into the target before the process died —
    // the target opened in MIGRATION MODE (the lifecycle's pending
    // marker written before the first append, so the partial state
    // can never be mistaken for a standalone campaign).
    let mut target = SqliteMedium::open_migration_target(&target_db).unwrap();
    let founding = founding_record("resume-campaign");
    let mut head = append_accepted(&mut target, &founding, &[object(0)], None);
    for (epoch, index) in (1..=2u64).enumerate() {
        let record = regular_record(head, epoch as u64, index);
        head = append_accepted(&mut target, &record, &[object(index)], Some(head));
    }
    drop(target);
    // THE RESUME: the migration detects the partial target by its
    // head, appends only the missing records, and completes the
    // cutover.
    let report = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap();
    assert_eq!(
        report.copied, 2,
        "only the two un-copied records are appended"
    );
    assert!(!report.resumed);
    assert_eq!(report.target_summary, expected);
    assert!(!legacy_root.exists());
    let mut target = SqliteMedium::open(&target_db).unwrap();
    assert_eq!(target.validate().unwrap(), expected);
}

#[test]
fn completed_migration_reruns_cleanly() {
    let dir = TestDir::new("rerun");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let journal = dir.0.join("journal.t1");
    let mut legacy = legacy_store(&legacy_root, "rerun-campaign", 2);
    let expected = legacy.validate().unwrap();
    drop(legacy);
    let first = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap();
    let archive = first.archived_to.clone().unwrap();
    // THE RE-RUN: the source is archived; the report says so and
    // touches nothing.
    let again = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap();
    assert!(again.resumed);
    assert_eq!(again.copied, 0);
    assert_eq!(again.archived_to, None, "the archive already happened");
    assert_eq!(again.target_summary, expected);
    assert!(archive.is_dir(), "the prior archive is untouched");
    assert!(!legacy_root.exists());
}

#[test]
fn post_seal_interruption_completes_activation_and_archive() {
    let dir = TestDir::new("post-seal");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let journal = dir.0.join("journal.t1");
    let mut legacy = legacy_store(&legacy_root, "post-seal-campaign", 3);
    let expected = legacy.validate().unwrap();
    let mut target = SqliteMedium::open_migration_target(&target_db).unwrap();
    let copied = migrate::copy_legacy_chain(&mut legacy, &mut target).unwrap();
    assert_eq!(copied.appended, 4);
    // The migration ran through the full cutover and died before the
    // archive: sealed, activated, still in place.
    migrate::cutover_seal_activate(&legacy_root, &copied.target_summary.head, &mut target).unwrap();
    drop(legacy);
    drop(target);
    assert!(legacy_root.join("MIGRATED").is_file());
    assert!(legacy_root.exists());
    // THE RESUME: the tombstone path — no source read, the activation
    // is idempotent, the archive completes.
    let report = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap();
    assert!(report.resumed);
    assert_eq!(report.copied, 0);
    assert!(report.archived_to.is_some());
    assert_eq!(report.target_summary, expected);
    assert!(!legacy_root.exists());
    assert!(matches!(
        LocalFileMedium::open(report.archived_to.as_ref().unwrap()),
        Err(MediumError::Sealed { .. })
    ));
}

#[test]
fn seal_without_activation_resumes_and_activates() {
    let dir = TestDir::new("seal-only");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let journal = dir.0.join("journal.t1");
    let mut legacy = legacy_store(&legacy_root, "seal-only-campaign", 3);
    let expected = legacy.validate().unwrap();
    let mut target = SqliteMedium::open_migration_target(&target_db).unwrap();
    let copied = migrate::copy_legacy_chain(&mut legacy, &mut target).unwrap();
    drop(legacy);
    drop(target);
    // THE SEALED/UNACTIVATED state: even with the tombstone on the
    // source, the unactivated target still refuses the normal opens
    // (the pending lifecycle — gameplay cannot proceed on it).
    assert!(matches!(
        SqliteMedium::open(&target_db),
        Err(MediumError::MigrationPending { .. })
    ));
    // THE CRASH between the seal and the activation: the tombstone
    // landed (encoded independently here — the wire format pinned),
    // the provenance row did not.
    let mut enc = Encoder::new();
    enc.write_str(migrate::MIGRATED_DOMAIN);
    enc.write_u32(1);
    enc.write_bytes(copied.target_summary.head.as_bytes());
    std::fs::write(legacy_root.join("MIGRATED"), enc.into_bytes()).unwrap();
    // THE RESUME: validate the target against the sealed head,
    // activate over the verified seal, archive.
    let report = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap();
    assert!(report.resumed);
    assert_eq!(report.copied, 0);
    assert_eq!(report.target_summary, expected);
    assert!(report.archived_to.is_some());
    // The ACTIVATED state: the pending marker left with the
    // activation — the normal opens work and the chain validates.
    let mut target = SqliteMedium::open(&target_db).unwrap();
    assert_eq!(target.validate().unwrap(), expected);
}

#[test]
fn source_moved_between_copy_and_cutover_fails_closed() {
    let dir = TestDir::new("divergence");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let mut legacy = legacy_store(&legacy_root, "divergence-campaign", 3);
    let expected = legacy.validate().unwrap();
    let mut target = SqliteMedium::open_migration_target(&target_db).unwrap();
    let copied = migrate::copy_legacy_chain(&mut legacy, &mut target).unwrap();
    drop(legacy);
    // A foreign session appends to the source AFTER the copy: the
    // source head moves (the migration's own validation is stale).
    let mut foreign = LocalFileMedium::open(&legacy_root).unwrap();
    let record = regular_record(expected.head, expected.height, 9);
    append_accepted(&mut foreign, &record, &[object(9)], Some(expected.head));
    drop(foreign);
    // THE CUTOVER: the raw recheck under the held lock refuses.
    let refusal =
        migrate::cutover_seal_activate(&legacy_root, &copied.target_summary.head, &mut target)
            .unwrap_err();
    assert!(matches!(refusal, MigrationError::Diverged { .. }));
    // Fail-closed: no tombstone (the source is still a live store),
    // the target intact at the copied state.
    assert!(!legacy_root.join("MIGRATED").is_file());
    let mut source = LocalFileMedium::open(&legacy_root).unwrap();
    assert_eq!(source.validate().unwrap().records, expected.records + 1);
    assert_eq!(target.validate().unwrap(), expected);
}

#[test]
fn foreign_target_chain_is_refused() {
    let dir = TestDir::new("foreign-target");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let journal = dir.0.join("journal.t1");
    let mut legacy = legacy_store(&legacy_root, "campaign-a", 3);
    let expected = legacy.validate().unwrap();
    drop(legacy);
    // The target was founded from a DIFFERENT campaign (a prior,
    // foreign use of the same path).
    let mut target = SqliteMedium::open(&target_db).unwrap();
    let founding_b = founding_record("campaign-b");
    append_accepted(&mut target, &founding_b, &[object(0)], None);
    drop(target);
    // Never hijacked, never merged: the standalone campaign is
    // refused at the migration-target lifecycle gate (the review
    // corrective) — the operator's foreign use of the path is left
    // intact for their own decision.
    let refusal = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap_err();
    assert!(matches!(
        refusal,
        MigrationError::Medium(MediumError::Sqlite {
            op: "open_migration_target",
            ..
        })
    ));
    let mut target = SqliteMedium::open(&target_db).unwrap();
    assert_eq!(
        target.validate().unwrap().records,
        1,
        "the foreign target holds only its own founding"
    );
    assert_eq!(target.validate().unwrap().campaign_id, "campaign-b");
    assert!(
        !legacy_root.join("MIGRATED").is_file(),
        "the source unsealed"
    );
    let _ = expected;
}

#[test]
fn unsafe_layouts_are_refused_before_anything_is_touched() {
    let dir = TestDir::new("layout");
    let legacy_root = dir.0.join("store");
    drop(legacy_store(&legacy_root, "layout-campaign", 1));
    // The database inside the legacy directory.
    let inside_db = legacy_root.join("nested").join("store.db");
    let journal = dir.0.join("journal.t1");
    assert!(matches!(
        migrate::migrate_local_to_sqlite(&legacy_root, &inside_db, &journal).unwrap_err(),
        MigrationError::Layout { .. }
    ));
    // The journal inside the legacy directory.
    let inside_journal = legacy_root.join("journal.t1");
    assert!(matches!(
        migrate::migrate_local_to_sqlite(&legacy_root, &dir.0.join("store.db"), &inside_journal)
            .unwrap_err(),
        MigrationError::Layout { .. }
    ));
    // The database and the journal are the same path.
    let same = dir.0.join("one-file");
    assert!(matches!(
        migrate::migrate_local_to_sqlite(&legacy_root, &same, &same).unwrap_err(),
        MigrationError::Layout { .. }
    ));
    // Nothing was touched: the source unsealed, no archive, no
    // database, no journal.
    assert!(!legacy_root.join("MIGRATED").is_file());
    assert!(legacy_root.is_dir());
    assert!(!dir.0.join("store.db").exists());
    assert!(!dir.0.join("one-file").exists());
    assert!(find_no_archive(&dir.0, "store"));
}

/// No sibling of `name` in `parent` carries the archive prefix.
fn find_no_archive(parent: &Path, name: &str) -> bool {
    let prefix = format!("{name}.migrated-");
    std::fs::read_dir(parent)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .all(|entry| !entry.file_name().to_string_lossy().starts_with(&prefix))
}

#[test]
fn unfounded_source_is_refused() {
    let dir = TestDir::new("unfounded");
    let legacy_root = dir.0.join("store");
    drop(LocalFileMedium::open(&legacy_root).unwrap());
    let refusal = migrate::migrate_local_to_sqlite(
        &legacy_root,
        &dir.0.join("store.db"),
        &dir.0.join("journal.t1"),
    )
    .unwrap_err();
    assert!(matches!(
        refusal,
        MigrationError::Medium(MediumError::Chain { rule: "unfounded" })
    ));
    assert!(!legacy_root.join("MIGRATED").is_file());
}

#[test]
fn restored_older_source_is_refused_never_merged() {
    let dir = TestDir::new("reappears");
    let legacy_root = dir.0.join("store");
    let backup = dir.0.join("store.backup");
    let target_db = dir.0.join("store.db");
    let journal = dir.0.join("journal.t1");
    let mut legacy = legacy_store(&legacy_root, "reappears-campaign", 3);
    // The operator's pre-migration backup (3 records, no tombstone).
    copy_dir(&legacy_root, &backup);
    let expected = legacy.validate().unwrap();
    drop(legacy);
    // The campaign grows to 5 records, then migrates.
    let mut legacy = LocalFileMedium::open(&legacy_root).unwrap();
    let mut head = expected.head;
    for (epoch, index) in (expected.height..).zip(4..=5u64) {
        let record = regular_record(head, epoch, index);
        head = append_accepted(&mut legacy, &record, &[object(index)], Some(head));
    }
    let grown = legacy.validate().unwrap();
    drop(legacy);
    migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap();
    // The operator restores the OLDER backup at the original path.
    std::fs::rename(&backup, &legacy_root).unwrap();
    // The refusal: the target is already an ACTIVATED migration —
    // never re-migrated in place (the lifecycle gate); the restored
    // older source requires the operator's own fresh decision (a
    // fresh target path, or the archive's manual reconciliation).
    let refusal = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap_err();
    assert!(matches!(
        refusal,
        MigrationError::Medium(MediumError::Sqlite {
            op: "open_migration_target",
            ..
        })
    ));
    // The target still holds the grown chain; the restored older
    // source is untouched (no second seal, no second archive).
    let mut target = SqliteMedium::open(&target_db).unwrap();
    assert_eq!(target.validate().unwrap(), grown);
    assert!(!legacy_root.join("MIGRATED").is_file());
    assert_eq!(
        LocalFileMedium::open(&legacy_root)
            .unwrap()
            .validate()
            .unwrap()
            .records,
        expected.records,
        "the restored older source stands untouched"
    );
}

#[test]
fn migration_target_lifecycle_refuses_gameplay_until_activation() {
    // THE REVIEW CORRECTIVE'S LIFECYCLE MATRIX: a migration target is
    // NOT a live campaign until its activation — every state short of
    // the activation refuses the normal opens (and therefore every
    // gameplay constructor above them).
    let dir = TestDir::new("lifecycle");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let journal = dir.0.join("journal.t1");
    let mut legacy = legacy_store(&legacy_root, "lifecycle-campaign", 3);
    let expected = legacy.validate().unwrap();
    drop(legacy);
    // PARTIAL COPY: the founding plus one regular reach the target,
    // the process dies.
    let mut target = SqliteMedium::open_migration_target(&target_db).unwrap();
    let founding = founding_record("lifecycle-campaign");
    let head = append_accepted(&mut target, &founding, &[object(0)], None);
    let record = regular_record(head, 0, 1);
    append_accepted(&mut target, &record, &[object(1)], Some(head));
    drop(target);
    assert!(matches!(
        SqliteMedium::open(&target_db),
        Err(MediumError::MigrationPending { .. })
    ));
    assert!(matches!(
        SqliteMedium::open_read_only(&target_db),
        Err(MediumError::MigrationPending { .. })
    ));
    // COPY COMPLETE, STILL UNACTIVATED: the resume finishes the copy;
    // without the cutover the target STILL refuses the normal opens.
    let mut legacy = LocalFileMedium::open(&legacy_root).unwrap();
    let mut target = SqliteMedium::open_migration_target(&target_db).unwrap();
    let copied = migrate::copy_legacy_chain(&mut legacy, &mut target).unwrap();
    assert_eq!(
        copied.appended, 2,
        "the resume appended only the missing records"
    );
    assert_eq!(copied.target_summary, expected);
    drop(legacy);
    drop(target);
    assert!(matches!(
        SqliteMedium::open(&target_db),
        Err(MediumError::MigrationPending { .. })
    ));
    // ACTIVATED: the cutover completes the lifecycle — the pending
    // marker leaves with the activation and the normal opens work.
    let mut target = SqliteMedium::open_migration_target(&target_db).unwrap();
    migrate::cutover_seal_activate(&legacy_root, &expected.head, &mut target).unwrap();
    drop(target);
    let mut activated = SqliteMedium::open(&target_db).unwrap();
    assert_eq!(activated.validate().unwrap(), expected);
    assert_eq!(
        activated.campaign().map(|(_, _, id)| id.to_owned()),
        Some("lifecycle-campaign".to_owned())
    );
    let _ = journal;
}

#[test]
fn open_migration_target_refuses_standalone_and_activated() {
    // The migration-mode constructor's own refusals: a founded
    // standalone campaign is never hijacked into a migration, and a
    // completed (activated) migration is never re-migrated in place.
    let dir = TestDir::new("mode-refusals");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let standalone_db = dir.0.join("standalone.db");
    // A FOUNDED STANDALONE CAMPAIGN.
    let mut standalone = SqliteMedium::open(&standalone_db).unwrap();
    let founding = founding_record("standalone-campaign");
    append_accepted(&mut standalone, &founding, &[object(0)], None);
    drop(standalone);
    assert!(matches!(
        SqliteMedium::open_migration_target(&standalone_db),
        Err(MediumError::Sqlite {
            op: "open_migration_target",
            ..
        })
    ));
    // AN ACTIVATED MIGRATION TARGET.
    drop(legacy_store(&legacy_root, "mode-campaign", 1));
    migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &dir.0.join("journal.t1")).unwrap();
    assert!(matches!(
        SqliteMedium::open_migration_target(&target_db),
        Err(MediumError::Sqlite {
            op: "open_migration_target",
            ..
        })
    ));
}

#[test]
fn activation_without_pending_refuses() {
    // The transactional activation's lifecycle precondition: a target
    // without the pending marker (here: the copy performed on a
    // NORMAL-mode instance — a standalone campaign by lifecycle)
    // refuses the activation, even with the matching head.
    let dir = TestDir::new("no-pending");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let mut legacy = legacy_store(&legacy_root, "no-pending-campaign", 2);
    let mut target = SqliteMedium::open(&target_db).unwrap();
    let copied = migrate::copy_legacy_chain(&mut legacy, &mut target).unwrap();
    drop(legacy);
    let refusal = target
        .mark_migrated_from(&copied.target_summary.head)
        .unwrap_err();
    assert!(matches!(
        refusal,
        MediumError::Sqlite {
            op: "mark_migrated_from",
            ..
        }
    ));
}

#[test]
fn older_binary_advances_sealed_source_refuses_resume() {
    // THE REVIEW CORRECTIVE (Finding 2): a pre-tombstone binary may
    // ignore the MIGRATED seal and append to the source after the
    // seal — the post-seal resume must recheck the ACTUAL legacy HEAD
    // under the lock and refuse to archive a diverged source.
    let dir = TestDir::new("older-binary");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let journal = dir.0.join("journal.t1");
    let mut legacy = legacy_store(&legacy_root, "older-binary-campaign", 3);
    let expected = legacy.validate().unwrap();
    drop(legacy);
    // THE SEALED/UNACTIVATED state: the copy complete, the tombstone
    // written (encoded independently — the wire format pinned), the
    // activation not yet.
    let mut legacy = LocalFileMedium::open(&legacy_root).unwrap();
    let mut target = SqliteMedium::open_migration_target(&target_db).unwrap();
    let copied = migrate::copy_legacy_chain(&mut legacy, &mut target).unwrap();
    drop(legacy);
    drop(target);
    let mut enc = Encoder::new();
    enc.write_str(migrate::MIGRATED_DOMAIN);
    enc.write_u32(1);
    enc.write_bytes(copied.target_summary.head.as_bytes());
    std::fs::write(legacy_root.join("MIGRATED"), enc.into_bytes()).unwrap();
    // THE OLDER BINARY: a pre-tombstone binary ignores the seal and
    // appends — written directly at the file level (the new-binary
    // open refuses the tombstone by design; the old binary predates
    // it): the record object, its content object, and the HEAD
    // pointer moved to the new revision.
    let record = regular_record(expected.head, expected.height, 9);
    let record_bytes = record.canonical_bytes();
    let record_id = record.id();
    let content = object(9);
    std::fs::write(
        legacy_root.join(OBJECTS_DIR).join(record_id.hex()),
        record_bytes,
    )
    .unwrap();
    std::fs::write(
        legacy_root.join(OBJECTS_DIR).join(content.hash().hex()),
        content.bytes(),
    )
    .unwrap();
    let mut head = Encoder::new();
    head.write_str(HEAD_DOMAIN);
    head.write_u32(HEAD_VERSION);
    head.write_bytes(record_id.as_bytes());
    std::fs::write(legacy_root.join("HEAD"), head.into_bytes()).unwrap();
    // THE RESUME: the target matches the sealed head, but the SOURCE
    // has moved — the held-lock recheck refuses; the diverged source
    // is NOT archived as a completed migration.
    let refusal = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap_err();
    assert!(matches!(refusal, MigrationError::Diverged { .. }));
    assert!(legacy_root.exists(), "the diverged source is NOT archived");
    assert!(legacy_root.join("MIGRATED").is_file(), "the seal stands");
    assert!(
        find_no_archive(&dir.0, "store"),
        "no archive sibling exists"
    );
    // The target stands intact at the sealed state — unactivated
    // (the pending lifecycle), awaiting the operator's decision.
    assert!(matches!(
        SqliteMedium::open(&target_db),
        Err(MediumError::MigrationPending { .. })
    ));
}

// ------------------------------------------- (PERSIST-04) the
// completed-migration identity: the absent source's archive is a
// sealed directory, and the supplied target must PROVE itself that
// migration's continuation through its write-once provenance row —
// a typo'd restore/migration command can never report a completed
// transfer for the wrong campaign.

/// A plain file squatting the archive's name family is not an
/// archive: the audit's exact witness — a database founded as
/// `unrelated-campaign`, a plain file named
/// `store.migrated-placeholder`, and no source directory named
/// `store` — the re-run must REFUSE, not report
/// `resumed = true` with the unrelated campaign's summary.
#[test]
fn wrong_campaign_plain_file_archive_is_refused() {
    let dir = TestDir::new("p4-plain-file");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let journal = dir.0.join("journal.t1");
    // A database founded as an unrelated standalone campaign (the
    // operator's foreign use of the supplied path).
    let mut target = SqliteMedium::open(&target_db).unwrap();
    let founding = founding_record("unrelated-campaign");
    append_accepted(&mut target, &founding, &[object(0)], None);
    drop(target);
    // The plain file in the archive's name family + no source
    // directory: the typo'd command looks like a completed
    // migration to a name-prefix match, and must not.
    std::fs::write(dir.0.join("store.migrated-placeholder"), b"junk").unwrap();
    let refusal = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap_err();
    assert!(
        matches!(refusal, MigrationError::Layout { .. }),
        "the absent source with no sealed archive refuses: {refusal:?}"
    );
    // Fail-closed: the unrelated campaign and the operator's file
    // both stand untouched.
    let mut target = SqliteMedium::open(&target_db).unwrap();
    assert_eq!(
        target.validate().unwrap().campaign_id,
        "unrelated-campaign",
        "the foreign target was never validated as a migration product"
    );
    assert!(dir.0.join("store.migrated-placeholder").is_file());
    assert!(!legacy_root.exists());
}

/// A REAL archived source (a completed migration), but the command
/// names a target that was never its continuation: the target
/// carries no migration provenance — refused, both sides untouched.
#[test]
fn wrong_campaign_real_archive_foreign_target_is_refused() {
    let dir = TestDir::new("p4-foreign-target");
    let legacy_root = dir.0.join("store");
    let real_db = dir.0.join("real.db");
    let foreign_db = dir.0.join("foreign.db");
    let journal = dir.0.join("journal.t1");
    drop(legacy_store(&legacy_root, "real-campaign", 2));
    let first = migrate::migrate_local_to_sqlite(&legacy_root, &real_db, &journal).unwrap();
    let archive = first.archived_to.clone().unwrap();
    assert!(!legacy_root.exists(), "the source is archived");
    // The unrelated target: a standalone campaign at another path.
    let mut foreign = SqliteMedium::open(&foreign_db).unwrap();
    let founding = founding_record("unrelated-campaign");
    append_accepted(&mut foreign, &founding, &[object(0)], None);
    drop(foreign);
    let refusal =
        migrate::migrate_local_to_sqlite(&legacy_root, &foreign_db, &journal).unwrap_err();
    assert!(
        matches!(refusal, MigrationError::Diverged { .. }),
        "the foreign target carries no provenance: {refusal:?}"
    );
    // Both sides untouched: the real archive intact with its seal,
    // the foreign target still its own standalone campaign.
    assert!(archive.is_dir());
    assert!(archive.join("MIGRATED").is_file());
    let mut foreign = SqliteMedium::open(&foreign_db).unwrap();
    assert_eq!(
        foreign.validate().unwrap().campaign_id,
        "unrelated-campaign"
    );
    // The real pair still resumes cleanly (the refusal poisoned
    // nothing).
    let again = migrate::migrate_local_to_sqlite(&legacy_root, &real_db, &journal).unwrap();
    assert!(again.resumed);
}

/// An activated migration target whose provenance binds a sealed
/// head NO present archive seals — the contradiction (an archive of
/// a different source's migration) — is refused.
#[test]
fn contradictory_archive_provenance_is_refused() {
    let dir = TestDir::new("p4-contradiction");
    let legacy_root = dir.0.join("store");
    let db_a = dir.0.join("a.db");
    let db_b = dir.0.join("b.db");
    let journal = dir.0.join("journal.t1");
    // Campaign A migrates (archive seals A's head).
    drop(legacy_store(&legacy_root, "campaign-a", 2));
    let first = migrate::migrate_local_to_sqlite(&legacy_root, &db_a, &journal).unwrap();
    let archive_a = first.archived_to.clone().unwrap();
    // A fresh campaign under the SAME source name migrates to a
    // second target (a second archive, sealing B's head).
    drop(legacy_store(&legacy_root, "campaign-b", 3));
    migrate::migrate_local_to_sqlite(&legacy_root, &db_b, &journal).unwrap();
    assert!(!legacy_root.exists());
    // Only B's archive remains discoverable: A's archive is removed
    // by the operator (an archive-management act outside the tool).
    std::fs::remove_dir_all(&archive_a).unwrap();
    // The re-run against A's target: its provenance binds A's sealed
    // head, which no present archive seals — the contradiction is
    // refused, never reconciled.
    let refusal = migrate::migrate_local_to_sqlite(&legacy_root, &db_a, &journal).unwrap_err();
    assert!(
        matches!(refusal, MigrationError::Diverged { .. }),
        "the provenance matches no archived seal: {refusal:?}"
    );
    // A's target still opens as its own activated campaign.
    let mut target = SqliteMedium::open(&db_a).unwrap();
    assert_eq!(target.validate().unwrap().campaign_id, "campaign-a");
}

/// Several archives may share the name family (a restored source
/// migrated again under the same name): the write-once provenance
/// pins exactly which one the supplied target continues — each
/// real target resumes, and a provenance matching none is refused.
#[test]
fn repeated_name_migrations_resolve_by_provenance() {
    let dir = TestDir::new("p4-ambiguous");
    let legacy_root = dir.0.join("store");
    let db_a = dir.0.join("a.db");
    let db_b = dir.0.join("b.db");
    let journal = dir.0.join("journal.t1");
    drop(legacy_store(&legacy_root, "campaign-a", 2));
    let expected_a = {
        let mut legacy = LocalFileMedium::open(&legacy_root).unwrap();
        legacy.validate().unwrap()
    };
    migrate::migrate_local_to_sqlite(&legacy_root, &db_a, &journal).unwrap();
    drop(legacy_store(&legacy_root, "campaign-b", 3));
    let expected_b = {
        let mut legacy = LocalFileMedium::open(&legacy_root).unwrap();
        legacy.validate().unwrap()
    };
    migrate::migrate_local_to_sqlite(&legacy_root, &db_b, &journal).unwrap();
    assert!(!legacy_root.exists(), "both migrations archived");
    // Both archives now sit in the family; each target's re-run
    // resolves its own archive through the provenance and reports
    // the true completed migration.
    let again_a = migrate::migrate_local_to_sqlite(&legacy_root, &db_a, &journal).unwrap();
    assert!(again_a.resumed);
    assert_eq!(again_a.target_summary, expected_a);
    let again_b = migrate::migrate_local_to_sqlite(&legacy_root, &db_b, &journal).unwrap();
    assert!(again_b.resumed);
    assert_eq!(again_b.target_summary, expected_b);
}

/// A legitimately advanced target — the campaign continued on the
/// SQLite side after the migration — still resumes: the provenance
/// row binds the SEALED head, not the current one.
#[test]
fn migrated_target_after_additional_commits_resumes() {
    let dir = TestDir::new("p4-advanced");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let journal = dir.0.join("journal.t1");
    drop(legacy_store(&legacy_root, "advanced-campaign", 2));
    migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap();
    // The campaign continues through the SQLite provider.
    let mut target = SqliteMedium::open(&target_db).unwrap();
    let sealed = target.validate().unwrap();
    let record = regular_record(sealed.head, sealed.height, 7);
    append_accepted(&mut target, &record, &[object(7)], Some(sealed.head));
    let advanced = target.validate().unwrap();
    assert!(advanced.records > sealed.records);
    drop(target);
    // THE RE-RUN: the target is newer than the seal, but the
    // provenance still binds the sealed head — the completed
    // migration is reported with the ADVANCED summary.
    let again = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap();
    assert!(again.resumed);
    assert_eq!(again.copied, 0);
    assert_eq!(again.archived_to, None);
    assert_eq!(again.source_summary, None);
    assert_eq!(
        again.target_summary, advanced,
        "the advanced target is reported, not the frozen seal"
    );
}

/// The absent-target case: the archived source present, the target
/// database gone — the refusal leaves the filesystem exactly as it
/// was (no database created, no journal, the archive untouched).
#[test]
fn absent_target_with_archive_leaves_the_filesystem_unchanged() {
    let dir = TestDir::new("p4-absent-target");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let journal = dir.0.join("journal.t1");
    drop(legacy_store(&legacy_root, "absent-target-campaign", 2));
    let first = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap();
    let archive = first.archived_to.clone().unwrap();
    // The operator loses the database (and its SQLite sidecars).
    std::fs::remove_file(&target_db).unwrap();
    let _ = std::fs::remove_file(dir.0.join("store.db-wal"));
    let _ = std::fs::remove_file(dir.0.join("store.db-shm"));
    let before = snapshot_tree(&dir.0);
    let refusal = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap_err();
    assert!(
        matches!(refusal, MigrationError::Layout { .. }),
        "the absent target refuses: {refusal:?}"
    );
    assert_eq!(
        snapshot_tree(&dir.0),
        before,
        "the refusal changed nothing on the filesystem"
    );
    assert!(archive.join("MIGRATED").is_file(), "the archive is intact");
    assert!(!target_db.exists(), "no database was created");
}

/// The recursive relative-path listing of a directory tree (sorted)
/// — the filesystem-unchanged oracle.
fn snapshot_tree(root: &Path) -> Vec<String> {
    let mut listing = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let relative = path.strip_prefix(root).unwrap().to_string_lossy();
            listing.push(relative.into_owned());
            if entry.file_type().unwrap().is_dir() {
                stack.push(path);
            }
        }
    }
    listing.sort();
    listing
}

// ------------------------------------------- (PERSIST-06) the bounded
// copy residency and the compaction-gap limitation.

/// Builds a REAL compacted source (the exclusion-tests checkpoint
/// fixture precedent): F(0) → P1(1) → P2(2) → SK(3) → MK(4) →
/// audit(6), the reclamation retiring {P2, SK} under the checkpoint's
/// skip table. Returns `None` on a tier that refuses the destructive
/// reclamation grade (the begin-bound migration's platform boundary
/// — Windows `ProcessCrashOnly`): the witness is POSIX-only.
fn compacted_source(root: &Path) -> Option<()> {
    let mut medium = LocalFileMedium::open(root).unwrap();
    let mut chain: Vec<crate::hash::Hash> = Vec::new();
    let mut epochs: Vec<u64> = Vec::new();
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "p6-gap-campaign", 0)
        .with_idempotency_key(b"p6-gap-founding".to_vec())
        .with_content_refs(vec![object(100).hash()]);
    append_accepted(&mut medium, &founding, &[object(100)], None);
    chain.push(founding.id());
    epochs.push(0);
    for tick in 1..=3u64 {
        let record = RevisionRecord::regular(*chain.last().unwrap(), tick - 1, tick)
            .with_idempotency_key(format!("p6-gap-{tick}").into_bytes())
            .with_content_refs(vec![object(100 + tick).hash()]);
        append_accepted(
            &mut medium,
            &record,
            &[object(100 + tick)],
            Some(*chain.last().unwrap()),
        );
        chain.push(record.id());
        epochs.push(tick);
    }
    let [_, p1, p2, sk] = [chain[0], chain[1], chain[2], chain[3]];
    let seed = crate::checkpoint::compute_digest_seed(&founding.id());
    let p2_bytes = medium.read_record(&p2).unwrap().canonical_bytes();
    let range_digest = crate::checkpoint::chain_range_digest(&seed, &[p2_bytes]);
    let metadata = CheckpointMetadata::new(
        sk,
        p2,
        vec![SkipEntry::new(crate::hash::Hash::ZERO, p1)],
        vec![
            ReclaimedIndexEntry::new(None, p2, epochs[2]),
            ReclaimedIndexEntry::new(None, sk, epochs[3]),
        ],
        range_digest,
        seed,
    );
    let meta_object = StoredObject::new(metadata.canonical_bytes()).unwrap();
    let mk_record = RevisionRecord::regular(sk, epochs[3], 5)
        .with_idempotency_key(b"p6-gap-mk".to_vec())
        .with_content_refs(vec![meta_object.hash()]);
    append_accepted(&mut medium, &mk_record, &[meta_object], Some(sk));
    let p2_refs = medium.read_record(&p2).unwrap().content_refs.clone();
    let sk_refs = medium.read_record(&sk).unwrap().content_refs.clone();
    let ledger = ReclamationLedger {
        mk: mk_record.id(),
        sk,
        range_digest: metadata.range_digest,
        seed: metadata.seed,
        records: 2,
        reclaimed_keys: 0,
        journal_files: Vec::new(),
        units: vec![
            ReclaimUnit {
                record: sk,
                objects: sk_refs,
            },
            ReclaimUnit {
                record: p2,
                objects: p2_refs,
            },
        ],
    };
    let (audit_record, outcome) = publish_reclamation_ledger(&mut medium, &ledger, 6).unwrap();
    assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
    // (OC-C3 CP-2) The begin-bound migration: the destructive grade
    // requires the full POSIX sequence; an insufficient tier refuses
    // before any deletion (this witness is skipped there).
    if medium.durability_tier() != SyncTier::FullPosixSequence {
        return None;
    }
    use crate::reclaim::BeginPublicationOutcome;
    let outcome = medium
        .begin_reclamation(&audit_record, &ledger.mk, 210)
        .unwrap();
    assert!(matches!(
        outcome,
        BeginPublicationOutcome::Accepted { .. }
            | BeginPublicationOutcome::DuplicateVerified { .. }
    ));
    let directive = ReclaimDirective {
        audit_record,
        units: ledger.units.clone(),
    };
    medium.reclaim(&directive).unwrap();
    // The compacted source is a HEALTHY store: the gap-aware
    // validation walk crosses the checkpoint's skip table.
    medium.validate().unwrap();
    drop(medium);
    Some(())
}

/// A compacted source's checkpoint gap is reported typed BEFORE a
/// partially migrated target is created (PERSIST-06's honest
/// limitation: the migration follows parent links and does not
/// interpret skip tables).
#[test]
fn compacted_source_gap_refused_before_target_creation() {
    let dir = TestDir::new("p6-gap");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let journal = dir.0.join("journal.t1");
    if compacted_source(&legacy_root).is_none() {
        return; // the destructive reclamation grade is unavailable here
    }
    // The reclamation retired P2 and SK: the naive parent traversal
    // from the head reaches MK's parent SK and finds it absent.
    let refusal = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap_err();
    assert!(
        matches!(refusal, MigrationError::CompactedSource { .. }),
        "the checkpoint gap refuses typed: {refusal:?}"
    );
    // BEFORE the target: no database was created, the source is
    // unsealed, and the store itself remains healthy.
    assert!(
        !target_db.exists(),
        "no partially migrated target was created"
    );
    assert!(!legacy_root.join("MIGRATED").is_file());
    let mut source = LocalFileMedium::open(&legacy_root).unwrap();
    source.validate().unwrap();
    // The refusal is idempotent: a re-run refuses identically.
    drop(source);
    let again = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap_err();
    assert!(matches!(again, MigrationError::CompactedSource { .. }));
    assert!(!target_db.exists());
}

// ------------------------------------------- (PERSIST-07) the atomic
// seal: the interruption window between the marker's creation and
// its durable content no longer exists — the seal's bytes are staged
// and synced in a temporary the opener ignores, then published by an
// atomic no-overwrite link, and the publication's directory entry is
// classified before the activation.

/// The sealed-but-unactivated fixture the interruption states build
/// on: the copy complete in a pending target, nothing sealed yet.
fn copied_unsealed(dir: &TestDir, campaign: &str) -> crate::medium::ChainSummary {
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let mut legacy = legacy_store(&legacy_root, campaign, 3);
    let expected = legacy.validate().unwrap();
    let mut target = SqliteMedium::open_migration_target(&target_db).unwrap();
    let copied = migrate::copy_legacy_chain(&mut legacy, &mut target).unwrap();
    assert_eq!(copied.appended, 4);
    drop(legacy);
    drop(target);
    expected
}

/// The tombstone's canonical wire bytes, encoded independently (the
/// wire format pinned — the seal_without_activation precedent).
fn tombstone_wire_bytes(head: &[u8]) -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.write_str(migrate::MIGRATED_DOMAIN);
    enc.write_u32(1);
    enc.write_bytes(head);
    enc.into_bytes()
}

/// The unpublished temporary's interruption states — empty, garbage,
/// and a fully valid staged seal (the crash between the temporary's
/// sync and the publication) — all leave the SOURCE normally
/// openable (the PERSIST-07 defect's first half: the opener refused
/// on a partially written final marker) and an ordinary re-run
/// completes the migration.
#[test]
fn unpublished_seal_states_never_block_the_opener_or_retry() {
    for (label, partial) in [("empty", Vec::new()), ("garbage", b"not-a-seal".to_vec())] {
        let dir = TestDir::new(&format!("p7-tmp-{label}"));
        let legacy_root = dir.0.join("store");
        let target_db = dir.0.join("store.db");
        let journal = dir.0.join("journal.t1");
        let expected = copied_unsealed(&dir, "p7-tmp-campaign");
        // THE INTERRUPTED SEAL: the final marker never published; the
        // staged temporary holds whatever the interruption left.
        std::fs::write(legacy_root.join("MIGRATED.tmp"), partial).unwrap();
        assert!(!legacy_root.join("MIGRATED").is_file());
        // THE OPENER IS NOT BLOCKED (the defect: a partially written
        // final marker refused the open while the resume needed the
        // marker to decode — no automatic recovery): the staged
        // temporary is not the marker.
        let mut source = LocalFileMedium::open(&legacy_root).unwrap();
        assert_eq!(source.validate().unwrap(), expected);
        drop(source);
        // THE ORDINARY RE-RUN: replaces the temporary, publishes,
        // activates, archives — the automatic recovery path.
        let report = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap();
        assert_eq!(report.copied, 0, "the copy was already complete");
        assert!(!report.resumed, "the fresh path ran to completion");
        assert_eq!(report.target_summary, expected);
        let archive = report.archived_to.as_ref().unwrap();
        assert!(archive.join("MIGRATED").is_file(), "the seal published");
        assert!(
            !archive.join("MIGRATED.tmp").exists(),
            "the spent temporary is gone"
        );
        assert!(!legacy_root.exists());
        let mut target = SqliteMedium::open(&target_db).unwrap();
        assert_eq!(target.validate().unwrap(), expected);
    }
    // THE VALID STAGED SEAL — the crash between the temporary's sync
    // and the publication: the bytes are exactly publishable, and
    // the re-run publishes precisely them.
    let dir = TestDir::new("p7-tmp-valid");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let journal = dir.0.join("journal.t1");
    let expected = copied_unsealed(&dir, "p7-tmp-campaign");
    let staged = tombstone_wire_bytes(expected.head.as_bytes());
    std::fs::write(legacy_root.join("MIGRATED.tmp"), &staged).unwrap();
    let mut source = LocalFileMedium::open(&legacy_root).unwrap();
    assert_eq!(source.validate().unwrap(), expected);
    drop(source);
    let report = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap();
    assert_eq!(report.copied, 0);
    assert_eq!(report.target_summary, expected);
    let archive = report.archived_to.as_ref().unwrap();
    assert_eq!(
        std::fs::read(archive.join("MIGRATED")).unwrap(),
        staged,
        "the staged bytes are exactly what was published"
    );
    assert!(!archive.join("MIGRATED.tmp").exists());
    let mut target = SqliteMedium::open(&target_db).unwrap();
    assert_eq!(target.validate().unwrap(), expected);
}

/// The published seal's fail-closed boundary: a `MIGRATED` marker
/// that does not decode (the OLD protocol's interruption state —
/// create-then-write, killed between — which the atomic publication
/// makes unreachable) is never guessed or replaced: the opener
/// refuses and the resume fails typed, for the operator's decision.
#[test]
fn published_corrupt_seal_still_refuses_fail_closed() {
    let dir = TestDir::new("p7-corrupt");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let journal = dir.0.join("journal.t1");
    let _ = copied_unsealed(&dir, "p7-corrupt-campaign");
    // The unreachable-under-the-new-protocol state, pinned as the
    // boundary: a published marker with undecodable bytes.
    std::fs::write(legacy_root.join("MIGRATED"), b"truncated").unwrap();
    assert!(matches!(
        LocalFileMedium::open(&legacy_root),
        Err(MediumError::Sealed { .. })
    ));
    let refusal = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap_err();
    assert!(
        matches!(refusal, MigrationError::TombstoneCorrupt { .. }),
        "a corrupt published seal is never guessed: {refusal:?}"
    );
    // Nothing was archived, nothing activated.
    assert!(legacy_root.exists());
    assert!(legacy_root.join("MIGRATED").is_file());
    assert!(matches!(
        SqliteMedium::open(&target_db),
        Err(MediumError::MigrationPending { .. })
    ));
    assert!(find_no_archive(&dir.0, "store"));
}

/// The spent temporary left beside a PUBLISHED seal (the crash
/// between the publication and the temporary's removal): the resume
/// validates the seal, cleans the temporary, and completes — the
/// archive never carries the staging file.
#[test]
fn stale_temporary_is_cleaned_by_the_seal_resume() {
    let dir = TestDir::new("p7-stale-tmp");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let journal = dir.0.join("journal.t1");
    let expected = copied_unsealed(&dir, "p7-stale-campaign");
    // THE PUBLISHED SEAL plus the spent temporary.
    std::fs::write(
        legacy_root.join("MIGRATED"),
        tombstone_wire_bytes(expected.head.as_bytes()),
    )
    .unwrap();
    std::fs::write(legacy_root.join("MIGRATED.tmp"), b"spent").unwrap();
    let report = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap();
    assert!(report.resumed);
    assert_eq!(report.copied, 0);
    assert_eq!(report.target_summary, expected);
    let archive = report.archived_to.as_ref().unwrap();
    assert!(archive.join("MIGRATED").is_file());
    assert!(
        !archive.join("MIGRATED.tmp").exists(),
        "the stale temporary never traveled into the archive"
    );
}

/// A write failure at the seal's staging (a directory squatting the
/// temporary's name — the create fails typed on every platform,
/// root or not) refuses with the typed I/O error, leaves the source
/// UNSEALED and normally openable (the single authority), the target
/// pending, and the ordinary re-run completes once the obstruction
/// is gone.
#[test]
fn seal_staging_write_failure_is_typed_and_source_stays_live() {
    let dir = TestDir::new("p7-write-failure");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let journal = dir.0.join("journal.t1");
    let expected = copied_unsealed(&dir, "p7-write-failure-campaign");
    // THE INJECTED WRITE FAILURE: the staging path cannot be created.
    std::fs::create_dir(legacy_root.join("MIGRATED.tmp")).unwrap();
    let refusal = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap_err();
    assert!(
        matches!(
            refusal,
            MigrationError::Io {
                op: "create MIGRATED.tmp",
                ..
            }
        ),
        "the staging failure is the typed I/O refusal: {refusal:?}"
    );
    // Exactly one authority: the source is unsealed and live; the
    // target refuses gameplay (pending).
    assert!(!legacy_root.join("MIGRATED").is_file());
    let mut source = LocalFileMedium::open(&legacy_root).unwrap();
    assert_eq!(source.validate().unwrap(), expected);
    drop(source);
    assert!(matches!(
        SqliteMedium::open(&target_db),
        Err(MediumError::MigrationPending { .. })
    ));
    // THE TYPED RETRY: the obstruction removed, the ordinary re-run
    // completes.
    std::fs::remove_dir(legacy_root.join("MIGRATED.tmp")).unwrap();
    let report = migrate::migrate_local_to_sqlite(&legacy_root, &target_db, &journal).unwrap();
    assert_eq!(report.copied, 0);
    assert_eq!(report.target_summary, expected);
    assert!(report.archived_to.is_some());
    let mut target = SqliteMedium::open(&target_db).unwrap();
    assert_eq!(target.validate().unwrap(), expected);
}

/// The seal's publication is no-overwrite: a cutover onto an already
/// sealed source is the typed [`MigrationError::AlreadySealed`]
/// refusal, never an overwrite of the prior evidence.
#[test]
fn cutover_refuses_to_overwrite_an_existing_seal() {
    let dir = TestDir::new("p7-already-sealed");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let expected = copied_unsealed(&dir, "p7-seal-campaign");
    std::fs::write(
        legacy_root.join("MIGRATED"),
        tombstone_wire_bytes(expected.head.as_bytes()),
    )
    .unwrap();
    let before = std::fs::read(legacy_root.join("MIGRATED")).unwrap();
    assert!(matches!(
        LocalFileMedium::open(&legacy_root),
        Err(MediumError::Sealed { .. })
    ));
    let mut target = SqliteMedium::open_migration_target(&target_db).unwrap();
    let refusal =
        migrate::cutover_seal_activate(&legacy_root, &expected.head, &mut target).unwrap_err();
    assert!(
        matches!(refusal, MigrationError::AlreadySealed { .. }),
        "the prior seal is never overwritten: {refusal:?}"
    );
    // The prior seal stands byte-identical; the target unactivated.
    assert_eq!(std::fs::read(legacy_root.join("MIGRATED")).unwrap(), before);
    assert!(matches!(
        SqliteMedium::open(&target_db),
        Err(MediumError::MigrationPending { .. })
    ));
}

/// (nov29audit PERSIST-11) The RACING seal — a concurrent sealing
/// binary publishing the `MIGRATED` marker inside the pre-check's
/// window (after the `exists` probe, before the no-overwrite hard
/// link; a shape only a lock-IGNORING binary can produce, since
/// every honoring binary serializes behind the cutover's held
/// `HEAD.lock`) — must surface as the typed
/// [`MigrationError::AlreadySealed`] refusal, never a generic Io
/// error. The seam (`migrate::RACING_SEAL_ARMED`) publishes the
/// marker at exactly that point; a real race is not honestly
/// provocable from a test that itself holds the lock, so the seam
/// IS the witness (the house injection-seam pattern). RED at the
/// audited tree: the hard link's `AlreadyExists` mapped through
/// `io_err` into `MigrationError::Io` — the TOCTOU the audit names.
#[test]
fn cutover_maps_a_racing_seal_to_already_sealed() {
    let dir = TestDir::new("p11-racing-seal");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let expected = copied_unsealed(&dir, "p11-race-campaign");
    let mut target = SqliteMedium::open_migration_target(&target_db).unwrap();
    migrate::RACING_SEAL_ARMED.with(|armed| armed.set(true));
    let refusal =
        migrate::cutover_seal_activate(&legacy_root, &expected.head, &mut target).unwrap_err();
    migrate::RACING_SEAL_ARMED.with(|armed| armed.set(false));
    assert!(
        matches!(refusal, MigrationError::AlreadySealed { .. }),
        "the racing seal is the typed AlreadySealed refusal, never an Io \
         masquerade: {refusal:?}"
    );
    // The racing seal's own publication stands (ours never overwrote
    // it — the no-overwrite link refused); the target stays
    // unactivated exactly like the pre-existing-seal case.
    assert!(std::fs::read(legacy_root.join("MIGRATED")).is_ok());
    assert!(matches!(
        SqliteMedium::open(&target_db),
        Err(MediumError::MigrationPending { .. })
    ));
}

/// (the #119 CI incident, 2026-11-30, run 46524009949) The seam's
/// PARALLEL ISOLATION: `RACING_SEAL_ARMED` armed on ONE thread must
/// not fire inside ANOTHER thread's cutover. libtest runs this
/// battery's tests concurrently; the process-global form of the
/// seam sabotaged
/// `contradictory_archive_provenance_is_refused`'s second migration
/// on that run (its `write_tombstone` published early and read its
/// own publication as the `AlreadySealed` refusal). The arming
/// thread's own cutover is the racing-seal witness above; a cutover
/// on any OTHER thread must proceed normally.
#[test]
fn the_racing_seal_seam_stays_on_the_arming_thread() {
    let dir = TestDir::new("p11-seam-isolation");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let expected = copied_unsealed(&dir, "p11-seam-iso-campaign");
    migrate::RACING_SEAL_ARMED.with(|armed| armed.set(true));
    let joined = std::thread::spawn(move || {
        let mut target = SqliteMedium::open_migration_target(&target_db).unwrap();
        migrate::cutover_seal_activate(&legacy_root, &expected.head, &mut target)
    });
    let outcome = joined.join().unwrap();
    migrate::RACING_SEAL_ARMED.with(|armed| armed.set(false));
    outcome.unwrap();
}

/// (nov29audit PERSIST-17) The walk-core lock census: a cold walk's
/// object reads must take HEAD.lock ZERO times — the audit's
/// finding had `read_object` acquire and release the coordination
/// lock per object (two syscalls per read in every cold walk); the
/// prescribed shape gives the walk cores the lock-free
/// `read_object_unlocked` (safe under the single-writer discipline:
/// objects are insert-once and complete-before-their-referencing-
/// publication, a referenced object's bytes are never rewritten,
/// HEAD publishes atomically, and within a process the `&mut`
/// borrows serialize the walks anyway). The migration's chain copy
/// is the witnessed core: every content object it reads back goes
/// through the object-read path. COUNTED (locking reads per walk),
/// never timed. RED at the audited tree: one locking read per
/// copied content object.
#[test]
fn the_migration_copy_walk_takes_no_object_locks() {
    let dir = TestDir::new("p17-lock-census");
    let legacy_root = dir.0.join("store");
    let target_db = dir.0.join("store.db");
    let mut legacy = legacy_store(&legacy_root, "p17-campaign", 3);
    let expected = legacy.validate().unwrap();
    let mut target = SqliteMedium::open_migration_target(&target_db).unwrap();
    crate::local::LOCKING_OBJECT_READS.with(|count| count.set(0));
    let copied = migrate::copy_legacy_chain(&mut legacy, &mut target).unwrap();
    let locking_reads = crate::local::LOCKING_OBJECT_READS.with(|count| count.get());
    assert_eq!(
        locking_reads, 0,
        "the cold walk's object reads are lock-free — no per-object \
         HEAD.lock acquisition"
    );
    // The copy itself stays exactly correct: the whole suffix
    // appended, the summaries at parity.
    assert_eq!(copied.appended, 4);
    assert_eq!(target.validate().unwrap(), expected);
}
