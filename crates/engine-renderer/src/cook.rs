//! COOK (the graphics-B first slice, Pod-brief item 4) — the
//! EXPERIMENTAL, in-tree, dependency-free RGBA8 cook + load path.
//!
//! **Status: EXPERIMENTAL PROTOTYPE — NOT A PUBLIC CONTRACT.** The
//! on-disk layout below is a PROPOSAL returned for owner approval
//! (the G01 design's law: any format change returns to the owner
//! BEFORE persistence as project data or a public contract). No
//! cooked artifact is persisted as project data; the batteries write
//! only throwaway files under the test runner's temp dir.
//!
//! # What this module is
//!
//! The G01 cook boundary's first executable slice: the OFFLINE cook
//! is the runtime's OWN pure functions relocated, not a new decoder —
//! [`plan_texture_upload`] and [`generate_mip_chain`] (the same
//! functions the runtime attach calls) run at authoring time against
//! the same source bytes, producing the same bytes the runtime would
//! produce. That equivalence is the design's CENTRAL INVARIANT, and
//! this module's round-trip battery pins it byte-for-byte.
//!
//! # The proposed on-disk layout (RATIFICATION-GATED)
//!
//! One artifact file per texture asset, little-endian, fixed-width,
//! no alignment assumptions (byte-deterministic by construction):
//!
//! ```text
//! offset  size  field
//!      0     8  magic "PRCOOK01" (the trailing 01 = format version)
//!      8     4  version u32 = 1
//!     12     1  role discriminant u8 (TextureRole: 0 WorldMaterial,
//!                                       1 PixelArt, 2 GlyphAtlas,
//!                                       3 ProceduralSceneAlbedo)
//!     13     3  reserved, zero
//!     16     4  width u32 (the BASE extent)
//!     20     4  height u32
//!     24     4  levels u32 (the chain depth; 1 = base only)
//!     28     4  texel_bytes u32 = 4 (RGBA8, stated for validation)
//!     32     8  payload_len u64
//!     40    32  content digest: SHA-256 over the payload bytes
//!     72  24·L level table, one row per level in chain order:
//!                 width u32, height u32, offset u64, length u64
//!  72+24·L   ·   payload: the levels' tightly packed RGBA8 texels,
//!                 level k at offset_k (contiguous, ascending,
//!                 offset_0 = 0; NO trailing bytes after the last)
//! ```
//!
//! The artifact carries NO provenance beyond its content digest —
//! identity, licensing and source hashes live in the AUTHORING
//! manifest only (the charter's law: licensing + hashes stay
//! OUTSIDE runtime data). The manifest is deterministic TEXT
//! (std-only; no format dependency):
//!
//! ```text
//! postrust-cook-manifest v1
//! name: <the asset's authored name>
//! license: <the source's license string>
//! source-sha256: <SHA-256 hex of the SOURCE base bytes>
//! cook-version: 1
//! role: WorldMaterial
//! extent: 65x65
//! levels: 7
//! artifact-bytes: <the artifact file's byte length>
//! artifact-sha256: <the artifact's content digest — the runtime's
//!                   only identity check>
//! ```
//!
//! # The load path's law (fail-closed, bounded, device-free)
//!
//! [`load_cooked_artifact`] reads ONE opened file handle, checks the
//! metadata against a hard ceiling FIRST (the fast typed refusal for
//! an oversized file — the #293 law's shape), then reads at most
//! ceiling+1 bytes (the capped read bounds a file that grows between
//! the metadata check and the read), and validates EVERY structural
//! contract before anything is built: the magic and version; the
//! extent (nonzero, inside the representable domain); the level
//! depth EXACTLY the role's planned depth ([`plan_texture_upload`]'s
//! own table — the planner is the single source); every level's
//! extent under Vulkan's floor rule against the BASE extent; every
//! level's tightly packed length; the offsets (contiguous, ascending,
//! in-bounds — checked arithmetic throughout); the total length
//! EXACT (no trailing bytes); the recomputed SHA-256 over the payload
//! equal to the embedded digest; and, when the caller supplies the
//! manifest's digest, the embedded digest equal to it (the identity
//! check). Every failure is a typed [`CookError`] — never a wrong
//! render, never an unbounded allocation.
//!
//! A SINGLE-LEVEL artifact (pixel art, the glyph atlas, the
//! procedural grandfather) loads to the plain single-level asset
//! shape (`cooked: None`) — the runtime's grandfathered upload path,
//! byte-identical. A CHAIN-BEARING artifact loads to
//! [`TextureAsset::cooked`] — the optional pre-cooked chain the
//! corner attach consumes instead of generating (the G01 ladder's
//! steps 1–2, experimental).
use crate::scene_description::{TextureAsset, TextureExtent};
use crate::textures::{
    MipLevel, TextureRole, TextureUploadPlan, generate_mip_chain, plan_texture_upload,
};
use core::fmt;
use std::io::Read;

/// The artifact file's magic + version (8 bytes; the trailing "01"
/// is the format version).
pub const COOK_MAGIC: [u8; 8] = *b"PRCOOK01";

/// The artifact format version the cook emits and the loader accepts.
pub const COOK_VERSION: u32 = 1;

/// The fixed header size: magic(8) + version(4) + role(1) +
/// reserved(3) + width(4) + height(4) + levels(4) + texel_bytes(4) +
/// payload_len(8) + digest(32).
pub const COOK_HEADER_BYTES: u64 = 72;

/// One level-table row: width(4) + height(4) + offset(8) + length(8).
pub const COOK_LEVEL_ROW_BYTES: u64 = 24;

/// The hard ceiling on a cooked artifact file (the bounded-read law):
/// the largest admissible RGBA8 chain the planner can plan is
/// 4096×4096 (~22.4 MiB packed); 64 MiB leaves headroom for larger
/// authored extents without ever admitting an unbounded read.
pub const COOK_ARTIFACT_MAX_BYTES: u64 = 64 * 1024 * 1024;

/// The largest extent axis the cook admits (the planner's chain law
/// `1 + ilog2(max)` stays well inside `u32` at this bound; 16384 is
/// the representable-domain ceiling this experimental format states).
pub const COOK_MAX_EXTENT: u32 = 16384;

/// The authoring-side identity a cooked asset carries in its MANIFEST
/// — never in the runtime artifact (the charter's law: licensing and
/// source hashes live OUTSIDE runtime data).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceIdentity {
    /// The asset's authored name (the manifest's identity row).
    pub name: String,
    /// The source's license (e.g. "CC0-1.0", "generated — no
    /// acquired content"). The RUNTIME never reads this.
    pub license: String,
    /// SHA-256 over the SOURCE base bytes (the authored RGBA8 level
    /// the cook consumed — provenance, authoring-side only).
    pub source_sha256: [u8; 32],
}

/// One cooked asset: the runtime ARTIFACT bytes (the proposed
/// on-disk layout), the authoring MANIFEST text, and the artifact's
/// content digest (the value the manifest's `artifact-sha256` row
/// carries — the runtime's only identity check).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CookedAsset {
    /// The packed artifact (exactly the bytes the artifact file
    /// carries — [`write_cooked_artifact`] writes this whole).
    pub artifact: Vec<u8>,
    /// The deterministic manifest TEXT (authoring-side).
    pub manifest: String,
    /// SHA-256 over the artifact's payload (== the embedded digest
    /// and the manifest's `artifact-sha256` row).
    pub digest: [u8; 32],
}

/// The typed refusal surface of the cook + load path (fail-closed:
/// every structural, bounds and identity failure names its cause —
/// never a wrong render, never an unbounded allocation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CookError {
    /// The artifact file exceeds the hard ceiling (the metadata-first
    /// fast refusal — nothing is read).
    OverBudget { len: u64, max: u64 },
    /// A structural contract failed (magic, version, extent, level
    /// depth, floor rule, packed length, offsets, totals, trailing
    /// bytes — the detail names the exact divergence).
    Malformed(String),
    /// The recomputed payload digest does not match the artifact's
    /// embedded digest (corruption or staleness — refuse, never
    /// render wrong).
    DigestMismatch {
        embedded: [u8; 32],
        computed: [u8; 32],
    },
    /// The artifact's embedded digest does not match the digest the
    /// caller's content registry (mirroring the manifest) expects —
    /// the identity check.
    IdentityMismatch {
        expected: [u8; 32],
        embedded: [u8; 32],
    },
    /// The file I/O failed (the detail names the operation).
    Io(String),
}

impl fmt::Display for CookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CookError::OverBudget { len, max } => write!(
                f,
                "the cooked artifact is {len} B but the cook ceiling is {max} B \
                 (a metadata-first refusal — nothing was read)"
            ),
            CookError::Malformed(detail) => {
                write!(f, "the cooked artifact is malformed: {detail}")
            }
            CookError::DigestMismatch { embedded, computed } => write!(
                f,
                "the cooked artifact's content digest is {} but its bytes hash \
                 to {} (corrupt or stale — refuse, never render wrong)",
                hex(&embedded[..4]),
                hex(&computed[..4])
            ),
            CookError::IdentityMismatch { expected, embedded } => write!(
                f,
                "the cooked artifact's digest {} does not match the expected \
                 {} (the manifest/registry identity check)",
                hex(&embedded[..4]),
                hex(&expected[..4])
            ),
            CookError::Io(detail) => write!(f, "the cooked artifact's file I/O failed: {detail}"),
        }
    }
}

impl std::error::Error for CookError {}

/// The loaded form: the runtime-ready [`TextureAsset`] (base bytes at
/// its typed extent under its role, plus the OPTIONAL pre-cooked
/// chain when the artifact carries one), the plan the loader
/// validated against, and the artifact's identity facts.
#[derive(Clone, PartialEq)]
pub struct LoadedCookedTexture {
    /// The runtime asset. `cooked` is `Some(chain)` exactly when the
    /// artifact is chain-bearing (levels > 1 under the role's plan).
    pub asset: TextureAsset,
    /// The plan the loader re-derived and validated the artifact
    /// against (the runtime's own table — the single source of the
    /// chain depth and the floor rule).
    pub plan: TextureUploadPlan,
    /// The artifact's content digest (== the embedded and the
    /// manifest's value on success).
    pub digest: [u8; 32],
    /// The artifact file's byte length.
    pub artifact_bytes: u64,
}

// TextureUploadPlan carries no Debug (its Format is the ffi
// transcription); the loaded form states the plan's own facts (the
// depth and the format's raw code) beside the digest's head — the
// refusals' messages carry the full detail.
impl fmt::Debug for LoadedCookedTexture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoadedCookedTexture")
            .field("asset", &self.asset)
            .field("plan_mip_levels", &self.plan.mip_levels)
            .field("plan_format_raw", &self.plan.format.as_raw())
            .field("digest_head", &hex(&self.digest[..4]))
            .field("artifact_bytes", &self.artifact_bytes)
            .finish()
    }
}

// ───────────────────────── the cook (authoring side) ─────────────────────────

/// Cooks one source asset: derives the upload plan from the role and
/// extent, generates the mip chain with the runtime's OWN generator
/// (the central invariant — the same bytes the runtime would
/// generate at attach), packs the artifact in the PROPOSED on-disk
/// layout, and emits the authoring manifest beside it. Pure +
/// std-only (no codec, no dependency — RGBA8 stays the format; any
/// std-only (no codec, no dependency — RGBA8 stays the format; any
/// codec is an owner decision explicitly deferred).
///
/// REFUSES typed when the source asset is itself malformed (the
/// generator's own tight-packing refusal) or the role plans a chain
/// deeper than the representable domain.
pub fn cook_asset(
    source: &TextureAsset,
    identity: &SourceIdentity,
) -> Result<CookedAsset, CookError> {
    let width = source.extent.width;
    let height = source.extent.height;
    if width == 0 || height == 0 || width > COOK_MAX_EXTENT || height > COOK_MAX_EXTENT {
        return Err(CookError::Malformed(format!(
            "the source extent {width}×{height} is outside the cook's admissible \
             domain (1..={COOK_MAX_EXTENT} per axis)"
        )));
    }
    let plan = plan_texture_upload(source.role, (width, height));
    let generated = generate_mip_chain(
        plan.semantics,
        crate::textures::Extent2D { width, height },
        &source.bytes,
    )
    .map_err(|error| CookError::Malformed(format!("the source base: {error}")))?;
    // The artifact carries EXACTLY the plan's levels: a chain-bearing
    // role's full chain (the generator's own depth — the planner and
    // the generator agree there), a single-level role's BASE ONLY
    // (the generator always derives the full chain; the plan says
    // how much of it the runtime uploads, and the cook emits what
    // the runtime consumes — the loader validates the depth against
    // the same plan).
    let chain = &generated[..plan.mip_levels as usize];
    // The packed payload: every level's texels in chain order
    // (contiguous — level k at the running offset).
    let mut payload = Vec::new();
    let mut rows = Vec::with_capacity(chain.len());
    for level in chain {
        let offset = payload.len() as u64;
        payload.extend_from_slice(&level.texels);
        rows.push((
            level.extent.width,
            level.extent.height,
            offset,
            level.texels.len() as u64,
        ));
    }
    let payload_len = payload.len() as u64;
    let level_count = rows.len();
    let digest = engine_core::sha256::digest(&payload);
    // The artifact: header ‖ level table ‖ payload.
    let mut artifact = Vec::with_capacity(
        (COOK_HEADER_BYTES + COOK_LEVEL_ROW_BYTES * level_count as u64 + payload_len) as usize,
    );
    artifact.extend_from_slice(&COOK_MAGIC);
    artifact.extend_from_slice(&COOK_VERSION.to_le_bytes());
    artifact.push(role_discriminant(source.role));
    artifact.extend_from_slice(&[0; 3]);
    artifact.extend_from_slice(&width.to_le_bytes());
    artifact.extend_from_slice(&height.to_le_bytes());
    artifact.extend_from_slice(&(level_count as u32).to_le_bytes());
    artifact.extend_from_slice(&4_u32.to_le_bytes());
    artifact.extend_from_slice(&payload_len.to_le_bytes());
    artifact.extend_from_slice(&digest);
    for (level_width, level_height, offset, length) in rows.iter() {
        artifact.extend_from_slice(&level_width.to_le_bytes());
        artifact.extend_from_slice(&level_height.to_le_bytes());
        artifact.extend_from_slice(&offset.to_le_bytes());
        artifact.extend_from_slice(&length.to_le_bytes());
    }
    artifact.extend_from_slice(&payload);
    let manifest = format!(
        "postrust-cook-manifest v1\n\
         name: {}\n\
         license: {}\n\
         source-sha256: {}\n\
         cook-version: {COOK_VERSION}\n\
         role: {}\n\
         extent: {width}x{height}\n\
         levels: {}\n\
         artifact-bytes: {}\n\
         artifact-sha256: {}\n",
        identity.name,
        identity.license,
        hex(&identity.source_sha256),
        role_name(source.role),
        level_count,
        artifact.len(),
        hex(&digest),
    );
    Ok(CookedAsset {
        artifact,
        manifest,
        digest,
    })
}

/// Writes the artifact file (exactly the cooked bytes; returns the
/// bytes written). Authoring-side: nothing in the runtime reads this
/// except [`load_cooked_artifact`].
pub fn write_cooked_artifact(
    path: &std::path::Path,
    cooked: &CookedAsset,
) -> Result<u64, CookError> {
    std::fs::write(path, &cooked.artifact)
        .map_err(|error| CookError::Io(format!("write {}: {error}", path.display())))?;
    Ok(cooked.artifact.len() as u64)
}

/// Writes the manifest file (authoring-side bookkeeping; the runtime
/// never reads it — the identity digest travels through the caller's
/// content registry).
pub fn write_cooked_manifest(
    path: &std::path::Path,
    cooked: &CookedAsset,
) -> Result<(), CookError> {
    std::fs::write(path, &cooked.manifest)
        .map_err(|error| CookError::Io(format!("write {}: {error}", path.display())))
}

/// Parses the manifest's `artifact-sha256` row — the AUTHORING-side
/// read that hands the runtime its identity check (the value the
/// caller then passes to [`load_cooked_artifact`]). The runtime
/// artifact itself carries no provenance; this helper reads only the
/// one row the identity contract needs.
pub fn manifest_artifact_digest(manifest: &str) -> Result<[u8; 32], CookError> {
    for line in manifest.lines() {
        if let Some(value) = line.strip_prefix("artifact-sha256: ") {
            return parse_hex_32(value);
        }
    }
    Err(CookError::Malformed(
        "the manifest carries no artifact-sha256 row".into(),
    ))
}

// ───────────────────────── the load (runtime side) ─────────────────────────

/// Loads one cooked artifact from a REAL file through the bounded,
/// fail-closed, device-free validation (see the module doc's law):
///
/// 1. ONE opened handle; the metadata's length refuses above
///    [`COOK_ARTIFACT_MAX_BYTES`] BEFORE any read (the fast typed
///    refusal);
/// 2. the read itself is CAPPED at ceiling+1 bytes (a file that grew
///    between the metadata check and the read still cannot force an
///    unbounded allocation — the +1 detects it and refuses);
/// 3. every structural contract validates (magic, version, extent
///    domain, the plan's own level depth, the floor-rule extents,
///    the tightly packed lengths, the contiguous in-bounds offsets,
///    the exact total, the recomputed payload digest);
/// 4. the embedded digest equals `expected_digest` when supplied
///    (the manifest/registry identity check).
///
/// On success the runtime-ready asset: a SINGLE-LEVEL artifact loads
/// to the plain grandfathered shape (`cooked: None`); a
/// chain-bearing artifact loads to `cooked: Some(chain)` — the
/// pre-cooked chain the corner attach consumes instead of
/// generating.
pub fn load_cooked_artifact(
    path: &std::path::Path,
    expected_digest: Option<[u8; 32]>,
) -> Result<LoadedCookedTexture, CookError> {
    let file = std::fs::File::open(path)
        .map_err(|error| CookError::Io(format!("open {}: {error}", path.display())))?;
    let len = file
        .metadata()
        .map_err(|error| CookError::Io(format!("stat {}: {error}", path.display())))?
        .len();
    if len > COOK_ARTIFACT_MAX_BYTES {
        return Err(CookError::OverBudget {
            len,
            max: COOK_ARTIFACT_MAX_BYTES,
        });
    }
    // The capped read: at most ceiling+1 bytes through the SAME
    // handle (the metadata check above already refused the honest
    // oversized file; the cap bounds the race where a file grows
    // between the stat and the read — the +1 makes the growth
    // detectable rather than silently truncated).
    let mut bytes = Vec::new();
    std::io::Read::take(
        &mut std::io::BufReader::new(file),
        COOK_ARTIFACT_MAX_BYTES + 1,
    )
    .read_to_end(&mut bytes)
    .map_err(|error| CookError::Io(format!("read {}: {error}", path.display())))?;
    if bytes.len() as u64 > COOK_ARTIFACT_MAX_BYTES {
        return Err(CookError::OverBudget {
            len: bytes.len() as u64,
            max: COOK_ARTIFACT_MAX_BYTES,
        });
    }
    load_cooked_artifact_bytes(bytes, expected_digest).map(|mut loaded| {
        loaded.artifact_bytes = len;
        loaded
    })
}

/// The in-memory load: the same bounded validation over bytes the
/// caller already holds (the file loader's core — the batteries
/// doctor bytes through this seam). The artifact's total length is
/// the slice's length EXACTLY (no trailing bytes).
pub fn load_cooked_artifact_bytes(
    artifact: Vec<u8>,
    expected_digest: Option<[u8; 32]>,
) -> Result<LoadedCookedTexture, CookError> {
    let malformed = |detail: String| Err(CookError::Malformed(detail));
    let len = artifact.len() as u64;
    let read_u32 = |bytes: &[u8], offset: usize| -> Result<u32, CookError> {
        bytes
            .get(offset..offset + 4)
            .map(|slice| u32::from_le_bytes(slice.try_into().expect("4 bytes")))
            .ok_or_else(|| CookError::Malformed(format!("the header ends before offset {offset}")))
    };
    let read_u64 = |bytes: &[u8], offset: usize| -> Result<u64, CookError> {
        bytes
            .get(offset..offset + 8)
            .map(|slice| u64::from_le_bytes(slice.try_into().expect("8 bytes")))
            .ok_or_else(|| CookError::Malformed(format!("the header ends before offset {offset}")))
    };
    if artifact.len() < (COOK_HEADER_BYTES + COOK_LEVEL_ROW_BYTES) as usize {
        return malformed(format!(
            "the artifact is {len} B but the smallest admissible artifact is {} B \
             (header + one level row)",
            COOK_HEADER_BYTES + COOK_LEVEL_ROW_BYTES
        ));
    }
    if artifact[..8] != COOK_MAGIC {
        return malformed("the magic is not PRCOOK01".into());
    }
    let version = read_u32(&artifact, 8)?;
    if version != COOK_VERSION {
        return malformed(format!(
            "the artifact's version is {version} but this loader accepts {COOK_VERSION}"
        ));
    }
    let role = role_from_discriminant(artifact[12])?;
    let width = read_u32(&artifact, 16)?;
    let height = read_u32(&artifact, 20)?;
    if width == 0 || height == 0 || width > COOK_MAX_EXTENT || height > COOK_MAX_EXTENT {
        return malformed(format!(
            "the extent {width}×{height} is outside the admissible domain \
             (1..={COOK_MAX_EXTENT} per axis)"
        ));
    }
    let levels = read_u32(&artifact, 24)?;
    let texel_bytes = read_u32(&artifact, 28)?;
    if texel_bytes != 4 {
        return malformed(format!(
            "the artifact's texel size is {texel_bytes} B but the cook format is RGBA8 \
             (4 B/texel — any codec is an owner decision, none exists here)"
        ));
    }
    if levels == 0 {
        return malformed("the artifact declares zero levels".into());
    }
    let payload_len = read_u64(&artifact, 32)?;
    let embedded = artifact
        .get(40..72)
        .and_then(|slice| <[u8; 32]>::try_from(slice).ok())
        .ok_or_else(|| CookError::Malformed("the digest row is short".into()))?;
    // The total: header ‖ table ‖ payload, EXACTLY the slice (checked
    // arithmetic throughout — a hostile count cannot overflow into a
    // bogus in-bounds).
    let table_bytes = COOK_LEVEL_ROW_BYTES
        .checked_mul(u64::from(levels))
        .ok_or_else(|| CookError::Malformed("the level count overflows the table size".into()))?;
    let total = COOK_HEADER_BYTES
        .checked_add(table_bytes)
        .and_then(|sum| sum.checked_add(payload_len))
        .ok_or_else(|| CookError::Malformed("the artifact's total size overflows".into()))?;
    if total != len {
        return malformed(format!(
            "the artifact's declared total is {total} B but the bytes are {len} B \
             (no trailing bytes, no truncation)"
        ));
    }
    // The plan's own depth is the single source: the artifact's level
    // count must equal what the role plans for this extent (the
    // planner is the runtime's table — a stale cook refuses).
    let plan = plan_texture_upload(role, (width, height));
    if levels != plan.mip_levels {
        return malformed(format!(
            "the artifact carries {levels} levels but the role {} plans {} for \
             {width}×{height} (the planner is the single source of the chain depth)",
            role_name(role),
            plan.mip_levels
        ));
    }
    // The level table: floor-rule extents against the BASE, tightly
    // packed lengths, contiguous ascending offsets.
    let mut level_extents = Vec::with_capacity(levels as usize);
    let mut expected_offset = 0_u64;
    for level in 0..levels {
        let row = (COOK_HEADER_BYTES + COOK_LEVEL_ROW_BYTES * u64::from(level)) as usize;
        let level_width = read_u32(&artifact, row)?;
        let level_height = read_u32(&artifact, row + 4)?;
        let level_offset = read_u64(&artifact, row + 8)?;
        let level_length = read_u64(&artifact, row + 16)?;
        let floor_width = (width >> level).max(1);
        let floor_height = (height >> level).max(1);
        if (level_width, level_height) != (floor_width, floor_height) {
            return malformed(format!(
                "level {level} declares {level_width}×{level_height} but the floor rule \
                 against the base {width}×{height} is {floor_width}×{floor_height}"
            ));
        }
        let packed = u64::from(floor_width)
            .checked_mul(u64::from(floor_height))
            .and_then(|texels| texels.checked_mul(4))
            .ok_or_else(|| {
                CookError::Malformed(format!("level {level}'s packed size overflows"))
            })?;
        if level_length != packed {
            return malformed(format!(
                "level {level} declares {level_length} B but {floor_width}×{floor_height} \
                 RGBA8 tightly packs {packed} B"
            ));
        }
        if level_offset != expected_offset {
            return malformed(format!(
                "level {level}'s offset is {level_offset} but the contiguous packing \
                 puts it at {expected_offset} (no gaps, no overlap, ascending)"
            ));
        }
        expected_offset = level_offset
            .checked_add(level_length)
            .ok_or_else(|| CookError::Malformed(format!("level {level}'s end offset overflows")))?;
        level_extents.push((floor_width, floor_height));
    }
    if expected_offset != payload_len {
        return malformed(format!(
            "the levels pack {expected_offset} B but the header declares \
             {payload_len} B of payload"
        ));
    }
    let payload_start = (COOK_HEADER_BYTES + table_bytes) as usize;
    let payload = artifact
        .get(payload_start..payload_start + payload_len as usize)
        .ok_or_else(|| {
            CookError::Malformed("the payload rows run past the artifact's end".into())
        })?;
    // THE DIGEST: the recomputed SHA-256 over the payload equals the
    // embedded value — a stale or corrupted artifact refuses, never
    // renders wrong (the central invariant's runtime pin).
    let computed = engine_core::sha256::digest(payload);
    if computed != embedded {
        return Err(CookError::DigestMismatch { embedded, computed });
    }
    // The identity check: the embedded digest equals the caller's
    // expected value (the manifest's row, through the content
    // registry).
    if let Some(expected) = expected_digest
        && embedded != expected
    {
        return Err(CookError::IdentityMismatch { expected, embedded });
    }
    // The runtime-ready asset: the base level's bytes at the typed
    // extent under the role; the pre-cooked chain — the FULL chain,
    // base level at index 0 exactly as [`generate_mip_chain`]
    // returns it (the corner attach's upload seam consumes that
    // shape) — exactly when the artifact is chain-bearing (a
    // single-level artifact loads to the grandfathered
    // `cooked: None` shape).
    let mut chain = Vec::with_capacity(levels as usize);
    for (level, (level_width, level_height)) in level_extents.into_iter().enumerate() {
        let offset = read_u64(
            &artifact,
            (COOK_HEADER_BYTES + COOK_LEVEL_ROW_BYTES * level as u64) as usize + 8,
        )? as usize;
        let length = (level_width as usize) * (level_height as usize) * 4;
        let texels = payload
            .get(offset..offset + length)
            .expect("the contiguous-offset validation bounded every row")
            .to_vec();
        chain.push(MipLevel {
            extent: crate::textures::Extent2D {
                width: level_width,
                height: level_height,
            },
            texels,
        });
    }
    let bytes = chain[0].texels.clone();
    let cooked = (levels > 1).then_some(chain);
    Ok(LoadedCookedTexture {
        asset: TextureAsset {
            bytes,
            extent: TextureExtent {
                width,
                height,
                bytes_per_texel: 4,
            },
            role,
            cooked,
        },
        plan,
        digest: embedded,
        artifact_bytes: len,
    })
}

// ───────────────────────── the fixed tables ─────────────────────────

/// The role's artifact discriminant (the format's fixed table).
pub fn role_discriminant(role: TextureRole) -> u8 {
    match role {
        TextureRole::WorldMaterial => 0,
        TextureRole::PixelArt => 1,
        TextureRole::GlyphAtlas => 2,
        TextureRole::ProceduralSceneAlbedo => 3,
    }
}

/// The discriminant's role (the loader's inverse table; an unknown
/// value refuses typed).
pub fn role_from_discriminant(discriminant: u8) -> Result<TextureRole, CookError> {
    match discriminant {
        0 => Ok(TextureRole::WorldMaterial),
        1 => Ok(TextureRole::PixelArt),
        2 => Ok(TextureRole::GlyphAtlas),
        3 => Ok(TextureRole::ProceduralSceneAlbedo),
        other => Err(CookError::Malformed(format!(
            "the role discriminant {other} is not in the cook's table"
        ))),
    }
}

fn role_name(role: TextureRole) -> &'static str {
    match role {
        TextureRole::WorldMaterial => "WorldMaterial",
        TextureRole::PixelArt => "PixelArt",
        TextureRole::GlyphAtlas => "GlyphAtlas",
        TextureRole::ProceduralSceneAlbedo => "ProceduralSceneAlbedo",
    }
}

/// Lowercase hex (the manifest's digest rows).
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn parse_hex_32(value: &str) -> Result<[u8; 32], CookError> {
    let mut digest = [0_u8; 32];
    if value.len() != 64 {
        return Err(CookError::Malformed(format!(
            "a digest row is 64 hex chars but this one is {} chars",
            value.len()
        )));
    }
    for (index, pair) in value.as_bytes().chunks(2).enumerate() {
        let high = hex_digit(pair[0])?;
        let low = hex_digit(pair[1])?;
        digest[index] = (high << 4) | low;
    }
    Ok(digest)
}

fn hex_digit(digit: u8) -> Result<u8, CookError> {
    match digit {
        b'0'..=b'9' => Ok(digit - b'0'),
        b'a'..=b'f' => Ok(digit - b'a' + 10),
        b'A'..=b'F' => Ok(digit - b'A' + 10),
        other => Err(CookError::Malformed(format!(
            "'{}' is not a hex digit",
            other as char
        ))),
    }
}

// ───────────────────────── the battery ─────────────────────────
#[cfg(test)]
mod tests {
    use super::*;
    use crate::textures::ColorSemantics;

    /// A minimal generated world-material source at an odd extent
    /// (the fixture class the charter requires — no acquired
    /// content).
    fn source_asset(width: u32, height: u32) -> TextureAsset {
        let mut bytes = vec![0_u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let index = ((y * width + x) * 4) as usize;
                let shade = ((x * 7 + y * 13) % 251) as u8;
                bytes[index] = shade;
                bytes[index + 1] = ((x * 3 + y * 5) % 251) as u8;
                bytes[index + 2] = ((x * 11 + y * 2) % 251) as u8;
                bytes[index + 3] = 255;
            }
        }
        TextureAsset {
            bytes,
            extent: TextureExtent {
                width,
                height,
                bytes_per_texel: 4,
            },
            role: TextureRole::WorldMaterial,
            cooked: None,
        }
    }

    fn source_identity() -> SourceIdentity {
        SourceIdentity {
            name: "fixture swatch".into(),
            license: "generated — no acquired content".into(),
            source_sha256: [7_u8; 32],
        }
    }

    /// THE CENTRAL INVARIANT, round-tripped through a REAL FILE: the
    /// cooked artifact's chain levels are byte-identical to the chain
    /// the runtime's own generator produces from the same source
    /// bytes (the cook IS the runtime's pure functions relocated),
    /// the base round-trips, the plan matches, and the manifest's
    /// digest row hands the loader its identity check.
    #[test]
    fn the_cook_round_trips_the_runtimes_own_chain_bytes() {
        for (width, height) in [(65_u32, 65_u32), (45, 27), (33, 17)] {
            let source = source_asset(width, height);
            let cooked = cook_asset(&source, &source_identity()).expect("the source cooks");
            let dir = std::env::temp_dir();
            let artifact_path = dir.join(format!("cook-roundtrip-{width}x{height}.bin"));
            let manifest_path = dir.join(format!("cook-roundtrip-{width}x{height}.manifest"));
            let bytes_written =
                write_cooked_artifact(&artifact_path, &cooked).expect("the artifact writes");
            write_cooked_manifest(&manifest_path, &cooked).expect("the manifest writes");
            assert_eq!(bytes_written, cooked.artifact.len() as u64);
            // The authoring side hands the runtime the manifest's
            // digest row — the ONLY identity fact the runtime reads.
            let manifest =
                std::fs::read_to_string(&manifest_path).expect("the manifest reads back");
            let expected = manifest_artifact_digest(&manifest).expect("the digest row parses");
            assert_eq!(expected, cooked.digest);
            let loaded =
                load_cooked_artifact(&artifact_path, Some(expected)).expect("the artifact loads");
            // The central invariant: the loaded chain == the runtime
            // generator's own chain, level for level, byte for byte.
            let runtime_chain = generate_mip_chain(
                loaded.plan.semantics,
                crate::textures::Extent2D { width, height },
                &source.bytes,
            )
            .expect("the runtime generates");
            let loaded_chain = loaded.asset.cooked.as_ref().expect("a chain-bearing load");
            assert_eq!(
                loaded_chain.len(),
                runtime_chain.len(),
                "{width}×{height}: the chain depths agree"
            );
            for (level, (cooked_level, runtime_level)) in
                loaded_chain.iter().zip(&runtime_chain).enumerate()
            {
                assert_eq!(
                    cooked_level.extent.width, runtime_level.extent.width,
                    "{width}×{height} level {level}: the extents agree"
                );
                assert_eq!(
                    cooked_level.extent.height, runtime_level.extent.height,
                    "{width}×{height} level {level}: the extents agree"
                );
                assert_eq!(
                    cooked_level.texels, runtime_level.texels,
                    "{width}×{height} level {level}: the BYTES agree (the cook is \
                     the runtime's own generator relocated)"
                );
            }
            assert_eq!(loaded.asset.bytes, source.bytes, "the base round-trips");
            assert_eq!(loaded.asset.role, TextureRole::WorldMaterial);
            assert_eq!(loaded.asset.extent.width, width);
            assert_eq!(loaded.asset.extent.height, height);
            assert_eq!(loaded.artifact_bytes, cooked.artifact.len() as u64);
            assert_eq!(loaded.digest, cooked.digest);
            let _ = std::fs::remove_file(&artifact_path);
            let _ = std::fs::remove_file(&manifest_path);
        }
    }

    /// A SINGLE-LEVEL artifact (the pixel-art role) loads to the
    /// plain grandfathered shape — no cooked chain, the same base
    /// bytes, the admission's ordinary contract.
    #[test]
    fn a_single_level_artifact_loads_to_the_grandfathered_shape() {
        let mut source = source_asset(33, 33);
        source.role = TextureRole::PixelArt;
        source.bytes = source.bytes[..33 * 33 * 4].to_vec();
        let cooked = cook_asset(&source, &source_identity()).expect("the pixel art cooks");
        let loaded = load_cooked_artifact_bytes(cooked.artifact.clone(), Some(cooked.digest))
            .expect("the artifact loads");
        assert_eq!(
            loaded.plan.mip_levels, 1,
            "the pixel-art role plans one level"
        );
        assert!(
            loaded.asset.cooked.is_none(),
            "a single-level artifact loads to the grandfathered shape"
        );
        assert_eq!(loaded.asset.bytes, source.bytes);
        assert_eq!(loaded.asset.role, TextureRole::PixelArt);
    }

    /// The manifest carries identity the artifact does NOT: the name,
    /// the license and the source hash appear in the manifest text
    /// and NOWHERE in the artifact bytes (the charter's law —
    /// licensing and hashes live outside runtime data), and the
    /// artifact's own bytes hash to the manifest's digest row.
    #[test]
    fn the_manifest_carries_identity_the_artifact_does_not() {
        let source = source_asset(45, 27);
        let identity = SourceIdentity {
            name: "an authored name".into(),
            license: "CC0-1.0 OR GENERATED".into(),
            source_sha256: engine_core::sha256::digest(&source.bytes),
        };
        let cooked = cook_asset(&source, &identity).expect("the source cooks");
        assert!(cooked.manifest.contains("an authored name"));
        assert!(cooked.manifest.contains("CC0-1.0 OR GENERATED"));
        let source_hex: String = identity
            .source_sha256
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert!(cooked.manifest.contains(&source_hex));
        for needle in ["an authored name", "CC0-1.0", &source_hex] {
            assert!(
                !contains_subslice(&cooked.artifact, needle.as_bytes()),
                "the artifact must not carry '{needle}' (provenance stays authoring-side)"
            );
        }
        // The artifact's payload (not the whole file — the header
        // carries the digest itself) hashes to the manifest's row.
        let digest = manifest_artifact_digest(&cooked.manifest).expect("the row parses");
        assert_eq!(digest, cooked.digest);
    }

    fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
        haystack
            .windows(needle.len())
            .any(|window| window == needle)
    }

    /// THE REFUSAL MATRIX — every bounded-validation arm refuses
    /// typed, fail-closed, before anything is built:
    /// truncation, trailing bytes, a bad magic, a bad version, an
    /// out-of-domain extent, a wrong texel size, a level depth off
    /// the plan, a floor-rule divergence, a packed-length lie, a
    /// non-contiguous offset, a payload-tamper (the digest), and a
    /// wrong expected identity digest.
    #[test]
    fn doctored_artifacts_refuse_typed() {
        let source = source_asset(45, 27);
        let cooked = cook_asset(&source, &source_identity()).expect("the source cooks");
        let expect_malformed = |artifact: Vec<u8>, needle: &str| {
            let error = load_cooked_artifact_bytes(artifact, None)
                .expect_err("the doctored artifact refuses");
            match &error {
                CookError::Malformed(detail) => assert!(
                    detail.contains(needle),
                    "the refusal names '{needle}' (got '{detail}')"
                ),
                other => panic!("the refusal is Malformed (got {other})"),
            }
        };
        // Truncation (one byte short) and trailing bytes (one over).
        let mut truncated = cooked.artifact.clone();
        truncated.pop();
        expect_malformed(truncated, "the artifact's declared total");
        let mut trailing = cooked.artifact.clone();
        trailing.push(0);
        expect_malformed(trailing, "the artifact's declared total");
        // A bad magic and a bad version.
        let mut magic = cooked.artifact.clone();
        magic[0] = b'X';
        expect_malformed(magic, "the magic is not PRCOOK01");
        let mut version = cooked.artifact.clone();
        version[8..12].copy_from_slice(&2_u32.to_le_bytes());
        expect_malformed(version, "version");
        // An extent outside the admissible domain.
        let mut extent = cooked.artifact.clone();
        extent[16..20].copy_from_slice(&(COOK_MAX_EXTENT + 1).to_le_bytes());
        expect_malformed(extent, "outside the admissible domain");
        // A texel size off the RGBA8 format.
        let mut texel = cooked.artifact.clone();
        texel[28..32].copy_from_slice(&8_u32.to_le_bytes());
        expect_malformed(texel, "RGBA8");
        // A level depth off the role's plan: a single-level
        // artifact read under a chain-bearing role (the planner is
        // the single source of the depth — a stale cook refuses).
        let mut pixel_art = source_asset(33, 33);
        pixel_art.role = TextureRole::PixelArt;
        let cooked_single =
            cook_asset(&pixel_art, &source_identity()).expect("the pixel-art source cooks");
        let mut depth = cooked_single.artifact.clone();
        depth[12] = role_discriminant(TextureRole::WorldMaterial);
        expect_malformed(depth, "the single source of the chain depth");
        // A floor-rule divergence at level 1.
        let mut floor = cooked.artifact.clone();
        floor[(COOK_HEADER_BYTES + COOK_LEVEL_ROW_BYTES + 4) as usize..][..4]
            .copy_from_slice(&12_u32.to_le_bytes());
        expect_malformed(floor, "the floor rule");
        // A packed-length lie at level 1.
        let mut length = cooked.artifact.clone();
        length[(COOK_HEADER_BYTES + COOK_LEVEL_ROW_BYTES + 16) as usize..][..8]
            .copy_from_slice(&99_u64.to_le_bytes());
        expect_malformed(length, "tightly packs");
        // A non-contiguous offset at level 1.
        let mut offset = cooked.artifact.clone();
        offset[(COOK_HEADER_BYTES + COOK_LEVEL_ROW_BYTES + 8) as usize..][..8]
            .copy_from_slice(&4_u64.to_le_bytes());
        expect_malformed(offset, "contiguous packing");
        // A payload tamper: one byte flipped inside level 2's texels.
        let mut tampered = cooked.artifact.clone();
        let flip = cooked.artifact.len() - 1;
        tampered[flip] ^= 0x01;
        let error =
            load_cooked_artifact_bytes(tampered, None).expect_err("the tampered artifact refuses");
        assert!(
            matches!(error, CookError::DigestMismatch { .. }),
            "the payload tamper hits the digest (got {error})"
        );
        // A wrong expected identity digest (the manifest/registry
        // check).
        let error = load_cooked_artifact_bytes(cooked.artifact.clone(), Some([9_u8; 32]))
            .expect_err("the wrong identity refuses");
        assert!(
            matches!(error, CookError::IdentityMismatch { .. }),
            "the identity check refuses (got {error})"
        );
        // The manifest's own parser refuses a short digest row.
        assert!(manifest_artifact_digest("artifact-sha256: abc").is_err());
    }

    /// THE BOUNDED-READ LAW: an artifact file above the hard ceiling
    /// refuses at the METADATA, before any read (a sparse file at
    /// ceiling+1 — no bytes ever hit the disk).
    #[test]
    fn an_oversized_artifact_refuses_before_any_read() {
        let dir = std::env::temp_dir();
        let path = dir.join("cook-oversized.bin");
        let file = std::fs::File::create(&path).expect("the sparse file creates");
        file.set_len(COOK_ARTIFACT_MAX_BYTES + 1)
            .expect("the sparse length sets");
        let error = load_cooked_artifact(&path, None).expect_err("the oversized artifact refuses");
        assert_eq!(
            error,
            CookError::OverBudget {
                len: COOK_ARTIFACT_MAX_BYTES + 1,
                max: COOK_ARTIFACT_MAX_BYTES
            },
            "the metadata-first fast refusal (nothing was read)"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// The sRGB ROUNDING-BOUNDARY pins: crafted 2×2 sRGB checkers
    /// whose level-1 texels land at the curve's and the quantizer's
    /// decision boundaries — the decode segment boundary (byte 10 is
    /// the last linear-segment decode, byte 11 the first power-curve
    /// one), the encode segment boundary, and the byte-quantizer's
    /// half ties. The pinned bytes are the CROSS-PLATFORM comparison
    /// instrument: this battery runs on every CI platform, and any
    /// libm that shifts one of these boundaries one byte fails the
    /// pin (Linux MEASURED here; the other platforms carried by CI —
    /// the established color_contract byte-pin class).
    #[test]
    fn srgb_rounding_boundaries_pin_the_same_bytes_on_every_platform() {
        let level1_of = |a: u8, b: u8| -> u8 {
            let texel = |shade: u8| [shade, shade, shade, 255_u8];
            let base: Vec<u8> = [texel(a), texel(b), texel(a), texel(b)].concat();
            let chain = generate_mip_chain(
                ColorSemantics::Srgb,
                crate::textures::Extent2D {
                    width: 2,
                    height: 2,
                },
                &base,
            )
            .expect("the 2×2 checker is tightly packed");
            chain[1].texels[0]
        };
        // (left shade, right shade, the PINNED level-1 byte, the
        // boundary the pair exercises). DERIVED on this pod's libm
        // (the print below states them; the pins are the measured
        // values — a platform divergence fails loudly here).
        for (a, b, pinned, why) in [
            (255_u8, 0_u8, 188_u8, "the linear-light midpoint re-encoded"),
            (
                1_u8,
                0_u8,
                1_u8,
                "the byte-quantizer's 0↔1 tie neighborhood",
            ),
            (10_u8, 11_u8, 11_u8, "the decode segment boundary (0.04045)"),
            (16_u8, 0_u8, 9_u8, "the encode segment boundary (0.0031308)"),
            (200_u8, 100_u8, 160_u8, "a mid-curve average"),
        ] {
            let measured = level1_of(a, b);
            println!("COOK: sRGB boundary ({a},{b}) -> level-1 byte {measured} ({why})");
            assert_eq!(
                measured, pinned,
                "the ({a},{b}) boundary pair must pin byte {pinned} ({why})"
            );
        }
        // The LINEAR-data ties are exact by arithmetic (no libm):
        // 127.5, 0.5 and 1.5 all round away from zero.
        let linear_level1 = |a: u8, b: u8| -> u8 {
            let texel = |shade: u8| [shade, shade, shade, 255_u8];
            let base: Vec<u8> = [texel(a), texel(b), texel(a), texel(b)].concat();
            let chain = generate_mip_chain(
                ColorSemantics::LinearData,
                crate::textures::Extent2D {
                    width: 2,
                    height: 2,
                },
                &base,
            )
            .expect("the linear checker is tightly packed");
            chain[1].texels[0]
        };
        assert_eq!(linear_level1(255, 0), 128, "127.5 rounds away from zero");
        assert_eq!(linear_level1(1, 0), 1, "0.5 rounds away from zero");
        assert_eq!(linear_level1(2, 1), 2, "1.5 rounds away from zero");
    }

    /// The FORMAT-LEVEL golden digest: the whole artifact file for a
    /// fixed source is byte-deterministic — the cross-platform pin
    /// at the format level (any platform that cooks the same source
    /// differently fails this digest).
    #[test]
    fn the_artifact_bytes_pin_a_format_level_golden_digest() {
        let source = source_asset(45, 27);
        let cooked = cook_asset(&source, &source_identity()).expect("the source cooks");
        let file_digest = engine_core::sha256::digest(&cooked.artifact);
        let hex: String = file_digest.iter().map(|b| format!("{b:02x}")).collect();
        println!("COOK: the 45×27 artifact's whole-file digest {hex}");
        // PINNED from this pod's measured cook (see the print; a
        // divergence on any platform is a format-level determinism
        // failure).
        assert_eq!(
            hex, "18be1ff8fb709edb0beb11ff1a834b7075234aa36a5edaca407105774e6d914a",
            "the whole-artifact digest must pin (the format-level cross-platform golden)"
        );
    }
}
