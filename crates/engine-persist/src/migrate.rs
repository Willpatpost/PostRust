//! §6.1's operator-controlled offline migration (PP-B1): converting
//! a legacy [`LocalFileMedium`] campaign store into a SQLite campaign
//! database — copy, verify, seal, activate, archive — with the
//! mandatory directory-layout safety check before anything is
//! touched and the fail-closed rules the ratified design binds:
//!
//! * **Offline, operator-controlled, never automatic.** The tool is
//!   invoked deliberately between sessions; nothing here runs at
//!   session startup, and the quiescence (no live session on either
//!   side) is the operator's contract.
//! * **Idempotent and restartable at every interruption point.** A
//!   re-run resumes: an interrupted copy appends only the records
//!   the target still lacks (each with its own parent as the
//!   expected parent); a post-seal interruption completes the
//!   activation and the archive; a completed migration reports
//!   itself without touching anything.
//! * **Never merges divergent histories.** A target whose head is
//!   not on the source chain is refused; a source that moved between
//!   the copy and the cutover is refused at the raw recheck.
//! * **Seal before activate — atomically (PERSIST-07).** The legacy
//!   directory receives the `MIGRATED` tombstone (new binaries refuse
//!   to open it — older binaries cannot be made to honor it, the
//!   ratified documented operational limitation) before the
//!   database's provenance row is written; the seal's bytes are
//!   written and synced to a temporary and published by an atomic
//!   no-overwrite link, so an interruption before publication leaves
//!   the source normally openable and an ordinary re-run completes —
//!   the activation happens only over a seal whose directory entry
//!   is proven flushed (an unproven flush is the typed refusal
//!   before the activation).
//! * **The archive never takes the new database or the live
//!   journal** — the mandatory layout check proves it first.
//! * **A completed migration is identified, never assumed
//!   (PERSIST-04).** The absent source's archive is a sealed
//!   DIRECTORY, and the supplied target must carry the write-once
//!   migration provenance binding that archive's sealed head — an
//!   unrelated database or plain file in the name family is
//!   refused, never reported as a completed transfer.
//!
//! The T1 journal is untouched (the ratified D-PP-2): it stays
//! beside the new database, and the standard recovery composes the
//! migrated chain with it exactly as before.

use std::fs::{self, OpenOptions};
// `File`'s only use (the read-only directory fsync arm of
// `sync_directory_entry` below) is `#[cfg(unix)]`, so the import is
// Windows-dead under `-D warnings` (the CA-20 arm split) — gate it.
#[cfg(unix)]
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use engine_core::{Decoder, Encoder};

use crate::hash::Hash;
use crate::local::{HEAD_LOCK, LocalFileMedium, MIGRATED_MARKER, read_head_at};
use crate::medium::{AppendOutcome, CanonicalMedium, ChainSummary, MediumError, StoredObject};
use crate::record::RevisionRecord;
use crate::sqlite::SqliteMedium;

/// The `MIGRATED` tombstone's wire domain (versioned and
/// self-describing — the `head/1` precedent).
pub const MIGRATED_DOMAIN: &str = "sektor7/engine-persist/migrated/1";
const MIGRATED_VERSION: u32 = 1;

/// The unpublished temporary seal's name (PERSIST-07): the seal's
/// bytes are written and synced HERE first, then published by an
/// atomic no-overwrite link — so an interruption before publication
/// leaves the final marker ABSENT (the store still opens normally)
/// and a re-run simply replaces the temporary. The local opener
/// refuses only the exact `MIGRATED` name, so this staging file
/// never blocks anything.
const MIGRATED_TMP_MARKER: &str = "MIGRATED.tmp";

/// The migration's typed failures — fail-closed everywhere: the
/// source is never sealed on a failure path, the target is never
/// activated, and no partial state is ever silently promoted.
#[derive(Debug)]
pub enum MigrationError {
    /// The mandatory directory-layout safety check failed: the
    /// archive could take the new database or the live journal, or
    /// the pair lives inside the legacy store directory. Nothing was
    /// touched.
    Layout { detail: String },
    /// The source and the target do not describe the same history (a
    /// foreign target chain, a parity failure, or a source that moved
    /// between the copy and the cutover). Divergent histories are
    /// never merged.
    Diverged { detail: String },
    /// A copy append's outcome was `Unknown` — the disposition is
    /// genuinely uncertain. Re-running is safe and correct: the
    /// resume logic tolerates either disposition (an installed
    /// record is skipped by the head, an uninstalled one is
    /// re-appended with the same identity).
    Uncertain { detail: String },
    /// The `MIGRATED` tombstone is present but unparseable — the
    /// seal's evidence is corrupt; nothing is guessed.
    TombstoneCorrupt { detail: String },
    /// The `MIGRATED` seal already exists where the cutover was
    /// about to publish one — a prior seal is the caller's checked
    /// precondition (the composed entry routes a sealed source to
    /// the resume path first); it is never overwritten.
    AlreadySealed { detail: String },
    /// A flush could not be proven (the temporary seal's bytes, or
    /// the directory entry the seal's publication or the archive's
    /// rename made): the operation refuses BEFORE reporting durable
    /// completion or activating the target — the `backup.rs`
    /// durability precedent (PERSIST-07). The on-disk state is
    /// complete but unproven; a re-run is the typed retry (the
    /// possible states still allow exactly one authority).
    Durability {
        op: &'static str,
        path: String,
        source: std::io::Error,
    },
    /// The source chain carries a checkpoint gap (a compacted
    /// source: a record the migration's parent-following traversal
    /// needs is absent, reclaimed under a skip table the migration
    /// does not interpret). The limitation is reported BEFORE a
    /// partially migrated target is created; reclamation-aware
    /// migration is explicitly unsupported (PERSIST-06's honest
    /// boundary).
    CompactedSource { detail: String },
    /// A medium-level failure, carried through.
    Medium(MediumError),
    /// Filesystem I/O during the migration's own file operations.
    Io {
        op: &'static str,
        path: String,
        source: std::io::Error,
    },
}

impl std::fmt::Display for MigrationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MigrationError::Layout { detail } => {
                write!(f, "the directory layout is unsafe to migrate: {detail}")
            }
            MigrationError::Diverged { detail } => {
                write!(f, "the migration would merge divergent histories: {detail}")
            }
            MigrationError::Uncertain { detail } => {
                write!(f, "an uncertain copy outcome: {detail}")
            }
            MigrationError::TombstoneCorrupt { detail } => {
                write!(f, "the MIGRATED tombstone is corrupt: {detail}")
            }
            MigrationError::AlreadySealed { detail } => {
                write!(f, "the source already carries a MIGRATED seal: {detail}")
            }
            MigrationError::Durability { op, path, source } => {
                write!(
                    f,
                    "durability could not be proven during {op} at {path}: {source}"
                )
            }
            MigrationError::CompactedSource { detail } => {
                write!(
                    f,
                    "the source chain has a compaction gap the migration cannot \
                     cross: {detail}"
                )
            }
            MigrationError::Medium(error) => write!(f, "medium failure: {error}"),
            MigrationError::Io { op, path, source } => {
                write!(f, "migration I/O failure during {op} at {path}: {source}")
            }
        }
    }
}

impl std::error::Error for MigrationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            MigrationError::Medium(error) => Some(error),
            MigrationError::Io { source, .. } => Some(source),
            MigrationError::Durability { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// What a completed (or resumed-to-completion) migration established.
#[derive(Debug, Clone)]
pub struct MigrationReport {
    /// The legacy chain's summary as validated this run (`None` when
    /// resuming a sealed or already-archived source — the seal froze
    /// it before this run began; the target's own validation is the
    /// evidence).
    pub source_summary: Option<ChainSummary>,
    /// The target database's post-migration validated summary.
    pub target_summary: ChainSummary,
    /// Records this run appended (0 for an idempotent resume).
    pub copied: u64,
    /// Where the sealed legacy directory now rests (`None` when the
    /// archive already happened in a prior run).
    pub archived_to: Option<PathBuf>,
    /// True when this run resumed a previously-sealed or fully
    /// completed migration rather than performing a fresh copy.
    pub resumed: bool,
}

impl MigrationReport {
    /// §6.1's final step — the operator's verified checklist. The
    /// tool proves the chain parity and the seal; the gameplay
    /// eligibility is the operator's own verification, never the
    /// tool's claim.
    pub fn operator_checklist(&self) -> Vec<String> {
        vec![
            "The tool proved the database chain identical to the sealed source (the ChainSummary parity); re-run any read-only audit yourself for independent evidence.".to_owned(),
            "Open the campaign through the SQLite provider and confirm the recovered session: the expected region levels, the milestone and credit totals, the journaled boundaries replaying.".to_owned(),
            "Only after that verification is the migrated campaign gameplay-eligible (the ratified D-PP-6 rule).".to_owned(),
            "The archived directory is evidence: never deleted, never re-opened as a source by new binaries. Pre-tombstone binaries can still open it — the documented limitation; keep them away from the archive, or rely on its non-standard path.".to_owned(),
        ]
    }
}

/// What the copy phase established.
pub struct CopiedChain {
    /// The source's validated summary (the parity's left side).
    pub source_summary: ChainSummary,
    /// The target's post-copy validated summary (the parity's right
    /// side — equal, or the copy failed closed).
    pub target_summary: ChainSummary,
    /// Records this call appended.
    pub appended: u64,
}

/// The lexically absolute form (no filesystem access — the target and
/// journal may not exist yet); consistent for comparison.
fn absolute_path(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The mandatory directory-layout safety check: before anything is
/// touched, prove the archive cannot take the new database or the
/// live journal — neither may live inside the legacy store directory
/// (which the archive renames away) nor inside the archive's future
/// name family, and the two must be distinct paths.
fn check_layout(
    legacy_root: &Path,
    target_db: &Path,
    journal_path: &Path,
) -> Result<(), MigrationError> {
    let legacy = absolute_path(legacy_root);
    let target = absolute_path(target_db);
    let journal = absolute_path(journal_path);
    if target == journal {
        return Err(MigrationError::Layout {
            detail: "the target database and the journal are the same path".to_owned(),
        });
    }
    for (path, what) in [
        (&target, "the target database"),
        (&journal, "the live journal"),
    ] {
        if path.starts_with(&legacy) {
            return Err(MigrationError::Layout {
                detail: format!(
                    "{what} lives inside the legacy store directory {}",
                    legacy.display()
                ),
            });
        }
        let archive_prefix = format!("{}.migrated-", legacy.to_string_lossy());
        if path.to_string_lossy().starts_with(&archive_prefix) {
            return Err(MigrationError::Layout {
                detail: format!(
                    "{what} lives inside the archive's name family ({archive_prefix}*)"
                ),
            });
        }
        // The symlink/alias case: re-check through canonicalization
        // when both paths exist.
        if let (Ok(l), Ok(p)) = (legacy_root.canonicalize(), path.canonicalize())
            && (p == l || p.starts_with(&l))
        {
            return Err(MigrationError::Layout {
                detail: format!("{what} resolves inside the legacy store directory (a symlink)"),
            });
        }
    }
    Ok(())
}

/// The `MIGRATED` tombstone's canonical bytes: the migrated domain,
/// its version, and the sealed chain's head.
fn tombstone_bytes(head: &Hash) -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.write_str(MIGRATED_DOMAIN);
    enc.write_u32(MIGRATED_VERSION);
    enc.write_bytes(head.as_bytes());
    enc.into_bytes()
}

/// Decodes the tombstone's bound head (domain and version verified;
/// trailing bytes fail closed).
fn decode_tombstone(bytes: &[u8]) -> Result<Hash, MigrationError> {
    let corrupt = |detail: String| MigrationError::TombstoneCorrupt { detail };
    let mut dec = Decoder::new(bytes);
    dec.read_domain(MIGRATED_DOMAIN)
        .map_err(|e| corrupt(e.to_string()))?;
    let version = dec.read_u32().map_err(|e| corrupt(e.to_string()))?;
    if version != MIGRATED_VERSION {
        return Err(corrupt(format!("unsupported tombstone version {version}")));
    }
    let head_bytes = dec
        .read_bytes(Hash::WIDTH, "migrated-head")
        .map_err(|e| corrupt(e.to_string()))?;
    let head = Hash::from_bytes(head_bytes).ok_or_else(|| corrupt("hash width".to_owned()))?;
    dec.finish().map_err(|e| corrupt(e.to_string()))?;
    Ok(head)
}

/// The platform's real directory-sync arm — the backup.rs:287-306
/// precedent (CA-20), which this seal protocol follows: Unix opens
/// the directory read-only and `fsync`s it; Windows opens it with
/// write access AND `FILE_FLAG_BACKUP_SEMANTICS` and flushes that
/// handle (std's `OpenOptions::custom_flags` — the read-only idiom
/// opens but then FAILS the flush with access-denied there, so it
/// never synced anything, silently). Failures PROPAGATE: a directory
/// entry that cannot be proven flushed is never reported as durable
/// completion (the caller classifies before activating).
fn sync_directory_entry(dir: &Path) -> Result<(), std::io::Error> {
    #[cfg(unix)]
    {
        let handle = File::open(dir)?;
        handle.sync_all()?;
        Ok(())
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        let handle = OpenOptions::new()
            .write(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(dir)?;
        handle.sync_all()?;
        Ok(())
    }
}

/// The classified durability refusal (PERSIST-07, the
/// `classify_durability_failure` precedent): a flush failure becomes
/// the typed [`MigrationError::Durability`] the caller sees BEFORE
/// the activation — never a swallowed `let _`, never a success on an
/// unproven flush. The path is folded into the carried I/O error's
/// message (the OS error alone names no file).
fn durability_err(op: &'static str, path: &Path, source: std::io::Error) -> MigrationError {
    let detailed = std::io::Error::new(source.kind(), format!("{}: {source}", path.display()));
    MigrationError::Durability {
        op,
        path: path.display().to_string(),
        source: detailed,
    }
}

// (nov29audit PERSIST-11, test-build-only) The racing-seal injection
// seam: armed, it publishes the final `MIGRATED` marker immediately
// before the no-overwrite hard link — simulating a concurrent
// sealing binary that does NOT honor the source's `HEAD.lock` (every
// honoring binary serializes behind the cutover's held lock; the
// race the audit names is exactly the lock-ignoring shape). The
// seal's refusal in that window must be the typed
// [`MigrationError::AlreadySealed`], never a generic Io error
// masquerading as a medium failure.
// (the #119 CI incident, 2026-11-30, run 46524009949) The seam is
// THREAD-LOCAL: it fires only on the arming thread's own cutover
// call. The original process-global form sabotaged ANY
// concurrently-running cutover test while a witness held the seam
// armed (libtest's parallel threads;
// `contradictory_archive_provenance_is_refused` read its own early
// publication as `AlreadySealed`); every witness arms and cuts over
// same-thread by construction, so the thread-local IS the isolation.
#[cfg(test)]
thread_local! {
    pub(crate) static RACING_SEAL_ARMED: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
}

/// Writes the seal (PERSIST-07's atomic publication): the
/// `MIGRATED` tombstone's bytes are written and SYNCED to a
/// temporary first, then published by a no-overwrite hard link
/// (atomic — the final marker name never exists with partial bytes),
/// the spent temporary removed, and the store root's directory entry
/// flushed through the platform's real directory-sync arm. The
/// caller holds the source's `HEAD.lock` across the whole sequence
/// (the no-overwrite check is race-free against every binary that
/// honors the lock). (nov29audit PERSIST-11) The no-overwrite hard
/// link IS the seal check: a destination that already exists — a
/// prior seal, or a racing sealing binary that does NOT honor the
/// lock publishing inside the window — refuses with the typed
/// [`MigrationError::AlreadySealed`] (the link's `AlreadyExists`,
/// mapped); there is no separate pre-publication `exists` probe (the
/// probe was the TOCTOU window the audit found). A flush failure is
/// the typed [`MigrationError::Durability`] refusal — the caller
/// classifies it BEFORE activating the database, leaving the state
/// recoverable by an ordinary re-run.
fn write_tombstone(root: &Path, head: &Hash) -> Result<(), MigrationError> {
    let final_path = root.join(MIGRATED_MARKER);
    let tmp_path = root.join(MIGRATED_TMP_MARKER);
    // The unpublished temporary: REPLACED, never appended — a
    // leftover from an interrupted seal is garbage by definition
    // (the final marker was never published, so the source was never
    // sealed).
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&tmp_path)
        .map_err(|e| io_err("create MIGRATED.tmp", &tmp_path, e))?;
    file.write_all(&tombstone_bytes(head))
        .map_err(|e| io_err("write MIGRATED.tmp", &tmp_path, e))?;
    // The seal's BYTES are durable before the publication — the
    // crash window between creation and content no longer exists.
    file.sync_all()
        .map_err(|e| durability_err("sync MIGRATED.tmp", &tmp_path, e))?;
    drop(file);
    // The publication: atomic and no-overwrite (a hard link fails if
    // the destination exists) — the marker appears fully written or
    // not at all, and a prior seal is never clobbered.
    // The publication: atomic and no-overwrite (a hard link fails if
    // the destination exists) — the marker appears fully written or
    // not at all, and a prior seal is never clobbered.
    // (nov29audit PERSIST-11) THE TOCTOU FIX: the no-overwrite link
    // IS the seal check — a destination that already exists (a
    // prior seal, or a racing sealing binary publishing inside this
    // window) refuses with `AlreadyExists`, mapped to the typed
    // [`MigrationError::AlreadySealed`]; the pre-publication
    // `exists` probe is GONE (it was the race's window: a marker
    // appearing between the probe and the link masqueraded as a
    // generic Io failure — exactly the shape the racing-seal witness
    // pins). Every other link failure stays the typed Io refusal it
    // always was.
    // (nov29audit PERSIST-11) The racing-seal seam: the marker
    // published inside the pre-check's window, exactly as a
    // lock-ignoring concurrent sealer would (whole tombstone bytes —
    // a real seal, never a partial write).
    #[cfg(test)]
    if RACING_SEAL_ARMED.with(|armed| armed.get()) {
        let _ = fs::write(&final_path, tombstone_bytes(head));
    }
    fs::hard_link(&tmp_path, &final_path).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => MigrationError::AlreadySealed {
            detail: format!(
                "{} already seals this source — a prior seal is the resume \
                 path's evidence, never overwritten",
                final_path.display()
            ),
        },
        _ => io_err("publish MIGRATED", &final_path, e),
    })?;
    // The spent temporary: best-effort removal (the seal is already
    // published; a surviving temporary is replaced by the next run
    // and cleaned by the resume).
    let _ = fs::remove_file(&tmp_path);
    // The publication's directory entry, flushed through the
    // platform's real arm and CLASSIFIED: a failure refuses before
    // the activation (the caller's gate), leaving a published,
    // content-durable seal that an ordinary re-run resumes.
    sync_directory_entry(root)
        .map_err(|e| durability_err("sync the seal's directory entry", root, e))
}

/// Reads a chain record for the migration's parent-following
/// traversal, classifying the compaction gap (PERSIST-06): a record
/// absent from a store whose validation walk succeeded was reclaimed
/// under a checkpoint's skip table — the migration does not
/// interpret skip tables, so the limitation is reported typed
/// instead of surfacing as a bare missing-object medium error.
fn read_chain_record(
    legacy: &mut LocalFileMedium,
    id: &Hash,
) -> Result<RevisionRecord, MigrationError> {
    legacy.read_record(id).map_err(|error| match error {
        MediumError::MissingObject { hash } => MigrationError::CompactedSource {
            detail: format!(
                "the revision {hash} is absent although the source validated — a \
                 compacted source's checkpoint gaps are outside the migration's \
                 support; the copy refused"
            ),
        },
        other => MigrationError::Medium(other),
    })
}

/// §6.1's copy: validates the legacy source cold (every record, every
/// referenced object), appends only the records the target still
/// lacks — oldest first, each with its own parent as the expected
/// parent (the resume rule: an interrupted copy is detected by the
/// target's current head and continued from there, never restarted,
/// never merged with a foreign chain) — then proves the parity (the
/// complete `ChainSummary` equality). Idempotent: a complete target
/// appends nothing and just re-proves the parity. **The target must
/// be a migration-mode instance** (`SqliteMedium::open_migration_target`):
/// the pending-target lifecycle is enforced at the open gates and
/// the activation, never inside the copy itself.
///
/// **Bounded object residency (PERSIST-06):** the backward traversal
/// collects ONLY the fixed-width revision identities (32 bytes per
/// uncopied record); the objects are loaded in the forward loop one
/// revision at a time and dropped before the next — peak residency
/// is one revision's payload plus the identity list, not the full
/// uncopied suffix. Each record is read twice (traversal, then copy)
/// — records are small wire-bounded objects, and the offline tool
/// trades the second read for the bounded memory. The expected-
/// parent discipline and the final parity check are unchanged.
pub fn copy_legacy_chain(
    legacy: &mut LocalFileMedium,
    target: &mut SqliteMedium,
) -> Result<CopiedChain, MigrationError> {
    let source_summary = legacy.validate().map_err(MigrationError::Medium)?;
    let db_head = target.head().map_err(MigrationError::Medium)?;
    // The uncopied suffix's IDENTITIES, collected newest-first on
    // the backward parent traversal — no objects are held here.
    let mut suffix: Vec<Hash> = Vec::new();
    let mut cursor = Some(source_summary.head);
    while cursor != db_head {
        let id = match cursor {
            Some(id) => id,
            // Walked past the founding without finding the target's
            // head: the target holds a chain this source does not —
            // divergent histories are never merged.
            None => {
                return Err(MigrationError::Diverged {
                    detail: format!(
                        "the target database's head is not on the source chain \
                         (the source holds {} records)",
                        source_summary.records
                    ),
                });
            }
        };
        let record = read_chain_record(legacy, &id)?;
        cursor = record.parent;
        suffix.push(id);
    }
    // The forward application, oldest-first, holding ONE revision's
    // record and objects at a time.
    let mut appended = 0u64;
    for id in suffix.iter().rev() {
        let record = read_chain_record(legacy, id)?;
        let objects = record
            .content_refs
            .iter()
            .map(|hash| {
                // (nov29audit PERSIST-17) The walk-core lock-free
                // read: the chain's published content objects (the
                // migration's traversal is chain-rooted from the
                // validated source head).
                let bytes = legacy
                    .read_object_unlocked(hash)
                    .map_err(MigrationError::Medium)?;
                StoredObject::new(bytes).map_err(MigrationError::Medium)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let outcome = target
            .append(&record, &objects, record.parent)
            .map_err(MigrationError::Medium)?;
        match outcome {
            AppendOutcome::Accepted { .. } => appended += 1,
            // The expected parent is the record's own parent — the
            // current head by construction; a rejection means
            // something else moved the target: fail closed.
            AppendOutcome::RejectedStaleParent { observed } => {
                let expected = record
                    .parent
                    .map(|hash| hash.to_string())
                    .unwrap_or_else(|| "unfounded".to_owned());
                let observed = observed
                    .map(|hash| hash.to_string())
                    .unwrap_or_else(|| "unfounded".to_owned());
                return Err(MigrationError::Diverged {
                    detail: format!(
                        "the target moved mid-copy (expected parent {expected}, \
                         observed head {observed})"
                    ),
                });
            }
            AppendOutcome::Unknown { reason } => {
                return Err(MigrationError::Uncertain {
                    detail: format!(
                        "a copy append returned Unknown ({reason:?}); re-run the \
                         migration — the resume tolerates either disposition"
                    ),
                });
            }
        }
        // `record` and `objects` drop here: the next revision's
        // payload replaces this one's residency.
    }
    let target_summary = target.validate().map_err(MigrationError::Medium)?;
    if target_summary != source_summary {
        return Err(MigrationError::Diverged {
            detail: format!(
                "the parity failed: the source summary {source_summary:?} does not \
                 equal the target summary {target_summary:?}"
            ),
        });
    }
    Ok(CopiedChain {
        source_summary,
        target_summary,
        appended,
    })
}

/// §6.1's cutover: acquire the source's `HEAD.lock` and hold it
/// across the recheck–seal–activate sequence — the raw, cursor-free
/// HEAD recheck (a source that moved between the copy and the
/// cutover fails closed, never merged), then the seal (the
/// `MIGRATED` tombstone, create-new), then the activation (the
/// provenance row, only over the just-verified seal). The lock is
/// released before this returns; the caller archives afterwards (the
/// rename must not race an open Windows handle).
pub fn cutover_seal_activate(
    legacy_root: &Path,
    expected_head: &Hash,
    target: &mut SqliteMedium,
) -> Result<(), MigrationError> {
    let lock_path = legacy_root.join(HEAD_LOCK);
    let lock_file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|e| io_err("open HEAD.lock", &lock_path, e))?;
    lock_file
        .lock()
        .map_err(|e| io_err("lock HEAD.lock", &lock_path, e))?;
    let outcome = (|| {
        let observed = read_head_at(legacy_root).map_err(MigrationError::Medium)?;
        if observed != Some(*expected_head) {
            let observed = observed
                .map(|hash| hash.to_string())
                .unwrap_or_else(|| "unfounded".to_owned());
            return Err(MigrationError::Diverged {
                detail: format!(
                    "the source moved between the copy and the cutover \
                     (expected {expected_head}, observed {observed})"
                ),
            });
        }
        write_tombstone(legacy_root, expected_head)?;
        target
            .mark_migrated_from(expected_head)
            .map_err(MigrationError::Medium)?;
        Ok(())
    })();
    let _ = lock_file.unlock();
    outcome
}

/// §6.1's archive: the sealed legacy directory moves out of its
/// standard discoverable path — `<name>.migrated-<nanos>/` beside it
/// (a fresh unique name per call; the directory is renamed whole,
/// tombstone and all). The layout check (performed at the entry) is
/// what makes this safe for the database and journal that stay
/// behind. The rename's directory entry is flushed through the
/// platform's real directory-sync arm and CLASSIFIED (PERSIST-07,
/// the backup.rs precedent): a flush failure is the typed
/// [`MigrationError::Durability`] refusal — the rename happened but
/// is unproven, and the ordinary re-run reports the completed
/// migration through the archive it finds.
pub fn archive_legacy(legacy_root: &Path) -> Result<PathBuf, MigrationError> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| io_err("clock", legacy_root, std::io::Error::other(e)))?
        .as_nanos();
    let mut candidate = archive_path(legacy_root, stamp, 0);
    let mut n = 0u32;
    while candidate.exists() {
        n += 1;
        candidate = archive_path(legacy_root, stamp, n);
    }
    let parent = legacy_root
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    fs::rename(legacy_root, &candidate)
        .map_err(|e| io_err("archive the legacy store", legacy_root, e))?;
    sync_directory_entry(&parent)
        .map_err(|e| durability_err("sync the archive rename's directory entry", &parent, e))?;
    Ok(candidate)
}

fn archive_path(root: &Path, stamp: u128, disambiguator: u32) -> PathBuf {
    let mut name = match root.file_name() {
        Some(name) => name.to_os_string(),
        None => return root.with_file_name(format!("migrated-{stamp}")),
    };
    name.push(format!(".migrated-{stamp}"));
    if disambiguator > 0 {
        name.push(format!("-{disambiguator}"));
    }
    root.with_file_name(name)
}

/// One archived sibling of the absent source, decoded to its sealed
/// head — the completed-migration evidence (PERSIST-04: an archive is
/// a DIRECTORY carrying a valid bounded `MIGRATED` seal, never a
/// name-family string match on an arbitrary directory entry).
struct ArchiveSeal {
    #[allow(dead_code)] // retained for diagnostics; the head is the evidence
    path: PathBuf,
    head: Hash,
}

/// The completed-migration detection (PERSIST-04's correction): the
/// archive siblings of the absent source, each decoded through the
/// same bounded tombstone decoder the resume uses. The name family
/// (`<name>.migrated-*`) is this tool's own, so the classification is
/// strict and fail-closed:
///
/// * a plain FILE in the family is not an archive — ignored (the
///   operator's unrelated file is never interpreted, never touched);
/// * a family directory WITHOUT the `MIGRATED` seal is not this
///   tool's archive — ignored;
/// * a family directory whose `MIGRATED` is present but undecodable
///   fails closed (`TombstoneCorrupt` — the claimed seal's evidence
///   is corrupt, nothing is guessed).
fn find_archives(legacy_root: &Path) -> Result<Vec<ArchiveSeal>, MigrationError> {
    let prefix = match legacy_root.file_name() {
        Some(name) => format!("{}.migrated-", name.to_string_lossy()),
        None => return Ok(Vec::new()),
    };
    let parent = legacy_root.parent().unwrap_or_else(|| Path::new("."));
    let entries =
        fs::read_dir(parent).map_err(|e| io_err("read the campaign directory", parent, e))?;
    let mut archives = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| io_err("read the campaign directory", parent, e))?;
        if !entry.file_name().to_string_lossy().starts_with(&prefix) {
            continue;
        }
        if !entry
            .file_type()
            .map_err(|e| io_err("read the campaign directory", parent, e))?
            .is_dir()
        {
            continue;
        }
        let path = entry.path();
        let seal = path.join(MIGRATED_MARKER);
        if !seal.exists() {
            continue;
        }
        let bytes = fs::read(&seal).map_err(|e| io_err("read MIGRATED", &seal, e))?;
        let head = decode_tombstone(&bytes)?;
        archives.push(ArchiveSeal { path, head });
    }
    Ok(archives)
}

/// §6.1's completed-migration resume, with PERSIST-04's identity
/// check: the absent source's archived sibling is the evidence, and
/// the supplied target must PROVE itself that migration's
/// continuation through its write-once provenance row — the sealed
/// head the activation bound. An unrelated database (a typo'd path,
/// a foreign campaign founded at the supplied path) is refused,
/// never reported as a completed transfer; an absent target is
/// refused without creating one. Read-only throughout: this path
/// changes nothing on the filesystem, in refusal or in success.
fn completed_migration_report(
    legacy_root: &Path,
    target_db: &Path,
) -> Result<MigrationReport, MigrationError> {
    let archives = find_archives(legacy_root)?;
    if archives.is_empty() {
        return Err(MigrationError::Layout {
            detail: format!(
                "the legacy source {} is absent and no archive sibling exists \
                 (a sealed {}.migrated-* directory); entries in the name family \
                 that are not sealed directories are not migration archives",
                legacy_root.display(),
                legacy_root
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default()
            ),
        });
    }
    // The absent-target case: this path never creates a database —
    // the filesystem is left exactly as it was (PERSIST-04).
    if !target_db.is_file() {
        return Err(MigrationError::Layout {
            detail: format!(
                "the legacy source {} is archived but the target database {} \
                 is absent — nothing was created or changed",
                legacy_root.display(),
                target_db.display()
            ),
        });
    }
    // The read-only target open (PERSIST-04): no creation, no schema
    // writes, no lifecycle transition — the provenance read is the
    // identity check, and a pending (unactivated) target refuses the
    // audit open with its typed lifecycle error.
    let mut target = SqliteMedium::open_read_only(target_db).map_err(MigrationError::Medium)?;
    let sealed_head = target
        .migration_provenance()
        .map_err(MigrationError::Medium)?
        .ok_or_else(|| MigrationError::Diverged {
            detail: format!(
                "the target {} carries no migration provenance — it is not the \
                 migrated continuation of the archived source {}",
                target_db.display(),
                legacy_root.display()
            ),
        })?;
    // The sealed identity: the write-once provenance row binds the
    // head the source was sealed at, and it survives any legitimate
    // post-migration commits on the target (the target may be newer
    // than the seal; the ROW is the binding). A target whose row
    // matches no archived seal is a contradiction — an archive of a
    // DIFFERENT source's migration — refused, never reconciled. When
    // several archives share the family (a restored source migrated
    // again under the same name), the provenance pins exactly which
    // one this target continues; that match is unambiguous because
    // two campaigns can never share a sealed head.
    if !archives.iter().any(|archive| archive.head == sealed_head) {
        let seals = archives
            .iter()
            .map(|archive| archive.head.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        return Err(MigrationError::Diverged {
            detail: format!(
                "the target's migration provenance binds the sealed head \
                 {sealed_head}, which no archive sibling of {} seals \
                 (the archived seals: {seals})",
                legacy_root.display()
            ),
        });
    }
    let target_summary = target.validate().map_err(MigrationError::Medium)?;
    Ok(MigrationReport {
        source_summary: None,
        target_summary,
        copied: 0,
        archived_to: None,
        resumed: true,
    })
}

/// §6.1's operator-controlled offline migration — the composed entry.
/// The mandatory layout check runs first (nothing is touched before
/// it passes); an interrupted migration resumes at whichever step it
/// reached; a completed one reports itself. The caller's contract:
/// offline (no live session on either side — no open crossing, no
/// other process holding either store).
pub fn migrate_local_to_sqlite(
    legacy_root: &Path,
    target_db: &Path,
    journal_path: &Path,
) -> Result<MigrationReport, MigrationError> {
    check_layout(legacy_root, target_db, journal_path)?;

    // The completed-migration detection (PERSIST-04): the source
    // absent with a SEALED archive sibling present — the target must
    // prove the identity through its write-once provenance; touch
    // nothing.
    if !legacy_root.exists() {
        return completed_migration_report(legacy_root, target_db);
    }

    // The post-seal resume: the tombstone present (the cutover was
    // interrupted after the seal) — the source is frozen; finish the
    // activation over the verified seal and the archive.
    let tombstone_path = legacy_root.join(MIGRATED_MARKER);
    if tombstone_path.is_file() {
        let bytes =
            fs::read(&tombstone_path).map_err(|e| io_err("read MIGRATED", &tombstone_path, e))?;
        let sealed_head = decode_tombstone(&bytes)?;
        // The stale unpublished temporary (PERSIST-07): the seal is
        // published, so a surviving `MIGRATED.tmp` is the spent
        // staging file from the publication — removed best-effort so
        // it never travels into the archive (the seal itself is
        // never touched).
        let _ = fs::remove_file(legacy_root.join(MIGRATED_TMP_MARKER));
        // The target's lifecycle state decides the opener (the
        // review corrective): a PENDING target (the interruption
        // between the seal and the activation) opens in migration
        // mode; an ACTIVATED one (the interruption between the
        // activation and the archive) opens normally — and the
        // idempotent activation accepts the completed binding.
        let mut target = match SqliteMedium::open(target_db) {
            Ok(target) => target,
            Err(MediumError::MigrationPending { .. }) => {
                SqliteMedium::open_migration_target(target_db).map_err(MigrationError::Medium)?
            }
            Err(other) => return Err(MigrationError::Medium(other)),
        };
        let target_summary = target.validate().map_err(MigrationError::Medium)?;
        if target_summary.head != sealed_head {
            return Err(MigrationError::Diverged {
                detail: format!(
                    "the target head {} does not match the sealed source head {sealed_head}",
                    target_summary.head
                ),
            });
        }
        // THE LEGACY RECHECK (the review corrective — Finding 2): the
        // tombstone binds the sealed head, but a pre-tombstone binary
        // may have ignored it and advanced the source after the seal.
        // Before the resume archives the source as a completed
        // migration, recheck the ACTUAL legacy HEAD under the same
        // held-lock coordination as the cutover — a changed source
        // fails closed (never auto-merged, never archived as a
        // success; the divergence is the operator's decision). The
        // lock is released before the archive rename (Windows cannot
        // rename a directory containing a locked file) — the residual
        // unlock-to-rename window is the documented older-binary
        // limitation: new binaries refuse the tombstone, and the
        // ratified caveat (no mechanically guaranteed cross-medium
        // transfer under every adversarial timing) stands.
        let lock_path = legacy_root.join(HEAD_LOCK);
        let lock_file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(|e| io_err("open HEAD.lock", &lock_path, e))?;
        lock_file
            .lock()
            .map_err(|e| io_err("lock HEAD.lock", &lock_path, e))?;
        let rechecked = read_head_at(legacy_root).map_err(MigrationError::Medium)?;
        let activation = (|| {
            if rechecked != Some(sealed_head) {
                let observed = rechecked
                    .map(|hash| hash.to_string())
                    .unwrap_or_else(|| "unfounded".to_owned());
                return Err(MigrationError::Diverged {
                    detail: format!(
                        "the sealed source moved after the seal (expected \
                         {sealed_head}, observed {observed}) — an older binary may \
                         have ignored the tombstone; the divergence requires the \
                         operator's decision and the source is NOT archived"
                    ),
                });
            }
            target
                .mark_migrated_from(&sealed_head)
                .map_err(MigrationError::Medium)?;
            Ok(())
        })();
        let _ = lock_file.unlock();
        drop(lock_file);
        activation?;
        drop(target);
        let archived_to = archive_legacy(legacy_root)?;
        return Ok(MigrationReport {
            source_summary: None,
            target_summary,
            copied: 0,
            archived_to: Some(archived_to),
            resumed: true,
        });
    }

    // The fresh migration: validate and copy (idempotent), then the
    // cutover, then the archive. The target opens in MIGRATION MODE
    // (the review corrective's lifecycle): a fresh database receives
    // the persistent migration-pending marker, so an interrupted
    // migration can never be mistaken for a standalone campaign —
    // the normal opens refuse a pending target until the activation.
    let mut legacy = LocalFileMedium::open(legacy_root).map_err(MigrationError::Medium)?;
    // The compaction-gap limitation reported BEFORE a partially
    // migrated target exists (PERSIST-06): for a fresh target (no
    // database file yet) the parent-following identity walk runs to
    // the founding here — a compacted source's checkpoint gap
    // refuses typed before `open_migration_target` creates anything.
    // A resuming run (the database already pending) reuses the same
    // classification inside the copy, after the target's own head.
    if !target_db.exists() {
        let summary = legacy.validate().map_err(MigrationError::Medium)?;
        let mut cursor = Some(summary.head);
        while let Some(id) = cursor {
            let record = read_chain_record(&mut legacy, &id)?;
            cursor = record.parent;
        }
    }
    let mut target =
        SqliteMedium::open_migration_target(target_db).map_err(MigrationError::Medium)?;
    let copied = copy_legacy_chain(&mut legacy, &mut target)?;
    cutover_seal_activate(legacy_root, &copied.target_summary.head, &mut target)?;
    // The handles must close before the archive rename: Windows
    // cannot rename a directory containing an open file (the legacy
    // medium holds `HEAD.lock`; the database connection is released
    // too, though it lives outside the archive).
    drop(legacy);
    drop(target);
    let archived_to = archive_legacy(legacy_root)?;
    Ok(MigrationReport {
        source_summary: Some(copied.source_summary),
        target_summary: copied.target_summary,
        copied: copied.appended,
        archived_to: Some(archived_to),
        resumed: false,
    })
}

fn io_err(op: &'static str, path: &Path, source: std::io::Error) -> MigrationError {
    MigrationError::Io {
        op,
        path: path.display().to_string(),
        source,
    }
}
