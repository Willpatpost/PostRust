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
//! # The proposed on-disk layout, VERSION 2 (RATIFICATION-GATED)
//!
//! One artifact file per texture asset, little-endian, fixed-width,
//! no alignment assumptions (byte-deterministic by construction):
//!
//! ```text
//! offset  size  field
//!      0     8  magic "PRCOOK02" (the trailing 02 = format version,
//!                        in lockstep with the version row below)
//!      8     4  version u32 = 2
//!     12     1  role discriminant u8 (TextureRole: 0 WorldMaterial,
//!                                       1 PixelArt, 2 GlyphAtlas,
//!                                       3 ProceduralSceneAlbedo)
//!     13     3  reserved, zero (CANONICAL — nonzero refuses typed)
//!     16     4  width u32 (the BASE extent)
//!     20     4  height u32
//!     24     4  levels u32 (the chain depth; 1 = base only)
//!     28     4  texel_bytes u32 = 4 (RGBA8, stated for validation)
//!     32     8  payload_len u64
//!     40    32  content digest: SHA-256 over the artifact's CANONICAL
//!                 bytes with the digest row itself excluded —
//!                 header[0..40] ‖ level table ‖ payload (the v2
//!                 domain: metadata AND bytes are bound to the
//!                 digest; v1 hashed the payload alone, which let a
//!                 doctored role, extent or level row ride a foreign
//!                 digest)
//!     72  24·L level table, one row per level in chain order:
//!                 width u32, height u32, offset u64, length u64
//!  72+24·L   ·   payload: the levels' tightly packed RGBA8 texels,
//!                 level k at offset_k (contiguous, ascending,
//!                 offset_0 = 0; NO trailing bytes after the last)
//! ```
//!
//! ## Versioning + migration (a ratified format is a compatibility
//! ## surface)
//!
//! - **v2 (this module):** the digest binds the canonical metadata +
//!   level table + payload; the writer computes the artifact's
//!   CHECKED total from the plan before any chain generation and
//!   refuses over-budget cooks; both readers enforce the SAME 64 MiB
//!   ceiling; the reserved row is canonical zero; the writer refuses
//!   noncanonical identity fields, an unverifiable source digest and
//!   incorrect source declarations; the manifest parser enforces the
//!   closed, bounded row contract (header, known keys, no
//!   duplicates, the byte ceiling); the publication seam revalidates
//!   the cooked bytes with the readers' own validation before
//!   touching the destination.
//! - **v1 (`PRCOOK01`, the first experimental slice):** the digest
//!   covered the payload alone; the writer had no budget; the memory
//!   loader had no ceiling. A v1 artifact REFUSES at the magic under
//!   this loader, typed. **The migration policy: RE-COOK FROM
//!   SOURCE** — no v1 artifact was ever persisted (the experimental
//!   law held: throwaway battery files only), no v1 reader ships,
//!   and the central invariant makes regeneration the identity (the
//!   cook is the runtime's own pure functions over the source
//!   bytes). The refusal is pinned by a hand-built golden v1 vector.
//! - Any future format change bumps BOTH the magic's trailing
//!   digits and the version row, lands golden vectors with the old
//!   values retained in the witness's comment, and records the
//!   domain change in DECISIONS.
//!
//! The artifact carries NO provenance beyond its content digest —
//! identity, licensing and source hashes live in the AUTHORING
//! manifest only (the charter's law: licensing + hashes stay
//! OUTSIDE runtime data). The manifest is deterministic TEXT
//! (std-only; no format dependency), and its values are
//! LINE-ORIENTED and BOUNDED: the writer refuses an identity field
//! carrying a line break (a value that could inject or shadow a
//! row), VERIFIES the identity's source digest against the actual
//! RGBA8 base (a stale or placeholder provenance row never cooks),
//! and refuses a manifest over [`COOK_MANIFEST_MAX_BYTES`]; the
//! parser enforces a CLOSED row contract — the exact header, known
//! keys only, each row at most once (a duplicate or forged row of
//! ANY key refuses, never guesses which is real), and the same
//! byte ceiling before any row is read:
//!
//! ```text
//! postrust-cook-manifest v1
//! name: <the asset's authored name (one line)>
//! license: <the source's license string (one line)>
//! source-sha256: <SHA-256 hex of the SOURCE base bytes>
//! cook-version: 2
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
//! The SAME 64 MiB ceiling governs all FOUR entry points — the
//! cook refuses to EMIT an over-budget artifact, the WRITER
//! revalidates the cooked bytes at publication (the public byte
//! vector is mutable; a mutated vector refuses with the readers'
//! own typed error BEFORE the destination is touched, so a refused
//! publication never displaces a good file), and both readers
//! refuse over-cap bytes before any validation (v1's divergence —
//! the memory loader accepting a 67,108,960 B artifact the file
//! loader refused — is closed).
//!
//! [`load_cooked_artifact`] reads ONE opened file handle, checks the
//! metadata against the hard ceiling FIRST (the fast typed refusal for
//! an oversized file — the #293 law's shape), then reads at most
//! ceiling+1 bytes (the capped read bounds a file that grows between
//! the metadata check and the read), and validates EVERY structural
//! contract before anything is built: the magic and version; the
//! extent (nonzero, inside the representable domain); the canonical
//! reserved row; the level depth EXACTLY the role's planned depth
//! ([`plan_texture_upload`]'s own table — the planner is the single
//! source); every level's extent under Vulkan's floor rule against
//! the BASE extent; every level's tightly packed length; the offsets
//! (contiguous, ascending, in-bounds — checked arithmetic throughout);
//! the total length EXACT (no trailing bytes); the recomputed SHA-256
//! over the canonical metadata + level table + payload equal to the
//! embedded digest; and, when the caller supplies the manifest's
//! digest, the embedded digest equal to it (the identity check).
//! Every failure is a typed [`CookError`] — never a wrong render,
//! never an unbounded allocation.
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

/// The artifact file's magic + version (8 bytes; the trailing "02"
/// is the format version, kept in lockstep with [`COOK_VERSION`] —
/// both markers state the version and move together).
pub const COOK_MAGIC: [u8; 8] = *b"PRCOOK02";

/// The artifact format version the cook emits and the loader accepts
/// (v2: the digest binds the canonical metadata + level table +
/// payload — see the module doc's versioning + migration section).
pub const COOK_VERSION: u32 = 2;

/// The fixed header size: magic(8) + version(4) + role(1) +
/// reserved(3) + width(4) + height(4) + levels(4) + texel_bytes(4) +
/// payload_len(8) + digest(32).
pub const COOK_HEADER_BYTES: u64 = 72;

/// One level-table row: width(4) + height(4) + offset(8) + length(8).
pub const COOK_LEVEL_ROW_BYTES: u64 = 24;

/// The hard ceiling on a cooked artifact, enforced IDENTICALLY at
/// all three entry points (the E2 ruling: the same cap + declared
/// support range on the writer AND both readers): the WRITER refuses
/// to emit an artifact whose checked total (header + level table +
/// payload, computed from the plan BEFORE any chain generation)
/// exceeds it; the FILE loader refuses at the metadata before any
/// read; the IN-MEMORY loader refuses at the byte count before any
/// validation. The read cap STAYS at 64 MiB until MEASURED residency
/// and peak allocations justify a change (the owner's ruling — the
/// residency battery prints the standing measurement).
///
/// The measured anchors (the E2 re-derivation — the prior comment's
/// "~22.4 MiB" conflated the 4096² chain's TEXEL count with MiB): a
/// complete 4096×4096 RGBA8 chain carries (4¹³−1)/3 = 22,369,621
/// texels × 4 B = 89,478,484 B of payload across 13 levels (+ 384 B
/// of header + rows) — far OVER this ceiling, as is even a 4096²
/// SINGLE-level artifact (96 + 67,108,864 = 67,108,960 B, over by
/// 96 B). Within it: the largest square CHAIN-bearing extent is
/// 3547² (67,083,932 B total), a 2048² chain packs 22,369,980 B,
/// and single-level extents top at 16,777,192 texels (a 4095²
/// artifact: 67,076,196 B). Every figure is pinned by the budget
/// control's asserted refusal totals.
pub const COOK_ARTIFACT_MAX_BYTES: u64 = 64 * 1024 * 1024;

/// The hard ceiling on a cook MANIFEST, enforced IDENTICALLY at the
/// writer and the parser (the budget law's shape, applied to the
/// authoring text): the cook refuses an identity whose manifest
/// would exceed it, and the parser refuses an over-ceiling manifest
/// BEFORE any row is read (bounded reads and parsing — a padded or
/// bloated manifest cannot force unbounded row work). The honest
/// manifest is ~10 rows and a few hundred bytes; 4 KiB is an order
/// of magnitude of headroom, so the bound constrains only abuse.
pub const COOK_MANIFEST_MAX_BYTES: usize = 4096;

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
    /// SHA-256 over the artifact's canonical bytes with the digest
    /// row excluded (header[0..40] ‖ level table ‖ payload — the v2
    /// domain; == the embedded digest and the manifest's
    /// `artifact-sha256` row).
    pub digest: [u8; 32],
}

/// The typed refusal surface of the cook + load path (fail-closed:
/// every structural, bounds and identity failure names its cause —
/// never a wrong render, never an unbounded allocation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CookError {
    /// The artifact (or the writer's PREDICTED artifact) exceeds the
    /// hard ceiling — refused before any read (the readers) or any
    /// chain generation (the writer; the E2 budget law: the same cap
    /// at every entry point).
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
                 (the budget is checked before any read or cook work)"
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
/// codec is an owner decision explicitly deferred).
///
/// REFUSES typed when: the source extent is outside the cook's
/// admissible domain; an identity field carries a line break (the
/// manifest is line-oriented — a multiline value could inject or
/// shadow a row); the identity's source digest does not describe
/// the actual RGBA8 base (a stale, placeholder or conflicting
/// provenance row — verified, never trusted); the role plans an
/// artifact whose CHECKED total (computed from the plan's own floor
/// arithmetic BEFORE any chain is generated — the E2 law: one
/// checked size calculation before costly work) exceeds
/// [`COOK_ARTIFACT_MAX_BYTES`]; the source's own declaration is
/// incorrect (a texel size off the RGBA8 format, or a base whose
/// length disagrees with its extent); the manifest would exceed
/// [`COOK_MANIFEST_MAX_BYTES`]; or the generator's own
/// tight-packing refusal fires.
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
    // The identity's fields are one line each: a line break could
    // inject a forged manifest row ahead of a real one (the E2
    // multiline control).
    for (field, value) in [("name", &identity.name), ("license", &identity.license)] {
        if value.contains('\n') || value.contains('\r') {
            return Err(CookError::Malformed(format!(
                "the identity's {field} carries a line break (the manifest is \
                  line-oriented — every value must be one line)"
            )));
        }
    }
    // THE PROVENANCE ROW MUST DESCRIBE THE COOKED BYTES (the
    // overnight handoff's case b: a stale all-zero source digest
    // cooked clean at the base — the manifest's source-sha256 row is
    // a claim about the actual RGBA8 base, and the authoring
    // boundary VERIFIES it, never publishes an unverifiable row).
    let actual_source_digest = engine_core::sha256::digest(&source.bytes);
    if identity.source_sha256 != actual_source_digest {
        return Err(CookError::Malformed(format!(
            "the identity's source-sha256 is {} but the source base hashes to {} \
              (provenance must describe the cooked bytes — a stale, placeholder or \
              conflicting digest refuses at the authoring boundary)",
            hex(&identity.source_sha256[..4]),
            hex(&actual_source_digest[..4])
        )));
    }
    // ONE CHECKED SIZE CALCULATION BEFORE ANY COSTLY WORK: the
    // artifact's exact total, from the plan's own floor arithmetic
    // (the same table the loader validates against) — an over-budget
    // cook refuses HERE, before the chain is generated, naming the
    // exact predicted artifact size (the E2 budget law: the same cap
    // at every entry point).
    let mut payload_budget = 0_u64;
    for level in 0..plan.mip_levels {
        let level_width = u64::from((width >> level).max(1));
        let level_height = u64::from((height >> level).max(1));
        let packed = level_width
            .checked_mul(level_height)
            .and_then(|texels| texels.checked_mul(4))
            .ok_or_else(|| {
                CookError::Malformed(format!("level {level}'s packed size overflows"))
            })?;
        payload_budget = payload_budget
            .checked_add(packed)
            .ok_or_else(|| CookError::Malformed("the payload budget overflows".into()))?;
    }
    let total = COOK_HEADER_BYTES
        .checked_add(
            COOK_LEVEL_ROW_BYTES
                .checked_mul(u64::from(plan.mip_levels))
                .ok_or_else(|| {
                    CookError::Malformed("the level count overflows the table size".into())
                })?,
        )
        .and_then(|sum| sum.checked_add(payload_budget))
        .ok_or_else(|| CookError::Malformed("the artifact's total size overflows".into()))?;
    if total > COOK_ARTIFACT_MAX_BYTES {
        return Err(CookError::OverBudget {
            len: total,
            max: COOK_ARTIFACT_MAX_BYTES,
        });
    }
    // The source's own declaration must be correct (the E2
    // incorrect-source rejections): the cook format is RGBA8, and the
    // base must tightly pack its extent — a 2 B/texel declaration
    // travels nowhere and must refuse here, not cook an artifact
    // that silently states 4.
    if source.extent.bytes_per_texel != 4 {
        return Err(CookError::Malformed(format!(
            "the source declares {} B/texel but the cook's format is RGBA8 \
              (4 B/texel — the artifact states the format, so the source must)",
            source.extent.bytes_per_texel
        )));
    }
    let tightly_packed = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|texels| texels.checked_mul(4))
        .ok_or_else(|| CookError::Malformed("the source's packed size overflows".into()))?;
    if source.bytes.len() as u64 != tightly_packed {
        return Err(CookError::Malformed(format!(
            "the source's base is {} B but {width}×{height} RGBA8 tightly packs \
              {tightly_packed} B",
            source.bytes.len()
        )));
    }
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
    // The budget's honesty check: the packed payload MUST equal the
    // pre-computed budget (the plan's floor arithmetic and the
    // generator's agree by construction — a divergence is an internal
    // fault that refuses, never a silent size change).
    if payload_len != payload_budget {
        return Err(CookError::Malformed(format!(
            "the generator packed {payload_len} B but the plan's floor arithmetic \
              predicts {payload_budget} B"
        )));
    }
    // THE V2 DIGEST: SHA-256 over the artifact's canonical bytes with
    // the digest row excluded — the header's first 40 bytes (magic,
    // version, role, reserved, extent, levels, texel size,
    // payload_len) ‖ the level table ‖ the payload. Metadata AND
    // bytes are bound to the digest (v1 hashed the payload alone,
    // which let a doctored role, extent or level row ride a foreign
    // digest).
    let mut hasher = engine_core::sha256::Sha256::new();
    hasher.update(&COOK_MAGIC);
    hasher.update(&COOK_VERSION.to_le_bytes());
    hasher.update(&[role_discriminant(source.role), 0, 0, 0]);
    hasher.update(&width.to_le_bytes());
    hasher.update(&height.to_le_bytes());
    hasher.update(&(level_count as u32).to_le_bytes());
    hasher.update(&4_u32.to_le_bytes());
    hasher.update(&payload_len.to_le_bytes());
    for (level_width, level_height, offset, length) in rows.iter() {
        hasher.update(&level_width.to_le_bytes());
        hasher.update(&level_height.to_le_bytes());
        hasher.update(&offset.to_le_bytes());
        hasher.update(&length.to_le_bytes());
    }
    hasher.update(&payload);
    let digest = hasher.finish();
    // The artifact: header ‖ digest ‖ level table ‖ payload.
    let mut artifact = Vec::with_capacity(total as usize);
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
    // THE MANIFEST CEILING (the overnight handoff's case b, the
    // bound half): the writer refuses an identity whose manifest
    // would exceed [`COOK_MANIFEST_MAX_BYTES`] — the same ceiling
    // the parser enforces, so the writer can never emit a manifest
    // the authoring read would refuse (the budget law's shape).
    if manifest.len() > COOK_MANIFEST_MAX_BYTES {
        return Err(CookError::Malformed(format!(
            "the manifest is {} B but the manifest ceiling is {} B (bounded \
              authoring — shorten the name or license)",
            manifest.len(),
            COOK_MANIFEST_MAX_BYTES
        )));
    }
    Ok(CookedAsset {
        artifact,
        manifest,
        digest,
    })
}

/// Writes the artifact file (exactly the cooked bytes; returns the
/// bytes written). Authoring-side: nothing in the runtime reads this
/// except [`load_cooked_artifact`].
///
/// REVALIDATES AT PUBLICATION, BEFORE TOUCHING THE DESTINATION (the
/// overnight handoff's case a): the cooked asset's public byte
/// vector is mutable, and a mutated one — resized over the ceiling,
/// truncated, doctored, or a foreign artifact under this asset's
/// identity — refuses with the readers' OWN typed error, so a
/// refused publication never displaces a good destination file with
/// bytes the runtime would reject (the SAME validation the loaders
/// run, through the shared validation core — the writer publishes
/// only what the readers accept).
pub fn write_cooked_artifact(
    path: &std::path::Path,
    cooked: &CookedAsset,
) -> Result<u64, CookError> {
    validate_cooked_artifact(&cooked.artifact, Some(cooked.digest))?;
    std::fs::write(path, &cooked.artifact)
        .map_err(|error| CookError::Io(format!("write {}: {error}", path.display())))?;
    Ok(cooked.artifact.len() as u64)
}

/// Writes the manifest file (authoring-side bookkeeping; the runtime
/// never reads it — the identity digest travels through the caller's
/// content registry).
///
/// REVALIDATES AT PUBLICATION, BEFORE TOUCHING THE DESTINATION (the
/// SAME law [`write_cooked_artifact`] carries — the desktop review's
/// direct-writer finding: an unvalidated write displaced a good
/// destination with a manifest the authoring read would refuse, and a
/// 4,443-B manifest "succeeded" past the 4,096-B contract): the whole
/// cooked triple — manifest bound, closed shape, all nine fields, the
/// field VALUES' agreement with the artifact, the hardened artifact
/// structure, and the public digest contract — is validated through
/// the shared [`validate_cooked_pair`] core, so a refused manifest
/// write never displaces the bytes already at the path.
pub fn write_cooked_manifest(
    path: &std::path::Path,
    cooked: &CookedAsset,
) -> Result<(), CookError> {
    validate_cooked_pair(&cooked.manifest, &cooked.artifact, Some(cooked.digest))?;
    std::fs::write(path, &cooked.manifest)
        .map_err(|error| CookError::Io(format!("write {}: {error}", path.display())))
}

/// Parses the manifest's `artifact-sha256` row — the AUTHORING-side
/// read that hands the runtime its identity check (the value the
/// caller then passes to [`load_cooked_artifact`]). The runtime
/// artifact itself carries no provenance; this helper reads only the
/// one row the identity contract needs — but it validates the
/// WHOLE manifest's shape to do so, because a parser that silently
/// skips doctored rows cannot be trusted to have read the real one:
///
/// - the manifest's byte length is at most [`COOK_MANIFEST_MAX_BYTES`]
///   (bounded reads and parsing — the check precedes every row);
/// - the first row is the exact header `postrust-cook-manifest v1`;
/// - every row is a `key: value` line with a key from the writer's
///   fixed table (a closed row set — unknown keys and non-row lines
///   are ambiguous content and refuse);
/// - no key appears twice (a duplicate or forged row — never guess
///   which is real; the overnight handoff's case b: a doctored
///   extent row riding a duplicate license row passed the old
///   single-row parser);
/// - the `artifact-sha256` row is present, exactly once, and its
///   value is 64 hex chars.
pub fn manifest_artifact_digest(manifest: &str) -> Result<[u8; 32], CookError> {
    // THE BOUND FIRST (bounded reads and parsing — a padded or
    // bloated manifest refuses before any row work).
    if manifest.len() > COOK_MANIFEST_MAX_BYTES {
        return Err(CookError::Malformed(format!(
            "the manifest is {} B but the manifest ceiling is {} B (bounded \
              reads — the manifest refuses before any row is parsed)",
            manifest.len(),
            COOK_MANIFEST_MAX_BYTES
        )));
    }
    const HEADER: &str = "postrust-cook-manifest v1";
    let mut lines = manifest.lines();
    let Some(header) = lines.next() else {
        return Err(CookError::Malformed("the manifest is empty".into()));
    };
    if header != HEADER {
        return Err(CookError::Malformed(format!(
            "the manifest's first row is '{header}' but the contract's header is \
              '{HEADER}'"
        )));
    }
    let mut digest_row: Option<&str> = None;
    let mut seen: [bool; 9] = [false; 9];
    const KEYS: [&str; 9] = [
        "name",
        "license",
        "source-sha256",
        "cook-version",
        "role",
        "extent",
        "levels",
        "artifact-bytes",
        "artifact-sha256",
    ];
    for line in lines {
        let Some((key, value)) = line.split_once(": ") else {
            return Err(CookError::Malformed(format!(
                "the row '{line}' is not a 'key: value' row (the manifest is a \
                  closed row set — ambiguous content refuses)"
            )));
        };
        let Some(index) = KEYS.iter().position(|known| *known == key) else {
            return Err(CookError::Malformed(format!(
                "the row key '{key}' is not in the manifest's table (a closed row \
                  set — unknown content refuses)"
            )));
        };
        if seen[index] {
            return Err(CookError::Malformed(format!(
                "the manifest carries more than one {key} row (a duplicate or \
                  forged row — refuse, never guess which is real)"
            )));
        }
        seen[index] = true;
        if key == "artifact-sha256" {
            digest_row = Some(value);
        }
    }
    let Some(value) = digest_row else {
        return Err(CookError::Malformed(
            "the manifest carries no artifact-sha256 row".into(),
        ));
    };
    parse_hex_32(value)
}

/// Parses the manifest's `source-sha256` row — the authoring-side
/// provenance CLAIM (a SHA-256 over the SOURCE RGBA8 base the cook
/// consumed). The same bounded, CLOSED contract
/// [`manifest_artifact_digest`] carries (the bound first, the header
/// row, the closed one-row-per-key table, no duplicates, every row
/// one line); a manifest without the row refuses.
pub fn manifest_source_digest(manifest: &str) -> Result<[u8; 32], CookError> {
    // THE BOUND FIRST (bounded reads and parsing — a padded or
    // bloated manifest refuses before any row work).
    if manifest.len() > COOK_MANIFEST_MAX_BYTES {
        return Err(CookError::Malformed(format!(
            "the manifest is {} B but the manifest ceiling is {} B (bounded \
              reads — the manifest refuses before any row is parsed)",
            manifest.len(),
            COOK_MANIFEST_MAX_BYTES
        )));
    }
    const HEADER: &str = "postrust-cook-manifest v1";
    let mut lines = manifest.lines();
    let Some(header) = lines.next() else {
        return Err(CookError::Malformed("the manifest is empty".into()));
    };
    if header != HEADER {
        return Err(CookError::Malformed(format!(
            "the manifest's first row is '{header}' but the contract's header is \
              '{HEADER}'"
        )));
    }
    let mut source_row: Option<&str> = None;
    let mut seen: [bool; 9] = [false; 9];
    const KEYS: [&str; 9] = [
        "name",
        "license",
        "source-sha256",
        "cook-version",
        "role",
        "extent",
        "levels",
        "artifact-bytes",
        "artifact-sha256",
    ];
    for line in lines {
        let Some((key, value)) = line.split_once(": ") else {
            return Err(CookError::Malformed(format!(
                "the row '{line}' is not a 'key: value' row (the manifest is a \
                  closed row set — ambiguous content refuses)"
            )));
        };
        let Some(index) = KEYS.iter().position(|known| *known == key) else {
            return Err(CookError::Malformed(format!(
                "the row key '{key}' is not in the manifest's table (a closed row \
                  set — unknown content refuses)"
            )));
        };
        if seen[index] {
            return Err(CookError::Malformed(format!(
                "the manifest carries more than one {key} row (a duplicate or \
                  forged row — refuse, never guess which is real)"
            )));
        }
        seen[index] = true;
        if key == "source-sha256" {
            source_row = Some(value);
        }
    }
    let Some(value) = source_row else {
        return Err(CookError::Malformed(
            "the manifest carries no source-sha256 row".into(),
        ));
    };
    parse_hex_32(value)
}

/// Validates that a cook manifest carries ALL NINE defined fields
/// (the A1 "complete defined fields" law). The closed-table parser
/// ([`manifest_artifact_digest`]) already refuses unknown keys,
/// duplicates and a missing `artifact-sha256` row; this function
/// additionally requires every other defined field to be present —
/// a DIGEST-ONLY manifest (header + `artifact-sha256` alone) refuses
/// typed here, before any downstream consumer trusts the pair.
pub fn validate_cook_manifest_fields(manifest: &str) -> Result<(), CookError> {
    const REQUIRED: [&str; 9] = [
        "name",
        "license",
        "source-sha256",
        "cook-version",
        "role",
        "extent",
        "levels",
        "artifact-bytes",
        "artifact-sha256",
    ];
    let mut seen = [false; 9];
    // The bound is already enforced by `manifest_artifact_digest`
    // (which this caller runs first); re-checking here is free and
    // keeps this function self-contained for any future caller.
    if manifest.len() > COOK_MANIFEST_MAX_BYTES {
        return Err(CookError::Malformed(format!(
            "the manifest is {} B but the manifest ceiling is {} B",
            manifest.len(),
            COOK_MANIFEST_MAX_BYTES
        )));
    }
    for line in manifest.lines() {
        let Some((key, _)) = line.split_once(": ") else {
            continue; // the closed-table parser refuses non-rows; skip here
        };
        if let Some(index) = REQUIRED.iter().position(|known| *known == key) {
            seen[index] = true;
        }
    }
    for (index, key) in REQUIRED.iter().enumerate() {
        if !seen[index] {
            return Err(CookError::Malformed(format!(
                "the manifest carries no '{key}' field (all nine defined fields are \
                 required — a digest-only or partial manifest refuses)"
            )));
        }
    }
    Ok(())
}

/// Cross-checks the manifest's `extent` field against the artifact's
/// header extent (the A1 "consistent dimensions" law). A 65×65
/// artifact whose manifest declares 2×1 refuses typed here — the
/// manifest and the artifact must agree on the base extent before
/// publication.
pub fn validate_manifest_extent(manifest: &str, artifact: &[u8]) -> Result<(), CookError> {
    // The artifact's header: width at bytes 16..20, height at
    // 20..24 (little-endian u32). The header is at least 72 bytes
    // for any admissible artifact; shorter artifacts have already
    // been refused by the minimum-size check upstream.
    if artifact.len() < 24 {
        return Ok(()); // too short for extent — the structural checks refuse
    }
    let artifact_width = u32::from_le_bytes(artifact[16..20].try_into().expect("4 bytes"));
    let artifact_height = u32::from_le_bytes(artifact[20..24].try_into().expect("4 bytes"));
    // Parse the manifest's extent row: "extent: WxH".
    for line in manifest.lines() {
        if let Some(value) = line.strip_prefix("extent: ") {
            let Some((w_str, h_str)) = value.split_once('x') else {
                return Err(CookError::Malformed(format!(
                    "the manifest's extent row '{value}' is not 'WxH'"
                )));
            };
            let manifest_width: u32 = w_str.parse().map_err(|_| {
                CookError::Malformed(format!(
                    "the manifest's extent width '{w_str}' is not a number"
                ))
            })?;
            let manifest_height: u32 = h_str.parse().map_err(|_| {
                CookError::Malformed(format!(
                    "the manifest's extent height '{h_str}' is not a number"
                ))
            })?;
            if manifest_width != artifact_width || manifest_height != artifact_height {
                return Err(CookError::Malformed(format!(
                    "the manifest declares extent {manifest_width}x{manifest_height} but the \
                     artifact's header carries {artifact_width}x{artifact_height} (the \
                     dimensions must agree — a 65x65 artifact declared 2x1 refuses)"
                )));
            }
            return Ok(());
        }
    }
    // No extent row found — the complete-fields check (which runs
    // first) already refused this; reachability is a defensive
    // guarantee, not a live path.
    Err(CookError::Malformed(
        "the manifest carries no extent row".into(),
    ))
}

/// THE MANIFEST'S FIELD VALUES (the desktop review's "five wrong
/// values" class — the closed-table parser checked the manifest's
/// SHAPE and the extent validator checked ONE row's agreement, while
/// `cook-version: 99`, `role: PixelArt` under a foreign role
/// discriminant, `levels: 999`, `artifact-bytes: 1` and a stale,
/// placeholder all-zero `source-sha256` row each sailed past typed
/// registration). This validator checks every value law the pair's
/// contract states, against the artifact's own header facts (the same
/// offsets the hardened reader reads — never a second opinion of the
/// header, the header IS the input):
///
/// - `cook-version` names [`COOK_VERSION`] exactly (the manifest's
///   version row and the artifact's version field are one contract);
/// - `role` names the artifact's header role exactly (the discriminant
///   is the runtime's own table — a manifest claiming `PixelArt` under
///   a `WorldMaterial` discriminant refuses);
/// - `levels` names the artifact's header level count AND the plan's
///   own depth for that role and extent (the reader's single source —
///   `999` on a 7-level chain refuses twice over);
/// - `artifact-bytes` names the artifact's actual byte length (a
///   `1` under a full artifact refuses);
/// - `source-sha256` is 64 hex characters AND is never the all-zero
///   digest (the authoring boundary verifies the row against the
///   actual RGBA8 base — [`cook_asset`] refuses a stale, placeholder
///   or conflicting provenance there; the all-zero row is that
///   placeholder class's signature, and this seam refuses it too,
///   because the envelope is the pair's whole payload and a zero
///   digest names no source at all);
/// - `extent` agrees with the header ([`validate_manifest_extent`] —
///   the existing cross-check, re-run here so this function is
///   self-contained).
///
/// The row's VALUE-BASE agreement (the source digest against the
/// source bytes) is unverifiable at this seam — the base travels
/// nowhere inside the envelope; [`cook_asset`] verified it at the
/// authoring boundary, and the specification records that division.
pub fn validate_cook_manifest_values(manifest: &str, artifact: &[u8]) -> Result<(), CookError> {
    // The header facts the rows must agree with (defensive: the
    // minimum-size law refuses shorter artifacts upstream, and the
    // hardened reader re-checks every field — here the reads are the
    // SAME offsets, bounded by the slice).
    if artifact.len() < 28 {
        return Err(CookError::Malformed(format!(
            "the artifact is {} B — too short for the header facts \
              (version, role, extent, levels) the manifest's rows name",
            artifact.len()
        )));
    }
    let read_u32 = |offset: usize| -> u32 {
        u32::from_le_bytes(artifact[offset..offset + 4].try_into().expect("4 bytes"))
    };
    let header_version = read_u32(8);
    let role = role_from_discriminant(artifact[12])?;
    let width = read_u32(16);
    let height = read_u32(20);
    let header_levels = read_u32(24);
    for line in manifest.lines() {
        let Some((key, value)) = line.split_once(": ") else {
            continue; // the closed-shape parser refuses non-rows; skip here
        };
        match key {
            "cook-version" => {
                let stated: u32 = value.parse().map_err(|_| {
                    CookError::Malformed(format!(
                        "the manifest's cook-version row '{}' is not a number",
                        value
                    ))
                })?;
                if stated != COOK_VERSION || stated != header_version {
                    return Err(CookError::Malformed(format!(
                        "the manifest's cook-version row states {stated} but this build's \
                          cook format is {COOK_VERSION} and the artifact's header carries \
                          {header_version} (one contract — the rows and the header state \
                          the SAME version, never three)"
                    )));
                }
            }
            "role" => {
                if value != role_name(role) {
                    return Err(CookError::Malformed(format!(
                        "the manifest's role row states '{value}' but the artifact's header \
                          carries role '{}' (the discriminant is the runtime's own table — \
                          the row and the header name ONE role, never two)",
                        role_name(role)
                    )));
                }
            }
            "levels" => {
                let stated: u32 = value.parse().map_err(|_| {
                    CookError::Malformed(format!(
                        "the manifest's levels row '{}' is not a number",
                        value
                    ))
                })?;
                if stated != header_levels {
                    return Err(CookError::Malformed(format!(
                        "the manifest's levels row states {stated} but the artifact's \
                          header carries {header_levels} levels"
                    )));
                }
                let plan = plan_texture_upload(role, (width, height));
                if stated != plan.mip_levels {
                    return Err(CookError::Malformed(format!(
                        "the pair declares {stated} levels but the role {} plans {} for \
                          {width}×{height} (the planner is the single source of the chain \
                          depth — a stale or fabricated count refuses)",
                        role_name(role),
                        plan.mip_levels
                    )));
                }
            }
            "artifact-bytes" => {
                let stated: u64 = value.parse().map_err(|_| {
                    CookError::Malformed(format!(
                        "the manifest's artifact-bytes row '{}' is not a number",
                        value
                    ))
                })?;
                if stated != artifact.len() as u64 {
                    return Err(CookError::Malformed(format!(
                        "the manifest's artifact-bytes row states {stated} B but the \
                          artifact carries {} B (a row that contradicts the payload it \
                          names refuses)",
                        artifact.len()
                    )));
                }
            }
            "source-sha256" => {
                let stated = parse_hex_32(value)?;
                if stated == [0_u8; 32] {
                    return Err(CookError::Malformed(
                        "the manifest's source-sha256 row is the all-zero digest (the \
                          authoring boundary verified provenance against the actual RGBA8 \
                          base and refuses stale, placeholder or conflicting digests — a \
                          zero digest names no source; the pair refuses here as well)"
                            .into(),
                    ));
                }
            }
            // "name" and "license" carry no value law (the closed
            // shape already made every row one line with a known
            // key); "extent" is the existing cross-check, re-run
            // below so this function is self-contained; unknown keys
            // never reach here (the shape parser refuses them).
            _ => {}
        }
    }
    validate_manifest_extent(manifest, artifact)
}

/// THE SOURCE-CLAIM LAW (the desktop review's digest-swap finding):
/// the manifest's `source-sha256` row claims the authored SOURCE
/// base, and the artifact's RGBA8 LEVEL ZERO preserves that base
/// EXACTLY at every role (the generator's own base passthrough —
/// `level zero == the source bytes`, witnessed at every role and
/// shape). The publication seams therefore CAN re-derive the claim:
/// the row must equal SHA-256 over the artifact's level-zero bytes.
/// A swapped, stale or foreign NONZERO digest — the desk's case: a
/// real digest of a DIFFERENT source — refuses here (the all-zero
/// placeholder class stays refused earlier, at the values law).
///
/// WHAT THIS PROVES: the claimed pixel content is CONSISTENT with
/// the stored pixels. WHAT IT CANNOT PROVE: the author, the license
/// or the source's real identity — a consistent claim can still be
/// somebody else's true digest of other content (authentication of
/// provenance is an owner decision, never this law's claim).
///
/// `level_zero` is the CALLER's own bytes, BORROWED (the validated
/// slice, or the load's already-materialized base): no copy, no
/// whole-artifact re-read — ONE hash pass over the level-zero span.
pub fn validate_source_claim(manifest: &str, level_zero: &[u8]) -> Result<(), CookError> {
    let claimed = manifest_source_digest(manifest)?;
    let actual = engine_core::sha256::digest(level_zero);
    if claimed != actual {
        return Err(CookError::Malformed(format!(
            "the manifest's source-sha256 row {} does not describe the pixel \
              content it names (the artifact's RGBA8 level zero — {} B — hashes \
                to {}): the source claim is inconsistent with the stored pixels; \
                this law verifies content consistency, it cannot certify the \
                 author, the license or the source's real identity",
            hex(&claimed[..4]),
            level_zero.len(),
            hex(&actual[..4])
        )));
    }
    Ok(())
}

/// THE KIND-2 PUBLICATION KITCHEN — ONE agreement law for every seam
/// that touches a manifest/artifact pair (the desktop review's core
/// defect: the typed registration path, the generic store's envelope
/// claim, the attach commit and the direct writers each ran a
/// DIFFERENT subset of the checks, and the divergences let unusable
/// kind-2 references commit). The validate-only seams run exactly
/// this function; the read seam runs its text law and folds the
/// structure pass into the load it owes anyway (below). The law:
///
/// 1. the manifest's bound + closed shape + `artifact-sha256` row
///    ([`manifest_artifact_digest`] — the bounded, duplicate-free,
///    closed-table parse);
/// 2. all nine fields present ([`validate_cook_manifest_fields`]);
/// 3. every row's VALUE agreement with the artifact
///    ([`validate_cook_manifest_values`] — version, role, levels,
///    byte count, provenance row class, extent);
/// 4. the hardened artifact structure + its identity against the
///    manifest's row (`validate_cooked_artifact` — the reader's own
///    core: magic, version, reserved, extent domain, texel size, level
///    table, totals, the recomputed v2 digest — with NO chain
///    materialization, so the validation seams carry ZERO copies);
/// 5. the SOURCE-CLAIM law ([`validate_source_claim`]): the
///    provenance row re-derived against the artifact's RGBA8 LEVEL
///    ZERO — the validated slice the structure pass just bounded
///    (borrowed; one hash pass over the level-zero span; content
///    consistency only, never an author/license certification);
/// 6. the PUBLIC digest contract when the caller holds the cooked
///    pair ([`CookedAsset`]`::digest` — documented as equal to the
///    embedded digest and the manifest's row; a divergent public
///    field refuses, because the direct writers publish an asset whose
///    stated identity must be the bytes' identity — the struct-digest
///    divergence the desktop review reproduced).
///
/// Returns the pair's identity digest (the manifest's row — the value
/// the consumers hand the runtime loaders). ZERO full-artifact copies
/// across the whole gate: every check borrows (the manifest is ≤ 4 KiB,
/// the artifact slice is the caller's own buffer).
///
/// THE READ SEAM RUNS THE SAME TEXT LAW + THE LOAD'S OWN STRUCTURE
/// PASS: `read_cooked_texture` validates fields + values (this
/// function's steps 1–3) and then loads through the hardened reader —
/// the artifact structure is validated EXACTLY ONCE there (a second
/// structural pass on the read path would hash the bytes twice for a
/// check already owed); the validate-only seams (registration, attach
/// commit, the direct writers) run THIS function whole, because they
/// have no load to fold the structure pass into.
pub fn validate_cooked_pair(
    manifest: &str,
    artifact: &[u8],
    public_digest: Option<[u8; 32]>,
) -> Result<[u8; 32], CookError> {
    let expected = manifest_artifact_digest(manifest)?;
    validate_cook_manifest_fields(manifest)?;
    validate_cook_manifest_values(manifest, artifact)?;
    let validated = validate_cooked_artifact(artifact, Some(expected))?;
    // THE SOURCE-CLAIM LAW (step 5): the structure pass just bounded
    // every level row — the level-zero slice is taken from the
    // CALLER's OWN artifact buffer (borrowed; the floor rule pins it
    // to the base extent, its contiguous offsets and lengths bounded
    // in-bounds), ONE hash pass over the span, no copy and no second
    // whole-artifact traversal (the v2 digest pass above stands
    // alone; the claim hashes a DIFFERENT domain).
    let (_, _, level_zero_offset, level_zero_length) = validated.levels[0];
    let level_zero = &artifact[validated.payload_start + level_zero_offset as usize
        ..validated.payload_start + level_zero_offset as usize + level_zero_length as usize];
    validate_source_claim(manifest, level_zero)?;
    if let Some(public) = public_digest
        && public != expected
    {
        return Err(CookError::Malformed(format!(
            "the cooked pair's public digest {} diverges from the artifact's embedded \
              digest and the manifest's row {} (the public field documents the artifact's \
              identity — one value, three statements; a divergence refuses)",
            hex(&public[..4]),
            hex(&expected[..4])
        )));
    }
    Ok(expected)
}

// ───────────────────────── the load (runtime side) ─────────────────────────

/// Loads one cooked artifact from a REAL file through the bounded,
/// fail-closed, device-free validation (see the module doc's law —
/// the SAME 64 MiB ceiling the writer and the in-memory loader
/// enforce):
///
/// 1. ONE opened handle; the metadata's length refuses above
///    [`COOK_ARTIFACT_MAX_BYTES`] BEFORE any read (the fast typed
///    refusal);
/// 2. the read itself is CAPPED at ceiling+1 bytes (a file that grew
///    between the metadata check and the read still cannot force an
///    unbounded allocation — the +1 detects it and refuses);
/// 3. every structural contract validates (magic, version, extent
///    domain, the canonical reserved row, the plan's own level
///    depth, the floor-rule extents, the tightly packed lengths, the
///    contiguous in-bounds offsets, the exact total, the recomputed
///    v2 digest over the canonical metadata + level table +
///    payload);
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
    load_cooked_artifact_bytes(&bytes, expected_digest).map(|mut loaded| {
        loaded.artifact_bytes = len;
        loaded
    })
}

/// THE VALIDATION CORE — every structural, bounds, budget and
/// identity contract, over a SLICE, with NO chain materialization
/// (nothing is built until every check passes). This is the SAME
/// law at both seams: the loaders validate through it, and
/// [`write_cooked_artifact`] revalidates through it at publication —
/// the writer cannot emit a byte vector the readers would refuse
/// (the overnight handoff's case a: the public vector is mutable,
/// and a mutated one must refuse BEFORE the destination is
/// touched). The artifact's total length is the slice's length
/// EXACTLY (no trailing bytes), and the SAME 64 MiB ceiling the
/// cook and the file loader enforce refuses FIRST, before any
/// validation (the E2 budget law — v1's memory loader accepted a
/// 67,108,960 B artifact the file loader refused).
fn validate_cooked_artifact(
    artifact: &[u8],
    expected_digest: Option<[u8; 32]>,
) -> Result<ValidatedCooked, CookError> {
    let malformed = |detail: String| Err(CookError::Malformed(detail));
    let len = artifact.len() as u64;
    // THE SAME CEILING AS THE COOK AND THE FILE LOADER, FIRST (the
    // E2 budget law: v1's memory loader had no cap, accepting a
    // 67,108,960 B artifact the file loader refused at 67,108,864 —
    // the budget divergence closed; the PUBLICATION seam enforces
    // the same cap, so a vector resized over the ceiling refuses at
    // the write before the destination is touched).
    if len > COOK_ARTIFACT_MAX_BYTES {
        return Err(CookError::OverBudget {
            len,
            max: COOK_ARTIFACT_MAX_BYTES,
        });
    }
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
             (the 72 B header + a 24 B level row + the 4 B RGBA8 texel floor — a \
               payloadless artifact is never admissible)",
            COOK_HEADER_BYTES + COOK_LEVEL_ROW_BYTES + 4
        ));
    }
    if artifact[..8] != COOK_MAGIC {
        return malformed("the magic is not PRCOOK02".into());
    }
    let version = read_u32(artifact, 8)?;
    if version != COOK_VERSION {
        return malformed(format!(
            "the artifact's version is {version} but this loader accepts {COOK_VERSION}"
        ));
    }
    let role = role_from_discriminant(artifact[12])?;
    // The reserved row is CANONICAL zero (the E2 control: unwritten
    // contract space a future revision must be able to rely on —
    // nonzero refuses typed; the bytes are also covered by the v2
    // digest).
    if artifact[13..16] != [0, 0, 0] {
        return malformed(
            "the artifact's reserved bytes are not zero (the row is canonical — \
              nonzero is noncanonical)"
                .into(),
        );
    }
    let width = read_u32(artifact, 16)?;
    let height = read_u32(artifact, 20)?;
    if width == 0 || height == 0 || width > COOK_MAX_EXTENT || height > COOK_MAX_EXTENT {
        return malformed(format!(
            "the extent {width}×{height} is outside the admissible domain \
             (1..={COOK_MAX_EXTENT} per axis)"
        ));
    }
    let levels = read_u32(artifact, 24)?;
    let texel_bytes = read_u32(artifact, 28)?;
    if texel_bytes != 4 {
        return malformed(format!(
            "the artifact's texel size is {texel_bytes} B but the cook format is RGBA8 \
             (4 B/texel — any codec is an owner decision, none exists here)"
        ));
    }
    if levels == 0 {
        return malformed("the artifact declares zero levels".into());
    }
    let payload_len = read_u64(artifact, 32)?;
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
    let mut level_rows = Vec::with_capacity(levels as usize);
    let mut expected_offset = 0_u64;
    for level in 0..levels {
        let row = (COOK_HEADER_BYTES + COOK_LEVEL_ROW_BYTES * u64::from(level)) as usize;
        let level_width = read_u32(artifact, row)?;
        let level_height = read_u32(artifact, row + 4)?;
        let level_offset = read_u64(artifact, row + 8)?;
        let level_length = read_u64(artifact, row + 16)?;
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
        level_rows.push((floor_width, floor_height, level_offset, level_length));
    }
    if expected_offset != payload_len {
        return malformed(format!(
            "the levels pack {expected_offset} B but the header declares \
             {payload_len} B of payload"
        ));
    }
    let payload_start = (COOK_HEADER_BYTES + table_bytes) as usize;
    if artifact
        .get(payload_start..payload_start + payload_len as usize)
        .is_none()
    {
        return malformed("the payload rows run past the artifact's end".into());
    }
    // THE V2 DIGEST: the recomputed SHA-256 over the artifact's
    // canonical bytes with the digest row excluded — header[0..40] ‖
    // level table ‖ payload — equals the embedded value. Metadata
    // AND bytes are bound (v1 hashed the payload alone, which let a
    // doctored role, extent, reserved row or level row ride a
    // foreign digest): a stale, corrupted or METADATA-DOCTORED
    // artifact refuses, never renders wrong.
    let mut hasher = engine_core::sha256::Sha256::new();
    hasher.update(&artifact[..40]);
    hasher.update(&artifact[72..]);
    let computed = hasher.finish();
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
    Ok(ValidatedCooked {
        role,
        width,
        height,
        plan,
        levels: level_rows,
        payload_start,
        digest: embedded,
    })
}

/// The validated facts both the loaders and the publication seam
/// consume (see [`validate_cooked_artifact`] — the shared core that
/// keeps the read and write laws identical by construction).
struct ValidatedCooked {
    role: TextureRole,
    width: u32,
    height: u32,
    /// The plan the artifact validated against (the runtime's own
    /// table — the single source of the chain depth).
    plan: TextureUploadPlan,
    /// One row per level in chain order: (width, height, offset,
    /// length) — the validated level table.
    levels: Vec<(u32, u32, u64, u64)>,
    /// Where the payload starts inside the artifact.
    payload_start: usize,
    /// The artifact's content digest (== the embedded row).
    digest: [u8; 32],
}

/// The in-memory load: the shared bounded validation over bytes the
/// caller already holds (the file loader's core — the batteries
/// doctor bytes through this seam), then the runtime-ready asset.
/// Takes a SLICE (zero-copy): the caller's buffer is borrowed, never
/// consumed or re-allocated (the A2 memory bound).
pub fn load_cooked_artifact_bytes(
    artifact: &[u8],
    expected_digest: Option<[u8; 32]>,
) -> Result<LoadedCookedTexture, CookError> {
    let validated = validate_cooked_artifact(artifact, expected_digest)?;
    // The runtime-ready asset: the base level's bytes at the typed
    // extent under the role; the pre-cooked chain — the FULL chain,
    // base level at index 0 exactly as [`generate_mip_chain`]
    // returns it (the corner attach's upload seam consumes that
    // shape) — exactly when the artifact is chain-bearing (a
    // single-level artifact loads to the grandfathered
    // `cooked: None` shape).
    let payload = &artifact[validated.payload_start..];
    let mut chain = Vec::with_capacity(validated.levels.len());
    let level_count = validated.levels.len();
    for (level_width, level_height, offset, length) in validated.levels {
        let offset = offset as usize;
        let length = length as usize;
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
    let cooked = (level_count > 1).then_some(chain);
    Ok(LoadedCookedTexture {
        asset: TextureAsset {
            bytes,
            extent: TextureExtent {
                width: validated.width,
                height: validated.height,
                bytes_per_texel: 4,
            },
            role: validated.role,
            cooked,
        },
        plan: validated.plan,
        digest: validated.digest,
        artifact_bytes: artifact.len() as u64,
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

    /// The battery's identity fixture — DERIVED from the source's own
    /// bytes (the provenance law this battery pins: the manifest's
    /// source-sha256 row must state the actual base's digest, so the
    /// fixture derives it rather than asserting a constant).
    fn source_identity(source: &TextureAsset) -> SourceIdentity {
        SourceIdentity {
            name: "fixture swatch".into(),
            license: "generated — no acquired content".into(),
            source_sha256: engine_core::sha256::digest(&source.bytes),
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
            let cooked = cook_asset(&source, &source_identity(&source)).expect("the source cooks");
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
        let cooked = cook_asset(&source, &source_identity(&source)).expect("the pixel art cooks");
        let loaded = load_cooked_artifact_bytes(&cooked.artifact, Some(cooked.digest))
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

    /// The battery's shared refusal witness: a doctored artifact
    /// refuses TYPED as `Malformed` with the named cause.
    fn refuses_malformed(artifact: Vec<u8>, needle: &str) {
        let error =
            load_cooked_artifact_bytes(&artifact, None).expect_err("the doctored artifact refuses");
        match &error {
            CookError::Malformed(detail) => assert!(
                detail.contains(needle),
                "the refusal names '{needle}' (got '{detail}')"
            ),
            other => panic!("the refusal is Malformed (got {other})"),
        }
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
        let cooked = cook_asset(&source, &source_identity(&source)).expect("the source cooks");
        // Truncation (one byte short) and trailing bytes (one over).
        let mut truncated = cooked.artifact.clone();
        truncated.pop();
        refuses_malformed(truncated, "the artifact's declared total");
        let mut trailing = cooked.artifact.clone();
        trailing.push(0);
        refuses_malformed(trailing, "the artifact's declared total");
        // A bad magic and a bad version.
        let mut magic = cooked.artifact.clone();
        magic[0] = b'X';
        refuses_malformed(magic, "the magic is not PRCOOK02");
        let mut version = cooked.artifact.clone();
        version[8..12].copy_from_slice(&3_u32.to_le_bytes());
        refuses_malformed(version, "version");
        // An extent outside the admissible domain.
        let mut extent = cooked.artifact.clone();
        extent[16..20].copy_from_slice(&(COOK_MAX_EXTENT + 1).to_le_bytes());
        refuses_malformed(extent, "outside the admissible domain");
        // A texel size off the RGBA8 format.
        let mut texel = cooked.artifact.clone();
        texel[28..32].copy_from_slice(&8_u32.to_le_bytes());
        refuses_malformed(texel, "RGBA8");
        // A level depth off the role's plan: a single-level
        // artifact read under a chain-bearing role (the planner is
        // the single source of the depth — a stale cook refuses).
        let mut pixel_art = source_asset(33, 33);
        pixel_art.role = TextureRole::PixelArt;
        let cooked_single = cook_asset(&pixel_art, &source_identity(&pixel_art))
            .expect("the pixel-art source cooks");
        let mut depth = cooked_single.artifact.clone();
        depth[12] = role_discriminant(TextureRole::WorldMaterial);
        refuses_malformed(depth, "the single source of the chain depth");
        // A floor-rule divergence at level 1.
        let mut floor = cooked.artifact.clone();
        floor[(COOK_HEADER_BYTES + COOK_LEVEL_ROW_BYTES + 4) as usize..][..4]
            .copy_from_slice(&12_u32.to_le_bytes());
        refuses_malformed(floor, "the floor rule");
        // A packed-length lie at level 1.
        let mut length = cooked.artifact.clone();
        length[(COOK_HEADER_BYTES + COOK_LEVEL_ROW_BYTES + 16) as usize..][..8]
            .copy_from_slice(&99_u64.to_le_bytes());
        refuses_malformed(length, "tightly packs");
        // A non-contiguous offset at level 1.
        let mut offset = cooked.artifact.clone();
        offset[(COOK_HEADER_BYTES + COOK_LEVEL_ROW_BYTES + 8) as usize..][..8]
            .copy_from_slice(&4_u64.to_le_bytes());
        refuses_malformed(offset, "contiguous packing");
        // A payload tamper: one byte flipped inside level 2's texels.
        let mut tampered = cooked.artifact.clone();
        let flip = cooked.artifact.len() - 1;
        tampered[flip] ^= 0x01;
        let error =
            load_cooked_artifact_bytes(&tampered, None).expect_err("the tampered artifact refuses");
        assert!(
            matches!(error, CookError::DigestMismatch { .. }),
            "the payload tamper hits the digest (got {error})"
        );
        // A wrong expected identity digest (the manifest/registry
        // check).
        let error = load_cooked_artifact_bytes(&cooked.artifact, Some([9_u8; 32]))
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
    /// differently fails this digest). The pin is the MEASURED v2
    /// cook (the digest domain binds the canonical metadata + level
    /// table + payload); v1's payload-only-domain golden
    /// `18be1ff8fb709edb0beb11ff1a834b7075234aa36a5edaca407105774e6d914a`
    /// is retained here as the superseded value (the FA-23
    /// convention — the format change is versioned; DECISIONS
    /// E2-COOK-HARDENING records the migration policy).
    #[test]
    fn the_artifact_bytes_pin_a_format_level_golden_digest() {
        let source = source_asset(45, 27);
        let cooked = cook_asset(&source, &source_identity(&source)).expect("the source cooks");
        let file_digest = engine_core::sha256::digest(&cooked.artifact);
        let hex: String = file_digest.iter().map(|b| format!("{b:02x}")).collect();
        println!("COOK: the 45×27 artifact's whole-file digest {hex}");
        // PINNED from this pod's measured v2 cook (see the print; a
        // divergence on any platform is a format-level determinism
        // failure).
        assert_eq!(
            hex, "27eee9912b0de1a32b8c7663731702dec474db65d8c19cd87e329ea678360d43",
            "the whole-artifact digest must pin (the format-level cross-platform golden)"
        );
    }

    /// THE AUTHORING-TEXT GOLDEN (the D2-R spec's pre-change golden,
    /// pinned format-level): the 45×27 fixture's ENTIRE manifest text
    /// — all nine rows, the row order, the header, the values' own
    /// forms (the derived source digest, the version, the role name,
    /// the extent, the plan's level count, the artifact's byte length,
    /// the canonical digest) — must be byte-identical on every tree
    /// and platform that cooks it. The D2-R repair is validation-only
    /// (zero format bytes): this pin is the pre-change/post-change
    /// equivalence witness at the authoring side — the same fixture
    /// cooked on the pre-repair base produces the same text (the
    /// cross-tree check ran the IDENTICAL literals on the base tree:
    /// the disposable worktree's `d2r_golden_crosscheck`, green there
    /// — the base tree's own code, the measured constants asserted
    /// byte-for-byte).
    #[test]
    fn the_manifest_text_pins_the_authoring_golden() {
        let source = source_asset(45, 27);
        let cooked = cook_asset(&source, &source_identity(&source)).expect("the source cooks");
        // MEASURED at the D2-R lane head (the pod, 2026-12-20; the
        // print below shows the text beside the assertion) — 333 B.
        const GOLDEN_MANIFEST: &str = concat!(
            "postrust-cook-manifest v1\n",
            "name: fixture swatch\n",
            "license: generated — no acquired content\n",
            "source-sha256: bc525c0c5ed721b65980b64b9111c7fc36c4ee44c417e91d2fa45f5378940583\n",
            "cook-version: 2\n",
            "role: WorldMaterial\n",
            "extent: 45x27\n",
            "levels: 6\n",
            "artifact-bytes: 6556\n",
            "artifact-sha256: 22a95946fd1bc1fa044d5988c128df3d32764822a319ffd4e8dbafb94ec81796\n",
        );
        println!(
            "COOK: the 45×27 fixture's golden manifest ({} B):\n{}",
            GOLDEN_MANIFEST.len(),
            cooked.manifest
        );
        assert_eq!(
            cooked.manifest, GOLDEN_MANIFEST,
            "the manifest's nine rows must pin (the authoring-text golden)"
        );
        // The independent derivation: every row's value from the
        // fixture's own arithmetic (the source digest, the artifact's
        // length, the canonical digest) — the same text, stated twice.
        let source_digest = engine_core::sha256::digest(&source.bytes);
        let hex_of =
            |bytes: &[u8]| -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() };
        let derived = format!(
            "postrust-cook-manifest v1\n\
             name: fixture swatch\n\
             license: generated — no acquired content\n\
             source-sha256: {}\n\
             cook-version: 2\n\
             role: WorldMaterial\n\
             extent: 45x27\n\
             levels: 6\n\
             artifact-bytes: {}\n\
             artifact-sha256: {}\n",
            hex_of(&source_digest),
            cooked.artifact.len(),
            hex_of(&cooked.digest),
        );
        assert_eq!(derived, GOLDEN_MANIFEST);
        // The embedded digest and the public field are the SAME value
        // (the contract the pair gate enforces), and the row carries
        // it back (the round trip's identity facts).
        assert_eq!(
            cooked.digest,
            manifest_artifact_digest(&cooked.manifest).expect("the row parses")
        );
    }

    // ───────── the E2 hardening controls (the owner-adopted
    // handoff-21814363's item-3 ruling: PRCOOK01 stays EXPERIMENTAL
    // and the hardening is authorized now — every defect shape the
    // review's diagnostics patch demonstrated at the base is pinned
    // here as a PERMANENT control; the format change itself is
    // VERSIONED, so the migration pin below holds the compatibility
    // surface) ─────────

    /// A minimal single-level pixel-art source at 2×1 (the patch's
    /// own fixture class — the smallest extent the reinterpretation
    /// controls can transpose).
    fn pixel_art_2x1() -> TextureAsset {
        let mut source = source_asset(2, 1);
        source.role = TextureRole::PixelArt;
        source
    }

    /// CONTROL 1 — the ROLE FLIP: a single doctored role byte must
    /// not ride the artifact's digest. The defect (measured at the
    /// base by the review's diagnostics patch): a PixelArt artifact
    /// doctored to GlyphAtlas — both single-level plans, the payload
    /// untouched — loaded clean under a DIFFERENT interpretation
    /// (sRGB→linear), its embedded digest still matching. The digest
    /// must bind the role.
    #[test]
    fn a_role_flip_cannot_ride_a_foreign_digest() {
        let source = pixel_art_2x1();
        let cooked = cook_asset(&source, &source_identity(&source)).expect("the pixel art cooks");
        let mut doctored = cooked.artifact.clone();
        doctored[12] = role_discriminant(TextureRole::GlyphAtlas);
        for expected in [None, Some(cooked.digest)] {
            let error = load_cooked_artifact_bytes(&doctored, expected)
                .expect_err("the role flip must refuse (the digest binds the role)");
            assert!(
                matches!(error, CookError::DigestMismatch { .. }),
                "the role flip refuses at the digest (got {error})"
            );
        }
    }

    /// CONTROL 2 — the RESERVED BYTE: the header's reserved row is
    /// canonical zero. The defect (measured at the base): a nonzero
    /// reserved byte was accepted silently — unwritten contract
    /// space a future revision could not rely on. It must refuse.
    #[test]
    fn a_nonzero_reserved_byte_refuses() {
        let source = pixel_art_2x1();
        let cooked = cook_asset(&source, &source_identity(&source)).expect("the pixel art cooks");
        let mut doctored = cooked.artifact.clone();
        doctored[13] = 1;
        let error = load_cooked_artifact_bytes(&doctored, Some(cooked.digest))
            .expect_err("a nonzero reserved byte must refuse");
        match &error {
            CookError::Malformed(detail) => assert!(
                detail.contains("reserved"),
                "the refusal names the reserved row (got '{detail}')"
            ),
            other => panic!("the refusal is Malformed (got {other})"),
        }
    }

    /// CONTROL 3 — the EXTENT/ROW REINTERPRETATION: doctoring the
    /// BASE extent 2×1 → 1×2 AND the level row to match leaves every
    /// structural contract holding (the floor rule, the packed
    /// length, the offsets, the total — 8 B tightly packs either
    /// way) and the payload byte-identical. The defect (measured at
    /// the base): the artifact loaded clean at a DIFFERENT extent.
    /// The digest must bind the extent and the level table.
    #[test]
    fn an_extent_row_reinterpretation_cannot_ride_a_foreign_digest() {
        let source = pixel_art_2x1();
        let cooked = cook_asset(&source, &source_identity(&source)).expect("the pixel art cooks");
        let mut doctored = cooked.artifact.clone();
        for offset in [16_usize, 72] {
            doctored[offset..offset + 4].copy_from_slice(&1_u32.to_le_bytes());
            doctored[offset + 4..offset + 8].copy_from_slice(&2_u32.to_le_bytes());
        }
        let error = load_cooked_artifact_bytes(&doctored, Some(cooked.digest))
            .expect_err("the extent/row reinterpretation must refuse");
        assert!(
            matches!(error, CookError::DigestMismatch { .. }),
            "the reinterpretation refuses at the digest (got {error})"
        );
    }

    /// CONTROL 4 — the PAYLOAD BYTE: one flipped payload byte
    /// refuses at the digest. The one control that already held at
    /// the base — pinned permanently so it cannot regress while the
    /// digest's DOMAIN changes around it.
    #[test]
    fn a_payload_byte_tamper_refuses() {
        let source = pixel_art_2x1();
        let cooked = cook_asset(&source, &source_identity(&source)).expect("the pixel art cooks");
        let mut tampered = cooked.artifact.clone();
        tampered[(COOK_HEADER_BYTES + COOK_LEVEL_ROW_BYTES) as usize] ^= 0x01;
        let error = load_cooked_artifact_bytes(&tampered, Some(cooked.digest))
            .expect_err("the tampered artifact refuses");
        assert!(
            matches!(error, CookError::DigestMismatch { .. }),
            "the payload tamper hits the digest (got {error})"
        );
    }

    /// CONTROL 5 — the 2-BYTE TEXEL DECLARATION: a source whose
    /// extent DECLARES 2 B/texel (8 B for what its own declaration
    /// calls four texels) must refuse at the WRITER. The defect
    /// (measured at the base): the cook accepted it — the generator
    /// checks only that the bytes match width×height×4, so the
    /// declaration traveled nowhere and the artifact silently
    /// stated 4. The tight-packing arm refuses a base whose LENGTH
    /// disagrees with the extent.
    #[test]
    fn a_two_byte_texel_source_declaration_refuses_at_the_writer() {
        let mut source = pixel_art_2x1();
        source.extent.bytes_per_texel = 2;
        let error = cook_asset(&source, &source_identity(&source))
            .expect_err("the 2 B/texel declaration must refuse at the writer");
        match &error {
            CookError::Malformed(detail) => assert!(
                detail.contains("RGBA8"),
                "the refusal names the RGBA8 format (got '{detail}')"
            ),
            other => panic!("the refusal is Malformed (got {other})"),
        }
        source.extent.bytes_per_texel = 4;
        source.bytes.pop();
        let error = cook_asset(&source, &source_identity(&source))
            .expect_err("the short base must refuse at the writer");
        match &error {
            CookError::Malformed(detail) => assert!(
                detail.contains("tightly packs"),
                "the refusal names the tight packing (got '{detail}')"
            ),
            other => panic!("the refusal is Malformed (got {other})"),
        }
    }

    /// CONTROL 6 — the MULTILINE IDENTITY: an authored name carrying
    /// a line break can INJECT a manifest row. The defect (measured
    /// at the base): the cook accepted the name, the manifest gained
    /// a FORGED artifact-sha256 row ahead of the real one, and the
    /// parser's first-match-wins read the forgery — a digest that
    /// never matched the artifact. The writer must refuse noncanonical
    /// identity fields, and the parser must refuse a duplicate row
    /// outright.
    #[test]
    fn a_multiline_identity_name_refuses_and_cannot_forge_a_manifest_row() {
        let source = pixel_art_2x1();
        let mut identity = source_identity(&source);
        identity.name = format!("two lines\nartifact-sha256: {}", "0".repeat(64));
        let error = cook_asset(&source, &identity)
            .expect_err("a line break in an identity field must refuse");
        match &error {
            CookError::Malformed(detail) => assert!(
                detail.contains("line break"),
                "the refusal names the line break (got '{detail}')"
            ),
            other => panic!("the refusal is Malformed (got {other})"),
        }
        // The parser side: a manifest carrying the row twice refuses
        // (duplicate or forged — never guess which is real).
        let manifest = format!(
            "postrust-cook-manifest v1\n\
             name: a name\n\
             artifact-sha256: {}\n\
             artifact-sha256: {}\n",
            "a".repeat(64),
            "b".repeat(64),
        );
        let error =
            manifest_artifact_digest(&manifest).expect_err("the duplicate digest row must refuse");
        match &error {
            CookError::Malformed(detail) => assert!(
                detail.contains("more than one artifact-sha256"),
                "the refusal names the duplicate row (got '{detail}')"
            ),
            other => panic!("the refusal is Malformed (got {other})"),
        }
    }

    /// CONTROL 7 — THE BUDGET DIVERGENCE CLOSED: the largest square
    /// single-level artifact (4096×4096 RGBA8: 67,108,864 B of
    /// payload + 96 B of header + row = 67,108,960 B) sits 96 B OVER
    /// the 64 MiB ceiling. The defect (measured at the base): the
    /// WRITER emitted it (no budget of its own), the FILE loader
    /// refused it, and the MEMORY loader accepted it clean. The law:
    /// the SAME cap at all three entry points — the writer refuses
    /// BEFORE generating the chain (one checked size calculation
    /// from the plan's own floor arithmetic), and both readers
    /// refuse the over-cap bytes IDENTICALLY. The chain-bearing arm
    /// pins the re-derived truth behind the old "~22.4 MiB" comment:
    /// a complete 4096² chain carries (4¹³−1)/3 = 22,369,621 texels
    /// × 4 B = 89,478,484 B of payload across 13 levels (+ 384 B of
    /// header + rows) — far over.
    #[test]
    fn the_budget_cap_is_identical_on_the_writer_and_both_readers() {
        let mut source = pixel_art_2x1();
        source.extent.width = 4096;
        source.extent.height = 4096;
        source.bytes = vec![0_u8; 67_108_864];
        let error = cook_asset(&source, &source_identity(&source))
            .expect_err("the 4096² single-level cook is over budget");
        assert_eq!(
            error,
            CookError::OverBudget {
                len: 67_108_960,
                max: COOK_ARTIFACT_MAX_BYTES
            },
            "the writer's CHECKED total names the exact artifact size \
             (96 B of overhead over the payload ceiling)"
        );
        source.role = TextureRole::WorldMaterial;
        let error = cook_asset(&source, &source_identity(&source))
            .expect_err("the 4096² full-chain cook is over budget");
        assert_eq!(
            error,
            CookError::OverBudget {
                len: 89_478_868,
                max: COOK_ARTIFACT_MAX_BYTES
            },
            "the complete 4096² chain: 89,478,484 B of payload + 384 B of \
             header + rows (the re-derived figure the old comment mislabeled)"
        );
        // Both readers refuse the over-cap artifact IDENTICALLY (the
        // artifact the v1 writer emitted; the cap check precedes all
        // validation, so the content is irrelevant — the bytes stay
        // zero and the file stays sparse).
        let oversized = vec![0_u8; 67_108_960];
        let memory = load_cooked_artifact_bytes(&oversized, None)
            .expect_err("the memory loader enforces the same ceiling");
        let dir = std::env::temp_dir();
        let path = dir.join("cook-over-budget-4096.bin");
        let file = std::fs::File::create(&path).expect("the sparse file creates");
        file.set_len(67_108_960).expect("the sparse length sets");
        let disk = load_cooked_artifact(&path, None)
            .expect_err("the file loader refuses the same artifact");
        let _ = std::fs::remove_file(&path);
        assert_eq!(
            disk, memory,
            "the reader budgets are IDENTICAL (the E2 divergence closed)"
        );
        assert_eq!(
            memory,
            CookError::OverBudget {
                len: 67_108_960,
                max: COOK_ARTIFACT_MAX_BYTES
            }
        );
    }

    /// THE MIGRATION PIN — a VERSION-ONE artifact refuses under the
    /// version-two loader (a ratified format is a compatibility
    /// surface): this hand-built vector is a structurally valid v1
    /// artifact (magic PRCOOK01, version 1, the payload-only digest
    /// domain — the exact shape the experimental v1 cook emitted;
    /// it LOADS under the v1 loader, which is how the RED was
    /// captured). The v2 loader refuses it at the magic, typed. No
    /// v1 artifact was ever persisted (the experimental law:
    /// throwaway battery files only), so the migration policy is
    /// RE-COOK FROM SOURCE — no v1 reader ships.
    #[test]
    fn a_version_one_artifact_refuses_under_the_version_two_loader() {
        let payload = [1_u8, 2, 3, 4, 5, 6, 7, 8]; // 2×1 RGBA8
        let digest = engine_core::sha256::digest(&payload); // v1: payload-only
        let mut artifact = Vec::new();
        artifact.extend_from_slice(b"PRCOOK01");
        artifact.extend_from_slice(&1_u32.to_le_bytes());
        artifact.push(role_discriminant(TextureRole::PixelArt));
        artifact.extend_from_slice(&[0; 3]);
        artifact.extend_from_slice(&2_u32.to_le_bytes());
        artifact.extend_from_slice(&1_u32.to_le_bytes());
        artifact.extend_from_slice(&1_u32.to_le_bytes());
        artifact.extend_from_slice(&4_u32.to_le_bytes());
        artifact.extend_from_slice(&(payload.len() as u64).to_le_bytes());
        artifact.extend_from_slice(&digest);
        artifact.extend_from_slice(&2_u32.to_le_bytes());
        artifact.extend_from_slice(&1_u32.to_le_bytes());
        artifact.extend_from_slice(&0_u64.to_le_bytes());
        artifact.extend_from_slice(&(payload.len() as u64).to_le_bytes());
        artifact.extend_from_slice(&payload);
        let error = load_cooked_artifact_bytes(&artifact, Some(digest))
            .expect_err("the v1 artifact refuses under the v2 loader");
        match &error {
            CookError::Malformed(detail) => assert!(
                detail.contains("magic"),
                "the refusal names the magic/version (got '{detail}')"
            ),
            other => panic!("the refusal is Malformed (got {other})"),
        }
    }

    // ───────── the overnight-handoff controls (the 2026-12-19 B2+B7
    // ruling: the three desktop-observed behaviors converted to
    // permanent assertions; the probes reproduced on the pod at the
    // 1bd9fd6f base, the logs retained with the lane's evidence) ─────────

    /// CONTROL A — THE PUBLICATION BOUNDARY: the cooked artifact's
    /// public byte vector is MUTABLE, and the desktop observed a
    /// valid cook resized to 67,108,865 B publishing CLEAN through
    /// the direct writer while the reader refused the file (and a
    /// successful write would have DISPLACED a good destination file
    /// with bytes the runtime rejects). The writer must revalidate
    /// at publication — the SAME budget and the SAME validation the
    /// readers enforce — BEFORE touching the destination, so every
    /// refusal leaves the last good file byte-identical.
    #[test]
    fn a_mutated_public_artifact_refuses_at_publication_and_the_good_file_survives() {
        let source = source_asset(45, 27);
        let cooked = cook_asset(&source, &source_identity(&source)).expect("the source cooks");
        let dir = std::env::temp_dir();
        let path = dir.join("cook-publication-boundary.bin");
        write_cooked_artifact(&path, &cooked).expect("the good artifact publishes");
        let good = std::fs::read(&path).expect("the good file reads back");
        // THE DESKTOP CASE: the vector resized to ceiling+1 after a
        // valid cook.
        let mut resized = cooked.clone();
        resized
            .artifact
            .resize(COOK_ARTIFACT_MAX_BYTES as usize + 1, 0);
        let write_error = write_cooked_artifact(&path, &resized)
            .expect_err("the resized vector must refuse at publication");
        assert_eq!(
            write_error,
            CookError::OverBudget {
                len: COOK_ARTIFACT_MAX_BYTES + 1,
                max: COOK_ARTIFACT_MAX_BYTES
            },
            "the writer names the same over-budget total the reader does"
        );
        let read_error = load_cooked_artifact_bytes(&resized.artifact, None)
            .expect_err("the memory reader refuses the same bytes");
        assert_eq!(
            write_error, read_error,
            "the SAME budget governs the write and the read seams"
        );
        assert_eq!(
            std::fs::read(&path).expect("the good file still reads"),
            good,
            "the refused publication left the good file byte-identical"
        );
        load_cooked_artifact(&path, Some(cooked.digest))
            .expect("the surviving good file still loads under its identity");
        // Every mutation class the reader refuses, the writer refuses
        // IDENTICALLY — publication emits only what the runtime
        // accepts, and the good destination survives every refusal.
        let mut foreign = source.clone();
        foreign.bytes[0] ^= 0x01;
        let foreign_cooked =
            cook_asset(&foreign, &source_identity(&foreign)).expect("the foreign source cooks");
        let mut truncation = cooked.clone();
        truncation.artifact.pop();
        let mut trailing = cooked.clone();
        trailing.artifact.push(0);
        let mut payload = cooked.clone();
        let last = payload.artifact.len() - 1;
        payload.artifact[last] ^= 0x01;
        let mut header = cooked.clone();
        header.artifact[16] ^= 0x01;
        let mut digest_row = cooked.clone();
        digest_row.artifact[40] ^= 0x01;
        let mut foreign_asset = cooked.clone();
        foreign_asset.artifact = foreign_cooked.artifact;
        let mutations = [
            ("truncation", truncation),
            ("trailing bytes", trailing),
            ("payload byte", payload),
            ("header byte", header),
            ("digest row", digest_row),
            ("a foreign artifact under this identity", foreign_asset),
        ];
        for (label, doctored) in mutations {
            let write_error = write_cooked_artifact(&path, &doctored)
                .err()
                .unwrap_or_else(|| panic!("the {label} mutation must refuse at publication"));
            let read_error = load_cooked_artifact_bytes(&doctored.artifact, Some(cooked.digest))
                .err()
                .unwrap_or_else(|| panic!("the {label} mutation must refuse on the read side"));
            assert_eq!(
                write_error, read_error,
                "the {label} refusal is the reader's own (the same law at both seams)"
            );
            assert_eq!(
                std::fs::read(&path).expect("the good file still reads"),
                good,
                "the {label} refusal left the good file byte-identical"
            );
        }
        let _ = std::fs::remove_file(&path);
    }

    /// CONTROL B1 — THE PROVENANCE ROW: the desktop's all-zero source
    /// digest cooked clean (the manifest's source-sha256 row is
    /// provenance the authoring boundary must VERIFY against the
    /// actual RGBA8 base — a stale, placeholder or conflicting digest
    /// refuses at the cook, never publishes an unverifiable row).
    #[test]
    fn a_stale_source_digest_refuses_at_the_cook_boundary() {
        let source = pixel_art_2x1();
        let mut identity = source_identity(&source);
        identity.source_sha256 = [0; 32]; // the desktop's stale digest
        let error = cook_asset(&source, &identity)
            .expect_err("a stale source digest must refuse at the cook");
        match &error {
            CookError::Malformed(detail) => assert!(
                detail.contains("source-sha256"),
                "the refusal names the provenance row (got '{detail}')"
            ),
            other => panic!("the refusal is Malformed (got {other})"),
        }
        // the honest identity cooks, and the manifest states the
        // ACTUAL base's digest
        identity.source_sha256 = engine_core::sha256::digest(&source.bytes);
        let cooked = cook_asset(&source, &identity).expect("the honest identity cooks");
        let row = format!("source-sha256: {}", hex(&identity.source_sha256));
        assert!(
            cooked.manifest.contains(&row),
            "the manifest's provenance row states the actual base's digest"
        );
    }

    /// CONTROL B2 — THE BOUNDED MANIFEST CONTRACT: the desktop's
    /// single-row parser accepted a doctored extent and a duplicate
    /// license row (it only promised to extract one digest). The
    /// parser is a CLOSED, bounded contract: the header row, known
    /// keys only, each row at most once, and a hard byte ceiling on
    /// both the writer and the parser — duplicate, conflicting,
    /// ambiguous or bloated content refuses, never guesses.
    #[test]
    fn the_manifest_contract_is_closed_bounded_and_unambiguous() {
        let source = pixel_art_2x1();
        let cooked = cook_asset(&source, &source_identity(&source)).expect("the source cooks");
        let good = &cooked.manifest;
        // THE DESKTOP CASE: a doctored extent row with an injected
        // duplicate license row.
        let doctored = good.replace("extent: 2x1", "extent: 999x999\nlicense: other");
        assert_ne!(&doctored, good);
        assert!(
            manifest_artifact_digest(&doctored).is_err(),
            "the doctored extent + duplicate license refuses"
        );
        // every known row duplicated refuses (never guess which is
        // real)
        for line in good.lines().skip(1) {
            let twice = format!("{good}{line}\n");
            assert!(
                manifest_artifact_digest(&twice).is_err(),
                "the duplicated row '{line}' refuses"
            );
        }
        // unknown keys, non-row lines, a missing header and an empty
        // manifest refuse
        for (label, manifest) in [
            ("an unknown key", format!("{good}priority: high\n")),
            ("a non-row line", format!("{good}not a row\n")),
            (
                "a missing header",
                good.lines().skip(1).collect::<Vec<_>>().join("\n"),
            ),
            ("an empty manifest", String::new()),
        ] {
            assert!(
                manifest_artifact_digest(&manifest).is_err(),
                "{label} refuses"
            );
        }
        // THE BOUND: the parser refuses an over-ceiling manifest
        // before any row is read, and the cook refuses an identity
        // whose manifest would exceed it (the same ceiling on both
        // seams — the budget law's shape).
        let mut bloated = String::from("postrust-cook-manifest v1\n");
        bloated.push_str(&"x".repeat(COOK_MANIFEST_MAX_BYTES));
        let error = manifest_artifact_digest(&bloated)
            .expect_err("the over-ceiling manifest refuses at the parse");
        match &error {
            CookError::Malformed(detail) => assert!(
                detail.contains("ceiling"),
                "the refusal names the bound (got '{detail}')"
            ),
            other => panic!("the refusal is Malformed (got {other})"),
        }
        let mut long_identity = source_identity(&source);
        long_identity.name = "n".repeat(COOK_MANIFEST_MAX_BYTES);
        assert!(
            cook_asset(&source, &long_identity).is_err(),
            "an identity whose manifest would exceed the ceiling refuses at the cook"
        );
        // the good manifest still parses to the artifact's digest
        assert_eq!(manifest_artifact_digest(good).unwrap(), cooked.digest);
    }

    /// CONTROL C — THE IDENTITY CONTRACT (a witnessed CONTRACT, not
    /// a defect — the desktop's finding, adopted by the overnight
    /// handoff): a MATCHED replacement artifact + its own
    /// neighboring manifest pass together when the caller chooses
    /// the pair's digest, while the ORIGINAL digest held separately
    /// refuses `IdentityMismatch`. A durable project resolves its
    /// own expected identity — the disk pair cannot vouch for itself
    /// against a project holding a different expectation — and a
    /// deliberate reassignment is an EXPLICIT edit (the project
    /// acknowledges the new digest), never a silent neighbor-file
    /// swap. The manifest's row is the artifact's CONTENT digest
    /// (the canonical-bytes domain), NOT the whole file's hash — the
    /// two identities a project envelope must keep distinct.
    #[test]
    fn a_substituted_pair_chooses_its_own_digest_but_a_held_identity_refuses() {
        let original = pixel_art_2x1();
        let mut replacement = original.clone();
        replacement.bytes[0] ^= 0x01;
        let first = cook_asset(&original, &source_identity(&original)).expect("the original cooks");
        let second = cook_asset(&replacement, &source_identity(&replacement))
            .expect("the replacement cooks");
        assert_ne!(first.digest, second.digest);
        // the substituted pair on disk: the replacement artifact +
        // ITS OWN neighboring manifest (a matched pair)
        let dir = std::env::temp_dir();
        let artifact_path = dir.join("cook-identity-contract.bin");
        let manifest_path = dir.join("cook-identity-contract.manifest");
        write_cooked_artifact(&artifact_path, &second).expect("the pair publishes");
        write_cooked_manifest(&manifest_path, &second).expect("the manifest publishes");
        let disk_digest = manifest_artifact_digest(
            &std::fs::read_to_string(&manifest_path).expect("the manifest reads"),
        )
        .expect("the pair's own digest row parses");
        assert_eq!(disk_digest, second.digest);
        // the pair's own digest accepts (the disk pair is internally
        // consistent — substitution is undetectable from the pair
        // alone)
        load_cooked_artifact(&artifact_path, Some(disk_digest))
            .expect("a self-consistent pair loads under its own digest");
        // the project's HELD identity (the original's digest) refuses
        // the substitution
        let error = load_cooked_artifact(&artifact_path, Some(first.digest))
            .expect_err("the held identity refuses the substituted pair");
        assert!(
            matches!(error, CookError::IdentityMismatch { .. }),
            "the substitution refuses at the identity check (got {error})"
        );
        // the EXPLICIT EDIT: the project deliberately acknowledges
        // the replacement's digest — the explicit reassignment path
        load_cooked_artifact(&artifact_path, Some(disk_digest))
            .expect("the explicit re-acknowledgement loads the replacement");
        // the identity distinction: the manifest's row is the CONTENT
        // digest, never the whole file's hash
        assert_ne!(
            engine_core::sha256::digest(&second.artifact),
            second.digest,
            "the content digest excludes the digest row — the whole-file hash is a \
             DIFFERENT identity"
        );
        let _ = std::fs::remove_file(&artifact_path);
        let _ = std::fs::remove_file(&manifest_path);
    }

    /// THE READ CAP'S RESIDENCY EVIDENCE (the owner's E2 ruling: the
    /// 64 MiB ceiling STAYS until MEASURED residency and peak
    /// allocations justify a change — this battery is the
    /// measurement, printed and retained in the lane's evidence
    /// log, never an asserted pin): the largest practical admissible
    /// chain-bearing artifact — a complete 2048×2048 WorldMaterial
    /// chain, 12 levels, (4¹²−1)/3 = 5,592,405 texels × 4 B =
    /// 22,369,620 B of payload, 22,369,980 B on the file — cooks
    /// and loads; the process's peak resident set prints beside the
    /// artifact's own bytes.
    #[test]
    fn the_largest_admissible_chain_load_measures_its_residency() {
        let source = source_asset(2048, 2048);
        let peak_before = peak_resident_kib();
        let cooked = cook_asset(&source, &source_identity(&source))
            .expect("the 2048² chain cooks (22,369,980 B — inside the ceiling)");
        assert_eq!(
            cooked.artifact.len(),
            22_369_980,
            "72 B header + 24·12 B rows + 22,369,620 B payload"
        );
        let loaded = load_cooked_artifact_bytes(&cooked.artifact, Some(cooked.digest))
            .expect("the chain loads");
        assert_eq!(loaded.plan.mip_levels, 12, "1 + ilog2(2048) levels");
        let chain = loaded.asset.cooked.as_ref().expect("a chain-bearing load");
        assert_eq!(chain.len(), 12);
        assert_eq!(loaded.asset.bytes.len(), 2048 * 2048 * 4, "the base level");
        let chain_bytes: usize = chain.iter().map(|level| level.texels.len()).sum();
        assert_eq!(chain_bytes, 22_369_620, "the packed chain payload");
        let peak_after = peak_resident_kib();
        println!(
            "COOK: the 2048² chain load (the read cap's evidence) — artifact {} B, \
             payload {chain_bytes} B, base {} B, live chain+base {} B, peak resident \
             {} → {} KiB (VmHWM where the OS exposes it)",
            cooked.artifact.len(),
            loaded.asset.bytes.len(),
            chain_bytes + loaded.asset.bytes.len(),
            peak_before
                .map(|kib| kib.to_string())
                .unwrap_or_else(|| "unavailable".into()),
            peak_after
                .map(|kib| kib.to_string())
                .unwrap_or_else(|| "unavailable".into()),
        );
    }

    /// The process's current peak resident set (KiB), where the OS
    /// exposes it (Linux /proc/self/status; `None` elsewhere). A
    /// PRINTED measurement for the read-cap evidence — never an
    /// asserted pin, and deliberately UNGATED (no cfg attribute: the
    /// renderer battery's platform-uniformity law).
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

    /// E4 (the migration ladder's INTERNAL step, handoff-21814363
    /// item 5): the MANIFEST comes from DISK — the runtime derives
    /// its identity check from the manifest FILE's own digest row,
    /// never from an in-memory handoff — and a SECOND generation
    /// reading the same disk pair loads BYTE-IDENTICAL assets (the
    /// reload determinism the ladder's evict→reload→compare step
    /// rides). The manifest's metadata rows (role, extent, levels)
    /// must agree with the loaded artifact's own facts: the disk
    /// pair is the runtime's whole input, so a row that disagreed
    /// with the artifact would be a disk-pair defect, not a runtime
    /// discrepancy.
    #[test]
    fn a_disk_manifest_pair_reloads_byte_identically_with_source_access_gone() {
        let dir = std::env::temp_dir();
        let artifact_path = dir.join("e4-internal-pure-roundtrip.bin");
        let manifest_path = dir.join("e4-internal-pure-roundtrip.manifest");
        // The authoring half, scoped: the source and the cooked form
        // die at the block's end — only the disk pair remains.
        {
            let source = source_asset(45, 27);
            let cooked = cook_asset(&source, &source_identity(&source)).expect("the source cooks");
            write_cooked_artifact(&artifact_path, &cooked).expect("the artifact writes");
            write_cooked_manifest(&manifest_path, &cooked).expect("the manifest writes");
        }
        let load_generation = || {
            let manifest = std::fs::read_to_string(&manifest_path).expect("the manifest reads");
            let expected = manifest_artifact_digest(&manifest).expect("the digest row parses");
            let loaded =
                load_cooked_artifact(&artifact_path, Some(expected)).expect("the pair loads");
            (manifest, loaded)
        };
        let (manifest, first) = load_generation();
        // The metadata rows agree with the loaded artifact's facts.
        let role_row = manifest
            .lines()
            .find_map(|line| line.strip_prefix("role: "))
            .expect("the manifest carries a role row");
        assert_eq!(role_row, role_name(TextureRole::WorldMaterial));
        let extent_row = manifest
            .lines()
            .find_map(|line| line.strip_prefix("extent: "))
            .expect("the manifest carries an extent row");
        assert_eq!(
            extent_row,
            format!("{}x{}", first.asset.extent.width, first.asset.extent.height),
            "the manifest's extent row states the loaded artifact's own extent"
        );
        let levels_row = manifest
            .lines()
            .find_map(|line| line.strip_prefix("levels: "))
            .expect("the manifest carries a levels row");
        assert_eq!(
            levels_row,
            format!("{}", first.plan.mip_levels),
            "the manifest's levels row states the plan the loader validated against"
        );
        // The reload: a second generation reading the same disk pair
        // loads byte-identical assets.
        let (_, second) = load_generation();
        assert_eq!(
            first.asset, second.asset,
            "the reload's asset is byte-identical (extent, role, bytes, chain)"
        );
        assert_eq!(first.digest, second.digest, "the digests agree");
        assert_eq!(
            first.artifact_bytes, second.artifact_bytes,
            "the artifact lengths agree"
        );
        let _ = std::fs::remove_file(&artifact_path);
        let _ = std::fs::remove_file(&manifest_path);
    }

    /// E4 (the migration ladder's INTERNAL step): the disk pair's
    /// SAFE REFUSAL — a tampered payload byte refuses
    /// [`CookError::DigestMismatch`] (corruption named, never a
    /// wrong render), a tampered manifest digest row refuses
    /// [`CookError::IdentityMismatch`] (the registry no longer
    /// vouches for the artifact), and the LAST-GOOD data stays
    /// loaded and byte-exact through both refusals (a failed reload
    /// displaces nothing — the retention the rendered ladder's
    /// last-good witness draws). Restoring the pair closes the loop:
    /// the healed pair loads again, byte-identical to the last good.
    #[test]
    fn a_tampered_disk_pair_refuses_typed_while_the_last_good_stays_loaded() {
        let dir = std::env::temp_dir();
        let artifact_path = dir.join("e4-internal-pure-refusal.bin");
        let manifest_path = dir.join("e4-internal-pure-refusal.manifest");
        let original_manifest: String;
        let original_artifact: Vec<u8>;
        {
            let source = source_asset(33, 33);
            let cooked = cook_asset(&source, &source_identity(&source)).expect("the source cooks");
            write_cooked_artifact(&artifact_path, &cooked).expect("the artifact writes");
            write_cooked_manifest(&manifest_path, &cooked).expect("the manifest writes");
            original_manifest = cooked.manifest.clone();
            original_artifact = cooked.artifact.clone();
        }
        let load_pair = |manifest_text: &str| {
            let expected = manifest_artifact_digest(manifest_text).expect("the digest row parses");
            load_cooked_artifact(&artifact_path, Some(expected))
        };
        let manifest = std::fs::read_to_string(&manifest_path).expect("the manifest reads");
        let last_good = load_pair(&manifest).expect("the good pair loads");
        // THE PAYLOAD TAMPER: one byte of the packed chain — the
        // recomputed digest diverges from the embedded one.
        let mut tampered = original_artifact.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xff;
        std::fs::write(&artifact_path, &tampered).expect("the tampered artifact writes");
        match load_pair(&manifest) {
            Err(CookError::DigestMismatch { embedded, computed }) => {
                assert_ne!(embedded, computed, "the tamper must diverge the digests");
                assert_eq!(embedded, last_good.digest, "the embedded digest is intact");
            }
            other => panic!("the tampered payload must refuse DigestMismatch (got {other:?})"),
        }
        std::fs::write(&artifact_path, &original_artifact).expect("the artifact restores");
        // THE MANIFEST TAMPER: one hex digit of the digest row — the
        // registry no longer vouches for the (intact) artifact.
        let tampered_manifest = original_manifest.replacen(
            &hex(&last_good.digest),
            &{
                let mut digits = hex(&last_good.digest);
                digits.replace_range(0..1, if digits.starts_with('0') { "1" } else { "0" });
                digits
            },
            1,
        );
        assert_ne!(
            tampered_manifest, original_manifest,
            "the digest-row tamper must change the manifest text"
        );
        match load_pair(&tampered_manifest) {
            Err(CookError::IdentityMismatch { expected, embedded }) => {
                assert_ne!(
                    expected, embedded,
                    "the tampered row must diverge from the artifact"
                );
                assert_eq!(
                    embedded, last_good.digest,
                    "the artifact's digest is intact"
                );
            }
            other => {
                panic!("the tampered manifest row must refuse IdentityMismatch (got {other:?})")
            }
        }
        // LAST-GOOD RETENTION at the data level: the good load's
        // asset is untouched by either refusal, and the healed pair
        // loads again byte-identical.
        let healed = load_pair(&original_manifest).expect("the healed pair loads");
        assert_eq!(
            last_good.asset, healed.asset,
            "the last-good data stays byte-exact through the refusals and the heal"
        );
        let _ = std::fs::remove_file(&artifact_path);
        let _ = std::fs::remove_file(&manifest_path);
    }

    // ───────────────── the D2-R kind-2 kitchen (the desktop
    // review's divergences: the value laws behind the pair gate) ─────────

    /// One manifest row's value replaced (the battery's doctoring
    /// helper — the same shape the project-side probe uses; the
    /// fixture must carry the row, else the helper panics).
    fn with_row(manifest: &str, key: &str, value: &str) -> String {
        let prefix = format!("{key}: ");
        manifest
            .lines()
            .find(|line| line.starts_with(&prefix))
            .map(|row| manifest.replace(row, &format!("{prefix}{value}")))
            .unwrap_or_else(|| panic!("the fixture manifest carries no '{key}' row"))
    }

    /// THE VALUE LAWS, at the unit seam the project's typed
    /// registration, attach commit and direct writers all share: the
    /// desktop review reproduced FIVE contradicting rows sailing past
    /// typed registration (a false source SHA, cook version 99, a
    /// foreign role name, 999 levels, 1 artifact byte — each accepted
    /// because every gate checked a DIFFERENT subset). The pair gate
    /// runs the whole law: each contradicting row refuses typed with
    /// the reading's own name, the honest pair passes and returns the
    /// manifest's row (the identity the consumers hand the loaders),
    /// and the divergent PUBLIC digest (the `CookedAsset.digest`
    /// field — documented as the artifact's identity, outside the
    /// envelope's bytes) refuses: one value, three statements.
    #[test]
    fn the_pair_kitchen_refuses_each_contradicting_row_and_keeps_the_honest_pair() {
        let source = source_asset(65, 65);
        let honest = cook_asset(&source, &source_identity(&source)).expect("the swatch cooks");
        // The honest positive control: the gate passes and returns the
        // pair's identity (the manifest's row == the embedded digest).
        let returned =
            validate_cooked_pair(&honest.manifest, &honest.artifact, Some(honest.digest))
                .expect("the honest pair passes the kitchen");
        assert_eq!(returned, honest.digest);
        assert_eq!(
            manifest_artifact_digest(&honest.manifest).expect("the row parses"),
            honest.digest
        );
        // No public-digest expectation: the attach/commit seam holds
        // no cooked pair — the same honest pair passes.
        validate_cooked_pair(&honest.manifest, &honest.artifact, None)
            .expect("the honest pair passes without a public expectation");

        let cases: [(&str, &str, &str); 6] = [
            (
                "cook-version",
                "99",
                "the manifest's version row must name THIS build's cook format",
            ),
            (
                "role",
                "PixelArt",
                "the manifest's role row must name the artifact's header role",
            ),
            (
                "levels",
                "999",
                "the level count must name the plan's own depth",
            ),
            (
                "artifact-bytes",
                "1",
                "the byte count must name the artifact's actual length",
            ),
            (
                "source-sha256",
                "0000000000000000000000000000000000000000000000000000000000000000",
                "the all-zero digest names no source (the placeholder class)",
            ),
            (
                "source-sha256",
                "000000000000000000000000000000000000000000000000000000000000",
                "a truncated digest row is not 64 hex characters",
            ),
        ];
        for (key, false_value, law) in cases {
            let doctored = with_row(&honest.manifest, key, false_value);
            let refused = validate_cooked_pair(&doctored, &honest.artifact, Some(honest.digest))
                .err()
                .unwrap_or_else(|| panic!("the contradicting {key} row must refuse ({law})"));
            assert!(
                matches!(refused, CookError::Malformed(_)),
                "the contradicting {key} row refuses as the structural class (got {refused})"
            );
        }
        // THE PUBLIC DIGEST CONTRACT: the divergent public field (the
        // review's struct-digest case — `digest[0] ^= 1`) refuses with
        // its own divergence detail; the artifact and manifest are
        // untouched and the honest field still passes (the contract
        // names the divergence, never repairs the field).
        let mut divergent = honest.clone();
        divergent.digest[0] ^= 1;
        let refused =
            validate_cooked_pair(&honest.manifest, &honest.artifact, Some(divergent.digest))
                .expect_err("the divergent public digest refuses the kitchen");
        let CookError::Malformed(detail) = &refused else {
            panic!("the divergent public digest refuses as the structural class (got {refused})");
        };
        assert!(
            detail.contains("public digest"),
            "the refusal names the divergence's own law (got {refused})"
        );
        validate_cooked_pair(&honest.manifest, &honest.artifact, Some(honest.digest))
            .expect("the honest public digest still passes");
    }

    /// THE DIRECT MANIFEST WRITER SEALED (the review's direct-writer
    /// finding: an unvalidated write SUCCEEDED at 4,443 bytes past the
    /// 4,096-B contract and other changed values displaced a good
    /// destination): the writer revalidates the whole pair through the
    /// kitchen BEFORE touching the destination — every refused form
    /// leaves the bytes already at the path EXACTLY as they were.
    #[test]
    fn a_refused_manifest_write_preserves_the_existing_destination() {
        let source = source_asset(45, 27);
        let honest = cook_asset(&source, &source_identity(&source)).expect("the swatch cooks");
        let dir = std::env::temp_dir();
        let path = dir.join("cook-d2r-manifest-writer.manifest");
        let _ = std::fs::remove_file(&path);

        // The honest write stands.
        write_cooked_manifest(&path, &honest).expect("the honest manifest writes");
        let written = std::fs::read_to_string(&path).expect("the manifest reads back");
        assert_eq!(written, honest.manifest);

        // THE OVERSIZE DIRECT WRITE (the probe's own shape: the good
        // manifest plus 4,097 raw bytes): refuses BEFORE the writer,
        // and the destination keeps the honest bytes.
        let mut oversize = honest.clone();
        oversize.manifest.push_str(&"x".repeat(4097));
        let refused =
            write_cooked_manifest(&path, &oversize).expect_err("the over-ceiling manifest refuses");
        assert!(
            matches!(refused, CookError::Malformed(_)),
            "the over-ceiling manifest refuses as the structural class (got {refused})"
        );
        assert_eq!(
            std::fs::read_to_string(&path).expect("the destination reads back"),
            honest.manifest,
            "the refused write displaced nothing — the good destination stands"
        );

        // THE CHANGED-VALUE DIRECT WRITE: each doctored row refuses
        // and the destination survives unchanged (the review's "other
        // changed manifest values also displaced a good destination").
        for (key, false_value) in [
            ("cook-version", "99"),
            ("role", "PixelArt"),
            ("levels", "999"),
            ("artifact-bytes", "1"),
            (
                "source-sha256",
                "0000000000000000000000000000000000000000000000000000000000000000",
            ),
        ] {
            let mut doctored = honest.clone();
            doctored.manifest = with_row(&honest.manifest, key, false_value);
            let refused = write_cooked_manifest(&path, &doctored)
                .expect_err(&format!("the doctored {key} row refuses at the writer"));
            assert!(
                matches!(refused, CookError::Malformed(_)),
                "the doctored {key} row refuses as the structural class (got {refused})"
            );
            assert_eq!(
                std::fs::read_to_string(&path).expect("the destination reads back"),
                honest.manifest,
                "the refused {key} write displaced nothing"
            );
        }

        // The digest-only manifest (the incomplete-fields class at
        // the writer seam): refuses, destination stands.
        let digest_only = format!(
            "postrust-cook-manifest v1\nartifact-sha256: {}\n",
            honest
                .digest
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
        let mut partial = honest.clone();
        partial.manifest = digest_only;
        let refused = write_cooked_manifest(&path, &partial)
            .expect_err("the digest-only manifest refuses at the writer");
        assert!(
            matches!(refused, CookError::Malformed(_)),
            "the digest-only manifest refuses as the structural class (got {refused})"
        );
        assert_eq!(
            std::fs::read_to_string(&path).expect("the destination reads back"),
            honest.manifest,
            "the refused digest-only write displaced nothing"
        );

        // A mutated ARTIFACT under the honest manifest: the writer
        // holds the whole triple, so the artifact-side divergence
        // refuses too (the public-digest contract: the stated
        // identity must be the bytes' identity — a payload byte deep
        // in the artifact refuses at the recomputed digest, and the
        // writer never reaches a write attempt).
        let mut doctored_artifact = honest.clone();
        doctored_artifact.artifact[300] ^= 0xFF;
        let refused = write_cooked_manifest(&path, &doctored_artifact)
            .expect_err("the mutated artifact refuses at the manifest writer");
        assert!(
            matches!(refused, CookError::DigestMismatch { .. }),
            "the mutated artifact refuses at the digest recomputation (got {refused})"
        );
        assert_eq!(
            std::fs::read_to_string(&path).expect("the destination reads back"),
            honest.manifest,
            "the refused artifact write displaced nothing"
        );

        let _ = std::fs::remove_file(&path);
    }

    /// THE SOURCE-CLAIM LAW (the desktop review's digest-swap
    /// finding, closed): the manifest's `source-sha256` row replaced
    /// with ANOTHER REAL NONZERO digest (the review's exact fixtures:
    /// the 65×65 pair's row swapped for a 17×17 source's actual
    /// digest, the artifact intact) refuses at the pair kitchen and at
    /// the PAIRED WRITER — with a good destination preserved — while
    /// the honest pair passes everywhere. The all-zero placeholder
    /// class stays refused EARLIER (the values law — unchanged), so
    /// the two refusal classes stay distinct. WHAT THE LAW PROVES:
    /// content consistency of the claimed pixels against the stored
    /// RGBA8 level zero — it cannot certify the author or license.
    #[test]
    fn a_swapped_nonzero_source_digest_refuses_at_the_pair_seams_and_preserves_the_destination() {
        let source = source_asset(65, 65);
        let pair = cook_asset(&source, &source_identity(&source)).expect("the 65×65 cooks");
        let other = source_asset(17, 17);
        let foreign = engine_core::sha256::digest(&other.bytes);
        assert_ne!(
            foreign, [0_u8; 32],
            "the swapped digest is real and nonzero"
        );

        // The review's own doctoring shape: the source ROW replaced,
        // the artifact untouched (the row swap is pure manifest text).
        let original_row = pair
            .manifest
            .lines()
            .find(|line| line.starts_with("source-sha256: "))
            .expect("the fixture's source row reads");
        let foreign_row = format!("source-sha256: {}", hex(&foreign));
        assert_ne!(original_row, foreign_row.as_str());
        let mut swapped = pair.clone();
        swapped.manifest = pair.manifest.replace(original_row, &foreign_row);

        // 1. THE KITCHEN refuses (the typed publication law — every
        // validate-only seam runs this one door): the earlier laws
        // PASS (a real nonzero digest is well-formed), so the
        // source-claim law is the refusal's OWN cause.
        let error = validate_cooked_pair(&swapped.manifest, &swapped.artifact, Some(pair.digest))
            .expect_err("the swapped source claim refuses at the kitchen");
        match &error {
            CookError::Malformed(detail) => {
                assert!(
                    detail.contains("source-sha256") && detail.contains("level zero"),
                    "the refusal names the source row and the level-zero law (got '{detail}')"
                );
                assert!(
                    detail.contains("cannot certify"),
                    "the refusal states its own scope (got '{detail}')"
                );
            }
            other => panic!("the swapped claim refuses as Malformed (got {other})"),
        }
        // THE HONEST PAIR passes the same kitchen (the control).
        validate_cooked_pair(&pair.manifest, &pair.artifact, Some(pair.digest))
            .expect("the honest pair passes the kitchen");

        // 2. THE PAIRED WRITER refuses and the destination stands.
        let dir = std::env::temp_dir();
        let path = dir.join(format!("cook-source-claim-{}.manifest", std::process::id()));
        write_cooked_manifest(&path, &pair).expect("the honest manifest writes");
        let refused = write_cooked_manifest(&path, &swapped)
            .expect_err("the swapped pair refuses at the manifest writer");
        assert!(
            matches!(refused, CookError::Malformed(_)),
            "the writer refusal is the kitchen's own (got {refused})"
        );
        assert_eq!(
            std::fs::read_to_string(&path).expect("the destination reads back"),
            pair.manifest,
            "the refused manifest write displaced nothing"
        );

        // 3. The claim law DIRECT — the borrowed level-zero span, the
        // honest manifest against it passes; the swapped one refuses.
        let levels = u32::from_le_bytes(pair.artifact[24..28].try_into().unwrap()) as usize;
        let payload_start = (COOK_HEADER_BYTES + COOK_LEVEL_ROW_BYTES * levels as u64) as usize;
        let level_zero = &pair.artifact[payload_start..payload_start + 65 * 65 * 4];
        validate_source_claim(&pair.manifest, level_zero).expect("the honest claim holds");
        assert!(validate_source_claim(&swapped.manifest, level_zero).is_err());
        let _ = std::fs::remove_file(&path);

        // 4. The class ORDER stays distinct: the ALL-ZERO placeholder
        // class refuses at the values law (unchanged), BEFORE the
        // claim law can run.
        let zero_row = format!("source-sha256: {}", hex(&[0_u8; 32]));
        let zeroed = pair.manifest.replace(original_row, &zero_row);
        assert_ne!(zeroed, pair.manifest);
        assert!(
            validate_cook_manifest_values(&zeroed, &pair.artifact).is_err(),
            "the all-zero placeholder still refuses at the values law"
        );

        // 5. THE MEASUREMENT PANEL (printed, never asserted — the E2
        // discipline): the source-claim pass hashes the level-zero
        // span EXACTLY ONCE (the 512² rung: 1,048,576 B — a BORROWED
        // slice, no copy, no second whole-artifact traversal; the v2
        // digest pass stands alone). VmHWM beside the window.
        let big = source_asset(512, 512);
        let big_cooked = cook_asset(&big, &source_identity(&big)).expect("the 512² cooks");
        let peak_before = peak_resident_kib();
        validate_cooked_pair(
            &big_cooked.manifest,
            &big_cooked.artifact,
            Some(big_cooked.digest),
        )
        .expect("the honest 512² pair passes");
        let peak_after = peak_resident_kib();
        println!(
            "D2A: the source-claim law at 512×512 — claim pass hashes {} B (level \
              zero, borrowed; ONE pass), window peak resident {} → {} KiB (VmHWM where \
              the OS exposes it; printed, never an asserted pin)",
            512 * 512 * 4,
            peak_before
                .map(|kib| kib.to_string())
                .unwrap_or_else(|| "unavailable".into()),
            peak_after
                .map(|kib| kib.to_string())
                .unwrap_or_else(|| "unavailable".into()),
        );
    }

    /// THE LEVEL-ZERO PRESERVATION LAW at every role and shape (the
    /// desktop review's spec correction, witnessed): the artifact's
    /// RGBA8 level zero IS the authored base, byte for byte, at all
    /// FOUR roles (the generator's own base passthrough) — so the
    /// manifest's provenance row is re-derivable at every publication
    /// seam, and the kitchen's source-claim law holds on honest
    /// pairs everywhere. The PRINTED panel is the corrected §9.2
    /// figure source (MEASURED at head): the 100-B floor (72 header +
    /// 24 level row + 4 texel — every role at 1×1), WorldMaterial's
    /// full chain (8×8: 4 levels, 508 B), the single-level roles (8×8:
    /// 1 level, 352 B), odd shapes (33×17, 45×27 — the 45×27 rung's
    /// artifact length IS the golden fixture's 6,556 B).
    #[test]
    fn the_level_zero_preserves_the_source_base_at_every_role_and_pins_the_spec_table() {
        let roles = [
            TextureRole::WorldMaterial,
            TextureRole::PixelArt,
            TextureRole::GlyphAtlas,
            TextureRole::ProceduralSceneAlbedo,
        ];
        for role in roles {
            for (width, height) in [(1_u32, 1_u32), (8, 8), (33, 17), (45, 27)] {
                let mut source = source_asset(width, height);
                source.role = role;
                let cooked =
                    cook_asset(&source, &source_identity(&source)).expect("the source cooks");
                // The whole publication law runs on the honest pair.
                let digest =
                    validate_cooked_pair(&cooked.manifest, &cooked.artifact, Some(cooked.digest))
                        .expect("the honest pair passes the kitchen");
                assert_eq!(digest, cooked.digest);
                // LEVEL ZERO IS THE BASE — byte for byte, every role.
                let loaded = load_cooked_artifact_bytes(&cooked.artifact, Some(cooked.digest))
                    .expect("the artifact loads");
                assert_eq!(
                    loaded.asset.bytes, source.bytes,
                    "{role:?} {width}×{height}: level zero preserves the base byte-for-byte"
                );
                // The claim law holds at the validated span.
                let levels =
                    u32::from_le_bytes(cooked.artifact[24..28].try_into().unwrap()) as usize;
                let payload_start =
                    (COOK_HEADER_BYTES + COOK_LEVEL_ROW_BYTES * levels as u64) as usize;
                let packed = (width * height * 4) as usize;
                validate_source_claim(
                    &cooked.manifest,
                    &cooked.artifact[payload_start..payload_start + packed],
                )
                .expect("the honest claim holds at the level-zero span");
                // The corrected table's exact figures (MEASURED).
                let expected_levels = if role == TextureRole::WorldMaterial {
                    1 + width.max(height).ilog2()
                } else {
                    1
                };
                assert_eq!(
                    levels as u32, expected_levels,
                    "{role:?} {width}×{height}: the plan's depth"
                );
                let chain_payload: u64 = (0..expected_levels)
                    .map(|level| {
                        let w = (width >> level).max(1) as u64;
                        let h = (height >> level).max(1) as u64;
                        w * h * 4
                    })
                    .sum();
                assert_eq!(
                    cooked.artifact.len() as u64,
                    COOK_HEADER_BYTES
                        + COOK_LEVEL_ROW_BYTES * expected_levels as u64
                        + chain_payload,
                    "{role:?} {width}×{height}: the artifact is header + rows + payload"
                );
                println!(
                    "D2A §9.2: {role:?} {width}×{height} levels={levels} bytes={} \
                      base_identical=true",
                    cooked.artifact.len()
                );
            }
        }
    }
}
