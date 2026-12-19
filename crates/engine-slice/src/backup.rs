//! §6.2's quiescent, recovery-verified backup (PP-B1): capturing a
//! closed campaign's complete durable state — the SQLite canonical
//! database (`VACUUM INTO` over the ratified TRUNCATE checkpoint)
//! and the complete T1 journal file — bound by a manifest written
//! LAST, then proven restorable by an ACTUAL recovery in an isolated
//! scratch environment before the set is ever called usable.
//!
//! * **The offline capture boundary is established, not assumed**
//!   (the review corrective): the journal's sidecar lock is
//!   TRY-acquired and held across the ENTIRE capture — a live
//!   session's `T1Journal` holds that lock for its lifetime, so the
//!   acquisition either establishes the boundary mechanically or
//!   refuses (never blocks, never captures under a live session) —
//!   and the canonical head is verified STABLE across the capture
//!   (read before and after; any movement — a writer outside the
//!   journal discipline — refuses the set). A concurrent active
//!   session can never silently produce an allegedly coherent
//!   backup. The boundary covers both artifacts; the caller's
//!   remaining contract is the absence of a raw out-of-discipline
//!   writer between the reads, which the stability verification
//!   catches after the fact). The source is proven BEFORE the
//!   boundary creates anything: the read-only chain validation
//!   precedes the sidecar lock's creation, so a missing or
//!   unreadable source is refused typed with no filesystem effect —
//!   the lock's `create(true)` can never manufacture a zero-byte
//!   alias at a caller's database pathname (the PR-2 stop record's
//!   defect).
//! * **The manifest binds the set** — the complete ratified §6.2
//!   bindings (the review corrective): the canonical head, the
//!   journal's SHA-256, the record count, the campaign id, the last
//!   committed journal transaction, the journal's byte length, the
//!   checkpoint state, and the boundary evidence — written last,
//!   atomically (tmp + fsync + rename). A set without it is refused
//!   as incomplete; one that will not decode is refused as corrupt;
//!   a set whose files do not match it is refused as incoherent (a
//!   tampered file, or a mixed-time pairing of one backup's database
//!   with another's journal). (CA-18) Both journal-hash sites — the
//!   capture's binding computation and the verification's re-hash —
//!   stream the digest through one bounded buffer
//!   ([`engine_persist::journal::hash_journal_file`]): every byte is
//!   read, none materialized (the same SHA-256 and length the
//!   whole-file read produced — the tool's last O(file) resident
//!   allocation, retired).
//! * **Usable only after verification**: [`verify_backup`] re-reads
//!   the manifest, re-validates the captured chain (the actual
//!   canonical-chain validation, read-only), re-hashes the journal,
//!   RE-SCANS it (the last committed transaction and the byte length
//!   must match the binding), and then RESTORES the pair into an
//!   isolated scratch directory and runs the real B4 recovery
//!   ([`SessionCrossing::recover_at`]) over it. A set is never
//!   reported usable before that succeeds. The readback establishes
//!   USABILITY (logical coherence on this machine) — never
//!   durability; that is the tier below.
//! * **The durability tier (CA-20), published precisely:** a
//!   successful `backup_campaign` claims the POWER-LOSS-DURABLE
//!   PUBLICATION of the set — every artifact's bytes are flushed
//!   before the manifest rename (the database capture flushes itself
//!   through `backup_into`; the journal copy flushes through the
//!   same write handle that wrote it; `MANIFEST.tmp` flushes before
//!   the rename — the classic atomic-publish discipline's first
//!   half), and the destination directory entry is flushed AFTER the
//!   rename through the platform's real directory-sync API (Unix:
//!   `fsync` on a directory handle; Windows:
//!   `FlushFileBuffers` on a write handle opened with
//!   `FILE_FLAG_BACKUP_SEMANTICS` — the read-only-handle idiom the
//!   code once swallowed with `let _` measurably fails
//!   access-denied on Windows and never synced anything). On Unix,
//!   the backup's parent directory is also synced to persist the
//!   newly created backup directory entry. A failure
//!   at any of these boundaries is a typed
//!   [`BackupError::Durability`] refusal propagated BEFORE durable
//!   completion is reported — the set is never called complete on an
//!   unproven flush. The honest caveats: the underlying storage must
//!   honor `fsync`/`FlushFileBuffers` (a lying disk voids every
//!   fsync contract, not this one); the SOURCE campaign's own
//!   durability remains the medium's tier (§ the process-crash tier
//!   on Windows), which the backup inherits, never improves; and
//!   the verification's scratch recovery remains the usability
//!   proof it always was. The report carries the tier
//!   ([`BackupReport::durability`]) so no caller has to infer it.
//! * **Never a quiet overwrite**: the backup refuses an existing
//!   output directory; the verification writes only into its
//!   ephemeral scratch; the source campaign receives no write except
//!   the ratified checkpoint that makes the capture clean. A failed
//!   capture leaves its incomplete directory behind as evidence —
//!   never a manifest, so every later verification refuses it.
//! * **Online (concurrent-writer) backup is deferred** (the
//!   ratified §6.2 scope): this tool is offline-only — it refuses
//!   concurrent activity, it never captures through it.
//! * **(PERSIST-02) Bound campaigns back up through their own
//!   identities**: a campaign whose database carries the canonical
//!   journal-root binding (the V2-W F4 write-once binding — the
//!   `open_bound_bootstrap` lineage) has a journal with the
//!   versioned BOUND header, which the legacy scanner refuses. The
//!   capture DETECTS the binding in the captured database (the
//!   chain-verified founding identity plus the installed binding),
//!   scans the captured journal through the identity-checked bound
//!   scanner (`scan_bound_file` — a legacy, foreign, or corrupt
//!   header refuses), and binds the set's provenance in a
//!   VERSION-4 manifest: the founding hash, the stable root
//!   identity, the LOGICAL BOUND ROOT (the binding's normalized
//!   absolute location — the one root ordinary recovery accepts),
//!   the SELECTED GENERATION (the active journal file actually
//!   captured), and the RECOVERY DEPENDENCIES (the prior owned
//!   generation names present at the root at capture). A legacy
//!   (unbound) campaign keeps the version-3 manifest byte-for-byte.
//!   The mandatory scratch verification recovers the bound pair
//!   through the ISOLATED RESOLVER
//!   ([`SessionCrossing::recover_at_isolated`]): the copy's
//!   installed binding must equal the manifest's provenance, the
//!   location equality is suspended for that recovery only, and the
//!   binding is NEVER rewritten (an ordinary recovery at the
//!   scratch path still refuses — the foreign-root guard is
//!   preserved). The explicit restore ([`restore_backup`])
//!   validates the set first and refuses a bound set whose
//!   destination root is not the logical bound root — typed, BEFORE
//!   creating any output: relocating a bound campaign to a new
//!   authoritative root is a REBIND the write-once binding contract
//!   does not support, and it is never silently approximated.
//! * **(PERSIST-02) The portable-set generation policy — prior
//!   owned generations do NOT travel with the set**: the capture
//!   copies exactly ONE journal file, the selected generation (the
//!   active journal the pointer resolves); the stale generations a
//!   rotation retired stay at the source root. The manifest records
//!   their names as the recovery dependencies so an operator knows
//!   what a later reclamation may name: a reclamation plan
//!   published before the capture whose obligations reference those
//!   generations fails closed at a restored copy (the bound
//!   collector's missing-generation refusal — verified evidence,
//!   never a guess). Recovery itself needs only the selected
//!   generation (the rotation re-anchors the survivors into it),
//!   which every bound backup proves through the isolated scratch
//!   restoration before the set is called usable.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use engine_core::sha256::Sha256;
use engine_core::{Decoder, Encoder};
use engine_persist::hash::Hash;
use engine_persist::{
    CanonicalMedium, ChainSummary, MediumError, SqliteMedium, T1Journal, active_journal_path,
};

use crate::app::{AssetError, AssetInventoryScope, AssetKind, referenced_assets_in_captured_db};
use crate::crossing::SessionCrossing;
use crate::store::StoreLocation;

/// The manifest's wire domain (versioned, self-describing).
pub const BACKUP_MANIFEST_DOMAIN: &str = "sektor7/engine-slice/backup-manifest/1";
/// (FA-22) The version-3 manifest's MAXIMUM LEGAL byte length —
/// every wire field at its documented bound. A v3 file longer than
/// this is corrupt by construction (a field over its bound, or data
/// trailing the last field). Published for the batteries that pin
/// the exact boundary (the same standing as the wire domain above);
/// derived arithmetically from the encoder's field order, so it can
/// never drift from the format it describes.
pub const MANIFEST_V3_MAX_BYTES: u64 = manifest_v3_wire_length(MAX_CAMPAIGN_ID, MAX_SOURCE_JOURNAL);
/// (FA-22) The version-4 manifest's MAXIMUM LEGAL byte length — the
/// v3 field set at its bounds plus the bound-provenance section at
/// its bounds (the binding's own location bound, the rotation's own
/// name and count bounds). The largest manifest any version admits:
/// the file-level read bound.
pub const MANIFEST_V4_MAX_BYTES: u64 = MANIFEST_V3_MAX_BYTES
    + 4 // the version-4 bound flag
    + manifest_v4_section_length(
        MAX_BOUND_LOCATION,
        MAX_SELECTED_GENERATION,
        MAX_GENERATION_NAME,
        MAX_DEPENDENCY_GENERATIONS,
    );
/// (FA-11) The version-5 manifest's MAXIMUM LEGAL byte length — the
/// complete prior shape at its bounds (the bound-provenance
/// presence flag, the bound section when present) plus the asset
/// section at its bounds (the count, each reference's identity,
/// kind, and length, and the scope tag). The largest manifest any
/// version admits: the file-level read bound.
pub const MANIFEST_V5_MAX_BYTES: u64 = MANIFEST_V3_MAX_BYTES
    + 4 // the version-5 bound-presence flag
    + manifest_v4_section_length(
        MAX_BOUND_LOCATION,
        MAX_SELECTED_GENERATION,
        MAX_GENERATION_NAME,
        MAX_DEPENDENCY_GENERATIONS,
    )
    + manifest_v5_asset_section_length(MAX_MANIFEST_ASSETS);
/// (FA-15) The manifest FILE bound — the largest legal manifest any
/// version admits (the version is only known AFTER the prefix is
/// read, so the file-level stat bound must admit the largest). The
/// read refuses a longer file at the stat, BEFORE the file is
/// opened or one byte allocated.
pub const MANIFEST_MAX_FILE_BYTES: u64 = MANIFEST_V5_MAX_BYTES;
/// (FA-11) The manifest's wire version for ASSET-BEARING sets: the
/// complete prior field set (the bound-provenance section when the
/// campaign is bound, flagged for presence) plus the asset section
/// — the captured inventory (each reference's identity, pipeline
/// kind, and payload length) and the scope tag the enumeration
/// walked. Version bumps are never interpreted across (D0 §5.1):
/// a version-5 manifest is a distinct shape, never a version-4
/// plus guessing, and the versions below carry the EXPLICIT
/// assets-not-captured semantics (a restore of such a set whose
/// captured database references assets refuses typed
/// `AssetError::Missing`).
const ASSET_MANIFEST_VERSION: u32 = 5;
/// (FA-11) The asset payloads' directory inside a set and inside a
/// restored project root — the asset store's own documented layout
/// (`<project root>/assets/<identity hex>`, one file per identity,
/// the identity the name): the capture copies each payload to
/// `<set>/assets/<identity hex>`, the restore stages and validates
/// each one back at the project root's same form.
const ASSETS_DIR: &str = "assets";
/// (FA-11) The staged-copy suffix inside the set's assets directory
/// (the FA-06 publication discipline: the identity name only ever
/// holds complete verified bytes).
const ASSET_STAGING_SUFFIX: &str = ".staged";
/// (FA-11) The manifest's asset-count wire bound — the scene
/// admission's own derived-asset-union ceiling (`MAX_DOCUMENT_ASSETS`,
/// 2^20 distinct identities per scene revision): the backup refuses
/// an inventory whose deduplicated union exceeds the same ceiling
/// the scene itself admits (fail-closed at capture, documented
/// operational bound; the walk-window union of real projects sits
/// far below it).
const MAX_MANIFEST_ASSETS: u64 = 1 << 20;
/// (FA-11) The per-asset payload byte bound — the asset store's own
/// per-asset bound (`MAX_ASSET_BYTES`, the persistence wire's
/// `MAX_BYTE_LEN`): the capture's stat and stream both refuse an
/// over-bound payload before any allocation proportional to it.
const MAX_ASSET_BYTES: u64 = engine_core::wire::MAX_BYTE_LEN;
/// (FA-11) The streamed asset copy's buffer — one bounded working
/// set for any payload length (the journal hash stream's own
/// standard chunk, not a format rule).
const ASSET_STREAM_CHUNK_BYTES: usize = 64 * 1024;
/// The manifest's wire version for LEGACY (unbound) campaigns —
/// byte-identical to the pre-PERSIST-02 output: a legacy capture's
/// manifest is unchanged, and a version-3 manifest is still decoded
/// as the legacy shape (never silently reinterpreted as bound).
const BACKUP_MANIFEST_VERSION: u32 = 3;
/// (PERSIST-02) The manifest's wire version for BOUND campaigns: the
/// v3 field set plus the bound-provenance section (the founding
/// hash, the stable root identity, the logical bound root, the
/// selected generation, and the recovery dependencies). A version-4
/// manifest exists only for a bound set — the decode requires the
/// section — and a bound capture never writes a v3.
const BOUND_MANIFEST_VERSION: u32 = 4;
const MANIFEST_FILE: &str = "MANIFEST";
const MANIFEST_TMP: &str = "MANIFEST.tmp";
const BACKUP_DB: &str = "store.db";
const BACKUP_JOURNAL: &str = "journal.t1";
/// The campaign-id wire bound — the CANONICAL founding-record
/// contract ([`engine_persist::record::MAX_CAMPAIGN_ID_LEN`]): the
/// manifest carries the chain's own founding campaign identity, so
/// the manifest's bound IS the record's bound (encode never writes
/// what the founding record's decode refuses). The pre-alignment
/// 1,024 cap was the manifest's own drift — a legal 65,536-byte
/// founding encoded into a manifest the manifest's own decode then
/// refused (FA-22: the set captured fine and verified never).
const MAX_CAMPAIGN_ID: u64 = engine_persist::record::MAX_CAMPAIGN_ID_LEN;
/// The source-journal identity's wire bound (a path; generous).
const MAX_SOURCE_JOURNAL: u64 = 4096;
/// (PERSIST-02) The bound-provenance location wire bound — the
/// journal-root binding's OWN canonical bound
/// ([`JournalRootBinding::MAX_LOCATION_BYTES`]): the manifest's
/// logical root IS the installed binding's location descriptor, so
/// the manifest admits exactly what the binding can round-trip (the
/// pre-alignment 4,096 admitted a logical root no binding could
/// ever carry — a descriptor only a hand-crafted manifest could
/// name).
use engine_persist::reclaim::JournalRootBinding;
const MAX_BOUND_LOCATION: u64 = JournalRootBinding::MAX_LOCATION_BYTES;
/// (PERSIST-02) The bound-provenance DEPENDENCY-name wire bound —
/// the rotation's OWN canonical name bound
/// ([`engine_persist::rotation::MAX_GENERATION_NAME_BYTES`]): the
/// manifest's dependency names are the rotation's ownership record's
/// actual generation names, so the manifest admits exactly the names
/// the pointer and the ownership record round-trip (the pre-alignment
/// 256 admitted a name the rotation's own reader refuses).
const MAX_GENERATION_NAME: u64 = engine_persist::rotation::MAX_GENERATION_NAME_BYTES;
/// (PERSIST-02, the review's wire-compat corrective) The
/// SELECTED-generation wire bound — the manifest's own HISTORICAL
/// bound for the field, deliberately NOT narrowed to the rotation's
/// 255: the selected generation is the active journal's FILE NAME
/// (the caller-supplied legacy path pre-rotation, the pointer's
/// rotated name after one), and a filename is NOT bounded by the
/// rotation's generated-name contract — on NTFS a 255-UTF-16-unit
/// name encodes to more than 255 UTF-8 bytes, and manifests written
/// by the pre-alignment tool carry exactly such values (256 bytes
/// decoded then and must decode now — no migration without owner
/// authority). The capture VALIDATES the selected name against this
/// bound before the manifest is written (encode never writes what
/// decode refuses — a journal filename over the manifest's own wire
/// bound refuses the capture typed, before any output).
const MAX_SELECTED_GENERATION: u64 = 256;
/// (PERSIST-02, the review's drift corrective) The
/// recovery-dependency list's wire bound — DERIVED from the
/// rotation's own ownership-record count bound (never a hand copy:
/// the two are one contract).
const MAX_DEPENDENCY_GENERATIONS: u64 = engine_persist::rotation::MAX_JOURNAL_GENERATIONS;
/// The none-sentinel for the last-committed-transaction binding (a
/// journal with no committed transactions): no real content hashes
/// to the zero digest.
const NONE_TX: [u8; 32] = [0u8; 32];

/// (FA-22) The version-3 field set's deterministic wire length —
/// the same field order [`manifest_bytes`] writes, every
/// length-prefixed field at its bound. Pure `const` arithmetic over
/// the documented bounds: the derived maxima can never drift from
/// the encoder's field order.
const fn manifest_v3_wire_length(campaign_id: u64, source_journal: u64) -> u64 {
    // write_str/domain = 8-byte count + bytes; write_u32 = 4;
    // write_bytes(hash) = 8 + Hash::WIDTH; write_u64 = 8.
    8 + BACKUP_MANIFEST_DOMAIN.len() as u64 // the domain tag
        + 4 // the version
        + 2 * (8 + Hash::WIDTH) // the head and journal hashes
        + 8 // the record count
        + (8 + campaign_id) // the campaign id
        + (8 + Hash::WIDTH) // the last-committed-transaction hash
        + 8 // the journal byte length
        + (8 + source_journal) // the source-journal identity
        + 8 // the capture timestamp
        + 3 * 4 // the checkpoint, lock, and stability flags
}

/// (FA-22, the round-trip-corrected form) The version-4
/// bound-provenance SECTION BODY's deterministic wire length at its
/// bounds — the fields [`manifest_bytes`] writes after the section's
/// presence flag (the flag itself is counted at each version's
/// maximum: version 4's `1` flag, version 5's presence word — the
/// review's round-trip proof caught the double count). The selected
/// generation's bound is the manifest's own historical 256 (the
/// active journal's FILE NAME); the dependency names' bound is the
/// rotation's 255.
const fn manifest_v4_section_length(
    logical_root: u64,
    selected_generation: u64,
    dependency_name: u64,
    dependency_count: u64,
) -> u64 {
    2 * (8 + Hash::WIDTH) // the founding and root-identity hashes
        + (8 + logical_root) // the logical bound root
        + (8 + selected_generation) // the selected generation
        + 8 // the dependency count
        + dependency_count * (8 + dependency_name) // the dependency names
}

/// (FA-11) The version-5 asset section's deterministic wire length
/// at its bounds — the count, each reference's identity (a
/// length-prefixed hash), kind, and payload length, and the scope
/// tag (the discriminant plus the walked-revision count).
const fn manifest_v5_asset_section_length(asset_count: u64) -> u64 {
    8 // the asset count
        + asset_count * ((8 + Hash::WIDTH) + 8 + 8) // identity, kind, length
        + 4 + 8 // the scope discriminant and the walked-revision count
}

/// The backup tool's typed failures — fail-closed everywhere: a set
/// is never called usable on a failure path, and no partial state is
/// ever silently promoted.
#[derive(Debug)]
pub enum BackupError {
    /// The output directory already exists — never a quiet
    /// overwrite.
    Layout { detail: String },
    /// The offline capture boundary is not established: a live
    /// session holds the journal's lock, or the canonical head moved
    /// during the capture — a concurrent active session must never
    /// silently produce an allegedly coherent backup.
    Quiescence { detail: String },
    /// The set is incomplete (no manifest — the capture never
    /// completed — or a captured file is absent).
    Incomplete { detail: String },
    /// The manifest will not decode — the binding evidence is
    /// corrupt; nothing is guessed.
    ManifestCorrupt { detail: String },
    /// The set is incoherent: the captured files do not match the
    /// manifest's binding (a tampered file, or a mixed-time pairing
    /// of one backup's database with another's journal).
    Incoherent { detail: String },
    /// (PERSIST-02) A capability the backup tool does not support is
    /// requested — refused TYPED, and BEFORE any output is created
    /// (never a partial artifact that misrepresents what happened).
    /// The named case: restoring a BOUND set to a destination root
    /// other than its logical bound root — a relocation is a REBIND
    /// the write-once journal-root binding contract does not
    /// support (the isolated resolver exists for verification and
    /// read/replay of a copy, never for installing a new
    /// authoritative root).
    Unsupported { detail: String },
    /// The scratch restoration did not recover through the real B4
    /// machinery — the set is not usable, whatever its bindings say.
    Verification { detail: String },
    /// (CA-20) A durability boundary failed: an artifact flush or
    /// the destination-directory sync refused — the set's
    /// power-loss-durable publication could NOT be established, so
    /// durable completion is never reported on top of it. The
    /// `artifact` names which boundary; the `source` is the
    /// platform's own refusal.
    Durability {
        artifact: &'static str,
        source: std::io::Error,
    },
    /// (FA-11) An asset-level failure, carried through the scene
    /// store's own typed vocabulary — the actionable refusal class
    /// for a set's referenced assets: a payload missing from the
    /// set (or from a version-3/4 set that predates asset capture —
    /// `AssetError::Missing` names the first referenced identity),
    /// a payload that does not hash to its recorded identity, or an
    /// over-bound payload.
    Asset(AssetError),
    /// A medium-level failure, carried through.
    Medium(MediumError),
    /// Filesystem I/O during the tool's own file operations.
    Io {
        op: &'static str,
        path: String,
        source: std::io::Error,
    },
}

impl std::fmt::Display for BackupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BackupError::Layout { detail } => {
                write!(f, "the backup layout is unsafe: {detail}")
            }
            BackupError::Quiescence { detail } => {
                write!(
                    f,
                    "the offline capture boundary is not established: {detail}"
                )
            }
            BackupError::Incomplete { detail } => {
                write!(f, "the backup set is incomplete: {detail}")
            }
            BackupError::ManifestCorrupt { detail } => {
                write!(f, "the backup manifest is corrupt: {detail}")
            }
            BackupError::Incoherent { detail } => {
                write!(f, "the backup set is incoherent: {detail}")
            }
            BackupError::Unsupported { detail } => {
                write!(
                    f,
                    "the backup capability is not supported: {detail} — refused before \
                     any output was created"
                )
            }
            BackupError::Verification { detail } => {
                write!(f, "the backup did not verify: {detail}")
            }
            BackupError::Durability { artifact, source } => {
                write!(
                    f,
                    "the backup set's durability could not be established \
                     (the {artifact} flush refused: {source}) — durable \
                     completion is never reported on an unproven flush"
                )
            }
            BackupError::Asset(error) => {
                write!(f, "the backup set's referenced assets failed: {error}")
            }
            BackupError::Medium(error) => write!(f, "medium failure: {error}"),
            BackupError::Io { op, path, source } => {
                write!(f, "backup I/O failure during {op} at {path}: {source}")
            }
        }
    }
}

impl std::error::Error for BackupError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            BackupError::Asset(error) => Some(error),
            BackupError::Medium(error) => Some(error),
            BackupError::Io { source, .. } => Some(source),
            BackupError::Durability { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// What a verified backup established.
#[derive(Debug, Clone)]
pub struct BackupReport {
    /// The completed, verified backup-set directory (the database,
    /// the journal, and the binding manifest).
    pub backup_dir: PathBuf,
    /// The captured chain's validated summary (the source's, proven
    /// identical in the captured database).
    pub summary: ChainSummary,
    /// The captured journal's SHA-256 (the manifest's binding).
    pub journal_sha256: Hash,
    /// (CA-20) The durability tier the completed set established —
    /// the published contract (see the module docs' durability-tier
    /// bullet): what was flushed, in what order, and through which
    /// platform API the manifest rename's directory entry was
    /// flushed. A `backup_campaign` that returns `Ok` has proven
    /// every boundary named there (a failed flush refuses with
    /// [`BackupError::Durability`] before this report exists).
    pub durability: DurabilityTier,
}

/// (CA-20) The durability tier a completed backup set carries: every
/// artifact's bytes flushed before the manifest rename, the rename
/// atomic, and the destination-directory entry flushed after it
/// through the named platform method. On Unix, publication also
/// syncs the backup directory's parent. The `directory_sync` field
/// records WHICH platform arm performed the flush (the
/// per-platform classification the audit asked for — the method is
/// load-bearing evidence, not decoration: the read-only-handle
/// idiom the code once used never synced anything on Windows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DurabilityTier {
    /// All artifacts flushed (the database capture, the journal copy,
    /// the manifest tmp before its rename) AND the destination
    /// directory entry flushed after the rename through
    /// `directory_sync`.
    SyncedAllArtifactsAndDirectory {
        /// The platform arm that performed (and proved) the
        /// destination-directory flush.
        directory_sync: DirectorySyncMethod,
    },
}

/// (CA-20) The platform arm that flushed the destination directory's
/// entry after the manifest rename — each arm is the real
/// directory-sync API of its platform (verified by the lane's probe
/// on this machine: the Windows read-only-handle idiom fails
/// access-denied and syncs nothing; the backup-semantics write
/// handle flushes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectorySyncMethod {
    /// Unix: `fsync` on a read-only directory handle (the `O_RDONLY`
    /// + `fsync` idiom — valid on directories there).
    UnixDirectoryFsync,
    /// Windows: `FlushFileBuffers` on a write handle opened with
    /// `FILE_FLAG_BACKUP_SEMANTICS` (the only std-reachable form
    /// that both opens a directory and accepts the flush).
    WindowsBackupSemanticsFlush,
}

/// (CA-20) The platform's real directory-sync arm — the per-platform
/// classification this file's tier publication rests on.
///
/// Unix opens the directory read-only and `fsync`s it (the standard
/// directory-durability idiom there). Windows opens the directory
/// with write access AND `FILE_FLAG_BACKUP_SEMANTICS` (std's
/// `OpenOptions::custom_flags`) and flushes that handle. The
/// read-only idiom the code once swallowed with `let _` opens but
/// then FAILS the flush with access-denied (probe-measured on this
/// machine: `File::open(dir)` + `sync_all` is `PermissionDenied`,
/// os error 5) — so on Windows it never synced anything, silently.
/// Failures from the correct arm PROPAGATE (see
/// [`classify_durability_failure`]): a directory entry that cannot
/// be proven flushed is never reported as durable completion.
fn sync_directory(dir: &Path) -> Result<DirectorySyncMethod, std::io::Error> {
    #[cfg(unix)]
    {
        let handle = File::open(dir)?;
        handle.sync_all()?;
        Ok(DirectorySyncMethod::UnixDirectoryFsync)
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
        Ok(DirectorySyncMethod::WindowsBackupSemanticsFlush)
    }
}

/// (CA-20) The journal capture: a bounded-buffer copy whose
/// destination handle is flushed before returning — the captured
/// bytes are provably out of the page cache, not merely written
/// (`fs::copy` flushes nothing; a crash after it could lose the
/// journal's tail while the manifest already binds its hash).
fn copy_file_synced(source: &Path, destination: &Path) -> Result<(), std::io::Error> {
    let mut writer = File::create_new(destination)?;
    copy_into_synced(source, &mut writer)
}

fn copy_into_synced(source: &Path, writer: &mut File) -> Result<(), std::io::Error> {
    std::io::copy(&mut File::open(source)?, writer)?;
    writer.sync_all()
}

fn containing_directory(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

/// (CA-20) The classified durability refusal: an artifact-flush or
/// directory-sync failure becomes the typed
/// [`BackupError::Durability`] the caller sees BEFORE durable
/// completion is reported — never a swallowed `let _`, never a
/// success on an unproven flush. The path is folded into the carried
/// I/O error's message (the OS error alone names no file).
fn classify_durability_failure(
    artifact: &'static str,
    path: &Path,
    source: std::io::Error,
) -> BackupError {
    let detailed = std::io::Error::new(source.kind(), format!("{}: {source}", path.display()));
    BackupError::Durability {
        artifact,
        source: detailed,
    }
}

/// The offline capture boundary's journal half (the review
/// corrective): the T1 sidecar lock (`<journal>.lock` — the same
/// construction the journal itself uses), try-acquired — a live
/// session's `T1Journal` holds this lock for its lifetime, so a held
/// lock IS a live session and the backup refuses rather than
/// blocking. Held across the ENTIRE capture (no journal write or
/// rotation can interleave); released before the audit and manifest
/// phases (which touch only the captured files).
struct JournalGuard(File);

impl JournalGuard {
    fn try_acquire(journal_path: &Path) -> Result<Self, BackupError> {
        let mut name = match journal_path.file_name() {
            Some(name) => name.to_os_string(),
            None => {
                return Err(BackupError::Layout {
                    detail: format!(
                        "the journal path {} has no file name",
                        journal_path.display()
                    ),
                });
            }
        };
        name.push(".lock");
        let lock_path = journal_path.with_file_name(name);
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(|e| io_err("open the journal lock", &lock_path, e))?;
        file.try_lock().map_err(|e| BackupError::Quiescence {
            detail: format!(
                "the journal's sidecar lock could not be acquired — a live \
                     session holds it (or the OS refused: {e}); never capture \
                     under a live session",
            ),
        })?;
        Ok(JournalGuard(file))
    }
}

impl Drop for JournalGuard {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// (PERSIST-02) The bound provenance a version-4 manifest carries —
/// the metadata that makes a bound set's restoration explicit: WHO
/// the campaign is (the founding hash and the stable root identity),
/// WHERE its one authoritative root is (the logical bound root —
/// the binding's normalized absolute location), WHICH journal file
/// was captured (the selected generation — the active journal the
/// pointer resolved at capture), and WHAT a later reclamation may
/// need beyond the set (the recovery dependencies — the prior owned
/// generation names present at the root at capture, which do NOT
/// travel with the set; see the module docs' portable-set
/// generation policy).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundSetProvenance {
    /// The campaign's immutable founding identity (the chain's
    /// founding record hash — the identity the bound header and the
    /// installed binding both carry).
    pub founding: Hash,
    /// The stable journal-root identity (nonzero, unchanged across
    /// rotations — derived from the founding and the LOGICAL root's
    /// normalized location).
    pub root_id: Hash,
    /// The logical bound root: the binding's normalized absolute
    /// location descriptor — the ONE root an ordinary recovery
    /// accepts, and the only destination [`restore_backup`] writes
    /// a bound set to.
    pub logical_root: String,
    /// The selected generation: the active journal file's name at
    /// capture (the root itself pre-rotation, or the pointer's
    /// rotated generation name after one).
    pub selected_generation: String,
    /// The recovery dependencies: the prior owned generation names
    /// present at the root at capture (the stale generations a
    /// reclamation plan may reference; they stay at the source — a
    /// restored copy fails closed on a reclamation that needs
    /// them, never guesses).
    pub dependency_generations: Vec<String>,
}

/// The manifest's decoded binding.
struct Manifest {
    head: Hash,
    journal_sha256: Hash,
    records: u64,
    campaign_id: String,
    last_committed_tx: Hash,
    journal_bytes: u64,
    /// The journal actually selected and locked for the capture —
    /// PROVENANCE ONLY (the active journal's identity at capture;
    /// under a future rotation protocol, the post-rotation journal
    /// actually locked): the verification and the scratch
    /// restoration never require the original path — the set is
    /// portable; the field exists so an operator can identify which
    /// journal file a set was captured from.
    source_journal: String,
    /// The capture timestamp (Unix-epoch nanoseconds) — OBSERVATIONAL
    /// METADATA ONLY: when the capturing machine's clock claimed the
    /// capture ran. NEVER authoritative ordering evidence (the chain
    /// head, the journal bindings, and the record counts order the
    /// set) and NEVER durability evidence (the commits and fsyncs
    /// establish durability); a restored or moved set keeps its
    /// original timestamp unchanged.
    captured_at_nanos: u64,
    checkpointed: bool,
    journal_locked: bool,
    head_stable: bool,
    /// (PERSIST-02) The bound provenance — `None` on a legacy
    /// (unbound) version-3 manifest, `Some` on a bound version-4
    /// one. The capture decides: a campaign whose database carries
    /// the canonical journal-root binding is a BOUND set and never
    /// writes a legacy manifest for it (the verification
    /// cross-checks the claim against the captured database — a
    /// manifest contradicting the database is an incoherent set).
    bound: Option<BoundSetProvenance>,
    /// (FA-11) The captured asset inventory — `None` on a
    /// version-3/4 manifest (the EXPLICIT assets-not-captured
    /// semantics: such a set restores its pair only, and a restore
    /// whose captured database references assets refuses typed
    /// `AssetError::Missing` before any output), `Some` on a
    /// version-5 one. The capture decides: a campaign whose
    /// captured database references a non-empty recoverable asset
    /// set is an ASSET-BEARING set and writes version 5 (the
    /// verification re-derives the inventory and cross-checks every
    /// reference and payload).
    assets: Option<AssetSection>,
}

/// (FA-11) The manifest's asset section — the captured inventory
/// and the scope the enumeration walked, the fields a version-5
/// manifest carries after the bound-provenance section.
struct AssetSection {
    /// The inventory's references in their own canonical
    /// (identity, pipeline) order — ascending, deduplicated — each
    /// with the payload's byte length as captured (the independent
    /// cheap check beside the content identity).
    references: Vec<ManifestAsset>,
    /// The scope the enumeration walked (the ratified recoverable
    /// scope for backups: the head plus the bounded retained-undo
    /// window).
    scope: AssetInventoryScope,
}

/// (FA-11) One captured asset reference — the identity the scene
/// records, the pipeline kind naming it, and the payload length the
/// capture verified.
struct ManifestAsset {
    identity: Hash,
    kind: AssetKind,
    length: u64,
}

fn manifest_bytes(manifest: &Manifest) -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.write_str(BACKUP_MANIFEST_DOMAIN);
    // (PERSIST-02, FA-11) The version SELECTS the shape: a legacy
    // (unbound) campaign keeps the version-3 field set
    // byte-for-byte; a bound campaign writes version 4 — the same
    // fields plus the bound-provenance section below; an
    // ASSET-BEARING capture (the enumerated inventory non-empty)
    // writes version 5 — the prior shape with the bound section's
    // PRESENCE flagged, plus the asset section last.
    let version = match (&manifest.bound, &manifest.assets) {
        (None, None) => BACKUP_MANIFEST_VERSION,
        (Some(_), None) => BOUND_MANIFEST_VERSION,
        (_, Some(_)) => ASSET_MANIFEST_VERSION,
    };
    enc.write_u32(version);
    enc.write_bytes(manifest.head.as_bytes());
    enc.write_bytes(manifest.journal_sha256.as_bytes());
    enc.write_u64(manifest.records);
    enc.write_str(&manifest.campaign_id);
    enc.write_bytes(manifest.last_committed_tx.as_bytes());
    enc.write_u64(manifest.journal_bytes);
    enc.write_str(&manifest.source_journal);
    enc.write_u64(manifest.captured_at_nanos);
    enc.write_u32(manifest.checkpointed as u32);
    enc.write_u32(manifest.journal_locked as u32);
    enc.write_u32(manifest.head_stable as u32);
    match (&manifest.bound, version) {
        // The version-5 layout flags the bound section's presence
        // explicitly (a legacy asset-bearing capture carries none).
        (bound, ASSET_MANIFEST_VERSION) => {
            enc.write_u32(bound.is_some() as u32);
            if let Some(bound) = bound {
                encode_bound_section(&mut enc, bound);
            }
        }
        (Some(bound), _) => {
            enc.write_u32(1);
            encode_bound_section(&mut enc, bound);
        }
        (None, _) => {}
    }
    if let Some(assets) = &manifest.assets {
        encode_asset_section(&mut enc, assets);
    }
    enc.into_bytes()
}

/// (PERSIST-02) The bound-provenance section's fields — the shape
/// the version-4 manifest carries after its `1` flag and the
/// version-5 manifest carries after its presence flag.
fn encode_bound_section(enc: &mut Encoder, bound: &BoundSetProvenance) {
    enc.write_bytes(bound.founding.as_bytes());
    enc.write_bytes(bound.root_id.as_bytes());
    enc.write_str(&bound.logical_root);
    enc.write_str(&bound.selected_generation);
    enc.write_u64(bound.dependency_generations.len() as u64);
    for name in &bound.dependency_generations {
        enc.write_str(name);
    }
}

/// (FA-11) The asset section's fields — the inventory's references
/// in their canonical order, each with its payload length, then the
/// scope tag the enumeration walked.
fn encode_asset_section(enc: &mut Encoder, assets: &AssetSection) {
    enc.write_count(assets.references.len());
    for reference in &assets.references {
        enc.write_bytes(reference.identity.as_bytes());
        enc.write_u64(asset_kind_discriminant(reference.kind));
        enc.write_u64(reference.length);
    }
    encode_inventory_scope(enc, assets.scope);
}

/// (FA-11) The inventory scope's wire form — the scene/backup
/// contract's single recoverable scope (HeadAndRetainedUndo, the
/// ratified Option B), its walked-revision count carried beside the
/// discriminant; the discriminant exists so a future scope variant
/// is a wire change, never a silent reinterpretation.
fn encode_inventory_scope(enc: &mut Encoder, scope: AssetInventoryScope) {
    match scope {
        AssetInventoryScope::HeadAndRetainedUndo { revisions_walked } => {
            enc.write_u32(1);
            enc.write_u64(revisions_walked);
        }
    }
}

/// (FA-11) The asset pipeline kind's wire discriminant — the scene's
/// own `AssetKind` discriminant contract (StaticMesh is 0,
/// SkinnedMesh is 1 — the R4-1b skin pipeline's kind). Local
/// and EXHAUSTIVE over the enum: a future admitted kind breaks this
/// match at compile time, so the manifest's form cannot drift from
/// the scene's (a pub export on `AssetKind` is queued with the
/// document lane for the single-source form). The SkinnedMesh arm
/// is the R4-1b skin-admission lane's compile-forced completion —
/// the kind's discriminant rides the manifest unchanged in form,
/// and no backup behavior moves (the existing StaticMesh pins and
/// batteries are byte-untouched). The CookedTexture arm is the
/// overnight B2+B7 envelope lane's compile-forced completion — the
/// same discipline: the discriminant (2) rides the manifest
/// unchanged in form, the asset-inclusive backup/restore treats the
/// envelope as opaque content-addressed bytes (the store's stance),
/// and no backup behavior moves.
fn asset_kind_discriminant(kind: AssetKind) -> u64 {
    match kind {
        AssetKind::StaticMesh => 0,
        AssetKind::SkinnedMesh => 1,
        AssetKind::CookedTexture => 2,
    }
}

/// (FA-11) The decode side — fail-closed on every value the scene's
/// own decoder refuses.
fn asset_kind_from_discriminant(value: u64) -> Option<AssetKind> {
    match value {
        0 => Some(AssetKind::StaticMesh),
        1 => Some(AssetKind::SkinnedMesh),
        2 => Some(AssetKind::CookedTexture),
        _ => None,
    }
}

/// (PERSIST-02, FA-11) The bound-provenance section's decode — the
/// shape the version-4 manifest carries after its `1` flag and the
/// version-5 manifest carries after its presence flag.
fn decode_bound_section(
    dec: &mut Decoder<'_>,
    corrupt: &impl Fn(String) -> BackupError,
) -> Result<BoundSetProvenance, BackupError> {
    let founding = Hash::from_bytes(
        dec.read_bytes(Hash::WIDTH, "backup-bound-founding")
            .map_err(|e| corrupt(e.to_string()))?,
    )
    .ok_or_else(|| corrupt("bound founding width".to_owned()))?;
    let root_id = Hash::from_bytes(
        dec.read_bytes(Hash::WIDTH, "backup-bound-root")
            .map_err(|e| corrupt(e.to_string()))?,
    )
    .ok_or_else(|| corrupt("bound root-identity width".to_owned()))?;
    let logical_root = dec
        .read_str(MAX_BOUND_LOCATION, "backup-bound-root-location")
        .map_err(|e| corrupt(e.to_string()))?
        .to_owned();
    if logical_root.is_empty() {
        return Err(corrupt(
            "the bound logical root is absent — the manifest must name the binding's \
             authoritative location"
                .to_owned(),
        ));
    }
    let selected_generation = dec
        .read_str(MAX_SELECTED_GENERATION, "backup-bound-generation")
        .map_err(|e| corrupt(e.to_string()))?
        .to_owned();
    if selected_generation.is_empty() {
        return Err(corrupt(
            "the bound selected generation is absent — the manifest must name the \
             journal file actually captured"
                .to_owned(),
        ));
    }
    let dependency_count = dec.read_u64().map_err(|e| corrupt(e.to_string()))?;
    if dependency_count > MAX_DEPENDENCY_GENERATIONS {
        return Err(corrupt(format!(
            "the bound dependency-generation count {dependency_count} exceeds the \
             wire bound {MAX_DEPENDENCY_GENERATIONS}"
        )));
    }
    let mut dependency_generations = Vec::with_capacity(dependency_count as usize);
    for _ in 0..dependency_count {
        let name = dec
            .read_str(MAX_GENERATION_NAME, "backup-bound-dependency")
            .map_err(|e| corrupt(e.to_string()))?
            .to_owned();
        if name.is_empty() {
            return Err(corrupt("an empty dependency-generation name".to_owned()));
        }
        dependency_generations.push(name);
    }
    Ok(BoundSetProvenance {
        founding,
        root_id,
        logical_root,
        selected_generation,
        dependency_generations,
    })
}

fn decode_manifest(bytes: &[u8]) -> Result<Manifest, BackupError> {
    let corrupt = |detail: String| BackupError::ManifestCorrupt { detail };
    let mut dec = Decoder::new(bytes);
    dec.read_domain(BACKUP_MANIFEST_DOMAIN)
        .map_err(|e| corrupt(e.to_string()))?;
    let version = dec.read_u32().map_err(|e| corrupt(e.to_string()))?;
    // (PERSIST-02) The version check now ACCEPTS exactly two shapes:
    // the legacy version 3 (an unbound set — the pre-PERSIST-02
    // manifests keep verifying, byte-identically decoded) and the
    // bound version 4 (the v3 field set plus the bound-provenance
    // section read AFTER the v3 fields, exactly where the encoder
    // writes it). Everything else — including the corrective-era v1
    // and v2 — is refused, never silently reinterpreted.
    let bound_versioned = match version {
        BACKUP_MANIFEST_VERSION => false,
        BOUND_MANIFEST_VERSION => true,
        // (FA-11) The version-5 layout carries the bound section
        // behind an explicit PRESENCE flag read after the v3 field
        // set (exactly where the encoder writes it); the flag's
        // value decides below.
        ASSET_MANIFEST_VERSION => false,
        unsupported => {
            return Err(corrupt(format!(
                "unsupported manifest version {unsupported}"
            )));
        }
    };
    let asset_versioned = version == ASSET_MANIFEST_VERSION;
    let head = Hash::from_bytes(
        dec.read_bytes(Hash::WIDTH, "backup-head")
            .map_err(|e| corrupt(e.to_string()))?,
    )
    .ok_or_else(|| corrupt("head width".to_owned()))?;
    let journal_sha256 = Hash::from_bytes(
        dec.read_bytes(Hash::WIDTH, "journal-hash")
            .map_err(|e| corrupt(e.to_string()))?,
    )
    .ok_or_else(|| corrupt("journal hash width".to_owned()))?;
    let records = dec.read_u64().map_err(|e| corrupt(e.to_string()))?;
    let campaign_id = dec
        .read_str(MAX_CAMPAIGN_ID, "backup-campaign")
        .map_err(|e| corrupt(e.to_string()))?
        .to_owned();
    let last_committed_tx = Hash::from_bytes(
        dec.read_bytes(Hash::WIDTH, "backup-last-committed")
            .map_err(|e| corrupt(e.to_string()))?,
    )
    .ok_or_else(|| corrupt("last-committed width".to_owned()))?;
    let journal_bytes = dec.read_u64().map_err(|e| corrupt(e.to_string()))?;
    // The source-journal identity (the final review's contract): the
    // provenance of the journal actually locked for the capture —
    // present and bounded, never a restoration requirement.
    let source_journal = dec
        .read_str(MAX_SOURCE_JOURNAL, "backup-source-journal")
        .map_err(|e| corrupt(e.to_string()))?
        .to_owned();
    if source_journal.is_empty() {
        return Err(corrupt(
            "the source-journal identity is absent — the manifest must \
             name the journal actually locked for the capture"
                .to_owned(),
        ));
    }
    // The capture timestamp (observational — never ordering or
    // durability evidence; any value decodes).
    let captured_at_nanos = dec.read_u64().map_err(|e| corrupt(e.to_string()))?;
    let checkpointed = dec.read_u32().map_err(|e| corrupt(e.to_string()))? != 0;
    let journal_locked = dec.read_u32().map_err(|e| corrupt(e.to_string()))? != 0;
    let head_stable = dec.read_u32().map_err(|e| corrupt(e.to_string()))? != 0;
    // (PERSIST-02) The bound-provenance section — present on a
    // version-4 manifest only, read AFTER the v3 field set exactly
    // where the encoder writes it.
    // (FA-11) The version-5 layout carries the bound section behind
    // an explicit PRESENCE flag (a legacy asset-bearing capture has
    // no bound provenance) — read after the v3 field set, exactly
    // where the encoder writes it.
    let bound = if asset_versioned {
        match dec.read_u32().map_err(|e| corrupt(e.to_string()))? {
            0 => None,
            1 => Some(decode_bound_section(&mut dec, &corrupt)?),
            other => {
                return Err(corrupt(format!(
                    "the version-5 manifest's bound-presence flag is {other}"
                )));
            }
        }
    } else if bound_versioned {
        // A version-4 manifest is a BOUND set's: the flag must be
        // present and set (a v4 was never written for a legacy
        // campaign, so a clear flag is a corrupt hand-craft). The
        // version-5 layout consumed its own presence flag above.
        let flag = dec.read_u32().map_err(|e| corrupt(e.to_string()))?;
        if flag != 1 {
            return Err(corrupt(format!(
                "the version-4 manifest's bound flag is {flag} — the bound-provenance \
                 section is absent or malformed"
            )));
        }
        Some(decode_bound_section(&mut dec, &corrupt)?)
    } else {
        None
    };
    // (FA-11) The asset section — present on a version-5 manifest
    // only, read after the bound-provenance section exactly where
    // the encoder writes it. The per-entry bounds (the count at the
    // scene's own union ceiling, the payload length at the asset
    // store's own per-asset bound, the kind at the scene's own
    // discriminant) are checked before any allocation may trust
    // them.
    let assets = if asset_versioned {
        let count = dec
            .read_count(MAX_MANIFEST_ASSETS, "backup-assets", "count")
            .map_err(|e| corrupt(e.to_string()))?;
        let mut references = Vec::with_capacity(count as usize);
        let mut previous: Option<Hash> = None;
        for _ in 0..count {
            let identity = Hash::from_bytes(
                dec.read_bytes(Hash::WIDTH, "backup-asset-identity")
                    .map_err(|e| corrupt(e.to_string()))?,
            )
            .ok_or_else(|| corrupt("asset identity width".to_owned()))?;
            // The inventory's own canonical order — ascending by
            // identity, deduplicated (the derived table's total
            // order): a manifest out of order or duplicating is a
            // corrupt hand-craft.
            if previous.is_some_and(|previous| previous >= identity) {
                return Err(corrupt(
                    "the manifest's asset references are not in ascending deduplicated \
                     order"
                        .to_owned(),
                ));
            }
            previous = Some(identity);
            let kind =
                asset_kind_from_discriminant(dec.read_u64().map_err(|e| corrupt(e.to_string()))?)
                    .ok_or_else(|| corrupt("unsupported asset kind in the manifest".to_owned()))?;
            let length = dec.read_u64().map_err(|e| corrupt(e.to_string()))?;
            if length > MAX_ASSET_BYTES {
                return Err(corrupt(format!(
                    "an asset payload length {length} exceeds the asset store's own \
                     bound {MAX_ASSET_BYTES}"
                )));
            }
            references.push(ManifestAsset {
                identity,
                kind,
                length,
            });
        }
        let scope = decode_inventory_scope(&mut dec)?;
        Some(AssetSection { references, scope })
    } else {
        None
    };
    dec.finish().map_err(|e| corrupt(e.to_string()))?;
    Ok(Manifest {
        head,
        journal_sha256,
        records,
        campaign_id,
        last_committed_tx,
        journal_bytes,
        source_journal,
        captured_at_nanos,
        checkpointed,
        journal_locked,
        head_stable,
        bound,
        assets,
    })
}

/// (FA-11) The inventory scope's wire decode — the discriminant and
/// the walked-revision count; every value but the contract's single
/// scope refuses.
fn decode_inventory_scope(dec: &mut Decoder<'_>) -> Result<AssetInventoryScope, BackupError> {
    let corrupt = |detail: String| BackupError::ManifestCorrupt { detail };
    match dec.read_u32().map_err(|e| corrupt(e.to_string()))? {
        1 => Ok(AssetInventoryScope::HeadAndRetainedUndo {
            revisions_walked: dec.read_u64().map_err(|e| corrupt(e.to_string()))?,
        }),
        other => Err(corrupt(format!(
            "unsupported asset inventory scope discriminant {other}"
        ))),
    }
}

/// The none-sentinel for the last-committed-transaction binding.
fn none_tx() -> Hash {
    Hash::from_bytes(&NONE_TX).expect("the zero digest decodes")
}

/// (PERSIST-02) The canonical binding discovered in a captured
/// database: the chain-verified founding identity plus the installed
/// journal-root binding — `None` on a legacy (unbound) campaign.
/// This is the DETECTION the audit prescribes: the database, not the
/// journal's bytes, decides which scanner and which recovery
/// posture the set uses (a bound journal's header is
/// identity-checked against exactly these values).
struct DetectedBinding {
    founding: Hash,
    root_id: Hash,
    /// The binding's normalized absolute location — the LOGICAL root.
    location: String,
}

/// (PERSIST-02) Detect the canonical journal-root binding in a
/// database (read-only): the founding identity from the chain, then
/// the installed binding under its deterministic key. A database
/// with no binding is a legacy campaign — the ordinary scanner and
/// the ordinary recovery. A medium failure is carried typed.
fn detect_bound_binding(db: &Path) -> Result<Option<DetectedBinding>, BackupError> {
    let mut medium = SqliteMedium::open_read_only(db).map_err(BackupError::Medium)?;
    let founding = engine_persist::reclaim::founding_identity_medium(&mut medium)
        .map_err(BackupError::Medium)?;
    match engine_persist::reclaim::find_installed_journal_root_binding(&mut medium, &founding)
        .map_err(BackupError::Medium)?
    {
        Some((_id, binding)) => Ok(Some(DetectedBinding {
            founding: binding.founding,
            root_id: binding.root_id,
            location: binding.location,
        })),
        None => Ok(None),
    }
}

/// The journal's last committed transaction, scanned from the
/// CAPTURED copy (the none sentinel when the journal holds none).
/// (PERSIST-02) The scanner is SELECTED by the detected binding: a
/// legacy journal through the ordinary scan (the legacy header); a
/// bound journal through the identity-checked bound scanner — the
/// founding hash and root identity verified against the header, a
/// legacy, foreign, or corrupt header refusing typed (the red
/// witness this replaces: the legacy scanner's domain-tag mismatch
/// on a valid bound journal).
fn scan_last_committed(
    journal: &Path,
    binding: Option<&DetectedBinding>,
) -> Result<Hash, BackupError> {
    let scan = match binding {
        None => T1Journal::scan_file(journal),
        Some(detected) => {
            engine_persist::journal::scan_bound_file(journal, &detected.founding, &detected.root_id)
        }
    }
    .map_err(|e| BackupError::Incoherent {
        detail: format!("the journal does not parse: {e}"),
    })?;
    Ok(scan
        .committed
        .last()
        .map(|transaction| transaction.id.0)
        .unwrap_or_else(none_tx))
}

/// §6.2's backup: capture the closed campaign's complete durable
/// state into a FRESH output directory, bound by the manifest
/// written last, and prove it restorable — the isolated scratch
/// recovery runs before this returns, so `Ok` means usable. The
/// offline boundary is established mechanically (the journal lock)
/// and verified (the head stability); a concurrent active session
/// refuses the backup, never a silent capture.
pub fn backup_campaign(
    db_path: &Path,
    journal_path: &Path,
    output_dir: &Path,
) -> Result<BackupReport, BackupError> {
    // Never a quiet overwrite: a fresh directory only.
    if output_dir.exists() {
        return Err(BackupError::Layout {
            detail: format!(
                "the output directory {} already exists — refusing to overwrite it",
                output_dir.display()
            ),
        });
    }
    // (0) THE OFFLINE CAPTURE BOUNDARY (the review corrective): the
    // journal's sidecar lock, try-acquired and held across the
    // ENTIRE capture — a live session's T1Journal holds it for its
    // lifetime, so the acquisition either establishes the boundary
    // mechanically or refuses (never blocks, never captures under a
    // live session). THE active-journal resolution (PP-B3): the
    // rotation's pointer beside the legacy path names the rotated
    // journal — the boundary, the captured bytes, and the manifest's
    // source-journal provenance all bind THE ACTIVE journal; a
    // missing pointer resolves the legacy itself (the pre-rotation
    // compatibility: every existing campaign backs up identically).
    // (PERSIST-02) The CAMPAIGN ROOT — the caller-supplied root the
    // rotation's pointer, the generations ownership record, and the
    // binding's logical root all live beside; captured here BEFORE
    // the active-journal shadow below (the bound provenance's
    // dependency-generation listing reads the root's ownership
    // record).
    let campaign_root: PathBuf = journal_path.to_path_buf();
    let journal_path =
        &active_journal_path(journal_path).map_err(|error| BackupError::Incoherent {
            detail: format!("the active-journal pointer does not resolve: {error}"),
        })?;
    // (1) THE SOURCE VALIDATES BEFORE THE BOUNDARY CREATES ANYTHING
    // (the PR-2 stop record's fix): the read-only open and the actual
    // chain validation run BEFORE the journal's sidecar lock exists,
    // so a missing or unreadable source is refused typed at the
    // read-only open with NO filesystem effect — the guard's
    // `create(true)` can never manufacture the caller's database
    // pathname as a zero-byte lock alias (the archived Windows probe:
    // db `campaign.t1.lock`, journal `campaign.t1`, fresh directory —
    // the guard produced the zero-byte "database" the open then read;
    // pure ordering, no concurrency required). The boundary's order
    // is otherwise unchanged: a VALID campaign's held lock still
    // refuses typed below, and the capture still runs entirely under
    // the guard.
    let summary = SqliteMedium::open_read_only(db_path)
        .and_then(|mut audit| audit.validate())
        .map_err(BackupError::Medium)?;
    let journal_guard = JournalGuard::try_acquire(journal_path)?;
    let mut source = SqliteMedium::open_existing(db_path).map_err(BackupError::Medium)?;
    fs::create_dir(output_dir).map_err(|e| io_err("create the backup directory", output_dir, e))?;
    // (2) THE CAPTURE with the head-stability verification (the
    // canonical-write half of the boundary): the head is read before
    // and after the capture, and any movement — a writer outside the
    // journal discipline — refuses the set as not quiescent. The
    // capture itself is `VACUUM INTO` over the TRUNCATE checkpoint
    // (the quiescent fold of the WAL into the main file; a live
    // writer mid-transaction contends the checkpoint — the typed
    // refusal, never a silent capture).
    let head_before = source.head().map_err(BackupError::Medium)?;
    let backup_db = output_dir.join(BACKUP_DB);
    source
        .backup_into(&backup_db)
        .map_err(BackupError::Medium)?;
    // (CA-20) The database capture's flush is backup_into's own
    // contract (the pages SQLite wrote are flushed before it
    // returns) — recorded here for the tier's artifact inventory.
    let head_after = source.head().map_err(BackupError::Medium)?;
    if head_before != head_after {
        let before = head_before
            .map(|hash| hash.to_string())
            .unwrap_or_else(|| "unfounded".to_owned());
        let after = head_after
            .map(|hash| hash.to_string())
            .unwrap_or_else(|| "unfounded".to_owned());
        return Err(BackupError::Quiescence {
            detail: format!(
                "the canonical head moved during the capture (before {before}, \
                 after {after}) — a concurrent writer is active; never capture a \
                 moving campaign",
            ),
        });
    }
    drop(source);
    // (3) The complete journal file, copied under the held lock (the
    // lock sidecar is ephemeral coordination, recreated on open —
    // never campaign data).
    if !journal_path.is_file() {
        return Err(BackupError::Incomplete {
            detail: format!(
                "the journal {} is absent — a campaign backup requires the pair",
                journal_path.display()
            ),
        });
    }
    let backup_journal = output_dir.join(BACKUP_JOURNAL);
    // (CA-20) The journal capture flushes through the same write
    // handle that copied it (`fs::copy` flushes nothing — a crash
    // after it could lose the tail while the manifest already binds
    // the hash); the failure is the classified durability refusal,
    // never a swallowed `let _`. The refusal names the copy's
    // DESTINATION — the artifact being written and flushed.
    copy_file_synced(journal_path, &backup_journal)
        .map_err(|e| classify_durability_failure("journal-copy flush", &backup_journal, e))?;
    // The boundary's work is done — release the journal lock before
    // the audit, manifest, and verification phases (they touch only
    // the captured files).
    drop(journal_guard);
    // (4) The captured set's own coherence: the database validates to
    // the source's chain; the journal hash binds. (CA-18) The hash
    // and the byte length stream through one bounded buffer — every
    // byte read, never materialized (the digest is over the complete
    // file; the whole-file Vec was this tool's last O(file) resident).
    let (journal_sha256, journal_bytes) =
        engine_persist::journal::hash_journal_file(&backup_journal).map_err(|error| {
            BackupError::Incoherent {
                detail: error.to_string(),
            }
        })?;
    let mut audit = SqliteMedium::open_read_only(&backup_db).map_err(BackupError::Medium)?;
    let captured = audit.validate().map_err(BackupError::Medium)?;
    drop(audit);
    if captured != summary {
        return Err(BackupError::Incoherent {
            detail: "the captured database does not validate to the source chain".to_owned(),
        });
    }
    // (PERSIST-02) THE BOUND DETECTION — in the CAPTURED database
    // (the audit's prescription): the canonical journal-root
    // binding, chain-verified, decides the set's shape. A bound
    // campaign's journal carries the versioned bound header, so the
    // scanner below is the identity-checked bound form and the
    // manifest carries the bound provenance (version 4); a legacy
    // campaign's capture is byte-identical to the pre-PERSIST-02
    // output (version 3, the ordinary scanner).
    let detected = detect_bound_binding(&backup_db)?;
    let bound = detected.as_ref().map(|detected| {
        // The SELECTED GENERATION: the active journal file actually
        // captured (the root itself pre-rotation; the pointer's
        // generation name after one).
        let selected_generation = journal_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned();
        // THE RECOVERY DEPENDENCIES (the portable-set generation
        // policy — see the module docs): the prior owned generation
        // names at the root at capture, EXCLUDING the selected
        // generation. They do NOT travel with the set; the manifest
        // records them so an operator knows what a later reclamation
        // may name (a restored copy fails closed on a reclamation
        // that needs them — never guesses).
        let dependencies = engine_persist::rotation::read_journal_generations(&campaign_root)
            .map_err(|error| BackupError::Incoherent {
                detail: format!(
                    "the campaign root's generation ownership record does not read: {error}"
                ),
            })
            .map(|mut names| {
                names.retain(|name| name != &selected_generation);
                names.sort();
                names
            });
        dependencies.map(|dependency_generations| BoundSetProvenance {
            founding: detected.founding,
            root_id: detected.root_id,
            logical_root: detected.location.clone(),
            selected_generation,
            dependency_generations,
        })
    });
    let bound = bound.transpose()?;
    // (FA-11) THE ASSET-INCLUSIVE CAPTURE: the recoverable asset
    // set enumerates from the CAPTURED database itself —
    // `referenced_assets_in_captured_db`, the ratified
    // HeadAndRetainedUndo scope — so the inventory binds to the
    // captured revision with no TOCTOU against the live store; each
    // payload then stream-copies from the campaign's
    // content-addressed asset store (immutable once published)
    // through one bounded buffer, verified on every byte (the
    // SHA-256 over the complete canonical bytes, and the length).
    // An empty inventory keeps the prior manifest shape (a set with
    // nothing to carry is provably complete as the pair); a
    // non-empty one is an ASSET-BEARING set and writes version 5.
    let assets = capture_assets(&backup_db, db_path, output_dir)?;
    // (5) The manifest LAST, atomically — its presence is what marks
    // the set complete — carrying the complete ratified §6.2
    // bindings: the head, the journal hash, the records, the campaign
    // id, the last committed transaction, the journal length, the
    // SOURCE-JOURNAL IDENTITY (the journal actually selected and
    // locked — provenance, never a restoration requirement), the
    // CAPTURE TIMESTAMP (observational, never ordering or durability
    // evidence), the checkpoint state, and the boundary evidence.
    let captured_at_nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| io_err("clock", journal_path, std::io::Error::other(e)))?
        .as_nanos() as u64;
    // (BLOCKER 2, the wire-compat corrective; the re-review's
    // legacy-regression fix) THE SELECTED GENERATION'S OWN BOUND —
    // BOUND campaigns only: the selected generation is the manifest
    // field a BOUND set's version-4/5 provenance carries, so the
    // capture validates the active journal's file name against the
    // manifest's historical wire bound exactly when the manifest
    // will carry it (encode never writes what decode refuses). A
    // LEGACY campaign's version-3 manifest carries no selected
    // generation — its journal's file name is not manifest data,
    // and any length the platform holds captures (the non-ASCII
    // legacy round-trip is the battery's witness).
    if bound.as_ref().is_some()
        && let Some(selected) = journal_path
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|selected| selected.len() as u64 > MAX_SELECTED_GENERATION)
    {
        return Err(BackupError::Layout {
            detail: format!(
                "the active journal's file name is {} bytes — over the \
                 manifest's {MAX_SELECTED_GENERATION}-byte selected-generation wire \
                 bound (rename the journal, or rotate it, before capturing)",
                selected.len()
            ),
        });
    }
    // (SHOULD-FIX 4) THE SOURCE-JOURNAL PROVENANCE'S OWN BOUND: the
    // lossy spelling of the journal's native path must fit the
    // manifest's wire bound BEFORE the manifest is written — the
    // unbounded encode could write a provenance field its own
    // decoder refused (a deep or non-UTF-8 native path whose lossy
    // form exceeds the bound). Refused typed, before the manifest
    // exists; the captured artifacts stand as the incomplete-set
    // evidence the existing discipline prescribes.
    let source_journal = journal_path.to_string_lossy().to_string();
    if source_journal.len() as u64 > MAX_SOURCE_JOURNAL {
        return Err(BackupError::Layout {
            detail: format!(
                "the journal's path spells to {} bytes — over the \
                 manifest's {MAX_SOURCE_JOURNAL}-byte source-journal provenance bound \
                 (the identity is provenance, never a restoration requirement; \
                 capture from a shorter path)",
                source_journal.len()
            ),
        });
    }
    let manifest = Manifest {
        head: summary.head,
        journal_sha256,
        records: summary.records,
        campaign_id: summary.campaign_id.clone(),
        // (PERSIST-02) The scanner selected by the detected binding:
        // the identity-checked bound scan on a bound journal, the
        // ordinary legacy scan otherwise.
        last_committed_tx: scan_last_committed(&backup_journal, detected.as_ref())?,
        journal_bytes,
        source_journal,
        captured_at_nanos,
        checkpointed: true,
        journal_locked: true,
        head_stable: true,
        bound,
        assets,
    };
    let directory_sync = write_manifest(output_dir, &manifest)?;
    // (6) Usable only after the verification: the isolated scratch
    // restoration and the real B4 recovery.
    verify_backup(output_dir)?;
    Ok(BackupReport {
        backup_dir: output_dir.to_path_buf(),
        summary,
        journal_sha256,
        // (CA-20) The published tier: every artifact flushed before
        // the manifest rename, the directory entry flushed after it
        // through the named platform arm — a completed set carries
        // its proof, a failed one never reaches this construction.
        durability: DurabilityTier::SyncedAllArtifactsAndDirectory { directory_sync },
    })
}

/// The monotonic scratch-claim counter — the collision-progress
/// guarantee underpinning [`verify_backup`]'s isolated restoration
/// scratch: every claim attempt (first or retry) draws a strictly
/// increasing process-local value, so a repeating system clock can
/// never regenerate a name.
static SCRATCH_CLAIM_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Test-only (the deterministic forced-collision arm): the calling
/// thread's NEXT scratch claim uses the fixed name below instead of
/// its own — a directory the test pre-creates at that name forces a
/// genuine `AlreadyExists`, proving the bounded retry
/// deterministically rather than through a timing-dependent natural
/// collision. Thread-local and one-shot: no parallel verification in
/// the same process can steal or observe the arm.
#[doc(hidden)]
pub fn test_force_next_scratch_collision() {
    FORCED_SCRATCH_COLLISION.with(|armed| armed.set(true));
}

/// The fixed name the forced-collision arm uses (test-only).
#[doc(hidden)]
pub const FORCED_SCRATCH_NAME: &str = "s7-pp-b1-backup-verify-collision-forced";

// (NOTE 6, the review's injected-sync integration leg) Test-only
// (the forced-collision arm's own thread-local, one-shot shape):
// when armed, the calling thread's NEXT restore's
// destination-directory publication fails with a real I/O refusal
// — the deterministic seam that drives the PUBLIC
// `restore_backup` path's accounted-cleanup discipline end to
// end (every file the attempt created is removed, the refusal is
// the typed durability classification, the source set stands).
// Thread-local and one-shot: no parallel restore in the same
// process can steal or observe the arm; engine code never arms it.
thread_local! {
    static FAIL_NEXT_RESTORE_SYNC: std::cell::Cell<bool> = const {
        std::cell::Cell::new(false)
    };
}

/// Arms the calling thread's next restore's destination-sync failure
/// (test-only; see [`FAIL_NEXT_RESTORE_SYNC`]).
#[doc(hidden)]
pub fn test_fail_next_restore_sync() {
    FAIL_NEXT_RESTORE_SYNC.with(|armed| armed.set(true));
}

// (SF 1's verified-witness seam) Test-only (the destination-sync
// seam's own thread-local one-shot shape): when armed, the calling
// thread's NEXT asset-publication RENAME in a restore fails with a
// real I/O refusal — the deterministic injection that proves the
// staged payload is removed before the refusal escapes. Engine
// code never arms it.
thread_local! {
    static FAIL_NEXT_ASSET_RENAME: std::cell::Cell<bool> = const {
        std::cell::Cell::new(false)
    };
}

/// Arms the calling thread's next restore asset-rename failure
/// (test-only; see [`FAIL_NEXT_ASSET_RENAME`]).
#[doc(hidden)]
pub fn test_fail_next_asset_rename() {
    FAIL_NEXT_ASSET_RENAME.with(|armed| armed.set(true));
}

thread_local! {
    static FORCED_SCRATCH_COLLISION: std::cell::Cell<bool> = const {
        std::cell::Cell::new(false)
    };
}

/// (FA-15) The bounded manifest read — the metadata-first refusal
/// and the capped stream, the [`engine_persist::journal`] reader's
/// own discipline at the manifest's derived bound: the stat refuses
/// an over-bound file BEFORE it is opened (a very large sparse
/// MANIFEST never allocates — the retired `fs::read` read whatever
/// the file held), the open reserves exactly the stat length
/// (already ≤ the bound), the opened stream itself is capped at
/// the bound, and a file that GREW past the bound between the stat
/// and the read is caught by the one-byte probe — the same typed
/// refusal the stat produces. The bound is
/// [`MANIFEST_MAX_FILE_BYTES`] (the largest manifest any version
/// admits; the version is only known after the prefix decodes).
fn read_manifest_bytes(manifest_path: &Path) -> Result<Vec<u8>, BackupError> {
    let oversize = |observed: u64| BackupError::ManifestCorrupt {
        detail: format!(
            "the manifest at {} is {observed} bytes — over the \
             {MANIFEST_MAX_FILE_BYTES}-byte maximum any manifest version admits (a \
             tampered, truncated, or foreign file)",
            manifest_path.display()
        ),
    };
    let metadata =
        fs::metadata(manifest_path).map_err(|e| io_err("stat the manifest", manifest_path, e))?;
    if metadata.len() > MANIFEST_MAX_FILE_BYTES {
        return Err(oversize(metadata.len()));
    }
    let read = |e: std::io::Error| io_err("read the manifest", manifest_path, e);
    let mut file = File::open(manifest_path).map_err(read)?;
    let mut bytes = Vec::new();
    let capacity = usize::try_from(metadata.len())
        .map_err(|_| read(std::io::Error::from(std::io::ErrorKind::OutOfMemory)))?;
    bytes
        .try_reserve_exact(capacity)
        .map_err(|_| read(std::io::Error::from(std::io::ErrorKind::OutOfMemory)))?;
    (&mut file)
        .take(MANIFEST_MAX_FILE_BYTES)
        .read_to_end(&mut bytes)
        .map_err(read)?;
    // THE GROWTH PROBE: the stream stopped at the bound — a file
    // holding even one more byte (it grew past its stat) refuses
    // with the stat's own typed oversize, never by over-reading.
    if bytes.len() as u64 == MANIFEST_MAX_FILE_BYTES && file.read(&mut [0]).map_err(read)? != 0 {
        return Err(oversize(MANIFEST_MAX_FILE_BYTES + 1));
    }
    Ok(bytes)
}

/// (FA-11) The asset-inclusive capture: enumerate the recoverable
/// inventory from the CAPTURED database (binding to the captured
/// revision, no TOCTOU with the live store), then stream-copy each
/// payload from the campaign root's content-addressed asset store
/// into `<set>/assets/<identity hex>` — staged, flushed, VERIFIED
/// (length and content identity), then published by rename (the
/// FA-06 discipline: the identity name only ever holds complete
/// verified bytes) — and sync the assets directory so every payload
/// is durable before the manifest that binds them. An enumeration
/// the captured database cannot yield refuses the capture (the set
/// can never be proven asset-complete); a missing, corrupt, or
/// over-bound payload refuses typed through the asset store's own
/// vocabulary.
fn capture_assets(
    captured_db: &Path,
    live_db: &Path,
    output_dir: &Path,
) -> Result<Option<AssetSection>, BackupError> {
    let inventory = referenced_assets_in_captured_db(captured_db).map_err(|detail| {
        BackupError::Incoherent {
            detail: format!(
                "the captured database's referenced-asset inventory does not read: {detail}"
            ),
        }
    })?;
    // The inventory binds to the captured chain's head — the same
    // head the manifest records (the coherence cross-check below).
    if inventory.references.is_empty() {
        return Ok(None);
    }
    if inventory.references.len() as u64 > MAX_MANIFEST_ASSETS {
        return Err(BackupError::Incoherent {
            detail: format!(
                "the referenced-asset inventory holds {} references — over the \
                 scene admission's own derived-union ceiling {MAX_MANIFEST_ASSETS}",
                inventory.references.len()
            ),
        });
    }
    let campaign_root = live_db.parent().unwrap_or_else(|| Path::new("."));
    let assets_dir = output_dir.join(ASSETS_DIR);
    fs::create_dir(&assets_dir)
        .map_err(|e| io_err("create the set's assets directory", &assets_dir, e))?;
    let mut references = Vec::with_capacity(inventory.references.len());
    for reference in &inventory.references {
        let identity = reference.hash;
        let source = campaign_root.join(ASSETS_DIR).join(identity.hex());
        let staged = assets_dir.join(format!("{}{ASSET_STAGING_SUFFIX}", identity.hex()));
        let published = assets_dir.join(identity.hex());
        let length = stream_copy_asset(&source, &staged, &identity)?;
        let publish = fs::rename(&staged, &published);
        if publish.is_err() {
            // (SF 1) The staged payload never survives a failed
            // publication — the attempt's own artifact, removed
            // before the refusal escapes.
            let _ = fs::remove_file(&staged);
        }
        publish.map_err(|e| io_err("publish the captured asset", &published, e))?;
        references.push(ManifestAsset {
            identity,
            kind: reference.kind,
            length,
        });
    }
    // Every payload is durable before the manifest that binds them
    // (the artifacts-before-manifest ordering; the manifest's own
    // sync below then flushes the set directory's entry for the
    // assets directory itself).
    sync_directory(&assets_dir).map_err(|e| {
        classify_durability_failure("captured assets-directory sync", &assets_dir, e)
    })?;
    Ok(Some(AssetSection {
        references,
        scope: inventory.scope,
    }))
}

/// (FA-11) The streamed asset copy — one bounded buffer for any
/// payload length: the source's stat refuses an over-bound payload
/// BEFORE the file is opened, the stream is capped at the bound
/// with the one-byte growth probe, every byte read is digested AND
/// written, the destination flushes, and the complete copy must
/// hash to the identity the scene recorded (a truncated, growing,
/// or substituted source refuses before publication; a failed copy removes
/// only the staged file it created).
fn stream_copy_asset(source: &Path, staged: &Path, identity: &Hash) -> Result<u64, BackupError> {
    let asset_error = |error: AssetError| BackupError::Asset(error);
    let metadata = fs::metadata(source).map_err(|e| {
        asset_error(match e.kind() {
            std::io::ErrorKind::NotFound => AssetError::Missing { hash: *identity },
            _ => AssetError::Io {
                op: "stat the asset",
                path: source.display().to_string(),
                source: e,
            },
        })
    })?;
    if metadata.len() > MAX_ASSET_BYTES {
        return Err(asset_error(AssetError::Oversize {
            hash: *identity,
            len: metadata.len(),
            max: MAX_ASSET_BYTES,
        }));
    }
    let reader = File::open(source).map_err(|source_error| {
        asset_error(AssetError::Io {
            op: "read the asset",
            path: source.display().to_string(),
            source: source_error,
        })
    })?;
    let mut writer = File::create_new(staged).map_err(|source| {
        asset_error(AssetError::Io {
            op: "stage the captured asset",
            path: staged.display().to_string(),
            source,
        })
    })?;
    // Only a successful exclusive create gives this attempt a file to clean up.
    let failure = |error: AssetError| -> BackupError {
        let _ = fs::remove_file(staged);
        BackupError::Asset(error)
    };
    let mut digest = Sha256::new();
    let mut buffer = [0u8; ASSET_STREAM_CHUNK_BYTES];
    // The budget mirrors the stat bound, plus one byte so an
    // over-bound growth surfaces as the typed refusal rather than a
    // silently truncated copy.
    let mut reader = reader.take(MAX_ASSET_BYTES + 1);
    let mut copied: u64 = 0;
    loop {
        let read = reader.read(&mut buffer).map_err(|e| {
            failure(AssetError::Io {
                op: "read the asset",
                path: source.display().to_string(),
                source: e,
            })
        })?;
        if read == 0 {
            break;
        }
        copied += read as u64;
        if copied > MAX_ASSET_BYTES {
            let _ = fs::remove_file(staged);
            return Err(asset_error(AssetError::Oversize {
                hash: *identity,
                len: copied,
                max: MAX_ASSET_BYTES,
            }));
        }
        digest.update(&buffer[..read]);
        writer.write_all(&buffer[..read]).map_err(|e| {
            failure(AssetError::Io {
                op: "write the staged asset",
                path: staged.display().to_string(),
                source: e,
            })
        })?;
    }
    let flush_failure = |e: std::io::Error| -> BackupError {
        let _ = fs::remove_file(staged);
        classify_durability_failure("captured asset flush", staged, e)
    };
    writer.sync_all().map_err(flush_failure)?;
    let observed = Hash::from_bytes(digest.finish().as_slice())
        .expect("the sha-256 digest is exactly the hash width");
    if observed != *identity {
        let _ = fs::remove_file(staged);
        return Err(asset_error(AssetError::Corrupt { hash: *identity }));
    }
    if copied != metadata.len() {
        let _ = fs::remove_file(staged);
        return Err(asset_error(AssetError::Corrupt { hash: *identity }));
    }
    Ok(copied)
}

/// (FA-11) The streamed asset digest + length —
/// `hash_journal_file`'s own discipline over one asset payload at
/// the asset store's own bound: every byte read through one bounded
/// buffer, none materialized, an over-bound growth refused by the
/// take-cap's budget rather than a silently truncated prefix.
fn hash_asset_file(path: &Path) -> Result<(Hash, u64), std::io::Error> {
    let file = File::open(path)?;
    let length = file.metadata()?.len();
    if length > MAX_ASSET_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("the asset payload is {length} bytes — over {MAX_ASSET_BYTES}"),
        ));
    }
    let mut digest = Sha256::new();
    let mut buffer = [0u8; ASSET_STREAM_CHUNK_BYTES];
    let mut reader = file.take(MAX_ASSET_BYTES + 1);
    let mut hashed: u64 = 0;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hashed += read as u64;
        if hashed > MAX_ASSET_BYTES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("the asset payload grew past {MAX_ASSET_BYTES} during the read"),
            ));
        }
        digest.update(&buffer[..read]);
    }
    let hash = Hash::from_bytes(digest.finish().as_slice())
        .expect("the sha-256 digest is exactly the hash width");
    Ok((hash, hashed))
}

/// Verifies a backup set: the manifest present and decodable, the
/// captured chain validating to the manifest's binding, the journal
/// hashing AND re-scanning to the manifest's binding (the last
/// committed transaction and the byte length), the boundary evidence
/// present, and — the decisive proof — the pair RESTORED into an
/// isolated scratch directory and recovered through the real B4
/// machinery. Returns the captured chain's summary on success; every
/// failure is a typed refusal, and a set is never usable until this
/// succeeds. (PERSIST-02) A BOUND set (a version-4 manifest) is
/// recovered through the ISOLATED RESOLVER — the copy's installed
/// binding must equal the manifest's provenance (a foreign or
/// mixed-time pairing refuses), and the location equality is
/// suspended for that recovery only (the ordinary recovery's
/// foreign-root guard is unchanged); a LEGACY set (version 3) keeps
/// the ordinary recovery, and a manifest that contradicts the
/// captured database's binding state is refused as incoherent.
pub fn verify_backup(backup_dir: &Path) -> Result<ChainSummary, BackupError> {
    Ok(verify_set(backup_dir)?.0)
}

/// (PERSIST-02) The verification core: the full
/// [`verify_backup`] contract, returning the decoded manifest
/// alongside the summary so the explicit restore ([`restore_backup`])
/// reuses the SAME verified bindings (provenance, campaign, the
/// logical root) without a second decode-and-trust.
fn verify_set(backup_dir: &Path) -> Result<(ChainSummary, Manifest), BackupError> {
    let manifest_path = backup_dir.join(MANIFEST_FILE);
    if !manifest_path.is_file() {
        return Err(BackupError::Incomplete {
            detail: format!(
                "no manifest at {} — the capture never completed (the manifest is written last)",
                manifest_path.display()
            ),
        });
    }
    let bytes = read_manifest_bytes(&manifest_path)?;
    let manifest = decode_manifest(&bytes)?;
    let backup_db = backup_dir.join(BACKUP_DB);
    if !backup_db.is_file() {
        return Err(BackupError::Incomplete {
            detail: "the captured database is absent".to_owned(),
        });
    }
    let backup_journal = backup_dir.join(BACKUP_JOURNAL);
    if !backup_journal.is_file() {
        return Err(BackupError::Incomplete {
            detail: "the captured journal is absent".to_owned(),
        });
    }
    // The bindings: the actual chain validation and the journal hash.
    let mut audit = SqliteMedium::open_read_only(&backup_db).map_err(BackupError::Medium)?;
    let summary = audit.validate().map_err(BackupError::Medium)?;
    drop(audit);
    if summary.head != manifest.head || summary.records != manifest.records {
        return Err(BackupError::Incoherent {
            detail: format!(
                "the captured chain (head {}, {} records) does not match the manifest \
                 (head {}, {} records) — a tampered database or a mixed-time pairing",
                summary.head, summary.records, manifest.head, manifest.records
            ),
        });
    }
    // (PERSIST-02) THE BINDING-STATE CROSS-CHECK: the manifest's
    // bound claim must equal the captured database's actual
    // canonical-binding state — the detection that selects the
    // scanner and the recovery posture. A version-3 manifest over a
    // bound database is a mixed-time pairing (no legitimate such set
    // exists: the pre-PERSIST-02 tool always refused a bound capture
    // at the legacy scanner); a version-4 manifest whose provenance
    // disagrees with the installed binding is a foreign or
    // mixed-time pairing; a version-4 manifest over a legacy
    // database has no provenance to validate against.
    let detected = detect_bound_binding(&backup_db)?;
    match (&manifest.bound, &detected) {
        (None, None) => {}
        (Some(provenance), Some(detected)) => {
            if provenance.founding != detected.founding
                || provenance.root_id != detected.root_id
                || !engine_persist::reclaim::JournalRootBinding::equivalent_location_descriptors(
                    &provenance.logical_root,
                    &detected.location,
                )
            {
                return Err(BackupError::Incoherent {
                    detail: "the manifest's bound provenance does not match the captured \
                             database's installed journal-root binding — a foreign or \
                             mixed-time pairing"
                        .to_owned(),
                });
            }
        }
        (Some(_), None) => {
            return Err(BackupError::Incoherent {
                detail: "the manifest claims a bound campaign but the captured database \
                         holds no journal-root binding — a mixed-time pairing"
                    .to_owned(),
            });
        }
        (None, Some(_)) => {
            return Err(BackupError::Incoherent {
                detail: "the captured database holds a canonical journal-root binding the \
                         legacy (version-3) manifest does not describe — a bound set captured \
                         through a tool that could not verify it, or a mixed-time pairing"
                    .to_owned(),
            });
        }
    }
    // The bindings: the actual chain validation and the journal hash
    // (CA-18: streamed through one bounded buffer — the same digest
    // the whole-file read produced, never the file-sized Vec).
    let (journal_sha256, journal_bytes) =
        engine_persist::journal::hash_journal_file(&backup_journal).map_err(|error| {
            BackupError::Incoherent {
                detail: error.to_string(),
            }
        })?;
    if journal_sha256 != manifest.journal_sha256 {
        return Err(BackupError::Incoherent {
            detail: "the captured journal does not hash to the manifest's binding \
                     — a tampered journal or a mixed-time pairing"
                .to_owned(),
        });
    }
    // The complete §6.2 bindings (the review corrective): the journal
    // RE-SCAN — the last committed transaction and the byte length
    // must match the manifest's binding (a parse of the actual
    // journal, not just its hash). (PERSIST-02) The scanner is the
    // one the detected binding selected — the identity-checked bound
    // scan for a bound set (a legacy, foreign, or corrupt bound
    // header refuses here), the ordinary legacy scan otherwise.
    if scan_last_committed(&backup_journal, detected.as_ref())? != manifest.last_committed_tx {
        return Err(BackupError::Incoherent {
            detail: "the captured journal's last committed transaction does not \
                     match the manifest's binding — a tampered journal"
                .to_owned(),
        });
    }
    if journal_bytes != manifest.journal_bytes {
        return Err(BackupError::Incoherent {
            detail: "the captured journal's length does not match the manifest's \
                     binding — a tampered journal"
                .to_owned(),
        });
    }
    // The boundary evidence: the capture path always records the
    // enforced offline boundary — a hand-crafted manifest without it
    // is refused (the set was not captured through the discipline).
    if !manifest.checkpointed || !manifest.journal_locked || !manifest.head_stable {
        return Err(BackupError::ManifestCorrupt {
            detail: "the manifest's boundary evidence is absent — the set was not \
                     captured through the offline boundary discipline"
                .to_owned(),
        });
    }
    // (FA-11) THE ASSET COMPLETENESS ORACLE: a version-5 set's
    // inventory must EQUAL the inventory re-derived from the
    // captured database (the same enumeration the capture ran —
    // head-bound, scope-tagged, canonically ordered), and every
    // payload must verify FROM THE BACKUP ALONE (present, within
    // the asset store's own bound, exactly the recorded length,
    // hashing to the identity the scene recorded). A missing
    // payload is an incomplete set; a truncated, substituted, or
    // unexpected reference is an incoherent one — both actionable,
    // before any caller trusts the recovered project.
    if let Some(assets) = &manifest.assets {
        let inventory = referenced_assets_in_captured_db(&backup_db).map_err(|detail| {
            BackupError::Incoherent {
                detail: format!(
                    "the captured database's referenced-asset inventory does not read: {detail}"
                ),
            }
        })?;
        if inventory.head != Some(manifest.head) {
            return Err(BackupError::Incoherent {
                detail: "the manifest's asset inventory binds a different chain head than \
                         the set's — a mixed-time pairing"
                    .to_owned(),
            });
        }
        if inventory.scope != assets.scope
            || inventory.references.len() != assets.references.len()
            || inventory
                .references
                .iter()
                .zip(&assets.references)
                .any(|(expected, recorded)| {
                    expected.hash != recorded.identity || expected.kind != recorded.kind
                })
        {
            return Err(BackupError::Incoherent {
                detail: "the manifest's asset inventory does not match the captured \
                         database's referenced assets — a tampered manifest or a \
                         mixed-time pairing"
                    .to_owned(),
            });
        }
        for reference in &assets.references {
            let payload = backup_dir.join(ASSETS_DIR).join(reference.identity.hex());
            let metadata = fs::metadata(&payload).map_err(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    BackupError::Incomplete {
                        detail: format!(
                            "the captured asset {} is absent from the set",
                            reference.identity
                        ),
                    }
                } else {
                    io_err("stat the captured asset", &payload, e)
                }
            })?;
            if metadata.len() != reference.length {
                return Err(BackupError::Incoherent {
                    detail: format!(
                        "the captured asset {} is {} bytes — the manifest binds {} \
                         (a truncated or substituted payload)",
                        reference.identity,
                        metadata.len(),
                        reference.length
                    ),
                });
            }
            let (observed, hashed) = hash_asset_file(&payload)
                .map_err(|e| io_err("hash the captured asset", &payload, e))?;
            if observed != reference.identity || hashed != reference.length {
                return Err(BackupError::Asset(AssetError::Corrupt {
                    hash: reference.identity,
                }));
            }
        }
    }
    // The restoration: an isolated scratch environment (never the
    // source, never a live campaign directory) and the real B4
    // recovery — the same machinery a restart uses. The scratch
    // name carries the process id and a MONOTONIC process-local
    // claim counter — a repeating system clock can never regenerate
    // a name (every attempt, first or retry, draws a strictly
    // increasing value; the pid separates concurrent processes; the
    // bounded AlreadyExists retry handles even a stale directory
    // left by a crashed pid-reused predecessor, since each retry
    // advances the counter). The directory is created EXCLUSIVELY
    // (never `create_dir_all` — a collision must surface, never
    // silently share a scratch), and the cleanup below removes only
    // the directory THIS verification successfully claimed.
    let scratch = {
        const CLAIM_ATTEMPTS: u32 = 8;
        // The test-only forced collision is thread-local: only the
        // calling thread's next claim observes it, so the
        // deterministic regression cannot be stolen by a parallel
        // verification in the same process.
        let forced = FORCED_SCRATCH_COLLISION.with(|armed| armed.replace(false));
        let mut claimed: Option<PathBuf> = None;
        let mut last_candidate = std::env::temp_dir();
        for attempt in 0..CLAIM_ATTEMPTS {
            let candidate = if forced && attempt == 0 {
                // The test-only forced collision: a directory the
                // test pre-creates at the fixed name.
                std::env::temp_dir().join(FORCED_SCRATCH_NAME)
            } else {
                let claim =
                    SCRATCH_CLAIM_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                std::env::temp_dir().join(format!(
                    "s7-pp-b1-backup-verify-{}-{claim}",
                    std::process::id()
                ))
            };
            last_candidate = candidate.clone();
            match fs::create_dir(&candidate) {
                Ok(()) => {
                    claimed = Some(candidate);
                    break;
                }
                Err(error)
                    if error.kind() == std::io::ErrorKind::AlreadyExists
                        && attempt + 1 < CLAIM_ATTEMPTS =>
                {
                    // Another verification claimed this name — the
                    // monotonic counter guarantees the retry draws a
                    // fresh one.
                    continue;
                }
                Err(error) => {
                    return Err(io_err("create the scratch", &candidate, error));
                }
            }
        }
        match claimed {
            Some(scratch) => scratch,
            None => {
                // The bounded retry's exhaustion is a typed refusal
                // — never a partial or shared scratch environment.
                return Err(io_err(
                    "create the scratch",
                    &last_candidate,
                    std::io::Error::new(
                        std::io::ErrorKind::AlreadyExists,
                        "the scratch-name collision retry is exhausted",
                    ),
                ));
            }
        }
    };
    let restoration = (|| -> Result<(), BackupError> {
        let scratch_db = scratch.join(BACKUP_DB);
        let scratch_journal = scratch.join(BACKUP_JOURNAL);
        // (ITEM 6, the Windows CI corrective) The scratch copies are
        // the verification's OWN disposable environment, created
        // FRESH and written through the restore path's own streamed
        // copy — never `fs::copy`, which preserves the source's
        // posture: a read-only source set (the archived, RO-mounted,
        // or optical copy — a set the tool must still verify) would
        // hand the recovery a database it cannot write, and the
        // Windows read-only attribute has no clearing form clippy
        // admits. A fresh handle inherits nothing; reading a
        // read-only source needs no write; the copy flushes.
        let mut scratch_database = File::create_new(&scratch_db)
            .map_err(|e| io_err("claim the scratch database", &scratch_db, e))?;
        copy_into_synced(&backup_db, &mut scratch_database)
            .map_err(|e| io_err("restore the database into the scratch", &scratch_db, e))?;
        let mut scratch_journal_file = File::create_new(&scratch_journal)
            .map_err(|e| io_err("claim the scratch journal", &scratch_journal, e))?;
        copy_into_synced(&backup_journal, &mut scratch_journal_file)
            .map_err(|e| io_err("restore the journal into the scratch", &scratch_journal, e))?;
        // (PERSIST-02) The recovery posture the detected binding
        // selected: a LEGACY set through the ordinary recovery
        // (unchanged — the scratch pair is exactly the shape it
        // always recovered); a BOUND set through the ISOLATED
        // RESOLVER — the copy's installed binding was cross-checked
        // against the manifest's provenance above, so the recovery
        // proceeds at the scratch path with the location equality
        // suspended for it alone (the ordinary recovery at a foreign
        // root still refuses; the scratch is disposable evidence,
        // never a rebind).
        match &manifest.bound {
            None => {
                let (_spine, _director, crossing) = SessionCrossing::recover_at(
                    &StoreLocation::Database(scratch_db),
                    &scratch_journal,
                    &manifest.campaign_id,
                )
                .map_err(|e| BackupError::Verification {
                    detail: format!("the restored pair does not recover: {e:?}"),
                })?;
                drop(crossing);
            }
            Some(provenance) => {
                let (_spine, _director, crossing) = SessionCrossing::recover_at_isolated(
                    &StoreLocation::Database(scratch_db),
                    &scratch_journal,
                    &manifest.campaign_id,
                    &provenance.founding,
                    &provenance.root_id,
                )
                .map_err(|e| BackupError::Verification {
                    detail: format!("the restored bound pair does not recover: {e:?}"),
                })?;
                drop(crossing);
            }
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&scratch);
    restoration?;
    Ok((summary, manifest))
}

/// (PERSIST-02) Reads a set's bound provenance from its manifest —
/// the operator's inspection surface for the questions the audit
/// requires answerable BEFORE a restore is attempted: which logical
/// root the set authorizes ([`BoundSetProvenance::logical_root`]),
/// which generation was captured, and which prior generations a
/// later reclamation may name. `None` on a legacy (version-3) set.
/// OBSERVATIONAL, decode-only: this reports what the manifest
/// CLAIMS; the trust boundary is [`verify_backup`] (which
/// cross-checks the claim against the captured database's installed
/// binding and proves the pair recoverable).
pub fn read_bound_provenance(backup_dir: &Path) -> Result<Option<BoundSetProvenance>, BackupError> {
    let manifest_path = backup_dir.join(MANIFEST_FILE);
    if !manifest_path.is_file() {
        return Err(BackupError::Incomplete {
            detail: format!(
                "no manifest at {} — the capture never completed (the manifest is written last)",
                manifest_path.display()
            ),
        });
    }
    let bytes = read_manifest_bytes(&manifest_path)?;
    Ok(decode_manifest(&bytes)?.bound)
}

/// (FA-11) The observational inventory read: the identities a set
/// carries (each with its payload length) and the scope the capture
/// enumerated.
pub struct CapturedAssetInventory {
    /// The carried references' identities and payload lengths, in
    /// the inventory's canonical ascending order.
    pub references: Vec<(Hash, u64)>,
    /// The scope the capture enumerated.
    pub scope: AssetInventoryScope,
}

/// (FA-11) Reads a set's captured asset inventory from its manifest
/// — the operator's inspection surface for the completeness
/// questions the audit requires answerable BEFORE a restore is
/// attempted: which identities the set carries (each with its
/// payload length) and which scope the capture enumerated. `None`
/// on a version-3/4 set (the explicit assets-not-captured
/// semantics — such a set restores its pair only, and a restore
/// whose captured database references assets refuses typed
/// `AssetError::Missing`). OBSERVATIONAL, decode-only: this reports
/// what the manifest CLAIMS; the trust boundary is
/// [`verify_backup`] (which re-derives the inventory from the
/// captured database and verifies every payload from the backup
/// alone).
pub fn read_asset_inventory(
    backup_dir: &Path,
) -> Result<Option<CapturedAssetInventory>, BackupError> {
    let manifest_path = backup_dir.join(MANIFEST_FILE);
    if !manifest_path.is_file() {
        return Err(BackupError::Incomplete {
            detail: format!(
                "no manifest at {} — the capture never completed (the manifest is written last)",
                manifest_path.display()
            ),
        });
    }
    let bytes = read_manifest_bytes(&manifest_path)?;
    Ok(decode_manifest(&bytes)?
        .assets
        .map(|assets| CapturedAssetInventory {
            references: assets
                .references
                .into_iter()
                .map(|reference| (reference.identity, reference.length))
                .collect(),
            scope: assets.scope,
        }))
}

/// (PERSIST-02) THE EXPLICIT RESTORE: write a VERIFIED backup set's
/// pair to its authorized destination — the operation the audit
/// prescribes for bound sets, where a silent copy is never enough
/// (the journal-root binding is write-once with an absolute
/// location, so WHERE a bound set may be restored is a contract,
/// not a convenience).
///
/// * The set is verified FIRST ([`verify_backup`]'s full contract —
///   the bindings, the re-scan, and the isolated scratch recovery);
///   an unusable set is never restored.
/// * A LEGACY (version-3) set is PORTABLE: any fresh destinations.
/// * A BOUND (version-4) set restores ONLY to its LOGICAL BOUND ROOT
///   — the manifest's `logical_root`, the binding's normalized
///   absolute location, the one root an ordinary recovery accepts.
///   A different destination is the RELOCATION-rebind the write-once
///   binding contract does not support, and it is refused TYPED
///   ([`BackupError::Unsupported`]) BEFORE any output is created —
///   never a partial artifact, never a silently relocated campaign
///   that ordinary recovery would then refuse. (Recovering a
///   relocated COPY for verification or read/replay is the isolated
///   resolver's province — [`SessionCrossing::recover_at_isolated`].)
/// * Both destinations are claimed exclusively. SQLite sidecars and
///   journal rotation control files must be absent before any backup
///   bytes are copied. These files can change database recovery or
///   redirect the journal away from the restored file.
/// * The copies follow the capture's own (CA-20) discipline: each
///   artifact flushes through the write handle that wrote it, and
///   each destination directory entry is flushed after — a
///   completed restore is power-loss-durable publication, and any
///   flush refusal is the typed [`BackupError::Durability`]
///   failure, never a swallowed `let _`.
///
/// THE PORTABLE-SET GENERATION POLICY (see the module docs): only
/// the SELECTED generation travels; a later reclamation whose plan
/// obligations name the recorded dependency generations fails closed
/// at the restored copy (the bound collector's missing-generation
/// refusal) — the names are in the manifest so the operator knows
/// beforehand.
pub fn restore_backup(
    backup_dir: &Path,
    db_destination: &Path,
    journal_destination: &Path,
) -> Result<(), BackupError> {
    // (0) The set must be USABLE first — the full verification,
    // including the isolated scratch recovery. Its decoded manifest
    // (the verified provenance) authorizes the destination below.
    let (_summary, manifest) = verify_set(backup_dir)?;
    // (FA-11) THE EXPLICIT COMPLETENESS SEMANTICS: a version-3/4
    // manifest predates asset capture — its set carries the pair
    // only. A restore of such a set whose captured database
    // references assets refuses TYPED (`AssetError::Missing`, the
    // first referenced identity named) BEFORE any output is
    // created: the caller never receives a recovered project whose
    // art is silently absent. A set whose captured database
    // references nothing restores as the pair it is.
    let asset_section = match &manifest.assets {
        None => {
            let inventory = referenced_assets_in_captured_db(&backup_dir.join(BACKUP_DB)).map_err(
                |detail| BackupError::Incoherent {
                    detail: format!(
                        "the captured database's referenced-asset inventory does not \
                             read: {detail}"
                    ),
                },
            )?;
            if let Some(first) = inventory.references.first() {
                return Err(BackupError::Asset(AssetError::Missing { hash: first.hash }));
            }
            None
        }
        Some(assets) => Some(assets),
    };
    // (1) THE AUTHORIZED DESTINATION — decided BEFORE any output is
    // created. A bound set's one authorized root is its logical
    // bound root; anything else is the unsupported rebind, refused
    // typed here (the audit's BEFORE-any-output requirement).
    // (FA-21) The destination root derives through the
    // REPRESENTABLE descriptor — the one policy: a non-UTF-8 native
    // destination (or an over-bound descriptor) refuses typed here
    // rather than lossy-comparing (a lossy form could false-match a
    // stored logical root it never named), and a legacy set is
    // unaffected (no descriptor is derived for one).
    if let Some(provenance) = &manifest.bound {
        let destination_root =
            engine_persist::reclaim::JournalRootBinding::location_descriptor(journal_destination)
                .map_err(|error| BackupError::Unsupported {
                detail: format!(
                    "the bound set's journal destination {} cannot be represented as the \
                 binding's location descriptor ({error}) — a non-UTF-8 native spelling or an \
                 over-bound descriptor is never silently approximated; refused before any \
                 output was created",
                    journal_destination.display()
                ),
            })?;
        // (FA-20, owner-ruled) The destination comparison runs
        // through the verbatim-strip policy — the ordinary and
        // verbatim spellings of the ONE authorized root both
        // restore, distinct roots stay the unsupported rebind.
        if !engine_persist::reclaim::JournalRootBinding::equivalent_location_descriptors(
            &destination_root,
            &provenance.logical_root,
        ) {
            return Err(BackupError::Unsupported {
                detail: format!(
                    "a bound set restores only to its logical bound root {} — the \
                     journal-root binding is write-once with an absolute location, and \
                     relocating the campaign to {} would be a rebind this tool does not \
                     support (recover a relocated COPY through the isolated resolver, \
                     never a new authoritative root)",
                    provenance.logical_root, destination_root
                ),
            });
        }
    }
    // (2) Never a quiet overwrite, and a clean root — all BEFORE the
    // first byte is written.
    if db_destination == journal_destination {
        return Err(BackupError::Layout {
            detail: "the database and journal destinations are the same path".to_owned(),
        });
    }
    if db_destination.exists() {
        return Err(BackupError::Layout {
            detail: format!(
                "the database destination {} already exists — refusing to overwrite it",
                db_destination.display()
            ),
        });
    }
    if journal_destination.exists() {
        return Err(BackupError::Layout {
            detail: format!(
                "the journal destination {} already exists — refusing to overwrite it",
                journal_destination.display()
            ),
        });
    }
    // (FA-11) THE ASSET DESTINATIONS — the project root the restored
    // database lives in (the asset store's own layout: the service
    // opens `<root>/store.db` and resolves `<root>/assets/<hex>`),
    // every payload claimed exclusively beside the pair, all BEFORE
    // the first byte is written. A pre-existing asset file under an
    // identity is the never-quiet-overwrite rule; a pre-existing
    // assets directory is tolerated (the per-file claims enforce
    // exclusivity — the empty-directory shape a recreated project
    // root presents).
    let asset_root = db_destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let asset_destinations: Vec<PathBuf> = match asset_section {
        Some(assets) => {
            let dir = asset_root.join(ASSETS_DIR);
            match fs::create_dir(&dir) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && dir.is_dir() => {}
                Err(e) => return Err(io_err("create the assets destination", &dir, e)),
            }
            for reference in &assets.references {
                let destination = dir.join(reference.identity.hex());
                if destination.exists() {
                    return Err(BackupError::Layout {
                        detail: format!(
                            "the asset destination {} already exists — refusing to \
                             overwrite it",
                            destination.display()
                        ),
                    });
                }
            }
            assets
                .references
                .iter()
                .map(|reference| dir.join(reference.identity.hex()))
                .collect()
        }
        None => Vec::new(),
    };
    // Let the filesystem arbitrate aliases and concurrent creation.
    // Claim both outputs before copying either payload.
    let mut database = File::create_new(db_destination)
        .map_err(|e| io_err("claim the database destination", db_destination, e))?;
    let mut journal = match File::create_new(journal_destination) {
        Ok(file) => file,
        Err(error) => {
            drop(database);
            fs::remove_file(db_destination)
                .map_err(|e| io_err("release the empty database destination", db_destination, e))?;
            return Err(io_err(
                "claim the journal destination",
                journal_destination,
                error,
            ));
        }
    };
    // (FA-11, BLOCKER 2) THE ASSET CLAIMS — every payload
    // exclusively, after the pair's claims so a second-claim
    // failure releases the first (the destination matrix's
    // discipline, extended to the asset files). The refusal
    // accounting removes ONLY the files THIS attempt successfully
    // claimed — never the FAILED destination itself (a dangling
    // symlink has exists() == false yet fails create_new; removing
    // it would destroy a pre-existing object on a refusal, the
    // never-touch law) — and every earlier successful claim is
    // released (no leaks).
    let mut asset_claims = Vec::with_capacity(asset_destinations.len());
    let mut claimed_paths: Vec<&Path> = Vec::with_capacity(asset_destinations.len());
    for destination in &asset_destinations {
        match File::create_new(destination) {
            Ok(file) => {
                asset_claims.push(file);
                claimed_paths.push(destination);
            }
            Err(error) => {
                drop(database);
                drop(journal);
                drop(asset_claims);
                let journal_cleanup = fs::remove_file(journal_destination);
                let database_cleanup = fs::remove_file(db_destination);
                journal_cleanup.map_err(|e| {
                    io_err("release the journal destination", journal_destination, e)
                })?;
                database_cleanup
                    .map_err(|e| io_err("release the database destination", db_destination, e))?;
                for claimed in &claimed_paths {
                    fs::remove_file(claimed)
                        .map_err(|e| io_err("release the claimed asset", claimed, e))?;
                }
                return Err(io_err("claim the asset destination", destination, error));
            }
        }
    }
    let copied = (|| {
        // Check after both claims so a destination that aliases the other
        // destination's sidecar is visible to the filesystem probe too.
        require_clear_restore_sidecars(db_destination, journal_destination)?;
        // (FA-11) THE STAGED, VALIDATED ASSET RESTORE: each payload
        // stream-copies to a staged name, flushes, and must VERIFY
        // (the content identity and the exact recorded length)
        // BEFORE its identity name ever holds a byte — validation
        // precedes success, never the reverse; only then does the
        // pair copy. A non-asset set has no destinations: the loop
        // body is empty and the pair copies alone.
        let asset_references = asset_section
            .map(|assets| assets.references.iter())
            .unwrap_or_default();
        for (reference, destination) in asset_references.zip(&asset_destinations) {
            let source = backup_dir.join(ASSETS_DIR).join(reference.identity.hex());
            let staged = destination.with_file_name(format!(
                "{}{ASSET_STAGING_SUFFIX}",
                reference.identity.hex()
            ));
            let length = stream_copy_asset(&source, &staged, &reference.identity)?;
            if length != reference.length {
                let _ = fs::remove_file(&staged);
                return Err(BackupError::Asset(AssetError::Corrupt {
                    hash: reference.identity,
                }));
            }
            let publish = if FAIL_NEXT_ASSET_RENAME.with(|armed| armed.replace(false)) {
                Err(std::io::Error::other(
                    "injected asset-publication rename failure (the SF 1 seam)",
                ))
            } else {
                fs::rename(&staged, destination)
            };
            if publish.is_err() {
                // (SF 1, the confirmation's residual) The staged
                // payload never survives a failed publication —
                // the attempt's own artifact, removed before the
                // refusal escapes (the outer cleanup removes final
                // paths only; a surviving .staged would defeat the
                // assets directory's own removal).
                let _ = fs::remove_file(&staged);
            }
            publish.map_err(|e| io_err("publish the restored asset", destination, e))?;
        }
        copy_into_synced(&backup_dir.join(BACKUP_DB), &mut database).map_err(|e| {
            classify_durability_failure("restore database copy flush", db_destination, e)
        })?;
        copy_into_synced(&backup_dir.join(BACKUP_JOURNAL), &mut journal).map_err(|e| {
            classify_durability_failure("restore journal copy flush", journal_destination, e)
        })
    })();
    drop((database, journal, asset_claims));
    if let Err(error) = copied {
        // THE ACCOUNTING: every file THIS attempt created is removed
        // — the pair, every asset payload, and the assets directory
        // itself when the attempt created it.
        let journal_cleanup = fs::remove_file(journal_destination);
        let database_cleanup = fs::remove_file(db_destination);
        let asset_cleanups: Vec<std::io::Result<()>> =
            asset_destinations.iter().map(fs::remove_file).collect();
        journal_cleanup
            .map_err(|e| io_err("remove the partial journal", journal_destination, e))?;
        database_cleanup.map_err(|e| io_err("remove the partial database", db_destination, e))?;
        for (destination, cleanup) in asset_destinations.iter().zip(asset_cleanups) {
            cleanup.map_err(|e| io_err("remove the partial asset", destination, e))?;
        }
        if !asset_destinations.is_empty() {
            let _ = fs::remove_dir(asset_root.join(ASSETS_DIR));
        }
        return Err(error);
    }
    // (4) The destination directory entries — flushed through the
    // platform's real directory-sync arm, the same classified
    // boundary the manifest rename uses — and the publication is
    // ACCOUNTED: a sync refusal removes both files this attempt
    // created (the all-or-nothing discipline the copy failures
    // above already follow — a complete-but-unproven publication is
    // never left behind for a retry to trip over), and a removal
    // that itself fails is NAMED in the refusal, never silently
    // swallowed (the caller learns exactly what remains on disk).
    // (NOTE 6) The publication routes through the platform's real
    // arm fronted by the test-only one-shot injected-failure seam —
    // the deterministic leg that drives this accounted path through
    // the PUBLIC restore_backup.
    // (FA-11 + NOTE 6) An asset-bearing restore also flushes the
    // restored assets directory's own entry (the payload renames
    // inside it are durable only once the directory's entries are)
    // — INSIDE the accounted publication sequence, so a refusal
    // there is accounted exactly like a destination-parent refusal.
    // The publication routes through the platform's real arm
    // fronted by the test-only one-shot injected-failure seam — the
    // deterministic leg that drives this accounted path through the
    // PUBLIC restore_backup.
    let assets_dir = (!asset_destinations.is_empty()).then(|| asset_root.join(ASSETS_DIR));
    // EVERY file this attempt created, in the accounting's removal
    // order (the journal and database first, then every asset
    // payload) — the publication's refusal accounting removes them
    // all.
    let mut created_files: Vec<&Path> = vec![journal_destination, db_destination];
    created_files.extend(asset_destinations.iter().map(|path| path.as_path()));
    publish_restore_destinations(&created_files, assets_dir.as_deref(), restore_sync)?;
    Ok(())
}

/// The restore publication's directory-sync arm — the platform's
/// real arm, fronted by the test-only one-shot injected failure (the
/// NOTE 6 seam; the production path is `sync_directory` unchanged
/// whenever no arm is live, which is always in engine code).
fn restore_sync(path: &Path) -> Result<DirectorySyncMethod, std::io::Error> {
    if FAIL_NEXT_RESTORE_SYNC.with(|armed| armed.replace(false)) {
        return Err(std::io::Error::other(
            "injected restore destination-sync failure (the NOTE 6 seam)",
        ));
    }
    sync_directory(path)
}

/// (ITEM 6 — plan §2's restore staging discipline) The accounted
/// destination-directory publication: both destination parents are
/// flushed through the platform's real directory-sync arm, and a
/// refusal at either boundary is accounted for — every file THIS
/// attempt created is removed (the caller's pre-existing files were
/// never touched: the claims were exclusive), with any removal that
/// itself refuses folded into the typed [`BackupError::Durability`]
/// detail so the caller knows precisely what to clean up before a
/// retry.
///
/// SCOPE (the review's precision note): the cleanup removes by PATH,
/// not identity — the destinations are this attempt's exclusively
/// claimed paths, so a path that aliased another's file (the
/// filesystem arbitrated the claims; the matrix battery proves the
/// alias refuses) would remove its own claim; the `Err(other)`
/// bypass arm is unreachable today (the seam's only failure
/// classifies as Durability) and kept explicit rather than
/// unwrapped; and the refusal-path cleanup does NOT directory-sync
/// its own removals (a crash may resurrect a removed file — the
/// refusal is the truth, the leftover is the operator's to see,
/// never a silent success). The injected-sync integration leg
/// drives this whole path through the PUBLIC [`restore_backup`].
fn publish_restore_destinations(
    created_files: &[&Path],
    assets_dir: Option<&Path>,
    sync: impl FnMut(&Path) -> Result<DirectorySyncMethod, std::io::Error>,
) -> Result<(), BackupError> {
    let (artifact, source) = match sync_restore_destinations(created_files, assets_dir, sync) {
        Ok(()) => return Ok(()),
        Err(BackupError::Durability { artifact, source }) => (artifact, source),
        // Unreachable today (the seam's only failure path classifies
        // as Durability); kept honest rather than unwrapped.
        Err(other) => return Err(other),
    };
    let mut detail = source.to_string();
    for created in created_files {
        match fs::remove_file(created) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => detail.push_str(&format!(
                "; the attempt's created file {} could not be removed ({e}) — the \
                 caller must remove it before any retry",
                created.display()
            )),
        }
    }
    // The assets DIRECTORY this attempt created goes with its
    // payloads (best-effort, exactly like the copy-failure cleanup:
    // an already-absent or non-empty directory is not an error).
    if let Some(assets_dir) = assets_dir {
        let _ = fs::remove_dir(assets_dir);
    }
    Err(BackupError::Durability {
        artifact,
        source: std::io::Error::new(source.kind(), detail),
    })
}

/// The destination-directory syncs, in publication order (the
/// database's parent, then the journal's parent) — the seam the
/// inline battery injects its failing sync into, the manifest
/// rename's own [`sync_manifest_directories`] pattern.
fn sync_restore_destinations(
    created_files: &[&Path],
    assets_dir: Option<&Path>,
    mut sync: impl FnMut(&Path) -> Result<DirectorySyncMethod, std::io::Error>,
) -> Result<(), BackupError> {
    // The restored assets directory's own entry flushes first (the
    // payload renames inside it are durable only once the
    // directory's entries are).
    if let Some(assets_dir) = assets_dir {
        sync(assets_dir).map_err(|e| {
            classify_durability_failure("restored assets-directory sync", assets_dir, e)
        })?;
    }
    for destination in created_files {
        let parent = containing_directory(destination);
        sync(parent).map_err(|e| {
            classify_durability_failure("restore destination-directory sync", parent, e)
        })?;
    }
    Ok(())
}

fn require_clear_restore_sidecars(
    db_destination: &Path,
    journal_destination: &Path,
) -> Result<(), BackupError> {
    for (destination, suffix) in [
        (db_destination, "-wal"),
        (db_destination, "-shm"),
        (db_destination, "-journal"),
        (
            journal_destination,
            engine_persist::rotation::JOURNAL_ACTIVE_SUFFIX,
        ),
        (
            journal_destination,
            engine_persist::rotation::JOURNAL_GENERATIONS_SUFFIX,
        ),
    ] {
        let mut name = destination.as_os_str().to_os_string();
        name.push(suffix);
        let sidecar = PathBuf::from(name);
        match fs::symlink_metadata(&sidecar) {
            Ok(_) => {
                return Err(BackupError::Layout {
                    detail: format!("restore sidecar {} already exists", sidecar.display()),
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_err("probe the restore sidecar", &sidecar, e)),
        }
    }
    Ok(())
}

fn write_manifest(
    output_dir: &Path,
    manifest: &Manifest,
) -> Result<DirectorySyncMethod, BackupError> {
    let tmp = output_dir.join(MANIFEST_TMP);
    let path = output_dir.join(MANIFEST_FILE);
    let mut file = File::create(&tmp).map_err(|e| io_err("create MANIFEST.tmp", &tmp, e))?;
    file.write_all(&manifest_bytes(manifest))
        .map_err(|e| io_err("write MANIFEST.tmp", &tmp, e))?;
    file.sync_all()
        .map_err(|e| io_err("sync MANIFEST.tmp", &tmp, e))?;
    drop(file);
    fs::rename(&tmp, &path).map_err(|e| io_err("publish the manifest", &path, e))?;
    // (CA-20) THE DESTINATION-DIRECTORY SYNC — the rename's
    // durability boundary. The old shape swallowed this with
    // `let _ = File::open(output_dir).and_then(|dir| dir.sync_all())`
    // — an idiom that measurably FAILS access-denied on Windows (a
    // read-only handle cannot flush there; the probe on this machine:
    // os error 5) and so never synced anything, silently. The
    // platform's real arm runs here (Unix: the directory fsync;
    // Windows: the backup-semantics write-handle flush), and its
    // failure is the classified [`BackupError::Durability`] refusal —
    // durable completion is never reported on an unproven directory
    // entry.
    sync_manifest_directories(output_dir, sync_directory)
}

fn sync_manifest_directories(
    output_dir: &Path,
    mut sync: impl FnMut(&Path) -> Result<DirectorySyncMethod, std::io::Error>,
) -> Result<DirectorySyncMethod, BackupError> {
    let directory_sync = sync(output_dir).map_err(|e| {
        classify_durability_failure(
            "destination-directory sync after the manifest rename",
            output_dir,
            e,
        )
    })?;
    #[cfg(unix)]
    {
        // The manifest directory sync persists the set's contents. Its
        // own directory entry was created in the parent.
        let parent = containing_directory(output_dir);
        sync(parent)
            .map_err(|e| classify_durability_failure("backup parent-directory sync", parent, e))?;
    }
    Ok(directory_sync)
}

fn io_err(op: &'static str, path: &Path, source: std::io::Error) -> BackupError {
    BackupError::Io {
        op,
        path: path.display().to_string(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crossing::SessionCrossing;
    use crate::npc::{NpcConfig, NpcWorld, install_initial_schedules};
    use crate::region::{RegionConfig, RegionDirector};
    use crate::store::StoreLocation;
    use engine_core::{LodLevel, PresenceSample, Spine};
    use engine_persist::{CommitOutcome, T1Journal};

    /// A unique temp root removed on drop (the pp_b1 battery's
    /// discipline; no `tempfile` dependency).
    struct TestDir(PathBuf);

    impl TestDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "s7-pp-b1-inline-{name}-{}-{}",
                std::process::id(),
                crate::test_roots::next_seq()
            ));
            std::fs::create_dir_all(&path).expect("create test root");
            TestDir(path)
        }

        fn db(&self) -> PathBuf {
            self.0.join("store.db")
        }

        fn journal(&self) -> PathBuf {
            self.0.join("journal.t1")
        }

        fn output(&self) -> PathBuf {
            self.0.join("backup-set")
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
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

    /// The compact quiescent campaign (the pp_b1 battery's exact arc
    /// at inline scale): a founded crossing, the near/far durable
    /// boundaries (the far deactivations and the near re-activations
    /// journaled), a confirming commit, and the ratified checkpoint —
    /// then dropped, the graceful close the backup's offline boundary
    /// requires.
    fn quiescent_campaign(dir: &TestDir, campaign: &str) {
        let near = near_region_4();
        let far = far_from_region_4();
        let config = NpcConfig {
            region_lods_enabled: true,
            ..NpcConfig::default()
        };
        let mut spine = Spine::with_reservation(NpcWorld::new(config.clone()), 200, 60);
        install_initial_schedules(&mut spine, &config);
        let mut director = RegionDirector::new(RegionConfig::default()).unwrap();
        for _ in 0..150 {
            director.apply(&mut spine, std::slice::from_ref(&near));
            spine.run_tick();
        }
        let journal = T1Journal::open(dir.journal()).unwrap();
        let mut crossing =
            SessionCrossing::open_at(&StoreLocation::Database(dir.db()), journal, campaign)
                .unwrap();
        crossing.publish_snapshot(&spine, &director).unwrap();
        // The far boundary: every region the presence leaves goes
        // Dormant through the crossing (journaled, installed).
        let now = spine.clock();
        for region in 0..crate::npc::REGION_COUNT {
            let current = director.levels()[region];
            let next = director.target_level(region, std::slice::from_ref(&far));
            if next == current {
                continue;
            }
            if next == LodLevel::Dormant {
                let _journaled = crossing
                    .deactivate(&mut spine, &mut director, region, now)
                    .expect("the deactivation commits");
            }
        }
        // The near boundary: the re-activations install the same
        // regions back (the journal now holds both directions).
        let now = spine.clock();
        for region in 0..crate::npc::REGION_COUNT {
            let current = director.levels()[region];
            let next = director.target_level(region, std::slice::from_ref(&near));
            if next == current {
                continue;
            }
            if current == LodLevel::Dormant {
                crossing
                    .activate(&mut spine, &mut director, region, next, now)
                    .expect("the activation installs");
            }
        }
        for _ in 0..100 {
            director.apply(&mut spine, std::slice::from_ref(&near));
            spine.run_tick();
        }
        crossing.publish_snapshot(&spine, &director).unwrap();
        let CommitOutcome::Confirmed(_) = crossing.commit_canonical().unwrap() else {
            panic!("the campaign confirms before the close");
        };
        crossing.checkpoint().unwrap();
        drop(crossing);
    }

    /// (CA-18) THE MANIFEST-HASH EQUIVALENCE through the real backup
    /// path: the streamed digest the manifest binds is exactly the
    /// digest the retired whole-file read produced (the independent
    /// oracle — `read_journal_bytes` + `hash_object`, still public),
    /// the byte-length binding is the real file length, and the
    /// TRUNCATION behavior is identical — a truncated captured
    /// journal refuses verification with the same incoherent-set
    /// refusal the whole-file implementation produced (the hash
    /// mismatch the manifest binding catches downstream).
    #[test]
    fn the_streamed_manifest_hash_equals_the_whole_file_digest() {
        let dir = TestDir::new("ca18-manifest-hash");
        quiescent_campaign(&dir, "ca18-inline-campaign");
        let report = backup_campaign(&dir.db(), &dir.journal(), &dir.output())
            .expect("the quiescent backup captures, binds, and verifies");
        // The independent oracle: the retired whole-file computation
        // over the captured copy.
        let whole = engine_persist::journal::read_journal_bytes(&dir.output().join(BACKUP_JOURNAL))
            .unwrap();
        let oracle = engine_persist::hash::hash_object(&whole);
        assert_eq!(
            report.journal_sha256, oracle,
            "the streamed manifest digest is the whole-file digest"
        );
        assert_eq!(
            fs::metadata(dir.output().join(BACKUP_JOURNAL))
                .unwrap()
                .len(),
            whole.len() as u64
        );
        // The manifest's own binding decodes back to the same pair
        // (the verification re-derived it through the stream).
        let summary = verify_backup(&dir.output()).expect("the completed set re-verifies");
        assert_eq!(summary, report.summary);
        // TRUNCATION: cut the captured journal's tail — the streamed
        // re-hash no longer matches the manifest's binding, the set
        // refuses as incoherent (exactly the whole-file
        // implementation's refusal; the pp_b1 battery's
        // tampered-journal matrix stays the broader behavior pin).
        let captured = dir.output().join(BACKUP_JOURNAL);
        let bytes = fs::read(&captured).unwrap();
        assert!(bytes.len() > 16);
        fs::write(&captured, &bytes[..bytes.len() - 8]).unwrap();
        assert!(matches!(
            verify_backup(&dir.output()),
            Err(BackupError::Incoherent { .. })
        ));
    }

    /// (CA-20) THE TIER PUBLICATION through the real path: a
    /// completed backup carries `SyncedAllArtifactsAndDirectory`
    /// naming the platform arm that flushed the destination
    /// directory — and the report exists ONLY after the verification
    /// (the live-readback check retained: `backup_campaign` returns
    /// `Ok` strictly after `verify_backup` succeeded).
    #[test]
    fn the_completed_backup_publishes_its_durability_tier() {
        let dir = TestDir::new("ca20-tier");
        quiescent_campaign(&dir, "ca20-inline-campaign");
        let report = backup_campaign(&dir.db(), &dir.journal(), &dir.output())
            .expect("the quiescent backup captures, flushes, and verifies");
        let expected_method = if cfg!(windows) {
            DirectorySyncMethod::WindowsBackupSemanticsFlush
        } else {
            DirectorySyncMethod::UnixDirectoryFsync
        };
        assert_eq!(
            report.durability,
            DurabilityTier::SyncedAllArtifactsAndDirectory {
                directory_sync: expected_method
            },
            "the tier names the platform arm that proved the directory flush"
        );
        // The live readback still gates the report (usability, the
        // tier is durability — the two proofs are different things).
        assert!(verify_backup(&dir.output()).is_ok());
    }

    /// (CA-20, Windows) THE AUDIT'S RED EVIDENCE, KEPT AS THE
    /// REGRESSION'S REASON: the read-only-handle directory-sync
    /// idiom the old code swallowed with `let _` measurably FAILS on
    /// Windows (access-denied — a read-only handle cannot flush), so
    /// the destination-directory sync never synced anything, on any
    /// backup, silently. The same directory then syncs through the
    /// platform's real arm — the fix's green half.
    #[cfg(windows)]
    #[test]
    fn the_swallowed_readonly_directory_sync_fails_on_windows_and_the_real_arm_works() {
        let dir = TestDir::new("ca20-readonly-sync");
        let output = dir.output();
        fs::create_dir(&output).unwrap();
        // The old idiom, verbatim: opens, then fails the flush.
        let swallowed = File::open(&output).and_then(|handle| handle.sync_all());
        assert!(
            swallowed.is_err(),
            "the read-only-handle flush must refuse on Windows (the swallowed \
             `let _` synced nothing — the audit's finding, probe-measured)"
        );
        // The platform's real arm on the SAME directory: the
        // backup-semantics write handle flushes.
        assert_eq!(
            sync_directory(&output).unwrap(),
            DirectorySyncMethod::WindowsBackupSemanticsFlush
        );
    }

    /// (CA-20) THE INJECTED SYNC FAILURE, PROPAGATED: a journal-copy
    /// flush that cannot happen (the destination is a pre-existing
    /// directory — the write handle cannot be created) surfaces as
    /// the typed `BackupError::Durability` with the artifact named,
    /// the path carried, and the I/O cause chained — never a
    /// swallowed `let _`, never durable completion on an unproven
    /// flush.
    #[test]
    fn a_failed_journal_copy_flush_propagates_the_durability_refusal() {
        let dir = TestDir::new("ca20-injected-failure");
        let source = dir.0.join("source-journal.t1");
        fs::write(&source, b"journal-bytes").unwrap();
        let destination = dir.0.join("destination-as-directory");
        fs::create_dir(&destination).unwrap();
        let failure = copy_file_synced(&source, &destination)
            .map_err(|e| classify_durability_failure("journal-copy flush", &destination, e))
            .unwrap_err();
        let BackupError::Durability {
            artifact,
            source: cause,
        } = &failure
        else {
            panic!("the failure must classify as Durability, got {failure:?}")
        };
        assert_eq!(artifact, &"journal-copy flush");
        assert!(
            cause.to_string().contains("destination-as-directory"),
            "the carried cause names the failing path: {cause}"
        );
        assert!(std::error::Error::source(&failure).is_some());
        assert!(failure.to_string().contains("journal-copy flush"));
    }

    /// (CA-20) The directory-sync refusal classification: a sync that
    /// cannot run (the directory is absent) classifies as the typed
    /// durability refusal naming the manifest-rename boundary — the
    /// propagation arm `write_manifest` routes through.
    #[test]
    fn a_failed_directory_sync_classifies_the_renamed_manifest_boundary() {
        let dir = TestDir::new("ca20-absent-dir");
        let absent = dir.0.join("never-created");
        let failure = sync_manifest_directories(&absent, sync_directory).unwrap_err();
        let BackupError::Durability { artifact, .. } = &failure else {
            panic!("the failure must classify as Durability, got {failure:?}")
        };
        assert_eq!(
            artifact,
            &"destination-directory sync after the manifest rename"
        );
        assert!(failure.to_string().contains("never reported"));

        #[cfg(unix)]
        {
            let output = dir.output();
            fs::create_dir(&output).unwrap();
            let mut attempts = Vec::new();
            let failure = sync_manifest_directories(&output, |path| {
                attempts.push(path.to_path_buf());
                if path == dir.0 {
                    return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
                }
                sync_directory(path)
            })
            .unwrap_err();
            assert_eq!(attempts, [output, dir.0.clone()]);
            assert!(matches!(
                failure,
                BackupError::Durability {
                    artifact: "backup parent-directory sync",
                    source,
                } if source.kind() == std::io::ErrorKind::PermissionDenied
            ));
        }
    }

    /// (ITEM 6 — plan §2's restore staging discipline) THE RESTORE
    /// PUBLICATION'S SYNC ORDER AND CLASSIFICATION: both
    /// destination parents are flushed, the database's first, and a
    /// failure at either boundary is the typed
    /// [`BackupError::Durability`] naming the restore's own
    /// destination-directory boundary — the manifest rename's
    /// `sync_manifest_directories` pattern, carried to the restore.
    #[test]
    fn the_restore_publication_syncs_both_destination_parents_in_order() {
        let dir = TestDir::new("item6-restore-sync-order");
        let db_destination = dir.0.join("restored.db");
        let journal_destination = dir.0.join("nested").join("restored.t1");
        std::fs::create_dir_all(journal_destination.parent().unwrap()).unwrap();
        let mut attempts = Vec::new();
        let created = [&db_destination as &Path, &journal_destination];
        sync_restore_destinations(&created, None, |path| {
            attempts.push(path.to_path_buf());
            Ok(DirectorySyncMethod::UnixDirectoryFsync)
        })
        .unwrap();
        assert_eq!(
            attempts,
            [
                containing_directory(&db_destination).to_path_buf(),
                containing_directory(&journal_destination).to_path_buf(),
            ],
            "the database's parent flushes first, then the journal's"
        );
        // A failure at the SECOND parent (the journal's — the Unix
        // parent-sync leg) classifies as the typed restore-boundary
        // durability refusal.
        let created = [&db_destination as &Path, &journal_destination];
        let failure = sync_restore_destinations(&created, None, |path| {
            if path == containing_directory(&journal_destination) {
                return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
            }
            Ok(DirectorySyncMethod::UnixDirectoryFsync)
        })
        .unwrap_err();
        assert!(matches!(
            &failure,
            BackupError::Durability { artifact, source }
                if artifact == &"restore destination-directory sync"
                    && source.kind() == std::io::ErrorKind::PermissionDenied
        ));
    }

    /// (ITEM 6) THE ACCOUNTED SYNC REFUSAL: a destination-sync
    /// failure removes every file THIS attempt created (the
    /// all-or-nothing discipline the copy failures follow), and a
    /// removal that itself fails is NAMED in the refusal — the
    /// caller learns exactly what remains on disk, never a silent
    /// leftover and never a masked original cause.
    #[test]
    fn a_failed_restore_destination_sync_accounts_for_every_created_file() {
        let dir = TestDir::new("item6-restore-sync-accounting");
        let db_destination = dir.0.join("restored.db");
        let journal_destination = dir.0.join("restored.t1");
        std::fs::write(&db_destination, b"database bytes").unwrap();
        std::fs::write(&journal_destination, b"journal bytes").unwrap();
        let created = [&db_destination as &Path, &journal_destination];
        let failure = publish_restore_destinations(
            &created,
            None,
            |_| -> Result<DirectorySyncMethod, std::io::Error> {
                Err(std::io::Error::other("injected destination-sync failure"))
            },
        )
        .unwrap_err();
        let BackupError::Durability { artifact, source } = &failure else {
            panic!("the failure classifies as Durability, got {failure:?}")
        };
        assert_eq!(artifact, &"restore destination-directory sync");
        assert!(
            !db_destination.exists() && !journal_destination.exists(),
            "the refusal removed both files the attempt created"
        );
        assert!(
            !source.to_string().contains("could not be removed"),
            "the clean removal adds no leftover accounting: {}",
            source
        );
        // A removal that itself fails (Unix: the parent denies the
        // unlink) is NAMED, and the original cause survives.
        let stubborn = dir.0.join("stubborn");
        std::fs::create_dir(&stubborn).unwrap();
        let stubborn_db = stubborn.join("restored.db");
        let stubborn_journal = stubborn.join("restored.t1");
        std::fs::write(&stubborn_db, b"database bytes").unwrap();
        std::fs::write(&stubborn_journal, b"journal bytes").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&stubborn, std::fs::Permissions::from_mode(0o500)).unwrap();
            let stubborn_created = [&stubborn_db as &Path, &stubborn_journal];
            let failure = publish_restore_destinations(
                &stubborn_created,
                None,
                |_| -> Result<DirectorySyncMethod, std::io::Error> {
                    Err(std::io::Error::other("injected destination-sync failure"))
                },
            )
            .unwrap_err();
            let BackupError::Durability { source, .. } = &failure else {
                panic!("the failure classifies as Durability, got {failure:?}")
            };
            let detail = source.to_string();
            assert!(
                detail.contains("injected destination-sync failure"),
                "the original cause survives the accounting: {detail}"
            );
            assert!(
                detail.contains("could not be removed"),
                "the un-removable file is named: {detail}"
            );
            assert!(stubborn_db.is_file(), "the named file genuinely remains");
            std::fs::set_permissions(&stubborn, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
    }

    /// (SHOULD-FIX 5b, the review's round-trip proof) The derived
    /// per-version maxima are EXACTLY the byte lengths the encoder
    /// produces with every field at its documented bound — the
    /// hand-written wire-length arithmetic and the encoder's field
    /// order cannot have drifted apart (a delta here is a format
    /// defect, never a documentation nit).
    #[test]
    fn the_derived_manifest_maxima_equal_the_max_field_encodings() {
        let head = Hash::from_bytes(&[1u8; 32]).unwrap();
        let zero = Hash::from_bytes(&[0u8; 32]).unwrap();
        let v3_max = Manifest {
            head,
            journal_sha256: head,
            records: 1,
            campaign_id: "c".repeat(MAX_CAMPAIGN_ID as usize),
            last_committed_tx: zero,
            journal_bytes: 1,
            source_journal: "j".repeat(MAX_SOURCE_JOURNAL as usize),
            captured_at_nanos: 1,
            checkpointed: true,
            journal_locked: true,
            head_stable: true,
            bound: None,
            assets: None,
        };
        assert_eq!(
            manifest_bytes(&v3_max).len() as u64,
            MANIFEST_V3_MAX_BYTES,
            "the v3 maximum is the max-field encoding's own length"
        );
        let v4_max = Manifest {
            bound: Some(BoundSetProvenance {
                founding: head,
                root_id: head,
                logical_root: "r".repeat(MAX_BOUND_LOCATION as usize),
                selected_generation: "g".repeat(MAX_SELECTED_GENERATION as usize),
                dependency_generations: vec![
                    "d".repeat(MAX_GENERATION_NAME as usize);
                    MAX_DEPENDENCY_GENERATIONS as usize
                ],
            }),
            ..v3_max
        };
        assert_eq!(
            manifest_bytes(&v4_max).len() as u64,
            MANIFEST_V4_MAX_BYTES,
            "the v4 maximum is the max-field encoding's own length"
        );
        let v5_max = Manifest {
            assets: Some(AssetSection {
                references: (0..MAX_MANIFEST_ASSETS)
                    .map(|index| ManifestAsset {
                        identity: Hash::from_bytes(&[index as u8; 32]).unwrap(),
                        kind: crate::app::AssetKind::StaticMesh,
                        length: u64::MAX,
                    })
                    .collect(),
                scope: crate::app::AssetInventoryScope::HeadAndRetainedUndo {
                    revisions_walked: u64::MAX,
                },
            }),
            ..v4_max
        };
        assert_eq!(
            manifest_bytes(&v5_max).len() as u64,
            MANIFEST_V5_MAX_BYTES,
            "the v5 maximum is the max-field encoding's own length"
        );
    }
}
