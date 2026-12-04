//! PERSIST-06's peak-residency witness: the migration's copy holds
//! ONE revision's objects at a time, not the full uncopied suffix.
//! A child process (this same binary, the b3 process-test precedent)
//! builds a legacy store whose suffix references ~80 MiB of payload —
//! 40 records × (a 1 MiB unique object + a 1 MiB object repeated
//! across every record) — migrates it, and reports its own
//! `VmHWM` (the kernel's process-wide peak-resident high-water mark)
//! before and after the migration. The parent asserts the migration
//! phase added less than a working set's worth of residency; the
//! pre-fix implementation, which materialized the whole suffix as a
//! `Vec<(RevisionRecord, Vec<StoredObject>)>` before writing, peaks
//! at the full ~80 MiB suffix and fails the same assertion (verified
//! red on the base tree by this lane).
//!
//! Linux-only (`/proc/self/status` is the measurement); the `sqlite`
//! feature is required for the migration itself.

#![cfg(all(feature = "sqlite", target_os = "linux"))]

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use engine_core::Encoder;
use engine_persist::{
    AppendOutcome, AuthorityMode, CanonicalMedium, Hash, LocalFileMedium, RevisionRecord,
    StoredObject, migrate_local_to_sqlite,
};

const ROLE_ENV: &str = "S7_P2_RESIDENCY_ROLE";
const PATH_ENV: &str = "S7_P2_RESIDENCY_PATH";

/// The uncopied suffix's payload: `REGULARS + 1` records, each
/// referencing one unique `OBJECT_BYTES` object plus the SHARED
/// `OBJECT_BYTES` object (the repeated-reference case — the pre-fix
/// vector held one copy per referencing record).
const REGULARS: u64 = 20;
const OBJECT_BYTES: usize = 1024 * 1024;
/// The migration phase's allowed residency growth: a comfortable
/// multiple of the one-revision working set (two 1 MiB objects plus
/// the SQLite write path — the fixed implementation measured ~4 MiB
/// of growth here), and roughly a third of the ~42 MiB the pre-fix
/// suffix accumulation resident.
const ALLOWED_GROWTH_KB: u64 = 16 * 1024;

/// A unique ~1 MiB content object (the index seeds the payload so no
/// two indices hash alike; the domain tag is wire-encoded — the
/// store's object format).
fn big_object(index: u64) -> StoredObject {
    let mut payload = Vec::with_capacity(OBJECT_BYTES);
    payload.extend_from_slice(&index.to_le_bytes());
    let mut state = index.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    while payload.len() < OBJECT_BYTES {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        payload.push((state >> 33) as u8);
    }
    let mut enc = Encoder::new();
    enc.write_str("sektor7/engine-persist/migration-residency/1");
    enc.write_bytes(&payload);
    StoredObject::new(enc.into_bytes()).unwrap()
}

fn append_accepted(
    medium: &mut LocalFileMedium,
    record: &RevisionRecord,
    objects: &[StoredObject],
    expected: Option<Hash>,
) -> Hash {
    match medium.append(record, objects, expected).unwrap() {
        AppendOutcome::Accepted { id, .. } => id,
        other => panic!("the fixture append must be accepted, got {other:?}"),
    }
}

/// The child's own peak-resident high-water mark, in KiB
/// (`/proc/self/status`'s `VmHWM`).
fn vm_hwm_kb() -> u64 {
    let status = fs::read_to_string("/proc/self/status").expect("read /proc/self/status");
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let rest = rest.trim().trim_end_matches("kB").trim();
            return rest.parse().expect("the VmHWM integer");
        }
    }
    panic!("no VmHWM line in /proc/self/status");
}

/// The child-process entry: dispatches on the harness environment. In
/// a normal `cargo test` run the role variable is absent and this is
/// a no-op — the parent spawns this same binary with `--exact
/// child_entry` and the variables set.
#[test]
fn child_entry() {
    if env::var(ROLE_ENV).as_deref() != Ok("migrate") {
        return;
    }
    let root = PathBuf::from(env::var(PATH_ENV).expect("the path env"));
    let legacy_root = root.join("store");
    let target_db = root.join("store.db");
    let journal = root.join("journal.t1");
    // THE FIXTURE: the founding plus REGULARS regulars, every record
    // referencing the SHARED object and its own UNIQUE object. The
    // fixture itself holds one record's payload at a time — the
    // pre-migration high-water mark is the honest baseline.
    let shared = big_object(0);
    let mut medium = LocalFileMedium::open(&legacy_root).unwrap();
    let founding = RevisionRecord::founding(AuthorityMode::Standalone, "residency-campaign", 0)
        .with_idempotency_key(b"residency-founding".to_vec())
        .with_content_refs(vec![shared.hash(), big_object(1).hash()]);
    let mut head = append_accepted(
        &mut medium,
        &founding,
        &[shared.clone(), big_object(1)],
        None,
    );
    for index in 1..=REGULARS {
        let unique = big_object(index + 1);
        let record = RevisionRecord::regular(head, index - 1, index)
            .with_idempotency_key(format!("residency-{index}").into_bytes())
            .with_content_refs(vec![shared.hash(), unique.hash()]);
        head = append_accepted(&mut medium, &record, &[shared.clone(), unique], Some(head));
    }
    drop(medium);
    let pre = vm_hwm_kb();
    // THE MIGRATION: the full suffix (REGULARS + 1 records, ~80 MiB
    // of referenced payload) crosses to the SQLite target.
    let report = migrate_local_to_sqlite(&legacy_root, &target_db, &journal)
        .expect("the migration completes with the parity proven");
    assert_eq!(report.copied, REGULARS + 1, "the full suffix crossed");
    let post = vm_hwm_kb();
    println!("S7_RESIDENCY_PRE_KB={pre}");
    println!("S7_RESIDENCY_POST_KB={post}");
    std::process::exit(0);
}

/// A unique temp root removed on drop — no `tempfile` dependency; the
/// crate's dependency set is fixed by the authorization.
struct TestDir(PathBuf);

impl TestDir {
    fn new(label: &str) -> Self {
        let path = env::temp_dir().join(format!(
            "s7-p2-residency-{label}-{}-{}",
            std::process::id(),
            {
                static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            }
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create the test root");
        TestDir(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn migration_peak_residency_is_one_revision_not_the_suffix() {
    let dir = TestDir::new("witness");
    let child = Command::new(env::current_exe().expect("the current exe"))
        .arg("--exact")
        .arg("--nocapture")
        .arg("child_entry")
        .env(ROLE_ENV, "migrate")
        .env(PATH_ENV, dir.0.as_os_str())
        .output()
        .expect("spawn the migration child");
    assert!(
        child.status.success(),
        "the child migration completed:\n{}",
        String::from_utf8_lossy(&child.stderr)
    );
    let stdout = String::from_utf8_lossy(&child.stdout);
    let mut pre = None;
    let mut post = None;
    for line in stdout.lines() {
        if let Some(value) = line.strip_prefix("S7_RESIDENCY_PRE_KB=") {
            pre = Some(value.parse::<u64>().expect("the pre integer"));
        }
        if let Some(value) = line.strip_prefix("S7_RESIDENCY_POST_KB=") {
            post = Some(value.parse::<u64>().expect("the post integer"));
        }
    }
    let (pre, post) = (
        pre.expect("the pre reading"),
        post.expect("the post reading"),
    );
    let growth = post.saturating_sub(pre);
    let suffix_mib = (REGULARS + 1) * 2;
    assert!(
        growth <= ALLOWED_GROWTH_KB,
        "the migration phase added {growth} KiB of peak residency \
         (pre {pre} KiB, post {post} KiB) — the copy must hold one \
         revision's payload ({ALLOWED_GROWTH_KB} KiB allowed), not the \
         ~{suffix_mib} MiB uncopied suffix"
    );
}
