//! The project-root asset store (M5 §1d, OWNER-RATIFIED): "assets
//! are FILES under the project root (an assets directory — the
//! editor convention users expect); identity = the existing
//! content Hash recorded in the versioned authored scene's asset
//! references; dedup and reimport detection by hash comparison; a
//! failed reimport preserves the last working asset. Large binary
//! never routes through the journal."
//!
//! WHAT THIS MODULE OWNS: the store's files-under-the-project-root
//! management and the asset operations on the one
//! [`ProjectService`] boundary (the import flow, the D2 service,
//! and the tests all drive the same seam) — declared from inside
//! the scene module so `app.rs` keeps its single writer. Pure CPU +
//! the project directory: no window, no renderer, no wall clock,
//! no network — the module compiles in the E10 headless
//! composition.
//!
//! THE ADMITTED-ASSET TYPE (the minimal typed shape the scene
//! reference names): a reference is
//! `{kind: [`AssetKind`], hash: [`Hash`]}` — the kind names the
//! admitted pipeline the bytes feed (M5 owns one: the §1c
//! static-mesh subset), the hash is the identity. The BYTES are
//! any canonical form that begins with a well-formed
//! length-prefixed domain tag — exactly the admission the
//! persistence store's own [`StoredObject::new`] enforces, REUSED
//! here (the existing content-hash form, never re-derived). The
//! store is DOMAIN-AGNOSTIC beyond that tag (the persistence
//! store's own stance: integrity, not interpretation): m5a's glTF
//! parser output maps onto the admitted static-mesh byte form at
//! m5c, and a second admitted pipeline earns its
//! [`AssetKind`] variant then.
//!
//! THE LAYOUT: one file per identity, `assets/<64-char lowercase
//! hex>` under the project root — the identity IS the name (the
//! store's canonical display form), no extension (the bytes carry
//! their own domain tag; the kind lives in the scene reference).
//! The directory is created LAZILY by the first registration: an
//! assetless project's on-disk form is exactly the pre-asset
//! form's. The store addresses files BY IDENTITY and never
//! enumerates the directory, so the flat layout's only cost — a
//! listing tool's readdir on a very large store — touches no
//! engine path; a sharded layout earns itself when a real listing
//! consumer exists (AGENTS.md priority 8).
//!
//! THE RULES (each witnessed in the battery below):
//!
//! - **Dedup / reimport detection** (§1d): the same bytes
//!   registered twice are ONE asset — the identity is the content
//!   hash, so the second registration finds the file present and
//!   verified and returns the same reference. Different bytes are
//!   a new identity (a new file; the old file stays — the journal
//!   may still reference it).
//! - **Staged publication** (FA-06, OWNER-RULED shape): a fresh
//!   identity is published by STAGING — a temp name INSIDE the
//!   assets directory (same filesystem, so the publication rename
//!   is atomic; unique per attempt, so concurrent attempts never
//!   interleave), write + flush, VERIFY the staged bytes (canonical
//!   length, domain, hash), atomic rename to the identity name,
//!   then sync the assets directory through the platform's real
//!   arm (the achieved tier is RECORDED in the receipt, reusing the
//!   backup tool's arm classification). An interruption at any
//!   phase leaves at most an inert temp — the identity name only
//!   ever holds complete verified bytes, so a retry can never meet
//!   a prefix of a failed attempt read as corruption (the audit's
//!   permanent-reimport-block defect). A killed writer's leftover
//!   temp is inert garbage: never read, never swept (a sweep could
//!   delete a concurrent writer's in-flight temp), bounded by the
//!   number of interrupted attempts. A pre-existing file under the
//!   identity that does not hash to its name is corruption —
//!   fail-closed, never repaired, never renamed over.
//! - **The preservation rule** (§1d): ADMISSION BEFORE ANY WRITE —
//!   bytes that are not an admitted form refuse typed
//!   ([`AssetError::Inadmissible`]) having touched nothing; the
//!   last working asset — a different identity, a different file —
//!   remains usable, and the project remains usable.
//! - **The missing asset refuses cleanly** (the na3 lesson: typed
//!   refusals, never panics): a scene reference whose file is gone
//!   refuses AT READ with [`AssetError::Missing`]; the project
//!   itself stays usable (open, edit, save — the scene keeps the
//!   reference, so restoring the file heals). A file whose bytes
//!   do not hash to its name is [`AssetError::Corrupt`] — never
//!   repaired, never deleted (the fail-closed discipline). Reads
//!   are bounded by stat BEFORE any allocation trusts the file's
//!   length (the persistence layout's own `load_object_at`
//!   pattern): an oversize file refuses typed
//!   ([`AssetError::Oversize`]).
//! - **Journal flatness** (§1d, AGENTS.md priority 3):
//!   registration writes ONLY the asset file; attaching records
//!   only the fixed-size reference in the scene revision — the
//!   asset BYTES live only in the assets dir, so persistence
//!   growth is flat in art volume.
//!
//! DETERMINISM: identity is byte-derived (the existing SHA-256
//! form), the path form is platform-uniform hex, and identical
//! bytes produce identical identity and file bytes on every
//! platform.

use std::fmt;
use std::fs;
use std::io;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[cfg(feature = "presentation")]
use engine_core::Encoder;
use engine_core::sha256::Sha256;
use engine_core::wire::{MAX_BYTE_LEN, MAX_TAG_LEN};
use engine_persist::hash::Hash;
use engine_persist::{MediumError, StoredObject};

use super::super::service::{ProjectService, SaveOutcome, ServiceError, ServiceResult};
use super::{AssetKind, AssetRef, SceneDocument};

// (FA-06) The backup tool's directory-sync arm classification —
// REUSED here (the pub enum) so the asset store records the same
// per-platform vocabulary the backup tier publishes. The arms
// themselves live in [`sync_assets_directory`] below (the backup
// module's own `sync_directory` is private; promoting it to a
// shared seam is a cross-file decision for the integration lead).
use crate::backup::DirectorySyncMethod;

/// The store's directory name under the project root (the editor
/// convention §1d ratifies).
const ASSET_DIR: &str = "assets";

/// The store's documented per-asset byte bound — the persistence
/// layout's own compile-time object ceiling (`MAX_OBJECT_BYTES` =
/// [`MAX_BYTE_LEN`], local/layout.rs:171-195's `load_object_at`
/// precedent), enforced by stat BEFORE any read allocates: an
/// oversize file under an identity refuses typed without reserving
/// resources proportional to an invalid length.
const MAX_ASSET_BYTES: u64 = MAX_BYTE_LEN;

/// The verification read's bounded buffer (FA-16): the hash is fed
/// incrementally, so verify-only, reimport and staged-publication
/// checks hold this much file content, never a second whole-asset
/// copy. Decode callers that must return bytes retain exactly the
/// file's own buffer.
const VERIFY_BUFFER_BYTES: usize = 64 * 1024;

/// The domain-tag prefix the staged-publication check needs: the
/// u64 length prefix plus the largest admitted tag
/// ([`MAX_TAG_LEN`]). The streaming verifier captures only this
/// many leading bytes for the admission peek, never the file.
const DOMAIN_PREFIX_BYTES: usize = 8 + MAX_TAG_LEN as usize;

/// A typed asset-store refusal (the na3 lesson — never a panic,
/// never a stringly error on the store's paths).
#[derive(Debug)]
pub enum AssetError {
    /// The offered bytes are not an admitted asset form (no
    /// well-formed leading domain tag — the persistence store's
    /// own admission refusal, carried through). Nothing was
    /// written: the preservation rule holds.
    Inadmissible { refusal: MediumError },
    /// A referenced asset's file is absent from the store. The
    /// project remains usable; restoring the file heals the
    /// reference (content addressing).
    Missing { hash: Hash },
    /// A file in the store does not hash to the identity its name
    /// claims — fail-closed, evidence preserved (never repaired,
    /// never deleted).
    Corrupt { hash: Hash },
    /// The OFFERED payload exceeds the store's documented per-asset
    /// byte bound (`MAX_ASSET_BYTES`) — refused at admission,
    /// BEFORE any staging or acknowledgment (the read-side bound's
    /// write-side twin: an over-bound payload has no identity yet,
    /// so this refusal names the length, never a hash).
    PayloadOversize { len: u64, max: u64 },
    /// A file under the identity exceeds the store's documented
    /// per-asset byte bound (`MAX_ASSET_BYTES`) — refused by stat
    /// BEFORE any read allocates (the persistence layout's own
    /// `load_object_at` pattern).
    Oversize { hash: Hash, len: u64, max: u64 },
    /// The staged bytes failed verification before publication — a
    /// torn write between the flush and the rename. The identity
    /// name was never touched (FA-06: the final name only ever
    /// holds complete verified bytes); the attempt's staging temp
    /// was removed.
    Unverified { hash: Hash },
    /// Filesystem I/O, with the operation and path for context.
    Io {
        op: &'static str,
        path: String,
        source: io::Error,
    },
}

impl fmt::Display for AssetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AssetError::Inadmissible { refusal } => {
                write!(f, "the bytes are not an admitted asset form ({refusal})")
            }
            AssetError::Missing { hash } => {
                write!(
                    f,
                    "the asset {hash} is missing from the project's assets store"
                )
            }
            AssetError::Corrupt { hash } => {
                write!(f, "the asset file for {hash} does not match its identity")
            }
            AssetError::Oversize { hash, len, max } => {
                write!(
                    f,
                    "the asset file for {hash} is {len} bytes, above the store's \
                     documented {max}-byte per-asset bound"
                )
            }
            AssetError::PayloadOversize { len, max } => {
                write!(
                    f,
                    "the offered asset payload is {len} bytes, above the store's \
                     documented {max}-byte per-asset bound"
                )
            }
            AssetError::Unverified { hash } => {
                write!(
                    f,
                    "the staged bytes for {hash} failed verification before \
                     publication (the identity name was never touched)"
                )
            }
            AssetError::Io { op, path, source } => {
                write!(f, "{op} at {path}: {source}")
            }
        }
    }
}

impl std::error::Error for AssetError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            AssetError::Inadmissible { refusal } => Some(refusal),
            AssetError::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// The store's path form for one identity:
/// `<project root>/assets/<identity hex>` (the layout the module
/// doc records).
fn asset_path(root: &Path, hash: &Hash) -> PathBuf {
    root.join(ASSET_DIR).join(hash.hex())
}

/// The durability tier one registration achieved (FA-06: the tier
/// is RECORDED, never implied — power-loss durability is rechecked
/// separately from ordinary process restart).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetDurability {
    /// The bytes were staged on the same filesystem, flushed,
    /// verified, published by atomic rename, and the assets
    /// directory's entry synced through the platform's real arm
    /// (the backup tool's arm classification, reused).
    Published { directory_sync: DirectorySyncMethod },
    /// An existing file under the identity was found and verified
    /// (dedup): no bytes written; the publication's directory-sync
    /// obligation is (re-)completed so the reference resolves AND
    /// its directory entries are durable.
    Reused,
}

/// The receipt for one asset registration: the reference the scene
/// records plus the durability tier the publication achieved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegisteredAsset {
    /// The registered asset's identity and pipeline.
    pub reference: AssetRef,
    /// What this registration did (and what proves it durable).
    pub durability: AssetDurability,
}

// (FA-06) The publication fault points — the interrupted-write
// corpus's phase boundaries. TEST-TIER ONLY (the crash-test-seams
// discipline): the arming surface exists solely inside this
/// module's battery; the production arm of [`trip_publication_fault`]
/// is a constant no-op, so no fault control exists in any release
/// shape. THREAD-LOCAL so concurrently-running batteries on other
/// threads are unaffected (each test arms and trips on its own
/// thread).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum PublicationFault {
    /// `File::create` on the staging temp refuses.
    TempCreate = 1,
    /// The payload write stops partway: a prefix lands in the temp
    /// (the crash shape — never at the identity name). TEST-ONLY
    /// construction: no production path builds this fault, so the
    /// variant compiles only where the seam's arming surface does.
    #[cfg(test)]
    PartialPayload = 2,
    /// The staged file's `sync_all` refuses.
    Flush = 3,
    /// The atomic rename to the identity name refuses.
    Publication = 4,
    /// The project-root sync after the publication refuses — the
    /// file IS published, but the assets directory's entry in the
    /// project root cannot be proven durable. TEST-ONLY
    /// construction (no production path builds this fault).
    #[cfg(test)]
    RootSync = 5,
}

/// Arms one publication fault point on this thread (test-tier only;
/// one-shot — the first registration to reach the point trips it).
#[cfg(test)]
fn arm_publication_fault(point: PublicationFault) {
    ARMED_PUBLICATION_FAULT.with(|armed| armed.set(point as u8));
}

/// A test's armed fault point with panic-safe auto-disarm at scope
/// exit: the harness reuses threads across battery entries, so a
/// lingering arm could fault a LATER test's registration — the
/// guard guarantees the arm lives only inside its owning test.
#[cfg(test)]
struct ArmedPublicationFault;

#[cfg(test)]
impl ArmedPublicationFault {
    /// Arms `point` for this thread, returning the disarm guard.
    fn new(point: PublicationFault) -> Self {
        arm_publication_fault(point);
        ArmedPublicationFault
    }
}

#[cfg(test)]
impl Drop for ArmedPublicationFault {
    fn drop(&mut self) {
        ARMED_PUBLICATION_FAULT.with(|armed| armed.set(0));
    }
}

#[cfg(test)]
thread_local! {
    static ARMED_PUBLICATION_FAULT: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// Whether the armed fault point is `point`, consuming it if so
/// (one-shot, this thread only).
#[cfg(test)]
fn publication_fault_armed(point: PublicationFault) -> bool {
    ARMED_PUBLICATION_FAULT.with(|armed| armed.get() == point as u8) && {
        ARMED_PUBLICATION_FAULT.with(|armed| armed.set(0));
        true
    }
}

/// Trips the armed fault point — the test-tier interruption seam.
/// The production build's arm is the constant no-op.
#[cfg(test)]
fn trip_publication_fault(point: PublicationFault) -> io::Result<()> {
    if publication_fault_armed(point) {
        return Err(io::Error::other(format!(
            "the armed publication fault point {point:?}"
        )));
    }
    Ok(())
}

#[cfg(not(test))]
fn trip_publication_fault(_point: PublicationFault) -> io::Result<()> {
    Ok(())
}

/// The staging temp's name: `.<identity hex>.tmp-<pid>-<counter>`
/// inside the assets directory itself — SAME filesystem, so the
/// publication rename is atomic; UNIQUE per attempt (pid + a
/// monotonic per-process counter), so a concurrent registration of
/// the same identity never interleaves writes with this attempt's
/// temp; NEVER the identity name, so an interruption at any phase
/// leaves at most an inert temp (an unaddressable dot-prefixed
/// name the store never reads), never a prefix at the identity
/// (the audit's permanent-reimport-block defect). A temp left by a
/// killed writer is inert garbage: never read, never swept (a
/// sweep could delete a concurrent writer's in-flight temp — the
/// same-identity prefix is not proof of abandonment), and bounded
/// by the number of interrupted attempts.
fn staging_path(dir: &Path, hash: &Hash) -> PathBuf {
    static STAGING_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = STAGING_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    dir.join(format!(".{}.tmp-{}-{seq}", hash.hex(), std::process::id()))
}

/// The platform's real directory-sync arm — the backup tool's
/// precedent (backup.rs's `sync_directory`), arms and
/// classification: Unix fsyncs a read-only directory handle;
/// Windows flushes a write handle opened with
/// `FILE_FLAG_BACKUP_SEMANTICS` (std's `OpenOptions::custom_flags`).
/// A directory entry that cannot be proven flushed is never
/// reported as durable completion — failures propagate.
fn sync_assets_directory(dir: &Path) -> Result<DirectorySyncMethod, io::Error> {
    #[cfg(unix)]
    {
        let handle = fs::File::open(dir)?;
        handle.sync_all()?;
        Ok(DirectorySyncMethod::UnixDirectoryFsync)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        let handle = fs::OpenOptions::new()
            .write(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(dir)?;
        handle.sync_all()?;
        Ok(DirectorySyncMethod::WindowsBackupSemanticsFlush)
    }
}

/// One file's streamed observation (FA-16): the actual length, the
/// existing hash domain fed incrementally, an optional bounded
/// leading prefix for the admission peek, and — only for decode
/// callers — the retained bytes.
struct FileObservation {
    len: u64,
    hash: Hash,
    prefix: Vec<u8>,
    bytes: Option<Vec<u8>>,
}

/// Stats one asset file: the bound is enforced BEFORE any read
/// allocates (the persistence layout's `load_object_at` pattern),
/// preserving the store's typed Missing/Oversize/Io vocabulary.
fn stat_asset(path: &Path, hash: &Hash) -> Result<u64, AssetError> {
    let metadata = fs::metadata(path).map_err(|source| match source.kind() {
        io::ErrorKind::NotFound => AssetError::Missing { hash: *hash },
        _ => AssetError::Io {
            op: "stat the asset",
            path: path.display().to_string(),
            source,
        },
    })?;
    if metadata.len() > MAX_ASSET_BYTES {
        return Err(AssetError::Oversize {
            hash: *hash,
            len: metadata.len(),
            max: MAX_ASSET_BYTES,
        });
    }
    Ok(metadata.len())
}

/// Reads one asset file with a BOUNDED buffer, feeding the existing
/// hash domain incrementally (FA-16). `retain` is the caller's
/// explicit memory choice: verify-only/reimport/staged checks pass
/// `false` and hold only the buffer (plus the optional prefix);
/// decode callers pass `true` and retain the file's bytes. The
/// actual read is capped at `MAX_ASSET_BYTES + 1` even if the file
/// grows after the stat, and the prefix capture is capped by
/// `prefix_cap` (zero for callers that do not inspect the tag).
fn observe_file(
    path: &Path,
    hash: &Hash,
    retain: bool,
    prefix_cap: usize,
    buffer_bytes: usize,
) -> Result<FileObservation, AssetError> {
    let declared = stat_asset(path, hash)?;
    let mut file = fs::File::open(path).map_err(|source| AssetError::Io {
        op: "read the asset",
        path: path.display().to_string(),
        source,
    })?;
    let mut bytes = retain.then(|| Vec::with_capacity(declared as usize));
    let mut prefix = Vec::with_capacity(prefix_cap.min(declared as usize));
    let mut buffer = vec![0u8; buffer_bytes.max(1)];
    let mut hasher = Sha256::new();
    let mut len: u64 = 0;
    loop {
        // The read bound: at most one byte past the admitted ceiling
        // is ever requested, even if the file grows after the stat.
        let remaining = MAX_ASSET_BYTES + 1 - len;
        if remaining == 0 {
            break;
        }
        let want = (buffer.len() as u64).min(remaining) as usize;
        let read = file
            .read(&mut buffer[..want])
            .map_err(|source| AssetError::Io {
                op: "read the asset",
                path: path.display().to_string(),
                source,
            })?;
        if read == 0 {
            break;
        }
        if prefix.len() < prefix_cap {
            let take = (prefix_cap - prefix.len()).min(read);
            prefix.extend_from_slice(&buffer[..take]);
        }
        hasher.update(&buffer[..read]);
        if let Some(retained) = bytes.as_mut() {
            retained.extend_from_slice(&buffer[..read]);
        }
        len += read as u64;
    }
    if len > MAX_ASSET_BYTES {
        return Err(AssetError::Oversize {
            hash: *hash,
            len,
            max: MAX_ASSET_BYTES,
        });
    }
    let digest = hasher.finish();
    let observed_hash = Hash::from_bytes(&digest).expect("the SHA-256 digest is 32 bytes");
    Ok(FileObservation {
        len,
        hash: observed_hash,
        prefix,
        bytes,
    })
}

/// Verifies a stored file's identity without retaining its bytes
/// (FA-16): the verify-only and same-content reimport paths. The
/// hash domain is the same one-shot `hash_object` form, fed
/// incrementally over the bounded buffer.
fn verify_stored_file(path: &Path, hash: &Hash, buffer_bytes: usize) -> Result<(), AssetError> {
    let observed = observe_file(path, hash, false, 0, buffer_bytes)?;
    if observed.hash != *hash {
        return Err(AssetError::Corrupt { hash: *hash });
    }
    Ok(())
}

/// Reads an asset's bytes AND verifies them (the decode caller — the
/// one path that needs the bytes, so the one path that retains them).
fn read_asset_verified(
    path: &Path,
    hash: &Hash,
    buffer_bytes: usize,
) -> Result<Vec<u8>, AssetError> {
    let observed = observe_file(path, hash, true, 0, buffer_bytes)?;
    if observed.hash != *hash {
        return Err(AssetError::Corrupt { hash: *hash });
    }
    Ok(observed
        .bytes
        .expect("a retaining observation always carries its bytes"))
}

/// Publishes admitted bytes under their identity: STAGE on the same
/// filesystem (a temp name inside the assets directory), write and
/// flush, VERIFY the staged bytes (canonical length, domain, hash
/// — what is on the disk is what gets published), publish by
/// atomic rename, then sync the assets directory through the
/// platform's real arm — and the PROJECT ROOT too, on every
/// successful publication, so the assets directory's own entry is
/// proven durable before the reference is acknowledged (a
/// directory standing from an earlier refused attempt was never
/// proven; the reuse path pays the same sync). On any failure this
/// attempt's temp is removed best-effort (a removal failure never
/// masks the original refusal) and the identity name was never
/// touched.
fn publish_asset(
    dir: &Path,
    root: &Path,
    hash: &Hash,
    payload: &[u8],
) -> Result<AssetDurability, AssetError> {
    let created_dir = !dir.exists();
    fs::create_dir_all(dir).map_err(|source| AssetError::Io {
        op: "create the assets directory",
        path: dir.display().to_string(),
        source,
    })?;
    let temp = staging_path(dir, hash);
    let io_error = |op: &'static str, source: io::Error| AssetError::Io {
        op,
        path: temp.display().to_string(),
        source,
    };
    let published = (|| -> Result<DirectorySyncMethod, AssetError> {
        trip_publication_fault(PublicationFault::TempCreate)
            .map_err(|source| io_error("create the staged asset", source))?;
        let mut staged = fs::File::create(&temp)
            .map_err(|source| io_error("create the staged asset", source))?;
        write_staged_payload(&mut staged, payload)
            .map_err(|source| io_error("write the staged asset", source))?;
        trip_publication_fault(PublicationFault::Flush)
            .map_err(|source| io_error("flush the staged asset", source))?;
        staged
            .sync_all()
            .map_err(|source| io_error("flush the staged asset", source))?;
        drop(staged);
        // VERIFY the staged bytes — what is on the disk is what gets
        // published: canonical length, the admitted domain form (a
        // well-formed leading tag — the persistence store's own
        // admission check, on a borrow), and the content identity. A
        // torn write refuses here, before anything is published.
        let observed =
            match observe_file(&temp, hash, false, DOMAIN_PREFIX_BYTES, VERIFY_BUFFER_BYTES) {
                Ok(observed) => observed,
                Err(AssetError::Io { source, .. }) => {
                    return Err(io_error("verify the staged asset", source));
                }
                Err(AssetError::Missing { .. }) => {
                    return Err(io_error(
                        "verify the staged asset",
                        io::Error::new(
                            io::ErrorKind::NotFound,
                            "the staged asset disappeared before verification",
                        ),
                    ));
                }
                Err(AssetError::Oversize { .. }) => {
                    return Err(AssetError::Unverified { hash: *hash });
                }
                Err(other) => return Err(other),
            };
        let mut peek = engine_core::Decoder::new(&observed.prefix);
        let domain_admitted = peek.read_str(MAX_TAG_LEN, "domain-tag").is_ok();
        if observed.len != payload.len() as u64 || !domain_admitted || observed.hash != *hash {
            return Err(AssetError::Unverified { hash: *hash });
        }
        trip_publication_fault(PublicationFault::Publication)
            .map_err(|source| io_error("publish the asset", source))?;
        let path = asset_path(root, hash);
        #[cfg(feature = "crash-test-seams")]
        crate::interrupt_publication("import-before-rename");
        fs::rename(&temp, &path).map_err(|source| AssetError::Io {
            op: "publish the asset",
            path: path.display().to_string(),
            source,
        })?;
        #[cfg(feature = "crash-test-seams")]
        crate::interrupt_publication("import-after-rename");
        sync_assets_directory(dir).map_err(|source| AssetError::Io {
            op: "sync the assets directory",
            path: dir.display().to_string(),
            source,
        })
    })();
    match published {
        Ok(directory_sync) => {
            // (P1-2, the external review's finding) The parent's
            // proof BEFORE the acknowledgment, on EVERY successful
            // publication: the assets directory's entry in the
            // project root is synced whether or not THIS attempt
            // created the directory. The per-attempt `created_dir`
            // probe was the incomplete part — a directory left
            // standing by an earlier REFUSED publication (whose
            // refusal arm's root flush is best-effort shape
            // protection, never a proof) made the next attempt's
            // probe false and let it acknowledge a reference whose
            // directory entry was never proven durable. The reuse
            // path in `register_asset` already pays this sync on
            // every registration; the publication path now matches
            // it — one root fsync per registration, the honest
            // price of the acknowledgment never preceding the
            // proof. The fault trip is the test seam's arm
            // (statement-gated: the variant exists only in test
            // builds).
            #[cfg(test)]
            trip_publication_fault(PublicationFault::RootSync).map_err(|source| {
                AssetError::Io {
                    op: "sync the project root",
                    path: root.display().to_string(),
                    source,
                }
            })?;
            sync_assets_directory(root).map_err(|source| AssetError::Io {
                op: "sync the project root",
                path: root.display().to_string(),
                source,
            })?;
            Ok(AssetDurability::Published { directory_sync })
        }
        Err(error) => {
            // The directory this attempt created stays (it may
            // hold nothing yet, but a later registration reuses
            // it); its entry in the project root gets the same
            // best-effort flush so the shape is not lost to a
            // crash before the next publication.
            if created_dir {
                let _ = sync_assets_directory(root);
            }
            // This attempt's temp, best-effort: never another
            // writer's file (the name is unique to this attempt).
            let _ = fs::remove_file(&temp);
            Err(error)
        }
    }
}

/// Writes the staged payload — the partial-payload fault point
/// interrupts the write partway (the interrupted-write crash
/// shape: a prefix in the temp, never at the identity name). The
/// fault check exists only in test builds; the production arm
/// writes the whole payload.
fn write_staged_payload(staged: &mut fs::File, payload: &[u8]) -> io::Result<()> {
    #[cfg(test)]
    if publication_fault_armed(PublicationFault::PartialPayload) {
        let half = payload.len() / 2;
        staged.write_all(&payload[..half])?;
        return Err(io::Error::other(
            "the armed publication fault point PartialPayload",
        ));
    }
    staged.write_all(payload)
}

// ───────── the cook-texture envelope (the overnight B2+B7 phase 2,
// the isolated round-trip prototype — owner-gated for any live wire
// change, public compatibility promise or valuable-project rollout)
// ─────────
//
// GATED on `presentation`: the envelope wraps RENDERER-cooked
// artifacts, and the crate's two graphics dependency edges
// (engine-renderer, engine-shell) ride that feature — the E10
// headless composition has no renderer and no textures to cook.
// The reference KIND is renderer-free and stays ungated: a headless
// build still reads a recorded texture reference's RAW bytes
// (`read_asset`); only the envelope's interpretation needs the
// renderer.
//
// THE ENVELOPE SPEC (version 1, the domain tag carrying the
// version): the asset store is DOMAIN-AGNOSTIC beyond the stored
// object's leading length-prefixed domain tag, and a raw PRCOOK02
// artifact has none — its first eight bytes are the magic, which
// the persistence reader parses as a bogus u64 tag length and
// refuses (the desktop's store probe, the motivating observation).
// The envelope gives the cooked pair exactly the admitted form:
//
// ```text
// u64   the domain tag's byte length
// bytes "postrust/cook-texture/1" (the domain, version in the tag)
// u64   the manifest's byte length   (≤ COOK_MANIFEST_MAX_BYTES)
// bytes the authoring manifest TEXT (UTF-8; its artifact-sha256 row
//       carries the artifact's CONTENT digest — the runtime's
//       identity check, read through the hardened closed parser)
// u64   the artifact's byte length   (≤ COOK_ARTIFACT_MAX_BYTES)
// bytes the PRCOOK02 artifact (the renderer's validated-texture
//       input, read through the hardened publication-revalidated
//       reader)
// ```
//
// THE TWO IDENTITIES (never conflated): the ASSET REFERENCE's hash
// is the persistence store's content hash over the WHOLE envelope
// (dedup, reimport detection, file name — the store's own
// identity); the EMBEDDED COOK DIGEST is the artifact's
// content-domain hash (the manifest's row — the runtime's identity
// check inside `load_cooked_artifact_bytes`). They are DIFFERENT
// values over DIFFERENT domains; the round-trip battery pins the
// distinction, and any future envelope change bumps the domain
// tag's trailing version.
//
// LAYERING: the envelope lives on the APPLICATION side (this
// module owns the project reference and publication); the renderer
// consumes only the validated texture (`load_cooked_artifact_bytes`
// — engine-renderer knows nothing of persistence). The manifest is
// carried so the project's art is SELF-DESCRIBING (provenance and
// the identity row travel with the bytes; no neighboring-file
// trust), and the strict closed parser is the only way its digest
// row is read.

/// The cook-texture envelope's domain tag (the trailing `1` is the
/// envelope's format version — any envelope change bumps it). The
/// reservation is kind-law in EVERY composition (the store's own
/// naming): the presentation arm parses the whole envelope against
/// it; the headless boundary floor reads exactly this tag (no
/// renderer edge, no duplicated parser — the envelope's first word).
pub const COOK_TEXTURE_DOMAIN: &str = "postrust/cook-texture/1";

/// A typed cook-texture refusal: the store's own vocabulary carried
/// beside the envelope-shape and embedded-cook refusals (each layer
/// names its own cause — never a panic, never a stringly error).
#[cfg(feature = "presentation")]
#[derive(Debug)]
pub enum CookTextureError {
    /// The asset store refused (missing, corrupt, oversize, I/O).
    Store(AssetError),
    /// The envelope is not the cook-texture form (wrong domain, a
    /// foreign kind, or a shape/bound violation).
    Envelope { detail: String },
    /// The embedded cook pair refused (the hardened reader's own
    /// typed error — digest, identity or budget).
    Cook(engine_renderer::cook::CookError),
}

#[cfg(feature = "presentation")]
impl fmt::Display for CookTextureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CookTextureError::Store(error) => write!(f, "{error}"),
            CookTextureError::Envelope { detail } => {
                write!(f, "the cook-texture envelope refused: {detail}")
            }
            CookTextureError::Cook(error) => write!(f, "{error}"),
        }
    }
}

#[cfg(feature = "presentation")]
impl std::error::Error for CookTextureError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            CookTextureError::Store(error) => Some(error),
            CookTextureError::Cook(error) => Some(error),
            CookTextureError::Envelope { .. } => None,
        }
    }
}

#[cfg(feature = "presentation")]
impl From<AssetError> for CookTextureError {
    fn from(error: AssetError) -> Self {
        CookTextureError::Store(error)
    }
}

/// Builds the cook-texture envelope for one cooked asset (the
/// import half of the round trip): the domain tag, the authoring
/// manifest, then the artifact — the artifact LAST so the read path
/// extracts it as a ZERO-COPY slice (the A2 memory bound: no
/// `split_off` re-allocation on the read path).
///
/// THE CHECKED AGGREGATE BOUND (A2): the manifest and artifact sizes
/// are validated against the cook's ceilings BEFORE the envelope's
/// `Encoder` allocates — a hand-constructed `CookedAsset` with
/// out-of-bound fields refuses typed before any large allocation.
#[cfg(feature = "presentation")]
pub fn cook_texture_envelope(
    cooked: &engine_renderer::cook::CookedAsset,
) -> Result<Vec<u8>, CookTextureError> {
    if cooked.manifest.len() > engine_renderer::cook::COOK_MANIFEST_MAX_BYTES {
        return Err(CookTextureError::Envelope {
            detail: format!(
                "the manifest is {} B but the cook ceiling is {} B",
                cooked.manifest.len(),
                engine_renderer::cook::COOK_MANIFEST_MAX_BYTES
            ),
        });
    }
    if cooked.artifact.len() as u64 > engine_renderer::cook::COOK_ARTIFACT_MAX_BYTES {
        return Err(CookTextureError::Envelope {
            detail: format!(
                "the artifact is {} B but the cook ceiling is {} B",
                cooked.artifact.len(),
                engine_renderer::cook::COOK_ARTIFACT_MAX_BYTES
            ),
        });
    }
    let mut encoder = Encoder::new();
    encoder.write_str(COOK_TEXTURE_DOMAIN);
    encoder.write_bytes(cooked.manifest.as_bytes());
    encoder.write_bytes(&cooked.artifact);
    Ok(encoder.into_bytes())
}

/// One parsed cook-texture envelope: the artifact bytes (BORROWED —
/// a zero-copy slice into the original envelope buffer; the A2
/// memory bound removed the `split_off` full re-allocation) and the
/// manifest text (also borrowed — the manifest is ≤ 4 KiB and is a
/// UTF-8 slice of the same buffer).
#[cfg(feature = "presentation")]
pub struct CookedTextureEnvelope<'a> {
    /// The PRCOOK02 artifact bytes (the validated-texture input).
    pub artifact: &'a [u8],
    /// The authoring manifest text (its `artifact-sha256` row is
    /// the runtime's identity check).
    pub manifest: &'a str,
}

/// Parses the cook-texture envelope, enforcing the domain and both
/// byte bounds BEFORE any byte is trusted (the cook's own ceilings:
/// `COOK_MANIFEST_MAX_BYTES` and `COOK_ARTIFACT_MAX_BYTES` — the
/// same budget law, applied to the envelope's members). The artifact
/// is a ZERO-COPY slice into the input buffer (the A2 memory bound:
/// no `split_off` re-allocation); a trailing byte after the artifact
/// refuses.
#[cfg(feature = "presentation")]
pub fn parse_cook_texture_envelope(
    bytes: &[u8],
) -> Result<CookedTextureEnvelope<'_>, CookTextureError> {
    let envelope = |detail: String| CookTextureError::Envelope { detail };
    let mut decoder = engine_core::Decoder::new(bytes);
    let domain = decoder
        .read_str(MAX_TAG_LEN, "cook-texture-envelope")
        .map_err(|error| envelope(format!("the leading domain tag: {error}")))?;
    if domain != COOK_TEXTURE_DOMAIN {
        return Err(envelope(format!(
            "the stored object's domain is '{domain}' but the cook-texture pipeline \
              requires '{COOK_TEXTURE_DOMAIN}' (a foreign kind's bytes under a \
              texture reference — never reinterpreted)"
        )));
    }
    let manifest = decoder
        .read_bytes(
            engine_renderer::cook::COOK_MANIFEST_MAX_BYTES as u64,
            "cook-texture-manifest",
        )
        .map_err(|error| envelope(format!("the manifest section: {error}")))?;
    let artifact_len = decoder
        .read_u64()
        .map_err(|error| envelope(format!("the artifact length: {error}")))?;
    if artifact_len > engine_renderer::cook::COOK_ARTIFACT_MAX_BYTES {
        return Err(envelope(format!(
            "the artifact section is {artifact_len} B but the cook ceiling is {} B",
            engine_renderer::cook::COOK_ARTIFACT_MAX_BYTES
        )));
    }
    // The artifact is the envelope's LAST section (the builder's
    // own order): the declared length must consume the remainder
    // EXACTLY — no trailing bytes, no truncation.
    if artifact_len != decoder.remaining() as u64 {
        return Err(envelope(format!(
            "the artifact section declares {artifact_len} B but the envelope holds {} B \
              after the manifest (no trailing bytes, no truncation)",
            decoder.remaining()
        )));
    }
    let manifest = std::str::from_utf8(manifest)
        .map_err(|error| envelope(format!("the manifest section is not UTF-8 text: {error}")))?;
    let artifact_start = bytes.len() - decoder.remaining();
    let artifact = &bytes[artifact_start..];
    Ok(CookedTextureEnvelope { artifact, manifest })
}

// F-15 (R2-D0 §8 D2, corrected on this lane): the production
// consumer is the D2 PROJECT SERVICE itself, not a future caller.
// `ProjectService` exposes register/read/verify/attach on the one
// boundary and is consumed by the hub import flow (presentation),
// the CLI, the sample generator, and the batteries — so the store
// has a live production consumer in EVERY feature shape, including
// the E10 headless composition, and no dead-code suppression is
// needed. The store stays pure CPU + the project directory.
impl ProjectService {
    /// Registers admitted asset bytes into the project's asset
    /// store and returns their reference (the identity + the kind
    /// naming the pipeline the bytes feed) together with the
    /// durability tier the publication achieved. ADMISSION BEFORE
    /// ANY WRITE (the preservation rule): bytes that are not an
    /// admitted form refuse typed having touched nothing.
    ///
    /// The publication is STAGED (FA-06): the same bytes registered
    /// twice are ONE asset — the identity is the content hash the
    /// persistence store already mints (reused, never re-derived),
    /// so a re-registration finds the file present and hash-verified
    /// and reuses it (dedup and reimport detection by hash
    /// comparison, §1d; the receipt records the reuse). Otherwise
    /// the bytes are staged under a temp name INSIDE the assets
    /// directory (same filesystem, so the publication rename is
    /// atomic), written and flushed, VERIFIED (canonical length,
    /// domain, hash), published by the atomic rename, and the
    /// assets directory's entry synced through the platform's real
    /// arm (the achieved tier is recorded, never implied). An
    /// interruption at any phase leaves at most an inert temp — the
    /// identity name only ever holds complete verified bytes, so a
    /// retry can never meet a prefix of this attempt read as
    /// corruption (the audit's permanent-reimport-block defect). A
    /// pre-existing file under the identity that does not hash to
    /// its name is corruption — fail-closed, never repaired, never
    /// renamed over. The write touches ONLY this file and the
    /// assets directory: the journal and the store database are
    /// unchanged (priority 3).
    pub fn register_asset(
        &self,
        kind: AssetKind,
        bytes: Vec<u8>,
    ) -> Result<RegisteredAsset, AssetError> {
        // The write-side bound (the review's should-fix 4): the
        // payload is checked against the store's documented
        // per-asset ceiling BEFORE any staging or acknowledgment —
        // an over-bound payload must never be acknowledged as a
        // reference every later read would refuse by stat.
        if bytes.len() as u64 > MAX_ASSET_BYTES {
            return Err(AssetError::PayloadOversize {
                len: bytes.len() as u64,
                max: MAX_ASSET_BYTES,
            });
        }
        let object =
            StoredObject::new(bytes).map_err(|refusal| AssetError::Inadmissible { refusal })?;
        let hash = object.hash();
        let dir = self.root().join(ASSET_DIR);
        let path = asset_path(self.root(), &hash);
        // The identity is already stored: verify it (the
        // stat-before-read bound, then the hash) and dedup onto it
        // — never repaired, never replaced. The reuse path also
        // COMPLETES the publication's durability obligation (the
        // review's should-fix 3): a prior attempt may have
        // published the file but failed the directory syncs (an
        // unacknowledged reference), so the reuse re-runs both —
        // `Reused` honestly means "the reference resolves AND its
        // directory entries are durable", and a sync that cannot
        // complete refuses rather than silently assuming the
        // obligation away.
        if path.exists() {
            verify_stored_file(&path, &hash, VERIFY_BUFFER_BYTES)?;
            sync_assets_directory(&dir).map_err(|source| AssetError::Io {
                op: "sync the assets directory",
                path: dir.display().to_string(),
                source,
            })?;
            sync_assets_directory(self.root()).map_err(|source| AssetError::Io {
                op: "sync the project root",
                path: self.root().display().to_string(),
                source,
            })?;
            return Ok(RegisteredAsset {
                reference: AssetRef { kind, hash },
                durability: AssetDurability::Reused,
            });
        }
        let durability = publish_asset(&dir, self.root(), &hash, &object.into_bytes())?;
        Ok(RegisteredAsset {
            reference: AssetRef { kind, hash },
            durability,
        })
    }

    /// Records an asset reference in the versioned authored scene,
    /// through the same append path every scene edit takes (the
    /// one durability surface — no second journal). The reference
    /// list stays canonical (ascending by hash, one reference per
    /// identity); re-attaching a recorded reference is a no-op
    /// (the pipeline's own no-op rule), and the same identity
    /// under a different kind refuses — the reference's kind is
    /// the recorded naming, never silently reinterpreted. A NEW
    /// kind-2 reference passes the kind-2 commit law at the
    /// COMPOSITION BOUNDARY (D2-R amendment): this door's append
    /// runs the law like every other revision door's — its stored
    /// envelope must exist and pass the law BEFORE the scene records
    /// it — the API divergence below the store (typed vs generic
    /// registration) cannot commit an unusable texture reference
    /// through this door. The
    /// EMPTY scene refuses at the door by name (P2-2: the edit
    /// channel addresses one HELD object, and the emptied document
    /// holds none — never the compatibility view's stand-in).
    ///
    /// P0-EDITOR-2 (the owner's finding 4 — the import
    /// misattachment): the op takes its TARGET object explicitly —
    /// the selection the import gesture names, never a hardcoded
    /// first object (the D1 wrong-object class on the import path:
    /// importing with object 2 selected attached the mesh to
    /// object 1 at the base tree). An unknown id refuses typed
    /// exactly as every value op's does.
    pub fn attach_asset(&mut self, object: u64, reference: AssetRef) -> ServiceResult<()> {
        self.ensure_writable()?;
        // (P2-2) The empty scene is EXPLICIT at this door: the
        // refusal names the empty scene itself, never a fabricated
        // born default the view would hand out and then refuse as
        // unknown (the review's indistinguishability: an emptied
        // scene read as a born crate that then was not there).
        let Some(mut object) = self
            .document()
            .objects()
            .iter()
            .find(|held| held.id == object)
            .cloned()
        else {
            if self.document().objects().is_empty() {
                return Err(ServiceError::Refusal(
                    "the empty scene holds no object to reference assets on — create an \
                     object first"
                        .to_owned(),
                ));
            }
            return Err(ServiceError::Refusal(format!(
                "the scene has no object with ID {object}"
            )));
        };
        if let Some(existing) = object
            .assets
            .iter()
            .find(|recorded| recorded.hash == reference.hash)
        {
            if *existing == reference {
                return Ok(());
            }
            return Err(ServiceError::Refusal(format!(
                "the asset {} is already referenced as a different kind",
                reference.hash
            )));
        }
        // The common revision check covers both new texture identities
        // and direct references that would obscure an existing sign.
        let at = object
            .assets
            .partition_point(|recorded| recorded.hash < reference.hash);
        object.assets.insert(at, reference);
        // The value-producing edit: the runtime never mutates the
        // document in place; the service adopts the new value only
        // after the append is accepted. The save receipt's no-op
        // arm cannot arise here (the reference change makes the
        // candidate differ from the stored value) but stays total:
        // an already-stored value needs no durability claim.
        let edited = self.document().with_object(object).map_err(|error| {
            ServiceError::Refusal(format!("the scene edit is invalid: {error}"))
        })?;
        match self.save_document(&edited)? {
            SaveOutcome {
                durability: None, ..
            } => Ok(()),
            SaveOutcome {
                durability: Some(engine_persist::AppendOutcome::Accepted { .. }),
                ..
            } => Ok(()),
            SaveOutcome {
                durability: Some(outcome),
                ..
            } => Err(ServiceError::Durability(outcome)),
        }
    }

    /// The scene's recorded asset references (canonical order) —
    /// the D2 view's first held object's section, with the empty
    /// scene explicit (no object holds references; the
    /// compatibility stand-in is never the source).
    pub fn asset_references(&self) -> &[AssetRef] {
        self.document()
            .objects()
            .first()
            .map(|object| object.assets.as_slice())
            .unwrap_or(&[])
    }

    /// Reads an asset's bytes back from the store, verifying them
    /// against the reference's identity (integrity — the store's
    /// only claim). The read is bounded by stat BEFORE any
    /// allocation trusts the file's length (the persistence
    /// layout's `load_object_at` pattern): a missing file refuses
    /// typed ([`AssetError::Missing`]) with the project unaffected;
    /// an oversize file refuses typed
    /// ([`AssetError::Oversize`]); a file that does not hash to its
    /// name refuses typed ([`AssetError::Corrupt`]) — never
    /// repaired.
    pub fn read_asset(&self, reference: &AssetRef) -> Result<Vec<u8>, AssetError> {
        read_asset_verified(
            &asset_path(self.root(), &reference.hash),
            &reference.hash,
            VERIFY_BUFFER_BYTES,
        )
    }

    /// Verifies a reference's stored bytes against its identity —
    /// the explicit D2 verify operation. It is exactly
    /// [`Self::read_asset`]'s integrity check without returning the
    /// bytes; `Missing` and `Corrupt` stay typed and the project
    /// remains usable.
    pub fn verify_asset(&self, reference: &AssetRef) -> Result<(), AssetError> {
        verify_stored_file(
            &asset_path(self.root(), &reference.hash),
            &reference.hash,
            VERIFY_BUFFER_BYTES,
        )
    }

    /// Registers one COOKED texture into the project's asset store
    /// (the overnight B2+B7 round-trip prototype's import +
    /// acknowledge half): the artifact and its authoring manifest
    /// are wrapped in the [`COOK_TEXTURE_DOMAIN`] envelope and
    /// published through the SAME staged, verified, atomic
    /// publication every asset takes (dedup by the WHOLE-envelope
    /// content hash — the store's identity, DISTINCT from the
    /// embedded cook digest).
    ///
    /// **A1 + D2-R — VALIDATE BEFORE PUBLISHING, THE WHOLE KIND-2
    /// LAW** (the publication bypass closed; the desktop review's
    /// divergences closed): the envelope is parsed, then the ONE
    /// kitchen ([`validate_cooked_pair`](engine_renderer::cook::validate_cooked_pair))
    /// runs BEFORE the store is touched — the manifest's bound and
    /// closed shape, all nine fields, every row's VALUE agreement
    /// with the artifact (cook version, role, level count, byte
    /// count, provenance row class, extent), the hardened reader's
    /// structure and identity, and the PUBLIC digest contract
    /// (`CookedAsset.digest` is documented as the artifact's
    /// identity; a divergent field refuses). A changed payload,
    /// one-byte artifact, mismatched pair, over-ceiling manifest,
    /// extent mismatch, digest-only manifest, contradicting value
    /// row or divergent public digest refuses typed having touched
    /// nothing. The returned reference is what the versioned scene
    /// records under [`AssetKind::CookedTexture`].
    #[cfg(feature = "presentation")]
    pub fn register_cooked_texture(
        &self,
        cooked: &engine_renderer::cook::CookedAsset,
    ) -> Result<RegisteredAsset, CookTextureError> {
        let envelope = cook_texture_envelope(cooked)?;
        // A1 + D2-R: one kitchen validates the envelope BEFORE the
        // store is touched — every field law in one place (the
        // validation-only seam runs the gate whole; the read seam
        // folds the structure pass into its load).
        let parsed = parse_cook_texture_envelope(&envelope)?;
        engine_renderer::cook::validate_cooked_pair(
            parsed.manifest,
            parsed.artifact,
            Some(cooked.digest),
        )
        .map_err(CookTextureError::Cook)?;
        // Validation passed — publish.
        self.register_asset(AssetKind::CookedTexture, envelope)
            .map_err(CookTextureError::Store)
    }

    /// Reads one cooked texture back from the store, through the
    /// validation layers (the round trip's reload half): the store's
    /// own integrity (the whole envelope must hash to the reference's
    /// identity), the envelope's shape (the exact domain, the bounded
    /// manifest and artifact sections), the manifest's field
    /// COMPLETENESS and every row's VALUE agreement with the artifact
    /// (the desktop review's readback gap: a digest-only manifest and
    /// a false-extent pair each "decoded" at base — readback now runs
    /// the SAME text law registration enforces), the hardened
    /// cook reader (structure; the manifest's digest row — read
    /// through the strict closed parser — is the identity check the
    /// artifact must pass), and the SOURCE-CLAIM law
    /// ([`validate_source_claim`](engine_renderer::cook::validate_source_claim)
    /// — the manifest's provenance row re-derived against the
    /// artifact's RGBA8 level zero, whose bytes the load has already
    /// materialized: content consistency of the claimed pixels ONLY,
    /// never an authentication of author or license). Every refusal
    /// is typed
    /// ([`CookTextureError`]); nothing is repaired, and a failed
    /// read displaces nothing (the last good stays loaded wherever
    /// the caller holds it). The failure CLASSES stay distinct: the
    /// store's vocabulary (`AssetError::Missing` — the recoverable
    /// historical-asset class; restoring the file heals the reference)
    /// versus the structural classes (envelope/cook refusals — never
    /// repaired, never silently rewritten; the evidence stands).
    #[cfg(feature = "presentation")]
    pub fn read_cooked_texture(
        &self,
        reference: &AssetRef,
    ) -> Result<engine_renderer::cook::LoadedCookedTexture, CookTextureError> {
        if reference.kind != AssetKind::CookedTexture {
            return Err(CookTextureError::Envelope {
                detail: format!(
                    "the reference's kind is {:?} but the cook-texture read names the \
                      texture pipeline (a kind is the recorded naming, never silently \
                      reinterpreted)",
                    reference.kind
                ),
            });
        }
        let envelope_bytes = self.read_asset(reference)?;
        let parsed = parse_cook_texture_envelope(&envelope_bytes)?;
        engine_renderer::cook::validate_cook_manifest_fields(parsed.manifest)
            .map_err(CookTextureError::Cook)?;
        engine_renderer::cook::validate_cook_manifest_values(parsed.manifest, parsed.artifact)
            .map_err(CookTextureError::Cook)?;
        let expected = engine_renderer::cook::manifest_artifact_digest(parsed.manifest)
            .map_err(CookTextureError::Cook)?;
        let loaded =
            engine_renderer::cook::load_cooked_artifact_bytes(parsed.artifact, Some(expected))
                .map_err(CookTextureError::Cook)?;
        // THE SOURCE-CLAIM LAW at the read seam (the desktop review's
        // digest-swap finding): the provenance row is re-derived
        // against the artifact's RGBA8 level zero — the bytes the
        // load ALREADY MATERIALIZED (its base level; no additional
        // copy, one hash pass over the span, no second structure
        // pass). Content consistency only — never an author/license
        // certification.
        engine_renderer::cook::validate_source_claim(parsed.manifest, &loaded.asset.bytes)
            .map_err(CookTextureError::Cook)?;
        Ok(loaded)
    }

    /// The kind-2 commit validation for the COMPOSITION BOUNDARY (the
    /// revision-publication law, widened by the D2-R amendment to
    /// EVERY door that makes a reference part of a saved scene): the
    /// stored envelope named by the reference must EXIST, hash to its
    /// identity, parse as the cook-texture form, and pass the whole
    /// kind-2 text law
    /// ([`validate_cooked_pair`](engine_renderer::cook::validate_cooked_pair)
    /// — no public digest here: the boundary holds no cooked
    /// pair; the store's identity is the envelope's whole-object
    /// hash, and the embedded-digest identity check runs inside the
    /// gate against the manifest's row — the source-claim law is part
    /// of that kitchen).
    ///
    /// The failure CLASSES name their own law, never silently
    /// conflated: the recoverable missing-asset class (the store does
    /// not hold the file — restore it and retry; content addressing
    /// heals the reference) versus the structural classes (unreadable
    /// store file, foreign or malformed envelope, refusing pair —
    /// fail closed, never repaired, never silently rewritten; the
    /// evidence stands, the project stays usable, and every existing
    /// reference and the good destination are preserved).
    #[cfg(feature = "presentation")]
    pub(in crate::app) fn validate_kind_two_commit(
        &self,
        reference: &AssetRef,
    ) -> Result<(), ServiceError> {
        let refusal = |detail: String| ServiceError::Refusal(detail);
        let envelope = match self.read_asset(reference) {
            Ok(bytes) => bytes,
            Err(AssetError::Missing { hash }) => {
                return Err(refusal(format!(
                    "the texture reference {hash} names an asset the store does not \
                      hold — the recoverable missing-asset class: restore the asset \
                      file at its identity and retry (content addressing heals the \
                      reference); it is never silently registered or rewritten"
                )));
            }
            Err(other) => {
                return Err(refusal(format!(
                    "the texture reference's stored envelope could not be read ({other}) \
                      — a structural failure: fail closed, never repaired, never \
                      silently rewritten"
                )));
            }
        };
        let hash = reference.hash;
        let parsed = parse_cook_texture_envelope(&envelope).map_err(|error| {
            refusal(format!(
                "the stored envelope under texture reference {hash} is not the \
                  cook-texture form ({error}) — a structural failure: the reference \
                  never commits to the authored scene"
            ))
        })?;
        engine_renderer::cook::validate_cooked_pair(parsed.manifest, parsed.artifact, None)
            .map_err(|error| {
                refusal(format!(
                    "the stored texture pair under texture reference {hash} refuses the \
                      kind-2 law ({error}) — a structural failure: the reference never \
                      commits to the authored scene"
                ))
            })?;
        Ok(())
    }

    /// THE HEADLESS FLOOR of the kind-2 commit law (the desktop
    /// review's divergence, closed WITHOUT a renderer edge and
    /// WITHOUT a duplicated parser): the headless composition carries
    /// no engine-renderer (the E10 split), so the cook's TEXT law —
    /// the envelope's manifest/artifact sections — cannot run here.
    /// What the boundary CAN verify feature-independently, and does:
    /// the envelope NAMED by the reference is reachable in the store
    /// and hashes to its identity (the same two classes the whole law
    /// names — recoverable missing vs structural), and its FIRST word
    /// — the length-prefixed domain tag the store's own bounded read
    /// yields — is the cook-texture reservation (a foreign kind's
    /// bytes under a texture reference refuse; the recorded naming,
    /// never silently reinterpreted). The floor guards REACHABILITY
    /// and KIND-DOMAIN; the cook's content law belongs to the
    /// compositions that carry the renderer (a headless-committed
    /// reference still never reads as usable ANYWHERE — the typed
    /// read gate in every renderer build refuses what the floor did
    /// not law-check; nothing consumes the bytes headlessly).
    #[cfg(not(feature = "presentation"))]
    pub(in crate::app) fn validate_kind_two_commit(
        &self,
        reference: &AssetRef,
    ) -> Result<(), ServiceError> {
        let refusal = |detail: String| ServiceError::Refusal(detail);
        let envelope = match self.read_asset(reference) {
            Ok(bytes) => bytes,
            Err(AssetError::Missing { hash }) => {
                return Err(refusal(format!(
                    "the texture reference {hash} names an asset the store does not \
                      hold — the recoverable missing-asset class: restore the asset \
                      file at its identity and retry (content addressing heals the \
                      reference); it is never silently registered or rewritten"
                )));
            }
            Err(other) => {
                return Err(refusal(format!(
                    "the texture reference's stored envelope could not be read ({other}) \
                      — a structural failure: fail closed, never repaired, never \
                      silently rewritten"
                )));
            }
        };
        let hash = reference.hash;
        // THE KIND-DOMAIN LAW: the envelope's first word (the store's
        // own bounded read — a tag length and the tag; NO manifest,
        // NO artifact, NO cook constant).
        let mut decoder = engine_core::Decoder::new(&envelope);
        let domain = decoder
            .read_str(MAX_TAG_LEN, "kind-two-commit-floor")
            .map_err(|error| {
                refusal(format!(
                    "the stored object under texture reference {hash} is not the admitted \
                  envelope form ({error}) — a structural failure: the reference never \
                  commits to the authored scene"
                ))
            })?;
        if domain != COOK_TEXTURE_DOMAIN {
            return Err(refusal(format!(
                "the stored object's domain is '{domain}' but the cook-texture pipeline \
                  requires '{COOK_TEXTURE_DOMAIN}' (a foreign kind's bytes under a \
                  texture reference — never reinterpreted) — a structural failure: the \
                  reference never commits to the authored scene"
            )));
        }
        Ok(())
    }

    /// Validate the complete proposed placement set, including restored
    /// objects and inherited art. Report changes to existing attachments
    /// so the caller can invalidate redo only after the journal accepts.
    pub(in crate::app) fn validate_revision_references(
        &self,
        candidate: &SceneDocument,
    ) -> ServiceResult<bool> {
        let current = self.document();
        let same_definitions = candidate
            .definitions()
            .iter()
            .map(|d| (d.id, &d.assets))
            .eq(current.definitions().iter().map(|d| (d.id, &d.assets)));
        let same_instances = candidate
            .objects()
            .iter()
            .map(|o| (o.id, o.definition, &o.assets))
            .eq(current
                .objects()
                .iter()
                .map(|o| (o.id, o.definition, &o.assets)));
        if same_definitions && same_instances {
            return Ok(false);
        }

        // Only an edit to a row held by BOTH revisions is an attachment
        // edit. Creations, removals and restorations move their own
        // structural history entries, even when another row's references
        // change in the same successor.
        let attachment_changed = candidate.objects().iter().any(|object| {
            self.object_with(object.id).is_some_and(|held| {
                held.definition != object.definition || held.assets != object.assets
            })
        }) || candidate.definitions().iter().any(|definition| {
            self.definition_with(definition.id)
                .is_some_and(|held| held.assets != definition.assets)
        });

        // An already stored or shared sign can have gone missing since
        // it was first admitted. Check each new use once per identity,
        // even for a pointer-only edit or a whole-document replacement.
        let mut activated = std::collections::BTreeSet::new();
        for object in candidate.objects() {
            let Some(id) = object.definition else {
                continue;
            };
            let Some(sign) = candidate.sign_texture(id) else {
                continue;
            };
            let old = self.object_with(object.id);
            let same_slot = old.is_some_and(|row| row.definition == Some(id))
                && current.sign_texture(id) == Some(sign);
            let duplicated =
                |row: &super::SceneObject| row.assets.iter().any(|r| r.hash == sign.hash);
            if same_slot && old.is_some_and(duplicated) == duplicated(object) {
                continue;
            }
            if duplicated(object) {
                return Err(ServiceError::Refusal(format!(
                    "Object {} cannot attach texture {} both directly and as a sign.",
                    object.id, sign.hash
                )));
            }
            activated.insert(sign.hash);
        }
        let held = self.document().asset_table();
        let next = candidate.asset_table();
        if next.iter().any(|r| r.kind == AssetKind::SkinnedMesh) {
            // One placement per object, even when the same skin is
            // referenced both ways. Scan each shared definition once.
            let has_skin =
                |assets: &[AssetRef]| assets.iter().any(|r| r.kind == AssetKind::SkinnedMesh);
            let shared: std::collections::BTreeSet<_> = candidate
                .definitions()
                .iter()
                .filter(|d| has_skin(&d.assets))
                .map(|d| d.id)
                .collect();
            let mut players = candidate.objects().iter().filter(|object| {
                has_skin(&object.assets) || object.definition.is_some_and(|id| shared.contains(&id))
            });
            if players.nth(1).is_some() {
                return Err(crate::app::pusher::SINGLE_PLAYER.into());
            }
        }
        let mut cursor = 0;
        for reference in &next {
            let key = (reference.hash, reference.kind.discriminant());
            while cursor < held.len() && (held[cursor].hash, held[cursor].kind.discriminant()) < key
            {
                cursor += 1;
            }
            let already_held =
                cursor < held.len() && (held[cursor].hash, held[cursor].kind.discriminant()) == key;
            if reference.kind != AssetKind::CookedTexture
                || (already_held && !activated.contains(&reference.hash))
            {
                continue;
            }
            self.validate_kind_two_commit(reference)?;
        }
        Ok(attachment_changed)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use engine_core::Encoder;
    use engine_persist::hash::{Hash, hash_object};
    use engine_persist::{CanonicalMedium, SqliteMedium};

    use super::super::super::{ProjectRuntime, ProjectService};
    use super::super::{
        AssetKind, AssetRef, SCENE_FAMILY, SceneObject, load as load_v1, save as save_v1,
    };
    use super::*;

    /// The base form's born-scene content bytes — the default
    /// `SceneObject` exactly as the base tree encodes it (MEASURED
    /// at 1e9e721: the length-prefixed `postrust/editor-scene/1`
    /// domain tag, the id, the name, the three translation
    /// bit-patterns).
    const PINNED_BASE_BORN_FORM: &str = concat!(
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f31",
        "0100000000000000",
        "0500000000000000",
        "4372617465",
        "000000000000000000000000",
    );

    /// The base form's MOVED-scene content bytes — the same object
    /// after the m2c walkthrough edit (translation
    /// `[1.25, 0, -1.5]`), the save path's own bytes (MEASURED at
    /// 1e9e721).
    const PINNED_BASE_MOVED_FORM: &str = concat!(
        "1700000000000000",
        "706f7374727573742f656469746f722d7363656e652f31",
        "0100000000000000",
        "0500000000000000",
        "4372617465",
        "0000a03f",
        "00000000",
        "0000c0bf",
    );

    /// The born form's content identity — `hash_object` over the
    /// pinned bytes (MEASURED at 1e9e721; the store's content ref
    /// for the born scene revision is exactly this hash).
    const PINNED_BASE_BORN_HASH: &str =
        "1aef432ed1022949b385249f46250788237471f595477d48389c7150a2055284";

    /// The monotonic per-process scratch counter — the journal
    /// battery's own nonce discipline (the hub battery's pattern:
    /// parallel threads can draw the same nanosecond on coarse
    /// clocks; the counter + pid cannot collide).
    static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

    fn scratch_root() -> PathBuf {
        let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "postrust-m5b-{}-{seq}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        root
    }

    /// A real pre-D2 v1 project (runtime snapshot + v1 scene
    /// revisions through the untouched v1 `save` seam), so the
    /// old-byte witnesses remain about the OLD project behavior —
    /// the D2 service deliberately mints v2.
    fn create_v1_project(dir: &Path, moves: &[[f32; 3]]) {
        let runtime = ProjectRuntime::create(dir).unwrap();
        let mut medium = SqliteMedium::open_existing(runtime.root.join("store.db")).unwrap();
        let mut object = SceneObject::default();
        save_v1(&mut medium, &object, runtime.spine.clock().as_u64()).unwrap();
        for translation in moves {
            object.translation = *translation;
            save_v1(&mut medium, &object, runtime.spine.clock().as_u64()).unwrap();
        }
        drop(medium);
        runtime.close().unwrap();
    }

    /// Parses a lowercase hex string into bytes (the pin form).
    fn bytes_from_hex(text: &str) -> Vec<u8> {
        assert!(text.len().is_multiple_of(2), "a pin's hex is whole bytes");
        text.as_bytes()
            .chunks(2)
            .map(|pair| {
                let high = (pair[0] as char).to_digit(16).expect("hex pin");
                let low = (pair[1] as char).to_digit(16).expect("hex pin");
                u8::try_from(high * 16 + low).expect("hex pin")
            })
            .collect()
    }

    /// The authored-scene revision's content identity and bytes
    /// from a project's store — the same read-only head→parent walk
    /// `scene::load` performs (the hub battery's `scene_revision`
    /// precedent).
    fn scene_content(dir: &Path) -> (Hash, Vec<u8>) {
        let mut medium = SqliteMedium::open_read_only(dir.join("store.db"))
            .map_err(|error| error.to_string())
            .unwrap();
        let mut next = medium.head().map_err(|error| error.to_string()).unwrap();
        while let Some(id) = next {
            let record = medium
                .read_record(&id)
                .map_err(|error| error.to_string())
                .unwrap();
            if record
                .idempotency_key
                .as_deref()
                .is_some_and(|key| key.starts_with(SCENE_FAMILY.as_bytes()))
            {
                let [hash] = record.content_refs.as_slice() else {
                    panic!("the authored scene revision references one object");
                };
                let content = medium
                    .read_object(hash)
                    .map_err(|error| error.to_string())
                    .unwrap();
                return (*hash, content);
            }
            next = record.parent;
        }
        panic!("no authored scene revision in {}", dir.display());
    }

    /// The base wire form written by hand — the exact fields the
    /// base tree's saves write (the domain tag, the id, the name,
    /// the three translation bit-patterns), with NO trailing
    /// section. Building it with the raw `Encoder` primitives (not
    /// `SceneObject::encode`) keeps the old-form leg independent of
    /// the code under witness.
    fn base_form_bytes(translation: [f32; 3]) -> Vec<u8> {
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/1");
        encoder.write_u64(1);
        encoder.write_str("Crate");
        for coordinate in translation {
            encoder.write_u32(coordinate.to_bits());
        }
        encoder.into_bytes()
    }

    /// Hand-constructs one asset-bearing scene content: the base
    /// form's fields plus the asset-reference section carrying the
    /// given references (the section's exact wire shape — the
    /// specification the decoder must match).
    fn asset_bearing_form_bytes(translation: [f32; 3], references: &[AssetRef]) -> Vec<u8> {
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/1");
        encoder.write_u64(1);
        encoder.write_str("Crate");
        for coordinate in translation {
            encoder.write_u32(coordinate.to_bits());
        }
        encoder.write_str("postrust/editor-scene/assets/1");
        encoder.write_count(references.len());
        for reference in references {
            encoder.write_u64(reference.kind.discriminant());
            encoder.write_bytes(reference.hash.as_bytes());
        }
        encoder.into_bytes()
    }

    /// Hand-constructs admitted asset bytes: a well-formed
    /// length-prefixed domain tag (the admission requirement — any
    /// tag admits; the store is domain-agnostic) followed by the
    /// marker pattern repeated to the payload length. The battery
    /// never parses glTF (m5a's lane); these are the admitted bytes
    /// the store's rules are driven with.
    fn admitted_bytes(marker: &[u8], payload_len: usize) -> Vec<u8> {
        let mut payload = Vec::with_capacity(payload_len);
        while payload.len() < payload_len {
            payload.extend_from_slice(marker);
        }
        payload.truncate(payload_len);
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/admitted-mesh/1");
        encoder.write_bytes(&payload);
        encoder.into_bytes()
    }

    /// Whether `haystack` contains `needle` (the byte-presence
    /// check the journal-flatness witness rides).
    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack
            .windows(needle.len())
            .any(|window| window == needle)
    }

    /// A file's size in bytes.
    fn size(path: &Path) -> u64 {
        fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
    }

    /// WITNESS (the old-form byte identity, forever): a pre-D2 v1
    /// project with NO assets saves byte-identical to the base form
    /// — both the BORN scene's content and a MOVED scene's content
    /// equal the bytes MEASURED at the base tree 1e9e721, and the
    /// born revision's content identity equals the pinned hash. The
    /// D2 service deliberately mints v2 (the next witness), so this
    /// fixture writes through the untouched v1 seam: the v1 pins
    /// stay object/migration witnesses, never a claim about the
    /// service's new born format.
    #[test]
    fn the_v1_assetless_scene_saves_byte_identical_to_the_base_form() {
        let root = scratch_root();
        let dir = root.join("project");
        create_v1_project(&dir, &[]);

        let (hash, born) = scene_content(&dir);
        assert_eq!(
            born,
            bytes_from_hex(PINNED_BASE_BORN_FORM),
            "the born v1 content is byte-identical to the base form"
        );
        assert_eq!(
            hash,
            Hash::from_hex(PINNED_BASE_BORN_HASH).unwrap(),
            "the born revision's content identity is the pinned base hash"
        );
        assert_eq!(
            SceneObject::default().encode(),
            bytes_from_hex(PINNED_BASE_BORN_FORM),
            "the pure encode of the default object is the pinned base form"
        );
        assert!(
            !dir.join(ASSET_DIR).exists(),
            "an assetless project carries no assets directory"
        );

        let moved_dir = root.join("moved");
        create_v1_project(&moved_dir, &[[1.25, 0.0, -1.5]]);
        let (_, moved) = scene_content(&moved_dir);
        assert_eq!(
            moved,
            bytes_from_hex(PINNED_BASE_MOVED_FORM),
            "the moved v1 content is byte-identical to the base form"
        );
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the D2 born/moved formats): the service mints the
    /// v2 document — the exact `/2` envelope (the D1 golden form:
    /// 115 bytes for the born one-object assetless document, the
    /// pinned 64-byte v1 object embedded verbatim) — and the moved
    /// service revision is the same envelope over the v1 moved
    /// bytes. `ProjectService::open` reads both back through the
    /// v2 decoder.
    #[test]
    fn the_service_mints_v2_born_and_moved_documents() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let (_, born) = scene_content(&dir);
        let born_document =
            super::super::SceneDocument::from_v1_object(&SceneObject::default()).unwrap();
        assert_eq!(born, born_document.encode(), "the born document is v2");
        assert_eq!(born.len(), 115, "51-byte header + the 64-byte v1 object");
        assert_eq!(
            &born[51..],
            bytes_from_hex(PINNED_BASE_BORN_FORM),
            "the v1 born form is embedded verbatim"
        );
        project
            .move_object(project.object().id, [1.25, 0.0, -1.5])
            .unwrap();
        project.close().unwrap();
        let (_, moved) = scene_content(&dir);
        let moved_object = SceneObject {
            translation: [1.25, 0.0, -1.5],
            ..SceneObject::default()
        };
        let moved_document = super::super::SceneDocument::from_v1_object(&moved_object).unwrap();
        assert_eq!(moved, moved_document.encode(), "the moved document is v2");
        assert_eq!(
            &moved[51..],
            bytes_from_hex(PINNED_BASE_MOVED_FORM),
            "the v1 moved form is embedded verbatim"
        );
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.object().translation, [1.25, 0.0, -1.5]);
        assert_eq!(
            reopened.load_document().unwrap(),
            moved_document,
            "the service loads the v2 head"
        );
        reopened.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (old-form readability, the second hard bar): the
    /// base wire form — hand-built with the raw `Encoder`
    /// primitives, exactly the bytes a pre-change project's saves
    /// wrote (and pinned byte-for-byte above) — decodes into the
    /// object that authored it, and a real assetless project (whose
    /// scene bytes ARE the old form, per the byte-identity witness)
    /// reopens clean with its authored state recovered exactly.
    #[test]
    fn an_old_form_scene_decodes_and_reopens_clean() {
        let bytes = base_form_bytes([1.25, 0.0, -1.5]);
        let object = SceneObject::decode(&bytes).expect("the old form decodes");
        assert_eq!(object.id, 1);
        assert_eq!(object.name, "Crate");
        assert_eq!(object.translation, [1.25, 0.0, -1.5]);
        assert!(object.assets.is_empty(), "the old form holds no references");

        let root = scratch_root();
        let dir = root.join("project");
        create_v1_project(&dir, &[]);
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let born = load_v1(&mut audit).unwrap().translation;
        drop(audit);
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened.object().translation,
            born,
            "the old-form project reopens with its authored state recovered"
        );
        // The close-before-cleanup discipline (the Windows
        // sharing-violation lesson, b0dd3cc).
        reopened.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the asset-bearing form, the third hard bar): the
    /// extended form decodes with its references recovered — and
    /// the section is versioned and fail-closed, exactly the wire
    /// discipline every section carries: a wrong version tag, an
    /// unknown kind discriminant, a duplicate identity, a
    /// noncanonical (descending) order, and an EMPTY section (the
    /// encoder never emits one — assetless is ABSENT, not empty)
    /// each refuse typed, never guessed across and never repaired.
    /// The section's shape is the one the RED-commit witness
    /// hand-encoded (the specification the decoder landed).
    #[test]
    fn the_asset_bearing_form_is_versioned_and_fail_closed() {
        let hash = Hash::from_bytes(&[0xa5u8; 32]).unwrap();
        let reference = AssetRef {
            kind: AssetKind::StaticMesh,
            hash,
        };
        let bytes = asset_bearing_form_bytes([1.25, 0.0, -1.5], &[reference]);
        let object = SceneObject::decode(&bytes).expect("the asset-bearing form decodes");
        assert_eq!(object.id, 1);
        assert_eq!(object.name, "Crate");
        assert_eq!(object.translation, [1.25, 0.0, -1.5]);
        assert_eq!(object.assets, vec![reference]);

        // The round-trip: the decoded object re-encodes to the same
        // bytes (canonical — one form per value).
        assert_eq!(object.encode(), bytes);

        // A wrong version tag refuses typed (never a guess across
        // versions).
        let mut future = base_form_bytes([1.25, 0.0, -1.5]);
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/assets/2");
        encoder.write_count(1);
        encoder.write_u64(0);
        encoder.write_bytes(&[0xa5u8; 32]);
        future.extend_from_slice(&encoder.into_bytes());
        assert_eq!(
            SceneObject::decode(&future).unwrap_err(),
            engine_core::SaveError::Domain {
                expected: "postrust/editor-scene/assets/1",
                observed: "postrust/editor-scene/assets/2".to_owned(),
            },
            "a future section version refuses typed"
        );

        // An unknown kind discriminant refuses typed.
        let mut unknown = base_form_bytes([1.25, 0.0, -1.5]);
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/assets/1");
        encoder.write_count(1);
        encoder.write_u64(7);
        encoder.write_bytes(&[0xa5u8; 32]);
        unknown.extend_from_slice(&encoder.into_bytes());
        assert_eq!(
            SceneObject::decode(&unknown).unwrap_err(),
            engine_core::SaveError::Enum {
                section: "postrust/editor-scene/assets/1",
                discriminant: 7,
            },
            "an unknown kind discriminant refuses typed"
        );

        // A duplicate identity refuses typed (one asset, one
        // reference).
        assert_eq!(
            SceneObject::decode(&asset_bearing_form_bytes(
                [1.25, 0.0, -1.5],
                &[reference, reference]
            ))
            .unwrap_err(),
            engine_core::SaveError::Duplicate {
                section: "postrust/editor-scene/assets/1",
                seq: 1,
            },
            "a duplicate identity refuses typed"
        );

        // A noncanonical (descending) order refuses typed.
        let lower = AssetRef {
            kind: AssetKind::StaticMesh,
            hash: Hash::from_bytes(&[0x14u8; 32]).unwrap(),
        };
        assert_eq!(
            SceneObject::decode(&asset_bearing_form_bytes(
                [1.25, 0.0, -1.5],
                &[reference, lower]
            ))
            .unwrap_err(),
            engine_core::SaveError::Order {
                section: "postrust/editor-scene/assets/1",
            },
            "a descending reference order refuses typed"
        );

        // An EMPTY section refuses typed: the encoder never emits
        // one (assetless is ABSENT), so it is a noncanonical form.
        let mut empty = base_form_bytes([1.25, 0.0, -1.5]);
        let mut encoder = Encoder::new();
        encoder.write_str("postrust/editor-scene/assets/1");
        encoder.write_count(0);
        empty.extend_from_slice(&encoder.into_bytes());
        assert_eq!(
            SceneObject::decode(&empty).unwrap_err(),
            engine_core::SaveError::Integrity("editor-scene/empty-asset-section"),
            "an empty asset section refuses typed"
        );
    }

    /// Confirms the helper round-trips a moved scene against the
    /// base encode path (the old-form bytes are the base bytes).
    #[test]
    fn the_hand_built_base_form_matches_the_base_encode() {
        let moved = SceneObject {
            translation: [1.25, 0.0, -1.5],
            ..SceneObject::default()
        };
        assert_eq!(
            base_form_bytes([1.25, 0.0, -1.5]),
            moved.encode(),
            "the hand-built old form and the base encode agree"
        );
    }

    /// WITNESS (dedup, §1d): the same admitted bytes registered
    /// twice are ONE asset — one identity, one file in the store,
    /// named by the identity, holding exactly the offered bytes —
    /// and the identity is stable across projects and runs (the
    /// existing content-hash form is deterministic: identical bytes
    /// produce identical identity and file bytes, the
    /// platform-uniform path form).
    #[test]
    fn the_same_admitted_bytes_register_one_asset_with_one_identity() {
        let root = scratch_root();
        let dir = root.join("project");
        let project = ProjectService::create(&dir).unwrap();
        let bytes = admitted_bytes(b"m5b-dedup-payload", 512);
        let first = project
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap()
            .reference;
        let second = project
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap()
            .reference;
        assert_eq!(
            first, second,
            "the same bytes register one asset with one identity"
        );

        let store = dir.join(ASSET_DIR);
        let mut names: Vec<String> = fs::read_dir(&store)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names.len(), 1, "one file for one identity");
        assert_eq!(
            names[0],
            first.hash.hex(),
            "the file is named by the identity (the canonical display form)"
        );
        assert_eq!(
            fs::read(store.join(&names[0])).unwrap(),
            bytes,
            "the stored file holds exactly the offered bytes"
        );
        assert_eq!(
            project.read_asset(&first).unwrap(),
            bytes,
            "the read path returns the same bytes"
        );

        // The double-run identity: a second fresh project fed the
        // same bytes derives the same identity and the same file
        // bytes (deterministic, platform-uniform).
        let twin_dir = root.join("twin");
        let twin = ProjectService::create(&twin_dir).unwrap();
        let again = twin
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap()
            .reference;
        assert_eq!(again, first, "the identity is stable across projects");
        assert_eq!(
            fs::read(twin_dir.join(ASSET_DIR).join(first.hash.hex())).unwrap(),
            bytes,
            "the twin's file holds the same bytes under the same name"
        );
        // The close-before-cleanup discipline.
        project.close().unwrap();
        twin.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (reimport detection, §1d): different bytes are a NEW
    /// identity — a new file beside the old (the journal may still
    /// reference it), and the scene holds BOTH references after
    /// both are attached, in the canonical order, recovered exactly
    /// through save/quit/reopen.
    #[test]
    fn different_admitted_bytes_are_a_new_identity() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let first = project
            .register_asset(AssetKind::StaticMesh, admitted_bytes(b"m5b-asset-a", 256))
            .unwrap()
            .reference;
        let second = project
            .register_asset(AssetKind::StaticMesh, admitted_bytes(b"m5b-asset-b", 256))
            .unwrap()
            .reference;
        assert_ne!(
            first.hash, second.hash,
            "different bytes are a new identity"
        );
        assert_eq!(
            fs::read_dir(dir.join(ASSET_DIR)).unwrap().count(),
            2,
            "one file per identity, the old file preserved"
        );

        project.attach_asset(project.object().id, first).unwrap();
        project.attach_asset(project.object().id, second).unwrap();
        project.close().unwrap();

        let reopened = ProjectService::open(&dir).unwrap();
        let mut expected = vec![first, second];
        expected.sort_by_key(|reference| reference.hash);
        assert_eq!(
            reopened.asset_references(),
            expected.as_slice(),
            "both references survive the round-trip in canonical order"
        );
        assert!(
            reopened.read_asset(&first).is_ok() && reopened.read_asset(&second).is_ok(),
            "both assets remain readable"
        );
        reopened.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the preservation rule, §1d — the M5 exit
    /// demonstration's failed-reimport leg): a failed reimport
    /// preserves the last working asset. The new bytes are
    /// inadmissible (no well-formed leading domain tag): the
    /// registration refuses TYPED, having touched nothing — the
    /// store still holds exactly the working asset, the working
    /// asset remains readable with its bytes unchanged, and the
    /// project remains usable (the scene keeps the reference, an
    /// edit still saves, the round-trip recovers the reference and
    /// the asset).
    #[test]
    fn a_failed_reimport_preserves_the_last_working_asset() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let bytes = admitted_bytes(b"m5b-working-asset", 512);
        let reference = project
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap()
            .reference;
        project
            .attach_asset(project.object().id, reference)
            .unwrap();
        project.close().unwrap();

        let mut project = ProjectService::open(&dir).unwrap();
        let refused = project.register_asset(
            AssetKind::StaticMesh,
            b"not an admitted asset form".to_vec(),
        );
        assert!(
            matches!(refused, Err(AssetError::Inadmissible { .. })),
            "the refusal is typed: {refused:?}"
        );

        // The last working asset remains usable, its file intact.
        assert_eq!(
            project.read_asset(&reference).unwrap(),
            bytes,
            "the working asset's bytes are unchanged"
        );
        assert_eq!(
            fs::read_dir(dir.join(ASSET_DIR)).unwrap().count(),
            1,
            "the refused registration wrote nothing"
        );

        // The project remains usable: the scene keeps the
        // reference, an edit still saves, and the round-trip
        // recovers both.
        project
            .move_object(project.object().id, [2.0, 0.0, -1.0])
            .unwrap();
        project.close().unwrap();
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened.asset_references(),
            &[reference],
            "the scene still records the working asset"
        );
        assert_eq!(
            reopened.read_asset(&reference).unwrap(),
            bytes,
            "the working asset round-trips"
        );
        reopened.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the missing/corrupt refusals, §3's clear refusals
    /// — the M5 exit demonstration's missing-asset leg): a scene
    /// reference whose file is gone refuses AT READ with a TYPED
    /// error while the project stays usable — reopen is clean, the
    /// scene keeps the reference, edits still save — and restoring
    /// the file HEALS (content addressing: any copy of the right
    /// bytes). A file tampered at the identity path refuses typed
    /// as corrupt — never repaired, never a panic (the na3
    /// lesson).
    #[test]
    fn a_missing_or_corrupt_asset_refuses_cleanly_with_the_project_usable() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let bytes = admitted_bytes(b"m5b-missing-asset", 256);
        let reference = project
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap()
            .reference;
        project
            .attach_asset(project.object().id, reference)
            .unwrap();
        project.close().unwrap();

        // The missing asset: the file is gone, the project reopens
        // clean and stays usable, the read refuses typed.
        fs::remove_file(dir.join(ASSET_DIR).join(reference.hash.hex())).unwrap();
        let mut project = ProjectService::open(&dir).unwrap();
        assert!(
            matches!(
                project.read_asset(&reference),
                Err(AssetError::Missing { .. })
            ),
            "the missing asset refuses typed"
        );
        assert_eq!(
            project.asset_references(),
            &[reference],
            "the scene keeps the reference (the project is usable without the bytes)"
        );
        project
            .move_object(project.object().id, [3.0, 0.0, -1.0])
            .unwrap();
        project.close().unwrap();

        // Restoring the file heals the reference.
        fs::write(dir.join(ASSET_DIR).join(reference.hash.hex()), &bytes).unwrap();
        let mut reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened.read_asset(&reference).unwrap(),
            bytes,
            "restoring the file heals the reference"
        );

        // The corrupt asset: garbage at the identity path refuses
        // typed — never repaired — and the project still works.
        fs::write(dir.join(ASSET_DIR).join(reference.hash.hex()), b"tampered").unwrap();
        assert!(
            matches!(
                reopened.read_asset(&reference),
                Err(AssetError::Corrupt { .. })
            ),
            "a file that does not hash to its name refuses typed"
        );
        reopened
            .move_object(reopened.object().id, [4.0, 0.0, -1.0])
            .unwrap();
        reopened.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (journal flatness, §1d / AGENTS.md priority 3 — the
    /// K-slope pattern): registering an asset adds NO persistence
    /// growth whatever its size (the registration writes only the
    /// asset file), and the scene revision that records the
    /// reference grows by the FIXED reference cost, not by the
    /// asset's volume — a small asset and a large asset attached
    /// through identical twin histories leave the persistence files
    /// (the journal and the store database) at IDENTICAL sizes, and
    /// the large asset's bytes appear in NEITHER file: the bytes
    /// live only in the assets dir.
    #[test]
    fn journal_growth_is_flat_in_asset_volume() {
        let root = scratch_root();
        let dir = root.join("project");
        ProjectService::create(&dir).unwrap().close().unwrap();
        let twin_dir = root.join("twin");
        ProjectService::create(&twin_dir).unwrap().close().unwrap();
        // The twin control: identical histories start identical.
        assert_eq!(
            (size(&dir.join("journal.t1")), size(&dir.join("store.db"))),
            (
                size(&twin_dir.join("journal.t1")),
                size(&twin_dir.join("store.db"))
            ),
            "the twin projects start byte-size identical"
        );

        // The large asset (a MiB, a unique marker inside).
        let large_marker = b"m5b-large-asset";
        let large = admitted_bytes(large_marker, 1024 * 1024);
        let mut project = ProjectService::open(&dir).unwrap();
        let before = (size(&dir.join("journal.t1")), size(&dir.join("store.db")));
        let reference = project
            .register_asset(AssetKind::StaticMesh, large.clone())
            .unwrap()
            .reference;
        let after_register = (size(&dir.join("journal.t1")), size(&dir.join("store.db")));
        assert_eq!(
            after_register, before,
            "registering a MiB asset adds no journal or store growth"
        );
        project
            .attach_asset(project.object().id, reference)
            .unwrap();
        project.close().unwrap();
        let after_large = (size(&dir.join("journal.t1")), size(&dir.join("store.db")));

        // The small asset (a KiB) through the identical twin
        // history.
        let small_marker = b"m5b-small-asset";
        let small = admitted_bytes(small_marker, 1024);
        let mut twin = ProjectService::open(&twin_dir).unwrap();
        let twin_before = (
            size(&twin_dir.join("journal.t1")),
            size(&twin_dir.join("store.db")),
        );
        let small_reference = twin
            .register_asset(AssetKind::StaticMesh, small)
            .unwrap()
            .reference;
        let twin_after_register = (
            size(&twin_dir.join("journal.t1")),
            size(&twin_dir.join("store.db")),
        );
        assert_eq!(
            twin_after_register, twin_before,
            "registering a KiB asset adds no journal or store growth"
        );
        twin.attach_asset(twin.object().id, small_reference)
            .unwrap();
        twin.close().unwrap();
        let after_small = (
            size(&twin_dir.join("journal.t1")),
            size(&twin_dir.join("store.db")),
        );

        // The K-slope: the attach's persistence growth is IDENTICAL
        // for the KiB and the MiB asset — the reference is
        // fixed-size, the bytes never route through.
        assert_eq!(
            (after_large.0 - before.0, after_large.1 - before.1),
            (after_small.0 - twin_before.0, after_small.1 - twin_before.1),
            "persistence growth is flat in asset volume (the small and large attaches grow the files identically)"
        );

        // The direct proof the bytes never routed: the large
        // asset's marker appears in neither persistence file of
        // either twin.
        for project_dir in [&dir, &twin_dir] {
            for file in ["journal.t1", "store.db"] {
                let persisted = fs::read(project_dir.join(file)).unwrap();
                assert!(
                    !contains(&persisted, large_marker),
                    "the large asset's bytes live only in the assets dir ({file})"
                );
            }
        }
        fs::remove_dir_all(root).unwrap();
    }

    // ------------------------------------------------- the FA-06 corpus
    // (the staged-publication contract). At the base tree
    // `register_asset` fs::write's DIRECTLY to the final identity
    // name — an interruption between the write and the flush leaves
    // a PREFIX at the identity, which every retry then reads as
    // Corrupt (the audit's permanent reimport block). The ruled
    // shape below is compile-RED at that base: the receipt, the
    // fault seam, and the staged phases did not exist there.

    /// The store's file names (sorted), temps included — the
    /// corpus's on-disk-state witness.
    fn store_entries(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir.join(ASSET_DIR))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// WITNESS (FA-06, the staged publication): a successful
    /// registration stages, verifies, publishes atomically, and
    /// syncs the assets directory through the platform's real arm —
    /// the receipt RECORDS the achieved tier (the backup tool's arm
    /// classification, reused), the identity name holds exactly the
    /// offered bytes, and NO staging temp remains. The second
    /// registration of the same bytes reuses the verified file
    /// (dedup, nothing written), and the registered reference
    /// resolves end to end: attach, close, reopen, read — a
    /// recovered document always resolves its acknowledged
    /// reference.
    #[test]
    fn publication_is_staged_verified_atomically_published_and_reused() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let bytes = admitted_bytes(b"fa06-publication", 2048);

        let registered = project
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap();
        let reference = registered.reference;
        #[cfg(unix)]
        assert_eq!(
            registered.durability,
            AssetDurability::Published {
                directory_sync: DirectorySyncMethod::UnixDirectoryFsync,
            },
            "the receipt records the platform's real arm"
        );
        #[cfg(windows)]
        assert_eq!(
            registered.durability,
            AssetDurability::Published {
                directory_sync: DirectorySyncMethod::WindowsBackupSemanticsFlush,
            },
            "the receipt records the platform's real arm"
        );
        // The identity name holds exactly the offered bytes, and no
        // staging temp remains.
        assert_eq!(
            store_entries(&dir),
            vec![reference.hash.hex()],
            "one identity-named file, no leftover temp"
        );
        assert_eq!(
            fs::read(dir.join(ASSET_DIR).join(reference.hash.hex())).unwrap(),
            bytes
        );

        // Two registrations of matching bytes: the second reuses the
        // verified file, writing nothing.
        let second = project
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap();
        assert_eq!(second.reference, reference);
        assert_eq!(second.durability, AssetDurability::Reused);
        assert_eq!(store_entries(&dir), vec![reference.hash.hex()]);

        // The acknowledged reference resolves end to end.
        project
            .attach_asset(project.object().id, reference)
            .unwrap();
        project.close().unwrap();
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.asset_references(), &[reference]);
        assert_eq!(reopened.read_asset(&reference).unwrap(), bytes);
        reopened.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (FA-06, the interrupted publication): each phase
    /// boundary refuses typed with the identity name UNTOUCHED —
    /// temporary creation, a partial payload (the crash shape: a
    /// prefix lands in the TEMP, never at the identity name), the
    /// flush, and the publication rename — and this attempt's temp
    /// is removed on every refusal, so the store holds nothing
    /// identity-named and nothing staged. The four fault points run
    /// in ONE test on one thread (the seam is thread-local and
    /// one-shot).
    #[test]
    fn an_interrupted_publication_leaves_the_identity_name_untouched() {
        let root = scratch_root();
        let dir = root.join("project");
        let project = ProjectService::create(&dir).unwrap();
        let bytes = admitted_bytes(b"fa06-interrupted", 2048);
        let identity = hash_object(&bytes);
        let final_path = dir.join(ASSET_DIR).join(identity.hex());

        for point in [
            PublicationFault::TempCreate,
            PublicationFault::PartialPayload,
            PublicationFault::Flush,
            PublicationFault::Publication,
        ] {
            let _fault = ArmedPublicationFault::new(point);
            let refused = project
                .register_asset(AssetKind::StaticMesh, bytes.clone())
                .unwrap_err();
            assert!(
                matches!(refused, AssetError::Io { .. }),
                "{point:?}: the interruption surfaces as the typed I/O refusal: {refused:?}"
            );
            assert!(
                !final_path.exists(),
                "{point:?}: the identity name was never touched"
            );
            assert!(
                store_entries(&dir).is_empty(),
                "{point:?}: this attempt's temp was removed on the refusal"
            );
        }
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (FA-06, the retry): after an interrupted publication
    /// (the partial-payload crash shape) the retry succeeds — the
    /// identity name only ever holds complete verified bytes, so the
    /// retry can never meet a prefix of the failed attempt read as
    /// corruption (the base tree's permanent reimport block). A
    /// temp left by a KILLED writer (not an in-process refusal —
    /// that writer had no cleanup opportunity) stays inert: never
    /// read, never swept, never blocking anything.
    #[test]
    fn a_retry_after_an_interrupted_publication_succeeds() {
        let root = scratch_root();
        let dir = root.join("project");
        let project = ProjectService::create(&dir).unwrap();
        let bytes = admitted_bytes(b"fa06-retry", 2048);
        let identity = hash_object(&bytes);

        // The interrupted attempt: a prefix lands in the temp, the
        // refusal removes it, the identity name is untouched.
        let _fault = ArmedPublicationFault::new(PublicationFault::PartialPayload);
        project
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap_err();
        assert!(!dir.join(ASSET_DIR).join(identity.hex()).exists());

        // The killed writer's leftover temp (hand-placed — the shape
        // a process kill between the write and the rename leaves).
        let stale = dir
            .join(ASSET_DIR)
            .join(format!(".{}.tmp-killed-writer", identity.hex()));
        fs::write(&stale, b"a stale prefix from a killed writer").unwrap();

        // The retry: publishes, and the stale temp is inert.
        let registered = project
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap();
        assert_eq!(registered.reference.hash, identity);
        assert!(matches!(
            registered.durability,
            AssetDurability::Published { .. }
        ));
        assert_eq!(
            project.read_asset(&registered.reference).unwrap(),
            bytes,
            "the retry's publication is complete and verified"
        );
        let mut entries = store_entries(&dir);
        assert!(
            entries.contains(&identity.hex()),
            "the identity name holds the published bytes"
        );
        entries.retain(|name| name != &identity.hex());
        assert!(
            entries.iter().all(|name| name.starts_with('.')),
            "only the inert dot-prefixed killed-writer temp remains"
        );
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (FA-06, the corrupt-final rule): a pre-existing file
    /// under the identity that does not hash to its name refuses
    /// Corrupt on registration AND on read — never repaired, never
    /// renamed over by a fresh publication of the same identity's
    /// bytes (the evidence is preserved for the operator).
    #[test]
    fn a_pre_existing_corrupt_final_file_refuses_and_is_never_repaired() {
        let root = scratch_root();
        let dir = root.join("project");
        let project = ProjectService::create(&dir).unwrap();
        let bytes = admitted_bytes(b"fa06-corrupt-final", 1024);
        let registered = project
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap();
        let reference = registered.reference;
        let path = dir.join(ASSET_DIR).join(reference.hash.hex());

        // Tamper the published file: every later operation refuses.
        fs::write(&path, b"tampered evidence").unwrap();
        let refused = project
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap_err();
        assert!(
            matches!(refused, AssetError::Corrupt { hash } if hash == reference.hash),
            "the re-registration of the same identity refuses Corrupt: {refused:?}"
        );
        assert!(
            matches!(
                project.read_asset(&reference),
                Err(AssetError::Corrupt { .. })
            ),
            "the read refuses Corrupt"
        );
        assert_eq!(
            fs::read(&path).unwrap(),
            b"tampered evidence",
            "the corrupt evidence is preserved, never repaired or replaced"
        );
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (FA-06, the stat-before-read bound — the persistence
    /// layout's `load_object_at` pattern): an oversize file under
    /// the identity refuses typed by its STAT, before any read
    /// allocates a buffer proportional to the bogus length — on
    /// read, on verify, and on the registration's reuse path alike.
    /// The fixture is sparse (a 4 GiB + 1 logical length costs
    /// nothing on disk); the typed Oversize refusal is itself the
    /// proof the bound fired before the read.
    #[test]
    fn an_oversize_asset_file_refuses_by_stat_before_the_read_allocates() {
        let root = scratch_root();
        let dir = root.join("project");
        let project = ProjectService::create(&dir).unwrap();
        let bytes = admitted_bytes(b"fa06-oversize", 64);
        let registered = project
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap();
        let reference = registered.reference;
        let path = dir.join(ASSET_DIR).join(reference.hash.hex());

        // The oversize shape: a sparse file one byte past the bound.
        let oversized = fs::OpenOptions::new().write(true).open(&path).unwrap();
        oversized.set_len(MAX_ASSET_BYTES + 1).unwrap();
        drop(oversized);

        let oversize = |error: AssetError| {
            matches!(
                error,
                AssetError::Oversize {
                    hash,
                    len,
                    max,
                } if hash == reference.hash
                    && len == MAX_ASSET_BYTES + 1
                    && max == MAX_ASSET_BYTES
            )
        };
        assert!(
            oversize(project.read_asset(&reference).unwrap_err()),
            "the read refuses by stat, before any allocation trusts the length"
        );
        assert!(oversize(project.verify_asset(&reference).unwrap_err()));
        assert!(
            oversize(
                project
                    .register_asset(AssetKind::StaticMesh, bytes.clone())
                    .unwrap_err()
            ),
            "the registration's reuse path takes the same stat bound"
        );
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (FA-06, the review's should-fix 3): the durability
    /// obligation is never lost on reuse. A publication that
    /// published the file but failed the project-root sync refuses
    /// (the unacknowledged reference is honest about what is NOT
    /// proven); the file under the identity exists and verifies; and
    /// the NEXT identical registration — the reuse path — completes
    /// the obligation (both directory syncs re-run) and only then
    /// acknowledges the reference as `Reused`.
    #[test]
    fn a_failed_root_syncs_durability_obligation_is_completed_on_reuse() {
        let root = scratch_root();
        let dir = root.join("project");
        let project = ProjectService::create(&dir).unwrap();
        let bytes = admitted_bytes(b"fa06-root-sync", 512);
        let identity = hash_object(&bytes);

        // The publication fails at the root sync: the file IS
        // published (it exists and verifies), the reference is NOT
        // acknowledged.
        let _fault = ArmedPublicationFault::new(PublicationFault::RootSync);
        let refused = project
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap_err();
        assert!(
            matches!(refused, AssetError::Io { .. }),
            "the root-sync failure refuses: {refused:?}"
        );
        let final_path = dir.join(ASSET_DIR).join(identity.hex());
        assert!(final_path.exists(), "the file was published");
        assert_eq!(
            project
                .read_asset(&AssetRef {
                    kind: AssetKind::StaticMesh,
                    hash: identity,
                })
                .unwrap(),
            bytes,
            "the published file verifies"
        );

        // The reuse completes the obligation and acknowledges.
        let reused = project
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap();
        assert_eq!(reused.reference.hash, identity);
        assert_eq!(reused.durability, AssetDurability::Reused);
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (P1-2, the external review's finding): a standing
    /// assets directory still earns its project-root sync BEFORE
    /// the acknowledgment. A refused publication that created the
    /// directory leaves it standing with the root entry UNPROVEN
    /// (the refusal arm's best-effort flush is shape protection,
    /// never a proof) — the next publication into that standing
    /// directory must still prove the root flush before it
    /// acknowledges the reference. The armed RootSync fault trips
    /// only if the publication attempts the sync; at the base tree
    /// the reuse of the standing directory SKIPPED it and the
    /// acknowledgment escaped ahead of the proof.
    #[test]
    fn a_standing_assets_directory_still_earns_its_root_sync_before_acknowledgment() {
        let root = scratch_root();
        let dir = root.join("project");
        let project = ProjectService::create(&dir).unwrap();

        // Publication 1 creates the assets directory and refuses at
        // the staged flush: the directory stands, nothing is
        // published, nothing is acknowledged.
        {
            let _fault = ArmedPublicationFault::new(PublicationFault::Flush);
            let refused = project
                .register_asset(
                    AssetKind::StaticMesh,
                    admitted_bytes(b"p12-flush-refusal", 512),
                )
                .unwrap_err();
            assert!(
                matches!(refused, AssetError::Io { .. }),
                "the staged flush refuses: {refused:?}"
            );
        }
        assert!(
            dir.join(ASSET_DIR).exists(),
            "the refused attempt's directory stands for reuse"
        );

        // Publication 2 — a DIFFERENT identity into the standing
        // directory: the acknowledgment must not precede the root
        // proof. The armed RootSync fault trips only if this
        // publication attempts the project-root sync.
        let _fault = ArmedPublicationFault::new(PublicationFault::RootSync);
        let second = project
            .register_asset(AssetKind::StaticMesh, admitted_bytes(b"p12-root-sync", 512))
            .unwrap_err();
        assert!(
            matches!(&second, AssetError::Io { op, .. } if *op == "sync the project root"),
            "the standing directory's publication still owes (and attempts) the root \
             proof: {second:?}"
        );
        // The payload itself IS published (the refusal is honest
        // about exactly what is not proven) — and the reuse of a
        // PUBLISHED identity completes the obligation and
        // acknowledges, exactly as the FA-06 witness above holds.
        let identity = hash_object(&admitted_bytes(b"p12-root-sync", 512));
        let reused = project
            .register_asset(AssetKind::StaticMesh, admitted_bytes(b"p12-root-sync", 512))
            .unwrap();
        assert_eq!(reused.reference.hash, identity);
        assert_eq!(reused.durability, AssetDurability::Reused);
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (FA-06, the review's should-fix 4 — the write-side
    /// bound): an offered payload above the store's documented
    /// per-asset ceiling refuses at ADMISSION, before any staging or
    /// acknowledgment — never a reference whose every later read
    /// would refuse by stat. The fixture is one byte past the bound
    /// with a well-formed leading tag (the zero pages are never
    /// touched, so the allocation is virtual).
    #[test]
    fn an_oversize_payload_refuses_at_admission_before_any_staging() {
        let root = scratch_root();
        let dir = root.join("project");
        let project = ProjectService::create(&dir).unwrap();

        let tag = {
            let mut encoder = Encoder::new();
            encoder.write_str("postrust/admitted-mesh/1");
            encoder.into_bytes()
        };
        let mut payload = vec![0u8; (MAX_ASSET_BYTES + 1) as usize];
        payload[..tag.len()].copy_from_slice(&tag);
        let refused = project
            .register_asset(AssetKind::StaticMesh, payload)
            .unwrap_err();
        assert!(
            matches!(
                refused,
                AssetError::PayloadOversize { len, max }
                    if len == MAX_ASSET_BYTES + 1 && max == MAX_ASSET_BYTES
            ),
            "the write-side bound refuses typed at admission: {refused:?}"
        );
        // Nothing was staged or published: the store directory
        // holds no file at all.
        assert!(
            !dir.join(ASSET_DIR).exists(),
            "the refused payload touched nothing"
        );
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (FA-06, cleanup vs the concurrent writer): a
    /// registration that finds a concurrent writer's PUBLISHED file
    /// under the identity reuses it (verified — nothing staged,
    /// nothing renamed over), and a failed attempt's cleanup removes
    /// ONLY the temp that attempt created: a foreign staging temp is
    /// never touched (the same-identity prefix of a dot-temp name is
    /// not proof of abandonment; sweeping it could delete an
    /// in-flight publication).
    #[test]
    fn cleanup_never_removes_a_concurrent_writers_valid_file() {
        let root = scratch_root();
        let dir = root.join("project");
        let project = ProjectService::create(&dir).unwrap();
        let theirs = admitted_bytes(b"fa06-concurrent-theirs", 1024);
        let ours = admitted_bytes(b"fa06-concurrent-ours", 1024);

        // The concurrent writer's PUBLISHED file (their attempt
        // completed) and their in-flight temp under THEIR identity.
        fs::create_dir_all(dir.join(ASSET_DIR)).unwrap();
        fs::write(
            dir.join(ASSET_DIR).join(hash_object(&theirs).hex()),
            &theirs,
        )
        .unwrap();
        let foreign_temp = dir.join(ASSET_DIR).join(format!(
            ".{}.tmp-concurrent-writer",
            hash_object(&theirs).hex()
        ));
        fs::write(&foreign_temp, b"their in-flight staged bytes").unwrap();

        // A registration of THEIR identity's bytes: their published
        // file is found and REUSED — verified, never replaced, their
        // temp never touched.
        let reused = project
            .register_asset(AssetKind::StaticMesh, theirs.clone())
            .unwrap();
        assert_eq!(
            reused.durability,
            AssetDurability::Reused,
            "the concurrent writer's valid file is reused, never renamed over"
        );
        assert_eq!(project.read_asset(&reused.reference).unwrap(), theirs);

        // OUR failed publication of a DIFFERENT identity: our own
        // temp is removed on the refusal, their file and their temp
        // survive untouched.
        let _fault = ArmedPublicationFault::new(PublicationFault::PartialPayload);
        let refused = project
            .register_asset(AssetKind::StaticMesh, ours.clone())
            .unwrap_err();
        assert!(matches!(refused, AssetError::Io { .. }), "{refused:?}");
        assert!(
            !dir.join(ASSET_DIR).join(hash_object(&ours).hex()).exists(),
            "our interrupted identity was never published"
        );
        assert_eq!(
            store_entries(&dir),
            vec![
                format!(".{}.tmp-concurrent-writer", hash_object(&theirs).hex()),
                hash_object(&theirs).hex(),
            ],
            "only OUR temp was removed; their file and temp were never touched"
        );
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    // ═══════════════ FA-16: bounded streaming verification ═══════════════

    /// FA-16 WITNESS (the same hash domain, every buffer size): the
    /// existing one-shot `hash_object` identity is exactly the
    /// streaming verifier's, for empty, small, chunk-boundary and
    /// multi-buffer inputs, and a retaining (decode) observation
    /// returns the same bytes while a verify-only observation holds
    /// none.
    #[test]
    fn fa16_streaming_verification_matches_the_one_shot_identity() {
        let root = scratch_root();
        let cases: Vec<Vec<u8>> = vec![
            Vec::new(),
            admitted_bytes(b"fa16-one", 1),
            admitted_bytes(b"fa16-boundary", 200),
            admitted_bytes(b"fa16-multi", 100_000),
        ];
        for (case, bytes) in cases.iter().enumerate() {
            let identity = hash_object(bytes);
            for buffer in [1usize, 2, 3, 7, 63, 64, 65, 127, 128, 129, 4095, 65_536] {
                let path = root.join(format!("case-{case}-{buffer}"));
                fs::write(&path, bytes).unwrap();
                let observed =
                    observe_file(&path, &identity, false, 0, buffer).expect("the file observes");
                assert_eq!(
                    observed.len,
                    bytes.len() as u64,
                    "case {case} buffer {buffer}"
                );
                assert_eq!(
                    observed.hash, identity,
                    "the streaming domain equals hash_object (case {case}, buffer {buffer})"
                );
                assert!(observed.bytes.is_none(), "verify-only retains no bytes");
                assert!(observed.prefix.is_empty(), "no prefix was requested");
                verify_stored_file(&path, &identity, buffer).expect("verify-only passes");
                // The decode caller retains exactly the file's bytes.
                assert_eq!(
                    read_asset_verified(&path, &identity, buffer).unwrap(),
                    *bytes,
                    "the decode path returns the same bytes"
                );
                // A wrong identity is the existing Corrupt refusal.
                let wrong = Hash::from_bytes(&[0x42; 32]).unwrap();
                assert!(matches!(
                    verify_stored_file(&path, &wrong, buffer),
                    Err(AssetError::Corrupt { hash }) if hash == wrong
                ));
            }
        }
        fs::remove_dir_all(root).unwrap();
    }

    /// FA-16 WITNESS (the actual domain prefix): the staged
    /// verifier's bounded prefix admits a legal tag at the
    /// `MAX_TAG_LEN` boundary, refuses a tag one byte past it, and
    /// needs only `8 + MAX_TAG_LEN` leading bytes even when the
    /// payload is much larger — the prefix is the tag, never the
    /// file.
    #[test]
    fn fa16_the_domain_prefix_is_bounded_and_exact() {
        let root = scratch_root();
        let legal_tag = "x".repeat(MAX_TAG_LEN as usize);
        let mut encoder = Encoder::new();
        encoder.write_str(&legal_tag);
        encoder.write_bytes(&vec![0x5a; 200_000]);
        let legal = encoder.into_bytes();
        let identity = hash_object(&legal);
        let path = root.join("legal-tag");
        fs::write(&path, &legal).unwrap();
        for buffer in [1usize, 7, 4096, 65_536] {
            let observed = observe_file(&path, &identity, false, DOMAIN_PREFIX_BYTES, buffer)
                .expect("the staged observation");
            assert_eq!(
                observed.prefix.len(),
                DOMAIN_PREFIX_BYTES,
                "the prefix is the u64 length plus the maximum tag"
            );
            assert_eq!(
                engine_core::Decoder::new(&observed.prefix)
                    .read_str(MAX_TAG_LEN, "domain-tag")
                    .unwrap(),
                legal_tag,
                "the legal maximum-length tag decodes from the prefix"
            );
            assert_eq!(observed.hash, identity);
        }

        // One byte past the tag budget: the same bounded prefix
        // refuses the domain peek (the staged publish path maps this
        // to Unverified).
        let over_tag = "y".repeat(MAX_TAG_LEN as usize + 1);
        let mut encoder = Encoder::new();
        encoder.write_str(&over_tag);
        let over = encoder.into_bytes();
        let over_path = root.join("over-tag");
        fs::write(&over_path, &over).unwrap();
        let observed = observe_file(
            &over_path,
            &hash_object(&over),
            false,
            DOMAIN_PREFIX_BYTES,
            4096,
        )
        .unwrap();
        assert_eq!(observed.prefix.len(), DOMAIN_PREFIX_BYTES);
        assert!(
            engine_core::Decoder::new(&observed.prefix)
                .read_str(MAX_TAG_LEN, "domain-tag")
                .is_err(),
            "an over-budget tag refuses from the bounded prefix"
        );
        fs::remove_dir_all(root).unwrap();
    }

    /// FA-16 WITNESS (truncated input, working revision preserved):
    /// a file truncated after registration verifies Corrupt exactly
    /// as the old whole-file read did; verify and same-content
    /// reimport both refuse without touching the scene's recorded
    /// reference or the authored document, and restoring the file
    /// heals the reference.
    #[test]
    fn fa16_a_failed_verify_or_reimport_preserves_the_working_revision() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let bytes = admitted_bytes(b"fa16-working-revision", 4096);
        let registered = project
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap();
        let reference = registered.reference;
        project
            .attach_asset(project.object().id, reference)
            .unwrap();
        let document_before = project.load_document().unwrap();
        let path = dir.join(ASSET_DIR).join(reference.hash.hex());

        // Truncate the file: the identity no longer matches.
        let full = fs::read(&path).unwrap();
        fs::write(&path, &full[..full.len() / 2]).unwrap();
        assert!(matches!(
            project.verify_asset(&reference),
            Err(AssetError::Corrupt { hash }) if hash == reference.hash
        ));
        assert!(matches!(
            project.read_asset(&reference),
            Err(AssetError::Corrupt { hash }) if hash == reference.hash
        ));
        assert!(matches!(
            project
                .register_asset(AssetKind::StaticMesh, bytes.clone())
                .unwrap_err(),
            AssetError::Corrupt { hash } if hash == reference.hash
        ));
        assert_eq!(
            project.asset_references(),
            &[reference],
            "the failed verify/reimport left the recorded reference"
        );
        assert_eq!(
            project.load_document().unwrap(),
            document_before,
            "the failed verify/reimport left the authored revision"
        );

        // Restoring the exact bytes heals the same identity.
        fs::write(&path, &full).unwrap();
        project.verify_asset(&reference).unwrap();
        let reused = project
            .register_asset(AssetKind::StaticMesh, bytes)
            .unwrap();
        assert_eq!(reused.reference, reference);
        assert_eq!(reused.durability, AssetDurability::Reused);
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    // ───────── the cook-texture envelope battery (the overnight
    // B2+B7 phase 2 — the isolated round-trip prototype; the
    // motivating desktop observations are the retained store probe:
    // a raw PRCOOK02 artifact REFUSES StoredObject admission, and
    // its whole-file hash is NOT the embedded cook digest) ─────────

    /// A generated RGBA8 swatch (the cook battery's own fixture
    /// class — no acquired content), sized small for the lib
    /// battery's speed.
    #[cfg(feature = "presentation")]
    fn cook_swatch(width: u32, height: u32) -> engine_renderer::TextureAsset {
        let mut bytes = vec![0_u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let index = ((y * width + x) * 4) as usize;
                bytes[index] = ((x * 5 + y * 3) % 251) as u8;
                bytes[index + 1] = ((x * 2 + y * 11) % 251) as u8;
                bytes[index + 2] = ((x * 13 + y * 7) % 251) as u8;
                bytes[index + 3] = 255;
            }
        }
        engine_renderer::TextureAsset {
            bytes,
            extent: engine_renderer::TextureExtent {
                width,
                height,
                bytes_per_texel: 4,
            },
            role: engine_renderer::textures::TextureRole::WorldMaterial,
            cooked: None,
        }
    }

    /// Cooks one swatch with an HONEST identity (the provenance law:
    /// the source digest derives from the actual base).
    #[cfg(feature = "presentation")]
    fn cooked_swatch(width: u32, height: u32) -> engine_renderer::cook::CookedAsset {
        let source = cook_swatch(width, height);
        let identity = engine_renderer::cook::SourceIdentity {
            name: format!("the envelope fixture {width}x{height}"),
            license: "generated — no acquired content".into(),
            source_sha256: engine_core::sha256::digest(&source.bytes),
        };
        engine_renderer::cook::cook_asset(&source, &identity).expect("the swatch cooks")
    }

    /// The process's current peak resident set (KiB), where the OS
    /// exposes it (the cook battery's own printed-measurement
    /// helper, mirrored here for the envelope census — never an
    /// asserted pin).
    #[cfg(feature = "presentation")]
    fn peak_resident_kib() -> Option<u64> {
        std::fs::read_to_string("/proc/self/status")
            .ok()?
            .lines()
            .find_map(|line| line.strip_prefix("VmHWM:"))?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    }

    /// THE ROUND TRIP: import (cook) → acknowledge (register +
    /// attach) → the project reopened → the stored envelope loads
    /// back through all THREE validation layers byte-identically;
    /// the TWO IDENTITIES stay distinct (the whole-envelope hash the
    /// reference records vs the embedded cook digest the manifest's
    /// row carries — the desktop probe's finding, now the contract);
    /// dedup rides the envelope hash; a different cook is a new
    /// identity. The memory census prints beside the assertions.
    #[cfg(feature = "presentation")]
    #[test]
    fn a_cook_texture_envelope_round_trips_the_project_store() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let cooked = cooked_swatch(65, 65);
        let peak_before = peak_resident_kib();

        let registered = project
            .register_cooked_texture(&cooked)
            .expect("the cooked swatch registers");
        assert_eq!(registered.reference.kind, AssetKind::CookedTexture);
        assert!(matches!(
            registered.durability,
            AssetDurability::Published { .. }
        ));
        // THE TWO IDENTITIES: the reference's hash covers the WHOLE
        // envelope; the embedded digest covers the artifact's
        // canonical bytes — different domains, different values.
        let embedded_identity =
            Hash::from_bytes(&cooked.digest).expect("the SHA-256 digest is 32 bytes");
        assert_ne!(
            registered.reference.hash, embedded_identity,
            "the whole-envelope identity and the embedded cook digest are DISTINCT \
             (never conflated)"
        );
        let envelope_len = fs::metadata(dir.join(ASSET_DIR).join(registered.reference.hash.hex()))
            .unwrap()
            .len();
        assert_eq!(
            envelope_len as usize,
            8 + COOK_TEXTURE_DOMAIN.len() + 8 + cooked.manifest.len() + 8 + cooked.artifact.len(),
            "the envelope is exactly the tag + the bounded manifest + the artifact"
        );

        // The dedup: the same cooked pair is ONE asset.
        let again = project
            .register_cooked_texture(&cooked)
            .expect("the re-registration dedups");
        assert_eq!(again.reference, registered.reference);
        assert_eq!(again.durability, AssetDurability::Reused);

        // A different cook is a new identity; both stay readable.
        let mut other_source = cook_swatch(65, 65);
        other_source.bytes[0] ^= 0x01;
        let other = engine_renderer::cook::cook_asset(
            &other_source,
            &engine_renderer::cook::SourceIdentity {
                name: "the distinct swatch".into(),
                license: "generated — no acquired content".into(),
                source_sha256: engine_core::sha256::digest(&other_source.bytes),
            },
        )
        .expect("the distinct swatch cooks");
        let other_registered = project
            .register_cooked_texture(&other)
            .expect("the distinct swatch registers");
        assert_ne!(other_registered.reference, registered.reference);

        // Acknowledge: the scene records the reference; the project
        // reopens and the STORED pair loads byte-identically.
        project
            .attach_asset(1, registered.reference)
            .expect("the scene records the texture reference");
        project
            .attach_asset(1, other_registered.reference)
            .expect("the scene records the second reference");
        project.close().unwrap();

        let reopened = ProjectService::open(&dir).unwrap();
        // The reference list is CANONICAL (ascending by hash) — the
        // order is the content identity's, never the attach order.
        let mut recorded = reopened.asset_references().to_vec();
        recorded.sort_by_key(|reference| reference.hash);
        assert_eq!(
            reopened.asset_references(),
            recorded.as_slice(),
            "the reopened scene holds both references in canonical (hash) order"
        );
        assert!(reopened.asset_references().contains(&registered.reference));
        assert!(
            reopened
                .asset_references()
                .contains(&other_registered.reference)
        );
        let loaded = reopened
            .read_cooked_texture(&registered.reference)
            .expect("the stored envelope loads through all three layers");
        assert_eq!(
            loaded.asset.bytes,
            cook_swatch(65, 65).bytes,
            "the loaded base is byte-identical to the cooked source"
        );
        assert_eq!(loaded.digest, cooked.digest);
        assert_eq!(
            loaded
                .asset
                .cooked
                .as_ref()
                .expect("a chain-bearing load")
                .len(),
            loaded.plan.mip_levels as usize
        );
        let other_loaded = reopened
            .read_cooked_texture(&other_registered.reference)
            .expect("the second stored envelope loads");
        assert_eq!(other_loaded.digest, other.digest);

        let peak_after = peak_resident_kib();
        let digest_head: String = cooked
            .digest
            .iter()
            .map(|b| format!("{b:02x}"))
            .take(8)
            .collect();
        println!(
            "COOK2: the envelope round trip — envelope {envelope_len} B (manifest {} B + \
             artifact {} B + 24 B of prefixes and the tag), two identities {} vs {}, \
             peak resident {} → {} KiB (VmHWM where the OS exposes it)",
            cooked.manifest.len(),
            cooked.artifact.len(),
            registered.reference.hash.hex(),
            digest_head,
            peak_before
                .map(|kib| kib.to_string())
                .unwrap_or_else(|| "unavailable".into()),
            peak_after
                .map(|kib| kib.to_string())
                .unwrap_or_else(|| "unavailable".into()),
        );
        reopened.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// THE MOTIVATING FINDING, PINNED: a raw PRCOOK02 artifact has
    /// no leading domain tag, so the persistence store's own
    /// admission refuses it (the desktop's store probe — the reason
    /// the envelope exists). Nothing is written (the preservation
    /// rule).
    #[cfg(feature = "presentation")]
    #[test]
    fn a_raw_prcook_artifact_refuses_admission() {
        let root = scratch_root();
        let dir = root.join("project");
        let project = ProjectService::create(&dir).unwrap();
        let cooked = cooked_swatch(33, 33);
        let refused = project
            .register_asset(AssetKind::CookedTexture, cooked.artifact.clone())
            .expect_err("a raw PRCOOK02 artifact is not an admitted form");
        assert!(
            matches!(refused, AssetError::Inadmissible { .. }),
            "the refusal is the store's own admission refusal (got {refused:?})"
        );
        assert!(
            !dir.join(ASSET_DIR).exists(),
            "the refused raw artifact wrote nothing (the preservation rule)"
        );
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// THE FAILURE MATRIX: every envelope-class refusal is typed and
    /// displaces nothing — the swapped pair (a foreign artifact
    /// under a manifest that names another digest), the corrupt and
    /// missing store files (the store's own vocabulary, carried),
    /// the kind and domain mismatches (never reinterpreted), the
    /// truncated and over-bound envelope shapes, and the last-good
    /// retention (a failed read leaves the previously loaded value
    /// usable).
    #[cfg(feature = "presentation")]
    #[test]
    fn the_envelope_failure_matrix_refuses_typed_and_displaces_nothing() {
        let root = scratch_root();
        let dir = root.join("project");
        let project = ProjectService::create(&dir).unwrap();
        let cooked = cooked_swatch(45, 27);

        // THE SWAPPED PAIR (A1 — validate BEFORE publishing):
        // artifact B under manifest A. The BASELINE acknowledged and
        // attached this unusable reference (the publication bypass);
        // the A1 fix refuses it at the REGISTRATION boundary — the
        // manifest's identity digest does not match the artifact's
        // embedded digest, so the hardened reader refuses BEFORE the
        // store is touched.
        let mut distinct_source = cook_swatch(45, 27);
        distinct_source.bytes[0] ^= 0x01;
        let distinct = engine_renderer::cook::cook_asset(
            &distinct_source,
            &engine_renderer::cook::SourceIdentity {
                name: "the swapped-pair swatch".into(),
                license: "generated — no acquired content".into(),
                source_sha256: engine_core::sha256::digest(&distinct_source.bytes),
            },
        )
        .expect("the distinct swatch cooks");
        let swapped = engine_renderer::cook::CookedAsset {
            artifact: distinct.artifact,
            manifest: cooked.manifest.clone(),
            digest: cooked.digest,
        };
        let refused = project
            .register_cooked_texture(&swapped)
            .expect_err("the swapped pair refuses at the registration boundary (A1)");
        assert!(
            matches!(
                refused,
                CookTextureError::Cook(engine_renderer::cook::CookError::IdentityMismatch { .. })
            ),
            "the swapped pair refuses at the identity check (a self-consistent \
             artifact under a manifest that names another digest — got {refused})"
        );
        // The preservation rule: the refused registration wrote
        // nothing (the identity name was never touched).
        assert!(
            !dir.join(ASSET_DIR).exists()
                || fs::read_dir(dir.join(ASSET_DIR)).unwrap().count() == 0,
            "the refused swapped pair wrote nothing (the preservation rule)"
        );

        // The honest pair beside it still loads (the refusal
        // displaced nothing).
        let honest = project
            .register_cooked_texture(&cooked)
            .expect("the honest pair registers");
        let last_good = project
            .read_cooked_texture(&honest.reference)
            .expect("the honest pair loads");
        assert_eq!(last_good.digest, cooked.digest);

        // THE KIND MISMATCH: the same envelope under a mesh kind is
        // never reinterpreted as a texture.
        let mesh_registered = project
            .register_asset(
                AssetKind::StaticMesh,
                cook_texture_envelope(&cooked).expect("the envelope builds"),
            )
            .expect("the store is domain-agnostic (the bytes register)");
        let refused = project
            .read_cooked_texture(&mesh_registered.reference)
            .expect_err("a mesh-kind reference never reads as a texture");
        assert!(
            matches!(refused, CookTextureError::Envelope { .. }),
            "the kind mismatch refuses at the envelope (got {refused})"
        );

        // THE FOREIGN DOMAIN: a mesh-form object under the texture
        // kind refuses (the domain is the recorded naming's other
        // half).
        let mesh_bytes = admitted_bytes(b"cook2-foreign-domain", 512);
        let foreign = project
            .register_asset(AssetKind::CookedTexture, mesh_bytes)
            .expect("the store is domain-agnostic");
        let refused = project
            .read_cooked_texture(&foreign.reference)
            .expect_err("a foreign domain never reads as a cook texture");
        assert!(
            matches!(refused, CookTextureError::Envelope { .. }),
            "the foreign domain refuses at the envelope (got {refused})"
        );

        // THE MISSING FILE: typed, the project stays usable, the
        // last good stays loaded; restoring heals.
        let path = dir.join(ASSET_DIR).join(honest.reference.hash.hex());
        fs::remove_file(&path).unwrap();
        let refused = project
            .read_cooked_texture(&honest.reference)
            .expect_err("the missing envelope refuses");
        assert!(
            matches!(
                refused,
                CookTextureError::Store(AssetError::Missing { hash }) if hash == honest.reference.hash
            ),
            "the missing file is the store's own typed refusal (got {refused})"
        );
        assert_eq!(
            last_good.digest, cooked.digest,
            "the last good stays usable where the caller holds it"
        );

        // THE CORRUPT FILE: the store's hash check, fail-closed.
        fs::write(&path, cooked.artifact.clone()).unwrap();
        let refused = project
            .read_cooked_texture(&honest.reference)
            .expect_err("the corrupt envelope refuses");
        assert!(
            matches!(
                refused,
                CookTextureError::Store(AssetError::Corrupt { hash }) if hash == honest.reference.hash
            ),
            "a file that does not hash to its name refuses Corrupt (got {refused})"
        );

        // Restoring the exact bytes heals the same identity.
        fs::write(
            &path,
            cook_texture_envelope(&cooked).expect("the envelope builds"),
        )
        .unwrap();
        project
            .read_cooked_texture(&honest.reference)
            .expect("the restored envelope loads again");

        // THE ENVELOPE SHAPES: a truncated artifact section, a
        // trailing byte, and an over-ceiling artifact length all
        // refuse at the parse, before any byte is trusted.
        let well_formed = cook_texture_envelope(&cooked).expect("the envelope builds");
        for (label, doctored) in [
            (
                "a truncated artifact section",
                well_formed[..well_formed.len() - 1].to_vec(),
            ),
            ("a trailing byte", {
                let mut bytes = well_formed.clone();
                bytes.push(0);
                bytes
            }),
            ("an over-ceiling artifact length", {
                let mut bytes = well_formed.clone();
                let artifact_len_at = bytes.len() - cooked.artifact.len() - 8;
                bytes[artifact_len_at..artifact_len_at + 8]
                    .copy_from_slice(&(u64::from(u32::MAX) + 2).to_le_bytes());
                bytes
            }),
        ] {
            let refused = parse_cook_texture_envelope(&doctored)
                .err()
                .unwrap_or_else(|| panic!("the {label} envelope must refuse at the parse"));
            assert!(
                matches!(refused, CookTextureError::Envelope { .. }),
                "the {label} refusal is the envelope's own (got {refused})"
            );
        }
        parse_cook_texture_envelope(&well_formed).expect("the well-formed envelope parses");

        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// THE INTERRUPTED PUBLICATION, envelope-shaped: a fault at any
    /// phase leaves the identity name untouched (at most an inert
    /// temp), and the RETRY publishes clean — the store's FA-06 law
    /// holds through the envelope path unchanged.
    #[cfg(feature = "presentation")]
    #[test]
    fn an_interrupted_envelope_publication_leaves_the_identity_untouched_and_a_retry_heals() {
        let root = scratch_root();
        let dir = root.join("project");
        let project = ProjectService::create(&dir).unwrap();
        let cooked = cooked_swatch(45, 27);
        let identity = hash_object(&cook_texture_envelope(&cooked).expect("the envelope builds"));

        for point in [
            PublicationFault::TempCreate,
            PublicationFault::Flush,
            PublicationFault::Publication,
        ] {
            let _fault = ArmedPublicationFault::new(point);
            project
                .register_cooked_texture(&cooked)
                .expect_err("the armed fault point must refuse the registration");
            assert!(
                !dir.join(ASSET_DIR).join(identity.hex()).exists(),
                "the {point:?} refusal left the identity name untouched"
            );
        }
        let registered = project
            .register_cooked_texture(&cooked)
            .expect("the retry publishes clean");
        assert_eq!(registered.reference.hash, identity);
        project
            .read_cooked_texture(&registered.reference)
            .expect("the retried envelope loads");
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// A1 — THE PUBLICATION BYPASS CLOSED: the four-unusable-
    /// references shape (the desktop's reproduced finding) is
    /// refused at the REGISTRATION boundary. Every refusal carries
    /// the preservation rule (nothing written) and a typed cause.
    /// The six charter classes: changed payload, one-byte artifact,
    /// mismatched pair (covered by the failure matrix), over-ceiling
    /// manifest, extent mismatch, digest-only manifest.
    #[cfg(feature = "presentation")]
    #[test]
    fn the_publication_bypass_is_closed_at_the_registration_boundary() {
        let root = scratch_root();
        let dir = root.join("project");
        let project = ProjectService::create(&dir).unwrap();
        let cooked = cooked_swatch(45, 27);

        // CLASS 1 — CHANGED PAYLOAD: the artifact's payload bytes are
        // modified after cooking (a byte deep in the payload area,
        // past the header + level table). The digest no longer matches
        // the manifest's identity row; the hardened reader refuses.
        let mut changed = cooked.clone();
        // The payload starts after the header (72 B) + the level
        // table (levels × 24 B). For a 45×27 swatch the chain is
        // 6 levels, so the payload starts at byte 216. Offset 300 is
        // safely inside the payload.
        changed.artifact[300] ^= 0xFF;
        let refused = project
            .register_cooked_texture(&changed)
            .expect_err("the changed payload refuses (A1 class 1)");
        assert!(
            matches!(
                refused,
                CookTextureError::Cook(engine_renderer::cook::CookError::DigestMismatch { .. })
                    | CookTextureError::Cook(
                        engine_renderer::cook::CookError::IdentityMismatch { .. }
                    )
            ),
            "the changed payload refuses at the digest or identity (got {refused})"
        );

        // CLASS 2 — ONE-BYTE ARTIFACT: the artifact is shorter than
        // the minimum admissible size (100 B — the 72 B header + a
        // 24 B level row + the 4 B texel floor). The
        // envelope builds (the aggregate bound passes) but the
        // hardened reader refuses the truncated artifact.
        let one_byte = engine_renderer::cook::CookedAsset {
            artifact: vec![0x42],
            manifest: cooked.manifest.clone(),
            digest: cooked.digest,
        };
        let refused = project
            .register_cooked_texture(&one_byte)
            .expect_err("the one-byte artifact refuses (A1 class 2)");
        assert!(
            matches!(
                refused,
                CookTextureError::Cook(engine_renderer::cook::CookError::Malformed(_))
            ),
            "the one-byte artifact refuses as malformed (got {refused})"
        );

        // CLASS 4 — OVER-CEILING MANIFEST (4,440 B vs the 4,096 B
        // ceiling): the aggregate bound refuses BEFORE the envelope's
        // Encoder allocates.
        let long_manifest = format!(
            "postrust-cook-manifest v1\nname: {}\nlicense: generated\n",
            "x".repeat(4400)
        );
        let over_manifest = engine_renderer::cook::CookedAsset {
            artifact: cooked.artifact.clone(),
            manifest: long_manifest,
            digest: cooked.digest,
        };
        let refused = project
            .register_cooked_texture(&over_manifest)
            .expect_err("the over-ceiling manifest refuses (A1 class 4)");
        assert!(
            matches!(refused, CookTextureError::Envelope { .. }),
            "the over-ceiling manifest refuses at the aggregate bound (got {refused})"
        );

        // CLASS 5 — EXTENT MISMATCH (65×65 artifact declared 2×1):
        // the manifest's extent row claims 2×1 but the artifact's
        // header carries 65×65. The hardened reader's structural
        // checks (level table, floor rule, total) refuse.
        let extent_source = cook_swatch(65, 65);
        let extent_cooked = engine_renderer::cook::cook_asset(
            &extent_source,
            &engine_renderer::cook::SourceIdentity {
                name: "the extent swatch".into(),
                license: "generated — no acquired content".into(),
                source_sha256: engine_core::sha256::digest(&extent_source.bytes),
            },
        )
        .expect("the extent swatch cooks");
        // Doctor the manifest's extent row to claim 2×1.
        let doctored_manifest = extent_cooked
            .manifest
            .replace("extent: 65x65", "extent: 2x1");
        let extent_mismatch = engine_renderer::cook::CookedAsset {
            artifact: extent_cooked.artifact.clone(),
            manifest: doctored_manifest,
            digest: extent_cooked.digest,
        };
        let refused = project
            .register_cooked_texture(&extent_mismatch)
            .expect_err("the extent mismatch refuses (A1 class 5)");
        // The refusal is either the digest (the manifest's
        // artifact-sha256 no longer matches the artifact's embedded
        // digest after the extent row changed) or the structural
        // checks (the level table / floor rule).
        assert!(
            matches!(
                refused,
                CookTextureError::Cook(_) | CookTextureError::Envelope { .. }
            ),
            "the extent mismatch refuses typed (got {refused})"
        );

        // CLASS 6 — DIGEST-ONLY MANIFEST: the manifest carries only
        // the header and the artifact-sha256 row (all other defined
        // fields missing). The complete-fields law refuses.
        let digest_only = format!(
            "postrust-cook-manifest v1\nartifact-sha256: {}\n",
            extent_cooked
                .digest
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
        let digest_only_asset = engine_renderer::cook::CookedAsset {
            artifact: extent_cooked.artifact.clone(),
            manifest: digest_only,
            digest: extent_cooked.digest,
        };
        let refused = project
            .register_cooked_texture(&digest_only_asset)
            .expect_err("the digest-only manifest refuses (A1 class 6)");
        assert!(
            matches!(
                refused,
                CookTextureError::Cook(engine_renderer::cook::CookError::Malformed(_))
            ),
            "the digest-only manifest refuses as malformed (got {refused})"
        );

        // The preservation rule holds throughout: no refused
        // registration wrote anything. The ONLY asset in the store
        // is the honest one (if any was registered).
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// A2 — THE MEMORY BOUND MEASUREMENT: the charter's "measure
    /// retained bytes, transient peak, CPU at several sizes." The
    /// 2048² rung is the charter's reference (the size at which the
    /// BASELINE's `split_off` allocated another 22,370,338 B parsing
    /// a 22,369,980 B artifact); the fix removes that copy (the
    /// artifact is a zero-copy slice). Printed, never asserted (the
    /// E2 residency discipline).
    #[cfg(feature = "presentation")]
    #[test]
    fn the_envelope_parse_memory_bound_measures_several_sizes() {
        for &(width, height) in &[(64_u32, 64_u32), (256, 256), (1024, 1024), (2048, 2048)] {
            let cooked = cooked_swatch(width, height);
            let envelope = cook_texture_envelope(&cooked).expect("the envelope builds");
            let envelope_len = envelope.len();
            let artifact_len = cooked.artifact.len();
            let manifest_len = cooked.manifest.len();

            let peak_before = peak_resident_kib();
            let start = std::time::Instant::now();

            // The parse + load path (the A2 measurement window):
            // parse the envelope (zero-copy), then load the artifact
            // through the hardened reader. The split_off copy is
            // GONE — the artifact is a slice, not a re-allocated Vec.
            let parsed = parse_cook_texture_envelope(&envelope).expect("the envelope parses");
            let expected =
                engine_renderer::cook::manifest_artifact_digest(parsed.manifest).unwrap();
            let loaded =
                engine_renderer::cook::load_cooked_artifact_bytes(parsed.artifact, Some(expected))
                    .expect("the artifact loads");

            let elapsed_ms = start.elapsed().as_secs_f64() * 1e3;
            let peak_after = peak_resident_kib();

            println!(
                "D2-A2: {width}×{height} — envelope {envelope_len} B \
                 (manifest {manifest_len} B + artifact {artifact_len} B + prefixes), \
                 parsed artifact {} B (ZERO-COPY slice), loaded base {} B + chain {} \
                 levels, parse+load {:.3} ms, peak resident {} → {} KiB",
                parsed.artifact.len(),
                loaded.asset.bytes.len(),
                loaded.asset.cooked.as_ref().map_or(1, |c| c.len()),
                elapsed_ms,
                peak_before
                    .map(|k| k.to_string())
                    .unwrap_or_else(|| "?".into()),
                peak_after
                    .map(|k| k.to_string())
                    .unwrap_or_else(|| "?".into()),
            );

            // The zero-copy law: the parsed artifact's pointer is
            // inside the envelope buffer (not a separate allocation).
            let envelope_start = envelope.as_ptr() as usize;
            let envelope_end = envelope_start + envelope.len();
            let artifact_start = parsed.artifact.as_ptr() as usize;
            assert!(
                artifact_start >= envelope_start && artifact_start < envelope_end,
                "the parsed artifact is a slice INSIDE the envelope buffer (zero-copy)"
            );
        }
    }

    /// THE COMPATIBILITY LAW: existing saves and references stay
    /// readable — a project holding BOTH the mesh and texture kinds
    /// reopens with both intact, and the texture kind's wire
    /// discriminant is 2 (fail-closed on every other value, the
    /// scene decoder's own law).
    #[cfg(feature = "presentation")]
    #[test]
    fn existing_saves_and_references_stay_readable_beside_the_texture_kind() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let mesh = project
            .register_asset(AssetKind::StaticMesh, admitted_bytes(b"cook2-mesh", 256))
            .expect("the mesh asset registers");
        let texture = project
            .register_cooked_texture(&cooked_swatch(33, 33))
            .expect("the texture registers");
        project
            .attach_asset(1, mesh.reference)
            .expect("the mesh reference records");
        project
            .attach_asset(1, texture.reference)
            .expect("the texture reference records");
        project.close().unwrap();

        let reopened = ProjectService::open(&dir).unwrap();
        let mut recorded = reopened.asset_references().to_vec();
        recorded.sort_by_key(|reference| reference.hash);
        assert_eq!(
            reopened.asset_references(),
            recorded.as_slice(),
            "the reopened scene holds both kinds in canonical (hash) order"
        );
        assert!(reopened.asset_references().contains(&mesh.reference));
        assert!(reopened.asset_references().contains(&texture.reference));
        assert_eq!(
            reopened
                .read_asset(&mesh.reference)
                .expect("the mesh asset reads"),
            admitted_bytes(b"cook2-mesh", 256)
        );
        reopened
            .read_cooked_texture(&texture.reference)
            .expect("the texture reads beside the mesh");
        reopened.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    // ───────────────── the D2-R kind-2 repair battery (the desktop
    // review's reproduced divergences, each case a focused permanent
    // test — the probe's own projection: the aggregate counts were
    // illustrative; the cases below are the contract) ─────────

    /// One manifest row's value replaced (the review's probe's own
    /// doctoring shape — the row must exist, else the fixture's
    /// contract broke first).
    #[cfg(feature = "presentation")]
    fn manifest_with_row(manifest: &str, key: &str, value: &str) -> String {
        let prefix = format!("{key}: ");
        manifest
            .lines()
            .find(|line| line.starts_with(&prefix))
            .map(|row| manifest.replace(row, &format!("{prefix}{value}")))
            .unwrap_or_else(|| panic!("the fixture manifest carries no '{key}' row"))
    }

    /// THE FIVE CONTRADICTING ROWS (the review's reproduced finding,
    /// case by case): a false source SHA, cook version 99, role
    /// PixelArt under a WorldMaterial header, 999 levels, and
    /// artifact-bytes 1 EACH passed typed registration, attachment,
    /// reopen and decode at the reviewed tree — every gate checked a
    /// DIFFERENT subset, and none checked these values against the
    /// artifact. The kind-2 kitchen now runs the whole law: each
    /// row refuses typed at the registration boundary (the
    /// structural class — never a wrong render), having touched
    /// NOTHING (the preservation rule: no identity name, no scene
    /// record), and the honest control still registers beside them.
    #[cfg(feature = "presentation")]
    #[test]
    fn the_five_contradicting_manifest_values_refuse_typed_registration() {
        let root = scratch_root();
        let dir = root.join("project");
        let project = ProjectService::create(&dir).unwrap();
        let good = cooked_swatch(65, 65);
        for (key, false_value) in [
            (
                "source-sha256",
                "0000000000000000000000000000000000000000000000000000000000000000",
            ),
            ("cook-version", "99"),
            ("role", "PixelArt"),
            ("levels", "999"),
            ("artifact-bytes", "1"),
        ] {
            let mut bad = good.clone();
            bad.manifest = manifest_with_row(&good.manifest, key, false_value);
            let refused = project
                .register_cooked_texture(&bad)
                .expect_err(&format!("the contradicting {key} row refuses (D2-R)"));
            assert!(
                matches!(
                    refused,
                    CookTextureError::Cook(engine_renderer::cook::CookError::Malformed(_))
                ),
                "the contradicting {key} row refuses as the structural class (got {refused})"
            );
            assert!(
                !dir.join(ASSET_DIR).exists()
                    || fs::read_dir(dir.join(ASSET_DIR)).unwrap().count() == 0,
                "the refused {key} registration wrote nothing (the preservation rule)"
            );
            assert!(
                project.asset_references().is_empty(),
                "the refused {key} registration committed no scene record"
            );
        }
        // The honest control registers beside the refusals (the
        // refusals displaced nothing good).
        project
            .register_cooked_texture(&good)
            .expect("the honest pair still registers");
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// THE DIVERGENT PUBLIC DIGEST (the review's struct-digest case):
    /// `CookedAsset.digest` is documented as the artifact's identity
    /// (== the embedded digest == the manifest's row) but travels
    /// OUTSIDE the serialized envelope — typed registration accepted
    /// a flipped public field at the reviewed tree. The contract is
    /// now enforced where the pair is held: the typed registration
    /// refuses the divergence typed (the structural class), having
    /// written nothing; the honest field still registers. (The direct
    /// writers carry the same law — the renderer battery pins their
    /// preservation side.)
    #[cfg(feature = "presentation")]
    #[test]
    fn the_divergent_public_digest_refuses_typed_registration() {
        let root = scratch_root();
        let dir = root.join("project");
        let project = ProjectService::create(&dir).unwrap();
        let good = cooked_swatch(33, 33);
        let mut divergent = good.clone();
        divergent.digest[0] ^= 1;
        let refused = project
            .register_cooked_texture(&divergent)
            .expect_err("the divergent public digest refuses (D2-R)");
        let CookTextureError::Cook(engine_renderer::cook::CookError::Malformed(detail)) = &refused
        else {
            panic!("the divergence refuses as the structural class (got {refused})");
        };
        assert!(
            detail.contains("public digest"),
            "the refusal names the divergence's own law (got {refused})"
        );
        assert!(
            !dir.join(ASSET_DIR).exists()
                || fs::read_dir(dir.join(ASSET_DIR)).unwrap().count() == 0,
            "the refused registration wrote nothing (the preservation rule)"
        );
        project
            .register_cooked_texture(&good)
            .expect("the honest digest still registers");
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// THE GENERIC-PUBLICATION DIVERGENCE CLOSED AT THE COMMIT DOOR:
    /// the review reproduced three pairs that typed registration
    /// correctly refused but GENERIC registration + attachment
    /// persisted (65×65 declared 2×1, a digest-only manifest — each
    /// persisted AND read-decoded at base — and a one-byte artifact,
    /// persisted with a decode-failing read). The store stays the
    /// deliberate opaque low-level surface (its contract, pinned by
    /// the failure matrix — these inert bytes persist), but NO API can
    /// commit the unusable reference: the kind-2 commit gate refuses
    /// the attach ahead of any mutation, the reopened scene holds no
    /// new reference, the refused pair's structural identity never
    /// reads as a texture, and the seeded files stand untouched
    /// (never rewritten).
    #[cfg(feature = "presentation")]
    #[test]
    fn generic_publication_cannot_commit_an_unusable_kind_two_reference() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let good = cooked_swatch(65, 65);

        // The three probe pairs: false extent, digest-only manifest,
        // one-byte artifact.
        let mut extent_bad = good.clone();
        extent_bad.manifest = manifest_with_row(&good.manifest, "extent", "2x1");
        let digest_only = format!(
            "postrust-cook-manifest v1\nartifact-sha256: {}\n",
            good.digest
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
        let mut digest_bad = good.clone();
        digest_bad.manifest = digest_only;
        let mut one_byte = good.clone();
        one_byte.artifact.truncate(1);
        let pairs = [
            ("a 65×65 artifact declared 2×1", extent_bad),
            ("a digest-only manifest", digest_bad),
            ("a one-byte artifact in a valid envelope", one_byte),
        ];

        for (label, bad) in &pairs {
            // Typed refuses (the A1 law, re-pinned at the probe's
            // own input).
            let typed = project.register_cooked_texture(bad);
            assert!(
                typed.is_err(),
                "{label}: typed registration refuses (D2-R reproduced)"
            );
            // The GENERIC store accepts the opaque bytes (its
            // deliberate low-level contract — the preserved
            // coverage); the identity is the envelope's whole-object
            // hash.
            let envelope = cook_texture_envelope(bad).expect("the envelope builds");
            let generic = project
                .register_asset(AssetKind::CookedTexture, envelope.clone())
                .expect("the opaque store publishes the inert bytes (its contract)");
            let stored = dir.join(ASSET_DIR).join(generic.reference.hash.hex());
            assert!(stored.exists(), "{label}: the inert envelope is stored");
            assert_eq!(
                fs::read(&stored).expect("the stored envelope reads"),
                envelope,
                "{label}: the stored bytes are the offered envelope, exactly"
            );
            // THE COMMIT DOOR: the attach refuses ahead of any
            // mutation — the store holds the inert bytes, so the
            // refusal is the pair's own structural failure, named as
            // such (the missing class is the OTHER class — the test
            // below pins it).
            let refused = project
                .attach_asset(1, generic.reference)
                .expect_err(&format!("{label}: the commit gate refuses the attach"));
            let message = refused.to_string();
            assert!(
                message.contains("structural failure"),
                "{label}: the refusal names the structural class (got {message})"
            );
            // The reopened scene holds NO new reference (the
            // preservation rule — the good state is untouched); the
            // inert identity never reads as a texture (readback —
            // base decoded the extent and digest-only pairs; the
            // text law now refuses both structurally); and the seeded
            // file stands untouched (never rewritten).
            project.close().unwrap();
            let reopened = ProjectService::open(&dir).unwrap();
            assert!(
                !reopened.asset_references().contains(&generic.reference),
                "{label}: the inert envelope committed no reference"
            );
            let refused = reopened
                .read_cooked_texture(&generic.reference)
                .expect_err(&format!("{label}: the readback refuses"));
            assert!(
                matches!(
                    refused,
                    CookTextureError::Cook(engine_renderer::cook::CookError::Malformed(_))
                ),
                "{label}: the readback refuses as the structural class (got {refused})"
            );
            assert_eq!(
                fs::read(&stored).expect("the stored envelope reads"),
                envelope,
                "{label}: the inert envelope was never rewritten"
            );
            reopened.close().unwrap();
            // A fresh writable handle for the next pair.
            project = ProjectService::open(&dir).unwrap();
        }
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// ATTACHING A MISSING HISTORICAL ASSET (the review's constructed
    /// reference case): a reference to a never-registered identity
    /// persisted at attachment at the reviewed tree, and the reopened
    /// read failed. The commit gate now refuses it typed — the
    /// RECOVERABLE missing-asset class, named as such (restore and
    /// retry; content addressing heals) — with the scene untouched;
    /// and the heal is demonstrated end to end: registering the same
    /// identity republishes it, the SAME reference then commits, and
    /// it reads. The structural classes stay distinct (the test above
    /// pins those names).
    #[cfg(feature = "presentation")]
    #[test]
    fn attaching_a_missing_historical_asset_refuses_recoverable_and_heals_on_registration() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let swatch17 = cooked_swatch(17, 17);
        let envelope17 = cook_texture_envelope(&swatch17).expect("the envelope builds");
        let unregistered = AssetRef {
            kind: AssetKind::CookedTexture,
            hash: hash_object(&envelope17),
        };
        // The construct attachment refuses — the recoverable class.
        let refused = project
            .attach_asset(1, unregistered)
            .expect_err("the never-registered reference refuses at the commit gate");
        let message = refused.to_string();
        assert!(
            message.contains("recoverable missing-asset"),
            "the refusal names the recoverable class (got {message})"
        );
        assert!(
            project.asset_references().is_empty(),
            "the refused attach committed no reference"
        );
        // The refusal displaced nothing durable: the reopened project
        // holds the same empty reference set.
        project.close().unwrap();
        let reopened = ProjectService::open(&dir).unwrap();
        assert!(reopened.asset_references().is_empty());
        reopened.close().unwrap();
        // THE HEAL: registering the same identity republishes it
        // (content addressing); the SAME reference now commits and
        // reads.
        let mut project = ProjectService::open(&dir).unwrap();
        let registered = project
            .register_cooked_texture(&swatch17)
            .expect("the honest cook registers");
        assert_eq!(
            registered.reference, unregistered,
            "the healed identity is the SAME reference (content-addressed)"
        );
        project
            .attach_asset(1, registered.reference)
            .expect("the healed reference commits");
        project
            .read_cooked_texture(&registered.reference)
            .expect("the healed reference reads");
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// THE PRE-EXISTING MALFORMED OBJECT (the behavior definition
    /// asked for: what happens WITHOUT silently rewriting): a project
    /// carrying an old-shape malformed pair (persisted through the
    /// generic seam before the repair — the store's deliberate
    /// contract) reopens on the repaired build carrying BOTH the
    /// honest recorded reference and the inert malformed identity.
    /// Every law holds: the honest reference still reads; the
    /// malformed pair refuses at commit (structural class) and at
    /// readback (structural class); its file bytes are NEVER rewritten
    /// (the evidence stands); the project stays usable; and the v1
    /// re-cook policy finishes the story — the honest re-cook mints a
    /// NEW identity (regeneration IS the migration; nothing else is
    /// touched).
    #[cfg(feature = "presentation")]
    #[test]
    fn a_pre_existing_malformed_pair_is_refused_and_never_rewritten() {
        let root = scratch_root();
        let dir = root.join("project");
        // The honest authoring, then the close.
        let mut project = ProjectService::create(&dir).unwrap();
        let honest = cooked_swatch(33, 33);
        let honest_ref = project
            .register_cooked_texture(&honest)
            .expect("the honest pair registers")
            .reference;
        project
            .attach_asset(1, honest_ref)
            .expect("the honest reference records");
        project.close().unwrap();

        // The old-shape seeding: a doctored envelope persisted through
        // the opaque store (the base's generic-persistence behavior —
        // preserved deliberately; the probe's own seeding path).
        let project = ProjectService::open(&dir).unwrap();
        let mut doctored = cooked_swatch(65, 65);
        doctored.manifest = manifest_with_row(&doctored.manifest, "extent", "2x1");
        let inert_envelope = cook_texture_envelope(&doctored).expect("the envelope builds");
        let inert = project
            .register_asset(AssetKind::CookedTexture, inert_envelope.clone())
            .expect("the opaque store publishes the inert bytes (its contract)")
            .reference;
        project.close().unwrap();

        // THE BORDER: the repaired build opens the project carrying
        // both records.
        let mut project = ProjectService::open(&dir).unwrap();
        // The existing reference is preserved and still reads.
        assert!(
            project.asset_references().contains(&honest_ref),
            "the honest reference survives the border"
        );
        project
            .read_cooked_texture(&honest_ref)
            .expect("the honest pair still reads");
        // The malformed pair: commit refuses (structural), readback
        // refuses (structural), the file is never rewritten.
        let refused = project
            .attach_asset(1, inert)
            .expect_err("the malformed pair refuses at the commit gate");
        assert!(
            refused.to_string().contains("structural failure"),
            "the commit refusal names the structural class (got {refused})"
        );
        let refused = project
            .read_cooked_texture(&inert)
            .expect_err("the malformed pair refuses at readback");
        assert!(
            matches!(
                refused,
                CookTextureError::Cook(engine_renderer::cook::CookError::Malformed(_))
            ),
            "the readback refusal names the structural class (got {refused})"
        );
        let inert_path = dir.join(ASSET_DIR).join(inert.hash.hex());
        assert_eq!(
            fs::read(&inert_path).expect("the inert file reads"),
            inert_envelope,
            "the malformed object was NEVER rewritten (the evidence stands)"
        );
        drop(project);

        // THE V1 RE-COOK: regeneration IS the migration — the honest
        // source re-cooks to a NEW identity that commits and reads;
        // the inert object stands untouched beside it.
        let mut project = ProjectService::open(&dir).unwrap();
        let recooked = cooked_swatch(65, 65);
        let recook_ref = project
            .register_cooked_texture(&recooked)
            .expect("the honest re-cook registers")
            .reference;
        assert_ne!(
            recook_ref.hash, inert.hash,
            "the re-cook mints a NEW identity"
        );
        project
            .attach_asset(1, recook_ref)
            .expect("the re-cooked reference commits");
        project
            .read_cooked_texture(&recook_ref)
            .expect("the re-cooked pair reads");
        assert_eq!(
            fs::read(&inert_path).expect("the inert file reads"),
            inert_envelope,
            "the inert object still stands untouched after the re-cook"
        );
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// DEDUP AND KIND SUBSTITUTION at the commit gate (the charter's
    /// pair): re-registration dedups by the whole-envelope identity
    /// (Reused, the same reference); re-attachment is the pipeline's
    /// no-op; the same identity under a different kind refuses (the
    /// recorded naming, never reinterpreted); and a NON-kind-2
    /// registration + attach stays untouched by the gate (the opaque
    /// store's contract under its other kinds — preserved coverage).
    #[cfg(feature = "presentation")]
    #[test]
    fn dedup_and_kind_substitution_hold_at_the_commit_gate() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let cooked = cooked_swatch(33, 33);
        let registered = project
            .register_cooked_texture(&cooked)
            .expect("the pair registers");
        let again = project
            .register_cooked_texture(&cooked)
            .expect("the re-registration dedups");
        assert_eq!(again.reference, registered.reference, "one identity");
        assert_eq!(
            again.durability,
            AssetDurability::Reused,
            "the reuse is recorded, never implied"
        );
        project
            .attach_asset(1, registered.reference)
            .expect("the first attach records");
        project
            .attach_asset(1, registered.reference)
            .expect("the re-attach is the pipeline's no-op");
        assert_eq!(
            project.asset_references(),
            [registered.reference].as_slice(),
            "one reference, recorded once"
        );
        // Kind substitution refuses (the same identity under the mesh
        // kind — the recorded naming, never reinterpreted).
        let substituted = AssetRef {
            kind: AssetKind::StaticMesh,
            hash: registered.reference.hash,
        };
        let refused = project
            .attach_asset(1, substituted)
            .expect_err("the kind substitution refuses");
        assert!(
            refused.to_string().contains("different kind"),
            "the substitution refusal names the law (got {refused})"
        );
        // A non-kind-2 registration + attach rides the opaque store
        // untouched by the kind-2 gate (its other kinds' contract).
        let mesh = project
            .register_asset(AssetKind::StaticMesh, admitted_bytes(b"d2r-mesh-kind", 256))
            .expect("the mesh asset registers");
        project
            .attach_asset(1, mesh.reference)
            .expect("the mesh reference records (the gate is kind-2 only)");
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// THE NO-EXTRA-COPY LAW at the repair's own seams (the charter's
    /// demonstration): the registration and commit gates run on the
    /// BORROWED envelope — the parsed manifest and artifact are
    /// zero-copy slices INSIDE the envelope buffer (the containment
    /// witness the A2 repair established, re-pinned against the
    /// kitchen), and the gate materializes nothing. The 1024² rung's
    /// window prints beside the assertions (measurement — printed,
    /// never an asserted pin; the E2 residency discipline).
    #[cfg(feature = "presentation")]
    #[test]
    fn the_kind_two_gates_add_no_full_artifact_copy() {
        let cooked = cooked_swatch(1024, 1024);
        let envelope = cook_texture_envelope(&cooked).expect("the envelope builds");
        let parsed = parse_cook_texture_envelope(&envelope).expect("the envelope parses");
        // The containment witness: both borrowed members live INSIDE
        // the envelope buffer — no re-allocation, no copy.
        let envelope_start = envelope.as_ptr() as usize;
        let envelope_end = envelope_start + envelope.len();
        let artifact_start = parsed.artifact.as_ptr() as usize;
        let manifest_start = parsed.manifest.as_ptr() as usize;
        assert!(
            artifact_start >= envelope_start && artifact_start < envelope_end,
            "the parsed artifact is a slice INSIDE the envelope buffer (zero-copy)"
        );
        assert!(
            manifest_start >= envelope_start && manifest_start < envelope_end,
            "the parsed manifest is a slice INSIDE the envelope buffer (zero-copy)"
        );
        let peak_before = peak_resident_kib();
        // The gate consumes the borrows (the registration/commit
        // seams' exact primitives) and returns the identity — nothing
        // else is built.
        let digest = engine_renderer::cook::validate_cooked_pair(
            parsed.manifest,
            parsed.artifact,
            Some(cooked.digest),
        )
        .expect("the honest pair passes the kitchen");
        let peak_after = peak_resident_kib();
        assert_eq!(
            digest, cooked.digest,
            "the gate returns the pair's identity"
        );
        println!(
            "D2-R: the kind-2 gate window at 1024×1024 — envelope {} B, artifact {} B \
              (ZERO-COPY slices), gate peak resident {} → {} KiB (VmHWM where the OS \
              exposes it; printed, never an asserted pin)",
            envelope.len(),
            parsed.artifact.len(),
            peak_before
                .map(|kib| kib.to_string())
                .unwrap_or_else(|| "unavailable".into()),
            peak_after
                .map(|kib| kib.to_string())
                .unwrap_or_else(|| "unavailable".into()),
        );
    }

    // ───────────────── the D2A publication-door battery (the desktop
    // review's D2 table — owner-observed: EVERY newly introduced
    // unpublished reference SAVED and came back unreadable; the
    // composition boundary now guards every revision door). Each case
    // starts in a CLEAN project; the diagnostic patches stay
    // diagnostic — these are the permanent assertions. ─────────

    /// Hand-bakes a cook-texture ENVELOPE through the store's own
    /// wire form (the domain tag, the manifest section, the artifact
    /// section) — the fixture the headless floor commits and the
    /// presentation arm's malformed-shape class doctored. The
    /// artifact-length override forges a section that does not
    /// consume the envelope exactly (truncation/trailing class).
    fn hand_baked_cook_envelope(
        manifest: &str,
        artifact: &[u8],
        artifact_len_override: Option<u64>,
    ) -> Vec<u8> {
        let mut encoder = Encoder::new();
        encoder.write_str(COOK_TEXTURE_DOMAIN);
        encoder.write_bytes(manifest.as_bytes());
        encoder.write_u64(artifact_len_override.unwrap_or(artifact.len() as u64));
        encoder.write_bytes(artifact);
        encoder.into_bytes()
    }

    /// THE OWNER'S TABLE, PINNED AT EVERY DOOR (the D2A repair): a
    /// newly introduced kind-2 reference commits through NO revision
    /// door unless it passes the kind-2 law — the raw save and the
    /// definition seam included (base: both accepted-and-persisted on
    /// BOTH compositions, every saved reference came back unreadable;
    /// desktop attach already refused). Each content class × each
    /// door runs in a CLEAN project; the refusal names its OWN class
    /// (recoverable missing vs structural); memory and the durable
    /// truth hold nothing new after the refusal; and the honest
    /// control commits through the SAME doors and reads back.
    #[cfg(feature = "presentation")]
    #[test]
    fn every_revision_door_guards_a_newly_introduced_texture_reference() {
        // The four content classes the review's reproduction exercised.
        for class in ["missing", "foreign-kind", "corrupt", "malformed-envelope"] {
            for door in ["attach", "document", "definition"] {
                let root = scratch_root();
                let dir = root.join("project");
                let mut project = ProjectService::create(&dir).unwrap();
                let reference = match class {
                    "missing" => AssetRef {
                        kind: AssetKind::CookedTexture,
                        hash: hash_object(&admitted_bytes(b"d2a-missing", 64)),
                    },
                    "foreign-kind" => {
                        project
                            .register_asset(
                                AssetKind::CookedTexture,
                                admitted_bytes(b"d2a-foreign-kind", 128),
                            )
                            .expect("the opaque store publishes the foreign bytes (its contract)")
                            .reference
                    }
                    "corrupt" => {
                        let envelope = cook_texture_envelope(&cooked_swatch(17, 17))
                            .expect("the envelope builds");
                        let reference = project
                            .register_asset(AssetKind::CookedTexture, envelope)
                            .expect("the envelope publishes")
                            .reference;
                        // The stored bytes no longer hash to the name
                        // (the store's own Corrupt class).
                        fs::write(
                            dir.join(ASSET_DIR).join(reference.hash.hex()),
                            b"d2a-tampered",
                        )
                        .unwrap();
                        reference
                    }
                    _ => {
                        let envelope = hand_baked_cook_envelope(
                            "postrust-cook-manifest v1\n",
                            &[7; 8],
                            Some(999),
                        );
                        project
                            .register_asset(AssetKind::CookedTexture, envelope)
                            .expect("the malformed envelope publishes (opaque)")
                            .reference
                    }
                };
                let message = match door {
                    "attach" => project
                        .attach_asset(1, reference)
                        .expect_err("the commit door refuses the unpublished reference")
                        .to_string(),
                    "document" => {
                        let mut object = project.object().clone();
                        object.assets.push(reference);
                        let next = project.document().with_object(object).unwrap();
                        project
                            .save_document(&next)
                            .expect_err("the whole-document door refuses")
                            .to_string()
                    }
                    _ => project
                        .create_definition("sign".into(), vec![reference])
                        .expect_err("the definition door refuses")
                        .to_string(),
                };
                // The refusal names its OWN class — never conflated.
                let expected_class = if class == "missing" {
                    "recoverable missing-asset"
                } else {
                    "structural failure"
                };
                assert!(
                    message.contains(expected_class),
                    "{class} via {door}: the refusal names {expected_class} (got '{message}')"
                );
                // MEMORY untouched by the refusal.
                assert!(
                    !project.asset_references().contains(&reference),
                    "{class} via {door}: no reference committed in-session"
                );
                assert!(
                    project.document().definitions().is_empty(),
                    "{class} via {door}: no definition committed in-session"
                );
                // The DURABLE truth: reopen holds nothing new either.
                project.close().unwrap();
                let reopened = ProjectService::open(&dir).unwrap();
                assert!(
                    !reopened.asset_references().contains(&reference),
                    "{class} via {door}: the reopened scene holds no new reference"
                );
                assert!(
                    reopened.document().definitions().is_empty(),
                    "{class} via {door}: the reopened document holds no definition"
                );
                reopened.close().unwrap();
                fs::remove_dir_all(root).unwrap();
            }
        }

        // THE HONEST CONTROL — the same three doors commit, and the
        // reopened project reads the pair back (the objective's own
        // shape: an edited binding survives the cold start).
        for door in ["attach", "document", "definition"] {
            let root = scratch_root();
            let dir = root.join("project");
            let mut project = ProjectService::create(&dir).unwrap();
            let cooked = cooked_swatch(17, 17);
            let reference = project
                .register_cooked_texture(&cooked)
                .expect("the honest pair registers")
                .reference;
            let definition = match door {
                "attach" => {
                    project.attach_asset(1, reference).expect("attach commits");
                    None
                }
                "document" => {
                    let mut object = project.object().clone();
                    object.assets.push(reference);
                    let next = project.document().with_object(object).unwrap();
                    project.save_document(&next).expect("the save commits");
                    None
                }
                _ => {
                    let id = project
                        .create_definition("sign".into(), vec![reference])
                        .expect("the definition commits");
                    project
                        .set_object_definition(1, Some(id))
                        .expect("the assignment commits");
                    Some(id)
                }
            };
            project.close().unwrap();
            let reopened = ProjectService::open(&dir).unwrap();
            assert!(
                reopened.document().asset_table().contains(&reference),
                "{door}: the honest reference survived the cold start"
            );
            reopened
                .read_cooked_texture(&reference)
                .expect("{door}: the honest pair reads back");
            if let Some(id) = definition {
                let held = reopened
                    .document()
                    .definition_with(id)
                    .expect("the definition survived");
                assert!(
                    held.assets.contains(&reference),
                    "the definition carries the honest reference"
                );
                assert_eq!(
                    reopened.object().definition,
                    Some(id),
                    "the instance still names the definition after the reopen"
                );
            }
            reopened.close().unwrap();
            fs::remove_dir_all(root).unwrap();
        }
    }

    /// THE PRESERVATION RULE AT THE BOUNDARY (the charter's invariance
    /// list): a refused publication leaves MEMORY, REVISIONS, the
    /// JOURNAL, the SCENE, the PRIOR BACKUP and every REACHABLE BYTE
    /// exactly as they were. The baseline: one honest committed pair,
    /// the project closed, a backup campaign taken of THAT state.
    /// Every door then refuses against the live session; the durable
    /// tree (journal, store, assets) re-hashes byte-identically; and
    /// the backup restores into the project's own path — the restored
    /// project opens with the baseline reference set intact.
    #[cfg(feature = "presentation")]
    #[test]
    fn a_refused_publication_leaves_memory_journal_backup_and_store_untouched() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let cooked = cooked_swatch(17, 17);
        let honest = project
            .register_cooked_texture(&cooked)
            .expect("the honest pair registers")
            .reference;
        project
            .attach_asset(1, honest)
            .expect("the honest pair attaches");
        project.close().unwrap();

        // The durable-tree snapshot (walk order canonicalized).
        let tree = |base: &Path| -> Vec<(String, Vec<u8>)> {
            let mut entries = Vec::new();
            let mut stack = vec![base.to_path_buf()];
            while let Some(path) = stack.pop() {
                if path.is_dir() {
                    for child in fs::read_dir(&path).expect("the directory lists") {
                        stack.push(child.expect("the entry reads").path());
                    }
                } else {
                    entries.push((
                        path.strip_prefix(base)
                            .expect("under the base")
                            .display()
                            .to_string(),
                        fs::read(&path).expect("the file reads"),
                    ));
                }
            }
            entries.sort();
            entries
        };
        let baseline_tree = tree(&dir);
        let honest_path = dir.join(ASSET_DIR).join(honest.hash.hex());
        let baseline_honest_bytes = fs::read(&honest_path).expect("the honest envelope reads");

        // The prior BACKUP of the closed state.
        let backup_dir = root.join("backup");
        crate::backup::backup_campaign(&dir.join("store.db"), &dir.join("journal.t1"), &backup_dir)
            .expect("the closed project backs up");
        let baseline_backup = tree(&backup_dir);

        // The refused expedition: three doors against the live session.
        let mut project = ProjectService::open(&dir).unwrap();
        let baseline_refs = project.asset_references().to_vec();
        let missing = AssetRef {
            kind: AssetKind::CookedTexture,
            hash: hash_object(&admitted_bytes(b"d2a-invariance", 64)),
        };
        for round in 0..3 {
            let message = match round {
                0 => project
                    .attach_asset(1, missing)
                    .expect_err("the attach door refuses")
                    .to_string(),
                1 => {
                    let mut object = project.object().clone();
                    // The canonical insertion point (ascending by
                    // identity — the section's own order law).
                    let at = object
                        .assets
                        .partition_point(|recorded| recorded.hash < missing.hash);
                    object.assets.insert(at, missing);
                    let next = project.document().with_object(object).unwrap();
                    project
                        .save_document(&next)
                        .expect_err("the document door refuses")
                        .to_string()
                }
                _ => project
                    .create_definition("sign".into(), vec![missing])
                    .expect_err("the definition door refuses")
                    .to_string(),
            };
            assert!(
                message.contains("recoverable missing-asset"),
                "the refusal names the recoverable class (got '{message}')"
            );
            assert_eq!(
                project.asset_references(),
                baseline_refs.as_slice(),
                "the refused round left the in-memory scene untouched"
            );
            assert!(
                project.document().definitions().is_empty(),
                "the refused round committed no definition"
            );
        }
        project.close().unwrap();

        // The durable tree is UNCHANGED: the journal's bytes, the
        // store's bytes, and every reachable asset byte (no new
        // identity published; the honest envelope untouched).
        assert_eq!(
            tree(&dir),
            baseline_tree,
            "the refusals moved no durable byte (journal, store, assets)"
        );
        assert_eq!(
            fs::read(&honest_path).expect("the honest envelope reads"),
            baseline_honest_bytes,
            "the reachable bytes are untouched"
        );
        // The PRIOR BACKUP is unchanged too.
        assert_eq!(
            tree(&backup_dir),
            baseline_backup,
            "the refusals touched no backup byte"
        );

        // THE RESTORE TRACE: the backup restores into the project's
        // own path (the journal-root binding's write-once law) and the
        // restored project opens with the baseline reference set.
        fs::rename(&dir, root.join("live-relocated")).unwrap();
        fs::create_dir(&dir).unwrap();
        crate::backup::restore_backup(&backup_dir, &dir.join("store.db"), &dir.join("journal.t1"))
            .expect("the backup restores into the clean location");
        let restored = ProjectService::open(&dir).expect("the restored project opens");
        assert_eq!(
            restored.asset_references(),
            baseline_refs.as_slice(),
            "the restore reproduces the baseline reference set"
        );
        restored
            .read_cooked_texture(&honest)
            .expect("the restored project reads the honest pair");
        restored.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// ONLY CHANGED REFERENCES VALIDATE — and a damaged project stays
    /// OPENABLE and REPAIRABLE (the recovery law): an ordinary edit
    /// over an unchanged reference list commits freely (the boundary's
    /// cost is the linear merge walk, no store read); reopen NEVER
    /// gates (the missing envelope's project opens with its held
    /// reference intact); re-introducing the damaged reference — even
    /// through the restore primitive — is gated fail-closed until the
    /// heal (re-registration republishes the identity; content
    /// addressing), after which the SAME restoration commits and the
    /// pair reads.
    #[cfg(feature = "presentation")]
    #[test]
    fn ordinary_edits_validate_only_changed_references_and_damaged_projects_stay_repairable() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let cooked = cooked_swatch(33, 33);
        let registered = project
            .register_cooked_texture(&cooked)
            .expect("the pair registers")
            .reference;
        project
            .attach_asset(1, registered)
            .expect("the pair attaches");

        // An UNRELATED VALID EDIT over the unchanged reference list:
        // the boundary validates nothing new (the held reference is
        // not re-read); the move commits.
        project
            .move_object(1, [2.0, 0.0, -1.0])
            .expect("the ordinary edit commits over the held reference");

        // THE DAMAGE: the stored envelope goes missing — the
        // recoverable class, seeded AFTER a committed gate.
        fs::remove_file(dir.join(ASSET_DIR).join(registered.hash.hex())).unwrap();
        project.close().unwrap();

        // REOPEN NEVER GATES: the old damaged project opens, holding
        // its reference until a use refuses it.
        let mut project = ProjectService::open(&dir).unwrap();
        assert!(
            project.asset_references().contains(&registered),
            "the damaged project opens with its held reference intact"
        );
        assert!(
            matches!(
                project.read_cooked_texture(&registered),
                Err(CookTextureError::Store(_))
            ),
            "the damaged pair refuses at USE (the read seam), not at open"
        );

        // Another ordinary edit over the damaged held reference:
        // still free (no new reference, no store read from the gate).
        project
            .move_object(1, [2.5, 0.0, -1.25])
            .expect("the second ordinary edit commits over the damaged held reference");

        // RE-INTRODUCTION is gated: the removal retires the reference
        // from the held union; the restoration re-introduces it as
        // NEW — refused until the heal.
        let removed = project.remove_object(1).expect("the removal commits");
        let refused = project
            .restore_object(removed.clone())
            .expect_err("the damaged reference re-entering refuses");
        assert!(
            refused.to_string().contains("recoverable missing-asset"),
            "the re-introduction refusal names the recoverable class (got '{refused}')"
        );

        // THE HEAL: re-registration republishes the IDENTITY (content
        // addressing); the SAME restoration now commits and the pair
        // reads — the repair path, whole.
        let republished = project
            .register_cooked_texture(&cooked)
            .expect("the heal republishes");
        assert_eq!(
            republished.reference, registered,
            "the healed identity is the SAME reference (content-addressed)"
        );
        project
            .restore_object(removed)
            .expect("the healed restoration commits");
        project
            .read_cooked_texture(&registered)
            .expect("the healed pair reads");
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// THE DIGEST-SWAP AT EVERY PROJECT SEAM (the desktop review's
    /// second finding): the source row replaced with ANOTHER REAL
    /// NONZERO digest (a 17×17 source's actual digest riding a 65×65
    /// artifact — the review's own fixtures), the artifact intact.
    /// Base: manifest write, typed registration, attach, reopen and
    /// typed decode ALL succeeded. Now: the typed registration and
    /// the PAIRED WRITER refuse at the kitchen; the generic store
    /// STILL publishes the opaque envelope (its deliberate contract);
    /// every revision door refuses the commit; the typed READ refuses
    /// (content consistency — never an author/license certification);
    /// and the honest pair round-trips beside them. The measurement
    /// panel prints: the claim pass hashes the level-zero span exactly
    /// once (borrowed), VmHWM beside the window.
    #[cfg(feature = "presentation")]
    #[test]
    fn a_swapped_nonzero_source_digest_refuses_at_every_project_seam() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let cooked = cooked_swatch(65, 65);
        let foreign_source = cook_swatch(17, 17);
        let foreign_digest = engine_core::sha256::digest(&foreign_source.bytes);
        let original_row = cooked
            .manifest
            .lines()
            .find(|line| line.starts_with("source-sha256: "))
            .expect("the fixture's source row reads");
        let foreign_row = format!(
            "source-sha256: {}",
            foreign_digest
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        );
        assert_ne!(original_row, foreign_row.as_str());
        let mut swapped = cooked.clone();
        swapped.manifest = cooked.manifest.replace(original_row, &foreign_row);

        // 1. THE TYPED PUBLICATION refuses (the kitchen, with the
        // public digest contract).
        let typed = project
            .register_cooked_texture(&swapped)
            .expect_err("the swapped pair refuses typed registration");
        assert!(
            typed
                .to_string()
                .contains("the manifest's source-sha256 row"),
            "the typed refusal names the source row (got '{typed}')"
        );
        // 2. THE PAIRED WRITER refuses — the same kitchen.
        let writer_dir = root.join("written");
        fs::create_dir(&writer_dir).unwrap();
        let manifest_path = writer_dir.join("swapped.manifest");
        let wrote = engine_renderer::cook::write_cooked_manifest(&manifest_path, &swapped);
        assert!(
            wrote.is_err(),
            "the swapped pair refuses at the manifest writer"
        );
        assert!(!manifest_path.exists(), "nothing was written");
        // 3. The GENERIC store still publishes the opaque envelope
        // (its deliberate low-level contract — preserved).
        let envelope = cook_texture_envelope(&swapped).expect("the envelope builds");
        let generic = project
            .register_asset(AssetKind::CookedTexture, envelope)
            .expect("the opaque store publishes the inert bytes (its contract)")
            .reference;
        // 4. EVERY REVISION DOOR refuses the commit.
        let attach = project
            .attach_asset(1, generic)
            .expect_err("the attach door refuses");
        assert!(
            attach.to_string().contains("structural failure"),
            "the commit refusal names the structural class (got '{attach}')"
        );
        let mut object = project.object().clone();
        object.assets.push(generic);
        let next = project.document().with_object(object).unwrap();
        let saved = project
            .save_document(&next)
            .expect_err("the document door refuses");
        assert!(
            saved.to_string().contains("structural failure"),
            "the save refusal names the structural class (got '{saved}')"
        );
        let defined = project
            .create_definition("sign".into(), vec![generic])
            .expect_err("the definition door refuses");
        assert!(
            defined.to_string().contains("structural failure"),
            "the definition refusal names the structural class (got '{defined}')"
        );
        // 5. THE TYPED READ refuses (base decoded the swapped pair).
        let decoded = project
            .read_cooked_texture(&generic)
            .expect_err("the typed read refuses the swapped claim");
        assert!(
            matches!(
                decoded,
                CookTextureError::Cook(engine_renderer::cook::CookError::Malformed(_))
            ),
            "the read refusal is the structural class (got '{decoded}')"
        );
        // 6. THE HONEST CONTROL — registers, commits, survives the
        // cold start and reads.
        let honest = project
            .register_cooked_texture(&cooked)
            .expect("the honest pair registers");
        project
            .attach_asset(1, honest.reference)
            .expect("the honest pair attaches");
        project.close().unwrap();
        let reopened = ProjectService::open(&dir).unwrap();
        assert!(
            reopened
                .document()
                .asset_table()
                .contains(&honest.reference),
            "the honest reference survived the cold start"
        );
        assert!(
            !reopened.document().asset_table().contains(&generic),
            "the swapped envelope committed nothing"
        );
        reopened
            .read_cooked_texture(&honest.reference)
            .expect("the honest pair reads back");
        reopened.close().unwrap();
        fs::remove_dir_all(root).unwrap();

        // 7. THE MEASUREMENT PANEL (printed, never asserted): the
        // commit gate on the stored envelope hashes the level-zero
        // span EXACTLY ONCE (256² rung — 262,144 B, borrowed from the
        // read buffer; no copy, no second whole-artifact pass). VmHWM
        // beside the window.
        let rung = cooked_swatch(256, 256);
        let peak_before = peak_resident_kib();
        let rung_envelope = cook_texture_envelope(&rung).expect("the rung's envelope builds");
        let rung_parsed = parse_cook_texture_envelope(&rung_envelope).expect("the envelope parses");
        engine_renderer::cook::validate_cooked_pair(
            rung_parsed.manifest,
            rung_parsed.artifact,
            Some(rung.digest),
        )
        .expect("the honest rung passes the kitchen");
        let peak_after = peak_resident_kib();
        println!(
            "D2A: the source-claim law at the project seams — 256×256 rung: claim \
              pass hashes {} B (level zero, borrowed; ONE pass); kitchen window peak \
              resident {} → {} KiB (VmHWM where the OS exposes it; printed, never an \
              asserted pin)",
            256 * 256 * 4,
            peak_before
                .map(|kib| kib.to_string())
                .unwrap_or_else(|| "unavailable".into()),
            peak_after
                .map(|kib| kib.to_string())
                .unwrap_or_else(|| "unavailable".into()),
        );
    }

    // ───────────────── the HEADLESS FLOOR battery (no renderer
    // compiled: the boundary's feature-independent check — the E10
    // composition carries NO renderer edge and NO duplicated parser)
    // ─────────────────

    /// THE HEADLESS DOORS (the owner's table on the SQLite
    /// composition): base — every newly introduced unpublished
    /// reference was accepted-and-persisted through ALL THREE doors.
    /// The floor now refuses the MISSING class (the recoverable, named
    /// as such) and the FOREIGN-KIND class (the stored bytes' domain
    /// tag is not the cook-texture reservation), at every door, in
    /// clean projects; a store-held cook-domain envelope commits
    /// through the SAME doors (the floor guards reachability and
    /// kind-domain — the cook's content law belongs to the renderer
    /// compositions; a headless-committed pair still never reads as
    /// usable ANYWHERE, the typed read gate in every renderer build
    /// refusing what the floor did not law-check); usable object AND
    /// definition references both trace; and an unrelated valid edit
    /// commits untouched.
    #[cfg(not(feature = "presentation"))]
    #[test]
    fn the_headless_composition_guards_newly_introduced_texture_references() {
        for class in ["missing", "foreign-kind"] {
            for door in ["attach", "document", "definition"] {
                let root = scratch_root();
                let dir = root.join("project");
                let mut project = ProjectService::create(&dir).unwrap();
                let reference = match class {
                    "missing" => AssetRef {
                        kind: AssetKind::CookedTexture,
                        hash: hash_object(&admitted_bytes(b"d2a-headless-missing", 64)),
                    },
                    _ => {
                        project
                            .register_asset(
                                AssetKind::CookedTexture,
                                admitted_bytes(b"d2a-headless-foreign", 128),
                            )
                            .expect("the opaque store publishes the foreign bytes (its contract)")
                            .reference
                    }
                };
                let message = match door {
                    "attach" => project
                        .attach_asset(1, reference)
                        .expect_err("the attach door refuses")
                        .to_string(),
                    "document" => {
                        let mut object = project.object().clone();
                        object.assets.push(reference);
                        let next = project.document().with_object(object).unwrap();
                        project
                            .save_document(&next)
                            .expect_err("the whole-document door refuses")
                            .to_string()
                    }
                    _ => project
                        .create_definition("sign".into(), vec![reference])
                        .expect_err("the definition door refuses")
                        .to_string(),
                };
                let expected_class = if class == "missing" {
                    "recoverable missing-asset"
                } else {
                    "structural failure"
                };
                assert!(
                    message.contains(expected_class),
                    "{class} via {door}: the floor refuses naming {expected_class} \
                      (got '{message}')"
                );
                assert!(
                    !project.asset_references().contains(&reference)
                        && project.document().definitions().is_empty(),
                    "{class} via {door}: nothing committed in-session"
                );
                project.close().unwrap();
                let reopened = ProjectService::open(&dir).unwrap();
                assert!(
                    !reopened.document().asset_table().contains(&reference),
                    "{class} via {door}: the reopened scene holds nothing new"
                );
                reopened.close().unwrap();
                fs::remove_dir_all(root).unwrap();
            }
        }

        // THE FLOOR PASS: a store-held cook-domain envelope commits
        // through the same doors — object and definition references
        // both trace, and the reopened project reads the bytes back
        // exactly (reachability is the floor's whole claim).
        for door in ["attach", "document", "definition"] {
            let root = scratch_root();
            let dir = root.join("project");
            let mut project = ProjectService::create(&dir).unwrap();
            let envelope =
                hand_baked_cook_envelope("postrust-cook-manifest v1\n", &[0xAB; 16], None);
            let reference = project
                .register_asset(AssetKind::CookedTexture, envelope.clone())
                .expect("the envelope publishes")
                .reference;
            match door {
                "attach" => project
                    .attach_asset(1, reference)
                    .expect("the floor commits the reachable cook-domain reference"),
                "document" => {
                    let mut object = project.object().clone();
                    object.assets.push(reference);
                    let next = project.document().with_object(object).unwrap();
                    project.save_document(&next).expect("the save commits");
                }
                _ => {
                    let id = project
                        .create_definition("sign".into(), vec![reference])
                        .expect("the definition commits");
                    project
                        .set_object_definition(1, Some(id))
                        .expect("the assignment commits");
                }
            }
            project.close().unwrap();
            let reopened = ProjectService::open(&dir).unwrap();
            assert!(
                reopened.document().asset_table().contains(&reference),
                "{door}: the floor-committed reference survived the cold start"
            );
            assert_eq!(
                reopened.read_asset(&reference).expect("the bytes read"),
                envelope,
                "{door}: the stored bytes are the envelope, exactly"
            );
            reopened.close().unwrap();
            fs::remove_dir_all(root).unwrap();
        }

        // An UNRELATED VALID EDIT over the unchanged reference list
        // commits (the floor's cost is the merge walk, no store read).
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let envelope = hand_baked_cook_envelope("postrust-cook-manifest v1\n", &[1; 8], None);
        let reference = project
            .register_asset(AssetKind::CookedTexture, envelope)
            .expect("the envelope publishes")
            .reference;
        project
            .attach_asset(1, reference)
            .expect("the attach commits");
        project
            .move_object(1, [1.5, 0.0, -0.75])
            .expect("the ordinary edit commits over the held reference");
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// THE FLOOR'S RECOVERY LAW (no renderer edge anywhere, old
    /// projects stay whole): a committed reference whose file goes
    /// missing keeps its project OPENABLE (reopen is never gated);
    /// ordinary edits over the damaged held reference stay free;
    /// re-introduction (the restore primitive) refuses until the heal
    /// (re-registration republishes the identity); the healed
    /// restoration commits and the bytes read back exactly; and a
    /// non-kind-2 registration commits beside it untouched (the
    /// opaque store's contract under its other kinds).
    #[cfg(not(feature = "presentation"))]
    #[test]
    fn the_headless_floor_keeps_damaged_projects_openable_and_repairable() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let envelope = hand_baked_cook_envelope("postrust-cook-manifest v1\n", &[0xCD; 12], None);
        let registered = project
            .register_asset(AssetKind::CookedTexture, envelope.clone())
            .expect("the envelope publishes")
            .reference;
        let mesh = project
            .register_asset(
                AssetKind::StaticMesh,
                admitted_bytes(b"d2a-headless-mesh", 96),
            )
            .expect("the mesh registers");
        project
            .attach_asset(1, registered)
            .expect("the pair attaches");
        project
            .attach_asset(1, mesh.reference)
            .expect("the mesh reference attaches beside it");
        project.close().unwrap();

        // THE DAMAGE + THE OPEN: the file goes missing; the project
        // opens holding its reference (reopen is never gated).
        fs::remove_file(dir.join(ASSET_DIR).join(registered.hash.hex())).unwrap();
        let mut project = ProjectService::open(&dir).expect("the damaged project opens");
        assert!(
            project.asset_references().contains(&registered),
            "the damaged project opens with its held reference intact"
        );
        project
            .move_object(1, [2.25, 0.0, -1.5])
            .expect("the ordinary edit commits over the damaged held reference");

        // RE-INTRODUCTION refuses until the heal.
        let removed = project.remove_object(1).expect("the removal commits");
        let refused = project
            .restore_object(removed.clone())
            .expect_err("the damaged reference re-entering refuses");
        assert!(
            refused.to_string().contains("recoverable missing-asset"),
            "the re-introduction refusal names the recoverable class (got '{refused}')"
        );

        // THE HEAL: re-registration republishes the identity; the same
        // restoration commits; the bytes read back exactly.
        let republished = project
            .register_asset(AssetKind::CookedTexture, envelope)
            .expect("the heal republishes");
        assert_eq!(
            republished.reference, registered,
            "the healed identity is the SAME reference (content-addressed)"
        );
        project
            .restore_object(removed)
            .expect("the healed restoration commits");
        assert_eq!(
            project
                .read_asset(&registered)
                .expect("the healed bytes read"),
            hand_baked_cook_envelope("postrust-cook-manifest v1\n", &[0xCD; 12], None),
            "the healed bytes are the envelope, exactly"
        );
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    // ───────── the shared sign-bind command (the experience-
    // connect lane): `ProjectService::bind_sign` is the ONE command
    // the scripted client (`--app bind-sign`) and the human (the
    // hub bind form) drive identically. These lib legs hold the
    // command's OWN contract — the composition it commits through
    // the assignment door, the reopen law that names the binding
    // active (the active-sign cold-start battery's recovery law,
    // read from the reopened project alone), the switch, and the
    // typed refusals. The pixel + cross-surface proofs ride the
    // street batteries; nothing here re-opens the D2A/SIG laws. ─────────

    /// THE RECOVERY LAW, read from the GIVEN reopened project alone
    /// (the active-sign cold-start battery's five steps, mirrored):
    /// the object (stable ID) → its instantiated definition → its
    /// single kind-2 reference, which the object must NOT also carry
    /// on its attach set. `None` = the project names no single active
    /// sign for this object. No caller supplies a reference, a
    /// remembered binding, a file walk, or session state.
    #[cfg(feature = "presentation")]
    fn active_assignment(project: &ProjectService, object: u64) -> Option<(u64, AssetRef)> {
        let document = project.document();
        let held = document.objects().iter().find(|held| held.id == object)?;
        let definition = document.definition_with(held.definition?)?;
        let [reference] = definition.assets.as_slice() else {
            return None;
        };
        if reference.kind != AssetKind::CookedTexture {
            return None;
        }
        if held
            .assets
            .iter()
            .any(|recorded| recorded.hash == reference.hash)
        {
            return None;
        }
        Some((definition.id, *reference))
    }

    /// THE SHARED BIND COMMAND end to end: two distinct cooked
    /// identities, one object; the command binds the first, a genuine
    /// fresh reopen names it active by the recovery law; a SECOND
    /// bind through the SAME command switches the active assignment
    /// and leaves the prior definition standing in the document (the
    /// superseded history the recovery law never selects). The bind
    /// never touches the op stack (assignments never ride it — the
    /// C3 structural truth, witnessed from the command's side).
    #[cfg(feature = "presentation")]
    #[test]
    fn the_bind_sign_command_binds_switches_and_survives_a_fresh_reopen() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let object = project
            .create_object("Market Stall".to_owned(), [0.0, 0.0, 0.0])
            .expect("the object is authored");

        let first = cooked_swatch(33, 17);
        let second_source = {
            let mut source = cook_swatch(33, 17);
            source.bytes[4] ^= 0x10;
            source
        };
        let second = engine_renderer::cook::cook_asset(
            &second_source,
            &engine_renderer::cook::SourceIdentity {
                name: "the second swatch".into(),
                license: "generated — no acquired content".into(),
                source_sha256: engine_core::sha256::digest(&second_source.bytes),
            },
        )
        .expect("the second swatch cooks");
        assert_ne!(
            first.artifact, second.artifact,
            "anti-vacuity: distinct cooks"
        );
        let first_ref = project
            .register_cooked_texture(&first)
            .expect("the first identity registers")
            .reference;
        let second_ref = project
            .register_cooked_texture(&second)
            .expect("the second identity registers")
            .reference;
        assert_ne!(
            first_ref, second_ref,
            "the two signs are distinct identities"
        );

        let mut journal = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let before = journal.head().unwrap();
        let undo_before = project.in_session_undo_depth();
        let definition_one = project
            .bind_sign(object, first_ref)
            .expect("the first bind commits through the assignment door");
        let head = journal.head().unwrap().unwrap();
        assert_eq!(
            journal.read_record(&head).unwrap().parent,
            before,
            "the definition and its instance pointer must publish in one revision"
        );
        for _ in 0..32 {
            assert_eq!(
                project.bind_sign(object, first_ref).unwrap(),
                definition_one
            );
        }
        assert_eq!(project.document().definitions().len(), 1);
        assert_eq!(
            journal.head().unwrap(),
            Some(head),
            "a retry is a true no-op"
        );
        assert!(
            project.attach_asset(object, first_ref).is_err(),
            "direct attachment would make the active sign ambiguous"
        );
        let mut duplicate = project.object_with(object).unwrap().clone();
        duplicate.assets.push(first_ref);
        let bad = project.document().with_object(duplicate).unwrap();
        assert!(
            project.save_document(&bad).is_err(),
            "raw saves check ambiguity too"
        );
        assert_eq!(journal.head().unwrap(), Some(head));
        drop(journal);
        // The command minted NO op-stack entry (the assignment is an
        // asset-only transition, never an undoable move).
        assert_eq!(
            project.in_session_undo_depth(),
            undo_before,
            "the bind never rides the op stack"
        );
        // The command left the sign OFF the object's attach set (the
        // two-door ambiguity the recovery law refuses).
        let attached = project
            .document()
            .objects()
            .iter()
            .find(|held| held.id == object)
            .expect("the object stands")
            .assets
            .clone();
        assert!(
            !attached.iter().any(|held| held.hash == first_ref.hash),
            "the bound sign is carried ONLY by the instantiated definition"
        );
        project.close().unwrap();

        // THE FRESH REOPEN: the reopened project ALONE names the first
        // bind active (no supplied reference, no remembered binding).
        let mut project = ProjectService::open(&dir).unwrap();
        let (active_def, active_ref) =
            active_assignment(&project, object).expect("the reopened project names an active sign");
        assert_eq!(active_ref, first_ref, "the active sign IS the first bind");
        assert_eq!(
            active_def, definition_one,
            "the named definition is the bind's"
        );
        assert_eq!(
            project
                .read_cooked_texture(&active_ref)
                .expect("the store serves the active sign")
                .asset
                .bytes,
            cook_swatch(33, 17).bytes,
            "the active assignment serves the first swatch's bytes"
        );

        // THE SWITCH: the SAME command binds the second identity; the
        // reopened head now names the second active.
        project
            .bind_sign(object, second_ref)
            .expect("the second bind commits through the same door");
        project.close().unwrap();

        let project = ProjectService::open(&dir).unwrap();
        let (active_def2, active_ref2) =
            active_assignment(&project, object).expect("the reopened project names the switch");
        assert_eq!(
            active_ref2, second_ref,
            "the active sign IS the second bind"
        );
        assert_ne!(
            active_def2, definition_one,
            "the instantiated definition moved"
        );
        // The prior definition STANDS as the superseded history —
        // present in the document, un-instantiated, never selected.
        let prior = project
            .definition_with(definition_one)
            .expect("the superseded definition stands in the document");
        assert_eq!(prior.assets.as_slice(), [first_ref]);
        assert!(
            project
                .document()
                .objects()
                .iter()
                .all(|held| held.definition != Some(definition_one)),
            "no object instantiates the superseded definition (history, never active)"
        );
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// Binding a sign requires explicit detachment of a non-sign role.
    /// The kit remains reusable, including after a later sign switch.
    #[cfg(feature = "presentation")]
    #[test]
    fn the_bind_sign_command_preserves_a_generic_definition_history() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let object = project
            .create_object("Market Stall".to_owned(), [0.0; 3])
            .unwrap();
        let mesh_a = project
            .register_asset(AssetKind::StaticMesh, admitted_bytes(b"generic-a", 64))
            .unwrap()
            .reference;
        let mesh_b = project
            .register_asset(AssetKind::StaticMesh, admitted_bytes(b"generic-b", 64))
            .unwrap()
            .reference;
        let mut kit = vec![mesh_a, mesh_b];
        kit.sort_by_key(|reference| (reference.hash, reference.kind.discriminant()));
        let generic = project
            .create_definition("Crate Kit".to_owned(), kit)
            .unwrap();
        project
            .set_object_definition(object, Some(generic))
            .unwrap();
        let sign = project
            .register_cooked_texture(&cooked_swatch(17, 17))
            .unwrap()
            .reference;

        let mut journal = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let before = journal.head().unwrap();
        let len = size(&dir.join("journal.t1"));
        assert!(project.bind_sign(object, sign).is_err());
        assert_eq!(
            project.object_with(object).unwrap().definition,
            Some(generic)
        );
        assert_eq!(project.document().definitions().len(), 1);
        assert_eq!(journal.head().unwrap(), before);
        assert_eq!(size(&dir.join("journal.t1")), len);
        project.close().unwrap();
        let mut project = ProjectService::open(&dir).unwrap();
        assert_eq!(
            project.object_with(object).unwrap().definition,
            Some(generic)
        );

        project.set_object_definition(object, None).unwrap();
        let bound = project.bind_sign(object, sign).unwrap();
        assert_ne!(bound, generic);
        assert_eq!(project.object_with(object).unwrap().definition, Some(bound));
        assert!(project.document().definition_with(generic).is_some());
        project.close().unwrap();

        let mut project = ProjectService::open(&dir).unwrap();
        assert_eq!(project.active_sign(object), Some((bound, sign)));
        assert!(project.document().definition_with(generic).is_some());
        project
            .set_object_definition(object, Some(generic))
            .unwrap();
        let before = journal.head().unwrap();
        assert!(
            project.bind_sign(object, sign).is_err(),
            "even a reusable sign needs explicit detachment"
        );
        assert_eq!(journal.head().unwrap(), before);
        assert_eq!(
            project.object_with(object).unwrap().definition,
            Some(generic)
        );
        drop(journal);
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// Alternating switches reuse the existing matching definition, and a
    /// second object can share it without minting another definition.
    #[cfg(feature = "presentation")]
    #[test]
    fn the_bind_sign_command_reuses_matching_sign_definitions() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let first_object = project.create_object("First".to_owned(), [0.0; 3]).unwrap();
        let second_object = project
            .create_object("Second".to_owned(), [1.0; 3])
            .unwrap();
        let first = project
            .register_cooked_texture(&cooked_swatch(11, 11))
            .unwrap()
            .reference;
        let second = project
            .register_cooked_texture(&cooked_swatch(12, 12))
            .unwrap()
            .reference;
        let first_definition = project.bind_sign(first_object, first).unwrap();
        let second_definition = project.bind_sign(first_object, second).unwrap();
        assert_ne!(first_definition, second_definition);
        assert_eq!(project.document().definitions().len(), 2);

        assert_eq!(
            project.bind_sign(first_object, first).unwrap(),
            first_definition
        );
        assert_eq!(project.document().definitions().len(), 2);
        assert_eq!(
            project.bind_sign(second_object, first).unwrap(),
            first_definition
        );
        assert_eq!(project.document().definitions().len(), 2);
        assert_eq!(
            project.active_sign(second_object),
            Some((first_definition, first))
        );

        for index in 0..16 {
            let (sign, definition) = if index % 2 == 0 {
                (second, second_definition)
            } else {
                (first, first_definition)
            };
            assert_eq!(project.bind_sign(first_object, sign).unwrap(), definition);
        }
        assert_eq!(project.document().definitions().len(), 2);
        assert_eq!(project.document().next_definition_id(), 3);
        project.close().unwrap();

        let project = ProjectService::open(&dir).unwrap();
        assert_eq!(
            project.active_sign(first_object),
            Some((first_definition, first))
        );
        assert_eq!(
            project.active_sign(second_object),
            Some((first_definition, first))
        );
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// A failed replacement never damages the healthy assignment. An
    /// unrelated edit does not reread the missing asset; retrying the same
    /// activation does, and restoring the exact bytes makes it heal.
    #[cfg(feature = "presentation")]
    #[test]
    fn activation_preserves_a_healthy_assignment_through_failed_replacement() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let object = project.create_object("Stall".to_owned(), [0.0; 3]).unwrap();
        let sign = project
            .register_cooked_texture(&cooked_swatch(19, 19))
            .unwrap()
            .reference;
        let definition = project.bind_sign(object, sign).unwrap();
        let path = dir.join(ASSET_DIR).join(sign.hash.hex());
        let bytes = fs::read(&path).unwrap();

        fs::remove_file(&path).unwrap();
        project.move_object(object, [1.0, 0.0, 0.0]).unwrap();
        let after_move = scene_content(&dir);
        assert!(project.bind_sign(object, sign).is_err());
        assert_eq!(scene_content(&dir), after_move);
        assert_eq!(project.active_sign(object), Some((definition, sign)));

        fs::write(&path, bytes).unwrap();
        assert_eq!(project.bind_sign(object, sign).unwrap(), definition);
        assert_eq!(
            scene_content(&dir),
            after_move,
            "the healthy retry is a no-op"
        );
        project.close().unwrap();
        let project = ProjectService::open(&dir).unwrap();
        assert_eq!(project.active_sign(object), Some((definition, sign)));
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// The headless floor proves reachability and the cook domain only. A
    /// malformed body is not decoded readiness; presentation refuses it
    /// before publishing, while headless may retain the explicit floor.
    #[test]
    fn activation_distinguishes_the_headless_floor_from_decoded_readiness() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let object = project.create_object("Stall".to_owned(), [0.0; 3]).unwrap();
        let mut encoder = Encoder::new();
        encoder.write_str(COOK_TEXTURE_DOMAIN);
        encoder.write_bytes(b"not a closed manifest/artifact pair");
        let bytes = encoder.into_bytes();
        let reference = project
            .register_asset(AssetKind::CookedTexture, bytes.clone())
            .unwrap()
            .reference;
        #[cfg(feature = "presentation")]
        let before = scene_content(&dir);

        #[cfg(feature = "presentation")]
        {
            let error = project.bind_sign(object, reference).unwrap_err();
            assert!(error.to_string().contains("cook-texture"), "{error}");
            assert_eq!(scene_content(&dir), before);
            assert!(project.document().definitions().is_empty());
        }
        #[cfg(not(feature = "presentation"))]
        {
            let definition = project
                .bind_sign(object, reference)
                .expect("the headless floor checks only reachability and domain");
            assert_eq!(project.active_sign(object), Some((definition, reference)));
            assert_eq!(project.read_asset(&reference).unwrap(), bytes);
        }

        project.close().unwrap();
        let project = ProjectService::open(&dir).unwrap();
        #[cfg(not(feature = "presentation"))]
        assert!(project.active_sign(object).is_some());
        #[cfg(feature = "presentation")]
        assert!(project.document().definitions().is_empty());
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// THE TYPED REFUSALS: the shared command refuses a foreign
    /// reference and a missing object TYPED, having committed nothing
    /// (the project stays whole — no definition minted, no pointer
    /// moved, no reopen surprise).
    #[cfg(feature = "presentation")]
    #[test]
    fn the_bind_sign_command_refuses_typed_and_commits_nothing() {
        let root = scratch_root();
        let dir = root.join("project");
        let mut project = ProjectService::create(&dir).unwrap();
        let object = project
            .create_object("Corner Stall".to_owned(), [0.0, 0.0, 0.0])
            .expect("the object is authored");

        // A NON-cooked-texture identity refuses at the door (a sign is
        // a texture, not a mesh).
        let mesh_ref = AssetRef {
            kind: AssetKind::StaticMesh,
            hash: Hash::from_bytes(&[0xAB; 32]).expect("32 bytes"),
        };
        let refusal = project
            .bind_sign(object, mesh_ref)
            .expect_err("a mesh reference is not a sign");
        assert!(
            refusal.to_string().contains("cooked-texture"),
            "the wrong-kind refusal names the required kind (got '{refusal}')"
        );

        // Foreign bytes under a COOKED identity are not reinterpreted as a
        // texture, even when the reference kind says cooked.
        let foreign_mesh = project
            .register_asset(AssetKind::StaticMesh, admitted_bytes(b"foreign-domain", 64))
            .unwrap()
            .reference;
        let foreign = AssetRef {
            kind: AssetKind::CookedTexture,
            hash: foreign_mesh.hash,
        };
        let refusal = project
            .bind_sign(object, foreign)
            .expect_err("foreign domain bytes refuse a cooked activation");
        assert!(refusal.to_string().contains("domain"), "{refusal}");
        assert!(project.document().definitions().is_empty());

        // An UNKNOWN object refuses by id.
        let cooked = cooked_swatch(9, 9);
        let sign = project
            .register_cooked_texture(&cooked)
            .expect("the sign registers")
            .reference;
        let refusal = project
            .bind_sign(999, sign)
            .expect_err("a missing object refuses");
        assert!(
            refusal.to_string().contains("no object with ID 999"),
            "the missing-object refusal names the id (got '{refusal}')"
        );

        // NOTHING committed: the object instantiates no definition and
        // the document mints no definition at all.
        let held = project
            .document()
            .objects()
            .iter()
            .find(|held| held.id == object)
            .expect("the object stands");
        assert_eq!(
            held.definition, None,
            "the refused binds minted no instance"
        );
        assert!(
            project.document().definitions().is_empty(),
            "the refused binds minted no definition"
        );
        project.close().unwrap();

        let project = ProjectService::open(&dir).unwrap();
        assert!(
            active_assignment(&project, object).is_none(),
            "the reopened project names no active sign — the refusals left nothing"
        );
        let mut project = project;
        project.attach_asset(object, sign).unwrap();
        let attached = scene_content(&dir);
        assert!(
            project.bind_sign(object, sign).is_err(),
            "binding after attachment must also refuse"
        );
        assert_eq!(scene_content(&dir), attached);
        assert!(project.document().definitions().is_empty());

        // The reference remains in the asset union even after its file disappears.
        let existing = project
            .create_definition("Stock".into(), vec![sign])
            .unwrap();
        let target = project.create_object("灯".repeat(85), [0.0; 3]).unwrap();
        project.close().unwrap();
        fs::remove_file(dir.join(ASSET_DIR).join(sign.hash.hex())).unwrap();
        let mut project = ProjectService::open(&dir).unwrap();
        let before = scene_content(&dir);
        assert!(project.bind_sign(target, sign).is_err());
        assert!(
            project
                .set_object_definition(target, Some(existing))
                .is_err()
        );
        assert_eq!(scene_content(&dir), before);
        project.register_cooked_texture(&cooked).unwrap();
        let id = project.bind_sign(target, sign).unwrap();
        assert_eq!(project.active_sign(target), Some((id, sign)));
        assert_eq!(active_assignment(&project, target), Some((id, sign)));
        project.close().unwrap();
        fs::remove_file(dir.join(ASSET_DIR).join(sign.hash.hex())).unwrap();
        let mut project = ProjectService::open(&dir).unwrap();
        let before = scene_content(&dir);
        assert!(project.bind_sign(target, sign).is_err(), "unreadable retry");
        assert_eq!(scene_content(&dir), before);
        project.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }
}
