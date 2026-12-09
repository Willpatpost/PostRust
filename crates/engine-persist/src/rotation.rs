//! The durable T1 journal rotation (PP-B3, D-PP-4's conservative
//! journal rotation under the §4.4 survival rules): the surviving
//! transactions and cancellation records are written to a FRESH
//! journal file, RE-ANCHORED under the new file's own hash chain
//! (the documented choice — verbatim frames would break the record
//! chain over the dropped span, while the transaction identities are
//! content-derived, so duplicate recognition, cancellation
//! suppression, and recovery replay all survive the re-encoding);
//! the new file is fully scan-verified BEFORE the flip; and the
//! active-path flip is the atomic tmp+fsync+rename of a POINTER file
//! beside the legacy journal. The legacy journal is retained
//! untouched until the reclamation boundary decides its removal —
//! never deleted here.
//!
//! **The crash windows:** a death before the flip leaves the pointer
//! naming the old journal (or absent — the pre-rotation state): the
//! old journal is a superset of the survival set, nothing is lost,
//! and the orphaned new file is inert evidence. The flip itself is
//! atomic. A death after the flip leaves the verified survival set
//! active. The rotation is an explicit operator action under the
//! single-writer discipline — never automatic, never on a silent
//! threshold.
//!
//! **The pointer:** `<legacy-journal>.active` — a small file naming
//! the active journal's FILE NAME (relative to the legacy journal's
//! directory; bounded, UTF-8, no separators — fail closed on
//! anything else, never guessed). A missing pointer resolves the
//! legacy journal itself (the pre-rotation compatibility: every
//! existing campaign and backup behaves identically).

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Read as _;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use engine_core::{Decoder, Encoder, REGION_COUNT, SaveError};

use crate::journal::{
    CommittedTransaction, JournalError, RecordedCancellation, T1Journal, TailState, TransactionId,
    TransactionInput, io_err, sync_parent_dir,
};

/// The active-path pointer's suffix (beside the legacy journal).
pub const JOURNAL_ACTIVE_SUFFIX: &str = ".active";

/// The pointer's bounded content (a file name).
const MAX_ACTIVE_NAME_BYTES: u64 = 255;

/// The pointer flip's durability state (the review corrective R5):
/// the rename is atomic and the LIVE authority is the new journal,
/// but the flip is POWER-LOSS-DURABLE only once the pointer
/// directory sync completes. An unresolved state is NEVER a durably
/// completed transition: the caller fails closed (no further
/// authoritative T1 writes — the pre-rotation journal is a superset
/// only of the evidence existing at rotation time, never of future
/// writes to the new journal) until the durability is re-established
/// ([`reestablish_pointer_durability`]) or a verified recovery
/// repairs it. On platforms where std exposes no directory flush
/// (Windows) the sync is the ratified no-op and this state is
/// unreachable through natural failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PointerDurability {
    /// The pointer flip is durably established (the directory sync
    /// completed).
    Established,
    /// The rename succeeded (the live authority IS the new journal)
    /// but the directory sync failed: the flip may revert under
    /// power loss. Carries the failure detail; never a durably
    /// completed transition.
    Unresolved { detail: String },
}

/// The rotation's report — the exact accounting of what moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalRotation {
    /// The new active journal (the pointer now names it).
    pub new_path: PathBuf,
    /// The journal this rotation read — retained on disk, untouched;
    /// the reclamation boundary decides its eventual removal.
    pub legacy_path: PathBuf,
    /// The surviving transaction identities, re-anchored in order.
    pub retained: Vec<TransactionId>,
    /// The retired transaction identities (subsumed or canceled —
    /// dropped from the active set; their frames remain in the
    /// retained legacy file as evidence).
    pub retired: Vec<TransactionId>,
    /// The retired-by-CANCELLATION identities (PP-B4 checkpoint 4):
    /// the durably canceled transactions — inert by construction,
    /// their cancellation frames the surviving evidence. Populated
    /// by the DRIVER's classifier (the mechanism itself cannot
    /// classify); the flat `retired` set is this list unioned with
    /// [`Self::retired_subsumed`].
    pub retired_canceled: Vec<TransactionId>,
    /// The retired-by-CONFIRMED-AND-SUBSUMED identities: every
    /// consequential identity canonically confirmed AND materialized
    /// below the verified anchor's lane boundary. Populated by the
    /// DRIVER's classifier; the two retirement classes stay DISTINCT
    /// evidence (a canceled retirement needs no anchor; a subsumed
    /// retirement is anchor-verified).
    pub retired_subsumed: Vec<TransactionId>,
    /// The cancellation records carried over (each surviving only
    /// while its target survives).
    pub retained_cancellations: u64,
    /// THE POINTER FLIP'S DURABILITY STATE (the review correctives
    /// R4 + R5): see [`PointerDurability`]. An `Unresolved` outcome
    /// is never a durably completed transition — the driver fails
    /// closed until the durability is re-established.
    pub pointer_durability: PointerDurability,
    /// (CA-17 stage 2, D-EE-11 item 3; P5) The rotation-authored
    /// confirmed ledger this rotation published OR REUSED: the cold
    /// boundary in effect after the rotation, the directory's
    /// identity, the cumulative covered count, and the resident
    /// entries the post-flip sweep evicted (now cold-covered). The
    /// mechanism's own construction sites populate it; the report
    /// predates the field, so legacy-shaped fixtures construct
    /// `None`. **(P5) The idempotent publication:** a rotation whose
    /// delta is empty REUSES the installed boundary's publication
    /// (the interrupted-authorship retry and the
    /// no-new-confirmations later rotation — the same logical cut
    /// reuses the same published result), and a rotation with no
    /// confirmed history over an unbounded store publishes nothing
    /// (`None` — the no-ledger compatibility shape).
    pub confirmed_ledger: Option<ConfirmedLedgerPublication>,
}

/// Resolves the campaign's active journal: the pointer file beside
/// `legacy_path` names the rotated journal; a missing pointer
/// resolves the legacy path itself (the pre-rotation compatibility).
/// A present-but-corrupt pointer fails closed — an ambiguous active
/// journal is never guessed.
pub fn active_journal_path(legacy_path: &Path) -> Result<PathBuf, JournalError> {
    let pointer = pointer_path(legacy_path);
    match fs::metadata(&pointer) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(legacy_path.to_path_buf());
        }
        Err(e) => return Err(io_err("stat journal pointer", &pointer, e)),
        Ok(metadata) => {
            if !metadata.is_file() {
                return Err(JournalError::Format(SaveError::Integrity(
                    "journal-pointer/not-a-file",
                )));
            }
            if metadata.len() > MAX_ACTIVE_NAME_BYTES {
                return Err(JournalError::Format(SaveError::Limit {
                    section: "journal-pointer",
                    kind: "name-length",
                    value: metadata.len(),
                    max: MAX_ACTIVE_NAME_BYTES,
                }));
            }
        }
    }
    let bytes = fs::read(&pointer).map_err(|e| io_err("read journal pointer", &pointer, e))?;
    let name = std::str::from_utf8(&bytes)
        .map_err(|_| JournalError::Format(SaveError::Integrity("journal-pointer/utf8")))?;
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\\') {
        return Err(JournalError::Format(SaveError::Integrity(
            "journal-pointer/name",
        )));
    }
    Ok(legacy_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(name))
}

/// Re-establishes the pointer's power-loss durability (the review
/// corrective R5): the directory sync retried on demand — the
/// active-journal authority is whatever the pointer currently names
/// (correct in the live filesystem); this makes that choice durable.
/// The recovery completes this verification before any progression
/// (a fresh recovery never silently clears an unresolved
/// durability-uncertain condition merely by reading the visible
/// pointer); the durability-unresolved crossing exposes it as the
/// repair path. On platforms where std exposes no directory flush
/// (Windows) the sync is the ratified no-op.
pub fn reestablish_pointer_durability(root: &Path) -> Result<(), JournalError> {
    if POINTER_DIR_SYNC_FAULT.load(Ordering::Relaxed) {
        return Err(io_err(
            "re-sync journal dir (injected fault)",
            root,
            std::io::Error::other("injected pointer durability failure"),
        ));
    }
    let pointer = pointer_path(root);
    sync_parent_dir(&pointer).map_err(|e| io_err("re-sync journal dir", root, e))
}

/// The pointer file's path (beside the legacy journal).
fn pointer_path(legacy_path: &Path) -> PathBuf {
    let mut name = legacy_path.file_name().unwrap_or_default().to_os_string();
    name.push(JOURNAL_ACTIVE_SUFFIX);
    legacy_path.with_file_name(name)
}

/// The campaign's journal-generation ownership record's suffix
/// (beside the root — the review corrective R3).
pub const JOURNAL_GENERATIONS_SUFFIX: &str = ".generations";

/// The ownership record's versioned domain.
pub const JOURNAL_GENERATIONS_DOMAIN: &str = "engine-persist/journal-generations/1";
pub const JOURNAL_GENERATIONS_VERSION: u32 = 1;

/// Documented maxima (bounded decode).
pub const MAX_JOURNAL_GENERATIONS: u64 = 1 << 16;
pub const MAX_GENERATION_NAME_BYTES: u64 = 255;
/// The ownership record's whole-file bound (the read allocates only
/// under it).
pub const MAX_JOURNAL_GENERATIONS_FILE_BYTES: u64 = 1 << 20;

/// The ownership record's path (beside the root).
fn generations_path(legacy_path: &Path) -> PathBuf {
    let mut name = legacy_path.file_name().unwrap_or_default().to_os_string();
    name.push(JOURNAL_GENERATIONS_SUFFIX);
    legacy_path.with_file_name(name)
}

/// Test-only (the review corrective R4's deterministic fault
/// injection): when armed, the ownership record's read and write
/// return a real I/O error — the PRE-FLIP failure path (with the
/// record maintained before the pointer flip, the error returns
/// with the authority unchanged). Engine code never arms this; the
/// static is process-local.
#[doc(hidden)]
pub static GENERATIONS_IO_FAULT: AtomicBool = AtomicBool::new(false);

/// Test-only (the review corrective R4's deterministic fault
/// injection): when armed, the pointer directory sync after the
/// flip is skipped and reported as the rotation report's
/// durability warning — the POST-FLIP degraded-durability path
/// (never an error return: the live authority is already the new
/// journal). Engine code never arms this; the static is
/// process-local.
#[doc(hidden)]
pub static POINTER_DIR_SYNC_FAULT: AtomicBool = AtomicBool::new(false);

/// Test-only (nov29audit PERSIST-07 — the batched re-anchor's
/// crash-window seam, the kill/resume twin precedent): when armed
/// with a mode, the NEXT rotation's re-anchor batch dies by hard
/// process abort at that mode's boundary inside the
/// writes-to-flip window the audit's correctness argument names:
/// mode 1 between two re-appended records (a partial batch — some
/// complete re-anchored transactions, the pointer still naming the
/// legacy journal); mode 2 after the batch's single pre-flip
/// barrier, before the verification scan and the flip (a complete,
/// durable, but INERT successor); mode 3 mid-frame inside the
/// batched re-append (the legacy-arm successor is constructed with
/// the journal's own crash-window seam armed at the capture phase —
/// the truncated-tail shape the scan refuses). The arming
/// process dies at the seam, so the arm never outlives its
/// rotation; engine code never arms this; the static is
/// process-local.
#[doc(hidden)]
pub static ROTATION_REANCHOR_FAULT: AtomicU8 = AtomicU8::new(0);

/// (nov29audit PERSIST-07 crash matrix) The re-anchor successor's
/// fault-control bridge for mode 3 (test-only, read once per
/// rotation): every mode other than 3 — and the always-disarmed
/// production state — constructs the legacy-arm successor exactly
/// as production (no fault control). The bound arm's successor
/// creation has no fault-control constructor (adding one is not
/// the batched-append seam); the mid-frame window is frame-level
/// and arm-independent — the legacy arm's witness covers the window
/// class.
fn reanchor_fault_control() -> Option<crate::journal::JournalFaultControl> {
    if ROTATION_REANCHOR_FAULT.load(Ordering::SeqCst) == 3 {
        Some(crate::journal::JournalFaultControl::new().arm(
            crate::journal::JournalFaultPoint::MidCaptureWrite,
            crate::fault::FaultAction::Abort,
        ))
    } else {
        None
    }
}

/// THE CAMPAIGN'S JOURNAL-GENERATION OWNERSHIP RECORD (the review
/// corrective R3): the generation names THIS campaign's rotations
/// have created or rotated away from — the retirement authority the
/// reclamation trusts, so a shared directory's foreign
/// `journal-*.t1` files (matching the filename predicate) are never
/// deletion candidates. Maintained by the rotation (atomic
/// tmp+fsync+rename); a missing record means no generation is
/// eligible (ownership conservatively unproven — a pre-rotation
/// campaign has no stale generations; a generation unrecorded by a
/// crash between the flip and the record's write is retained, and
/// the next rotation records it as its prior active).
pub fn read_journal_generations(root: &Path) -> Result<Vec<String>, JournalError> {
    if GENERATIONS_IO_FAULT.load(Ordering::Relaxed) {
        return Err(io_err(
            "read journal generations (injected fault)",
            &generations_path(root),
            std::io::Error::other("injected ownership-record I/O failure"),
        ));
    }
    let manifest = generations_path(root);
    let stat_length = match fs::metadata(&manifest) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io_err("stat journal generations", &manifest, e)),
        Ok(metadata) => {
            if !metadata.is_file() {
                return Err(JournalError::Format(SaveError::Integrity(
                    "journal-generations/not-a-file",
                )));
            }
            if metadata.len() > MAX_JOURNAL_GENERATIONS_FILE_BYTES {
                return Err(JournalError::Format(SaveError::Limit {
                    section: "journal-generations",
                    kind: "file-length",
                    value: metadata.len(),
                    max: MAX_JOURNAL_GENERATIONS_FILE_BYTES,
                }));
            }
            metadata.len()
        }
    };
    // (NOTE 10, the review's growth-TOCTOU corrective) The read
    // itself is BOUNDED — the same discipline the HEAD and manifest
    // readers carry: the stat above refuses an over-bound file
    // before it is opened, and the opened stream is capped at the
    // bound with the one-byte growth probe, so a file that GREW
    // past its stat refuses with the stat's own typed limit rather
    // than an unbounded read of whatever the file held.
    let read = |e: std::io::Error| io_err("read journal generations", &manifest, e);
    let mut file = File::open(&manifest).map_err(read)?;
    let mut bytes = Vec::new();
    let capacity = usize::try_from(stat_length)
        .map_err(|_| read(std::io::Error::from(std::io::ErrorKind::OutOfMemory)))?;
    bytes
        .try_reserve_exact(capacity)
        .map_err(|_| read(std::io::Error::from(std::io::ErrorKind::OutOfMemory)))?;
    (&mut file)
        .take(MAX_JOURNAL_GENERATIONS_FILE_BYTES)
        .read_to_end(&mut bytes)
        .map_err(read)?;
    if bytes.len() as u64 == MAX_JOURNAL_GENERATIONS_FILE_BYTES
        && file.read(&mut [0]).map_err(read)? != 0
    {
        return Err(JournalError::Format(SaveError::Limit {
            section: "journal-generations",
            kind: "file-length",
            value: MAX_JOURNAL_GENERATIONS_FILE_BYTES + 1,
            max: MAX_JOURNAL_GENERATIONS_FILE_BYTES,
        }));
    }
    decode_generations(&bytes)
}

/// Removes the retired names from the ownership record (the
/// reclamation's journal retirement calls this after the deletions
/// — dead entries are inert either way, the record stays honest).
pub fn retire_journal_generations(root: &Path, retired: &[String]) -> Result<(), JournalError> {
    let names = read_journal_generations(root)?;
    if names.is_empty() {
        return Ok(());
    }
    let retired_set: BTreeSet<&String> = retired.iter().collect();
    let remaining: Vec<String> = names
        .into_iter()
        .filter(|name| !retired_set.contains(name))
        .collect();
    write_journal_generations(root, &remaining)
}

/// Encodes the ownership record (the versioned domain, the bounded
/// count, the plain file names).
fn encode_generations(names: &[String]) -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.write_str(JOURNAL_GENERATIONS_DOMAIN);
    enc.write_u32(JOURNAL_GENERATIONS_VERSION);
    enc.write_count(names.len());
    for name in names {
        enc.write_str(name);
    }
    enc.into_bytes()
}

/// Strict decode: the domain and version gates, the bounded count,
/// the plain-file-name rule (never empty, never a traversal or
/// separator form), the duplicate rejection, no trailing bytes.
fn decode_generations(bytes: &[u8]) -> Result<Vec<String>, JournalError> {
    const SECTION: &str = "journal-generations";
    let mut dec = Decoder::new(bytes);
    dec.read_domain(JOURNAL_GENERATIONS_DOMAIN)
        .map_err(JournalError::Format)?;
    let version = dec.read_u32().map_err(JournalError::Format)?;
    if version != JOURNAL_GENERATIONS_VERSION {
        return Err(JournalError::Format(SaveError::Version {
            observed: version,
            supported: JOURNAL_GENERATIONS_VERSION,
        }));
    }
    let count = dec
        .read_count(MAX_JOURNAL_GENERATIONS, SECTION, "count")
        .map_err(JournalError::Format)?;
    let mut names = Vec::with_capacity(count as usize);
    let mut seen = BTreeSet::new();
    for _ in 0..count {
        let name = dec
            .read_str(MAX_GENERATION_NAME_BYTES, SECTION)
            .map_err(JournalError::Format)?;
        if name.is_empty()
            || name == "."
            || name == ".."
            || name.contains('/')
            || name.contains('\\')
        {
            return Err(JournalError::Format(SaveError::Integrity(
                "journal-generations/name",
            )));
        }
        if !seen.insert(name.to_owned()) {
            return Err(JournalError::Format(SaveError::Integrity(
                "journal-generations/duplicate",
            )));
        }
        names.push(name.to_owned());
    }
    dec.finish().map_err(JournalError::Format)?;
    Ok(names)
}

/// (FA-25) The pre-publication ownership-list validation: the list
/// a write is about to publish must satisfy EVERY bound
/// [`decode_generations`] and [`read_journal_generations`] enforce —
/// the name count, the per-name byte length and plain-file rule,
/// the duplicate rule, and the whole-file encoded bound. Checked
/// BEFORE the record is encoded (the encoded-size check is pure
/// arithmetic over the same field order `encode_generations`
/// writes — no bytes materialized) and BEFORE the rotation's
/// pointer flip: the publication ordering keeps every refusal a
/// pre-flip failure with the authority unchanged. The reader's own
/// bound refusals existed first; this closes the write side so the
/// writer can never publish a record its reader rejects (the audit
/// shape: 65,537th rotation name or the 1 MiB + 1 encoded byte
/// would have published fine and refused every subsequent open).
fn validate_ownership_list(names: &[String]) -> Result<(), JournalError> {
    const SECTION: &str = "journal-generations";
    let count = names.len() as u64;
    if count > MAX_JOURNAL_GENERATIONS {
        return Err(JournalError::Format(SaveError::Limit {
            section: SECTION,
            kind: "count",
            value: count,
            max: MAX_JOURNAL_GENERATIONS,
        }));
    }
    let mut seen = BTreeSet::new();
    // The encoded whole-file length, computed arithmetically in the
    // encoder's own field order: the domain tag, the version, the
    // count, then each length-prefixed name.
    let mut encoded = 8 + JOURNAL_GENERATIONS_DOMAIN.len() as u64 + 4 + 8 + count * 8;
    for name in names {
        let length = name.len() as u64;
        if length > MAX_GENERATION_NAME_BYTES {
            return Err(JournalError::Format(SaveError::Limit {
                section: SECTION,
                // The reader's own kind for this bound (`read_str`'s
                // length-prefix check) — the writer's refusal is
                // indistinguishable from the reader's.
                kind: "byte-length",
                value: length,
                max: MAX_GENERATION_NAME_BYTES,
            }));
        }
        // The reader's own plain-file-name rule, verbatim.
        if name.is_empty()
            || name == "."
            || name == ".."
            || name.contains('/')
            || name.contains('\\')
        {
            return Err(JournalError::Format(SaveError::Integrity(
                "journal-generations/name",
            )));
        }
        if !seen.insert(name.as_str()) {
            return Err(JournalError::Format(SaveError::Integrity(
                "journal-generations/duplicate",
            )));
        }
        encoded += name.len() as u64;
    }
    if encoded > MAX_JOURNAL_GENERATIONS_FILE_BYTES {
        return Err(JournalError::Format(SaveError::Limit {
            section: SECTION,
            kind: "file-length",
            value: encoded,
            max: MAX_JOURNAL_GENERATIONS_FILE_BYTES,
        }));
    }
    Ok(())
}

/// Writes the ownership record atomically (tmp + fsync + rename +
/// the directory sync — the pointer's discipline). (FA-25) The
/// POST-ADDITION list is validated against EVERY bound the
/// reader enforces BEFORE any byte is encoded or published — the
/// pre-flip failure the rotation's publication ordering requires:
/// the refusal returns with the authority unchanged (the caller
/// stays safely on the current journal; the record on disk keeps
/// its old bytes), never a published record the rotation's own
/// reader would refuse at the next open. Encode never writes what
/// decode refuses.
fn write_journal_generations(root: &Path, names: &[String]) -> Result<(), JournalError> {
    if GENERATIONS_IO_FAULT.load(Ordering::Relaxed) {
        return Err(io_err(
            "write journal generations (injected fault)",
            &generations_path(root),
            std::io::Error::other("injected ownership-record I/O failure"),
        ));
    }
    validate_ownership_list(names)?;
    let manifest = generations_path(root);
    let tmp = root.with_file_name(format!(
        "{}{JOURNAL_GENERATIONS_SUFFIX}.tmp",
        root.file_name().unwrap_or_default().to_string_lossy()
    ));
    let bytes = encode_generations(names);
    let mut file =
        File::create(&tmp).map_err(|e| io_err("create journal generations tmp", &tmp, e))?;
    file.write_all(&bytes)
        .map_err(|e| io_err("write journal generations tmp", &tmp, e))?;
    file.sync_all()
        .map_err(|e| io_err("sync journal generations tmp", &tmp, e))?;
    drop(file);
    fs::rename(&tmp, &manifest).map_err(|e| io_err("write journal generations", &manifest, e))?;
    sync_parent_dir(&manifest).map_err(|e| io_err("sync journal dir", &manifest, e))?;
    Ok(())
}

/// (F4-R11-B) THE SESSION-BOUND ROTATION — the only public rotation
/// entry: the authority derives from the verified session's own
/// pipeline (the live active-journal handle with its sidecar lock —
/// the lock ownership covers the transition — and the canonical
/// medium the pipeline verified), never from caller-supplied
/// retention evidence or bound identities. The bound arm is PROBED
/// through the pipeline's medium (an installed binding selects the
/// identity-inheriting successor; the authenticated absence keeps
/// the legacy arm — a bound root can never take the legacy arm, and
/// a legacy root never takes the bound arm); the classification is
/// DERIVED from the pipeline's own journal and confirmed set (§4.4:
/// retire iff canceled, or actionable with every identity confirmed
/// AND subsumed below the anchor boundary — the boundary is the
/// newest canonical snapshot's chain-verified claim, derived
/// in-crate); the mechanism is the accepted crate-private sequence
/// (write + scan-verify + the pointer flip at the campaign root +
/// the ownership record + the durability rules, all unchanged).
/// (F4-R15) THE WORLD VALIDATOR IS FIXED: the entry takes NO world
/// parameter — the anchor validates the newest snapshot's spine
/// under engine-core's `NpcSaveWorld` (the shared production
/// `NpcWorldSection` codec), so no caller can substitute a weaker
/// `SaveWorld` and retire on evidence the production restore
/// refuses.
pub fn rotate_session_journal<M: crate::medium::CanonicalMedium>(
    pipeline: &mut crate::pipeline::CommitPipeline<M>,
    root: &Path,
) -> Result<JournalRotation, SessionRotationError> {
    // (CA-17 stage 2, D-EE-11 item 3) THE PRE-RESTAGE: the
    // classification below consults `is_confirmed` over the ACTIVE
    // JOURNAL's identities — under a cold boundary, a retained
    // transaction whose confirming revision lies below it must be
    // resident FIRST (restaged from the rotation-authored ledger,
    // strictly point-verified), or the classification would
    // conservatively retain settled transactions forever. Bounded
    // by the active journal's tracked set; the membership sketch
    // makes the never-confirmed majority one hash check each.
    pipeline
        .restage_active_journal()
        .map_err(ledger_authorship_error)?;
    // (F4-R1/R11-B) THE BOUND-IDENTITY PROBE — in-crate, through the
    // pipeline's own medium (never caller-supplied). (nov29audit
    // PERSIST-06) The probe's decoded answer — founding, root_id,
    // AND the installed location — is REUSED everywhere below: the
    // walk runs ONCE (the founding descent + the single
    // installed-binding find); no site re-derives the binding over a
    // second full chain descent (a concurrent-writer-visible re-read
    // that could only duplicate the cost or diverge from the probed
    // answer).
    let bound_identities = {
        let medium = pipeline.medium_mut();
        let founding = crate::reclaim::founding_identity_medium(medium)?;
        crate::reclaim::find_installed_journal_root_binding(medium, &founding)?
            .map(|(_id, binding)| (binding.founding, binding.root_id, binding.location))
    };
    // (R11-B) THE JOURNAL/ROOT AGREEMENT — before any successor is
    // created: the pipeline's journal must BE the authoritative
    // pointer-resolved ACTIVE journal at the requested root (an
    // arbitrary pipeline constructed with a journal from another
    // root, or a stale journal whose path differs from the resolved
    // active, refuses). The pipeline's live journal handle carries
    // the active's sidecar lock — the lock ownership covers the
    // transition — and the mechanism's conditioned root lock
    // establishes the root-side serialization boundary for the
    // ownership record and the pointer flip.
    let active = crate::rotation::active_journal_path(root)?;
    if pipeline.journal().path() != active {
        return Err(SessionRotationError::Journal(JournalError::CorruptHeader {
            detail: "the pipeline's journal is not the pointer-resolved active \
                     at the requested root — the rotation refuses"
                .into(),
        }));
    }
    if let Some((founding, root_id, installed_location)) = bound_identities.as_ref() {
        // (R11-B) THE BOUND AGREEMENTS: the canonical binding's
        // location agrees with the requested root (compared against
        // the probe's OWN decoded binding — the nov29audit
        // PERSIST-06 reuse: the second chain descent and its
        // `.expect` over a re-derived read are gone; the binding
        // under the founding's one-per-campaign idempotency key is
        // immutable once installed, so the probed answer IS the
        // installed truth), and the pipeline's journal carries the
        // EXACT installed bound identities (the active is the bound
        // journal this binding names).
        // (BLOCKER 3c — the one-descriptor policy) The rotation's
        // root derives through the REPRESENTABLE descriptor: a
        // non-UTF-8 or over-bound root refuses typed (never the
        // lossy comparison — the rotation must bind the ACTUAL
        // root the binding named).
        let location =
            crate::reclaim::JournalRootBinding::location_descriptor(root).map_err(|_| {
                SessionRotationError::Medium(crate::medium::MediumError::Chain {
                    rule: "journal-root/location-not-representable",
                })
            })?;
        if !crate::reclaim::JournalRootBinding::equivalent_location_descriptors(
            installed_location,
            &location,
        ) {
            return Err(SessionRotationError::Medium(
                crate::medium::MediumError::Chain {
                    rule: "journal-root/location-mismatch",
                },
            ));
        }
        crate::journal::scan_bound_file(&active, founding, root_id)
            .map_err(SessionRotationError::Journal)?;
    }
    // (THE AUTHENTICATED RETENTION BOUNDARY) The per-region
    // retirement boundary derives EXCLUSIVELY from the newest
    // canonical session snapshot — selected from the chain (the
    // HEAD-descent, the same selection rule as the recovery),
    // hash-verified through the medium's read, its domain exactly
    // the supported version, its spine section validated under the
    // FIXED production world codec (engine-core's NpcSaveWorld —
    // no caller-selected SaveWorld exists in the API; the R15
    // caller-substitution bypass is unrepresentable at the call
    // site), its director section strictly validated (the shared
    // session-anchor decoder — the ONE interpretation of the wire
    // format), and the boundary derived from the decoded lane
    // summary. NO caller-supplied boundary exists in the API; a
    // forged boundary is unrepresentable. No snapshot on the chain
    // refuses (no-anchor); an uncompacted ledger (no summary)
    // retires only what is independently provable (cancellations);
    // a malformed or newer-unsupported-version snapshot fails
    // closed.
    let anchor = crate::session_anchor::latest_session_anchor(pipeline.medium_mut())
        .map_err(SessionRotationError::Anchor)
        .and_then(|anchor| {
            anchor.ok_or(SessionRotationError::Anchor(
                crate::session_anchor::AnchorError::NoAnchor,
            ))
        })?;
    let anchor_boundary = anchor.boundary;
    // THE CLASSIFICATION (§4.4) — derived from the pipeline's own
    // journal (the live active handle) and confirmed set, under the
    // authenticated boundary.
    let journal = pipeline.journal();
    let mut retained: Vec<CommittedTransaction> = Vec::new();
    let mut retired_canceled: Vec<TransactionId> = Vec::new();
    let mut retired_subsumed: Vec<TransactionId> = Vec::new();
    for transaction in journal.transactions() {
        // (nov29audit PERSIST-01) THE use-site bound: the
        // classification below indexes the authenticated boundary
        // with the envelope identity's region — a raw u32 from the
        // journal decode. The envelope's own `validate` gate already
        // rejects out-of-layout regions at the decode surface (the
        // class-once fix); this bound mirrors the same typed refusal
        // AT the index, so the classification fails closed exactly
        // like its neighbors (`CorruptCommitted`,
        // `ConfirmedProvenanceMismatch`) even if a future path hands
        // it an envelope the decode surface never saw.
        for envelope in &transaction.envelopes {
            if envelope.id.region as usize >= REGION_COUNT {
                return Err(SessionRotationError::Journal(JournalError::Format(
                    SaveError::Integrity("envelope/region-bound"),
                )));
            }
        }
        let canceled = journal.is_canceled(transaction.id);
        let settled = transaction.envelopes.iter().all(|envelope| {
            pipeline.is_confirmed(envelope.id)
                && anchor_boundary.is_some_and(|boundary| {
                    envelope.id.episode <= boundary[envelope.id.region as usize]
                })
        });
        if canceled {
            retired_canceled.push(transaction.id);
        } else if settled {
            retired_subsumed.push(transaction.id);
        } else {
            #[cfg(test)]
            RETAINED_CLASSIFICATION_COPIES.with(|count| count.set(count.get() + 1));
            retained.push(transaction.clone());
        }
    }
    let retired: Vec<TransactionId> = retired_canceled
        .iter()
        .chain(retired_subsumed.iter())
        .copied()
        .collect();
    let retained_ids: std::collections::BTreeSet<TransactionId> =
        retained.iter().map(|transaction| transaction.id).collect();
    let retained_cancellations: Vec<RecordedCancellation> = journal
        .cancellations()
        .iter()
        .filter(|cancellation| retained_ids.contains(&cancellation.target))
        .cloned()
        .collect();
    // (CA-17 stage 2, D-EE-11 item 3; P5) THE ROTATION-AUTHORED
    // CONFIRMED LEDGER — BEFORE the pointer flip: an authorship
    // failure leaves nothing flipped (the rotation refuses cleanly);
    // a death between the authorship and the flip leaves the ledger
    // on the chain with the journal un-flipped — the next open
    // bounds its walk at the ledger and restages the journal's
    // identities from it, and the RETRIED rotation observes the same
    // logical cut (an empty delta over the installed boundary) and
    // REUSES the installed publication (P5's idempotent
    // publication: deterministic content by cut — the tick derived
    // from the chain head, never the wall clock — and write-once
    // semantics; the differential battery pins both laws, and the
    // kill/resume twins converge). The ledger names what publication
    // wrote for this generation's confirmations: the resident map's
    // above-boundary entries (the restage-origin rows are excluded —
    // already covered below), the cumulative membership sketch
    // unioned from the previous generation's directory, and the
    // founding snapshot. A rotation with an EMPTY delta publishes
    // NOTHING new: over an installed boundary it reuses the
    // installed publication (the interrupted-authorship retry and
    // the no-new-confirmations later rotation alike); over an
    // unbounded store (no confirmed history at all) it authors no
    // ledger — the no-ledger compatibility shape. The eviction
    // sweep runs AFTER the flip (below): the cold store must cover
    // everything before anything leaves the resident set.
    let ledger_founding = pipeline
        .founding_snapshot()
        .ok_or(SessionRotationError::Medium(
            crate::medium::MediumError::Chain {
                rule: "confirmed-ledger/unfounded",
            },
        ))?;
    let ledger_delta = pipeline.ledger_delta();
    // (P5) The authorship's cold-boundary input, captured before the
    // mutable medium borrow (the installed boundary the publication
    // chains onto — or reuses, under the empty-delta retry).
    let ledger_cold = pipeline.cold_ledger().cloned();
    let authored = crate::residency::author_confirmed_ledger(
        pipeline.medium_mut(),
        &ledger_delta,
        ledger_cold.as_ref(),
        (
            ledger_founding.0,
            ledger_founding.1,
            ledger_founding.2.as_str(),
        ),
    )
    .map_err(ledger_authorship_error)?;
    // (nov29audit PERSIST-14) The retained history moves INTO the
    // mechanism (by value — the re-anchor deep-copies nothing), and
    // the mechanism returns the VERIFIED successor committed set for
    // the post-flip reseed below.
    let (mut rotation, retained_verified) = rotate_journal_with(
        root,
        retained,
        &retained_cancellations,
        &retired,
        bound_identities
            .as_ref()
            .map(|(founding, root_id, _location)| (founding, root_id)),
    )?;
    // The classified retirement evidence (the driver-populated
    // report fields — the mechanism cannot classify).
    rotation.retired_canceled = retired_canceled;
    rotation.retired_subsumed = retired_subsumed;
    // (CA-17 stage 2) THE POST-FLIP PIN RESEED — the authority's
    // tracked-key map rebuilt from the rotation's RETAINED
    // transactions exactly as a fresh open seeds it (the crossing's
    // own post-flip reopen is idempotent with this; P4's landed
    // JournalFrontier handles make the SAME agreement on the journal
    // side: the frontier's own membership is the scan oracle's, and
    // the reseed's tracked keys are the frontier's per-generation
    // view re-derived; the two surfaces never disagree because both
    // derive from the retained transactions alone). (nov29audit
    // PERSIST-14) The reseed's input is the mechanism's VERIFIED
    // successor set — the post-scan decode, proven equal to the
    // pre-append retained history by the mechanism's own
    // verification; the ids and envelope identities it consumes are
    // exactly what the pre-fix legacy clones carried. The retired
    // transactions' identities leave the unresolved-obligation pin
    // set HERE, so the eviction sweep below is real: the hot cache
    // is keyed by unresolved obligations from here on — NOT the
    // lifetime consequence count.
    pipeline.reseed_retained(&retained_verified);
    // (CA-17 stage 2) THE ABSORPTION AND THE EVICTION SWEEP: the
    // pipeline's walk absorbs the freshly authored ledger revision
    // (the cold boundary advances to it — the founding-consistency
    // check runs inside the walk), and every resident entry no
    // unresolved obligation pins leaves the map (the cold store now
    // covers it: the sketch proves absence exactly, the exact lookup
    // restages on demand, strictly point-verified). The hot cache is
    // keyed by unresolved obligations from here on — NOT the
    // lifetime consequence count.
    pipeline
        .walk_chain_for_rotation()
        .map_err(ledger_authorship_error)?;
    // The absorption check: when a publication (or a reuse) named a
    // boundary, the walk's cold boundary must BE that revision (the
    // single-writer discipline makes a divergence unrepresentable;
    // the check is the fail-closed backstop, never a guess). With no
    // publication (the empty delta over an unbounded store) there is
    // no boundary to absorb — the walk ran for its damage checks and
    // the store keeps the no-ledger shape.
    if let Some(authored) = &authored {
        let absorbed = pipeline
            .cold_ledger()
            .expect("the walk just absorbed the authored ledger");
        if absorbed.boundary != authored.revision
            || absorbed.directory_hash != authored.directory_hash
        {
            return Err(SessionRotationError::Medium(
                crate::medium::MediumError::Chain {
                    rule: "confirmed-ledger/absorption-mismatch",
                },
            ));
        }
    }
    let evicted = pipeline.evict_ledger_covered();
    // The post-sweep promotion: the retained identities' confirmed
    // phases restored from the resident view (their entries stayed —
    // pinned by the reseeded obligations).
    pipeline.promote_tracked();
    rotation.confirmed_ledger = authored.map(|authored| ConfirmedLedgerPublication {
        revision: authored.revision,
        directory: authored.directory_hash,
        cumulative: authored.directory.cumulative,
        evicted_resident: evicted,
    });
    Ok(rotation)
}

/// (CA-17 stage 2, D-EE-11 item 3) The rotation-authored confirmed
/// ledger's publication report — what the rotation's ledger named
/// and what left the resident set (the observability surface; the
/// cold store's own state lives in the pipeline's retention stats).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmedLedgerPublication {
    /// The ledger revision the rotation appended (the new cold
    /// boundary).
    pub revision: crate::hash::Hash,
    /// The directory object's identity (the cold lookups' root).
    pub directory: crate::hash::Hash,
    /// The cumulative identities the directory chain covers (the
    /// sketch's load factor).
    pub cumulative: u64,
    /// The resident entries the sweep evicted (now cold-covered).
    pub evicted_resident: u64,
}

/// (F4-R11-B) The session-bound rotation's typed error: the binding
/// probe's medium failures, the authenticated anchor's typed
/// failures, the mechanism's journal failures, and (CA-17 stage 2)
/// the confirmed-ledger authorship and restage failures — never
/// conflated.
#[derive(Debug)]
pub enum SessionRotationError {
    Medium(crate::medium::MediumError),
    Anchor(crate::session_anchor::AnchorError),
    Journal(JournalError),
}

impl From<crate::medium::MediumError> for SessionRotationError {
    fn from(error: crate::medium::MediumError) -> Self {
        SessionRotationError::Medium(error)
    }
}

impl From<JournalError> for SessionRotationError {
    fn from(error: JournalError) -> Self {
        SessionRotationError::Journal(error)
    }
}

/// (CA-17 stage 2) The pre-restage and ledger-authorship failures'
/// mapping into the accepted error surface: the pipeline error's
/// medium and journal arms pass through typed (the provider's own
/// failure classes); every other arm (the authorship's construction
/// refusals, the restage's strict point-verification refusal —
/// [`crate::pipeline::PipelineError::ColdEvidenceMismatch`] included)
/// maps to the chain-rule medium refusal naming the authorship.
/// Nothing was flipped (the authorship precedes the flip by
/// construction), and the resident set is untouched; the typed
/// detail remains observable through the crate-internal authorship
/// path the batteries drive directly.
fn ledger_authorship_error(error: crate::pipeline::PipelineError) -> SessionRotationError {
    match error {
        crate::pipeline::PipelineError::Medium(error) => SessionRotationError::Medium(error),
        crate::pipeline::PipelineError::Journal(error) => SessionRotationError::Journal(error),
        _ => SessionRotationError::Medium(crate::medium::MediumError::Chain {
            rule: "confirmed-ledger/authorship",
        }),
    }
}

// (nov29audit PERSIST-14, test-build-only) The rotation's
// retained-history deep-copy census: one increment per site a
// retained transaction is deep-copied. `RETAINED_REANCHOR_COPIES`
// counts the re-append input construction (`reanchor_input`'s
// envelope/dependencies/frontier/plan clones — the audit's SECOND
// copy, eliminated by taking the retained vec BY VALUE into the
// mechanism and moving each transaction's fields into the input).
// `RETAINED_CLASSIFICATION_COPIES` counts the classification's
// clone out of the live journal (rotate_session_journal's retained
// vec construction — the journal remains the live authoritative
// handle until the flip, so that copy is the classification's
// documented cost, not the mechanism's). Thread-attributed: each
// test's thread counts only its own rotations.
#[cfg(test)]
thread_local! {
    pub(crate) static RETAINED_CLASSIFICATION_COPIES: std::cell::Cell<u64> =
        const { std::cell::Cell::new(0) };
    pub(crate) static RETAINED_REANCHOR_COPIES: std::cell::Cell<u64> =
        const { std::cell::Cell::new(0) };
}

/// (nov29audit PERSIST-07) The retained record's re-append input —
/// the complete transactional material the re-anchoring re-encodes
/// (the identity is content-derived, so the re-append reproduces
/// the same identity and payload — the dedup semantics survive).
/// (nov29audit PERSIST-14) Takes the committed transaction BY VALUE
/// and MOVES its fields into the input — the re-anchor path's
/// no-deep-copy shape.
pub(crate) fn reanchor_input(transaction: CommittedTransaction) -> TransactionInput {
    TransactionInput {
        envelopes: transaction.envelopes,
        position: transaction.position,
        classification: transaction.classification,
        dependencies: transaction.dependencies,
        frontier: transaction.frontier,
        plan: transaction.plan,
    }
}

/// (V2-W F4) The rotation with the optional bound identity: when
/// present, the fresh generation carries the SAME canonical founding
/// hash and stable journal-root ID (the identities inherit across
/// every generation; the verification scans the bound form, refusing
/// mixed, corrupt, or missing identity evidence). The pointer, the
/// ownership record, and the durability semantics are the accepted
/// ones — the identical flip sequence. (F4-R11-B) CRATE-PRIVATE: the
/// raw mechanism is reachable only through
/// [`rotate_session_journal`] — the bound identities and the
/// retention classification are never external inputs.
/// (nov29audit PERSIST-14) The retained history is taken BY VALUE
/// and moves through the re-anchor (no deep copy in the mechanism);
/// the return carries the VERIFIED successor committed set (the
/// scan's own decode, proven equal to what was re-appended) for the
/// caller's post-flip reseed.
pub(crate) fn rotate_journal_with(
    legacy_path: &Path,
    retained: Vec<CommittedTransaction>,
    retained_cancellations: &[RecordedCancellation],
    retired: &[TransactionId],
    bound: Option<(&crate::hash::Hash, &crate::hash::Hash)>,
) -> Result<(JournalRotation, Vec<CommittedTransaction>), JournalError> {
    // (nov29audit PERSIST-14) The retained history arrives BY VALUE
    // and MOVES through the mechanism: each transaction's fields
    // become its re-append input (no deep copy anywhere on the
    // re-anchor path — the audit's second per-rotation copy,
    // eliminated). The retained ids for the report are collected
    // before the move.
    let retained_ids: Vec<TransactionId> =
        retained.iter().map(|transaction| transaction.id).collect();
    // (1) The fresh path (unique by construction; the legacy
    // journal's directory).
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| io_err("clock", legacy_path, std::io::Error::other(e)))?
        .as_nanos();
    let new_path = legacy_path.with_file_name(format!("journal-{nanos}.t1"));
    // (2) The write: a fresh journal (its own header — the re-anchor
    // root — and its own sidecar lock), each survivor re-appended as
    // a complete transaction under the new chain. The transaction
    // identity is content-derived, so each re-append reproduces the
    // same identity and payload — the dedup semantics of the active
    // set survive the re-encoding. The block evaluates to the
    // VERIFIED successor committed set (the scan's own decode,
    // proven equal to what was re-appended) — the caller's reseed
    // input.
    let verified = {
        let mut journal = match bound {
            Some((founding, root_id)) => {
                // (F4-R11) THE AUTHORIZED SUCCESSOR CREATION: the
                // rotation names a fresh nanos-unique generation and
                // the creating constructor refuses an existing path —
                // it is structurally unable to replace authoritative
                // evidence.
                T1Journal::create_bound_generation(&new_path, founding, root_id)?
            }
            // (nov29audit PERSIST-07 crash matrix) mode 3 threads
            // the journal's capture-phase crash seam into the
            // legacy-arm successor; every other state constructs
            // exactly as production.
            None => T1Journal::open_with(&new_path, reanchor_fault_control())?,
        };
        // (nov29audit PERSIST-07) THE BATCHED RE-ANCHOR: the
        // retained records re-append through the SAME append
        // framing with the per-record durability barrier DEFERRED —
        // the whole batch carries ONE pre-flip barrier. The audit's
        // finding: one fsync per re-appended transaction (thousands
        // at the 4096-tx rotation cadence) bought nothing — the
        // write-verify-flip ordering already provides the
        // correctness (the successor is inert until the flip; a
        // death inside the batch leaves the pointer naming the
        // legacy journal and a partial or inert successor the scan
        // refuses or recovers correctly, never a silent corruption),
        // and the flip never names an un-barriered file.
        journal.begin_batched_reanchor();
        for (index, transaction) in retained.into_iter().enumerate() {
            // (nov29audit PERSIST-07 crash matrix) mode 1: the hard
            // death BETWEEN two re-appended records.
            if index == 1 && ROTATION_REANCHOR_FAULT.load(Ordering::SeqCst) == 1 {
                std::process::abort();
            }
            // (nov29audit PERSIST-14) The fields MOVE into the input
            // — the re-anchor's own no-copy shape.
            let mut input = reanchor_input(transaction);
            journal.append_transaction(&mut input)?;
        }
        for cancellation in retained_cancellations {
            journal.append_cancellation(
                cancellation.target,
                cancellation.reason,
                &cancellation.detail,
            )?;
        }
        // THE ONE PRE-FLIP BARRIER — the batch's single fsync,
        // before the verification scan and the flip may proceed.
        journal.finish_batched_reanchor()?;
        // (nov29audit PERSIST-07 crash matrix) mode 2: the hard death
        // after the batch's barrier, before the verification scan and
        // the flip.
        if ROTATION_REANCHOR_FAULT.load(Ordering::SeqCst) == 2 {
            std::process::abort();
        }
        // (3) The verification — a full read-only scan of the new file
        // BEFORE any flip: exactly the re-anchored identities in order
        // with their payloads, exactly the retained cancellations, a
        // clean tail. Anything else fails closed — the pointer never
        // names an unverified journal. (nov29audit PERSIST-14) The
        // EXPECTED side is the successor journal's own committed
        // state — the MOVED originals, bit-identical by the
        // language's move semantics — so the scan still verifies the
        // full disk roundtrip exactly as it did against the
        // pre-fix cloned originals: every class it exists to catch
        // (encode, write, framing, and scan defects) is compared
        // against the same bytes. The scan opens the data file only
        // (never the sidecar lock), so it runs while the successor
        // handle lives; the handle drops at this block's end, before
        // the root lock, the ownership record, and the flip.
        let scan = match bound {
            Some((founding, root_id)) => {
                crate::journal::scan_bound_file(&new_path, founding, root_id)?
            }
            None => T1Journal::scan_file(&new_path)?,
        };
        let rejected =
            || JournalError::Format(SaveError::Integrity("journal-rotation/verification"));
        if scan.committed.len() != journal.transactions().len() {
            return Err(rejected());
        }
        for (expected, observed) in journal.transactions().iter().zip(&scan.committed) {
            if expected.id != observed.id || expected.envelopes != observed.envelopes {
                return Err(rejected());
            }
        }
        if scan.cancellations.len() != retained_cancellations.len() {
            return Err(rejected());
        }
        for (expected, observed) in retained_cancellations.iter().zip(&scan.cancellations) {
            if expected.target != observed.target || expected.reason != observed.reason {
                return Err(rejected());
            }
        }
        if scan.tail != TailState::Clean {
            return Err(rejected());
        }
        scan.committed
    };
    // (V2-W F4, §6) THE ROOT-SIDECAR EXCLUSIVE LOCK — the
    // serialization boundary against the bound plan publication
    // (which holds the SAME root lock across its journal-obligation
    // collection and the canonical plan append). The lock is taken
    // ONLY when the active journal is a ROTATED generation: in the
    // unrotated case the active IS the root, and the caller (the
    // crossing) already holds the root's own sidecar lock through
    // its pipeline journal handle for the ENTIRE rotation — the
    // publication's root lock is thereby blocked for the whole
    // interval (the same serialization, no same-process flock
    // self-deadlock). In the rotated case the caller holds only the
    // active generation's lock, so THIS function takes the root
    // lock across the ownership-record write and the pointer flip.
    // The rotation never takes the medium's HEAD lock and the
    // publication never takes the active generation's lock — no
    // cycle.
    let prior_active = active_journal_path(legacy_path)?;
    let _root_lock = if prior_active != legacy_path {
        Some(crate::journal::open_lock_file(legacy_path)?)
    } else {
        None
    };
    // (4) THE OWNERSHIP RECORD — BEFORE THE FLIP (the review
    // corrective R4): the campaign's generation lineage — the
    // pre-flip active and the new generation, deduplicated — is
    // maintained beside the root BEFORE the authoritative pointer
    // changes. The publication ordering makes every ownership-record
    // failure a PRE-FLIP failure: the error returns with the
    // authority unchanged (the caller stays safely on the current
    // journal — a manifest I/O failure can never hand control back
    // to an operational stale-journal writer, because the pointer
    // has not moved). A crash between this write and the flip
    // leaves the new generation recorded but inert — the pointer
    // still names the prior journal (the authority and a superset),
    // and a recorded-but-never-active generation is harmless.
    let name = new_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(JournalError::Format(SaveError::Integrity(
            "journal-rotation/name",
        )))?;
    let mut owned = read_journal_generations(legacy_path)?;
    if let Some(prior_name) = prior_active.file_name().and_then(|prior| prior.to_str())
        && !owned.iter().any(|recorded| recorded == prior_name)
    {
        owned.push(prior_name.to_owned());
    }
    if !owned.iter().any(|recorded| recorded == name) {
        owned.push(name.to_owned());
    }
    write_journal_generations(legacy_path, &owned)?;
    // (5) THE DURABLE ACTIVE-PATH FLIP: tmp + fsync + rename onto
    // the pointer — atomic, so a crash leaves either the
    // pre-rotation pointer state or the completed flip, never a
    // torn pointer. THE AUTHORITY BOUNDARY (the review corrective
    // R4): the rename is the last fallible step that may return an
    // error — after it, the live pointer names the new journal, so
    // no later failure may return an error that leaves the caller
    // operational on the stale journal. The directory sync that
    // follows is a DURABILITY step, not an authority step: its
    // failure means the flip may not survive a power loss — the
    // live authority is still the new journal — so it is carried
    // as the report's pointer_durability state (the review
    // corrective R5): the caller FAILS CLOSED on Unresolved — no
    // further authoritative T1 writes until the durability is
    // re-established — because the pre-rotation journal is a
    // superset only of the evidence existing at rotation time,
    // never of future writes to the new journal.
    let tmp_path = legacy_path.with_file_name(format!(
        "{}{JOURNAL_ACTIVE_SUFFIX}.tmp",
        legacy_path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
    ));
    let mut file =
        File::create(&tmp_path).map_err(|e| io_err("create journal pointer tmp", &tmp_path, e))?;
    file.write_all(name.as_bytes())
        .map_err(|e| io_err("write journal pointer tmp", &tmp_path, e))?;
    file.sync_all()
        .map_err(|e| io_err("sync journal pointer tmp", &tmp_path, e))?;
    drop(file);
    fs::rename(&tmp_path, pointer_path(legacy_path))
        .map_err(|e| io_err("flip journal pointer", legacy_path, e))?;
    let pointer_durability = if POINTER_DIR_SYNC_FAULT.load(Ordering::Relaxed) {
        PointerDurability::Unresolved {
            detail: "journal-rotation/pointer-dir-sync (injected fault)".to_owned(),
        }
    } else {
        match sync_parent_dir(&pointer_path(legacy_path)) {
            Ok(()) => PointerDurability::Established,
            Err(e) => PointerDurability::Unresolved {
                detail: io_err("sync journal dir", legacy_path, e).to_string(),
            },
        }
    };
    Ok((
        JournalRotation {
            new_path,
            legacy_path: legacy_path.to_path_buf(),
            retained: retained_ids,
            retired: retired.to_vec(),
            // The classified retirement evidence is DRIVER-populated (the
            // mechanism cannot classify) — see the field docs.
            retired_canceled: Vec::new(),
            retired_subsumed: Vec::new(),
            retained_cancellations: retained_cancellations.len() as u64,
            pointer_durability,
            // The ledger publication is DRIVER-populated (the mechanism
            // authors nothing) — see the field docs.
            confirmed_ledger: None,
        },
        verified,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consequence::{AwardCheckpoint, ConsequenceId, Coverage, OccurrenceSpan};
    use crate::envelope::{
        ClassifiedSpan, ConsequenceEnvelope, CounterValues, DurabilityClass, SignalLane,
        SourceBaseline, SourcePosition,
    };
    use crate::journal::{CancellationReason, FrontierEntry};

    /// A temporary journal directory (the journal.rs test pattern).
    struct TestDir(PathBuf);

    impl TestDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "s7-pp-b3-rotation-{name}-{}-{}",
                std::process::id(),
                crate::test_roots::next_seq()
            ));
            std::fs::create_dir_all(&path).unwrap();
            TestDir(path)
        }

        fn journal(&self) -> PathBuf {
            self.0.join("journal.t1")
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The journal.rs test fixture's transaction shape (one envelope,
    /// one frontier entry, a distinguishable plan).
    fn tx_input(index: u64) -> TransactionInput {
        let identity = ConsequenceId::new(1, index, 1);
        let envelope = ConsequenceEnvelope::capture(
            identity,
            vec![ClassifiedSpan {
                span: OccurrenceSpan::new(2 * (index - 1), 2 * index).unwrap(),
                class: DurabilityClass::DurableEligible,
            }],
            SignalLane::Captured,
            CounterValues::default(),
            SourceBaseline {
                counters: CounterValues::default(),
                award: AwardCheckpoint {
                    durable: Coverage::new(),
                    provisional: Coverage::new(),
                },
            },
            SourcePosition {
                head: None,
                tick: 100 + index,
            },
        )
        .unwrap();
        TransactionInput {
            envelopes: vec![envelope],
            position: SourcePosition {
                head: None,
                tick: 100 + index,
            },
            classification: DurabilityClass::DurableEligible,
            dependencies: Vec::new(),
            frontier: vec![FrontierEntry {
                region: 1,
                episode: index,
            }],
            plan: format!("plan-{index}").into_bytes(),
        }
    }

    #[test]
    fn the_rotation_re_anchors_survivors_and_flips_the_pointer() {
        // THE mechanism over a real journal: two transactions, the
        // second canceled; the rotation retains the first, retires
        // the second. The new file carries exactly the survivor
        // (identity and payload — the digest and sequence honestly
        // differ, the re-anchoring), the legacy journal is
        // byte-identical, and the pointer resolves the new file.
        let dir = TestDir::new("mechanism");
        let legacy = dir.journal();
        let mut journal = T1Journal::open(&legacy).unwrap();
        let first = journal.append_transaction(&mut tx_input(1)).unwrap();
        let second = journal.append_transaction(&mut tx_input(2)).unwrap();
        journal
            .append_cancellation(second.id, CancellationReason::ApplicationPolicy, b"retired")
            .unwrap();
        let survivors: Vec<CommittedTransaction> = journal
            .transactions()
            .iter()
            .filter(|transaction| transaction.id == first.id)
            .cloned()
            .collect();
        assert_eq!(survivors.len(), 1);
        let legacy_bytes = fs::read(&legacy).unwrap();
        drop(journal);

        // (nov29audit PERSIST-14) The survivors move INTO the
        // mechanism, so the expected payload is snapshotted before
        // the call — the assertion's strength is unchanged.
        let expected_envelopes = survivors[0].envelopes.clone();
        let (rotation, verified) =
            rotate_journal_with(&legacy, survivors, &[], &[second.id], None).unwrap();

        // The pointer resolves the new file; the legacy stands.
        assert_eq!(active_journal_path(&legacy).unwrap(), rotation.new_path);
        assert_eq!(fs::read(&legacy).unwrap(), legacy_bytes);
        // The new file: exactly the survivor — same identity, same
        // payload — no cancellations, a clean tail. (nov29audit
        // PERSIST-14) The returned verified set IS the post-scan
        // decode of that file.
        assert_eq!(verified.len(), 1);
        assert_eq!(verified[0].id, first.id);
        let scan = T1Journal::scan_file(&rotation.new_path).unwrap();
        assert_eq!(scan.committed.len(), 1);
        assert_eq!(scan.committed[0].id, first.id);
        assert_eq!(scan.committed[0].envelopes, expected_envelopes);
        assert!(scan.cancellations.is_empty());
        assert_eq!(scan.tail, TailState::Clean);
        // The report accounts exactly.
        assert_eq!(rotation.retained, vec![first.id]);
        assert_eq!(rotation.retired, vec![second.id]);
        assert_eq!(rotation.retained_cancellations, 0);
        assert_eq!(rotation.legacy_path, legacy);
    }

    /// (nov29audit PERSIST-14) The rotation's retained-history
    /// deep-copy census: re-anchoring N retained transactions must
    /// deep-copy NONE of them — the audit's finding had every
    /// retained transaction copied a SECOND time per rotation
    /// (`reanchor_input`'s envelope/dependencies/frontier/plan
    /// clones building the re-append input); the prescribed shape
    /// takes the retained vec BY VALUE and moves each transaction's
    /// fields into the input. The census is COUNTED (deep-copy calls
    /// per rotation), never timed. RED at the audited tree: the
    /// re-anchor counter fired once per retained transaction (here
    /// 4). The classification's clone out of the live journal (the
    /// FIRST copy) is not this mechanism's — the caller's retained
    /// vec is already owned here, so that counter must read 0 too.
    #[test]
    fn the_reanchor_deep_copies_no_retained_history() {
        let dir = TestDir::new("p14-copy-census");
        let legacy = dir.journal();
        let mut journal = T1Journal::open(&legacy).unwrap();
        for index in 1..=4u64 {
            journal.append_transaction(&mut tx_input(index)).unwrap();
        }
        let survivors: Vec<CommittedTransaction> = journal.transactions().to_vec();
        assert_eq!(survivors.len(), 4);
        // The expected payloads snapshotted before the move (the
        // survivors are consumed by the mechanism).
        let expected_payloads: Vec<(TransactionId, Vec<ConsequenceEnvelope>)> = survivors
            .iter()
            .map(|transaction| (transaction.id, transaction.envelopes.clone()))
            .collect();
        let legacy_bytes = fs::read(&legacy).unwrap();
        drop(journal);
        RETAINED_CLASSIFICATION_COPIES.with(|count| count.set(0));
        RETAINED_REANCHOR_COPIES.with(|count| count.set(0));
        let (rotation, verified) = rotate_journal_with(&legacy, survivors, &[], &[], None).unwrap();
        let classification = RETAINED_CLASSIFICATION_COPIES.with(|count| count.get());
        let reanchor = RETAINED_REANCHOR_COPIES.with(|count| count.get());
        assert_eq!(
            (classification, reanchor),
            (0, 0),
            "the retained history moves through the re-anchor — no site \
             may deep-copy it"
        );
        // The rotation itself stays exactly correct: all four
        // survivors re-anchored under the new chain, the legacy
        // byte-identical, the pointer flipped.
        let scan = T1Journal::scan_file(&rotation.new_path).unwrap();
        assert_eq!(scan.committed.len(), 4);
        for (expected, observed) in expected_payloads.iter().zip(&scan.committed) {
            assert_eq!(expected.0, observed.id);
            assert_eq!(expected.1, observed.envelopes);
        }
        assert_eq!(verified.len(), 4);
        assert_eq!(fs::read(&legacy).unwrap(), legacy_bytes);
        assert_eq!(rotation.retained.len(), 4);
    }

    #[test]
    fn the_re_anchored_transaction_recognizes_idempotent_reappends() {
        // THE dedup-preservation proof: re-appending a survivor's
        // input to the re-anchored journal is recognized idempotently
        // (the identity is content-derived) — no duplicate frames,
        // the existing committed state returns.
        let dir = TestDir::new("idempotent");
        let legacy = dir.journal();
        let mut journal = T1Journal::open(&legacy).unwrap();
        let first = journal.append_transaction(&mut tx_input(1)).unwrap();
        let survivors: Vec<CommittedTransaction> = journal
            .transactions()
            .iter()
            .filter(|transaction| transaction.id == first.id)
            .cloned()
            .collect();
        drop(journal);
        let (rotation, _verified) =
            rotate_journal_with(&legacy, survivors, &[], &[], None).unwrap();

        let mut journal = T1Journal::open(&rotation.new_path).unwrap();
        let receipt = journal.append_transaction(&mut tx_input(1)).unwrap();
        assert_eq!(receipt.id, first.id, "the same identity recognized");
        drop(journal);
        let scan = T1Journal::scan_file(&rotation.new_path).unwrap();
        assert_eq!(scan.committed.len(), 1, "no duplicate frames");
    }

    #[test]
    fn an_absent_pointer_resolves_the_legacy_path() {
        // The pre-rotation compatibility: no pointer — the legacy
        // journal itself is the active journal.
        let dir = TestDir::new("absent");
        let legacy = dir.journal();
        assert_eq!(active_journal_path(&legacy).unwrap(), legacy);
    }

    #[test]
    fn a_corrupt_pointer_fails_closed() {
        // An ambiguous active journal is never guessed: an empty
        // name, a traversal attempt, a separator, or an oversized
        // pointer each fail closed.
        let dir = TestDir::new("corrupt");
        let legacy = dir.journal();
        for content in [
            &b""[..],
            b"..",
            b"../evil",
            b"sub/dir/journal.t1",
            &[b'x'; 256][..],
        ] {
            fs::write(pointer_path(&legacy), content).unwrap();
            assert!(
                active_journal_path(&legacy).is_err(),
                "the pointer {:?} must fail closed",
                String::from_utf8_lossy(content)
            );
        }
    }

    // ------------------------------------------- the nov29audit witnesses

    use crate::hash::Hash;
    use crate::medium::{
        AdmittedAppend, AppendOutcome, CanonicalMedium, MediumError, Reconciliation, SyncTier,
    };
    use crate::reclaim::{
        JournalRootBinding, create_campaign_bound_journal, journal_root_id,
        publish_journal_root_binding,
    };
    use crate::record::{AuthorityMode, RevisionRecord};

    /// (nov29audit PERSIST-06) The probe descent-count witness's
    /// counting medium — a test-only wrapper over the REAL local
    /// provider that counts `head()` calls (every chain descent —
    /// the founding walk, an installed-binding find, an anchor
    /// selection — begins at the medium's head; the count is the
    /// descent multiplicity, the finding's cost unit). The
    /// K-vs-R/na7 counting-medium precedent: no production seam
    /// exists or is added — the counter lives and dies with this
    /// battery.
    struct ProbeCountingMedium {
        inner: crate::local::LocalFileMedium,
        head_calls: u64,
    }

    impl ProbeCountingMedium {
        fn over(inner: crate::local::LocalFileMedium) -> Self {
            ProbeCountingMedium {
                inner,
                head_calls: 0,
            }
        }
    }

    impl CanonicalMedium for ProbeCountingMedium {
        fn head(&mut self) -> Result<Option<Hash>, MediumError> {
            self.head_calls += 1;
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

        fn validate(&mut self) -> Result<crate::medium::ChainSummary, MediumError> {
            self.inner.validate()
        }

        fn reconcile_unknown(&mut self, candidate: &Hash) -> Result<Reconciliation, MediumError> {
            self.inner.reconcile_unknown(candidate)
        }

        fn durability_tier(&self) -> SyncTier {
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

    #[test]
    fn the_rotation_probes_the_installed_binding_with_one_chain_descent() {
        // (nov29audit PERSIST-06) THE PROBE DESCENT-COUNT WITNESS:
        // the session-bound rotation's journal-root binding probe
        // walks the chain ONCE — the founding descent plus THE ONE
        // installed-binding find — never a re-derived second
        // binding descent. The counting medium observes every
        // descent the entry starts; the endpoint is the
        // authenticated-anchor refusal (this chain carries no
        // session snapshot — the anchor's spine/director container
        // codec lives in engine-slice, and hand-authoring one here
        // would be a SECOND container interpretation, which the
        // wire-format law forbids), which is reached ONLY AFTER the
        // probe and the bound agreements: the typed NoAnchor
        // refusal is itself the proof the probe's ANSWER
        // (founding/root_id) matched the installed binding and the
        // normalized location — a diverged answer refuses earlier
        // with a different error. The counted inventory at the
        // fixed tree: the founding probe (1) + the single binding
        // find (1) + the anchor selection's own descent (1) = 3.
        // The base tree's re-derived second binding walk — obtained
        // through an `.expect` over a read a concurrent writer
        // could change — made it 4.
        let dir = TestDir::new("p6-probe-descent");
        let store = dir.0.join("store");
        fs::create_dir_all(&store).unwrap();
        let root = dir.journal();
        // The campaign's founding record — the production shape (a
        // parentless record carrying no content objects).
        let mut medium = crate::local::LocalFileMedium::open(&store).unwrap();
        let founding_record =
            RevisionRecord::founding(AuthorityMode::Standalone, "na9-probe-witness", 1);
        let founding = match medium
            .append_admitted(AdmittedAppend::generic(&founding_record, &[]), None)
            .unwrap()
        {
            AppendOutcome::Accepted { id, .. } => id,
            other => panic!("the founding append accepts: {other:?}"),
        };
        // The trusted bootstrap: the bound journal first, then the
        // installed canonical binding naming it.
        drop(create_campaign_bound_journal(&mut medium, &root, &founding).unwrap());
        let location = JournalRootBinding::normalize_location(&root);
        let root_id = journal_root_id(&founding, &location);
        publish_journal_root_binding(&mut medium, &founding, &root_id, &location, 1).unwrap();
        drop(medium);
        // The pipeline over the counting wrapper: the probe's cost
        // observable. The wrapper opens a SECOND provider instance
        // over the same store (the journal handle's sidecar lock is
        // file-scoped, not store-scoped).
        let counting =
            ProbeCountingMedium::over(crate::local::LocalFileMedium::open(&store).unwrap());
        let journal = crate::journal::T1Journal::open_bound(&root, &founding, &root_id).unwrap();
        let mut pipeline = crate::pipeline::CommitPipeline::open(counting, journal).unwrap();
        // The pipeline's own session-open walk is EXCLUDED (the
        // counter snapshot starts after construction): the witness
        // counts only the rotation entry's descents.
        let before = pipeline.medium_mut().head_calls;
        let error = rotate_session_journal(&mut pipeline, &root).unwrap_err();
        assert!(
            matches!(
                error,
                SessionRotationError::Anchor(crate::session_anchor::AnchorError::NoAnchor)
            ),
            "the probe answered correctly and the bound agreements passed — the refusal is the missing session anchor, not a probe divergence: {error:?}"
        );
        let descents = pipeline.medium_mut().head_calls - before;
        assert_eq!(
            descents, 3,
            "the rotation starts exactly three chain descents — the founding probe (1), THE ONE \
             installed-binding find (1), the anchor selection (1); a fourth is the re-derived \
             double walk"
        );
    }

    #[test]
    fn the_re_anchor_batch_performs_one_pre_flip_durability_barrier() {
        // (nov29audit PERSIST-07) THE FSYNC-COUNT WITNESS: the
        // re-anchor batch's durability contract — the successor
        // journal's ENTIRE barrier history across a rotation is its
        // creation barrier plus THE ONE pre-flip batch barrier
        // (correctness needs one fsync before the pointer may name
        // the successor; the write-verify-flip ordering provides
        // everything else; a death mid-batch leaves a truncated or
        // partial tail the scan refuses, never a silent corruption).
        // The observable is the journal's own test-only per-path
        // barrier census (`SYNC_CENSUS`) — the successor instance
        // is internal to the rotation, so its per-instance
        // `sync_count` dies with it. The base tree's policy — one
        // fsync per re-appended record through `append_transaction`
        // and `append_cancellation` — counted 1 + K + C barriers
        // (thousands at the 4096-transaction rotation cadence).
        let dir = TestDir::new("p7-batch-barrier");
        let legacy = dir.journal();
        let mut journal = T1Journal::open(&legacy).unwrap();
        let first = journal.append_transaction(&mut tx_input(1)).unwrap();
        let second = journal.append_transaction(&mut tx_input(2)).unwrap();
        let third = journal.append_transaction(&mut tx_input(3)).unwrap();
        let fourth = journal.append_transaction(&mut tx_input(4)).unwrap();
        journal
            .append_cancellation(third.id, CancellationReason::ApplicationPolicy, b"witness")
            .unwrap();
        // The driver's classification: two survivors (one carrying
        // the retained cancellation — its target survives), two
        // retired.
        let survivors: Vec<CommittedTransaction> = journal
            .transactions()
            .iter()
            .filter(|transaction| transaction.id == first.id || transaction.id == third.id)
            .cloned()
            .collect();
        let retained_cancellations: Vec<RecordedCancellation> = journal.cancellations().to_vec();
        let retired = vec![second.id, fourth.id];
        // (nov29audit PERSIST-14) The survivors move into the
        // mechanism; the census message's own counts are captured
        // before the move.
        let survivor_count = survivors.len() as u64;
        let cancellation_count = retained_cancellations.len();
        drop(journal);

        let (rotation, _verified) =
            rotate_journal_with(&legacy, survivors, &retained_cancellations, &retired, None)
                .unwrap();

        let census = crate::journal::SYNC_CENSUS.lock().unwrap();
        let barriers = census
            .iter()
            .find(|(path, _)| *path == rotation.new_path)
            .map(|&(_, count)| count)
            .unwrap_or(0);
        assert_eq!(
            barriers,
            2,
            "the successor's barrier history is the creation barrier plus THE ONE pre-flip \
             re-anchor batch barrier — not one per retained record (the base tree performed {} \
             for {} retained transactions + {} retained cancellations)",
            1 + survivor_count + cancellation_count as u64,
            survivor_count,
            cancellation_count
        );
    }

    #[test]
    fn the_batched_re_anchor_bytes_are_the_per_record_barrier_path_bytes() {
        // (nov29audit PERSIST-07) THE DETERMINISM PIN — the
        // tie-break law's bit-identity proof: the batched re-anchor
        // changes the fsync POLICY and nothing else. The successor
        // a rotation produces is byte-identical to the file the
        // per-record-barrier path (append_transaction +
        // append_cancellation, one fsync each — the base tree's
        // rotation shape) writes over the same inputs in the same
        // order. No pin, fingerprint, or save byte may move.
        let dir = TestDir::new("p7-byte-identity");
        let legacy = dir.journal();
        let mut journal = T1Journal::open(&legacy).unwrap();
        let first = journal.append_transaction(&mut tx_input(1)).unwrap();
        let second = journal.append_transaction(&mut tx_input(2)).unwrap();
        let third = journal.append_transaction(&mut tx_input(3)).unwrap();
        journal
            .append_cancellation(third.id, CancellationReason::ApplicationPolicy, b"witness")
            .unwrap();
        let survivors: Vec<CommittedTransaction> = journal
            .transactions()
            .iter()
            .filter(|transaction| transaction.id == first.id || transaction.id == third.id)
            .cloned()
            .collect();
        let retained_cancellations: Vec<RecordedCancellation> = journal.cancellations().to_vec();
        let retired = vec![second.id];
        // (nov29audit PERSIST-14) One owned copy per path: the
        // rotation consumes the survivors by value, and the manual
        // reference path below re-encodes the SAME inputs — a
        // test-side clone keeps the differential's two sides
        // independent exactly as before.
        let manual_survivors = survivors.clone();
        drop(journal);

        let (rotation, _verified) =
            rotate_journal_with(&legacy, survivors, &retained_cancellations, &retired, None)
                .unwrap();

        // The per-record-barrier path over the same inputs, same
        // order — the base tree's re-anchor shape.
        let manual = dir.0.join("manual.t1");
        {
            let mut reference = T1Journal::open(&manual).unwrap();
            for transaction in manual_survivors {
                reference
                    .append_transaction(&mut reanchor_input(transaction))
                    .unwrap();
            }
            for cancellation in &retained_cancellations {
                reference
                    .append_cancellation(
                        cancellation.target,
                        cancellation.reason,
                        &cancellation.detail,
                    )
                    .unwrap();
            }
        }
        assert_eq!(
            fs::read(&rotation.new_path).unwrap(),
            fs::read(&manual).unwrap(),
            "the batched re-anchor's successor is byte-identical to the per-record-barrier \
             path's — only the fsync policy changed"
        );
    }

    // ---------------------- the PERSIST-07 crash matrix (kill/resume
    // twins — real child-process deaths inside the writes-to-flip
    // window, the journal_process harness pattern)

    use std::process::{Child, Command, ExitStatus, Stdio};
    use std::time::{Duration, Instant};

    const NA9_ROLE_ENV: &str = "S7_NA9_ROLE";
    const NA9_PATH_ENV: &str = "S7_NA9_PATH";
    const NA9_MODE_ENV: &str = "S7_NA9_MODE";
    const NA9_GO_ENV: &str = "S7_NA9_GO";
    const NA9_RESULT_ENV: &str = "S7_NA9_RESULT";
    const NA9_WAIT: Duration = Duration::from_secs(30);
    const NA9_POLL: Duration = Duration::from_millis(10);

    /// The child entry (a no-op in a normal test run — the Batch 2
    /// pattern): the parent spawns this same test binary with
    /// `--exact rotation::tests::child_entry` and the role
    /// environment set.
    #[test]
    fn child_entry() {
        let Some(role) = std::env::var(NA9_ROLE_ENV).ok() else {
            return;
        };
        match role.as_str() {
            "rot-crasher" => child_rot_crasher(),
            other => panic!("unknown role: {other}"),
        }
    }

    /// The driver's classification both sides of the process
    /// boundary share (deterministic by construction — the journal
    /// order): retain the first and third transactions (the third
    /// carrying the retained cancellation), retire the second and
    /// fourth.
    fn crasher_classification(
        legacy: &Path,
    ) -> (
        Vec<CommittedTransaction>,
        Vec<RecordedCancellation>,
        Vec<TransactionId>,
    ) {
        let journal = T1Journal::open(legacy).expect("classification open");
        let transactions = journal.transactions();
        let survivors = [0usize, 2]
            .iter()
            .map(|&index| transactions[index].clone())
            .collect();
        let retired = [1usize, 3]
            .iter()
            .map(|&index| transactions[index].id)
            .collect();
        let retained_cancellations = journal.cancellations().to_vec();
        drop(journal);
        (survivors, retained_cancellations, retired)
    }

    /// Drives the rotation with the armed death mode and dies by
    /// hard abort inside the writes-to-flip window. A return is the
    /// harness failure the parent detects (the child surviving the
    /// armed seam is the regression signal).
    fn child_rot_crasher() {
        wait_for_go();
        let legacy = PathBuf::from(std::env::var(NA9_PATH_ENV).expect("path env"));
        let mode: u8 = std::env::var(NA9_MODE_ENV)
            .expect("mode env")
            .parse()
            .expect("numeric mode");
        ROTATION_REANCHOR_FAULT.store(mode, Ordering::SeqCst);
        let (survivors, retained_cancellations, retired) = crasher_classification(&legacy);
        let _ = rotate_journal_with(&legacy, survivors, &retained_cancellations, &retired, None);
        std::fs::write(
            std::env::var(NA9_RESULT_ENV).expect("result env"),
            b"survived",
        )
        .expect("write result");
    }

    fn wait_for_go() {
        let go = std::env::var(NA9_GO_ENV).expect("go env");
        let deadline = Instant::now() + NA9_WAIT;
        while !Path::new(&go).exists() {
            assert!(
                Instant::now() < deadline,
                "the go barrier deadline was exceeded"
            );
            std::thread::sleep(NA9_POLL);
        }
    }

    fn spawn_na9_child(legacy: &Path, mode: u8) -> Child {
        let harness = legacy.parent().expect("the legacy's directory");
        let mut command = Command::new(std::env::current_exe().expect("current exe"));
        command
            .arg("--exact")
            .arg("rotation::tests::child_entry")
            .env(NA9_ROLE_ENV, "rot-crasher")
            .env(NA9_PATH_ENV, legacy.display().to_string())
            .env(NA9_MODE_ENV, mode.to_string())
            .env(NA9_GO_ENV, harness.join("go").display().to_string())
            .env(NA9_RESULT_ENV, harness.join("result").display().to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command.spawn().expect("spawn child")
    }

    fn release_na9_barrier(legacy: &Path) {
        fs::write(legacy.parent().expect("dir").join("go"), b"go").expect("release barrier");
    }

    fn wait_bounded(child: &mut Child, label: &str) -> ExitStatus {
        let deadline = Instant::now() + NA9_WAIT;
        loop {
            if let Some(status) = child.try_wait().expect("try wait") {
                return status;
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("{label} exceeded the {NA9_WAIT:?} bounded wait — no hang is accepted");
            }
            std::thread::sleep(NA9_POLL);
        }
    }

    /// The successor generations beside the legacy (the
    /// `journal-*.t1` files the rotation names — never the legacy
    /// itself, the pointer, or the ownership manifest).
    fn successor_generations(legacy: &Path) -> Vec<PathBuf> {
        let mut names: Vec<PathBuf> = fs::read_dir(legacy.parent().expect("dir"))
            .expect("read the journal directory")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("journal-") && name.ends_with(".t1"))
            })
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_death_between_batch_records_leaves_the_pointer_unflipped_and_recovers() {
        // (nov29audit PERSIST-07 crash matrix, mode 1) A death
        // BETWEEN two re-appended records: the pointer never moved
        // (the authority is still the legacy — a superset), the
        // legacy is byte-untouched, no ownership record was
        // written, and the partial successor is a VALID PREFIX —
        // exactly the first re-anchored record, inert because the
        // pointer never named it. The resume (the kill/resume
        // twin) converges: a fresh rotation re-anchors from the
        // legacy and flips; never a silent corruption.
        let dir = TestDir::new("p7-death-between-records");
        let legacy = dir.journal();
        let mut journal = T1Journal::open(&legacy).unwrap();
        let first = journal.append_transaction(&mut tx_input(1)).unwrap();
        journal.append_transaction(&mut tx_input(2)).unwrap();
        journal.append_transaction(&mut tx_input(3)).unwrap();
        journal.append_transaction(&mut tx_input(4)).unwrap();
        let third = journal.transactions()[2].id;
        journal
            .append_cancellation(third, CancellationReason::ApplicationPolicy, b"witness")
            .unwrap();
        drop(journal);
        let legacy_bytes = fs::read(&legacy).unwrap();

        let mut child = spawn_na9_child(&legacy, 1);
        release_na9_barrier(&legacy);
        let status = wait_bounded(&mut child, "between-records crasher");
        assert!(
            !status.success(),
            "the child dies between the batch's records: {status:?}"
        );

        // THE AUTHORITY NEVER MOVED.
        assert_eq!(active_journal_path(&legacy).unwrap(), legacy);
        assert_eq!(fs::read(&legacy).unwrap(), legacy_bytes);
        assert!(
            read_journal_generations(&legacy).unwrap().is_empty(),
            "the death preceded the ownership record"
        );
        // The partial successor: a valid one-record prefix, inert.
        let orphans = successor_generations(&legacy);
        assert_eq!(orphans.len(), 1, "exactly the crashed successor exists");
        let scan = T1Journal::scan_file(&orphans[0]).unwrap();
        assert_eq!(scan.committed.len(), 1);
        assert_eq!(scan.committed[0].id, first.id);
        assert_eq!(scan.tail, TailState::Clean);
        // THE RESUME CONVERGES: a fresh rotation re-anchors from the
        // legacy and flips onto its own fresh generation.
        let (survivors, retained_cancellations, retired) = crasher_classification(&legacy);
        let (rotation, _verified) =
            rotate_journal_with(&legacy, survivors, &retained_cancellations, &retired, None)
                .unwrap();
        assert_eq!(active_journal_path(&legacy).unwrap(), rotation.new_path);
        assert_ne!(rotation.new_path, orphans[0], "a fresh nanos generation");
        let scan = T1Journal::scan_file(&rotation.new_path).unwrap();
        assert_eq!(scan.committed.len(), 2);
        assert_eq!(scan.cancellations.len(), 1);
        assert_eq!(scan.tail, TailState::Clean);
    }

    #[test]
    fn a_death_after_the_batch_barrier_leaves_a_durable_inert_successor() {
        // (nov29audit PERSIST-07 crash matrix, mode 2) A death AFTER
        // the batch's single pre-flip barrier, BEFORE the
        // verification scan and the flip: the successor is complete
        // and durable but INERT — the pointer still names the
        // legacy, no ownership record exists, and the resume
        // converges on its own fresh generation. The complete
        // orphan is harmless precisely because nothing
        // authoritative names it.
        let dir = TestDir::new("p7-death-after-barrier");
        let legacy = dir.journal();
        let mut journal = T1Journal::open(&legacy).unwrap();
        journal.append_transaction(&mut tx_input(1)).unwrap();
        journal.append_transaction(&mut tx_input(2)).unwrap();
        journal.append_transaction(&mut tx_input(3)).unwrap();
        journal.append_transaction(&mut tx_input(4)).unwrap();
        let third = journal.transactions()[2].id;
        journal
            .append_cancellation(third, CancellationReason::ApplicationPolicy, b"witness")
            .unwrap();
        drop(journal);
        let legacy_bytes = fs::read(&legacy).unwrap();

        let mut child = spawn_na9_child(&legacy, 2);
        release_na9_barrier(&legacy);
        let status = wait_bounded(&mut child, "after-barrier crasher");
        assert!(
            !status.success(),
            "the child dies after the batch barrier, before the flip: {status:?}"
        );

        // THE AUTHORITY NEVER MOVED — the successor is complete but
        // unnamed.
        assert_eq!(active_journal_path(&legacy).unwrap(), legacy);
        assert_eq!(fs::read(&legacy).unwrap(), legacy_bytes);
        assert!(read_journal_generations(&legacy).unwrap().is_empty());
        let orphans = successor_generations(&legacy);
        assert_eq!(orphans.len(), 1);
        let scan = T1Journal::scan_file(&orphans[0]).unwrap();
        assert_eq!(
            scan.committed.len(),
            2,
            "the complete re-anchored survivors"
        );
        assert_eq!(scan.cancellations.len(), 1);
        assert_eq!(scan.tail, TailState::Clean);
        // THE RESUME CONVERGES.
        let (survivors, retained_cancellations, retired) = crasher_classification(&legacy);
        let (rotation, _verified) =
            rotate_journal_with(&legacy, survivors, &retained_cancellations, &retired, None)
                .unwrap();
        assert_eq!(active_journal_path(&legacy).unwrap(), rotation.new_path);
        assert_ne!(rotation.new_path, orphans[0]);
        let scan = T1Journal::scan_file(&rotation.new_path).unwrap();
        assert_eq!(scan.committed.len(), 2);
        assert_eq!(scan.cancellations.len(), 1);
        assert_eq!(scan.tail, TailState::Clean);
    }

    #[test]
    fn a_mid_frame_death_inside_the_batch_leaves_a_refused_inert_tail() {
        // (nov29audit PERSIST-07 crash matrix, mode 3) A death
        // MID-FRAME inside the batched re-append (the journal's own
        // capture-phase seam threaded through the legacy-arm
        // successor): the successor carries an inert tail the scan
        // REFUSES — the audit's exact claim (a death mid-batch
        // never a silent corruption) — and the resume converges.
        let dir = TestDir::new("p7-death-mid-frame");
        let legacy = dir.journal();
        let mut journal = T1Journal::open(&legacy).unwrap();
        journal.append_transaction(&mut tx_input(1)).unwrap();
        journal.append_transaction(&mut tx_input(2)).unwrap();
        journal.append_transaction(&mut tx_input(3)).unwrap();
        journal.append_transaction(&mut tx_input(4)).unwrap();
        let third = journal.transactions()[2].id;
        journal
            .append_cancellation(third, CancellationReason::ApplicationPolicy, b"witness")
            .unwrap();
        drop(journal);
        let legacy_bytes = fs::read(&legacy).unwrap();

        let mut child = spawn_na9_child(&legacy, 3);
        release_na9_barrier(&legacy);
        let status = wait_bounded(&mut child, "mid-frame crasher");
        assert!(
            !status.success(),
            "the child dies mid-frame inside the batch: {status:?}"
        );

        // THE AUTHORITY NEVER MOVED.
        assert_eq!(active_journal_path(&legacy).unwrap(), legacy);
        assert_eq!(fs::read(&legacy).unwrap(), legacy_bytes);
        assert!(read_journal_generations(&legacy).unwrap().is_empty());
        // The partial successor: nothing actionable, an inert tail
        // the scan refuses.
        let orphans = successor_generations(&legacy);
        assert_eq!(orphans.len(), 1);
        let scan = T1Journal::scan_file(&orphans[0]).unwrap();
        assert!(scan.committed.is_empty());
        assert!(
            matches!(scan.tail, TailState::Inert { .. }),
            "the truncated tail the scan refuses: {:?}",
            scan.tail
        );
        // THE RESUME CONVERGES.
        let (survivors, retained_cancellations, retired) = crasher_classification(&legacy);
        let (rotation, _verified) =
            rotate_journal_with(&legacy, survivors, &retained_cancellations, &retired, None)
                .unwrap();
        assert_eq!(active_journal_path(&legacy).unwrap(), rotation.new_path);
        let scan = T1Journal::scan_file(&rotation.new_path).unwrap();
        assert_eq!(scan.committed.len(), 2);
        assert_eq!(scan.cancellations.len(), 1);
        assert_eq!(scan.tail, TailState::Clean);
    }
}
