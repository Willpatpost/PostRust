//! PP-B1 §6.2's backup matrix: the quiescent capture (VACUUM INTO
//! over the TRUNCATE checkpoint + the complete journal), the
//! manifest written last binding the set, the isolated-scratch
//! restoration through the REAL B4 recovery (usable only after that
//! verification), the confirmed-but-unmaterialized journal
//! transactions replaying and re-driving exactly-once over the
//! restored pair, and the refusals — incomplete sets, corrupt
//! manifests, tampered journals, truncated databases, mixed-time
//! pairings, and the never-quiet-overwrite rule.

#![cfg(feature = "sqlite")]

use std::path::{Path, PathBuf};
use std::time::Instant;

use engine_core::{Encoder, LodLevel, PresenceSample, Spine};
use engine_persist::reclaim::{
    PlanPublicationOutcome, find_installed_journal_root_binding, founding_identity_medium,
};
use engine_persist::{
    AppendOutcome, CanonicalMedium, CommitOutcome, ConsequenceId, Hash, MediumError, PipelineError,
    RevisionRecord, SqliteMedium, StoredObject, T1Journal,
};
use engine_slice::backup::{
    BACKUP_MANIFEST_DOMAIN, BackupError, MANIFEST_MAX_FILE_BYTES, MANIFEST_V3_MAX_BYTES,
    backup_campaign, read_asset_inventory, read_bound_provenance, restore_backup, verify_backup,
};
use engine_slice::crossing::{SessionCrossing, TransitionError};
use engine_slice::npc::{NpcConfig, NpcWorld, install_initial_schedules};
use engine_slice::region::{RegionConfig, RegionDirector};
use engine_slice::store::StoreLocation;

mod common;

struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let path = common::temp_root(&format!("s7-pp-b1-backup-{name}"));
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

    /// The FA-21 restore battery's second campaign pair: a legacy
    /// set's output, and the bound campaign's database and output
    /// (Unix-leg-only callers — the battery that uses them is
    /// Unix-gated, so the helpers gate with it).
    #[cfg(unix)]
    fn legacy_output(&self) -> PathBuf {
        self.0.join("legacy-backup-set")
    }

    #[cfg(unix)]
    fn bound_db(&self) -> PathBuf {
        self.0.join("bound-store.db")
    }

    #[cfg(unix)]
    fn bound_output(&self) -> PathBuf {
        self.0.join("bound-backup-set")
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
    let db = engine_persist::sqlite::compat::Connection::open(dir.db()).unwrap();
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
        let db = engine_persist::sqlite::compat::Connection::open(dir.db()).unwrap();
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

// ------------------------------------------------ (FA-22) the manifest's
// campaign-id bound — the canonical founding-record contract

/// A campaign id of an EXACT byte length, ASCII form ('c' repeated).
fn ascii_campaign_id(len: usize) -> String {
    "c".repeat(len)
}

/// A campaign id of an EXACT byte length, multi-byte UTF-8 form:
/// the wire bound counts BYTES, never characters, so the non-ASCII
/// rows hit the same byte boundaries through 3-byte 'あ' with a
/// 2-byte '¢' or 1-byte 'c' tail landing the exact length.
fn utf8_campaign_id(len: usize) -> String {
    let threes = len / 3;
    let mut id = "あ".repeat(threes);
    match len % 3 {
        0 => {}
        1 => id.push('c'),
        _ => id.push('¢'),
    }
    assert_eq!(id.len(), len, "the fixture lands the exact byte length");
    id
}

#[test]
fn the_manifest_campaign_id_bound_is_the_canonical_record_bound() {
    // (FA-22) THE ALIGNMENT: the manifest's campaign-id wire bound
    // IS the founding record's canonical 65,536-byte contract
    // (engine-persist's `MAX_CAMPAIGN_ID_LEN`) — encode never
    // writes what decode refuses. The pre-alignment manifest capped
    // the field at its own 1,024, so a legal 1,025-byte founding
    // ENCODED into a manifest the manifest's own decode then
    // refused: the capture succeeded and the backup's mandatory
    // self-verification failed — the set was written and never
    // usable. Every length below crosses BOTH sides — the real
    // capture (encode) and the re-verification's decode (read) — at
    // the exact byte boundaries: 1,024 (the old cap, legal then and
    // now), 1,025 (the old gap), 65,536 (the canonical bound), and
    // non-ASCII ids whose BYTE lengths hit the same boundaries.
    let near = near_region_4();
    for (label, campaign) in [
        ("ascii-1024", ascii_campaign_id(1024)),
        ("ascii-1025", ascii_campaign_id(1025)),
        ("ascii-65536", ascii_campaign_id(65_536)),
        ("utf8-1025", utf8_campaign_id(1025)),
        ("utf8-65536", utf8_campaign_id(65_536)),
    ] {
        let (mut spine, mut director) = scenario_pair(150, &near);
        let dir = TestDir::new(&format!("campaign-id-{label}"));
        let journal = T1Journal::open(dir.journal()).unwrap();
        let mut crossing =
            SessionCrossing::open_at(&StoreLocation::Database(dir.db()), journal, &campaign)
                .unwrap();
        run(&mut spine, &mut director, &near, 100);
        crossing.publish_snapshot(&spine, &director).unwrap();
        crossing.checkpoint().unwrap();
        drop(crossing);
        let report = backup_campaign(&dir.db(), &dir.journal(), &dir.output())
            .unwrap_or_else(|e| panic!("the {label} campaign id backs up and verifies: {e}"));
        assert_eq!(
            report.summary.campaign_id, campaign,
            "the encode side binds the campaign id: {label}"
        );
        // THE READ SIDE: the re-verification decodes the manifest's
        // campaign id back out of the written bytes (the decode
        // bound is what the pre-alignment cap refused).
        let summary = verify_backup(&dir.output())
            .unwrap_or_else(|e| panic!("the {label} set re-verifies: {e}"));
        assert_eq!(summary.campaign_id, campaign, "the read side: {label}");
        assert_eq!(summary, report.summary, "the summary round-trips: {label}");
    }
    // 65,537 — ONE BYTE OVER the canonical record bound: the
    // founding record itself refuses — at the crossing's own entry
    // (the append's read-back decodes the founding), so the ENCODE
    // side can never produce a manifest carrying the id: the
    // campaign cannot be founded through any public boundary. The
    // typed refusal is the record's own limit, and nothing the
    // attempt created remains beyond the fresh-path open's own
    // database file (no output directory, no lock sidecar).
    let campaign = ascii_campaign_id(65_537);
    let dir = TestDir::new("campaign-id-65537");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let refusal =
        match SessionCrossing::open_at(&StoreLocation::Database(dir.db()), journal, &campaign) {
            Err(refusal) => refusal,
            Ok(_) => {
                panic!("a campaign id over the canonical record bound must refuse at founding")
            }
        };
    assert!(
        matches!(
            &refusal,
            PipelineError::Medium(MediumError::Format(engine_core::SaveError::Limit {
                section,
                value,
                max,
                ..
            })) if section == &"revision-record" && *value == 65_537 && *max == 65_536
        ),
        "the over-bound campaign id refuses at the record's own bound: {refusal:?}"
    );
    assert!(
        !dir.output().exists(),
        "the refused founding created no backup output"
    );
    // (The journal's own sidecar lock is the `T1Journal::open` the
    // test itself performed — the backup was never reached, and the
    // PR-2 alias witness owns the boundary-creation discipline.)
    // THE READ SIDE at 65,537: a hand-encoded manifest over a REAL
    // captured pair refuses at the manifest's own decode bound —
    // BEFORE any coherence check could name a different cause (the
    // campaign id is the FIRST length-prefixed field after the
    // fixed-width ones, so an over-bound id refuses at the decode's
    // own limit, exactly as the record's decode does).
    let dir = TestDir::new("campaign-id-65537-read");
    let (mut spine, mut director) = scenario_pair(150, &near);
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing =
        SessionCrossing::open_at(&StoreLocation::Database(dir.db()), journal, "read-bound")
            .unwrap();
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    crossing.checkpoint().unwrap();
    drop(crossing);
    backup_campaign(&dir.db(), &dir.journal(), &dir.output()).unwrap();
    let report_summary = verify_backup(&dir.output()).unwrap();
    let journal_len = std::fs::metadata(dir.output().join("journal.t1"))
        .unwrap()
        .len();
    let last_tx = T1Journal::scan_file(dir.output().join("journal.t1"))
        .unwrap()
        .committed
        .last()
        .map(|transaction| transaction.id.0)
        .unwrap_or_else(|| Hash::from_bytes(&[0u8; 32]).unwrap());
    let set = dir.0.join("set-overbound-campaign");
    std::fs::create_dir(&set).unwrap();
    std::fs::copy(dir.output().join("store.db"), set.join("store.db")).unwrap();
    std::fs::copy(dir.output().join("journal.t1"), set.join("journal.t1")).unwrap();
    let mut enc = Encoder::new();
    enc.write_str(BACKUP_MANIFEST_DOMAIN);
    enc.write_u32(3);
    enc.write_bytes(report_summary.head.as_bytes());
    enc.write_bytes(Hash::from_bytes(&[0u8; 32]).unwrap().as_bytes());
    enc.write_u64(report_summary.records);
    enc.write_str(&ascii_campaign_id(65_537));
    enc.write_bytes(last_tx.as_bytes());
    enc.write_u64(journal_len);
    enc.write_str("/the/source/journal.t1");
    enc.write_u64(1);
    enc.write_u32(1);
    enc.write_u32(1);
    enc.write_u32(1);
    std::fs::write(set.join("MANIFEST"), enc.into_bytes()).unwrap();
    assert!(
        matches!(
            verify_backup(&set),
            Err(BackupError::ManifestCorrupt { detail }) if detail.contains("65537")
        ),
        "the over-bound campaign id refuses at the manifest's decode bound"
    );
}

// ------------------------------------------- (FA-15) the bounded manifest read

#[test]
fn the_manifest_read_is_bounded_before_any_allocation() {
    // (FA-15) THE BOUNDED MANIFEST READ: the retired `fs::read` read
    // whatever the MANIFEST file held — a tampered or foreign file
    // of any length was an unbounded allocation before the decode
    // could refuse it. The bounded read's exact contract, swept at
    // the boundary:
    // * SHORT — every truncation of the real manifest refuses as
    //   corrupt (the decoder's own Truncated gate);
    // * EXACT — the real manifest reads and verifies;
    // * TRAILING — legal bytes plus junk (still under the file
    //   bound) refuse at the decoder's trailing gate;
    // * OVERSIZE — one byte past the largest length ANY version
    //   admits refuses at the STAT, before the file is opened: the
    //   sparse fixture makes the over-length real without
    //   materializing a byte, and the peak-bytes scope proves the
    //   reservation never happened (the process would not survive
    //   a proportional one);
    // * THE LARGEST ADMISSIBLE FILE — a manifest zero-padded
    //   (sparse) to exactly the bound reads exactly its bounded
    //   window — the maximum read/reservation any manifest file can
    //   force, never a byte past it — and still refuses at the
    //   decode's trailing gate (the padding).
    let near = near_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("fa15-manifest-bound");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing =
        SessionCrossing::open_at(&StoreLocation::Database(dir.db()), journal, "fa15-manifest")
            .unwrap();
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    crossing.checkpoint().unwrap();
    drop(crossing);
    backup_campaign(&dir.db(), &dir.journal(), &dir.output()).unwrap();
    let real = std::fs::read(dir.output().join("MANIFEST")).unwrap();
    assert!(
        real.len() as u64 <= MANIFEST_V3_MAX_BYTES,
        "the real v3 manifest ({} bytes) sits under its derived maximum",
        real.len()
    );
    // SHORT: the leading-window sweep.
    for cut in [1usize, 8, real.len() / 2, real.len() - 1] {
        std::fs::write(dir.output().join("MANIFEST"), &real[..cut]).unwrap();
        assert!(
            matches!(
                verify_backup(&dir.output()),
                Err(BackupError::ManifestCorrupt { .. })
            ),
            "a manifest truncated to {cut} bytes refuses as corrupt"
        );
    }
    // EXACT: the real bytes restore the set's verifiability.
    std::fs::write(dir.output().join("MANIFEST"), &real).unwrap();
    assert!(verify_backup(&dir.output()).is_ok());
    // TRAILING: one junk byte past the legal form (far under the
    // file bound) — the decoder's trailing gate.
    let mut trailing = real.clone();
    trailing.push(0x5a);
    std::fs::write(dir.output().join("MANIFEST"), &trailing).unwrap();
    assert!(matches!(
        verify_backup(&dir.output()),
        Err(BackupError::ManifestCorrupt { .. })
    ));
    // OVERSIZE: one byte past the largest length any version
    // admits — refused at the stat, before the open, with the peak
    // reservation witnessed flat.
    {
        let set = dir.0.join("set-oversize");
        std::fs::create_dir(&set).unwrap();
        std::fs::copy(dir.output().join("store.db"), set.join("store.db")).unwrap();
        std::fs::copy(dir.output().join("journal.t1"), set.join("journal.t1")).unwrap();
        std::fs::write(set.join("MANIFEST"), &real).unwrap();
        let file = std::fs::File::options()
            .write(true)
            .open(set.join("MANIFEST"))
            .unwrap();
        file.set_len(MANIFEST_MAX_FILE_BYTES + 1).unwrap();
        drop(file);
        let scope = common::PeakBytesScope::new();
        let refusal = verify_backup(&set).unwrap_err();
        let peak = scope.peak();
        assert!(
            matches!(
                refusal,
                BackupError::ManifestCorrupt { ref detail } if detail.contains("over the")
            ),
            "the oversize manifest refuses typed at the stat: {refusal:?}"
        );
        assert!(
            peak < 1024 * 1024,
            "the oversize refusal's peak reservation was {peak} bytes — the stat \
             refusal allocates nothing proportional to the file"
        );
    }
    // THE LARGEST ADMISSIBLE FILE (the review's corrective: the
    // witness must DISTINGUISH stat admission from decode refusal)
    // — the real manifest zero-padded (sparse) to EXACTLY the
    // v5 file bound: the STAT ADMITS it (the read path's bound is
    // the largest any version admits — a v5-sized file is not
    // refused at the stat), the BOUNDED READ returns exactly its
    // window (the peak reservation proves the read happened — far
    // above the small real manifest's own size), and the DECODE
    // refuses the padding at its trailing gate (the refusal's
    // detail is the decode's Trailing, never the stat's oversize).
    {
        let set = dir.0.join("set-at-bound");
        std::fs::create_dir(&set).unwrap();
        std::fs::copy(dir.output().join("store.db"), set.join("store.db")).unwrap();
        std::fs::copy(dir.output().join("journal.t1"), set.join("journal.t1")).unwrap();
        std::fs::write(set.join("MANIFEST"), &real).unwrap();
        let file = std::fs::File::options()
            .write(true)
            .open(set.join("MANIFEST"))
            .unwrap();
        file.set_len(MANIFEST_MAX_FILE_BYTES).unwrap();
        drop(file);
        assert!(
            real.len() < 1024 * 1024,
            "the real manifest is small — the fixture's padding is the bulk"
        );
        let scope = common::PeakBytesScope::new();
        let refusal = verify_backup(&set).unwrap_err();
        let peak = scope.peak();
        match &refusal {
            BackupError::ManifestCorrupt { detail } => {
                assert!(
                    detail.contains("trailing"),
                    "the refusal is the DECODE's trailing gate over the read window, \
                     never the stat's oversize: {detail}"
                );
            }
            other => panic!("the padded manifest refuses at the decode: {other:?}"),
        }
        assert!(
            peak >= real.len() as u64,
            "the bounded READ happened (peak {peak} covers the manifest's own \
             {} bytes)",
            real.len()
        );
        assert!(
            peak <= MANIFEST_MAX_FILE_BYTES + 256 * 1024,
            "the bound-sized file's peak reservation was {peak} bytes — the read \
             never exceeds its bound (plus the decode's own small temporaries)"
        );
    }
}

// ------------------------------------------ (FA-20/21) the bound root's one
// comparison/encoding policy — representable descriptors only

/// A non-UTF-8 native journal path (Unix): the file name carries
/// one raw 0xFF byte — a native spelling with NO UTF-8
/// representation whose LOSSY form is the corresponding
/// U+FFFD character.
#[cfg(unix)]
fn non_utf8_twin_of(journal: &Path) -> PathBuf {
    use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
    let mut bytes = journal.as_os_str().as_bytes().to_vec();
    // Replace the U+FFFD character's 3 UTF-8 bytes (EF BF BD) with
    // one raw invalid byte — the distinct native path whose lossy
    // spelling IS the original.
    let at = bytes
        .windows(3)
        .rposition(|window| window == [0xEF, 0xBF, 0xBD])
        .expect("the fixture journal path carries the U+FFFD character");
    bytes.splice(at..at + 3, [0xFF]);
    PathBuf::from(std::ffi::OsString::from_vec(bytes))
}

/// A journal path whose ABSOLUTE byte length is exactly `target`:
/// nested directories of bounded component length under `base`,
/// then the journal file name landing the total precisely. The
/// platform spelling that can HOLD such a length is chosen inside
/// (the Windows verbatim form; see the inline note).
fn journal_path_of_exact_len(base: &Path, target: usize) -> PathBuf {
    // On Windows, `canonicalize` already returns the VERBATIM
    // `\\?\C:\...` form — the platform's own long-path spelling,
    // which bypasses the 260-unit MAX_PATH of the ordinary form (a
    // 1,024-byte descriptor is legal wire form but cannot EXIST as
    // an ordinary Windows path; the verbatim spelling is the
    // platform's sanctioned form for exactly such lengths — a
    // fixture spelling only, presupposing nothing about the
    // comparison-policy ruling FA-20 awaits).
    #[cfg(windows)]
    let base = std::fs::canonicalize(base).unwrap_or_else(|_| base.to_path_buf());
    let mut current = base.to_path_buf();
    let mut remaining = target - current.as_os_str().len();
    assert!(
        remaining >= 2,
        "the base is already too long for an exact fixture"
    );
    while remaining > 251 {
        let name = format!("d{}", "x".repeat(249));
        current.push(name);
        std::fs::create_dir(&current).unwrap();
        remaining -= 251;
    }
    // The final component lands the total exactly (the separator
    // costs the one byte accounted for here).
    let name = format!("j{}", "x".repeat(remaining - 2));
    current.join(name)
}

#[test]
fn an_unrepresentable_native_root_refuses_the_bound_bootstrap_before_mutation() {
    // (FA-21) THE TYPED REFUSAL BEFORE MUTATION: a native journal
    // root with no UTF-8 representation cannot be a binding's
    // location descriptor (the descriptor is a wire string; the
    // lossy stand-in is not the path). The pre-fix bootstrap
    // learned this the hard way — it CREATED the journal and
    // appended the founding at the native path, then the binding
    // publication read its bootstrap evidence at the LOSSY
    // descriptor and refused, leaving the mutation behind. The
    // fixed contract: the refusal is the bootstrap's FIRST act —
    // typed, before the medium is even opened (no database, no
    // journal, no founding, nothing).
    #[cfg(unix)]
    {
        let dir = TestDir::new("fa21-unrepresentable");
        use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
        let mut name = dir.0.as_os_str().as_bytes().to_vec();
        name.extend_from_slice(b"/journal-\xff.t1");
        let journal = PathBuf::from(std::ffi::OsString::from_vec(name));
        let refusal = match SessionCrossing::open_bound_bootstrap(
            &StoreLocation::Database(dir.db()),
            &journal,
            "fa21-unrepresentable-campaign",
        ) {
            Err(refusal) => refusal,
            Ok(_) => panic!("a non-UTF-8 native root must refuse the bound bootstrap"),
        };
        assert!(
            matches!(
                &refusal,
                TransitionError::InstallIncompatible {
                    detail: "journal-root/location-not-utf8",
                    ..
                }
            ),
            "the refusal is typed and names the unrepresentable spelling: {refusal:?}"
        );
        assert!(
            !journal.exists(),
            "the refusal precedes every mutation — no journal was created"
        );
        assert!(
            !dir.db().exists(),
            "the refusal precedes the medium open — no database was created"
        );
    }
    // The over-bound descriptor — the same typed refusal, the other
    // cause: a native root whose descriptor would exceed the
    // binding's own wire bound (no binding could ever decode it
    // back; encode never writes what decode refuses).
    #[cfg(unix)]
    {
        let dir = TestDir::new("fa21-overlong-root");
        let journal = journal_path_of_exact_len(&dir.0, 1025);
        let refusal = match SessionCrossing::open_bound_bootstrap(
            &StoreLocation::Database(dir.db()),
            &journal,
            "fa21-overlong-campaign",
        ) {
            Err(refusal) => refusal,
            Ok(_) => panic!("an over-bound native root must refuse the bound bootstrap"),
        };
        assert!(
            matches!(
                &refusal,
                TransitionError::InstallIncompatible {
                    detail: "journal-root/location-overlong",
                    ..
                }
            ),
            "the refusal is typed and names the over-bound descriptor: {refusal:?}"
        );
        assert!(
            !journal.exists(),
            "the refusal precedes every mutation — no journal was created"
        );
        assert!(
            !dir.db().exists(),
            "the refusal precedes the medium open — no database was created"
        );
    }
}

/// The platform's own maximum total path length (the OS constant:
/// Linux 4096, macOS 1024 — the physical form the kernel resolves,
/// not the spelling handed to it).
#[cfg(unix)]
fn platform_path_max() -> usize {
    if cfg!(target_os = "macos") {
        1024
    } else {
        4096
    }
}

#[test]
fn the_bound_location_descriptor_admits_exactly_the_wire_bound() {
    // (FA-22 alignment + FA-21) THE EXACT BOUNDARY: a native root
    // whose descriptor is EXACTLY the binding's wire bound (1,024
    // bytes) is representable — the bootstrap binds it, the backup
    // carries it as the manifest's logical root, the recovery
    // accepts it in place, and the manifest's own location bound
    // (aligned to the binding's) round-trips it. One byte more
    // refuses (the companion witness above). The fixture builds the
    // exact length out of bounded path components (a deep nest, not
    // one over-long component).
    //
    // PLATFORM TRUTH (the macOS CI corrective): the WIRE bound is
    // 1,024 everywhere, but the FILESYSTEM instantiates the path
    // the kernel resolves — on macOS the temp root's /var spelling
    // expands to /private/var (8 bytes) and the platform's own
    // total-path maximum is 1,024, so the deepest descriptor the
    // platform can HOLD there is 1,016. The fixture lands the
    // deepest length the platform can instantiate (1,024 on Linux;
    // 1,016 on macOS) — the boundary the wire and the filesystem
    // share — and the over-bound refusal (the companion witness)
    // stays at the wire's own 1,025.
    let near = near_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("fa21-root-1024");
    // The deepest descriptor this platform can instantiate under the
    // fixture's own root: the wire bound, less the root's physical
    // expansion (macOS's /var → /private/var) charged against the
    // platform's total-path maximum.
    // The journal's own SIDECARS share the component-path budget
    // (`.lock`, `.active`, `.generations` — the CI corrective: the
    // deepest descriptor alone fit macOS's 1,024 but the `.lock`
    // beside it did not), so the deepest instantiable descriptor
    // leaves the sidecar budget beside the platform maximum.
    #[cfg(unix)]
    let at_bound = {
        const SIDECAR_BUDGET: usize = 16;
        let overhead = std::fs::canonicalize(&dir.0)
            .map(|physical| physical.as_os_str().len())
            .unwrap_or_else(|_| dir.0.as_os_str().len())
            - dir.0.as_os_str().len();
        1024usize.min(
            platform_path_max()
                .saturating_sub(overhead)
                .saturating_sub(SIDECAR_BUDGET),
        )
    };
    #[cfg(not(unix))]
    let at_bound = 1024usize;
    // (The re-review's fixture fix) On Windows the helper builds
    // under the VERBATIM spelling, which the descriptor strips (4
    // bytes) — so the PHYSICAL target is `at_bound + 4` there, and
    // every assertion anchors on the descriptor the code actually
    // derives (the wire bound's own length), never on the path's
    // spelling.
    #[cfg(windows)]
    let physical_target = at_bound + 4;
    #[cfg(not(windows))]
    let physical_target = at_bound;
    let journal = journal_path_of_exact_len(&dir.0, physical_target);
    let derived_descriptor =
        engine_persist::reclaim::JournalRootBinding::location_descriptor(&journal).unwrap();
    assert_eq!(derived_descriptor.len(), at_bound);
    let mut crossing = SessionCrossing::open_bound_bootstrap(
        &StoreLocation::Database(dir.db()),
        &journal,
        "fa21-root-1024-campaign",
    )
    .expect("the exactly-at-bound root is representable");
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    crossing.checkpoint().unwrap();
    drop(crossing);
    // THE BACKUP carries the 1,024-byte descriptor as the manifest's
    // logical root — the aligned manifest bound round-trips exactly
    // what the binding installed.
    backup_campaign(&dir.db(), &journal, &dir.output())
        .expect("the at-bound bound campaign backs up and verifies");
    let provenance = read_bound_provenance(&dir.output())
        .unwrap()
        .expect("the bound set's provenance");
    assert_eq!(
        provenance.logical_root.len(),
        at_bound,
        "the logical root is the exactly-at-bound descriptor"
    );
    assert_eq!(
        provenance.logical_root, derived_descriptor,
        "the descriptor is the one the code actually derives (the platform's own          spelling for that length)"
    );
    verify_backup(&dir.output()).expect("the set re-verifies");
    // THE ORDINARY RECOVERY accepts the campaign at its bound root
    // (the descriptor the binding named), and the in-place restore
    // is authorized for exactly that root.
    let (_spine, _director, _crossing) = SessionCrossing::recover_at(
        &StoreLocation::Database(dir.db()),
        &journal,
        "fa21-root-1024-campaign",
    )
    .expect("the at-bound bound campaign recovers at its root");
    restore_backup(&dir.output(), &dir.db(), &journal)
        .expect_err("the restore refuses only because the source stands — the root IS authorized");
    // (The source campaign still occupies the destinations, which
    // is the never-quiet-overwrite rule, not a root refusal: the
    // foreign-root refusal is the distinct typed witness in
    // `a_bound_set_refuses_foreign_roots_in_recovery_and_restore`.)
    let refusal = restore_backup(&dir.output(), &dir.db(), &journal).unwrap_err();
    assert!(
        matches!(refusal, BackupError::Layout { .. }),
        "the at-bound root is the authorized destination (the refusal is the \
         existing-destination rule): {refusal:?}"
    );
}

#[cfg(unix)]
#[test]
fn a_bound_recovery_refuses_the_lossy_collision_root() {
    // (FA-21) THE FALSE-MATCH WITNESS — the information loss the
    // lossy normalization could actually cause: two DISTINCT native
    // paths share one lossy string (a real UTF-8 path containing
    // U+FFFD, and a non-UTF-8 path whose raw 0xFF byte replaces to
    // that character). The campaign is bound at the UTF-8 root; the
    // recovery is then handed the NON-UTF-8 twin (with the journal
    // copied there, so the evidence exists). The lossy comparison
    // would MATCH the stored descriptor and recover the campaign at
    // a native root the binding never named — the fixed comparison
    // derives the REPRESENTABLE descriptor and refuses typed,
    // before any journal is opened.
    let near = near_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("fa21-collision");
    let journal = dir.0.join("journal-\u{FFFD}.t1");
    let mut crossing = SessionCrossing::open_bound_bootstrap(
        &StoreLocation::Database(dir.db()),
        &journal,
        "fa21-collision-campaign",
    )
    .expect("the UTF-8 root containing U+FFFD is representable");
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    crossing.checkpoint().unwrap();
    drop(crossing);
    // The distinct native twin — same lossy string, different bytes
    // — with the journal evidence copied to it WHERE THE PLATFORM
    // CAN HOLD THE NAME (PLATFORM TRUTH, the macOS CI corrective:
    // APFS refuses filenames that are not valid UTF-8 — EILSEQ — so
    // the non-UTF-8 spelling is structurally unreachable there and
    // the lossy-collision hazard cannot be instantiated; Linux,
    // whose names are raw bytes, exercises the full copy). The
    // refusal under test derives the descriptor BEFORE any journal
    // is opened, so the witness stands with or without the twin's
    // evidence file.
    let twin = non_utf8_twin_of(&journal);
    assert_ne!(
        journal.as_os_str(),
        twin.as_os_str(),
        "the twin is a distinct native path"
    );
    assert_eq!(
        engine_persist::reclaim::JournalRootBinding::normalize_location(&twin),
        engine_persist::reclaim::JournalRootBinding::normalize_location(&journal),
        "the two distinct native paths share one LOSSY string — the hazard itself"
    );
    match std::fs::copy(&journal, &twin) {
        Ok(_) => {}
        Err(e)
            if e.raw_os_error() == Some(92) || e.kind() == std::io::ErrorKind::InvalidFilename =>
        {
            // EILSEQ: the platform's filesystem refuses the
            // non-UTF-8 name — the hazard is unreachable here by
            // construction, and the typed refusal below is still
            // exercised at the descriptor derivation.
        }
        Err(e) => panic!("the twin copy: {e}"),
    }
    // THE REFUSAL: the recovery at the twin root is typed and
    // precedes every journal act — never the lossy false match.
    let refusal = match SessionCrossing::recover_at(
        &StoreLocation::Database(dir.db()),
        &twin,
        "fa21-collision-campaign",
    ) {
        Err(refusal) => refusal,
        Ok(_) => panic!("the lossy-collision root must refuse the bound recovery"),
    };
    assert!(
        matches!(
            &refusal,
            TransitionError::InstallIncompatible {
                detail: "journal-root/location-not-utf8",
                ..
            }
        ),
        "the refusal is typed and names the unrepresentable spelling: {refusal:?}"
    );
    // The REAL root still recovers (the refusal protected it, never
    // disturbed it).
    let (_spine, _director, _crossing) = SessionCrossing::recover_at(
        &StoreLocation::Database(dir.db()),
        &journal,
        "fa21-collision-campaign",
    )
    .expect("the bound root itself still recovers");
}

#[cfg(unix)]
#[test]
fn a_bound_restore_refuses_an_unrepresentable_destination_typed() {
    // (FA-21) THE RESTORE SIDE of the one policy: a bound set's
    // destination root derives through the same representable
    // descriptor — a non-UTF-8 native destination refuses TYPED
    // (never a lossy comparison against the logical root), before
    // any output is created; a LEGACY set is unaffected (no
    // descriptor is derived for one — a non-UTF-8 destination is a
    // legal native path for the plain pair copy).
    let near = near_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("fa21-restore-unrepresentable");
    // The legacy set.
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(dir.db()),
        journal,
        "fa21-restore-legacy",
    )
    .unwrap();
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    crossing.checkpoint().unwrap();
    drop(crossing);
    backup_campaign(&dir.db(), &dir.journal(), &dir.legacy_output()).unwrap();
    // The bound set.
    let bound_journal = dir.0.join("bound-journal.t1");
    let mut bound_crossing = SessionCrossing::open_bound_bootstrap(
        &StoreLocation::Database(dir.bound_db()),
        &bound_journal,
        "fa21-restore-bound",
    )
    .unwrap();
    bound_crossing.publish_snapshot(&spine, &director).unwrap();
    bound_crossing.checkpoint().unwrap();
    drop(bound_crossing);
    backup_campaign(&dir.bound_db(), &bound_journal, &dir.bound_output()).unwrap();
    // THE BOUND REFUSAL: the non-UTF-8 destination root refuses
    // typed, before any output.
    use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
    let mut name = dir.0.as_os_str().as_bytes().to_vec();
    name.extend_from_slice(b"/restore-bound-\xff.t1");
    let unrepresentable = PathBuf::from(std::ffi::OsString::from_vec(name));
    let refusal = restore_backup(
        &dir.bound_output(),
        &dir.0.join("restore-bound.db"),
        &unrepresentable,
    )
    .unwrap_err();
    assert!(
        matches!(refusal, BackupError::Unsupported { ref detail } if detail.contains("represented")),
        "the unrepresentable destination refuses typed: {refusal:?}"
    );
    assert!(
        !unrepresentable.exists() && !dir.0.join("restore-bound.db").exists(),
        "the refusal created no output"
    );
    // THE LEGACY SET restores to a non-UTF-8 destination fine — the
    // plain pair copy never derives a descriptor — WHERE THE
    // PLATFORM CAN HOLD THE NAME (PLATFORM TRUTH, the macOS CI
    // corrective: APFS refuses non-UTF-8 filenames with EILSEQ, so
    // on macOS the legacy restore refuses with the OS's own typed
    // Io refusal at the destination claim — never a silent wrong
    // path; Linux exercises the successful native-spelling copy).
    let mut legacy_name = dir.0.as_os_str().as_bytes().to_vec();
    legacy_name.extend_from_slice(b"/restore-legacy-\xff.t1");
    let legacy_destination = PathBuf::from(std::ffi::OsString::from_vec(legacy_name));
    match restore_backup(
        &dir.legacy_output(),
        &dir.0.join("restore-legacy.db"),
        &legacy_destination,
    ) {
        Ok(()) => {
            assert_eq!(
                std::fs::read(&legacy_destination).unwrap(),
                std::fs::read(dir.legacy_output().join("journal.t1")).unwrap(),
                "the legacy restore's journal bytes are the set's"
            );
        }
        Err(BackupError::Io { source, .. })
            if source.raw_os_error() == Some(92)
                || source.kind() == std::io::ErrorKind::InvalidFilename =>
        {
            // EILSEQ: the platform cannot create the non-UTF-8
            // destination name — the OS's own typed refusal, the
            // documented macOS posture.
        }
        Err(other) => panic!("the legacy restore: {other:?}"),
    }
}

// ------------------------- (ITEM 6 — plan §2's restore staging discipline)

#[test]
fn a_read_only_backup_source_still_verifies_and_restores() {
    // READ-ONLY SOURCE VALIDATION: the restore (and the verification
    // it runs first) only ever READS the set — a backup directory
    // the operator has made read-only (the archived, RO-mounted, or
    // optical copy) verifies and restores completely, and the set's
    // own bytes stand unchanged through the whole operation. The
    // restore's only writes are at its exclusively claimed
    // destinations.
    let near = near_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("item6-readonly-source");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(dir.db()),
        journal,
        "readonly-source",
    )
    .unwrap();
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    crossing.checkpoint().unwrap();
    drop(crossing);
    backup_campaign(&dir.db(), &dir.journal(), &dir.output()).unwrap();
    // The byte-equality witnesses are the Unix leg's own (the
    // Windows attribute leg below carries its own); the bindings
    // live inside their block so neither composition sees an unused
    // variable.
    #[cfg(unix)]
    let (db_bytes, journal_bytes, manifest_bytes) = {
        (
            std::fs::read(dir.output().join("store.db")).unwrap(),
            std::fs::read(dir.output().join("journal.t1")).unwrap(),
            std::fs::read(dir.output().join("MANIFEST")).unwrap(),
        )
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        for entry in std::fs::read_dir(dir.output()).unwrap() {
            let path = entry.unwrap().path();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)).unwrap();
        }
        std::fs::set_permissions(dir.output(), std::fs::Permissions::from_mode(0o555)).unwrap();
        let restored_db = dir.0.join("restored.db");
        let restored_journal = dir.0.join("restored.t1");
        verify_backup(&dir.output()).expect("the read-only set verifies");
        restore_backup(&dir.output(), &restored_db, &restored_journal)
            .expect("the read-only set restores");
        assert_eq!(
            std::fs::read(&restored_db).unwrap(),
            db_bytes,
            "the restored database is the set's"
        );
        assert_eq!(
            std::fs::read(&restored_journal).unwrap(),
            journal_bytes,
            "the restored journal is the set's"
        );
        // The source stands byte-identical (and the permissions are
        // restored so the TestDir cleanup can remove it).
        assert_eq!(
            std::fs::read(dir.output().join("store.db")).unwrap(),
            db_bytes
        );
        assert_eq!(
            std::fs::read(dir.output().join("journal.t1")).unwrap(),
            journal_bytes
        );
        assert_eq!(
            std::fs::read(dir.output().join("MANIFEST")).unwrap(),
            manifest_bytes
        );
        std::fs::set_permissions(dir.output(), std::fs::Permissions::from_mode(0o755)).unwrap();
        for entry in std::fs::read_dir(dir.output()).unwrap() {
            let path = entry.unwrap().path();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
    }
    // (NOTE 9, the review's Windows leg) The Windows read-only
    // ATTRIBUTE posture — the platform's own form (clippy denies
    // only the clearing call, and the tool no longer needs one: the
    // verification's scratch copies go through fresh handles, so an
    // attribute-marked set verifies and restores exactly like the
    // Unix mode-marked one). Runs only on Windows, where the
    // attribute is real.
    #[cfg(windows)]
    {
        let near = near_region_4();
        let (mut spine, mut director) = scenario_pair(150, &near);
        let dir = TestDir::new("item6-readonly-source-windows");
        let journal = T1Journal::open(dir.journal()).unwrap();
        let mut crossing = SessionCrossing::open_at(
            &StoreLocation::Database(dir.db()),
            journal,
            "readonly-source-windows",
        )
        .unwrap();
        run(&mut spine, &mut director, &near, 100);
        crossing.publish_snapshot(&spine, &director).unwrap();
        crossing.checkpoint().unwrap();
        drop(crossing);
        backup_campaign(&dir.db(), &dir.journal(), &dir.output()).unwrap();
        let db_bytes = std::fs::read(dir.output().join("store.db")).unwrap();
        for entry in std::fs::read_dir(dir.output()).unwrap() {
            let path = entry.unwrap().path();
            let mut permissions = std::fs::metadata(&path).unwrap().permissions();
            permissions.set_readonly(true);
            std::fs::set_permissions(&path, permissions).unwrap();
        }
        let restored_db = dir.0.join("restored.db");
        let restored_journal = dir.0.join("restored.t1");
        verify_backup(&dir.output()).expect("the attribute-marked set verifies");
        restore_backup(&dir.output(), &restored_db, &restored_journal)
            .expect("the attribute-marked set restores");
        assert_eq!(
            std::fs::read(&restored_db).unwrap(),
            db_bytes,
            "the restored database is the set's"
        );
        // The cleanup clears the attribute WITHOUT the clippy-denied
        // call: a WRITABLE file's permission object is copied onto
        // each marked file (std's Windows `Permissions` IS the
        // attribute — copying a writable object clears it; the
        // production tool never needs any of this, its scratch
        // copies go through fresh handles).
        let writable = std::fs::metadata(dir.db()).unwrap().permissions();
        for entry in std::fs::read_dir(dir.output()).unwrap() {
            let path = entry.unwrap().path();
            std::fs::set_permissions(&path, writable.clone()).unwrap();
        }
    }
}

#[test]
fn the_restored_pair_recovers_in_a_new_process() {
    // THE POWER-LOSS-TIER RECHECK, SEPARATE FROM PROCESS RESTART:
    // the restore's documented durability tier is its publication
    // boundaries (every artifact flushed through its write handle,
    // both destination parents synced after — the inline seam
    // battery's own order/classification/accounting witnesses), a
    // DIFFERENT claim from the restart recovery the b4 battery
    // proves. This is the restart-distinct half: a completed
    // restore's pair stands ALONE — a NEW PROCESS (no writer alive,
    // no in-process state) recovers the restored campaign at its
    // authorized location and continues it.
    const RESTORE_NEW_PROCESS: &str = "POSTRUST_PP_B1_RESTORE_NEW_PROCESS_CHILD";
    if std::env::var_os(RESTORE_NEW_PROCESS).is_some() {
        let db = PathBuf::from("restored.db");
        let journal = Path::new("restored.t1");
        let (_spine, _director, mut crossing) = SessionCrossing::recover_at(
            &StoreLocation::Database(db),
            journal,
            "new-process-restore",
        )
        .expect("the restored pair recovers in the new process");
        // The continuation: one more publication and a clean close —
        // the recovered campaign is writable, not a museum piece.
        let (spine, director) = scenario_pair(10, &near_region_4());
        crossing.publish_snapshot(&spine, &director).unwrap();
        drop(crossing);
        return;
    }
    let near = near_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("item6-new-process");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(dir.db()),
        journal,
        "new-process-restore",
    )
    .unwrap();
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    crossing.checkpoint().unwrap();
    drop(crossing);
    backup_campaign(&dir.db(), &dir.journal(), &dir.output()).unwrap();
    let restored_db = dir.0.join("restored.db");
    let restored_journal = dir.0.join("restored.t1");
    restore_backup(&dir.output(), &restored_db, &restored_journal)
        .expect("the set restores at the campaign's location");
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "the_restored_pair_recovers_in_a_new_process"])
        .env(RESTORE_NEW_PROCESS, "1")
        .current_dir(&dir.0)
        .output()
        .expect("spawn the new-process recovery with an isolated working directory");
    assert!(
        child.status.success(),
        "the new-process recovery failed:\n{}\n{}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
}
// ------------------ (the review's remediation batteries)

#[test]
fn the_selected_generation_bound_keeps_its_historical_wire_contract() {
    // (BLOCKER 2) THE WIRE-COMPAT SPLIT: the selected generation is
    // the active journal's FILE NAME — bounded by the manifest's own
    // HISTORICAL 256 (the pre-alignment tool wrote and decoded
    // exactly such values; no migration without owner authority) —
    // while the DEPENDENCY names stay at the rotation's own 255.
    // A hand-encoded 256-byte selected generation DECODES (the
    // regression the narrowing introduced, closed), a 257-byte one
    // refuses, and a NON-ASCII journal file name round-trips through
    // the real capture (the NTFS-shaped case the reviewer named:
    // multi-byte file names whose UTF-8 length exceeds their
    // character count).
    let near = near_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("review-selected-bound");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(dir.db()),
        journal,
        "selected-bound",
    )
    .unwrap();
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    crossing.checkpoint().unwrap();
    drop(crossing);
    backup_campaign(&dir.db(), &dir.journal(), &dir.output()).unwrap();
    // THE HAND-ENCODED DECODE at the historical bound: a v3 set over
    // the real pair with a 256-byte source-journal identity is
    // already pinned by the v3-contract battery; here the v4
    // selected-generation field carries a 256-byte name — a value
    // the pre-alignment manifests held.
    {
        let set = dir.0.join("set-selected-256");
        std::fs::create_dir(&set).unwrap();
        for name in ["store.db", "journal.t1"] {
            std::fs::copy(dir.output().join(name), set.join(name)).unwrap();
        }
        let provenance = read_bound_provenance(&dir.output()).unwrap();
        // This campaign is legacy (no binding): the v4 shape is
        // constructed by hand only for the decode boundary, with the
        // logical-root/identities of a synthetic binding the decode
        // can read — the FIELD under test is the selected
        // generation's length, exercised through the decode's own
        // bound, so a synthetic-but-well-formed section suffices.
        assert!(
            provenance.is_none(),
            "the legacy campaign carries no binding"
        );
        let summary = verify_backup(&dir.output()).unwrap();
        let mut enc = Encoder::new();
        enc.write_str(BACKUP_MANIFEST_DOMAIN);
        enc.write_u32(4);
        enc.write_bytes(summary.head.as_bytes());
        enc.write_bytes(
            engine_persist::hash::hash_object(&std::fs::read(set.join("journal.t1")).unwrap())
                .as_bytes(),
        );
        enc.write_u64(summary.records);
        enc.write_str(&summary.campaign_id);
        enc.write_bytes(Hash::from_bytes(&[0u8; 32]).unwrap().as_bytes());
        enc.write_u64(std::fs::metadata(set.join("journal.t1")).unwrap().len());
        enc.write_str("/the/source/journal.t1");
        enc.write_u64(1);
        enc.write_u32(1);
        enc.write_u32(1);
        enc.write_u32(1);
        enc.write_u32(1);
        let founding = engine_persist::hash::hash_object(b"synthetic-founding");
        enc.write_bytes(founding.as_bytes());
        enc.write_bytes(engine_persist::hash::hash_object(b"synthetic-root").as_bytes());
        enc.write_str("/synthetic/bound/root");
        enc.write_str(&"g".repeat(256));
        enc.write_u64(0);
        std::fs::write(set.join("MANIFEST"), enc.into_bytes()).unwrap();
        // The decode accepts the 256-byte selected generation (the
        // wire-compat preservation); the set then refuses at the
        // binding-state cross-check (a v4 over a legacy database is
        // the mixed-time pairing) — a DIFFERENT, later refusal than
        // the bound, which is exactly the point: the field decoded.
        assert!(matches!(
            verify_backup(&set),
            Err(BackupError::Incoherent { .. })
        ));
        // The 257-byte form refuses AT THE BOUND (the decode's own
        // limit, before any coherence check) — re-encoded rather
        // than hand-patched.
        let mut enc = Encoder::new();
        enc.write_str(BACKUP_MANIFEST_DOMAIN);
        enc.write_u32(4);
        enc.write_bytes(summary.head.as_bytes());
        enc.write_bytes(
            engine_persist::hash::hash_object(&std::fs::read(set.join("journal.t1")).unwrap())
                .as_bytes(),
        );
        enc.write_u64(summary.records);
        enc.write_str(&summary.campaign_id);
        enc.write_bytes(Hash::from_bytes(&[0u8; 32]).unwrap().as_bytes());
        enc.write_u64(std::fs::metadata(set.join("journal.t1")).unwrap().len());
        enc.write_str("/the/source/journal.t1");
        enc.write_u64(1);
        enc.write_u32(1);
        enc.write_u32(1);
        enc.write_u32(1);
        enc.write_u32(1);
        enc.write_bytes(founding.as_bytes());
        enc.write_bytes(engine_persist::hash::hash_object(b"synthetic-root").as_bytes());
        enc.write_str("/synthetic/bound/root");
        enc.write_str(&"g".repeat(257));
        enc.write_u64(0);
        std::fs::write(set.join("MANIFEST"), enc.into_bytes()).unwrap();
        assert!(matches!(
            verify_backup(&set),
            Err(BackupError::ManifestCorrupt { .. })
        ));
    }
    // THE NON-ASCII ROOT FILE NAME round-trip — the LEGACY shape
    // (the re-review's fix): a version-3 manifest carries NO
    // selected generation, so a legacy campaign's journal file name
    // is not manifest data and any length the platform holds
    // captures. The deepest component every Unix filesystem holds
    // is 255 bytes (less the journal's own sidecars: 240); the
    // bound-campaign over-bound REFUSAL is the Windows leg below,
    // where >256-byte names exist.
    {
        let dir = TestDir::new("review-nonascii-filename");
        // The journal's own sidecars share the component's byte
        // budget (`.lock`, `.active`, `.generations`), so the
        // deepest instantiable journal name leaves room for the
        // longest: 240 bytes (the 255-byte component bound less the
        // 12-byte generations suffix, with margin).
        let journal_name = format!("{}cc", "é".repeat(119));
        assert_eq!(journal_name.len(), 240);
        let journal_path = dir.0.join(&journal_name);
        let (mut spine, mut director) = scenario_pair(150, &near);
        let journal = T1Journal::open(&journal_path).unwrap();
        let mut crossing = SessionCrossing::open_at(
            &StoreLocation::Database(dir.db()),
            journal,
            "nonascii-filename",
        )
        .unwrap();
        run(&mut spine, &mut director, &near, 100);
        crossing.publish_snapshot(&spine, &director).unwrap();
        crossing.checkpoint().unwrap();
        drop(crossing);
        backup_campaign(&dir.db(), &journal_path, &dir.output())
            .expect("the 256-byte multi-byte file name captures and verifies");
        verify_backup(&dir.output()).expect("the set re-verifies");
        // The capture REFUSES a file name over its own wire bound
        // BEFORE the manifest exists (encode never writes what
        // decode refuses) — for a BOUND campaign, whose manifest
        // carries the selected generation (the re-review's fix: a
        // LEGACY campaign's version-3 manifest carries no such
        // field, so its journal's file name is not manifest data —
        // the over-bound LEGACY leg below proves the distinction on
        // the same name). The over-bound NAME exists only where
        // 255-UTF-16-unit components do (NTFS: 129 two-byte
        // characters = 258 UTF-8 bytes, 129 UTF-16 units — legal
        // there, impossible on Linux whose own 255-byte component
        // cap refuses the name at creation, which is the same
        // guarantee holding trivially): both legs run on Windows,
        // where the input is instantiable.
        #[cfg(windows)]
        {
            let dir = TestDir::new("review-overlong-filename");
            let journal_name = "é".repeat(129);
            assert_eq!(journal_name.len(), 258);
            let journal_path = dir.0.join(&journal_name);
            let (mut spine, mut director) = scenario_pair(150, &near);
            // The BOUND campaign: the bootstrap binds (a fresh
            // store), then the over-bound name refuses the capture.
            let mut crossing = SessionCrossing::open_bound_bootstrap(
                &StoreLocation::Database(dir.db()),
                &journal_path,
                "overlong-filename",
            )
            .expect("the bound bootstrap opens (the name is platform-legal)");
            run(&mut spine, &mut director, &near, 100);
            crossing.publish_snapshot(&spine, &director).unwrap();
            crossing.checkpoint().unwrap();
            drop(crossing);
            let refusal = backup_campaign(&dir.db(), &journal_path, &dir.output())
                .expect_err("a file name over the manifest's wire bound refuses the bound capture");
            assert!(
                matches!(refusal, BackupError::Layout { ref detail } if detail.contains("file name")),
                "the refusal names the selected-generation bound: {refusal:?}"
            );
            assert!(
                !dir.output().join("MANIFEST").is_file(),
                "the refusal precedes the manifest (the incomplete-set evidence discipline)"
            );
            // The LEGACY campaign on the SAME over-bound name: its
            // version-3 manifest carries no selected generation, so
            // the capture is legal (the reviewer's regression case,
            // green).
            let legacy_dir = TestDir::new("review-overlong-filename-legacy");
            let legacy_journal = legacy_dir.0.join(&journal_name);
            let (mut spine, mut director) = scenario_pair(150, &near);
            let journal = T1Journal::open(&legacy_journal).unwrap();
            let mut crossing = SessionCrossing::open_at(
                &StoreLocation::Database(legacy_dir.db()),
                journal,
                "overlong-filename-legacy",
            )
            .unwrap();
            run(&mut spine, &mut director, &near, 100);
            crossing.publish_snapshot(&spine, &director).unwrap();
            crossing.checkpoint().unwrap();
            drop(crossing);
            backup_campaign(&legacy_dir.db(), &legacy_journal, &legacy_dir.output()).expect(
                "the legacy campaign captures — its manifest carries no selected \
                         generation, so the file name is not manifest data",
            );
            assert!(verify_backup(&legacy_dir.output()).is_ok());
        }
    }
}

#[test]
fn the_binding_creation_apis_refuse_unrepresentable_roots_before_any_mutation() {
    // (BLOCKER 3) THE DIRECT-API WITNESSES: the binding publication
    // refuses a location over the binding's own wire bound BEFORE
    // the append (no binding object, the chain untouched), and the
    // bound-journal creation refuses a non-UTF-8 native root BEFORE
    // anything is created (no journal file, no directories).
    use engine_persist::reclaim::publish_journal_root_binding;
    let near = near_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("review-binding-apis");
    let journal = T1Journal::open(dir.journal()).unwrap();
    let mut crossing =
        SessionCrossing::open_at(&StoreLocation::Database(dir.db()), journal, "binding-apis")
            .unwrap();
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    crossing.checkpoint().unwrap();
    drop(crossing);
    // (a) THE OVER-BOUND LOCATION, refused before the append: a
    // fresh campaign's medium with a 1,025-byte location — the
    // publication refuses (the descriptor policy), the chain keeps
    // its pre-call record count, and no binding is installed.
    let mut medium = SqliteMedium::open_existing(dir.db()).unwrap();
    let founding = engine_persist::reclaim::founding_identity_medium(&mut medium).unwrap();
    let records_before = medium.validate().unwrap().records;
    let refusal = publish_journal_root_binding(
        &mut medium,
        &founding,
        &Hash::from_bytes(&[2u8; 32]).unwrap(),
        &format!("/{}", "a".repeat(1024)),
        1,
    )
    .unwrap_err();
    assert!(
        matches!(
            refusal,
            MediumError::Chain { ref rule } if rule == &"journal-root/location-not-representable"
        ),
        "the over-bound location refuses through the descriptor policy: {refusal:?}"
    );
    assert_eq!(
        medium.validate().unwrap().records,
        records_before,
        "the refusal preceded the append — the chain is untouched"
    );
    drop(medium);
    // (b) THE NON-UTF-8 ROOT, refused before anything is created.
    #[cfg(unix)]
    {
        use engine_persist::reclaim::create_campaign_bound_journal;
        use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
        let mut name = dir.0.as_os_str().as_bytes().to_vec();
        name.extend_from_slice(b"/journal-\xff.t1");
        let journal_root = PathBuf::from(std::ffi::OsString::from_vec(name));
        let mut medium = SqliteMedium::open_existing(dir.db()).unwrap();
        let founding = engine_persist::reclaim::founding_identity_medium(&mut medium).unwrap();
        let refusal = match create_campaign_bound_journal(&mut medium, &journal_root, &founding) {
            Err(refusal) => refusal,
            Ok(journal) => {
                drop(journal);
                panic!("the non-UTF-8 root must refuse the bound-journal creation")
            }
        };
        assert!(
            matches!(
                refusal,
                engine_persist::reclaim::BoundCreationError::UnrepresentableRoot { .. }
            ),
            "the non-UTF-8 root refuses typed: {refusal:?}"
        );
        assert!(
            !journal_root.exists(),
            "the refusal preceded every mutation — no journal was created"
        );
    }
}

#[cfg(unix)]
#[test]
fn an_over_bound_lossy_source_path_refuses_before_the_manifest() {
    // (SHOULD-FIX 4) The source-journal provenance's OWN bound on
    // the ENCODE side: a legacy campaign whose journal lives at a
    // non-UTF-8 native path whose LOSSY spelling exceeds the
    // manifest's 4,096-byte wire bound (each invalid byte replaces
    // to a 3-byte U+FFFD, so a handful of raw-byte directory
    // components overflow the bound quickly) refuses the capture
    // TYPED, BEFORE the manifest exists — the unbounded encode could
    // previously write a provenance field its own decoder refused.
    use std::os::unix::ffi::OsStringExt as _;
    let near = near_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("review-lossy-source-bound");
    // The deep non-UTF-8 root: six 255-raw-byte components (each
    // lossy-spells to 765 bytes) push the lossy path well past
    // 4,096.
    // PLATFORM TRUTH (the CI corrective): APFS refuses non-UTF-8
    // directory names (EILSEQ), so the deep raw-byte path is
    // unbuildable on macOS — the leg builds it where the platform
    // can hold it (Linux, whose names are raw bytes) and, where it
    // cannot, asserts the platform's own typed refusal at the
    // FIRST component (the hazard the bound guards is unreachable
    // there by construction, exactly like the FA-21 twin legs).
    let mut root = dir.0.clone();
    for _ in 0..6 {
        root = root.join(std::ffi::OsString::from_vec(vec![0xFFu8; 255]));
        match std::fs::create_dir(&root) {
            Ok(()) => {}
            Err(e)
                if e.raw_os_error() == Some(92)
                    || e.kind() == std::io::ErrorKind::InvalidFilename =>
            {
                // EILSEQ: macOS cannot hold the name — the lossy
                // source path cannot exist, and the capture-side
                // bound is unreachable by construction.
                return;
            }
            Err(e) => panic!("the deep non-UTF-8 fixture builds: {e}"),
        }
    }
    let journal_path = root.join("journal.t1");
    let lossy = journal_path.to_string_lossy();
    assert!(
        lossy.len() > 4096,
        "the fixture's lossy spelling exceeds the wire bound ({} bytes)",
        lossy.len()
    );
    let journal = T1Journal::open(&journal_path).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(dir.db()),
        journal,
        "lossy-source-bound",
    )
    .unwrap();
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    crossing.checkpoint().unwrap();
    drop(crossing);
    let refusal = backup_campaign(&dir.db(), &journal_path, &dir.output())
        .expect_err("the over-bound lossy source path refuses the capture");
    assert!(
        matches!(refusal, BackupError::Layout { ref detail } if detail.contains("source-journal")),
        "the refusal names the provenance bound: {refusal:?}"
    );
    assert!(
        !dir.output().join("MANIFEST").is_file(),
        "the refusal precedes the manifest (the incomplete-set evidence discipline)"
    );
    // A representable path under the SAME campaign captures fine
    // (the bound is the provenance field's, never the campaign's).
    let shallow = dir.0.join("shallow-journal.t1");
    let journal = T1Journal::open(&shallow).unwrap();
    let mut crossing = SessionCrossing::open_at(
        &StoreLocation::Database(dir.db()),
        journal,
        "lossy-source-bound",
    )
    .unwrap();
    run(&mut spine, &mut director, &near, 10);
    crossing.publish_snapshot(&spine, &director).unwrap();
    crossing.checkpoint().unwrap();
    drop(crossing);
    let output = dir.0.join("shallow-backup");
    backup_campaign(&dir.db(), &shallow, &output)
        .expect("the campaign captures from a representable journal path");
    assert!(verify_backup(&output).is_ok());
}

/// (Round 8's diagnostic instrumentation) Intentional CI evidence:
/// prints the raw path, the derived spellings, and the campaign
/// identity at each step of the FA-20 Windows legs, so a failure's
/// captured output pinpoints the divergent value exactly. Inert on
/// passing runs (the harness captures and only prints on failure).
/// Windows-leg-only callers: dead on the Linux compositions, where
/// the legs are compiled out.
#[cfg(windows)]
fn fa20_trace(step: &str, value: impl std::fmt::Display) {
    eprintln!("[fa20] {step}: {value}");
}

#[cfg(windows)]
#[test]
fn the_bound_root_verifies_through_both_windows_spellings() {
    // (FA-20, owner-ruled) THE WINDOWS EQUIVALENCE MATRIX, through
    // the real machinery: a campaign bound through ONE spelling of
    // its root recovers, backs up, and restores through the OTHER
    // (both directions — the verbatim prefix is pure syntax, not
    // location identity); a DISTINCT directory still refuses (the
    // write-once relocation guard is untouched, whatever spellings
    // either side carries). The unrepresentable-native-root and
    // one-spelling-unchanged halves are the platform-neutral
    // batteries' own. Runs only on Windows, where both spellings
    // resolve.
    let ordinary_of = |root: &Path| -> PathBuf {
        let physical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let text = physical.to_string_lossy().into_owned();
        PathBuf::from(
            text.strip_prefix(r"\\?\")
                .map(|stripped| stripped.to_owned())
                .unwrap_or(text),
        )
    };
    // (a) BIND ORDINARY, RECOVER/RESTORE VERBATIM. The SERVICE
    // creates the project root (the CI corrective: a pre-created
    // directory collides with the service's own mkdir — Windows
    // refuses with os error 183); the two spellings derive AFTER,
    // once the root exists to canonicalize.
    {
        let dir = TestDir::new("fa20-spellings");
        let project = dir.0.join("project");
        fa20_trace("raw project path", project.display());
        let mut service = engine_slice::app::ProjectService::create(&project).unwrap();
        service
            .apply_edit(engine_slice::app::EditOp::MoveObject {
                id: 1,
                translation: [1.25, 0.0, -1.5],
            })
            .unwrap();
        service.close().unwrap();
        let ordinary = ordinary_of(&project);
        let verbatim = project.canonicalize().unwrap();
        fa20_trace("ordinary spelling", ordinary.display());
        fa20_trace("verbatim spelling", verbatim.display());
        assert_ne!(ordinary, verbatim, "the two spellings differ as strings");
        // The campaign identity is the project DIRECTORY'S NAME
        // (`ProjectRuntime::create` mints the campaign id from the
        // root's file name — path-independent, stored in the
        // founding record; the round-8 CI failure's
        // campaign-mismatch was this ARGUMENT, not a path-derived
        // identity: the legs had passed their own labels).
        let campaign = project.file_name().unwrap().to_str().unwrap();
        fa20_trace("campaign (the directory name)", campaign);
        // The recovered crossing DROPS before the capture leg (the
        // round-9 CI corrective: the crossing holds the journal's
        // sidecar lock for its lifetime — `live_session_holding_
        // the_journal_refuses_the_backup` proves the backup's
        // Quiescence refusal is the design — so the verification
        // leg must run on a CLOSED session).
        let (_spine, _director, crossing) = SessionCrossing::recover_at(
            &StoreLocation::Database(ordinary.join("store.db")),
            &verbatim.join("journal.t1"),
            campaign,
        )
        .expect("the ordinary-bound campaign recovers through the verbatim spelling");
        drop(crossing);
        let backup = dir.0.join("backup-ordinary");
        backup_campaign(
            &ordinary.join("store.db"),
            &ordinary.join("journal.t1"),
            &backup,
        )
        .unwrap();
        for entry in std::fs::read_dir(&project).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                let _ = std::fs::remove_file(&path);
            }
        }
        restore_backup(
            &backup,
            &verbatim.join("store.db"),
            &verbatim.join("journal.t1"),
        )
        .expect("the bound set restores through the verbatim spelling of the SAME root");
        let service = engine_slice::app::ProjectService::open(&ordinary).unwrap();
        assert_eq!(service.object().translation, [1.25, 0.0, -1.5]);
        service.close().unwrap();
    }
    // (b) BIND VERBATIM, RECOVER ORDINARY — the service again
    // creates the root; the verbatim spelling derives after.
    {
        let dir = TestDir::new("fa20-spellings-reverse");
        let project = dir.0.join("project");
        let mut service = engine_slice::app::ProjectService::create(&project).unwrap();
        service
            .apply_edit(engine_slice::app::EditOp::MoveObject {
                id: 1,
                translation: [2.5, 0.0, -1.5],
            })
            .unwrap();
        service.close().unwrap();
        let ordinary = ordinary_of(&project);
        fa20_trace("(b) ordinary spelling", ordinary.display());
        let campaign = project.file_name().unwrap().to_str().unwrap();
        fa20_trace("(b) campaign", campaign);
        let (_spine, _director, crossing) = SessionCrossing::recover_at(
            &StoreLocation::Database(ordinary.join("store.db")),
            &ordinary.join("journal.t1"),
            campaign,
        )
        .expect("the verbatim-bound campaign recovers through the ordinary spelling");
        drop(crossing);
    }
    // (c) A DISTINCT DIRECTORY still refuses, whatever spellings
    // either side carries: the relocated pair is the location
    // mismatch (the foreign-root guard, unchanged).
    {
        let dir = TestDir::new("fa20-spellings-distinct");
        let project = dir.0.join("project");
        let mut service = engine_slice::app::ProjectService::create(&project).unwrap();
        service
            .apply_edit(engine_slice::app::EditOp::MoveObject {
                id: 1,
                translation: [3.5, 0.0, -1.5],
            })
            .unwrap();
        service.close().unwrap();
        let elsewhere = dir.0.join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        std::fs::copy(project.join("store.db"), elsewhere.join("store.db")).unwrap();
        std::fs::copy(project.join("journal.t1"), elsewhere.join("journal.t1")).unwrap();
        let elsewhere_verbatim = elsewhere.canonicalize().unwrap();
        let campaign = project.file_name().unwrap().to_str().unwrap();
        let refusal = match SessionCrossing::recover_at(
            &StoreLocation::Database(elsewhere.join("store.db")),
            &elsewhere_verbatim.join("journal.t1"),
            campaign,
        ) {
            Err(refusal) => refusal,
            Ok((_spine, _director, crossing)) => {
                drop(crossing);
                panic!("the relocated pair refuses at the distinct root")
            }
        };
        assert!(
            matches!(
                &refusal,
                TransitionError::InstallIncompatible {
                    detail: "journal-root/location-mismatch",
                    ..
                }
            ),
            "the distinct-directory refusal is the unchanged guard: {refusal:?}"
        );
    }
}

// --------------- (the re-review's FA-20 backward-compat fixtures)

#[test]
fn a_stored_binding_with_an_undenivable_root_id_still_refuses_the_reentry() {
    // (FA-20 backward compat, the guard half — every platform) The
    // re-entry's root-id ADOPTION (the installed binding is the
    // authority for its own identities once the location
    // equivalence holds) must never accept an ARBITRARY stored id:
    // a hand-installed binding whose root id matches NEITHER the
    // descriptor-derived id NOR the stored-location-derived id
    // refuses the binding-first re-entry, exactly as before. The
    // fixture builds the bootstrap's own founding-only shape
    // directly (the medium's founding append, the seam's binding
    // install, the bound journal's creation) so the re-entry runs
    // the real path.
    use engine_persist::reclaim::test_only_install_legacy_binding;
    let dir = TestDir::new("fa20-wrong-root-id");
    // The founding-only chain (the bootstrap's own intermediate
    // state — no journal, no session work).
    let mut medium = SqliteMedium::open(dir.db()).unwrap();
    let founding_record = RevisionRecord::founding(
        engine_persist::AuthorityMode::Standalone,
        "wrong-root-id",
        0,
    );
    let AppendOutcome::Accepted { .. } = medium.append(&founding_record, &[], None).unwrap() else {
        panic!("the founding appends");
    };
    let founding = founding_record.id();
    // The bound journal at the campaign root, its header carrying
    // the id the WRONG binding will claim is not its own.
    let wrong =
        engine_persist::reclaim::journal_root_id(&founding, "/a/location/the/binding/never/named");
    // The bound journal's header bytes, written directly (the
    // public `bound_header_bytes` — a clean empty bound journal,
    // exactly the fresh bootstrap's own creation shape).
    std::fs::write(
        dir.journal(),
        engine_persist::journal::bound_header_bytes(&founding, &wrong),
    )
    .unwrap();
    // The legacy-shaped binding: the CORRECT location, an id
    // derived from neither spelling.
    let location =
        engine_persist::reclaim::JournalRootBinding::location_descriptor(&dir.journal()).unwrap();
    let (_id, _outcome) =
        test_only_install_legacy_binding(&mut medium, &founding, &wrong, &location, 1).unwrap();
    drop(medium);
    let refusal = match SessionCrossing::open_bound_bootstrap(
        &StoreLocation::Database(dir.db()),
        &dir.journal(),
        "wrong-root-id",
    ) {
        Err(refusal) => refusal,
        Ok(crossing) => {
            drop(crossing);
            panic!("a stored root id from neither spelling must refuse the re-entry")
        }
    };
    assert!(
        matches!(
            refusal,
            TransitionError::InstallIncompatible {
                detail: "journal-root/binding-conflict",
                ..
            }
        ),
        "the adoption keeps the conflict discipline: {refusal:?}"
    );
}

#[cfg(windows)]
#[test]
fn a_legacy_verbatim_stored_binding_reenters_through_the_equivalence_path() {
    // (FA-20 backward compat, the reviewer's fixture) A PRE-
    // equivalence Windows binding holds the VERBATIM spelling's
    // location and the root id derived from it; the journal's bound
    // header carries that same id. The re-entry through the
    // ORDINARY spelling must proceed cleanly: the location
    // equivalence accepts the spelling, and the session ADOPTS the
    // installed root id (never the freshly derived one) for the
    // journal open. Runs only on Windows, where the verbatim
    // spelling is a real path form.
    //
    // (The CI corrective, diagnosed blind from the installer's
    // `journal-root/bootstrap-evidence-missing` refusal: the
    // publication's bootstrap-evidence check reads the journal AT
    // THE SUPPLIED LOCATION STRING AS A PATH — so the installer's
    // location must be a spelling the filesystem actually resolves.
    // A verbatim prefix DISABLES path normalization, including the
    // 8.3 short-name expansion the runner's temp directory spelling
    // may rely on (`RUNNER~1`); the fixture therefore derives the
    // verbatim spelling from `canonicalize` — the one source of the
    // TRUE physical spelling — and the ordinary spelling as its
    // strip, so both sides share one resolvable location whatever
    // the environment's short-name posture.)
    use engine_persist::reclaim::test_only_install_legacy_binding;
    let dir = TestDir::new("fa20-legacy-verbatim-binding");
    let project = dir.0.join("project");
    std::fs::create_dir(&project).unwrap();
    // The founding-only chain.
    let mut medium = SqliteMedium::open(dir.db()).unwrap();
    let founding_record = RevisionRecord::founding(
        engine_persist::AuthorityMode::Standalone,
        "legacy-verbatim",
        0,
    );
    let AppendOutcome::Accepted { .. } = medium.append(&founding_record, &[], None).unwrap() else {
        panic!("the founding appends");
    };
    let founding = founding_record.id();
    // The TRUE physical spellings, both from canonicalize: the
    // verbatim form the pre-equivalence binding stored, and the
    // ordinary form the re-entry derives.
    // The canonical spellings derive from the PROJECT DIRECTORY
    // (which exists) with the journal FILE NAME joined — the
    // round-8 CI failure's NotFound was the canonicalize of the
    // journal file BEFORE it was written; the directory's canonical
    // form is the same physical spelling the file will hold.
    let canonical_project = project.canonicalize().unwrap();
    let verbatim_journal = canonical_project.join("journal.t1");
    let verbatim_location = verbatim_journal.to_string_lossy().into_owned();
    fa20_trace(
        "legacy canonical (verbatim) journal",
        verbatim_journal.display(),
    );
    let ordinary_path = {
        let text = verbatim_location
            .strip_prefix(r"\\?\")
            .map(|stripped| stripped.to_owned())
            .unwrap_or_else(|| verbatim_location.clone());
        std::path::PathBuf::from(text)
    };
    fa20_trace("legacy ordinary journal", ordinary_path.display());
    // The PRE-EQUIVALENCE binding: the verbatim location and the id
    // derived from it (the installer's evidence check reads the
    // journal AT this spelling — the canonicalized form resolves).
    let verbatim_root_id = engine_persist::reclaim::journal_root_id(&founding, &verbatim_location);
    // The bound journal is written BEFORE the installer (the
    // round-9 CI corrective, confirmed by code reading: the
    // installer's bootstrap-evidence check READS the journal at the
    // supplied location — the file must exist when it runs; the
    // previous order wrote it after, so the read refused
    // bootstrap-evidence-missing with every path agreeing). The
    // id-triple trace (the round-9 instrumentation): the supplied
    // root id, the header id the write embeds, and the id the check
    // pins to — one derivation, the installer's SUPPLIED id (the
    // hypothesis of an id-spelling asymmetry is refuted by the
    // code: both sides use the same argument; the traces prove it
    // on the next run).
    let header_id = engine_persist::journal::bound_header_bytes(&founding, &verbatim_root_id);
    fa20_trace("legacy supplied root id", verbatim_root_id);
    fa20_trace(
        "legacy header id (the written bytes)",
        format!("{header_id:02x?}"),
    );
    std::fs::write(&verbatim_journal, &header_id).unwrap();
    fa20_trace("legacy installer location", &verbatim_location);
    let (_id, _outcome) = test_only_install_legacy_binding(
        &mut medium,
        &founding,
        &verbatim_root_id,
        &verbatim_location,
        1,
    )
    .unwrap();
    drop(medium);
    // THE RE-ENTRY through the ordinary spelling: clean, and the
    // session continues.
    let mut crossing = match SessionCrossing::open_bound_bootstrap(
        &StoreLocation::Database(dir.db()),
        &ordinary_path,
        "legacy-verbatim",
    ) {
        Ok(crossing) => crossing,
        Err(refusal) => {
            panic!(
                "the legacy verbatim-stored binding re-enters through the equivalence path: {refusal:?}"
            )
        }
    };
    let (mut spine, mut director) = scenario_pair(10, &near_region_4());
    run(&mut spine, &mut director, &near_region_4(), 10);
    crossing.publish_snapshot(&spine, &director).unwrap();
    drop(crossing);
}

#[cfg(unix)]
#[test]
fn a_non_utf8_twin_of_the_active_journal_refuses_the_bound_join() {
    // (The re-review's lossy-join corrective, the twin witness) The
    // bound join's spelling equivalence must derive through the
    // REPRESENTABLE descriptors: a non-UTF-8 TWIN of the active
    // journal's path (sharing its lossy spelling — the FA-21
    // collision class) must REFUSE the join typed at the descriptor
    // derivation, never lossy-compare its way in with a legacy
    // journal over a bound campaign. The bound campaign's root
    // carries a real U+FFFD (representable); the twin replaces its
    // UTF-8 bytes with one raw invalid byte.
    use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
    let near = near_region_4();
    let (mut spine, mut director) = scenario_pair(150, &near);
    let dir = TestDir::new("lossy-join-twin");
    let journal = dir.0.join("journal-\u{FFFD}.t1");
    let mut crossing = SessionCrossing::open_bound_bootstrap(
        &StoreLocation::Database(dir.db()),
        &journal,
        "lossy-join-twin",
    )
    .expect("the U+FFFD-bearing root is representable and binds");
    run(&mut spine, &mut director, &near, 100);
    crossing.publish_snapshot(&spine, &director).unwrap();
    crossing.checkpoint().unwrap();
    drop(crossing);
    // The twin: the same lossy spelling, different native bytes —
    // carrying a LEGACY journal (the exact hazard: without the
    // corrective, the lossy comparison admitted it and the pipeline
    // opened over THIS handle while the scan read the ACTIVE file).
    let mut name = journal.as_os_str().as_bytes().to_vec();
    let at = name
        .windows(3)
        .rposition(|window| window == [0xEF, 0xBF, 0xBD])
        .expect("the fixture journal path carries the U+FFFD character");
    name.splice(at..at + 3, [0xFF]);
    let twin = PathBuf::from(std::ffi::OsString::from_vec(name));
    assert_ne!(journal.as_os_str(), twin.as_os_str());
    assert_eq!(
        journal.to_string_lossy(),
        twin.to_string_lossy(),
        "the twin shares the lossy spelling — the hazard itself"
    );
    // PLATFORM TRUTH: where the filesystem cannot hold the raw byte
    // (APFS refuses non-UTF-8 names with EILSEQ), the twin cannot
    // exist and the hazard is unreachable by construction — the leg
    // returns with the platform's own refusal standing in.
    let legacy_journal = match T1Journal::open(&twin) {
        Ok(journal) => journal,
        Err(engine_persist::JournalError::Io { source, .. })
            if source.raw_os_error() == Some(92)
                || source.kind() == std::io::ErrorKind::InvalidFilename =>
        {
            // EILSEQ: the platform cannot hold the raw byte — the
            // twin cannot exist and the hazard is unreachable here.
            return;
        }
        Err(e) => panic!("the twin journal opens where the platform holds the name: {e}"),
    };
    let refusal = match SessionCrossing::open_at(
        &StoreLocation::Database(dir.db()),
        legacy_journal,
        "lossy-join-twin",
    ) {
        Err(refusal) => refusal,
        Ok(crossing) => {
            drop(crossing);
            panic!("the non-UTF-8 twin must refuse the bound join")
        }
    };
    assert!(
        matches!(
            refusal,
            PipelineError::Medium(MediumError::Chain {
                ref rule
            }) if rule == &"journal-root/location-not-representable"
        ),
        "the refusal is the typed descriptor derivation, never a lossy comparison: {refusal:?}"
    );
}

// ------------------------------------- (FA-11) the asset-inclusive backup

/// The admitted-asset envelope for a domain and payload — the
/// public `Encoder`'s length-prefixed form (the sample module's own
/// oracle precedent for the store's documented wire shape).
fn admitted_asset(domain: &str, payload: &[u8]) -> Vec<u8> {
    let mut encoder = Encoder::new();
    encoder.write_str(domain);
    encoder.write_bytes(payload);
    encoder.into_bytes()
}

/// The joint-acceptance fixture pair (the Wave-1a archive's exact
/// domains and payloads — the identities the ORACLE pins).
fn joint_fixture_assets() -> (
    (engine_persist::Hash, Vec<u8>),
    (engine_persist::Hash, Vec<u8>),
) {
    let shared_bytes = admitted_asset("postrust/joint-shared/1", b"joint-acceptance-shared");
    let distinct_bytes = admitted_asset("postrust/joint-distinct/1", b"joint-acceptance-distinct");
    let shared = engine_persist::hash::hash_object(&shared_bytes);
    let distinct = engine_persist::hash::hash_object(&distinct_bytes);
    // The ORACLE's pinned identities (measured actuals from the
    // Wave-1a fixture archive).
    assert_eq!(
        shared.hex(),
        "7617e84e25da2dbb76f1ada53b1fbe549209ccd7afbcc46a985a0e5868849f3e"
    );
    assert_eq!(
        distinct.hex(),
        "71da5783217c8714207c5495729dfb703caccaa7066d4319e48c653134ad0fca"
    );
    assert_eq!(shared_bytes.len(), 62);
    assert_eq!(distinct_bytes.len(), 66);
    ((shared, shared_bytes), (distinct, distinct_bytes))
}

#[test]
fn an_asset_bearing_campaign_backs_up_carries_and_restores_its_art() {
    // (FA-11) THE ASSET-INCLUSIVE CONTRACT: a campaign whose scene
    // references assets enumerates the recoverable set from the
    // CAPTURED database (HeadAndRetainedUndo, no TOCTOU), carries
    // every payload in the set (verified on every byte copied),
    // binds the inventory in a VERSION-5 manifest (written last),
    // re-derives and re-verifies everything from the backup alone,
    // and restores the art with the same staged-and-validated
    // discipline as the pair. A version-3/4 set over the same
    // campaign is the HISTORICAL pair: it verifies as the pair it
    // is, and its restore refuses TYPED (`AssetError::Missing`,
    // the first referenced identity named) before any output.
    use engine_slice::app::{AssetError, AssetInventoryScope, AssetKind, EditOp, ProjectService};
    let ((shared, shared_bytes), (distinct, distinct_bytes)) = joint_fixture_assets();
    let root = TestDir::new("fa11-asset-bearing");
    let project = root.0.join("project");
    let mut service = engine_slice::app::ProjectService::create(&project).unwrap();
    let shared_ref = service
        .register_asset(AssetKind::StaticMesh, shared_bytes.clone())
        .unwrap()
        .reference;
    let distinct_ref = service
        .register_asset(AssetKind::StaticMesh, distinct_bytes.clone())
        .unwrap()
        .reference;
    assert_eq!(shared_ref.hash, shared);
    assert_eq!(distinct_ref.hash, distinct);
    // Object 1 carries the shared reference; a real move records a
    // distinct translation. Object 2 carries BOTH references — two
    // references to the shared content plus another distinct
    // payload (the joint-acceptance shape).
    service
        .attach_asset(service.object().id, shared_ref)
        .unwrap();
    service
        .apply_edit(EditOp::MoveObject {
            id: 1,
            translation: [1.25, 0.0, -1.5],
        })
        .unwrap();
    let second = service
        .create_object("Pallet".to_owned(), [3.0, 4.0, -5.0])
        .unwrap();
    let mut object = service.object_with(second).unwrap().clone();
    object.assets = vec![shared_ref, distinct_ref];
    object.assets.sort_by_key(|reference| reference.hash);
    let edited = service.document().with_object(object).unwrap();
    let saved = service.save_document(&edited).unwrap();
    assert!(
        saved.changed,
        "the second object's references are a real revision"
    );
    service.close().unwrap();

    // The service canonicalized the project root at creation (the binding
    // stores the resolved spelling — /private/var on macOS, the long form
    // on Windows); every backup/restore leg below derives from the
    // canonical root or the bound-root check refuses a raw-spelling
    // restore before its intended leg on those platforms.
    let project = project.canonicalize().unwrap();

    // THE CAPTURE — a version-5 asset-bearing set.
    let backup = root.0.join("backup");
    backup_campaign(
        &project.join("store.db"),
        &project.join("journal.t1"),
        &backup,
    )
    .expect("the asset-bearing campaign captures, carries, and verifies");
    let inventory = read_asset_inventory(&backup)
        .unwrap()
        .expect("the asset-bearing set carries its inventory");
    assert_eq!(
        inventory.references,
        vec![
            (distinct, distinct_bytes.len() as u64),
            (shared, shared_bytes.len() as u64),
        ],
        "the inventory is the deduplicated union in its canonical ascending order"
    );
    assert!(
        matches!(
            inventory.scope,
            AssetInventoryScope::HeadAndRetainedUndo { revisions_walked } if revisions_walked >= 1
        ),
        "the scope tag names the ratified recoverable scope: {:?}",
        inventory.scope
    );
    // Every payload is the live art's exact bytes.
    for (identity, bytes) in [(shared, &shared_bytes), (distinct, &distinct_bytes)] {
        assert_eq!(
            std::fs::read(backup.join("assets").join(identity.hex())).unwrap(),
            *bytes,
            "the captured payload is the admitted bytes"
        );
    }
    // The re-verification re-derives the inventory from the captured
    // database and re-hashes every payload from the backup alone.
    verify_backup(&backup).expect("the asset-bearing set re-verifies");

    // TAMPER LEGS — every refusal actionable, and the source set
    // never touched (each leg runs over a copy).
    let copy_set = |name: &str| {
        let set = root.0.join(name);
        std::fs::create_dir(&set).unwrap();
        std::fs::copy(backup.join("store.db"), set.join("store.db")).unwrap();
        std::fs::copy(backup.join("journal.t1"), set.join("journal.t1")).unwrap();
        std::fs::copy(backup.join("MANIFEST"), set.join("MANIFEST")).unwrap();
        let _ = std::fs::create_dir(set.join("assets"));
        for identity in [shared, distinct] {
            std::fs::copy(
                backup.join("assets").join(identity.hex()),
                set.join("assets").join(identity.hex()),
            )
            .unwrap();
        }
        set
    };
    // Restoring only carries the manifest's files. Verification must
    // therefore work without opening any adjacent SQLite state.
    {
        let set = copy_set("isolated-audit");
        for suffix in ["-wal", "-shm", "-journal"] {
            std::fs::create_dir(set.join(format!("store.db{suffix}"))).unwrap();
        }
        let summary = verify_backup(&set).expect("verification isolates SQLite sidecars");
        assert_eq!(summary.head, verify_backup(&backup).unwrap().head);
        for suffix in ["-wal", "-shm", "-journal"] {
            let path = set.join(format!("store.db{suffix}"));
            assert_eq!(std::fs::read_dir(path).unwrap().count(), 0);
        }
    }
    // Even identical bytes from another set cannot make an incomplete
    // archive portable. Exercise each possible redirection separately.
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        for entry in [
            PathBuf::from("MANIFEST"),
            PathBuf::from("store.db"),
            PathBuf::from("journal.t1"),
            PathBuf::from("assets"),
            PathBuf::from("assets").join(shared.hex()),
        ] {
            let set = copy_set(&format!(
                "link-{}",
                entry.file_name().unwrap().to_string_lossy()
            ));
            let link = set.join(&entry);
            if link.is_dir() {
                std::fs::remove_dir_all(&link).unwrap();
            } else {
                std::fs::remove_file(&link).unwrap();
            }
            symlink(backup.join(&entry).canonicalize().unwrap(), &link).unwrap();
            assert!(
                matches!(verify_backup(&set), Err(BackupError::Layout { .. })),
                "{entry:?}"
            );
            if entry == Path::new("MANIFEST") {
                assert!(matches!(
                    read_asset_inventory(&set),
                    Err(BackupError::Layout { .. })
                ));
                assert!(matches!(
                    read_bound_provenance(&set),
                    Err(BackupError::Layout { .. })
                ));
            }
            assert!(std::fs::read_link(&link).is_ok());
        }
    }
    // A MISSING payload: an incomplete set.
    {
        let set = copy_set("fa11-missing");
        std::fs::remove_file(set.join("assets").join(shared.hex())).unwrap();
        assert!(matches!(
            verify_backup(&set),
            Err(BackupError::Incomplete { .. })
        ));
    }
    // A TRUNCATED payload: the recorded length binds.
    {
        let set = copy_set("fa11-truncated");
        let payload = set.join("assets").join(distinct.hex());
        let bytes = std::fs::read(&payload).unwrap();
        std::fs::write(&payload, &bytes[..bytes.len() - 8]).unwrap();
        assert!(matches!(
            verify_backup(&set),
            Err(BackupError::Incoherent { .. })
        ));
    }
    // A SUBSTITUTED payload (same length, different bytes): the
    // content identity binds.
    {
        let set = copy_set("fa11-substituted");
        let payload = set.join("assets").join(shared.hex());
        let mut bytes = std::fs::read(&payload).unwrap();
        bytes[0] ^= 0xff;
        std::fs::write(&payload, &bytes).unwrap();
        assert!(matches!(
            verify_backup(&set),
            Err(BackupError::Asset(AssetError::Corrupt { hash })) if hash == shared
        ));
    }
    // AN UNEXPECTED reference (the review's corrective: the leg
    // must PROVE the inventory cross-check, never vacuously pass):
    // a version-5 manifest carrying a FOREIGN reference the
    // captured database does not name refuses as incoherent. The
    // section is rebuilt by SPLICING the real manifest's tail (the
    // asset section is the file's last 8 + n*56 + 12 bytes — the
    // encoder's own field order), with the foreign entry appended
    // and the count bumped.
    {
        let set = copy_set("fa11-unexpected");
        let real_bytes = std::fs::read(set.join("MANIFEST")).unwrap();
        let inventory = read_asset_inventory(&set).unwrap().unwrap();
        let references = inventory.references.clone();
        let scope = inventory.scope;
        let section_len = 8 + references.len() * 56 + 12;
        let head = &real_bytes[..real_bytes.len() - section_len];
        let foreign = engine_persist::hash::hash_object(b"foreign-reference-payload");
        // The foreign entry is placed in the section's own ascending
        // order (the decode's order rule must PASS so the refusal
        // under test is the INVENTORY CROSS-CHECK, never the decode).
        let mut entries = references.clone();
        entries.push((foreign, 62));
        entries.sort_by_key(|(identity, _)| *identity);
        let mut enc = Encoder::new();
        enc.write_count(entries.len());
        for (identity, length) in &entries {
            enc.write_bytes(identity.as_bytes());
            enc.write_u64(0); // StaticMesh
            enc.write_u64(*length);
        }
        match scope {
            engine_slice::app::AssetInventoryScope::HeadAndRetainedUndo { revisions_walked } => {
                enc.write_u32(1);
                enc.write_u64(revisions_walked);
            }
        }
        let mut rebuilt = head.to_vec();
        rebuilt.extend_from_slice(&enc.into_bytes());
        std::fs::write(set.join("MANIFEST"), rebuilt).unwrap();
        let outcome = verify_backup(&set);
        assert!(
            matches!(&outcome, Err(BackupError::Incoherent { .. })),
            "the foreign reference refuses the inventory cross-check: {outcome:?}"
        );
    }
    // DECODE WITNESSES (the review's battery): the v5 asset
    // section's own refusal classes — order, duplication, the
    // scope discriminant, the kind discriminant, and the count
    // bound.
    {
        let set = copy_set("fa11-decode-witnesses");
        let real_bytes = std::fs::read(set.join("MANIFEST")).unwrap();
        let references = read_asset_inventory(&set).unwrap().unwrap().references;
        let section_len = 8 + references.len() * 56 + 12;
        let head = real_bytes[..real_bytes.len() - section_len].to_vec();
        let rebuild = |section: &[u8]| {
            let mut rebuilt = head.clone();
            rebuilt.extend_from_slice(section);
            std::fs::write(set.join("MANIFEST"), &rebuilt).unwrap();
            verify_backup(&set)
        };
        let reencode = |refs: &[(Hash, u64)]| -> Vec<u8> {
            let mut enc = Encoder::new();
            enc.write_count(refs.len());
            for (identity, length) in refs {
                enc.write_bytes(identity.as_bytes());
                enc.write_u64(0);
                enc.write_u64(*length);
            }
            enc.write_u32(1);
            enc.write_u64(5);
            enc.into_bytes()
        };
        // OUT OF ORDER: the descending pair refuses.
        let mut reversed = references.clone();
        reversed.reverse();
        assert!(
            matches!(
                rebuild(&reencode(&reversed)),
                Err(BackupError::ManifestCorrupt { .. })
            ),
            "the descending inventory refuses the order rule"
        );
        // DUPLICATE: the same identity twice refuses.
        let duplicated = vec![references[0], references[0]];
        assert!(
            matches!(
                rebuild(&reencode(&duplicated)),
                Err(BackupError::ManifestCorrupt { .. })
            ),
            "the duplicated inventory refuses the dedup rule"
        );
        // SCOPE DISCRIMINANT: an unknown value refuses.
        {
            let mut enc = Encoder::new();
            enc.write_count(references.len());
            for (identity, length) in &references {
                enc.write_bytes(identity.as_bytes());
                enc.write_u64(0);
                enc.write_u64(*length);
            }
            enc.write_u32(7);
            enc.write_u64(5);
            assert!(
                matches!(
                    rebuild(&enc.into_bytes()),
                    Err(BackupError::ManifestCorrupt { .. })
                ),
                "the unknown scope discriminant refuses"
            );
        }
        // KIND DISCRIMINANT: an unknown pipeline refuses.
        {
            let mut enc = Encoder::new();
            enc.write_count(1);
            enc.write_bytes(references[0].0.as_bytes());
            enc.write_u64(9);
            enc.write_u64(references[0].1);
            enc.write_u32(1);
            enc.write_u64(5);
            assert!(
                matches!(
                    rebuild(&enc.into_bytes()),
                    Err(BackupError::ManifestCorrupt { .. })
                ),
                "the unknown kind discriminant refuses"
            );
        }
        // COUNT BOUND: a count over the scene's own union ceiling
        // refuses at the decode's read_count.
        {
            let mut enc = Encoder::new();
            enc.write_count((1 << 20) + 1);
            enc.write_u32(1);
            enc.write_u64(5);
            assert!(
                matches!(
                    rebuild(&enc.into_bytes()),
                    Err(BackupError::ManifestCorrupt { .. })
                ),
                "the over-ceiling count refuses at the decode's own bound"
            );
        }
    }
    // THE HISTORICAL PAIR: a version-4 manifest over the SAME
    // captured pair (the PERSIST-02-to-FA-11 window's output — a
    // bound capture the pre-FA-11 tool could verify but never
    // carried art for) verifies as the pair it is — and its restore
    // refuses TYPED before any output. (A version-3 set is the
    // pre-binding legacy shape: no legacy campaign references scene
    // assets — the scene machinery rides the bound service — so the
    // version-3 half of the assets-not-captured semantics is the
    // empty-inventory restore, which the pair batteries already
    // pin.)
    {
        let set = root.0.join("fa11-historical-v4");
        std::fs::create_dir(&set).unwrap();
        std::fs::copy(backup.join("store.db"), set.join("store.db")).unwrap();
        std::fs::copy(backup.join("journal.t1"), set.join("journal.t1")).unwrap();
        let summary = verify_backup(&backup).unwrap();
        let journal_len = std::fs::metadata(set.join("journal.t1")).unwrap().len();
        let provenance = read_bound_provenance(&backup)
            .unwrap()
            .expect("the app project is a bound campaign");
        let journal_sha =
            engine_persist::hash::hash_object(&std::fs::read(set.join("journal.t1")).unwrap());
        let (founding, root_id) = installed_binding(&set.join("store.db"));
        let last_tx =
            engine_persist::journal::scan_bound_file(set.join("journal.t1"), &founding, &root_id)
                .unwrap()
                .committed
                .last()
                .map(|transaction| transaction.id.0)
                .unwrap_or_else(|| Hash::from_bytes(&[0u8; 32]).unwrap());
        let mut enc = Encoder::new();
        enc.write_str(BACKUP_MANIFEST_DOMAIN);
        enc.write_u32(4);
        enc.write_bytes(summary.head.as_bytes());
        enc.write_bytes(journal_sha.as_bytes());
        enc.write_u64(summary.records);
        enc.write_str(&summary.campaign_id);
        enc.write_bytes(last_tx.as_bytes());
        enc.write_u64(journal_len);
        enc.write_str("/the/source/journal.t1");
        enc.write_u64(1);
        enc.write_u32(1);
        enc.write_u32(1);
        enc.write_u32(1);
        enc.write_u32(1);
        enc.write_bytes(provenance.founding.as_bytes());
        enc.write_bytes(provenance.root_id.as_bytes());
        enc.write_str(&provenance.logical_root);
        enc.write_str(&provenance.selected_generation);
        enc.write_u64(provenance.dependency_generations.len() as u64);
        for name in &provenance.dependency_generations {
            enc.write_str(name);
        }
        std::fs::write(set.join("MANIFEST"), enc.into_bytes()).unwrap();
        verify_backup(&set).expect("the historical pair verifies as the pair it is");
        // THE TYPED RESTORE REFUSAL — before any output.
        let refusal = restore_backup(
            &set,
            &root.0.join("historical.db"),
            &root.0.join("historical.t1"),
        )
        .unwrap_err();
        assert!(
            matches!(
                &refusal,
                BackupError::Asset(AssetError::Missing { hash }) if *hash == distinct
            ),
            "the historical set's restore names the first referenced identity: {refusal:?}"
        );
        assert!(
            !root.0.join("historical.db").exists() && !root.0.join("historical.t1").exists(),
            "the typed refusal created no output"
        );
    }
    // THE IN-PLACE RESTORE: the disaster removes the whole project;
    // the set rebuilds the pair AND the art at the authorized
    // location; the recovered project resolves each asset to the
    // exact admitted bytes and carries the authored document.
    for entry in std::fs::read_dir(&project).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            let _ = std::fs::remove_file(&path);
        }
    }
    let _ = std::fs::remove_dir_all(project.join("assets"));
    restore_backup(
        &backup,
        &project.join("store.db"),
        &project.join("journal.t1"),
    )
    .expect("the asset-bearing set restores in place");
    for (identity, bytes) in [(shared, &shared_bytes), (distinct, &distinct_bytes)] {
        assert_eq!(
            std::fs::read(project.join("assets").join(identity.hex())).unwrap(),
            *bytes,
            "the restored payload is the admitted bytes"
        );
    }
    let recovered = ProjectService::open(&project).unwrap();
    assert_eq!(recovered.read_asset(&shared_ref).unwrap(), shared_bytes);
    assert_eq!(recovered.read_asset(&distinct_ref).unwrap(), distinct_bytes);
    let document = recovered.document();
    let pallet = document
        .objects()
        .iter()
        .find(|object| object.id == second)
        .expect("the recovered document carries the second object");
    assert_eq!(pallet.assets, vec![distinct_ref, shared_ref]);
    assert_eq!(pallet.translation, [3.0, 4.0, -5.0]);
    recovered.close().unwrap();
    // THE NEVER-QUIET-OVERWRITE RULE for art: a pre-existing asset
    // file under an identity refuses at the authorized root itself,
    // creating nothing (the pair's own existing-destination rule is
    // the destination matrix's battery; this is the art half).
    for entry in std::fs::read_dir(&project).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            let _ = std::fs::remove_file(&path);
        }
    }
    let _ = std::fs::remove_dir_all(project.join("assets"));
    std::fs::create_dir(project.join("assets")).unwrap();
    std::fs::write(
        project.join("assets").join(shared.hex()),
        b"pre-existing art",
    )
    .unwrap();
    let refusal = restore_backup(
        &backup,
        &project.join("store.db"),
        &project.join("journal.t1"),
    )
    .unwrap_err();
    assert!(
        matches!(refusal, BackupError::Layout { ref detail } if detail.contains("asset destination")),
        "the pre-existing asset file refuses the restore: {refusal:?}"
    );
    assert!(
        !project.join("store.db").exists() && !project.join("journal.t1").exists(),
        "the refused restore created no pair output"
    );
    assert_eq!(
        std::fs::read(project.join("assets").join(shared.hex())).unwrap(),
        b"pre-existing art",
        "the pre-existing file stands untouched"
    );

    // A prior attempt or another writer may own the staging name too.
    let assets = project.join("assets");
    std::fs::remove_file(assets.join(shared.hex())).unwrap();
    let staged = assets.join(format!("{}.staged", shared.hex()));
    std::fs::write(&staged, b"another writer's bytes").unwrap();
    let refusal = restore_backup(
        &backup,
        &project.join("store.db"),
        &project.join("journal.t1"),
    )
    .unwrap_err();
    assert!(matches!(
        refusal,
        BackupError::Asset(AssetError::Io { source, .. })
            if source.kind() == std::io::ErrorKind::AlreadyExists
    ));
    assert_eq!(std::fs::read(&staged).unwrap(), b"another writer's bytes");
    assert_eq!(std::fs::read_dir(&assets).unwrap().count(), 1);
    assert!(!project.join("store.db").exists());
    assert!(!project.join("journal.t1").exists());
}

#[test]
fn an_injected_restore_sync_failure_accounts_for_every_created_file() {
    // (NOTE 6) THE INJECTED-SYNC INTEGRATION LEG through the PUBLIC
    // restore_backup: the destination-directory publication fails
    // deterministically (the thread-local one-shot seam), and the
    // refusal is the typed durability classification with EVERY
    // file the attempt created removed — the pair, every asset
    // payload, and the assets directory — while the source set
    // stands untouched.
    use engine_slice::app::AssetKind;
    use engine_slice::app::ProjectService;
    let ((shared, shared_bytes), (distinct, distinct_bytes)) = joint_fixture_assets();
    let root = TestDir::new("review-injected-restore-sync");
    let project = root.0.join("project");
    let mut service = ProjectService::create(&project).unwrap();
    let shared_ref = service
        .register_asset(AssetKind::StaticMesh, shared_bytes.clone())
        .unwrap()
        .reference;
    let distinct_ref = service
        .register_asset(AssetKind::StaticMesh, distinct_bytes.clone())
        .unwrap()
        .reference;
    service
        .attach_asset(service.object().id, shared_ref)
        .unwrap();
    let second = service
        .create_object("Pallet".to_owned(), [3.0, 4.0, -5.0])
        .unwrap();
    let mut object = service.object_with(second).unwrap().clone();
    object.assets = vec![shared_ref, distinct_ref];
    object.assets.sort_by_key(|reference| reference.hash);
    let edited = service.document().with_object(object).unwrap();
    service.save_document(&edited).unwrap();
    service.close().unwrap();
    // Canonical root (the service resolved the spelling at creation —
    // see the asset-bearing battery's note; raw-spelling restores refuse
    // at the bound-root check on macOS /var and Windows 8.3 temps).
    let project = project.canonicalize().unwrap();
    let backup = root.0.join("backup");
    backup_campaign(
        &project.join("store.db"),
        &project.join("journal.t1"),
        &backup,
    )
    .unwrap();
    // THE INJECTED FAILURE at the publication boundary — the
    // restore runs IN PLACE (the app project is a bound campaign:
    // its own root is the one authorized destination), over the
    // disaster-removed campaign.
    for entry in std::fs::read_dir(&project).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            let _ = std::fs::remove_file(&path);
        }
    }
    let _ = std::fs::remove_dir_all(project.join("assets"));
    engine_slice::backup::test_fail_next_restore_sync();
    let refusal = restore_backup(
        &backup,
        &project.join("store.db"),
        &project.join("journal.t1"),
    )
    .unwrap_err();
    assert!(
        matches!(
            refusal,
            BackupError::Durability {
                artifact: "restored assets-directory sync",
                ..
            }
        ),
        "the injected sync failure surfaces at the FIRST publication boundary (the \
         restored assets directory's own sync, inside the accounted sequence): \
         {refusal:?}"
    );
    // THE ACCOUNTING: nothing the attempt created remains, and the
    // source set stands.
    assert!(
        !project.join("store.db").exists()
            && !project.join("journal.t1").exists()
            && !project.join("assets").exists(),
        "every file the attempt created was removed (the pair, the payloads, the \
         assets directory)"
    );
    assert!(verify_backup(&backup).is_ok(), "the source set stands");
    // A borrowed empty directory must be synced on success but never
    // removed on failure, whether copying or final publication failed.
    let assets = project.join("assets");
    std::fs::create_dir(&assets).unwrap();
    let db = project.join("store.db");
    let journal = project.join("journal.t1");
    engine_slice::backup::test_fail_next_asset_rename();
    assert!(matches!(
        restore_backup(&backup, &db, &journal),
        Err(BackupError::Io {
            op: "publish the restored asset",
            ..
        })
    ));
    assert_eq!(std::fs::read_dir(&assets).unwrap().count(), 0);
    assert!(!db.exists() && !journal.exists());
    engine_slice::backup::test_fail_next_restore_sync();
    assert!(matches!(
        restore_backup(&backup, &db, &journal),
        Err(BackupError::Durability {
            artifact: "restored assets-directory sync",
            ..
        })
    ));
    assert_eq!(std::fs::read_dir(&assets).unwrap().count(), 0);
    assert!(!db.exists() && !journal.exists());
    // The retry (the seam is one-shot) completes.
    restore_backup(
        &backup,
        &project.join("store.db"),
        &project.join("journal.t1"),
    )
    .expect("the retry restores once the transient failure clears");
    for (identity, bytes) in [(shared, &shared_bytes), (distinct, &distinct_bytes)] {
        assert_eq!(
            std::fs::read(project.join("assets").join(identity.hex())).unwrap(),
            *bytes,
            "the retried restore's payload is the set's"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_dangling_symlink_at_an_asset_destination_refuses_and_never_touches_it() {
    // (BLOCKER 2, the reviewer's RED case) A DANGLING SYMLINK at an
    // asset destination has exists() == false yet fails create_new
    // (the symlink itself is a pre-existing directory entry). The
    // refusal must leave the symlink UNTOUCHED (never remove the
    // failed destination — the never-touch law), remove every file
    // THIS attempt successfully claimed (the earlier asset payloads
    // and the pair — no leaks), and clean up the attempt-created
    // assets directory.
    use std::os::unix::fs::symlink;
    let ((shared, shared_bytes), (distinct, _distinct_bytes)) = joint_fixture_assets();
    let root = TestDir::new("blocker2-dangling-symlink");
    let project = root.0.join("project");
    let mut service = engine_slice::app::ProjectService::create(&project).unwrap();
    let shared_ref = service
        .register_asset(
            engine_slice::app::AssetKind::StaticMesh,
            shared_bytes.clone(),
        )
        .unwrap()
        .reference;
    let distinct_ref = service
        .register_asset(
            engine_slice::app::AssetKind::StaticMesh,
            admitted_asset("postrust/joint-distinct/1", b"joint-acceptance-distinct"),
        )
        .unwrap()
        .reference;
    assert_eq!(distinct_ref.hash, distinct);
    service
        .attach_asset(service.object().id, shared_ref)
        .unwrap();
    let second = service
        .create_object("Pallet".to_owned(), [3.0, 4.0, -5.0])
        .unwrap();
    let mut object = service.object_with(second).unwrap().clone();
    object.assets = vec![shared_ref, distinct_ref];
    object.assets.sort_by_key(|reference| reference.hash);
    let edited = service.document().with_object(object).unwrap();
    service.save_document(&edited).unwrap();
    service.close().unwrap();
    // The CANONICAL project root (the service's binding stores the
    // resolved spelling; see the FA-11 battery's note).
    let project = project.canonicalize().unwrap();
    let backup = root.0.join("backup");
    backup_campaign(
        &project.join("store.db"),
        &project.join("journal.t1"),
        &backup,
    )
    .unwrap();
    // The disaster removes the campaign; the restore goes to a fresh
    // root whose assets directory carries the DANGLING SYMLINK at
    // the LAST-claimed destination's identity (the claim loop
    // reaches it after the earlier payload's successful claim —
    // ascending order: distinct 71da… claims first, shared 7617…
    // second; the symlink sits at the SECOND so the first claim's
    // leak is proven too).
    for entry in std::fs::read_dir(&project).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            let _ = std::fs::remove_file(&path);
        }
    }
    let _ = std::fs::remove_dir_all(project.join("assets"));
    // The restore goes IN PLACE (the bound campaign's own root is
    // the one authorized destination); the assets directory is
    // recreated with the DANGLING SYMLINK at the LAST-claimed
    // destination's identity (ascending order: distinct 71da…
    // claims first, shared 7617… second — the symlink sits at the
    // SECOND so the first claim's leak is proven too).
    let destination = project.clone();
    let assets_dir = destination.join("assets");
    let db = destination.join("store.db");
    let journal = destination.join("journal.t1");
    let outside = root.0.join("other-project");
    std::fs::create_dir(&outside).unwrap();
    symlink(&outside, &assets_dir).unwrap();
    assert!(matches!(
        restore_backup(&backup, &db, &journal),
        Err(BackupError::Layout { .. })
    ));
    assert_eq!(std::fs::read_link(&assets_dir).unwrap(), outside);
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
    assert!(!db.exists() && !journal.exists());
    std::fs::remove_file(&assets_dir).unwrap();

    // An early claim refusal must also release a freshly created directory.
    for path in [&db, &journal] {
        symlink(outside.join("missing"), path).unwrap();
        assert!(matches!(
            restore_backup(&backup, &db, &journal),
            Err(BackupError::Io { .. })
        ));
        assert_eq!(std::fs::read_link(path).unwrap(), outside.join("missing"));
        assert!(!assets_dir.exists());
        std::fs::remove_file(path).unwrap();
        assert!(!db.exists() && !journal.exists());
    }

    std::fs::create_dir_all(&assets_dir).unwrap();
    let symlinked = assets_dir.join(shared.hex());
    symlink("/a/target/that/does/not/exist", &symlinked).unwrap();
    assert!(
        !symlinked.exists(),
        "the symlink is dangling — exists() is false while the entry stands"
    );
    let refusal = restore_backup(
        &backup,
        &destination.join("store.db"),
        &destination.join("journal.t1"),
    )
    .unwrap_err();
    assert!(
        matches!(&refusal, BackupError::Io { op, .. } if op == &"claim the asset destination"),
        "the dangling symlink fails the exclusive claim, typed: {refusal:?}"
    );
    // THE SYMLINK STANDS UNTOUCHED (never the failed destination).
    assert!(
        std::fs::symlink_metadata(&symlinked).is_ok(),
        "the pre-existing dangling symlink is NOT removed on the refusal"
    );
    // Release the pair and earlier claim, preserving the existing directory.
    assert!(!destination.join("store.db").exists());
    assert!(!destination.join("journal.t1").exists());
    assert!(
        !assets_dir.join(distinct.hex()).exists(),
        "the earlier successfully-claimed payload is released (no leak)"
    );
    assert!(
        assets_dir.exists(),
        "the assets directory still holds the pre-existing symlink — the cleanup \\
         never removed a directory containing a foreign entry"
    );
    let _ = std::fs::remove_file(&symlinked);
    let _ = std::fs::remove_dir(&assets_dir);
}

#[test]
fn an_injected_asset_publication_failure_leaves_no_staged_payload() {
    // (SF 1's verified witness) A failed asset-publication RENAME
    // must remove the attempt's own staged payload before the
    // refusal escapes — no `.staged` survives anywhere in the
    // destination, and the outer accounting still removes every
    // final path the attempt created (the pair, the earlier
    // successfully-published payloads, the assets directory). The
    // rename fails through the lane's established thread-local
    // one-shot seam (the destination-sync seam's own shape) — the
    // deterministic injection for a window no external fixture can
    // reach (the claim and the staging both succeed; only the
    // publication refuses).
    let ((shared, shared_bytes), (distinct, distinct_bytes)) = joint_fixture_assets();
    let root = TestDir::new("sf1-staged-leak");
    let project = root.0.join("project");
    let mut service = engine_slice::app::ProjectService::create(&project).unwrap();
    let shared_ref = service
        .register_asset(
            engine_slice::app::AssetKind::StaticMesh,
            shared_bytes.clone(),
        )
        .unwrap()
        .reference;
    let distinct_ref = service
        .register_asset(
            engine_slice::app::AssetKind::StaticMesh,
            distinct_bytes.clone(),
        )
        .unwrap()
        .reference;
    service
        .attach_asset(service.object().id, shared_ref)
        .unwrap();
    let second = service
        .create_object("Pallet".to_owned(), [3.0, 4.0, -5.0])
        .unwrap();
    let mut object = service.object_with(second).unwrap().clone();
    object.assets = vec![shared_ref, distinct_ref];
    object.assets.sort_by_key(|reference| reference.hash);
    let edited = service.document().with_object(object).unwrap();
    service.save_document(&edited).unwrap();
    service.close().unwrap();
    let project = project.canonicalize().unwrap();
    let backup = root.0.join("backup");
    backup_campaign(
        &project.join("store.db"),
        &project.join("journal.t1"),
        &backup,
    )
    .unwrap();
    // The disaster; the restore runs in place with the rename seam
    // armed — the FIRST payload stages and flushes, its publication
    // refuses, and the refusal must carry no staged residue.
    for entry in std::fs::read_dir(&project).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            let _ = std::fs::remove_file(&path);
        }
    }
    let _ = std::fs::remove_dir_all(project.join("assets"));
    engine_slice::backup::test_fail_next_asset_rename();
    let refusal = restore_backup(
        &backup,
        &project.join("store.db"),
        &project.join("journal.t1"),
    )
    .unwrap_err();
    assert!(
        matches!(&refusal, BackupError::Io { op, .. } if op == &"publish the restored asset"),
        "the injected rename failure surfaces typed: {refusal:?}"
    );
    let assets_dir = project.join("assets");
    if let Ok(entries) = std::fs::read_dir(&assets_dir) {
        for entry in entries {
            let name = entry.unwrap().file_name().into_string().unwrap();
            assert!(
                !name.ends_with(".staged"),
                "no staged payload survives the refusal: {name}"
            );
        }
    }
    // The outer accounting removed every final path (the first
    // payload was PUBLISHED before the seam fired? No — the seam
    // fires on the FIRST rename, so no payload published; the pair
    // and the assets directory are the attempt's whole footprint).
    assert!(
        !assets_dir.join(distinct.hex()).exists() && !assets_dir.join(shared.hex()).exists(),
        "no payload was published (the seam fired on the first rename)"
    );
    assert!(!project.join("store.db").exists() && !project.join("journal.t1").exists());
    assert!(
        !assets_dir.exists(),
        "the attempt-created assets directory is removed (nothing staged survived to \
         defeat it)"
    );
    // The retry (the seam is one-shot) completes.
    restore_backup(
        &backup,
        &project.join("store.db"),
        &project.join("journal.t1"),
    )
    .expect("the retry restores once the transient failure clears");
    for (identity, bytes) in [(shared, &shared_bytes), (distinct, &distinct_bytes)] {
        assert_eq!(
            std::fs::read(project.join("assets").join(identity.hex())).unwrap(),
            *bytes,
            "the retried restore's payload is the set's"
        );
    }
}
