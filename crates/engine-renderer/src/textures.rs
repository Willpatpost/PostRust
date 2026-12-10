//! Static, device-local textures. Creation and the complete transfer happen
//! before the first frame. Each image owns exactly one allocation — since
//! P5 R3 (A20) an IMAGE-ONLY one: the staging tail is retired and the bytes
//! ride the shared staging pool (the per-texture combined allocation
//! survives only as the pool-unavailable fallback, verbatim).
//!
//! ══════════════════ THE G5 COLOR & SAMPLING CONTRACT ══════════════════
//! (review-audit R2, lane G5; the decisions live in
//! `docs/engineering-excellence/DECISION-G5-color-and-sampling.md`)
//!
//! The contract every authored texture enters through, stated before any
//! asset work (the audit's requirement):
//!
//! 1. INPUT SEMANTICS are per texture ([`ColorSemantics`]): authored sRGB
//!    color uploads `R8G8B8A8_SRGB` and the hardware decodes at sample
//!    time (RGB only — alpha passes through); linear data uploads
//!    `R8G8B8A8_UNORM` and passes through. Exactly one decode, at the
//!    sampling boundary; the lit shader's `textureSample` receives linear
//!    light on every path.
//! 2. LIGHTING and HDR intermediates are linear (the Era-1
//!    R16G16B16A16_SFLOAT chain); the post composite's tonemap output is
//!    display-referred linear in [0, 1].
//! 3. PRECISELY ONE display transfer per supported surface format and
//!    color space ([`DisplayTransfer`], [`display_transfer_for`]): a plain
//!    UNORM attachment under `SRGB_NONLINEAR` presentation is encoded by
//!    the post shader; an `_SRGB` attachment is encoded by the hardware
//!    on write. Overlays/HUD blend display-referred values AFTER the
//!    transfer ([`overlay_source_over`] is the reference); clears are
//!    linear ambient (input space).
//! 4. SAMPLER POLICY per asset class ([`TextureRole`],
//!    [`plan_texture_upload`]): world materials get offline mip chains +
//!    trilinear; pixel art and the glyph atlas keep nearest at a single
//!    level; the procedural scene set is the D-G5-1 grandfather (linear
//!    data, nearest, single level — byte-identical device behavior).
//! 5. OFFLINE MIP CHAINS respect the semantics ([`generate_mip_chain`]):
//!    an sRGB checker downsamples in LINEAR light (decode → box →
//!    encode); linear data boxes directly. Fixed operation order,
//!    deterministic.

use super::ffi::types;
use super::staging::{FlushDisposition, FlushMode, StagingBatch};
use super::{RendererError, VulkanContext, find_memory_type, with_upload_commands};
// The contract's pure functions speak Vulkan format/color-space enums;
// re-export `vk` so consumers (and the color-contract witnesses) can
// name them without a direct ash dependency.
pub use ash::vk;
// The ash Handle trait — the L3g seam's ffi→ash handle conversions read
// through it (the ffi side's `from_raw` is inherent on the
// transcriptions; no conflict — the L3a pattern).
use ash::vk::Handle;

// ═════════════════ the contract's types and pure functions ═════════════════
// (no Vulkan state — every item here is CPU-verifiable; the tests in
// tests/color_contract.rs are the lane's witnesses)

/// Per-texture INPUT color semantics — what the authored BYTES mean,
/// decided before authoring (audit R2). The semantics choose the image
/// FORMAT, and the format carries the decode: an sRGB view's
/// `textureSample` returns linear RGB (the hardware applies the
/// conversion at the sampling boundary — RGB only; alpha is not a color
/// and passes through undecoded), a UNORM view returns the bytes scaled
/// by 1/255 unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSemantics {
    /// Authored sRGB color bytes (photographed or painted art): decode
    /// once, at sample time, through the sRGB view format.
    Srgb,
    /// Numbers that are already linear light (masks, data maps, the
    /// procedural scene set per D-G5-1, glyph coverage): no decode, ever.
    LinearData,
}

/// The Khronos-specified sRGB→linear conversion — the implicit transfer
/// `VkColorSpaceKHR::SRGB_NONLINEAR` assigns to the application (the
/// piecewise form: the linear segment below 0.04045, the 2.4-power
/// curve above). This is the REFERENCE the swatch witnesses and the
/// mip generator measure against; Vulkan performs exactly this curve
/// when sampling an `_SRGB` view.
pub fn srgb_decode_unit(encoded: f32) -> f32 {
    if encoded <= 0.04045 {
        encoded / 12.92
    } else {
        let scaled = (encoded + 0.055) / 1.055;
        scaled.powf(2.4)
    }
}

/// The exact inverse — the IEC 61966-2-1 inverse EOTF (the OETF), the
/// ENCODE a plain UNORM attachment under `SRGB_NONLINEAR` presentation
/// requires before its store (post.wgsl's `presentation_encode` mirrors
/// this; an `_SRGB` attachment's hardware write applies the same curve).
/// Defined on [0, 1]; callers clamp.
pub fn srgb_encode_unit(linear: f32) -> f32 {
    if linear <= 0.0031308 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

/// The ONE display transfer a (surface format, color space) pair
/// requires. `None` marks an unsupported pair — the surface ladder
/// refuses those fail-visibly rather than silently skipping or doubling
/// the transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayTransfer {
    /// The application encodes linear→sRGB in the shader before the
    /// store (the plain-UNORM + `SRGB_NONLINEAR` presentation path —
    /// post.wgsl's `presentation_encode`).
    ShaderSrgbEncode,
    /// The attachment's `_SRGB` format encodes on write; the shader
    /// stays linear (hardware-side).
    HardwareSrgbWrite,
}

/// THE display-transfer accounting: which single transfer each
/// supported (format, color space) pair requires. The supported
/// presentation set is explicit — anything else is a typed refusal at
/// surface pick, never a silent first-available guess.
pub fn display_transfer_for(
    format: vk::Format,
    color_space: vk::ColorSpaceKHR,
) -> Option<DisplayTransfer> {
    if color_space != vk::ColorSpaceKHR::SRGB_NONLINEAR {
        // The EXT swapchain-colorspace arms (linear etc.) need their own
        // transfer definitions — refused until that work exists.
        return None;
    }
    match format {
        vk::Format::B8G8R8A8_UNORM
        | vk::Format::R8G8B8A8_UNORM
        | vk::Format::A8B8G8R8_UNORM_PACK32 => Some(DisplayTransfer::ShaderSrgbEncode),
        vk::Format::B8G8R8A8_SRGB
        | vk::Format::R8G8B8A8_SRGB
        | vk::Format::A8B8G8R8_SRGB_PACK32 => Some(DisplayTransfer::HardwareSrgbWrite),
        _ => None,
    }
}

/// The presentation ladder's supported swapchain formats, in preference
/// order: the classic 24-bit surfaces whose transfer the shader-encoded
/// post generation performs.
pub const SUPPORTED_SURFACE_FORMATS: [vk::Format; 3] = [
    vk::Format::B8G8R8A8_UNORM,
    vk::Format::R8G8B8A8_UNORM,
    vk::Format::A8B8G8R8_UNORM_PACK32,
];

/// §3.3 (the sRGB post generation): the ladder's sRGB-ATTACHMENT tier —
/// the `*_SRGB` surfaces the no-encode post generation serves, in the
/// UNORM tier's own preference order. Admitted ONLY when no plain-UNORM
/// pair is offered (the additive property: a surface offering both
/// keeps its exact UNORM pick and the encode generation, so every
/// existing consumer's path is unchanged).
pub const SUPPORTED_SURFACE_SRGB_FORMATS: [vk::Format; 3] = [
    vk::Format::B8G8R8A8_SRGB,
    vk::Format::R8G8B8A8_SRGB,
    vk::Format::A8B8G8R8_SRGB_PACK32,
];

/// The surface-format DECISION (the ladder replacing "prefer BGRA8
/// UNORM + sRGB nonlinear, else take whatever is first"): scan the
/// surface's offered pairs for the first supported format under
/// `SRGB_NONLINEAR`, and refuse — naming what was offered and the
/// remaining follow-up arm — when no supported pair exists. Pure: the
/// CPU witnesses exercise the whole table; `pick_surface_format`
/// routes through this.
///
/// §3.3: the ladder's SECOND tier — the `*_SRGB` attachments the
/// no-encode post generation serves (the hardware-write transfer),
/// scanned only after the plain-UNORM tier misses. This is the
/// refusal narrowing DECISION-G5's contract item 3 records: before
/// the second generation existed, an sRGB-attachment-ONLY surface
/// refused fail-visibly rather than double-encode; now it composes,
/// with exactly one transfer (the hardware's write-side encode).
pub fn surface_format_decision(
    available: &[(vk::Format, vk::ColorSpaceKHR)],
) -> Result<(vk::Format, vk::ColorSpaceKHR, DisplayTransfer), RendererError> {
    if available.is_empty() {
        return Err(RendererError::Vulkan("surface has no formats".into()));
    }
    for preferred in SUPPORTED_SURFACE_FORMATS {
        if available.iter().any(|(format, space)| {
            *format == preferred && *space == vk::ColorSpaceKHR::SRGB_NONLINEAR
        }) {
            return Ok((
                preferred,
                vk::ColorSpaceKHR::SRGB_NONLINEAR,
                DisplayTransfer::ShaderSrgbEncode,
            ));
        }
    }
    // §3.3: the sRGB-attachment tier — the no-encode post
    // generation's pairs (the hardware encodes on write; the shader
    // stays linear), admitted only when the plain-UNORM tier found
    // nothing.
    for preferred in SUPPORTED_SURFACE_SRGB_FORMATS {
        if available.iter().any(|(format, space)| {
            *format == preferred && *space == vk::ColorSpaceKHR::SRGB_NONLINEAR
        }) {
            return Ok((
                preferred,
                vk::ColorSpaceKHR::SRGB_NONLINEAR,
                DisplayTransfer::HardwareSrgbWrite,
            ));
        }
    }
    Err(RendererError::Vulkan(format!(
        "no supported surface pair: the presentation contract supports {:?} or {:?} \
         + SRGB_NONLINEAR (the shader-encoded and hardware-write post generations); \
         non-sRGB-nonlinear color spaces are refused until their transfer definitions \
         exist; offered {available:?}",
        SUPPORTED_SURFACE_FORMATS, SUPPORTED_SURFACE_SRGB_FORMATS
    )))
}

/// The presented BYTE for a display-referred linear value on the plain
/// UNORM presentation path (the shader-side transfer): encode, then
/// quantize to the attachment's 8 bits (round to nearest — the
/// documented quantization; deterministic).
pub fn presented_byte_unorm(linear: f32) -> u8 {
    quantize_to_u8(srgb_encode_unit(linear.clamp(0.0, 1.0)))
}

/// The presented BYTE on the `_SRGB` attachment path (the
/// hardware-side write transfer): the same Khronos curve and the same
/// quantization — the CONTRACT is that both presentation paths present
/// identical bytes for the same linear value.
pub fn presented_byte_srgb_attachment(linear: f32) -> u8 {
    quantize_to_u8(srgb_encode_unit(linear.clamp(0.0, 1.0)))
}

/// Round-to-nearest 8-bit quantization of a [0, 1] value (the
/// attachment store's documented rounding; fixed, deterministic).
fn quantize_to_u8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The overlay/HUD blend REFERENCE — the exact equation the overlay
/// pipeline state and `overlay_atlas.wgsl`'s `fs_main` implement:
/// source-over with the fragment's output alpha (`lum · tint.a`) as the
/// source alpha, `SRC_ALPHA`/`ONE_MINUS_SRC_ALPHA` on RGB, `ONE`/`ZERO`
/// on alpha. `dst` is the display-referred framebuffer value under the
/// glyph; `coverage` is the sampled atlas luminance (a discarded
/// zero-coverage fragment never blends — the caller's `lum == 0.0`
/// case). HUD tints are display-referred (D-G5-2): this blend happens
/// AFTER the display transfer, in presented space.
pub fn overlay_source_over(dst: [f32; 4], tint: [f32; 4], coverage: f32) -> [f32; 4] {
    let src_a = coverage * tint[3];
    [
        tint[0] * src_a + dst[0] * (1.0 - src_a),
        tint[1] * src_a + dst[1] * (1.0 - src_a),
        tint[2] * src_a + dst[2] * (1.0 - src_a),
        src_a,
    ]
}

/// The asset-class sampler policy (audit R2: trilinear for world
/// materials, nearest kept for pixel art and the glyph atlas).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetSamplerPolicy {
    /// `NEAREST`/`NEAREST`/`NEAREST` at a single mip level — the glyph
    /// atlas, pixel art, and the procedural set (D-G5-1).
    Nearest,
    /// `LINEAR`/`LINEAR`/`MIPMAP_LINEAR` over an offline mip chain —
    /// world materials under minification.
    Trilinear,
}

/// The asset class a texture enters the contract as — the role that
/// fixes its semantics, filtering and mip chain BEFORE the bytes are
/// authored (the G4 scene-roles integration is the intended carrier;
/// the planner is the pure table both read).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureRole {
    /// A world-material albedo: authored sRGB color, full offline mip
    /// chain, trilinear filtering.
    WorldMaterial,
    /// Pixel art: authored sRGB color, single level, nearest (native
    /// texel scale by construction).
    PixelArt,
    /// The glyph atlas: R8 coverage (display-referred data, no color
    /// decode — the R8 upload itself lives in descriptors.rs),
    /// single level, nearest. The role pins the POLICY.
    GlyphAtlas,
    /// The procedural scene set — D-G5-1's grandfather: linear data
    /// (authored by fixed linear arithmetic in proc_texture.rs),
    /// single level, nearest. Exactly today's device behavior; every
    /// capture/digest pin preserved.
    ProceduralSceneAlbedo,
}

/// One texture's planned upload: the semantics-chosen format, the mip
/// chain depth, and the sampler policy — everything the upload site and
/// the sampler pool need, derived ONCE from the role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureUploadPlan {
    pub semantics: ColorSemantics,
    pub format: vk::Format,
    pub mip_levels: u32,
    pub filtering: AssetSamplerPolicy,
}

/// The role → plan table (pure; the CPU witnesses pin it, the corner
/// attach path consumes it, and G4's per-texture roles will feed it
/// from scene data).
pub fn plan_texture_upload(role: TextureRole, extent: (u32, u32)) -> TextureUploadPlan {
    let (semantics, filtering, full_chain) = match role {
        TextureRole::WorldMaterial => (ColorSemantics::Srgb, AssetSamplerPolicy::Trilinear, true),
        TextureRole::PixelArt => (ColorSemantics::Srgb, AssetSamplerPolicy::Nearest, false),
        TextureRole::GlyphAtlas => (
            ColorSemantics::LinearData,
            AssetSamplerPolicy::Nearest,
            false,
        ),
        TextureRole::ProceduralSceneAlbedo => (
            ColorSemantics::LinearData,
            AssetSamplerPolicy::Nearest,
            false,
        ),
    };
    let mip_levels = if full_chain {
        extent.0.max(extent.1).max(1).ilog2() + 1
    } else {
        1
    };
    TextureUploadPlan {
        semantics,
        format: semantics.vulkan_format(),
        mip_levels,
        filtering,
    }
}

impl ColorSemantics {
    /// The RGBA8 image format carrying these bytes: the `_SRGB` view
    /// (hardware decode at sample) for authored color, plain UNORM for
    /// linear data.
    pub fn vulkan_format(self) -> vk::Format {
        match self {
            ColorSemantics::Srgb => vk::Format::R8G8B8A8_SRGB,
            ColorSemantics::LinearData => vk::Format::R8G8B8A8_UNORM,
        }
    }

    /// Decodes one RGBA8 texel to linear floats in [0, 1] — the exact
    /// value the sampling boundary yields for these bytes under these
    /// semantics (the mip generator's per-tap decode; RGB through the
    /// transfer for sRGB color, alpha linear always).
    pub fn decode_texel(self, texel: [u8; 4]) -> [f32; 4] {
        let unit = |byte: u8| byte as f32 / 255.0;
        match self {
            ColorSemantics::Srgb => [
                srgb_decode_unit(unit(texel[0])),
                srgb_decode_unit(unit(texel[1])),
                srgb_decode_unit(unit(texel[2])),
                unit(texel[3]),
            ],
            ColorSemantics::LinearData => [
                unit(texel[0]),
                unit(texel[1]),
                unit(texel[2]),
                unit(texel[3]),
            ],
        }
    }

    /// Encodes linear floats in [0, 1] back to the texel's byte form
    /// (round to nearest) — the inverse of [`Self::decode_texel`] up to
    /// quantization.
    pub fn encode_texel(self, linear: [f32; 4]) -> [u8; 4] {
        match self {
            ColorSemantics::Srgb => [
                quantize_to_u8(srgb_encode_unit(linear[0].clamp(0.0, 1.0))),
                quantize_to_u8(srgb_encode_unit(linear[1].clamp(0.0, 1.0))),
                quantize_to_u8(srgb_encode_unit(linear[2].clamp(0.0, 1.0))),
                quantize_to_u8(linear[3].clamp(0.0, 1.0)),
            ],
            ColorSemantics::LinearData => [
                quantize_to_u8(linear[0]),
                quantize_to_u8(linear[1]),
                quantize_to_u8(linear[2]),
                quantize_to_u8(linear[3]),
            ],
        }
    }
}

/// One offline-generated mip level: its extent (Vulkan's floor-halving
/// arithmetic: level k is `max(1, base >> k)`) and its tightly packed
/// RGBA8 texels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MipLevel {
    pub extent: vk::Extent2D,
    pub texels: Vec<u8>,
}

/// Generates the FULL offline mip chain for a base RGBA8 image under
/// the given semantics — the 2×2 box filter per level, in LINEAR light
/// for sRGB color (decode each tap, average, re-encode: an sRGB
/// checker's level-1 texel is the linear average 0.5 re-encoded, byte
/// 188, not the encoded-space average 128) and directly for linear
/// data. Fixed operation order — `((a + b) + c) + d) · 0.25` per
/// channel, taps in raster order — identical bytes on every platform.
/// Level extents follow Vulkan's floor rule, so every box's 2×2 taps
/// always sit inside the previous level (an odd tail texel is dropped,
/// never replicated — power-of-two shapes are exact). Refuses a
/// malformed base TYPED — a length that does not match the extent
/// (RENDER-02: no assert-panic on the public attach path; this is
/// the defense-in-depth half behind the admission cross-check, which
/// refuses a mismatched texel size device-free before anything is
/// built).
pub fn generate_mip_chain(
    semantics: ColorSemantics,
    extent: vk::Extent2D,
    base_texels: &[u8],
) -> Result<Vec<MipLevel>, RendererError> {
    let tightly_packed = (extent.width as usize) * (extent.height as usize) * 4;
    if base_texels.len() != tightly_packed {
        return Err(RendererError::Vulkan(format!(
            "a mip chain's base level is {} bytes but its extent {extent:?} \
             tightly packs {} (RGBA8, 4 B/texel) — the base and the extent \
             disagree on the texel size (author 4-byte RGBA8 texels)",
            base_texels.len(),
            tightly_packed
        )));
    }
    let mut chain = vec![MipLevel {
        extent,
        texels: base_texels.to_vec(),
    }];
    let levels = extent.width.max(extent.height).max(1).ilog2() + 1;
    for level in 1..levels as usize {
        let prev = &chain[level - 1];
        // Level k's extent follows Vulkan's floor rule against the
        // BASE extent (never the previous level's, which would compound
        // rounding at odd tails).
        let level_extent = vk::Extent2D {
            width: (extent.width >> level).max(1),
            height: (extent.height >> level).max(1),
        };
        let mut texels =
            Vec::with_capacity((level_extent.width * level_extent.height * 4) as usize);
        for y in 0..level_extent.height {
            for x in 0..level_extent.width {
                let tap = |dx: u32, dy: u32| -> [u8; 4] {
                    let px = (2 * x + dx).min(prev.extent.width - 1);
                    let py = (2 * y + dy).min(prev.extent.height - 1);
                    let index = ((py * prev.extent.width + px) * 4) as usize;
                    [
                        prev.texels[index],
                        prev.texels[index + 1],
                        prev.texels[index + 2],
                        prev.texels[index + 3],
                    ]
                };
                let a = semantics.decode_texel(tap(0, 0));
                let b = semantics.decode_texel(tap(1, 0));
                let c = semantics.decode_texel(tap(0, 1));
                let d = semantics.decode_texel(tap(1, 1));
                let average =
                    |channel: usize| ((a[channel] + b[channel]) + (c[channel] + d[channel])) * 0.25;
                let averaged = [average(0), average(1), average(2), average(3)];
                texels.extend_from_slice(&semantics.encode_texel(averaged));
            }
        }
        chain.push(MipLevel {
            extent: level_extent,
            texels,
        });
    }
    Ok(chain)
}

/// The chain's exact device-local storage: the sum of every level's
/// texel bytes (the residency-budget surface's mip accounting — for a
/// large square texture this is ~4/3 of the base level; see
/// D-G5-4 and `mip_chain_overhead_ratio`).
pub fn mip_chain_storage_bytes(chain: &[MipLevel]) -> u64 {
    chain.iter().map(|level| level.texels.len() as u64).sum()
}

/// The residency-budget estimate the audit asks to be documented: the
/// chain's storage BEYOND the base level, as a fraction of the base —
/// 1/3 · (1 − 4^-(levels−1)) for a square power-of-two shape (a 256²
/// RGBA8 chain: 87,380 B overhead on a 262,144 B base = 33.33%).
pub fn mip_chain_overhead_ratio(chain: &[MipLevel]) -> f64 {
    let base = chain.first().map_or(0.0, |level| level.texels.len() as f64);
    if base == 0.0 {
        return 0.0;
    }
    (mip_chain_storage_bytes(chain) as f64 - base) / base
}

/// The texture upload domain's texel sizes: R8 and RGBA8 in both the
/// plain-UNORM and the sRGB form (G5: the `_SRGB` view is the
/// per-texture semantics' decode carrier — same 4 bytes per texel, the
/// hardware applies the conversion at the sampling boundary).
pub(crate) fn texel_bytes(format: vk::Format) -> Result<u64, RendererError> {
    match format {
        vk::Format::R8_UNORM => Ok(1),
        vk::Format::R8G8B8A8_UNORM | vk::Format::R8G8B8A8_SRGB => Ok(4),
        _ => Err(RendererError::Vulkan("unsupported texture format".into())),
    }
}

#[derive(Default)]
pub struct Texture {
    pub image: vk::Image,
    pub memory: vk::DeviceMemory,
    pub view: vk::ImageView,
    pub format: vk::Format,
    pub extent: vk::Extent2D,
    pub(crate) allocation_bytes: u64,
}

impl Texture {
    /// Uploads tightly packed R8 or RGBA8 UNORM texels. The image owns
    /// exactly one IMAGE-ONLY device-local allocation (P5 R3: the
    /// temporary transfer buffer's permanent tail is retired — the
    /// bytes stage through the shared pool and the reported
    /// `allocation_bytes` is the image's own memory requirement). The
    /// single-shot form opens its own batch and waits inline — one
    /// submit, one fence, one wait (the construction atlas's shape).
    /// On a device that cannot back the pool, the retained per-object
    /// path runs instead (see [`Self::upload_unpooled`]).
    pub(crate) fn upload(
        ctx: &VulkanContext,
        format: vk::Format,
        extent: vk::Extent2D,
        texels: &[u8],
    ) -> Result<Self, RendererError> {
        // T16 §5.1: the typed begin — `Ok(None)` is the per-object
        // fallback (sticky unsupported-memory, or a TRANSIENT
        // pressure failure that retries the backing next call); a
        // device error at the pool propagates (never masked).
        let mut batch = ctx.begin_staging_batch()?;
        match &mut batch {
            Some(batch) => {
                let texture = Self::upload_pooled(batch, ctx, format, extent, texels)?;
                // T16/T03: the flush's TYPED disposition — the
                // cleanup decision depends on whether the batch is
                // PENDING.
                match batch.flush(FlushMode::InlineWait) {
                    FlushDisposition::Completed => Ok(texture),
                    // Nothing pending references the destination (the
                    // submit failed, or the wait proved completion
                    // before a poll surfaced device health): today's
                    // destroy is correct.
                    FlushDisposition::NotSubmitted(error) => {
                        // The partial texture must not survive its
                        // never-submitted upload.
                        let mut texture = texture;
                        texture.destroy(ctx);
                        Err(error)
                    }
                    // T03 §3.3 — THE IN-FLIGHT-DESTINATION RULE (the
                    // textures.rs:41–48 hazard, the audit's cleanest
                    // existing form): the batch IS in flight and the
                    // destination is registered with the ticket's
                    // QUARANTINE (the flush moved it) — a submitted
                    // copy may still reference the image. Do NOT
                    // destroy; the quarantine releases the handles
                    // when the ticket completes (the drain sweep) or
                    // at the teardown's classified idle. The error
                    // propagates; the abandoned `texture` value
                    // carries no destructor, so the handles live on
                    // under the quarantine's ownership exactly once.
                    FlushDisposition::SubmittedUnwaited { error, .. } => Err(error),
                    // Structurally impossible: only the Deferred arm
                    // constructs this variant, and no wait runs here.
                    FlushDisposition::Deferred { .. } => {
                        unreachable!("an InlineWait flush never defers")
                    }
                }
            }
            None => Self::upload_unpooled(ctx, format, extent, texels),
        }
    }

    /// The BATCHED form (the attach path's one-submit shape): stages
    /// the texels and records the copy into the CALLER'S batch — the
    /// flush (and its fence) belongs to the caller, so a whole build's
    /// textures ride ONE submission. Only reachable with a live batch
    /// (the pool exists — no fallback arm needed here).
    pub(crate) fn upload_in(
        batch: &mut StagingBatch<'_>,
        ctx: &VulkanContext,
        format: vk::Format,
        extent: vk::Extent2D,
        texels: &[u8],
    ) -> Result<Self, RendererError> {
        Self::upload_pooled(batch, ctx, format, extent, texels)
    }

    /// The shared validation prefix (the retained path's own, verbatim
    /// in behavior): the format's texel size, the tight-packing check,
    /// and the device's format/usage support at the requested extent.
    /// Since G5 the format domain includes `R8G8B8A8_SRGB` (authored
    /// sRGB color — the per-texture semantics' decode carrier).
    fn validate_upload(
        ctx: &VulkanContext,
        format: vk::Format,
        extent: vk::Extent2D,
        texels: &[u8],
    ) -> Result<(), RendererError> {
        let bytes_per_pixel = texel_bytes(format)?;
        let pixels = u64::from(extent.width) * u64::from(extent.height);
        if texels.is_empty() || pixels.checked_mul(bytes_per_pixel) != Some(texels.len() as u64) {
            return Err(RendererError::Vulkan(
                "expected tightly packed, nonempty texture".into(),
            ));
        }
        Self::validate_extent(ctx, format, extent)
    }

    /// The validation prefix's device half on its own (R10's chunked
    /// creation path): the format's texel size is the caller's fact
    /// (the whole byte length it plans to reproduce through tiles),
    /// so this half checks only the device's format/usage support at
    /// the requested extent — the same query
    /// [`Self::validate_upload`] makes.
    fn validate_extent(
        ctx: &VulkanContext,
        format: vk::Format,
        extent: vk::Extent2D,
    ) -> Result<(), RendererError> {
        let usage = vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED;
        // SAFETY: the physical device is live; query the exact tiling and usage.
        let limits = unsafe {
            ctx.instance.get_physical_device_image_format_properties(
                ctx.physical_device,
                format,
                vk::ImageType::TYPE_2D,
                vk::ImageTiling::OPTIMAL,
                usage,
                vk::ImageCreateFlags::empty(),
            )
        }
        .map_err(|e| RendererError::vk(e, "texture image format/usage"))?;
        if extent.width > limits.max_extent.width || extent.height > limits.max_extent.height {
            return Err(RendererError::Vulkan(
                "texture exceeds device format extent".into(),
            ));
        }
        Ok(())
    }

    /// R10 (the chunked attach arm's creation half): the pooled
    /// image WITHOUT any staging — the shared validation prefix plus
    /// the image-only DEVICE_LOCAL allocation and the view (the
    /// `upload_pooled` creation steps, extracted so a texture larger
    /// than a staging chunk can create its image WHOLE and stage its
    /// ROW TILES across the chunks — see
    /// [`crate::resource_growth::plan_tiled_copies`]). Partial-
    /// failure safe (the tracked handles release on any step's
    /// failure, the same closure discipline).
    pub(crate) fn create_pooled_image(
        ctx: &VulkanContext,
        format: vk::Format,
        extent: vk::Extent2D,
        total_bytes: u64,
    ) -> Result<Self, RendererError> {
        // The shared validation prefix's two halves, re-stated for
        // the chunked caller (which knows the WHOLE byte length the
        // tiles will reproduce): the tight-packing arithmetic and
        // the device's format/usage support at the requested extent.
        let bytes_per_pixel = texel_bytes(format)?;
        let pixels = u64::from(extent.width) * u64::from(extent.height);
        if total_bytes == 0 || pixels.checked_mul(bytes_per_pixel) != Some(total_bytes) {
            return Err(RendererError::Vulkan(
                "expected tightly packed, nonempty texture".into(),
            ));
        }
        Self::create_image_levels(ctx, format, extent, 1)
    }

    /// The pooled image-creation CORE (§3.2: the single-level and mip
    /// forms share it — a second real consumer earns the split): the
    /// device's format/usage support at the requested extent, the
    /// IMAGE-ONLY device-local allocation, and the view over every
    /// level. The byte-length packing contract is the CALLER's (the
    /// single-level form's whole-extent tight packing; the mip form's
    /// per-level floor-rule/tight-packing validation). Partial-failure
    /// safe (the tracked handles release on any step's failure, the
    /// same closure discipline).
    fn create_image_levels(
        ctx: &VulkanContext,
        format: vk::Format,
        extent: vk::Extent2D,
        mip_levels: u32,
    ) -> Result<Self, RendererError> {
        Self::validate_extent(ctx, format, extent)?;
        let usage = vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED;
        let mut texture = Self {
            format,
            extent,
            ..Default::default()
        };
        let image_extent = vk::Extent3D {
            width: extent.width,
            height: extent.height,
            depth: 1,
        };
        // SAFETY: handles are owned immediately, released on every exit below.
        let result = (|| unsafe {
            let info = vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(format)
                .extent(image_extent)
                .mip_levels(mip_levels)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(usage)
                .sharing_mode(vk::SharingMode::EXCLUSIVE);
            texture.image = ctx
                .device
                .create_image(&info, None)
                .map_err(|e| RendererError::vk(e, "create texture image"))?;
            let image_req = ctx.device.get_image_memory_requirements(texture.image);
            // P5 R3: IMAGE-ONLY — the staging tail is retired. The
            // bytes ride the pool's HOST_VISIBLE backing (transfers
            // need no mapping of the destination), so the allocation
            // is the image's own requirement in plain DEVICE_LOCAL
            // memory (the hardware-strategy discipline: the pool is
            // primary on every device with any HOST_VISIBLE type — all
            // of them, per Vulkan's minimum guarantees).
            let memory_type = find_memory_type(
                ctx,
                image_req.memory_type_bits,
                // L3g seam (design §9): resources.rs is migrated —
                // its flags face is ffi; this file keeps its ash
                // currency, so the request converts at this edge
                // (value-identical). Collapses at textures.rs's
                // own landing.
                types::MemoryPropertyFlags::from_raw(
                    vk::MemoryPropertyFlags::DEVICE_LOCAL.as_raw(),
                ),
            )
            .ok_or_else(|| RendererError::NoDevice("no DEVICE_LOCAL texture memory".into()))?;
            let alloc = vk::MemoryAllocateInfo::default()
                .memory_type_index(memory_type)
                .allocation_size(image_req.size);
            texture.memory = ctx
                .allocate_memory(&alloc)
                .map_err(|e| RendererError::vk(e, "allocate texture image memory"))?;
            ctx.texture_allocations
                .set(ctx.texture_allocations.get() + 1);
            texture.allocation_bytes = image_req.size;
            ctx.device
                .bind_image_memory(texture.image, texture.memory, 0)
                .map_err(|e| RendererError::vk(e, "bind texture image"))?;
            let view_info = vk::ImageViewCreateInfo::default()
                .image(texture.image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(format)
                .subresource_range(
                    vk::ImageSubresourceRange::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .level_count(mip_levels)
                        .layer_count(1),
                );
            texture.view = ctx
                .device
                .create_image_view(&view_info, None)
                .map_err(|e| RendererError::vk(e, "create texture view"))?;
            Ok(())
        })();
        if let Err(e) = result {
            texture.destroy(ctx);
            return Err(e);
        }
        Ok(texture)
    }

    /// The POOLED upload (P5 R3, design §4.3): the image-only
    /// allocation plus one staged region and one recorded copy in the
    /// caller's batch — the recorded command sequence (the barrier
    /// pair around the buffer→image copy) is the per-object path's
    /// own, verbatim; only the copy's SOURCE is the shared backing.
    fn upload_pooled(
        batch: &mut StagingBatch<'_>,
        ctx: &VulkanContext,
        format: vk::Format,
        extent: vk::Extent2D,
        texels: &[u8],
    ) -> Result<Self, RendererError> {
        let mut texture = Self::create_pooled_image(ctx, format, extent, texels.len() as u64)?;
        // L3i seam (design §9): staging.rs migrated — its record face
        // is ffi; this file keeps its ash currency (the Texture's own
        // handles), so the extent's local + the handles convert at
        // these edges (value-identical raw seams). Collapses at
        // textures.rs's own landing (its Texture/MipLevel fields flip
        // with it).
        let image_extent = types::Extent3D {
            width: extent.width,
            height: extent.height,
            depth: 1,
        };
        // The staged region + the recorded copy (the barrier pair
        // and the tightly packed copy live in the batch's replay
        // log — executed at the batch's one submit).
        let result = (|| {
            let region = batch.stage(texels)?;
            batch.record_texture_copy(
                types::Image::from_raw(texture.image.as_raw()),
                image_extent,
                region,
            );
            // T03 §3.3: the destination registers with the open
            // batch — on a `SubmittedUnwaited` flush the registration
            // moves to the ticket's quarantine (the caller is then
            // forbidden to destroy the texture: a submitted copy may
            // still reference the image); on every other disposition
            // the registration is discarded (the caller owns it).
            // The handles are the seam above's (named at the extent's
            // local).
            batch.register_destination(super::staging::StagingDestination::Image {
                image: types::Image::from_raw(texture.image.as_raw()),
                memory: types::DeviceMemory::from_raw(texture.memory.as_raw()),
                view: types::ImageView::from_raw(texture.view.as_raw()),
            });
            Ok(())
        })();
        if let Err(e) = result {
            texture.destroy(ctx);
            return Err(e);
        }
        Ok(texture)
    }

    /// The RETAINED per-object upload — the pre-R3 path, verbatim
    /// (the combined image-and-staging allocation, the permanent
    /// tail it reports, and the `cmd_update_buffer` fallback for
    /// unmappable VRAM): the POOL-UNAVAILABLE arm only (a device
    /// with no HOST_VISIBLE|HOST_COHERENT staging memory — none per
    /// Vulkan's minimum guarantees, so on every conformant device
    /// the pooled path above runs and the tails read zero). Kept so
    /// the hardware-strategy choice stays explicit and reviewable
    /// and a non-conformant device keeps exactly its pre-R3
    /// behavior.
    fn upload_unpooled(
        ctx: &VulkanContext,
        format: vk::Format,
        extent: vk::Extent2D,
        texels: &[u8],
    ) -> Result<Self, RendererError> {
        // The shared validation prefix, verbatim (the format domain
        // includes the sRGB view since G5 — see [`texel_bytes`]).
        Self::validate_upload(ctx, format, extent, texels)?;
        let usage = vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED;
        let mut texture = Self {
            format,
            extent,
            ..Default::default()
        };
        let mut staging = vk::Buffer::null();
        let size = texels.len() as u64;
        let image_extent = vk::Extent3D {
            width: extent.width,
            height: extent.height,
            depth: 1,
        };
        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(1)
            .layer_count(1);
        // SAFETY: handles are owned immediately, released on every exit below.
        // The temporary buffer outlives the copy fence; only the image/view and
        // their single backing allocation survive initialization.
        let result = (|| unsafe {
            let info = vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(format)
                .extent(image_extent)
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(usage)
                .sharing_mode(vk::SharingMode::EXCLUSIVE);
            texture.image = ctx
                .device
                .create_image(&info, None)
                .map_err(|e| RendererError::vk(e, "create texture image"))?;
            let buffer_info = vk::BufferCreateInfo::default()
                .size(size.next_multiple_of(4))
                .usage(vk::BufferUsageFlags::TRANSFER_SRC | vk::BufferUsageFlags::TRANSFER_DST)
                .sharing_mode(vk::SharingMode::EXCLUSIVE);
            staging = ctx
                .device
                .create_buffer(&buffer_info, None)
                .map_err(|e| RendererError::vk(e, "create texture staging buffer"))?;
            let image_req = ctx.device.get_image_memory_requirements(texture.image);
            let stage_req = ctx.device.get_buffer_memory_requirements(staging);
            let granularity = ctx
                .instance
                .get_physical_device_properties(ctx.physical_device)
                .limits
                .buffer_image_granularity;
            let overflow = || RendererError::Vulkan("texture allocation size overflow".into());
            let stage_offset = image_req
                .size
                .checked_next_multiple_of(stage_req.alignment.max(granularity))
                .ok_or_else(overflow)?;
            texture.allocation_bytes = stage_offset
                .checked_add(stage_req.size)
                .ok_or_else(overflow)?;
            let compatible = image_req.memory_type_bits & stage_req.memory_type_bits;
            let local = vk::MemoryPropertyFlags::DEVICE_LOCAL;
            let mapped_type = find_memory_type(
                ctx,
                compatible,
                // L3g seam (design §9): resources.rs is migrated —
                // its flags face is ffi; this file keeps its ash
                // currency, so the request converts at this edge
                // (value-identical). Collapses at textures.rs's
                // own landing.
                types::MemoryPropertyFlags::from_raw(
                    (local
                        | vk::MemoryPropertyFlags::HOST_VISIBLE
                        | vk::MemoryPropertyFlags::HOST_COHERENT)
                        .as_raw(),
                ),
            );
            let memory_type = mapped_type
                .or_else(|| {
                    find_memory_type(
                        ctx,
                        compatible,
                        types::MemoryPropertyFlags::from_raw(local.as_raw()),
                    )
                })
                .ok_or_else(|| {
                    RendererError::NoDevice("no compatible DEVICE_LOCAL texture memory".into())
                })?;
            let alloc = vk::MemoryAllocateInfo::default()
                .memory_type_index(memory_type)
                .allocation_size(texture.allocation_bytes);
            texture.memory = ctx
                .allocate_memory(&alloc)
                .map_err(|e| RendererError::vk(e, "allocate texture image and staging memory"))?;
            ctx.texture_allocations
                .set(ctx.texture_allocations.get() + 1);
            // P5 R0 (§9.4, the attach/upload census): the PERMANENT
            // staging tail — this texture's single device-local
            // allocation carries the staging buffer's bytes (plus
            // the alignment padding before it) forever, dead VRAM
            // after the one copy. Recorded for the census row; the
            // subtraction is total-ordered by construction
            // (`allocation_bytes` = the image requirement rounded up
            // to the staging alignment, plus the staging size).
            // POOLED DEVICES NEVER REACH HERE (R3 retires the tail).
            ctx.record_texture_staging_tail(
                texture.allocation_bytes.saturating_sub(image_req.size),
            );
            ctx.device
                .bind_image_memory(texture.image, texture.memory, 0)
                .map_err(|e| RendererError::vk(e, "bind texture image"))?;
            ctx.device
                .bind_buffer_memory(staging, texture.memory, stage_offset)
                .map_err(|e| RendererError::vk(e, "bind texture staging buffer"))?;
            if mapped_type.is_some() {
                let dst = ctx
                    .device
                    .map_memory(
                        texture.memory,
                        stage_offset,
                        size,
                        vk::MemoryMapFlags::empty(),
                    )
                    .map_err(|e| RendererError::vk(e, "map texture staging buffer"))?;
                std::ptr::copy_nonoverlapping(texels.as_ptr(), dst.cast(), texels.len());
                ctx.device.unmap_memory(texture.memory);
            }
            with_upload_commands(ctx, |cmd| {
                // L3g seam (design §9): with_upload_commands
                // hands its ffi command buffer; this file
                // still records through the ash veneer — the
                // handle converts at this edge (value-
                // identical). Collapses at textures.rs's own
                // landing.
                let cmd = vk::CommandBuffer::from_raw(cmd.as_raw());
                if mapped_type.is_none() {
                    // On devices with unmappable VRAM, UpdateBuffer stages host
                    // bytes in command storage. Vulkan requires word alignment
                    // and at most 64 KiB per update.
                    let whole = texels.len() / 4 * 4;
                    for (i, chunk) in texels[..whole].chunks(65536).enumerate() {
                        ctx.device
                            .cmd_update_buffer(cmd, staging, (i * 65536) as u64, chunk);
                    }
                    if whole < texels.len() {
                        let mut last = [0; 4];
                        last[..texels.len() - whole].copy_from_slice(&texels[whole..]);
                        ctx.device
                            .cmd_update_buffer(cmd, staging, whole as u64, &last);
                    }
                }
                let barrier = vk::ImageMemoryBarrier::default()
                    .image(texture.image)
                    .subresource_range(range)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
                // Queue submission makes coherent host writes visible. The
                // transfer dependency covers the UpdateBuffer path as well.
                let staging_ready = vk::MemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_READ);
                ctx.device.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::DependencyFlags::empty(),
                    &[staging_ready],
                    &[],
                    &[barrier
                        .old_layout(vk::ImageLayout::UNDEFINED)
                        .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                        .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)],
                );
                let copy = vk::BufferImageCopy::default()
                    .image_extent(image_extent)
                    .image_subresource(
                        vk::ImageSubresourceLayers::default()
                            .aspect_mask(vk::ImageAspectFlags::COLOR)
                            .layer_count(1),
                    );
                ctx.device.cmd_copy_buffer_to_image(
                    cmd,
                    staging,
                    texture.image,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &[copy],
                );
                ctx.device.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::FRAGMENT_SHADER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[barrier
                        .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                        .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                        .dst_access_mask(vk::AccessFlags::SHADER_READ)],
                );
            })?;
            let view_info = vk::ImageViewCreateInfo::default()
                .image(texture.image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(format)
                .subresource_range(range);
            texture.view = ctx
                .device
                .create_image_view(&view_info, None)
                .map_err(|e| RendererError::vk(e, "create texture view"))?;
            Ok(())
        })();
        // SAFETY: upload is complete, failed before submission, or device lost.
        unsafe { ctx.device.destroy_buffer(staging, None) };
        if let Err(e) = result {
            texture.destroy(ctx);
            return Err(e);
        }
        Ok(texture)
    }

    /// The OFFLINE-AUTHORED asset upload's RETAINED per-object form
    /// (G5, audit R2): a full mip chain into ONE image —
    /// `chain.len()` levels (level 0 is the base), one barrier pair
    /// spanning the whole chain, and ONE `cmd_copy_buffer_to_image`
    /// with one region per level (each at its own staging offset and
    /// `mip_level`). Since §3.2 this is the FALLBACK arm, exactly
    /// [`Self::upload_unpooled`]'s discipline: the POOL-UNAVAILABLE
    /// device (no HOST_VISIBLE|HOST_COHERENT backing type) and the
    /// CHUNKED attach (whose R10 row tiler is single-level — a chain
    /// cannot tile) keep this own-submit shape; every attach served
    /// by the pool rides [`Self::upload_mip_chain_in`] instead — the
    /// same command sequence through the shared batch's ONE
    /// submission (the differential oracle in `staging.rs`'s test
    /// battery pins the plans' equality). The chain's extents must
    /// follow Vulkan's floor rule — level k is `max(1, base >> k)` —
    /// with tightly packed per-level texels; a malformed chain is a
    /// typed refusal, never a runtime shape guess.
    pub(crate) fn upload_mip_chain(
        ctx: &VulkanContext,
        format: vk::Format,
        chain: &[MipLevel],
    ) -> Result<Self, RendererError> {
        let bytes_per_pixel = texel_bytes(format)?;
        let Some(base) = chain.first() else {
            return Err(RendererError::Vulkan(
                "expected a nonempty mip chain".into(),
            ));
        };
        // The floor-rule extents and per-level tight packing, checked
        // once up front (the generator produces exactly this shape).
        let mut packed = Vec::with_capacity(chain.len());
        let mut offset: u64 = 0;
        for (level, mip) in chain.iter().enumerate() {
            let expected = vk::Extent2D {
                width: (base.extent.width >> level).max(1),
                height: (base.extent.height >> level).max(1),
            };
            let texels = mip.texels.len() as u64;
            if mip.extent.width != expected.width
                || mip.extent.height != expected.height
                || texels
                    != u64::from(mip.extent.width) * u64::from(mip.extent.height) * bytes_per_pixel
            {
                return Err(RendererError::Vulkan(
                    "mip chain level breaks the floor-halving/tight-packing contract".into(),
                ));
            }
            packed.push(offset);
            // BufferImageCopy offsets must be 4-byte aligned; RGBA8
            // levels already are, R8 tails round up (the padding is
            // never read as texels).
            offset = (offset + texels).next_multiple_of(4);
        }
        let total = offset;
        // The device support check, at the base extent, for the chain's
        // format (the same query [`Self::validate_upload`] makes).
        let usage = vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED;
        // SAFETY: the physical device is live; query the exact tiling and usage.
        let limits = unsafe {
            ctx.instance.get_physical_device_image_format_properties(
                ctx.physical_device,
                format,
                vk::ImageType::TYPE_2D,
                vk::ImageTiling::OPTIMAL,
                usage,
                vk::ImageCreateFlags::empty(),
            )
        }
        .map_err(|e| RendererError::vk(e, "texture image format/usage"))?;
        if base.extent.width > limits.max_extent.width
            || base.extent.height > limits.max_extent.height
        {
            return Err(RendererError::Vulkan(
                "texture exceeds device format extent".into(),
            ));
        }
        let mut texture = Self {
            format,
            extent: base.extent,
            ..Default::default()
        };
        let mut staging = vk::Buffer::null();
        let size = total;
        let image_extent = vk::Extent3D {
            width: base.extent.width,
            height: base.extent.height,
            depth: 1,
        };
        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(chain.len() as u32)
            .layer_count(1);
        // SAFETY: handles are owned immediately, released on every exit below.
        // The temporary buffer outlives the copy fence; only the image/view and
        // their single backing allocation survive initialization.
        let result = (|| unsafe {
            let info = vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(format)
                .extent(image_extent)
                .mip_levels(chain.len() as u32)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(usage)
                .sharing_mode(vk::SharingMode::EXCLUSIVE);
            texture.image = ctx
                .device
                .create_image(&info, None)
                .map_err(|e| RendererError::vk(e, "create texture image"))?;
            let buffer_info = vk::BufferCreateInfo::default()
                .size(size)
                .usage(vk::BufferUsageFlags::TRANSFER_SRC | vk::BufferUsageFlags::TRANSFER_DST)
                .sharing_mode(vk::SharingMode::EXCLUSIVE);
            staging = ctx
                .device
                .create_buffer(&buffer_info, None)
                .map_err(|e| RendererError::vk(e, "create texture staging buffer"))?;
            let image_req = ctx.device.get_image_memory_requirements(texture.image);
            let stage_req = ctx.device.get_buffer_memory_requirements(staging);
            let granularity = ctx
                .instance
                .get_physical_device_properties(ctx.physical_device)
                .limits
                .buffer_image_granularity;
            let overflow = || RendererError::Vulkan("texture allocation size overflow".into());
            let stage_offset = image_req
                .size
                .checked_next_multiple_of(stage_req.alignment.max(granularity))
                .ok_or_else(overflow)?;
            texture.allocation_bytes = stage_offset
                .checked_add(stage_req.size)
                .ok_or_else(overflow)?;
            let compatible = image_req.memory_type_bits & stage_req.memory_type_bits;
            let local = vk::MemoryPropertyFlags::DEVICE_LOCAL;
            let mapped_type = find_memory_type(
                ctx,
                compatible,
                // L3g seam (design §9): resources.rs is migrated —
                // its flags face is ffi; this file keeps its ash
                // currency, so the request converts at this edge
                // (value-identical). Collapses at textures.rs's
                // own landing.
                types::MemoryPropertyFlags::from_raw(
                    (local
                        | vk::MemoryPropertyFlags::HOST_VISIBLE
                        | vk::MemoryPropertyFlags::HOST_COHERENT)
                        .as_raw(),
                ),
            );
            let memory_type = mapped_type
                .or_else(|| {
                    find_memory_type(
                        ctx,
                        compatible,
                        types::MemoryPropertyFlags::from_raw(local.as_raw()),
                    )
                })
                .ok_or_else(|| {
                    RendererError::NoDevice("no compatible DEVICE_LOCAL texture memory".into())
                })?;
            let alloc = vk::MemoryAllocateInfo::default()
                .memory_type_index(memory_type)
                .allocation_size(texture.allocation_bytes);
            texture.memory = ctx
                .allocate_memory(&alloc)
                .map_err(|e| RendererError::vk(e, "allocate texture image and staging memory"))?;
            ctx.texture_allocations
                .set(ctx.texture_allocations.get() + 1);
            // P5 R0 (§9.4): the retained combined allocation's permanent
            // staging tail, recorded for the census row (the same
            // attribution the single-level retained path reports).
            ctx.record_texture_staging_tail(
                texture.allocation_bytes.saturating_sub(image_req.size),
            );
            ctx.device
                .bind_image_memory(texture.image, texture.memory, 0)
                .map_err(|e| RendererError::vk(e, "bind texture image"))?;
            ctx.device
                .bind_buffer_memory(staging, texture.memory, stage_offset)
                .map_err(|e| RendererError::vk(e, "bind texture staging buffer"))?;
            if mapped_type.is_some() {
                let dst = ctx
                    .device
                    .map_memory(
                        texture.memory,
                        stage_offset,
                        size,
                        vk::MemoryMapFlags::empty(),
                    )
                    .map_err(|e| RendererError::vk(e, "map texture staging buffer"))?;
                // The whole chain, level by level at the planned offsets
                // (the 4-alignment padding between R8 levels is left as
                // the buffer's zero-initialized bytes — never read).
                for (mip, buffer_offset) in chain.iter().zip(&packed) {
                    std::ptr::copy_nonoverlapping(
                        mip.texels.as_ptr(),
                        dst.byte_add(*buffer_offset as usize).cast(),
                        mip.texels.len(),
                    );
                }
                ctx.device.unmap_memory(texture.memory);
            }
            with_upload_commands(ctx, |cmd| {
                // L3g seam (design §9): with_upload_commands
                // hands its ffi command buffer; this file
                // still records through the ash veneer — the
                // handle converts at this edge (value-
                // identical). Collapses at textures.rs's own
                // landing.
                let cmd = vk::CommandBuffer::from_raw(cmd.as_raw());
                if mapped_type.is_none() {
                    // On devices with unmappable VRAM, UpdateBuffer stages
                    // host bytes in command storage (word-aligned, 64 KiB
                    // per update — the single-level path's own fallback,
                    // applied over the whole packed chain).
                    for (mip, buffer_offset) in chain.iter().zip(&packed) {
                        let mut remaining = mip.texels.len();
                        let mut copied = 0usize;
                        while remaining > 0 {
                            let chunk = remaining.min(65536) / 4 * 4;
                            if chunk == 0 {
                                let mut last = [0; 4];
                                last[..remaining].copy_from_slice(&mip.texels[copied..]);
                                ctx.device.cmd_update_buffer(
                                    cmd,
                                    staging,
                                    buffer_offset + copied as u64,
                                    &last,
                                );
                                break;
                            }
                            ctx.device.cmd_update_buffer(
                                cmd,
                                staging,
                                buffer_offset + copied as u64,
                                &mip.texels[copied..copied + chunk],
                            );
                            copied += chunk;
                            remaining -= chunk;
                        }
                    }
                }
                let barrier = vk::ImageMemoryBarrier::default()
                    .image(texture.image)
                    .subresource_range(range)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
                // Queue submission makes coherent host writes visible. The
                // transfer dependency covers the UpdateBuffer path as well.
                let staging_ready = vk::MemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_READ);
                ctx.device.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::DependencyFlags::empty(),
                    &[staging_ready],
                    &[],
                    &[barrier
                        .old_layout(vk::ImageLayout::UNDEFINED)
                        .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                        .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)],
                );
                // ONE copy with one region per level: each level's staging
                // offset, extent, and mip level — the chain's whole content
                // in a single command.
                let regions: Vec<vk::BufferImageCopy> = chain
                    .iter()
                    .zip(&packed)
                    .enumerate()
                    .map(|(level, (mip, buffer_offset))| {
                        vk::BufferImageCopy::default()
                            .buffer_offset(*buffer_offset)
                            .image_extent(vk::Extent3D {
                                width: mip.extent.width,
                                height: mip.extent.height,
                                depth: 1,
                            })
                            .image_subresource(
                                vk::ImageSubresourceLayers::default()
                                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                                    .mip_level(level as u32)
                                    .layer_count(1),
                            )
                    })
                    .collect();
                ctx.device.cmd_copy_buffer_to_image(
                    cmd,
                    staging,
                    texture.image,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &regions,
                );
                ctx.device.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::FRAGMENT_SHADER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[barrier
                        .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                        .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                        .dst_access_mask(vk::AccessFlags::SHADER_READ)],
                );
            })?;
            let view_info = vk::ImageViewCreateInfo::default()
                .image(texture.image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(format)
                .subresource_range(range);
            texture.view = ctx
                .device
                .create_image_view(&view_info, None)
                .map_err(|e| RendererError::vk(e, "create texture view"))?;
            Ok(())
        })();
        // SAFETY: upload is complete, failed before submission, or device lost.
        unsafe { ctx.device.destroy_buffer(staging, None) };
        if let Err(e) = result {
            texture.destroy(ctx);
            return Err(e);
        }
        Ok(texture)
    }

    /// IDEA-BOARD §3.2 — the BATCHED mip-chain form: the chain's whole
    /// packed layout staged through the caller's shared pool and ONE
    /// [`StagingRecord::TextureCopyMips`] record (mip level +
    /// per-level offsets — the pooled per-level copies), so the chain
    /// rides the attach's ONE submission instead of its own. The
    /// executed command sequence is the retained form's own, verbatim
    /// (the barrier pair spanning every level + ONE
    /// `cmd_copy_buffer_to_image` with one region per level); the
    /// staged BYTES are each level's texels at the SAME relative
    /// offsets — byte-identical device contents (the differential
    /// oracle in `staging.rs`'s test battery). The retained form
    /// remains the POOL-UNAVAILABLE arm (and the chunked attach's),
    /// exactly [`Self::upload_unpooled`]'s discipline.
    pub(crate) fn upload_mip_chain_in(
        batch: &mut StagingBatch<'_>,
        ctx: &VulkanContext,
        format: vk::Format,
        chain: &[MipLevel],
    ) -> Result<Self, RendererError> {
        let bytes_per_pixel = texel_bytes(format)?;
        let Some(base) = chain.first() else {
            return Err(RendererError::Vulkan(
                "expected a nonempty mip chain".into(),
            ));
        };
        // The floor-rule extents and tight packing, checked through
        // the SHARED planner (the retained form's own contract — a
        // malformed chain refuses typed, device-free, before anything
        // is built).
        // L3i seam (design §9): staging.rs migrated — the planner's
        // and the batch's extent faces are ffi; this file keeps its
        // ash currency (MipLevel's own extent), so the base extent
        // converts ONCE here (value-identical — the identical u32
        // fields) and rides every staging call below; the chain's own
        // extents stay this file's (create_image_levels' face).
        // Collapses at textures.rs's own landing (MipLevel's extent
        // flips with it).
        let base_extent = types::Extent2D {
            width: base.extent.width,
            height: base.extent.height,
        };
        let planned =
            super::staging::plan_mip_levels(base_extent, chain.len() as u32, bytes_per_pixel);
        for (mip, plan) in chain.iter().zip(&planned) {
            if mip.extent.width != plan.extent.width
                || mip.extent.height != plan.extent.height
                || mip.texels.len() as u64 != plan.len
            {
                return Err(RendererError::Vulkan(
                    "mip chain level breaks the floor-halving/tight-packing contract".into(),
                ));
            }
        }
        let mut texture = Self::create_image_levels(ctx, format, base.extent, chain.len() as u32)?;
        let result = (|| {
            let slices: Vec<&[u8]> = chain.iter().map(|mip| mip.texels.as_slice()).collect();
            let region = batch.stage_mip_chain(bytes_per_pixel, base_extent, &slices)?;
            // L3i seam (design §9): the record's handles convert at
            // this edge (value-identical raw seams) — the seam named
            // at the base extent's local above; collapses at
            // textures.rs's own landing.
            batch.record_texture_mip_chain(
                types::Image::from_raw(texture.image.as_raw()),
                base_extent,
                chain.len() as u32,
                bytes_per_pixel,
                region,
            );
            // T03 §3.3: the destination registers with the open
            // batch — on a `SubmittedUnwaited` flush the registration
            // moves to the ticket's quarantine (the single-level
            // pooled form's own discipline).
            batch.register_destination(super::staging::StagingDestination::Image {
                image: types::Image::from_raw(texture.image.as_raw()),
                memory: types::DeviceMemory::from_raw(texture.memory.as_raw()),
                view: types::ImageView::from_raw(texture.view.as_raw()),
            });
            Ok(())
        })();
        if let Err(e) = result {
            texture.destroy(ctx);
            return Err(e);
        }
        Ok(texture)
    }

    pub(crate) fn destroy(&mut self, ctx: &VulkanContext) {
        // Ownership reset first (the manifest's Ownership rule): the
        // take moves the handles out and leaves a null-default self,
        // so these are the texture's only releases.
        let texture = std::mem::take(self);
        // SAFETY: idle or partial init. Every caller is an error path
        // on a never-installed texture (the never-submitted upload
        // rule) or a state teardown after `device_wait_idle` (the
        // destruction-order manifest in `vulkan.rs`, the guarantor);
        // the handles are this texture's own, and Vulkan accepts
        // null handles in these destructors, so a partial init
        // releases only what was created, exactly once.
        unsafe {
            ctx.device.destroy_image_view(texture.view, None);
            ctx.device.destroy_image(texture.image, None);
            ctx.device.free_memory(texture.memory, None);
        }
    }
}

/// IDEA-BOARD §3.2 — the chain's exact STAGED demand: the packed
/// layout's total (every level's bytes plus the 4-alignment padding
/// between them — [`staging::plan_mip_levels`]'s last range end), the
/// bytes the pooled form reserves for the whole chain at attach. The
/// residency accounting's [`mip_chain_storage_bytes`] sums the raw
/// texel bytes; THIS is the transfer-side demand (identical for RGBA8
/// chains — 4-byte texels never pad — one alignment quantum per odd
/// R8 tail).
pub(crate) fn mip_chain_staged_bytes(
    format: vk::Format,
    chain: &[MipLevel],
) -> Result<u64, RendererError> {
    let bytes_per_pixel = texel_bytes(format)?;
    let Some(base) = chain.first() else {
        return Err(RendererError::Vulkan(
            "expected a nonempty mip chain".into(),
        ));
    };
    // L3i seam (design §9): the planner's extent face is ffi — the
    // base extent converts here (value-identical; the seam upload_mip_chain_in
    // names, same collapse landing).
    Ok(super::staging::plan_mip_levels(
        types::Extent2D {
            width: base.extent.width,
            height: base.extent.height,
        },
        chain.len() as u32,
        bytes_per_pixel,
    )
    .last()
    .map_or(0, |level| level.offset + level.len))
}

/// The scene's sampler pool (G5: the ASSET SAMPLER POLICY's serving
/// surface). One immutable NEAREST sampler is created with the pool
/// (a solid white border lets solid rectangles use the same shader,
/// VBO and draw order as glyphs); the TRILINEAR sampler for world
/// materials is created LAZILY at the first
/// [`AssetSamplerPolicy::Trilinear`] request, so a scene whose every
/// role samples nearest — today's procedural set — creates exactly the
/// one sampler it always did and the census is unchanged.
#[derive(Default)]
pub struct SamplerPool {
    nearest: vk::Sampler,
    trilinear: vk::Sampler,
    address: vk::SamplerAddressMode,
}
impl SamplerPool {
    pub(crate) fn new(ctx: &VulkanContext) -> Result<Self, RendererError> {
        Self::with_address_mode(ctx, vk::SamplerAddressMode::CLAMP_TO_BORDER)
    }
    pub(super) fn with_address_mode(
        ctx: &VulkanContext,
        address: vk::SamplerAddressMode,
    ) -> Result<Self, RendererError> {
        let info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::NEAREST)
            .min_filter(vk::Filter::NEAREST)
            .mipmap_mode(vk::SamplerMipmapMode::NEAREST)
            .address_mode_u(address)
            .address_mode_v(address)
            .address_mode_w(address)
            .border_color(vk::BorderColor::FLOAT_OPAQUE_WHITE);
        // SAFETY: one live device owns this sampler until descriptor teardown.
        let nearest = unsafe { ctx.device.create_sampler(&info, None) }
            .map_err(|e| RendererError::vk(e, "create texture sampler"))?;
        ctx.sampler_creations.set(ctx.sampler_creations.get() + 1);
        Ok(Self {
            nearest,
            trilinear: vk::Sampler::null(),
            address,
        })
    }
    /// Serves the planned policy's sampler (the contract's sampler
    /// table): the nearest sampler for [`AssetSamplerPolicy::Nearest`]
    /// (the glyph atlas, pixel art, and the procedural set), the
    /// trilinear sampler — `LINEAR`/`LINEAR`/`MIPMAP_LINEAR` over the
    /// offline chain, the pool's own address mode — for world
    /// materials, created on first request.
    pub(crate) fn ensure_for(
        &mut self,
        ctx: &VulkanContext,
        policy: AssetSamplerPolicy,
    ) -> Result<vk::Sampler, RendererError> {
        match policy {
            AssetSamplerPolicy::Nearest => Ok(self.nearest),
            AssetSamplerPolicy::Trilinear => {
                if self.trilinear == vk::Sampler::null() {
                    let info = vk::SamplerCreateInfo::default()
                        .mag_filter(vk::Filter::LINEAR)
                        .min_filter(vk::Filter::LINEAR)
                        .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                        .address_mode_u(self.address)
                        .address_mode_v(self.address)
                        .address_mode_w(self.address)
                        .border_color(vk::BorderColor::FLOAT_OPAQUE_WHITE);
                    // SAFETY: one live device owns this sampler until
                    // descriptor teardown (destroyed with the pool).
                    self.trilinear = unsafe { ctx.device.create_sampler(&info, None) }
                        .map_err(|e| RendererError::vk(e, "create texture sampler"))?;
                    ctx.sampler_creations.set(ctx.sampler_creations.get() + 1);
                }
                Ok(self.trilinear)
            }
        }
    }
    pub(crate) fn nearest(&self) -> vk::Sampler {
        self.nearest
    }
    pub(crate) fn destroy(&mut self, ctx: &VulkanContext) {
        // SAFETY: no descriptors are in flight, null is a valid no-op.
        unsafe {
            ctx.device
                .destroy_sampler(std::mem::take(&mut self.nearest), None);
            ctx.device
                .destroy_sampler(std::mem::take(&mut self.trilinear), None);
        };
    }
}
