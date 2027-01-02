use super::*;

fn temp_db(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "s7-pp-b1-{}-{}-{}",
        name,
        std::process::id(),
        crate::test_roots::next_seq()
    ));
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(format!("{}-wal", path.display()));
    let _ = std::fs::remove_file(format!("{}-shm", path.display()));
    path
}

fn sample_object(payload: &[u8]) -> StoredObject {
    // A well-formed domain-tagged object (the Encoder's
    // length-prefixed string form).
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&(7u64).to_le_bytes());
    bytes.extend_from_slice(b"s7/test/");
    bytes.extend_from_slice(payload);
    StoredObject::new(bytes).unwrap()
}

#[test]
fn fresh_open_is_unfounded_and_founds_cleanly() {
    let path = temp_db("fresh");
    let mut medium = SqliteMedium::open(&path).unwrap();
    assert_eq!(medium.head().unwrap(), None);
    assert!(medium.campaign().is_none());

    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "pp-b1-test", 0);
    let outcome = medium.append(&founding, &[], None).unwrap();
    let AppendOutcome::Accepted { tier, .. } = outcome else {
        panic!("the founding append accepts: {outcome:?}")
    };
    assert_eq!(tier, SyncTier::TransactionalWalFull);
    assert_eq!(medium.head().unwrap(), Some(founding.id()));
    assert_eq!(medium.campaign().map(|(f, _, _)| f), Some(founding.id()));

    let summary = medium.validate().unwrap();
    assert_eq!(summary.head, founding.id());
    assert_eq!(summary.height, 0);
    assert_eq!(summary.records, 1);
    drop(medium);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn reopen_validates_and_the_authority_row_survives() {
    let path = temp_db("reopen");
    {
        let mut medium = SqliteMedium::open(&path).unwrap();
        let founding = RevisionRecord::founding(AuthorityMode::Standalone, "pp-b1-reopen", 3);
        medium.append(&founding, &[], None).unwrap();
    }
    {
        let mut medium = SqliteMedium::open(&path).unwrap();
        let founding = RevisionRecord::founding(AuthorityMode::Standalone, "pp-b1-reopen", 3);
        assert_eq!(medium.head().unwrap(), Some(founding.id()));
        let summary = medium.validate().unwrap();
        assert_eq!(summary.campaign_id, "pp-b1-reopen");
        assert_eq!(summary.records, 1);
    }
    let _ = std::fs::remove_file(&path);
}

/// The store-open journal-mode race (the s6 anchor-poll class, first
/// seen in CI run 46350118056): a concurrent probe holding the FRESH
/// database across the founding open's WAL transition must not
/// defeat the open. Converting a fresh database into WAL mode takes
/// the database file's EXCLUSIVE lock, and that acquisition does not
/// run under the busy handler — a probe mid-write (an open write
/// transaction) returns SQLITE_BUSY immediately — so the founding
/// open must tolerate the transient holder and complete once it
/// releases. The competitor is a real connection holding a real
/// lock, never a fault simulation: the probe opens the fresh
/// database FIRST (a channel barrier orders the interleaving — the
/// lock is verifiably held before the founding open starts), holds
/// an open write transaction for a bounded window, then releases.
#[test]
fn a_concurrent_anchor_probe_does_not_defeat_the_founding_open() {
    let path = temp_db("transition-race");
    let probe_path = path.clone();
    let (held_tx, held_rx) = std::sync::mpsc::channel::<()>();
    let probe = std::thread::spawn(move || {
        let probe = Connection::open(&probe_path).unwrap();
        probe.execute_batch("BEGIN IMMEDIATE").unwrap();
        probe
            .execute("CREATE TABLE anchor_probe (x INTEGER)", [])
            .unwrap();
        held_tx.send(()).expect("the probe announces its hold");
        std::thread::sleep(Duration::from_millis(400));
        probe.execute_batch("ROLLBACK").unwrap();
    });
    held_rx.recv().expect("the probe holds the write lock");
    // The founding open under the production configuration: the
    // transition collides with the probe's lock and must outlast it.
    let mut medium =
        SqliteMedium::open(&path).expect("the founding open tolerates the concurrent probe");
    // A successful open proves the probe released (the transition
    // needs the exclusive lock); the join reaps the thread.
    probe.join().expect("the probe thread finishes");
    // The open completed the full founding contract: an unfounded
    // head, and a founding append is accepted on the converted
    // database (the tolerance never bypasses the acceptance
    // boundary).
    assert_eq!(medium.head().unwrap(), None);
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "pp-b1-race", 0);
    let outcome = medium.append(&founding, &[], None).unwrap();
    assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
    assert_eq!(medium.head().unwrap(), Some(founding.id()));
    drop(medium);
    let _ = std::fs::remove_file(&path);
}

/// The fail-closed law of the tolerated transition: a lock that
/// PERSISTS past the configured budget is the typed contention
/// refusal — never a hang, never an unbounded loop, never success.
/// The competitor holds its write transaction across the whole
/// attempt (the anchor-probe interleaving that never releases), and
/// the open runs with the shortened 150ms budget exactly as the
/// neighboring contention batteries shorten it.
#[test]
fn a_lock_persistent_past_the_transition_budget_refuses_the_typed_contention() {
    let path = temp_db("transition-refusal");
    // A competitor holding the fresh database's write lock for the
    // whole attempt: BEGIN IMMEDIATE acquires it immediately.
    let foreign = Connection::open(&path).unwrap();
    foreign.execute_batch("BEGIN IMMEDIATE").unwrap();
    foreign
        .execute("CREATE TABLE anchor_probe (x INTEGER)", [])
        .unwrap();
    let quick = SqliteMediumConfig {
        busy_timeout: Duration::from_millis(150),
    };
    let started = std::time::Instant::now();
    match SqliteMedium::open_with(&path, &quick, None) {
        Err(MediumError::Contention { .. }) => {}
        Err(other) => panic!(
            "the persistent lock surfaces the typed contention, never the \
             generic class: {other:?}"
        ),
        Ok(_) => panic!("a persistent lock must refuse the founding open"),
    }
    let waited = started.elapsed();
    assert!(
        waited >= quick.busy_timeout,
        "the full budget was granted before the refusal: {waited:?}"
    );
    assert!(waited < Duration::from_secs(30), "never a hang: {waited:?}");
    foreign.execute_batch("ROLLBACK").unwrap();
    drop(foreign);
    // The refusal left the durable state untouched: a normal open
    // still finds a fresh, unfounded database.
    let mut medium = SqliteMedium::open(&path).unwrap();
    assert_eq!(medium.head().unwrap(), None);
    drop(medium);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn regular_append_walks_and_rejects_stale_parents() {
    let path = temp_db("regular");
    let mut medium = SqliteMedium::open(&path).unwrap();
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "pp-b1-regular", 0);
    medium.append(&founding, &[], None).unwrap();
    let founding_id = founding.id();

    let object = sample_object(b"payload-one");
    let regular = RevisionRecord::regular(founding_id, 0, 9).with_content_refs(vec![object.hash()]);
    let AppendOutcome::Accepted { id, .. } = medium
        .append(&regular, &[object], Some(founding_id))
        .unwrap()
    else {
        panic!("the regular append accepts")
    };
    assert_eq!(id, regular.id());

    // A stale writer against the superseded parent.
    let stale_object = sample_object(b"payload-two");
    let stale =
        RevisionRecord::regular(founding_id, 0, 10).with_content_refs(vec![stale_object.hash()]);
    let outcome = medium
        .append(&stale, &[stale_object], Some(founding_id))
        .unwrap();
    assert_eq!(
        outcome,
        AppendOutcome::RejectedStaleParent {
            observed: Some(regular.id())
        }
    );

    let summary = medium.validate().unwrap();
    assert_eq!(summary.records, 2);
    assert_eq!(summary.height, 1);
    drop(medium);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn read_only_audit_validates_and_refuses_appends() {
    let path = temp_db("readonly");
    {
        let mut medium = SqliteMedium::open(&path).unwrap();
        let founding = RevisionRecord::founding(AuthorityMode::Standalone, "pp-b1-audit", 0);
        medium.append(&founding, &[], None).unwrap();
    }
    let mut audit = SqliteMedium::open_read_only(&path).unwrap();
    let summary = audit.validate().unwrap();
    assert_eq!(summary.records, 1);
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "pp-b1-audit", 0);
    let refused = audit.append(&founding, &[], None);
    assert!(matches!(refused, Err(MediumError::Sqlite { .. })));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn busy_timeout_is_checked_before_creation_and_preserves_millisecond_truncation() {
    let path = temp_db("timeout");
    let maximum = Duration::from_millis(i32::MAX as u64);
    for busy_timeout in [maximum + Duration::from_millis(1), Duration::MAX] {
        assert!(matches!(
            SqliteMedium::open_with(&path, &SqliteMediumConfig { busy_timeout }, None),
            Err(MediumError::Sqlite {
                op: "validate busy_timeout",
                ..
            })
        ));
        assert!(!path.exists());
    }
    let fraction = Duration::from_nanos(999_999);
    for busy_timeout in [Duration::ZERO, fraction, maximum, maximum + fraction] {
        let db =
            SqliteMedium::open_with(&path, &SqliteMediumConfig { busy_timeout }, None).unwrap();
        let actual: i64 = db
            .conn
            .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
            .unwrap();
        assert_eq!(actual as u128, busy_timeout.as_millis());
        assert!(db.conn.busy_timeout(Duration::MAX).is_err());
        let unchanged: i64 = db
            .conn
            .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
            .unwrap();
        assert_eq!(unchanged, actual);
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "pin the compatibility-only cleanup behavior"
)]
fn deferred_constraint_distinguishes_commit_from_successful_cleanup() {
    let path = temp_db("deferred");
    let mut conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "PRAGMA foreign_keys=ON;
        CREATE TABLE parent(id INTEGER PRIMARY KEY);
        CREATE TABLE child(p REFERENCES parent(id) DEFERRABLE INITIALLY DEFERRED);",
    )
    .unwrap();
    for cleanup in [false, true] {
        let mut tx = conn.transaction().unwrap();
        tx.execute("INSERT INTO child VALUES(1)", []).unwrap();
        if cleanup {
            tx.set_drop_behavior(compat::DropBehavior::Commit);
            tx.finish().unwrap();
        } else {
            let error = tx.commit().unwrap_err();
            assert_eq!(error.sqlite_extended_error_code(), Some(787));
        }
        assert!(conn.is_autocommit());
        let reader = Connection::open(&path).unwrap();
        let rows: i64 = reader
            .query_row("SELECT count(*) FROM child", [], |row| row.get(0))
            .unwrap();
        assert_eq!(rows, 0);
    }
    let tx = conn.transaction().unwrap();
    tx.execute_batch("INSERT INTO child VALUES(1); INSERT INTO parent VALUES(1);")
        .unwrap();
    tx.commit().unwrap();
    assert!(conn.is_autocommit());
    drop(conn);
    let rows: i64 = Connection::open(&path)
        .unwrap()
        .query_row("SELECT count(*) FROM child", [], |row| row.get(0))
        .unwrap();
    assert_eq!(rows, 1);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn sql_extension_loading_is_denied_on_a_provider_connection() {
    let path = temp_db("extensions");
    let db = SqliteMedium::open(&path).unwrap();
    let err = db
        .conn
        .execute_batch("SELECT load_extension('postrust-disabled');")
        .unwrap_err();
    assert!(
        matches!(err, compat::Error::SqliteFailure(_, Some(ref message)) if message.contains("not authorized")),
        "{err:?}"
    );
    drop(db);
    std::fs::remove_file(path).unwrap();
}
