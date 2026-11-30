//! PP-B1 §6.2's backup matrix: the quiescent capture (VACUUM INTO
//! over the TRUNCATE checkpoint + the complete journal), the
//! manifest written last binding the set, the isolated-scratch
//! restoration through the REAL B4 recovery (usable only after that
//! verification), the confirmed-but-unmaterialized journal
//! transactions replaying and re-driving exactly-once over the
//! restored pair, and the refusals — incomplete sets, corrupt
//! manifests, tampered journals, truncated databases, mixed-time
//! pairings, and the never-quiet-overwrite rule.

use std::path::{Path, PathBuf};
use std::time::Instant;

use engine_core::{Encoder, LodLevel, PresenceSample, Spine};
use engine_persist::reclaim::{
    PlanPublicationOutcome, find_installed_journal_root_binding, founding_identity_medium,
};
use engine_persist::{
    AppendOutcome, CanonicalMedium, CommitOutcome, ConsequenceId, Hash, MediumError,
    RevisionRecord, SqliteMedium, StoredObject, T1Journal,
};
use engine_slice::backup::{
    BACKUP_MANIFEST_DOMAIN, BackupError, backup_campaign, read_bound_provenance, restore_backup,
    verify_backup,
};
use engine_slice::crossing::{SessionCrossing, TransitionError};
use engine_slice::npc::{NpcConfig, NpcWorld, install_initial_schedules};
use engine_slice::region::{RegionConfig, RegionDirector};
use engine_slice::store::StoreLocation;

struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "s7-pp-b1-backup-{name}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&path).unwrap();
        TestDir(path)
    }

    fn db(&self) -> PathBuf {
        self.0.join("store.db")
    }

    fn journal(&self) -> PathBuf {
        self.0.join("journal.t1")
    }

    /// A fresh backup-set output directory.
    fn output(&self) -> PathBuf {
        self.0.join("backup-set")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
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

fn run(
    spine: &mut Spine<NpcWorld>,
    director: &mut RegionDirector,
    presence: &PresenceSample,
    ticks: u64,
) {
    for _ in 0..ticks {
        director.apply(spine, std::slice::from_ref(presence));
        spine.run_tick();
    }
}

fn durable_boundary(
    crossing: &mut SessionCrossing,
    spine: &mut Spine<NpcWorld>,
    director: &mut RegionDirector,
    presence: &PresenceSample,
) {
    let now = spine.clock();
    for region in 0..engine_slice::npc::REGION_COUNT {
        let current = director.levels()[region];
        let next = director.target_level(region, std::slice::from_ref(presence));
        if next == current {
            continue;
        }
        if next == LodLevel::Dormant {
            let _journaled = crossing
                .deactivate(spine, director, region, now)
                .expect("the deactivation commits");
        } else if current == LodLevel::Dormant {
            crossing
                .activate(spine, director, region, next, now)
                .expect("the activation installs");
        } else {
            director.transition_region(spine, region, next, now);
        }
    }
}

#[test]
fn quiescent_backup_verifies_and_the_source_stands() {
    const RESTORE_BARE_NAMES: &str = "POSTRUST_PP_B1_RESTORE_BARE_NAMES_CHILD";
    if std::env::var_os(RESTORE_BARE_NAMES).is_some() {
        let db = PathBuf::from("bare.db");
        let journal = Path::new("bare.t1");
        restore_backup(Path::new("backup-set"), &db, journal).unwrap();
        SessionCrossing::recover_at(&StoreLocation::Database(db), journal, "backup-campaign")
            .expect("ordinary recovery accepts bare restore filenames");
        return;
    }
    let near = near_region_4();
    let far = far_from_region_4();
    // THE CAMPAIGN — the graceful-close arc over the SQLite provider;
    // the close (the final publication + the ratified TRUNCATE
    // checkpoint + the drop) is the quiescent boundary the backup
    // contract requires.
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("quiescent");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(dir.db()),
        journal,
        "backup-campaign",
    )
    .unwrap();
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    durable_boundary(&mut crossing, &mut spine, &mut director, &far);
    durable_boundary(&mut crossing, &mut spine, &mut director, &near);
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    let CommitOutcome::Confirmed(_) = crossing.commit_canonical().unwrap() else {
        panic!("the campaign confirms before the close");
    };
    crossing.checkpoint().unwrap();
    drop(crossing);
    let summary_before = SqliteMedium::open_read_only(dir.db())
        .unwrap()
        .validate()
        .unwrap();
    // THE BACKUP — capture, bind, and prove restorable before the
    // set is ever called usable.
    let report = backup_campaign(&dir.db(), &dir.journal(), &dir.output())
        .expect("the quiescent backup captures, binds, and verifies");
    assert_eq!(
        report.summary, summary_before,
        "the captured chain is the source's"
    );
    assert_eq!(report.summary.campaign_id, "backup-campaign");
    assert!(
        dir.output().join("MANIFEST").is_file(),
        "the manifest exists (written last)"
    );
    // The re-verification is idempotent — the set stands.
    let again = verify_backup(&dir.output()).expect("the completed set re-verifies");
    assert_eq!(again, summary_before);
    check_restore_destinations(&dir);
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "quiescent_backup_verifies_and_the_source_stands"])
        .env(RESTORE_BARE_NAMES, "1")
        .current_dir(&dir.0)
        .output()
        .expect("spawn bare-name restore with an isolated working directory");
    assert!(
        child.status.success(),
        "bare-name restore failed:\n{}\n{}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
    for name in ["bare.db", "bare.t1"] {
        assert!(dir.0.join(name).is_file());
    }
    // The source campaign is intact and still recoverable through
    // the real machinery (never a quiet overwrite — only the ratified
    // checkpoint touched it).
    let (_spine, _director, _crossing) = SessionCrossing::recover_at(
        &StoreLocation::Database(dir.db()),
        &dir.journal(),
        "backup-campaign",
    )
    .expect("the source campaign still recovers after the backup");
    // NEVER a quiet overwrite: the existing output directory is
    // refused.
    assert!(matches!(
        backup_campaign(&dir.db(), &dir.journal(), &dir.output()),
        Err(BackupError::Layout { .. })
    ));
}

fn check_restore_destinations(dir: &TestDir) {
    let restored_db = dir.0.join("restored.db");
    let restored_journal = dir.0.join("restored.t1");
    let no_parent = dir.0.join("missing-parent").join("restored.t1");
    assert!(matches!(
        restore_backup(&dir.output(), &restored_db, &no_parent),
        Err(BackupError::Io {
            op: "claim the journal destination",
            source,
            ..
        }) if source.kind() == std::io::ErrorKind::NotFound
    ));
    assert!(
        !restored_db.exists(),
        "a failed second claim releases the first"
    );

    for (existing, untouched) in [
        (&restored_db, &restored_journal),
        (&restored_journal, &restored_db),
    ] {
        std::fs::write(existing, b"existing data").unwrap();
        assert!(matches!(
            restore_backup(&dir.output(), &restored_db, &restored_journal),
            Err(BackupError::Layout { .. })
        ));
        assert_eq!(std::fs::read(existing).unwrap(), b"existing data");
        assert!(!untouched.exists());
        std::fs::remove_file(existing).unwrap();
    }

    let wal = dir.0.join("restored.db-wal");
    std::fs::write(&wal, b"existing WAL bytes").unwrap();
    assert!(matches!(
        restore_backup(&dir.output(), &restored_db, &restored_journal),
        Err(BackupError::Layout { .. })
    ));
    assert_eq!(std::fs::read(&wal).unwrap(), b"existing WAL bytes");
    assert!(!restored_db.exists() && !restored_journal.exists());
    std::fs::remove_file(&wal).unwrap();

    let journal_pointer = dir.0.join(format!(
        "restored.t1{}",
        engine_persist::rotation::JOURNAL_ACTIVE_SUFFIX
    ));
    assert!(matches!(
        restore_backup(&dir.output(), &journal_pointer, &restored_journal),
        Err(BackupError::Layout { .. })
    ));
    assert!(!journal_pointer.exists() && !restored_journal.exists());
    let subdirectory = dir.0.join("subdirectory");
    std::fs::create_dir(&subdirectory).unwrap();
    let check_alias = |alias: &Path| {
        let error = restore_backup(&dir.output(), &restored_db, alias).unwrap_err();
        assert!(
            matches!(
                &error,
                BackupError::Io {
                    op: "claim the journal destination",
                    path,
                    source,
                } if path == alias && source.kind() == std::io::ErrorKind::AlreadyExists
            ),
            "the second exclusive claim must refuse the alias: {error:?}"
        );
        assert!(!restored_db.exists(), "the first claim is released");
        assert!(!alias.exists(), "the alias leaves no partial restore");
    };
    check_alias(&subdirectory.join("..").join("restored.db"));
    #[cfg(windows)]
    {
        let case_alias = dir.0.join("RESTORED.DB");
        std::fs::write(&restored_db, b"case sensitivity probe").unwrap();
        let case_insensitive = case_alias.exists();
        std::fs::remove_file(&restored_db).unwrap();
        if case_insensitive {
            check_alias(&case_alias);
        }
    }
    restore_backup(&dir.output(), &restored_db, &restored_journal).unwrap();
    // Compare the raw copies before ordinary recovery can change either file.
    for (destination, payload) in [
        (&restored_db, "store.db"),
        (&restored_journal, "journal.t1"),
    ] {
        assert_eq!(
            std::fs::read(destination).unwrap(),
            std::fs::read(dir.output().join(payload)).unwrap(),
            "restored {} preserves the complete {payload} payload",
            destination.display()
        );
    }
    let _restored = SessionCrossing::recover_at(
        &StoreLocation::Database(restored_db),
        &restored_journal,
        "backup-campaign",
    )
    .expect("ordinary recovery accepts distinct restore destinations");
}

#[test]
fn backup_refuses_unrelated_and_missing_databases_without_initializing_them() {
    // PR-2's source-path acceptance: a missing source and an
    // unrelated database both refuse TYPED, neither is initialized
    // or captured, and neither even creates the journal's lock
    // sidecar — the source validates before the boundary
    // manufactures anything (the stop record's fix).
    let dir = TestDir::new("backup-refuses-non-campaign");
    let refusal = backup_campaign(&dir.db(), &dir.journal(), &dir.output()).unwrap_err();
    assert!(
        matches!(
            &refusal,
            BackupError::Medium(MediumError::Sqlite {
                op: "open read-only",
                ..
            })
        ),
        "the missing source refuses at the read-only open, typed: {refusal:?}"
    );
    assert!(!dir.db().exists());
    assert!(!dir.output().exists());
    assert!(
        !journal_lock_sidecar(&dir.journal()).exists(),
        "the refused backup creates no lock sidecar"
    );

    // AN UNRELATED DATABASE — a populated WAL database that is no
    // campaign (the PR-2 checklist's explicit checks): its bytes,
    // schema, populated table, and journal mode all stand untouched,
    // and no backup output appears.
    let db = rusqlite::Connection::open(dir.db()).unwrap();
    db.execute_batch(
        "PRAGMA journal_mode=WAL;\
         CREATE TABLE inventory (id INTEGER PRIMARY KEY, item TEXT);\
         INSERT INTO inventory (item) VALUES ('crate'), ('barrel'), ('anchor');",
    )
    .unwrap();
    drop(db);
    let before = std::fs::read(dir.db()).unwrap();
    // The database's own semantic state, read back through SQLite:
    // the journal mode, the schema text, and the populated table.
    let read_state = || {
        let db = rusqlite::Connection::open(dir.db()).unwrap();
        let mode: String = db
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap();
        let schema: String = db
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'inventory'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let rows: Vec<(i64, String)> = db
            .prepare("SELECT id, item FROM inventory ORDER BY id")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        (mode, schema, rows)
    };
    let (mode_before, schema_before, rows_before) = read_state();
    assert_eq!(mode_before, "wal", "the fixture stands up a WAL database");
    assert_eq!(rows_before.len(), 3, "the fixture populates the table");
    let refusal = backup_campaign(&dir.db(), &dir.journal(), &dir.output()).unwrap_err();
    assert!(
        matches!(
            &refusal,
            BackupError::Medium(MediumError::Sqlite {
                op: "read meta row",
                ..
            })
        ),
        "the unrelated database refuses typed (it is no campaign): {refusal:?}"
    );
    assert_eq!(
        std::fs::read(dir.db()).unwrap(),
        before,
        "the unrelated database's bytes are untouched"
    );
    let (mode_after, schema_after, rows_after) = read_state();
    assert_eq!(mode_after, "wal", "the WAL journal mode stands");
    assert_eq!(schema_after, schema_before, "the schema stands");
    assert_eq!(rows_after, rows_before, "the populated table stands");
    assert!(!dir.output().exists());
    assert!(
        !journal_lock_sidecar(&dir.journal()).exists(),
        "the refused backup creates no lock sidecar"
    );
}

/// The journal's sidecar lock path — `<journal>.lock`, the same
/// construction the backup boundary's guard uses. The PR-2 witness
/// caller supplies THIS path as its database pathname (the archived
/// Windows probe's shape), which is exactly how the ordering defect
/// surfaced: the guard manufactured the "database" before the source
/// was ever opened.
fn journal_lock_sidecar(journal: &Path) -> PathBuf {
    let mut name = journal.file_name().unwrap().to_os_string();
    name.push(".lock");
    journal.with_file_name(name)
}

#[test]
fn a_missing_source_never_aliases_the_journal_lock_sidecar() {
    // THE PR-2 STOP RECORD'S WITNESS (WORKLOG-SOL.md, "a missing
    // source aliases the journal lock" — reproduced from the archived
    // Windows probe's record): the caller's database pathname IS the
    // journal's lock sidecar. In a fresh disposable directory
    // (database, journal, and backup output all absent) the unfixed
    // tool resolved the journal and took its sidecar lock BEFORE
    // opening the source read-only — and the guard's `create(true)`
    // MANUFACTURED a zero-byte file at the database pathname, which
    // the read-only open then read as the "source". No concurrent
    // filesystem activity is required; it is pure ordering. The
    // contract under test: the source is proven a valid readable
    // database BEFORE any sidecar exists, so a missing source
    // refuses typed at the read-only open with NO filesystem effect
    // — nothing at the database pathname (no zero-byte alias),
    // nothing at the journal, no backup output.
    let dir = TestDir::new("missing-source-alias");
    let journal = dir.journal();
    let db = journal_lock_sidecar(&journal);
    let output = dir.output();
    assert!(
        !db.exists() && !journal.exists() && !output.exists(),
        "the fresh disposable directory starts with no database, no journal, no output"
    );
    let refusal = backup_campaign(&db, &journal, &output).unwrap_err();
    // (a) THE TYPED READ-ONLY REFUSAL — the archived probe's
    // `MediumError::Sqlite { op: "open read-only", .. }`: a missing
    // source fails the read-only open itself, never a later probe
    // over the tool's own manufactured artifact.
    assert!(
        matches!(
            &refusal,
            BackupError::Medium(MediumError::Sqlite {
                op: "open read-only",
                ..
            })
        ),
        "the missing source refuses at the read-only open, typed: {refusal:?}"
    );
    // (b) THE DATABASE PATHNAME STAYS ABSENT — the zero-byte lock
    // alias was the defect (RED before the fix: the guard created it
    // and the refusal then came from the artifact, not the source).
    assert!(
        !db.exists(),
        "the journal-lock sidecar must never alias the database pathname — a refused \
         backup manufactures nothing (observed {:?})",
        std::fs::metadata(&db)
    );
    // The journal itself and the backup output stay absent, and the
    // refused backup leaves the fresh directory exactly as it was.
    assert!(!journal.exists(), "no journal appears");
    assert!(!output.exists(), "no backup output appears");
    assert!(
        dir.0.read_dir().unwrap().next().is_none(),
        "the refused backup leaves no filesystem effect at all"
    );
}

#[test]
fn backup_with_unconfirmed_journal_replays_and_redrives_in_scratch() {
    let near = near_region_4();
    let far = far_from_region_4();
    // THE CRASH STATE: the far boundary's transactions are journaled
    // and installed but NOT canonically confirmed — the
    // confirmed-but-unmaterialized class — and the process dies (a
    // quiet disk; the backup's quiescent contract holds).
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("unconfirmed");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(dir.db()),
        journal,
        "unconfirmed-campaign",
    )
    .unwrap();
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    durable_boundary(&mut crossing, &mut spine, &mut director, &far);
    let pre_crash_milestones = spine.world().milestones().to_vec();
    drop(crossing);
    // THE BACKUP of the unconfirmed state — the verification's own
    // scratch recovery already proved the pair recovers.
    backup_campaign(&dir.db(), &dir.journal(), &dir.output())
        .expect("the unconfirmed state backs up and verifies");
    // THE OPERATOR'S RESTORE into an isolated directory (never the
    // source, never a live campaign): the pair recovered through the
    // real B4 machinery — the journal replay re-installs the
    // deactivation, the captures pending, the milestones exact.
    let restore = dir.0.join("restore");
    std::fs::create_dir(&restore).unwrap();
    std::fs::copy(dir.output().join("store.db"), restore.join("store.db")).unwrap();
    std::fs::copy(dir.output().join("journal.t1"), restore.join("journal.t1")).unwrap();
    let (spine_r, director_r, mut crossing_r) = SessionCrossing::recover_at(
        &StoreLocation::Database(restore.join("store.db")),
        &restore.join("journal.t1"),
        "unconfirmed-campaign",
    )
    .expect("the restored pair recovers");
    assert_eq!(
        director_r.levels()[4],
        LodLevel::Dormant,
        "the plan re-installed"
    );
    assert_eq!(
        director_r.states()[4].episode,
        1,
        "the episode frontier preserved"
    );
    assert!(
        director_r.ledger().pending_total() > 0,
        "the journaled-but-unconfirmed captures pending — nothing stranded"
    );
    assert_eq!(
        spine_r.world().milestones(),
        &pre_crash_milestones[..],
        "the recovery reconstructs the milestones exactly — no double count"
    );
    // THE EXACT-ONCE RE-DRIVE over the restored pair: the canonical
    // confirmation succeeds and captures the region-4 award — the
    // backup pair is not merely recoverable but confirmable.
    let CommitOutcome::Confirmed(receipt) = crossing_r.commit_canonical().unwrap() else {
        panic!("the re-drive over the restored pair confirms");
    };
    assert!(receipt.keys.contains(&ConsequenceId::new(4, 1, 4)));
}

#[test]
fn incomplete_corrupt_and_tampered_sets_are_refused() {
    let near = near_region_4();
    // A small valid campaign and its verified backup.
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("refusals");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(dir.db()),
        journal,
        "refusal-campaign",
    )
    .unwrap();
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    crossing.checkpoint().unwrap();
    drop(crossing);
    let output = dir.output();
    backup_campaign(&dir.db(), &dir.journal(), &output).unwrap();
    // (a) INCOMPLETE: the captured files without the manifest — the
    // interrupted-copy case (the manifest is written last; its
    // absence means the capture never completed).
    let set = dir.0.join("set-no-manifest");
    std::fs::create_dir(&set).unwrap();
    std::fs::copy(output.join("store.db"), set.join("store.db")).unwrap();
    std::fs::copy(output.join("journal.t1"), set.join("journal.t1")).unwrap();
    assert!(matches!(
        verify_backup(&set),
        Err(BackupError::Incomplete { .. })
    ));
    // (b) MANIFEST CORRUPT: the truncated manifest fails its wire
    // decode — nothing is guessed.
    let set = dir.0.join("set-truncated-manifest");
    std::fs::create_dir(&set).unwrap();
    std::fs::copy(output.join("store.db"), set.join("store.db")).unwrap();
    std::fs::copy(output.join("journal.t1"), set.join("journal.t1")).unwrap();
    let mut manifest = std::fs::read(output.join("MANIFEST")).unwrap();
    manifest.truncate(manifest.len() - 5);
    std::fs::write(set.join("MANIFEST"), manifest).unwrap();
    assert!(matches!(
        verify_backup(&set),
        Err(BackupError::ManifestCorrupt { .. })
    ));
    // (c) TAMPERED JOURNAL: a trailing byte appended after the
    // binding — the hash mismatch refuses the set.
    let set = dir.0.join("set-tampered-journal");
    std::fs::create_dir(&set).unwrap();
    std::fs::copy(output.join("store.db"), set.join("store.db")).unwrap();
    std::fs::copy(output.join("MANIFEST"), set.join("MANIFEST")).unwrap();
    let mut journal_bytes = std::fs::read(output.join("journal.t1")).unwrap();
    journal_bytes.push(0xff);
    std::fs::write(set.join("journal.t1"), journal_bytes).unwrap();
    assert!(matches!(
        verify_backup(&set),
        Err(BackupError::Incoherent { .. })
    ));
    // (d) TRUNCATED DATABASE: a torn capture fails the chain
    // validation — the medium's own fail-closed open.
    let set = dir.0.join("set-truncated-db");
    std::fs::create_dir(&set).unwrap();
    std::fs::copy(output.join("journal.t1"), set.join("journal.t1")).unwrap();
    std::fs::copy(output.join("MANIFEST"), set.join("MANIFEST")).unwrap();
    let mut db_bytes = std::fs::read(output.join("store.db")).unwrap();
    db_bytes.truncate(db_bytes.len() - 64);
    std::fs::write(set.join("store.db"), db_bytes).unwrap();
    assert!(verify_backup(&set).is_err(), "the torn database is refused");
}

#[test]
fn mixed_time_pairs_are_refused() {
    let near = near_region_4();
    let far = far_from_region_4();
    // ONE campaign, TWO backups at different chain states.
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("mixed");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(dir.db()),
        journal,
        "mixed-campaign",
    )
    .unwrap();
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    crossing.checkpoint().unwrap();
    drop(crossing);
    let set_a = dir.0.join("backup-a");
    backup_campaign(&dir.db(), &dir.journal(), &set_a).unwrap();
    // The campaign continues — the chain and the journal both move.
    let (mut spine, mut director, mut crossing) = SessionCrossing::recover_at(
        &StoreLocation::Database(dir.db()),
        &dir.journal(),
        "mixed-campaign",
    )
    .unwrap();
    durable_boundary(&mut crossing, &mut spine, &mut director, &far);
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    crossing.checkpoint().unwrap();
    drop(crossing);
    let set_b = dir.0.join("backup-b");
    backup_campaign(&dir.db(), &dir.journal(), &set_b).unwrap();
    // Each set verifies on its own.
    assert!(verify_backup(&set_a).is_ok());
    assert!(verify_backup(&set_b).is_ok());
    // MIXED TIME: A's database with B's journal under A's manifest —
    // the journal-hash binding refuses it.
    let mixed = dir.0.join("mixed-journal");
    std::fs::create_dir(&mixed).unwrap();
    std::fs::copy(set_a.join("store.db"), mixed.join("store.db")).unwrap();
    std::fs::copy(set_a.join("MANIFEST"), mixed.join("MANIFEST")).unwrap();
    std::fs::copy(set_b.join("journal.t1"), mixed.join("journal.t1")).unwrap();
    assert!(matches!(
        verify_backup(&mixed),
        Err(BackupError::Incoherent { .. })
    ));
    // MIXED TIME: A's files under B's manifest — the head binding
    // refuses it.
    let mixed = dir.0.join("mixed-manifest");
    std::fs::create_dir(&mixed).unwrap();
    std::fs::copy(set_a.join("store.db"), mixed.join("store.db")).unwrap();
    std::fs::copy(set_a.join("journal.t1"), mixed.join("journal.t1")).unwrap();
    std::fs::copy(set_b.join("MANIFEST"), mixed.join("MANIFEST")).unwrap();
    assert!(matches!(
        verify_backup(&mixed),
        Err(BackupError::Incoherent { .. })
    ));
}

#[test]
fn live_session_holding_the_journal_refuses_the_backup() {
    // THE REVIEW CORRECTIVE (Finding 3), the journal half of the
    // boundary: a live session (a held T1 journal — every crossing
    // holds its sidecar lock for its lifetime) must not silently
    // produce an allegedly coherent backup: the boundary's
    // try-acquisition refuses, and nothing is captured.
    let near = near_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("live-session");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing =
        SessionCrossing::open_at(&StoreLocation::Database(dir.db()), journal, "live-campaign")
            .unwrap();
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    crossing.checkpoint().unwrap();
    drop(crossing);
    // THE LIVE SESSION: an open T1Journal on the campaign journal —
    // exactly what every live crossing holds — takes the sidecar
    // lock for its lifetime.
    let live = T1Journal::open(dir.journal()).unwrap();
    let refusal = backup_campaign(&dir.db(), &dir.journal(), &dir.output()).unwrap_err();
    assert!(matches!(refusal, BackupError::Quiescence { .. }));
    assert!(
        !dir.output().exists(),
        "nothing was captured — the boundary refused before any capture work"
    );
    drop(live);
    // With the session gone, the same backup succeeds.
    backup_campaign(&dir.db(), &dir.journal(), &dir.output())
        .expect("the quiescent backup succeeds after the session closes");
}

#[test]
fn concurrent_canonical_writer_never_yields_a_coherent_backup() {
    // THE CANONICAL-WRITE HALF OF THE BOUNDARY (the review corrective,
    // Finding 3, with the Ubuntu-incident correction of 2026-10-27, run
    // 40580374199): a writer outside the journal discipline (a raw
    // medium append — exactly what the head-stability verification
    // targets) racing the capture. The safety property is that the
    // backup NEVER yields an INCOHERENT usable set: an in-window
    // committed mutation refuses (Quiescence / Contention /
    // Incoherent — each with its own proof); a genuinely quiescent
    // interval may legitimately succeed, and that success is admitted
    // ONLY with independent verification and provenance (the reported
    // head must be a real source state). Writer ACTIVITY alone —
    // proven by the readiness handshake and the counters — is never
    // conflated with an in-window committed mutation.
    let near = near_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("racing-writer");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(dir.db()),
        journal,
        "racing-campaign",
    )
    .unwrap();
    run(&mut spine, &mut director, &near, 100);
    // Enough distinct publications that the capture window (the
    // checkpoint + VACUUM INTO) is real.
    for _ in 0..4 {
        run(&mut spine, &mut director, &near, 1);
        crossing.publish_snapshot(&spine, &director).unwrap();
    }
    crossing.checkpoint().unwrap();
    drop(crossing);
    // THE CONCURRENT WRITER: a thread appending content-bearing
    // revisions to the source database continuously (no journal —
    // out-of-discipline by construction) while the backup captures.
    let db_path = dir.db();
    let (start_head, start_epoch) = {
        let mut probe = SqliteMedium::open_read_only(&db_path).unwrap();
        let summary = probe.validate().unwrap();
        (summary.head, summary.height)
    };
    // The writer runs until the backup RETURNS (the 10,000 cap only
    // a never-hang guard): the capture window cannot be append-free —
    // the first CI run exposed the fixed-count version's timing
    // dependence (a fast runner finished all appends before the
    // backup's boundary reads, and the backup then correctly captured
    // the post-race quiescent state). The continuous writer makes the
    // race REAL on every machine — but, as the Ubuntu CI failure
    // (run 40580374199) proved, a real race does NOT guarantee a
    // committed mutation INSIDE the protected interval: on a loaded
    // runner the spawned thread may not be scheduled before the
    // backup completes, and a coherent snapshot of the momentarily
    // quiescent source is then the CORRECT outcome. The corrected
    // oracle below therefore distinguishes writer ACTIVITY (proven by
    // the readiness handshake and the attempt counters) from an
    // IN-WINDOW committed mutation (proven only by the specific
    // refusal classes) — and admits a successful backup ONLY when it
    // is independently verified and its chain head is a real source
    // state (the pre-writer head or one of the writer's committed
    // heads, recorded in the shared vector).
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer_stop = stop.clone();
    // The deterministic writer-activity evidence (the CI corrective):
    // every append attempt and every ACCEPTED append are counted —
    // the race is proven firsthand, never assumed from thread
    // scheduling. The READINESS handshake makes the aliveness proof
    // independent of host scheduling: the main thread waits (bounded)
    // for the writer's first attempt BEFORE starting the backup, so
    // `attempts > 0` no longer depends on whether the spawned thread
    // was scheduled — while proving nothing about WHERE any commit
    // landed (that remains the refusal classes' job).
    let attempts = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let accepted = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let writer_attempts = attempts.clone();
    let writer_accepted = accepted.clone();
    // The writer's committed heads, recorded for the success-path
    // provenance check (a synchronized, inspectable structure).
    let committed_heads = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let writer_heads = committed_heads.clone();
    let ready = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer_ready = ready.clone();
    let writer = std::thread::spawn(move || {
        let mut medium = SqliteMedium::open(db_path).unwrap();
        let mut head = start_head;
        let mut epoch = start_epoch;
        let mut index = 0u64;
        while !writer_stop.load(std::sync::atomic::Ordering::Relaxed) && index < 10_000 {
            writer_attempts.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            writer_ready.store(true, std::sync::atomic::Ordering::SeqCst);
            let mut enc = Encoder::new();
            enc.write_str("sektor7/engine-slice/backup-race/1");
            enc.write_bytes(&index.to_le_bytes());
            let object = StoredObject::new(enc.into_bytes()).unwrap();
            let record = RevisionRecord::regular(head, epoch, 10_000 + index)
                .with_idempotency_key(format!("race-{index}").into_bytes())
                .with_content_refs(vec![object.hash()]);
            match medium.append(&record, std::slice::from_ref(&object), Some(head)) {
                Ok(AppendOutcome::Accepted { id, .. }) => {
                    writer_accepted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    writer_heads.lock().unwrap().push(id);
                    head = id;
                    epoch += 1;
                }
                Ok(other) => panic!("the race append must be accepted, got {other:?}"),
                // A lock-level contention with the backup's own write
                // operations (the checkpoint): the append did not
                // happen — skip this record and keep writing (the
                // parent and its epoch are unchanged).
                Err(MediumError::Contention { .. }) => {}
                Err(other) => panic!("the race append failed: {other}"),
            }
            index += 1;
        }
    });
    // The bounded readiness handshake: the writer has made at least
    // one append attempt before the backup starts (aliveness —
    // never an in-window-mutation claim).
    let handshake = Instant::now() + std::time::Duration::from_secs(10);
    while !ready.load(std::sync::atomic::Ordering::SeqCst) {
        if Instant::now() >= handshake {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
            writer.join().unwrap();
            panic!("the racing writer never became ready");
        }
        std::hint::spin_loop();
    }
    let result = backup_campaign(&dir.db(), &dir.journal(), &dir.output());
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    writer.join().unwrap();
    // The writer demonstrably ran (the handshake made this
    // deterministic) — aliveness, never an in-window-mutation proof.
    assert!(
        attempts.load(std::sync::atomic::Ordering::Relaxed) > 0,
        "the concurrent writer demonstrably ran"
    );
    // THE CORRECTED OUTCOME ORACLE: the safety property is that the
    // backup NEVER yields an incoherent usable set. A refusal is the
    // boundary at work; a success is admissible ONLY as an
    // independently verified coherent snapshot of a REAL source
    // state — never merely because the function returned Ok, and
    // never with the fabricated claim that the writer did not run.
    match result {
        Err(refusal) => {
            // THE REFUSAL CLASSES — three legitimate fail-closed
            // outcomes of the one boundary. Quiescence: the canonical
            // head moved across the stability reads (a committed
            // mutation INSIDE the capture). Contention: the capture's
            // TRUNCATE checkpoint contended the writer's SQLite write
            // lock. Incoherent (the macOS CI evidence, run
            // 40445534468): the writer committed BETWEEN the source
            // validation and the first head read — the stability pair
            // then straddles a quiet interval while the captured chain
            // differs from the pre-capture validated summary, and the
            // audit refuses the set BEFORE any manifest. The
            // Incoherent admission is constrained to exactly the
            // proven race condition and carries its committed-mutation
            // proof; every other outcome remains a failure.
            match &refusal {
                BackupError::Quiescence { .. }
                | BackupError::Medium(MediumError::Contention { .. }) => {}
                BackupError::Incoherent { detail } => {
                    assert!(
                        detail.contains(
                            "the captured database does not validate to the source chain"
                        ),
                        "only the proven race condition's Incoherent is admitted: {detail}"
                    );
                    assert!(
                        accepted.load(std::sync::atomic::Ordering::Relaxed) > 0,
                        "the Incoherent refusal requires a committed concurrent revision — \
                         the captured chain differs from the validated source chain"
                    );
                }
                other => panic!("the refusal is the boundary at work: {other:?}"),
            }
            // A refused backup never publishes a completion manifest
            // (the manifest is written LAST — every refusal above
            // precedes it) and is never usable: the verification path
            // refuses the set.
            assert!(
                !dir.output().join("MANIFEST").is_file(),
                "the refused backup never publishes a completion manifest"
            );
            let verification = verify_backup(&dir.output());
            assert!(
                matches!(verification, Err(BackupError::Incomplete { .. })),
                "the refused set is refused by the verification path (the manifest is \
                 absent — the capture never completed): {verification:?}"
            );
        }
        Ok(report) => {
            // THE SUCCESS PATH — a coherent snapshot of a genuinely
            // quiescent interval: admissible ONLY with independent
            // verification AND provenance. The reported head must be
            // a REAL source state — the pre-writer head (the writer's
            // commits all landed outside the protected interval) or
            // one of the writer's committed heads (recorded by the
            // writer thread) — and the set must pass the real
            // verification (the manifest, the re-validation, the
            // journal rescan, and the isolated-scratch B4 recovery).
            let verification = verify_backup(&dir.output());
            assert!(
                verification.is_ok(),
                "a successful backup must verify: {verification:?}"
            );
            let known_heads = committed_heads.lock().unwrap();
            let head_is_real =
                report.summary.head == start_head || known_heads.contains(&report.summary.head);
            assert!(
                head_is_real,
                "the reported head {} is a real source state (the pre-writer head \
                 {} or one of the {} committed writer heads)",
                report.summary.head,
                start_head,
                known_heads.len()
            );
            // Never the fabricated converse claim: the writer DID run
            // (the handshake and the counters prove activity); the
            // success proves only that no committed mutation landed
            // inside the protected interval — the boundary held.
        }
    }
}

/// The DETERMINISTIC QUIESCENT-SUCCESS regression (the Ubuntu CI
/// incident's lesson, run 40580374199): an independent writer that
/// CANNOT commit until after the backup completes must never cause a
/// refusal — the backup succeeds, verifies, and captures the known
/// quiescent source exactly; a LATER writer commit does not
/// retroactively invalidate the captured snapshot. The writer waits
/// on a bounded go/stop handshake (a channel receive with a timeout
/// plus a hard wall-clock cap) — it can never remain permanently
/// blocked on a test failure.
#[test]
fn quiescent_source_backup_succeeds_and_later_writes_do_not_invalidate() {
    let (mut spine, mut director) = scenario_pair(150, &near_region_4());
    let dir = TestDir::new("quiescent-success");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(dir.db()),
        journal,
        "quiescent-campaign",
    )
    .unwrap();
    run(&mut spine, &mut director, &near_region_4(), 100);
    for _ in 0..4 {
        run(&mut spine, &mut director, &near_region_4(), 1);
        crossing.publish_snapshot(&spine, &director).unwrap();
    }
    crossing.checkpoint().unwrap();
    drop(crossing);
    // The known quiescent source head, read before the writer exists.
    let quiescent_head = {
        let mut probe = SqliteMedium::open_read_only(dir.db()).unwrap();
        probe.validate().unwrap().head
    };
    // The gated writer: it cannot commit until the test releases the
    // go signal AFTER the backup completes (or exits on the stop
    // signal / the 60-second safety cap — never permanently blocked).
    let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer_stop = stop.clone();
    let committed = std::sync::Arc::new(std::sync::Mutex::new(Option::<Hash>::None));
    let writer_committed = committed.clone();
    let writer_db_path = dir.db();
    let writer = std::thread::spawn(move || {
        let started = Instant::now();
        loop {
            if writer_stop.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            if Instant::now() - started > std::time::Duration::from_secs(60) {
                return;
            }
            match go_rx.recv_timeout(std::time::Duration::from_millis(50)) {
                Ok(()) => break,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
        // Released: one real commit onto the source.
        let mut medium = SqliteMedium::open(&writer_db_path).unwrap();
        let mut enc = Encoder::new();
        enc.write_str("sektor7/engine-slice/backup-race/1");
        enc.write_bytes(&0u64.to_le_bytes());
        let object = StoredObject::new(enc.into_bytes()).unwrap();
        let (head, epoch) = {
            let mut probe = SqliteMedium::open_read_only(&writer_db_path).unwrap();
            let summary = probe.validate().unwrap();
            (summary.head, summary.height)
        };
        let record = RevisionRecord::regular(head, epoch, 20_000)
            .with_idempotency_key(b"quiescent-later-write".to_vec())
            .with_content_refs(vec![object.hash()]);
        match medium.append(&record, std::slice::from_ref(&object), Some(head)) {
            Ok(AppendOutcome::Accepted { id, .. }) => {
                *writer_committed.lock().unwrap() = Some(id);
            }
            Ok(other) => panic!("the later write must be accepted, got {other:?}"),
            Err(other) => panic!("the later write failed: {other}"),
        }
    });
    // The backup over the quiescent source: it MUST succeed.
    let report = backup_campaign(&dir.db(), &dir.journal(), &dir.output()).expect(
        "the quiescent backup succeeds — a gated writer that has not committed \
                 is not a boundary violation",
    );
    // (1) The backup succeeded; (2) the verification succeeds (the
    // manifest, the re-validation, the journal rescan, the
    // isolated-scratch recovery).
    assert!(
        verify_backup(&dir.output()).is_ok(),
        "the quiescent set verifies"
    );
    // (3) The captured head matches the known quiescent source.
    assert_eq!(
        report.summary.head, quiescent_head,
        "the captured head is the known quiescent source head"
    );
    // (4) The preserved source/journal pair is coherent (the
    // verification's scratch recovery already proved the pair; the
    // summary is a validated chain).
    assert_eq!(report.summary.campaign_id, "quiescent-campaign");
    // Release the writer, wait for its commit (bounded by the join —
    // the writer exits within the cap on every path).
    go_tx.send(()).unwrap();
    writer.join().unwrap();
    // (5) A later independent writer commit does not retroactively
    // invalidate the captured snapshot: the set STILL verifies and
    // the captured head is unchanged.
    let later = committed
        .lock()
        .unwrap()
        .expect("the later write committed");
    assert_ne!(later, quiescent_head, "the source head genuinely moved");
    assert!(
        verify_backup(&dir.output()).is_ok(),
        "the later source write does not invalidate the captured snapshot"
    );
    let recheck = {
        let mut probe = SqliteMedium::open_read_only(dir.output().join("store.db")).unwrap();
        probe.validate().unwrap().head
    };
    assert_eq!(
        recheck, quiescent_head,
        "the captured database is untouched by the later source write"
    );
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
}

#[test]
fn hand_crafted_manifests_and_wrong_bindings_are_refused() {
    // THE REVIEW CORRECTIVES (Finding 3 + the final contract
    // completion): a manifest of an older wire version (v1 or the
    // corrective-era v2) is refused by the version check — never
    // silently reinterpreted — and a v3 manifest whose last-committed
    // binding does not match the actual journal is refused by the
    // re-scan.
    let near = near_region_4();
    let far = far_from_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("hand-crafted");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(dir.db()),
        journal,
        "binding-campaign",
    )
    .unwrap();
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    // A durable boundary — the journal carries committed
    // transactions (a non-trivial last-committed binding).
    durable_boundary(&mut crossing, &mut spine, &mut director, &far);
    drop(crossing);
    let report = backup_campaign(&dir.db(), &dir.journal(), &dir.output()).unwrap();
    let journal_len = std::fs::metadata(dir.output().join("journal.t1"))
        .unwrap()
        .len();
    // (a) A v1-shaped manifest (no boundary evidence, no journal
    // bindings): the version check refuses it.
    let set = dir.0.join("set-v1-manifest");
    std::fs::create_dir(&set).unwrap();
    std::fs::copy(dir.output().join("store.db"), set.join("store.db")).unwrap();
    std::fs::copy(dir.output().join("journal.t1"), set.join("journal.t1")).unwrap();
    let mut enc = Encoder::new();
    enc.write_str(BACKUP_MANIFEST_DOMAIN);
    enc.write_u32(1);
    enc.write_bytes(report.summary.head.as_bytes());
    enc.write_bytes(report.journal_sha256.as_bytes());
    std::fs::write(set.join("MANIFEST"), enc.into_bytes()).unwrap();
    assert!(matches!(
        verify_backup(&set),
        Err(BackupError::ManifestCorrupt { .. })
    ));
    // (a2) A v2-SHAPED manifest (the corrective-era field set): the
    // version check refuses it — a v2 manifest is never silently
    // reinterpreted as v3 (the final review's requirement).
    let set = dir.0.join("set-v2-manifest");
    std::fs::create_dir(&set).unwrap();
    std::fs::copy(dir.output().join("store.db"), set.join("store.db")).unwrap();
    std::fs::copy(dir.output().join("journal.t1"), set.join("journal.t1")).unwrap();
    let mut enc = Encoder::new();
    enc.write_str(BACKUP_MANIFEST_DOMAIN);
    enc.write_u32(2);
    enc.write_bytes(report.summary.head.as_bytes());
    enc.write_bytes(report.journal_sha256.as_bytes());
    std::fs::write(set.join("MANIFEST"), enc.into_bytes()).unwrap();
    assert!(matches!(
        verify_backup(&set),
        Err(BackupError::ManifestCorrupt { .. })
    ));
    // (b) A v3 manifest with a WRONG last-committed binding — the
    // journal re-scan refuses it.
    let set = dir.0.join("set-wrong-tx");
    std::fs::create_dir(&set).unwrap();
    std::fs::copy(dir.output().join("store.db"), set.join("store.db")).unwrap();
    std::fs::copy(dir.output().join("journal.t1"), set.join("journal.t1")).unwrap();
    let wrong_tx = Hash::from_bytes(&[7u8; 32]).unwrap();
    let mut enc = Encoder::new();
    enc.write_str(BACKUP_MANIFEST_DOMAIN);
    enc.write_u32(3);
    enc.write_bytes(report.summary.head.as_bytes());
    enc.write_bytes(report.journal_sha256.as_bytes());
    enc.write_u64(report.summary.records);
    enc.write_str("binding-campaign");
    enc.write_bytes(wrong_tx.as_bytes());
    enc.write_u64(journal_len);
    enc.write_str("/the/source/journal.t1");
    enc.write_u64(1);
    enc.write_u32(1);
    enc.write_u32(1);
    enc.write_u32(1);
    std::fs::write(set.join("MANIFEST"), enc.into_bytes()).unwrap();
    assert!(matches!(
        verify_backup(&set),
        Err(BackupError::Incoherent { .. })
    ));
    // The REAL set still verifies on its own.
    assert!(verify_backup(&dir.output()).is_ok());
}

#[test]
fn manifest_v3_contract_fields_portability_and_bounds() {
    // THE FINAL REVIEW'S CONTRACT COMPLETION: the v3 manifest carries
    // the source-journal identity (PROVENANCE — the journal actually
    // selected and locked; never a restoration requirement: a moved
    // set verifies and restores anywhere) and the capture timestamp
    // (OBSERVATIONAL — never ordering or durability evidence), with
    // presence and bounds enforced at the decode.
    let near = near_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("v3-contract");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing =
        SessionCrossing::open_at(&StoreLocation::Database(dir.db()), journal, "v3-campaign")
            .unwrap();
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    crossing.checkpoint().unwrap();
    drop(crossing);
    let report = backup_campaign(&dir.db(), &dir.journal(), &dir.output()).unwrap();
    let journal_len = std::fs::metadata(dir.output().join("journal.t1"))
        .unwrap()
        .len();
    // The real set's manifest is a v3 (the decode requires the new
    // fields — the round-trip proof) and verifies, including its
    // isolated-scratch restoration.
    assert!(verify_backup(&dir.output()).is_ok());
    // The hand-encoded v3 helper: the correct bindings plus the
    // caller-chosen source-journal identity and capture timestamp.
    let encode_v3 = |source_journal: &str, captured_at: u64| {
        let last_tx = T1Journal::scan_file(dir.output().join("journal.t1"))
            .unwrap()
            .committed
            .last()
            .map(|transaction| transaction.id.0)
            .unwrap_or_else(|| Hash::from_bytes(&[0u8; 32]).unwrap());
        let mut enc = Encoder::new();
        enc.write_str(BACKUP_MANIFEST_DOMAIN);
        enc.write_u32(3);
        enc.write_bytes(report.summary.head.as_bytes());
        enc.write_bytes(report.journal_sha256.as_bytes());
        enc.write_u64(report.summary.records);
        enc.write_str("v3-campaign");
        enc.write_bytes(last_tx.as_bytes());
        enc.write_u64(journal_len);
        enc.write_str(source_journal);
        enc.write_u64(captured_at);
        enc.write_u32(1);
        enc.write_u32(1);
        enc.write_u32(1);
        enc.into_bytes()
    };
    // PORTABILITY: a manifest naming a DIFFERENT source journal (the
    // set moved between machines) still verifies — the identity is
    // provenance, never a restoration requirement — including the
    // full scratch restoration inside verify_backup.
    let set = dir.0.join("set-moved");
    std::fs::create_dir(&set).unwrap();
    std::fs::copy(dir.output().join("store.db"), set.join("store.db")).unwrap();
    std::fs::copy(dir.output().join("journal.t1"), set.join("journal.t1")).unwrap();
    std::fs::write(
        set.join("MANIFEST"),
        encode_v3(
            "/another/machine/campaign/journal.t1",
            1_700_000_000_000_000_000,
        ),
    )
    .unwrap();
    assert!(
        verify_backup(&set).is_ok(),
        "the moved set verifies and restores — the source-journal identity is provenance"
    );
    // PRESENCE: an EMPTY source-journal identity is refused.
    let set = dir.0.join("set-empty-identity");
    std::fs::create_dir(&set).unwrap();
    std::fs::copy(dir.output().join("store.db"), set.join("store.db")).unwrap();
    std::fs::copy(dir.output().join("journal.t1"), set.join("journal.t1")).unwrap();
    std::fs::write(set.join("MANIFEST"), encode_v3("", 1)).unwrap();
    assert!(matches!(
        verify_backup(&set),
        Err(BackupError::ManifestCorrupt { .. })
    ));
    // BOUNDS: an over-long source-journal identity is refused (the
    // wire bound).
    let set = dir.0.join("set-overlong-identity");
    std::fs::create_dir(&set).unwrap();
    std::fs::copy(dir.output().join("store.db"), set.join("store.db")).unwrap();
    std::fs::copy(dir.output().join("journal.t1"), set.join("journal.t1")).unwrap();
    let overlong = "j".repeat(5000);
    std::fs::write(set.join("MANIFEST"), encode_v3(&overlong, 1)).unwrap();
    assert!(matches!(
        verify_backup(&set),
        Err(BackupError::ManifestCorrupt { .. })
    ));
}

#[test]
fn a_bound_sqlite_campaign_backs_up_verifies_and_restores_in_place() {
    // PERSIST-02's public-API witness (the audit's reproduction
    // shape): `open_bound_bootstrap` on a fresh SQLite store, a valid
    // session snapshot published, the crossing dropped, then
    // `backup_campaign`. The unfixed tool refused `Incoherent` — the
    // legacy header dispatched at a bound journal (expected
    // `sektor7/engine-persist/journal/1`, observed
    // `sektor7/engine-persist/journal-bound/1`) — and a
    // header-dispatch fix alone would still fail the mandatory
    // scratch verification (the ordinary bound recovery refuses a
    // different path). The fixed contract proven here: the capture
    // DETECTS the canonical binding in the captured database, scans
    // the journal through the identity-checked bound scanner, binds
    // the set's provenance in a version-4 manifest, and proves it
    // restorable through the ISOLATED resolver before `Ok`.
    let near = near_region_4();
    let far = far_from_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("bound-unrotated");
    let mut crossing = SessionCrossing::open_bound_bootstrap(
        &StoreLocation::Database(dir.db()),
        &dir.journal(),
        "bound-unrotated-campaign",
    )
    .expect("the bound bootstrap opens the fresh SQLite campaign");
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    durable_boundary(&mut crossing, &mut spine, &mut director, &far);
    durable_boundary(&mut crossing, &mut spine, &mut director, &near);
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    let CommitOutcome::Confirmed(_) = crossing.commit_canonical().unwrap() else {
        panic!("the bound campaign confirms before the close");
    };
    crossing.checkpoint().unwrap();
    drop(crossing);
    let summary_before = SqliteMedium::open_read_only(dir.db())
        .unwrap()
        .validate()
        .unwrap();
    // THE BACKUP — the bound capture, binding, and isolated
    // verification (the set is usable only after the real recovery
    // over the scratch pair succeeds).
    let report = backup_campaign(&dir.db(), &dir.journal(), &dir.output())
        .expect("the bound SQLite campaign captures, binds, and verifies");
    assert_eq!(
        report.summary, summary_before,
        "the captured chain is the source's"
    );
    assert_eq!(report.summary.campaign_id, "bound-unrotated-campaign");
    assert!(
        dir.output().join("MANIFEST").is_file(),
        "the manifest exists (written last)"
    );
    // The re-verification is idempotent — the set stands.
    let again = verify_backup(&dir.output()).expect("the completed bound set re-verifies");
    assert_eq!(again, summary_before);
    // The source campaign is intact and still recoverable in place
    // through the ordinary machinery (the binding's own root — the
    // ordinary guard is untouched).
    let (_spine, _director, _crossing) = SessionCrossing::recover_at(
        &StoreLocation::Database(dir.db()),
        &dir.journal(),
        "bound-unrotated-campaign",
    )
    .expect("the bound source campaign still recovers at its bound root");
}

/// The installed journal-root binding of a bound campaign's database
/// (the provenance an isolated recovery expects): the chain-verified
/// founding identity and the binding's identities.
fn installed_binding(db: &std::path::Path) -> (Hash, Hash) {
    let mut medium = SqliteMedium::open_read_only(db).unwrap();
    let founding = founding_identity_medium(&mut medium).unwrap();
    let (_id, binding) = find_installed_journal_root_binding(&mut medium, &founding)
        .unwrap()
        .expect("the bound campaign installed its journal-root binding");
    (binding.founding, binding.root_id)
}

#[test]
fn a_rotated_bound_sqlite_source_backs_up_its_selected_generation() {
    // (PERSIST-02) THE ROTATED BOUND SOURCE: the capture must select
    // the pointer's ACTIVE generation (never the retired legacy at
    // the root), the manifest must record the selected generation
    // and the retired generation as the recovery dependency, and the
    // isolated scratch verification must recover the rotated pair
    // (the copy has no pointer — the active resolution is the
    // restored file itself, and the bound header carries the same
    // founding and root identity the binding demands). The explicit
    // restore then rebuilds the campaign IN PLACE at its logical
    // bound root, and the ORDINARY recovery accepts it there.
    let near = near_region_4();
    let far = far_from_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("bound-rotated");
    let mut crossing = SessionCrossing::open_bound_bootstrap(
        &StoreLocation::Database(dir.db()),
        &dir.journal(),
        "bound-rotated-campaign",
    )
    .expect("the bound bootstrap opens the fresh SQLite campaign");
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    // (The pp_b3 lifecycle discipline, compressed to the two
    // classes the rotation must separate.) T1 — the far boundary's
    // deactivation journaled, then CONFIRMED (C1), APPLIED (the near
    // boundary's reactivation), and SUBSUMED below the checkpoint's
    // verified lane boundary (SK+MK) — the confirmed-materialized
    // class the rotation RETIRES. T2 — a second far boundary over
    // the post-reactivation accrual, OUTSTANDING unconfirmed work
    // the rotation must RETAIN. (With nothing retired the re-anchored
    // survivor set is byte-identical to the legacy, and the
    // never-the-stale pin needs the difference observable.)
    durable_boundary(&mut crossing, &mut spine, &mut director, &far);
    let CommitOutcome::Confirmed(_) = crossing.commit_canonical().unwrap() else {
        panic!("the first far boundary confirms");
    };
    durable_boundary(&mut crossing, &mut spine, &mut director, &near);
    run(&mut spine, &mut director, &near, 100);
    crossing
        .publish_checkpoint(&mut spine, &mut director, 10)
        .expect("the checkpoint publishes the lane-boundary anchor");
    run(&mut spine, &mut director, &near, 5);
    crossing.publish_snapshot(&spine, &director).unwrap();
    durable_boundary(&mut crossing, &mut spine, &mut director, &far);
    let rotation = crossing
        .rotate_journal()
        .expect("the bound rotation completes");
    assert!(
        !rotation.retained.is_empty(),
        "the second far boundary's outstanding transaction survives the rotation"
    );
    assert!(
        !rotation.retired.is_empty(),
        "the confirmed-materialized first far boundary is retired (subsumed) — the active \
         journal's bytes genuinely differ from the retired legacy"
    );
    drop(crossing);
    // THE BACKUP of the rotated campaign.
    let report = backup_campaign(&dir.db(), &dir.journal(), &dir.output())
        .expect("the rotated bound campaign captures, binds, and verifies");
    assert_eq!(report.summary.campaign_id, "bound-rotated-campaign");
    // The captured journal IS the active generation (never the
    // retired legacy at the root).
    let captured = std::fs::read(dir.output().join("journal.t1")).unwrap();
    assert_eq!(
        captured,
        std::fs::read(&rotation.new_path).unwrap(),
        "the captured journal is the ACTIVE generation"
    );
    assert_ne!(
        captured,
        std::fs::read(dir.journal()).unwrap(),
        "never the retired legacy journal at the root"
    );
    // THE VERSION-4 PROVENANCE: the selected generation is the
    // pointer's name (not the root's legacy name), and the retired
    // legacy appears as the recovery dependency — the prior owned
    // generation that does NOT travel with the set.
    let provenance = read_bound_provenance(&dir.output())
        .expect("the bound set's manifest decodes")
        .expect("the rotated bound set carries the bound provenance");
    let (founding, root_id) = installed_binding(&dir.output().join("store.db"));
    assert_eq!(provenance.founding, founding);
    assert_eq!(provenance.root_id, root_id);
    assert_eq!(
        provenance.logical_root,
        engine_persist::reclaim::JournalRootBinding::normalize_location(&dir.journal()),
        "the logical bound root is the binding's own location"
    );
    assert_eq!(
        provenance.selected_generation,
        rotation
            .new_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap(),
        "the selected generation is the pointer's active name"
    );
    // The recorded recovery dependencies are EXACTLY the stale set
    // the root's ownership record names at capture (the prior owned
    // generations that do NOT travel with the set).
    let mut stale = engine_persist::rotation::read_journal_generations(&dir.journal())
        .unwrap()
        .into_iter()
        .filter(|name| {
            Some(name.as_str()) != rotation.new_path.file_name().and_then(|name| name.to_str())
        })
        .collect::<Vec<_>>();
    stale.sort();
    assert_eq!(
        provenance.dependency_generations, stale,
        "the recovery dependencies are the root's stale owned generations"
    );
    assert!(
        !provenance.dependency_generations.is_empty(),
        "the rotated campaign owns at least one prior generation"
    );
    // The completed set re-verifies (the isolated scratch recovery
    // over the rotated pair).
    verify_backup(&dir.output()).expect("the rotated bound set re-verifies");
    // THE EXPLICIT RESTORE IN PLACE: the disaster removes the whole
    // campaign (database, journals, pointer, ownership record), and
    // the set rebuilds it at the LOGICAL bound root — the one root
    // the write-once binding authorizes.
    for entry in std::fs::read_dir(dir.0.clone()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            let _ = std::fs::remove_file(&path);
        }
    }
    restore_backup(&dir.output(), &dir.db(), &dir.journal())
        .expect("the rotated bound set restores to its logical bound root");
    // The ORDINARY recovery accepts the restored campaign at the
    // bound root (the binding's location is the root — no resolver
    // needed for the authorized destination), and the retained
    // outstanding work is there to confirm.
    let (mut spine, mut director, mut crossing) = SessionCrossing::recover_at(
        &StoreLocation::Database(dir.db()),
        &dir.journal(),
        "bound-rotated-campaign",
    )
    .expect("the restored rotated campaign recovers at its bound root");
    let CommitOutcome::Confirmed(receipt) = crossing.commit_canonical().unwrap() else {
        panic!("the re-drive over the restored rotated pair confirms");
    };
    assert!(
        !receipt.keys.is_empty(),
        "the rotation's retained outstanding work re-drives over the restored pair"
    );
    // THE SUBSEQUENT MAINTENANCE on the restored rotated copy: the
    // checkpoint anchor + the reclamation plan publication. The
    // restored root owns NO stale generations — the prior generation
    // and the ownership record did not travel (the portable-set
    // policy) — so the plan publishes with NO journal obligations;
    // a plan installed BEFORE the capture whose obligations named
    // the absent generation fails closed at the execution boundary
    // (the bound collector's missing-generation refusal), the
    // documented limitation, never a guess.
    let checkpoint = crossing
        .publish_checkpoint(&mut spine, &mut director, 10)
        .expect("the post-restore maintenance checkpoint publishes");
    let (plan_id, outcome) = crossing
        .publish_reclamation_plan_bound(&checkpoint.mk, 1024, 200)
        .expect("the post-restore maintenance plan publishes");
    assert!(
        matches!(&outcome, PlanPublicationOutcome::Accepted { id } if *id == plan_id),
        "the plan is accepted: {outcome:?}"
    );
    {
        let mut medium = SqliteMedium::open_read_only(dir.db()).unwrap();
        let (_id, plan) = engine_persist::reclaim::find_installed_plan(&mut medium, &checkpoint.mk)
            .unwrap()
            .expect("the plan is installed");
        assert!(
            plan.journal_files.is_empty(),
            "the restored rotated root owns no stale generations — the portable-set policy"
        );
    }
}

#[test]
fn a_bound_set_refuses_foreign_roots_in_recovery_and_restore() {
    // (PERSIST-02) THE FOREIGN-ROOT REJECTION — both guards the
    // audit demands preserved, plus the typed BEFORE-any-output
    // refusal for the unsupported capability:
    // (a) `restore_backup` refuses a bound set whose destination
    //     root is not the logical bound root, and creates NOTHING;
    // (b) the ORDINARY `recover_at` refuses a relocated bound pair
    //     (the location-mismatch guard, unchanged);
    // (c) the ISOLATED resolver recovers the relocated copy when —
    //     and only when — the expected provenance matches the copy's
    //     installed binding;
    // (d) a legacy (version-3) manifest over a bound database is an
    //     incoherent mixed-time pairing (the binding-state
    //     cross-check).
    let near = near_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("bound-foreign-root");
    let mut crossing = SessionCrossing::open_bound_bootstrap(
        &StoreLocation::Database(dir.db()),
        &dir.journal(),
        "bound-foreign-campaign",
    )
    .expect("the bound bootstrap opens the fresh SQLite campaign");
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    crossing.checkpoint().unwrap();
    drop(crossing);
    let report = backup_campaign(&dir.db(), &dir.journal(), &dir.output())
        .expect("the bound campaign backs up");
    let provenance = read_bound_provenance(&dir.output())
        .unwrap()
        .expect("the bound provenance");
    // (a) THE TYPED RESTORE REFUSAL, BEFORE ANY OUTPUT: a foreign
    // destination root is the unsupported relocation-rebind.
    let foreign = dir.0.join("foreign-restore");
    std::fs::create_dir(&foreign).unwrap();
    let refusal = restore_backup(
        &dir.output(),
        &foreign.join("store.db"),
        &foreign.join("journal.t1"),
    )
    .unwrap_err();
    assert!(
        matches!(refusal, BackupError::Unsupported { .. }),
        "the foreign-root restore refuses typed: {refusal:?}"
    );
    assert!(
        foreign.read_dir().unwrap().next().is_none(),
        "the refusal created NO output — the foreign destination is empty"
    );
    // (b) THE ORDINARY RECOVERY'S GUARD: the pair relocated by hand
    //     (the pre-PERSIST-02 operator move) refuses at the
    //     location mismatch — the guard the audit demands preserved.
    let relocated = dir.0.join("relocated");
    std::fs::create_dir(&relocated).unwrap();
    std::fs::copy(dir.output().join("store.db"), relocated.join("store.db")).unwrap();
    std::fs::copy(
        dir.output().join("journal.t1"),
        relocated.join("journal.t1"),
    )
    .unwrap();
    let refusal = match SessionCrossing::recover_at(
        &StoreLocation::Database(relocated.join("store.db")),
        &relocated.join("journal.t1"),
        "bound-foreign-campaign",
    ) {
        Err(refusal) => refusal,
        Ok(_) => panic!("the ordinary recovery must refuse the relocated bound pair"),
    };
    assert!(
        matches!(
            &refusal,
            TransitionError::InstallIncompatible {
                detail: "journal-root/location-mismatch",
                ..
            }
        ),
        "the ordinary recovery refuses the relocated bound pair: {refusal:?}"
    );
    // (c) THE ISOLATED RESOLVER: the SAME relocated copy recovers
    //     with the matching provenance, and refuses with a foreign
    //     one — the provenance gate is the resolver's entire
    //     authorization.
    let (_spine, _director, _crossing) = SessionCrossing::recover_at_isolated(
        &StoreLocation::Database(relocated.join("store.db")),
        &relocated.join("journal.t1"),
        "bound-foreign-campaign",
        &provenance.founding,
        &provenance.root_id,
    )
    .expect("the isolated resolver recovers the relocated copy at the matching provenance");
    let wrong = Hash::from_bytes(&[7u8; 32]).unwrap();
    let refusal = match SessionCrossing::recover_at_isolated(
        &StoreLocation::Database(relocated.join("store.db")),
        &relocated.join("journal.t1"),
        "bound-foreign-campaign",
        &wrong,
        &provenance.root_id,
    ) {
        Err(refusal) => refusal,
        Ok(_) => panic!("the isolated resolver must refuse a foreign provenance"),
    };
    assert!(
        matches!(
            &refusal,
            TransitionError::InstallIncompatible {
                detail: "journal-root/isolated-provenance-mismatch",
                ..
            }
        ),
        "the isolated resolver refuses a foreign provenance: {refusal:?}"
    );
    // (d) THE MIXED-TIME v3 MANIFEST over the bound database: the
    //     binding-state cross-check refuses it as incoherent (no
    //     legitimate such set exists — the pre-PERSIST-02 tool
    //     always refused a bound capture at the legacy scanner).
    let journal_len = std::fs::metadata(dir.output().join("journal.t1"))
        .unwrap()
        .len();
    let (founding, root_id) = installed_binding(&dir.output().join("store.db"));
    let last_tx = engine_persist::journal::scan_bound_file(
        dir.output().join("journal.t1"),
        &founding,
        &root_id,
    )
    .unwrap()
    .committed
    .last()
    .map(|transaction| transaction.id.0)
    .unwrap_or_else(|| Hash::from_bytes(&[0u8; 32]).unwrap());
    let report_summary = report.summary.clone();
    let mut enc = Encoder::new();
    enc.write_str(BACKUP_MANIFEST_DOMAIN);
    enc.write_u32(3);
    enc.write_bytes(report_summary.head.as_bytes());
    enc.write_bytes(report.journal_sha256.as_bytes());
    enc.write_u64(report_summary.records);
    enc.write_str("bound-foreign-campaign");
    enc.write_bytes(last_tx.as_bytes());
    enc.write_u64(journal_len);
    enc.write_str("/the/source/journal.t1");
    enc.write_u64(1);
    enc.write_u32(1);
    enc.write_u32(1);
    enc.write_u32(1);
    std::fs::write(dir.output().join("MANIFEST"), enc.into_bytes()).unwrap();
    let refusal = verify_backup(&dir.output()).unwrap_err();
    assert!(
        matches!(refusal, BackupError::Incoherent { .. }),
        "the v3 manifest over the bound database refuses: {refusal:?}"
    );
}

#[test]
fn a_restored_bound_campaign_continues_like_a_clean_twin() {
    // (PERSIST-02) THE CLEAN-TWIN COMPARISON the audit's acceptance
    // demands: a bound campaign backed up, destroyed, restored in
    // place, and CONTINUED (replay, confirmation, checkpoint, and
    // the maintenance plan publication) matches a clean twin —
    // identical work, never backed up — on every surface a bound
    // campaign's identity makes comparable. (The chain head is NOT
    // comparable by design: the journal-root binding's absolute
    // location descriptor — this very finding's subject — makes the
    // two campaigns' binding records, root IDs, and record
    // identities differ between directories; see the comparison
    // block below.)
    let near = near_region_4();
    let far = far_from_region_4();
    // The pre-backup arc, identical for both campaigns.
    let build = |dir: &TestDir, campaign: &str| -> (Spine<NpcWorld>, RegionDirector) {
        let (mut spine, mut director) = scenario_pair(150, &near);
        let mut crossing = SessionCrossing::open_bound_bootstrap(
            &StoreLocation::Database(dir.db()),
            &dir.journal(),
            campaign,
        )
        .unwrap();
        run(&mut spine, &mut director, &near, 100);
        crossing.publish_snapshot(&spine, &director).unwrap();
        durable_boundary(&mut crossing, &mut spine, &mut director, &far);
        durable_boundary(&mut crossing, &mut spine, &mut director, &near);
        run(&mut spine, &mut director, &near, 100);
        crossing.publish_snapshot(&spine, &director).unwrap();
        let CommitOutcome::Confirmed(_) = crossing.commit_canonical().unwrap() else {
            panic!("the campaign confirms before the close");
        };
        crossing.checkpoint().unwrap();
        (spine, director)
    };
    // The continuation arc, identical for both campaigns: recover
    // (the ordinary bound recovery at the root), replay the far
    // boundary (new deactivations), confirm, checkpoint, and publish
    // the maintenance reclamation plan. The recovered spine and
    // director REPLACE the passed-in pair — the continuation runs
    // on the state the recovery reconstructed, exactly as a
    // restart's would.
    let continue_campaign = |dir: &TestDir,
                             campaign: &str,
                             spine: &mut Spine<NpcWorld>,
                             director: &mut RegionDirector|
     -> (engine_persist::ChainSummary, Hash) {
        let (spine_rec, director_rec, mut crossing) = SessionCrossing::recover_at(
            &StoreLocation::Database(dir.db()),
            &dir.journal(),
            campaign,
        )
        .unwrap();
        *spine = spine_rec;
        *director = director_rec;
        run(spine, director, &near, 50);
        crossing.publish_snapshot(spine, director).unwrap();
        durable_boundary(&mut crossing, spine, director, &far);
        let CommitOutcome::Confirmed(_) = crossing.commit_canonical().unwrap() else {
            panic!("the continuation confirms");
        };
        crossing.checkpoint().unwrap();
        let checkpoint = crossing
            .publish_checkpoint(spine, director, 10)
            .expect("the maintenance checkpoint publishes");
        let (plan_id, outcome) = crossing
            .publish_reclamation_plan_bound(&checkpoint.mk, 1024, 200)
            .expect("the maintenance plan publishes");
        assert!(
            matches!(&outcome, PlanPublicationOutcome::Accepted { id } if *id == plan_id),
            "the plan is accepted: {outcome:?}"
        );
        drop(crossing);
        let summary = SqliteMedium::open_read_only(dir.db())
            .unwrap()
            .validate()
            .unwrap();
        let (founding, root_id) = installed_binding(&dir.db());
        let last_tx = engine_persist::journal::scan_bound_file(dir.journal(), &founding, &root_id)
            .unwrap()
            .committed
            .last()
            .map(|transaction| transaction.id.0)
            .unwrap_or_else(|| Hash::from_bytes(&[0u8; 32]).unwrap());
        (summary, last_tx)
    };
    // THE TWIN: the clean campaign, never backed up.
    let twin = TestDir::new("bound-twin-clean");
    let (mut spine_t, mut director_t) = build(&twin, "bound-twin-campaign");
    let twin_build_summary = SqliteMedium::open_read_only(twin.db())
        .unwrap()
        .validate()
        .unwrap();
    let (twin_summary, twin_last_tx) =
        continue_campaign(&twin, "bound-twin-campaign", &mut spine_t, &mut director_t);
    // THE RESTORED CAMPAIGN: identical work, then the disaster (the
    // whole campaign removed) and the in-place restore.
    let restored = TestDir::new("bound-twin-restored");
    let (mut spine_r, mut director_r) = build(&restored, "bound-twin-campaign");
    let restored_build_summary = SqliteMedium::open_read_only(restored.db())
        .unwrap()
        .validate()
        .unwrap();
    assert_eq!(
        twin_build_summary.records, restored_build_summary.records,
        "the two builds hold the same record count before the divergence surface below"
    );
    backup_campaign(&restored.db(), &restored.journal(), &restored.output())
        .expect("the bound twin backs up and verifies");
    for entry in std::fs::read_dir(restored.0.clone()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            let _ = std::fs::remove_file(&path);
        }
    }
    restore_backup(&restored.output(), &restored.db(), &restored.journal())
        .expect("the bound twin restores in place at its logical bound root");
    let (restored_summary, restored_last_tx) = continue_campaign(
        &restored,
        "bound-twin-campaign",
        &mut spine_r,
        &mut director_r,
    );
    // THE COMPARISON — against the clean twin, on the surfaces a
    // bound campaign's identity makes COMPARABLE. The chain HEAD is
    // deliberately not one of them: the write-once journal-root
    // binding's location descriptor is the campaign's absolute root
    // path (PERSIST-02's own subject), so the twin's binding record
    // — and every record id descends from it — differs BY DESIGN
    // between two directories; head equality is impossible for
    // bound twins and its absence is not restore infidelity. The
    // location-independent surfaces all must agree: the structural
    // chain shape (records, height), the journal's replay frontier
    // (the last committed transaction — a content-derived identity),
    // the recovered world's milestones, the director's levels, and
    // the maintenance plan's publication.
    assert_eq!(
        restored_summary.records, twin_summary.records,
        "the restored campaign's record count is the clean twin's"
    );
    assert_eq!(
        restored_summary.height, twin_summary.height,
        "the restored campaign's chain height is the clean twin's"
    );
    assert_eq!(
        restored_last_tx, twin_last_tx,
        "the restored campaign's journal frontier is the clean twin's \
         (the content-derived transaction identity, location-independent)"
    );
    assert_eq!(
        spine_r.world().milestones(),
        spine_t.world().milestones(),
        "the restored world's milestones are the clean twin's"
    );
    assert_eq!(
        director_r.levels(),
        director_t.levels(),
        "the restored director's levels are the clean twin's"
    );
}

#[test]
fn concurrent_verifications_of_one_set_all_succeed() {
    // The scratch-collision regression (the recurring macOS CI
    // flake): multiple verifications of the SAME backup set run in
    // parallel — the exact shape that collided two scratch names
    // when a coarse clock handed parallel tests the same nanosecond
    // stamp. Every verification now claims its OWN exclusively
    // created scratch (the pid + stamp name, the exclusive
    // create_dir, the bounded AlreadyExists retry) and succeeds;
    // the cleanup removes only the directory that verification
    // claimed.
    let near = near_region_4();
    let far = far_from_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("concurrent-verify");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(dir.db()),
        journal,
        "concurrent-verify",
    )
    .unwrap();
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    durable_boundary(&mut crossing, &mut spine, &mut director, &far);
    drop(crossing);
    backup_campaign(&dir.db(), &dir.journal(), &dir.output()).unwrap();

    let output = dir.output();
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let output = output.clone();
            std::thread::spawn(move || {
                verify_backup(&output).expect("the concurrent verification succeeds");
            })
        })
        .collect();
    for handle in handles {
        handle.join().expect("the verification thread panicked");
    }
}

#[test]
fn the_scratch_claim_retries_a_deterministic_forced_collision() {
    // The deterministic forced-collision regression: a pre-created
    // directory at the forced name makes THIS thread's first claim
    // attempt genuinely collide (AlreadyExists) — the bounded retry
    // then draws a fresh monotonic-counter name, claims it, and the
    // verification SUCCEEDS. The pre-created directory survives
    // untouched (the cleanup removes only the directory the
    // verification claimed). The arm is thread-local, so no parallel
    // verification in this process can steal or observe it.
    let near = near_region_4();
    let far = far_from_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("forced-collision");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(dir.db()),
        journal,
        "forced-collision",
    )
    .unwrap();
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    durable_boundary(&mut crossing, &mut spine, &mut director, &far);
    drop(crossing);
    backup_campaign(&dir.db(), &dir.journal(), &dir.output()).unwrap();

    // The forced collision: the fixed-name directory exists BEFORE
    // the verification's first claim attempt.
    let forced = std::env::temp_dir().join(engine_slice::backup::FORCED_SCRATCH_NAME);
    std::fs::create_dir(&forced).unwrap();
    engine_slice::backup::test_force_next_scratch_collision();

    verify_backup(&dir.output())
        .expect("the forced collision retries and the verification succeeds");

    // The unclaimed directory is never cleaned up, and the retry's
    // own scratch was fully removed.
    assert!(
        forced.is_dir(),
        "the pre-existing directory the verification did not claim is untouched"
    );
    let _ = std::fs::remove_dir_all(&forced);
}
