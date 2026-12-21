//! Static, device-local textures. Creation and the complete transfer happen
//! before the first frame. Each image owns exactly one allocation — since
//! P5 R3 (A20) an IMAGE-ONLY one: the staging tail is retired and the bytes
//! ride the shared staging pool (the per-texture combined allocation
//! survives only as the pool-unavailable fallback, verbatim).
//!
//! ══════════════════ THE G5 COLOR & SAMPLING CONTRACT ══════════════════
//! (review-audit R2, lane G5; the decisions live in
//! `docs/engineering-excellence/DECISIONS.md#g5-color-and-sampling`)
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
// The capture witness's crate-reachable ffi face — the residue sweep's
// re-export surface: the transcription's composite-alpha flags, named
// directly now that the historical `vk` module wrapper is retired and
// the witness is re-pointed at the ffi types. The three constants below
// complete the measured flag set (the transcription names only OPAQUE,
// which was the src-side surface's whole use; the witness's policy
// battery names the other three — the registry's own bits). Named items
// only; the ffi tree stays private.

impl types::CompositeAlphaFlagsKHR {
    pub const PRE_MULTIPLIED: Self = Self::from_raw(0x2);
    pub const POST_MULTIPLIED: Self = Self::from_raw(0x4);
    pub const INHERIT: Self = Self::from_raw(0x8);
}

// The transcription carries the bits, not ash's Debug sugar. The
// composite-alpha policy struct derives Debug for its witnesses, so the
// flags get ash's exact `debug_flags` rendering here: known names joined
// with " | ", then any unknown remainder in binary (ash's fallback).
impl core::fmt::Debug for types::CompositeAlphaFlagsKHR {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut accum = u64::from(self.as_raw());
        let mut first = true;
        for (bit, name) in [
            (Self::OPAQUE.as_raw(), "OPAQUE"),
            (Self::PRE_MULTIPLIED.as_raw(), "PRE_MULTIPLIED"),
            (Self::POST_MULTIPLIED.as_raw(), "POST_MULTIPLIED"),
            (Self::INHERIT.as_raw(), "INHERIT"),
        ] {
            let bit = u64::from(bit);
            if bit != 0 && accum & bit == bit {
                if !first {
                    f.write_str(" | ")?;
                }
                f.write_str(name)?;
                first = false;
                accum &= !bit;
            }
        }
        if accum != 0 {
            if !first {
                f.write_str(" | ")?;
            }
            write!(f, "{accum:b}")?;
        }
        Ok(())
    }
}

// The disclosure class's ffi access (L3k — through this module's
// re-export chain, lib.rs:56): the three transcription types the
// CONTRACT's pure-function faces speak (the format/color-space/extent
// enums — what the flip moved these faces to). The integration
// witnesses (tests/color_contract.rs, tests/scene_replacement.rs) and
// scene_description.rs's in-file generator test name them here — the
// re-export is their only crate-reachable route (the ffi tree itself
// stays private: vulkan.rs's `mod ffi`). L3l adds the ONE handle type
// outside the vulkan module tree that a pre-ruled consumer site names:
// `SwapchainKHR` — renderer.rs's swapchain-state initial value (the
// L3f-1 collapse's :820 edge — the lead's pre-ruled site; the state's
// own handle currency is the ffi transcription now, and this module's
// chain is the renderer's only route to it). Named items only; the
// whole-workspace tree-walk's external consumers read none of these
// (the re-export surface's census — the disclosure proof).
pub use super::ffi::types::{
    ColorSpaceKHR, CompositeAlphaFlagsKHR, Extent2D, Format, SwapchainKHR,
};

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
    format: types::Format,
    color_space: types::ColorSpaceKHR,
) -> Option<DisplayTransfer> {
    if color_space != types::ColorSpaceKHR::SRGB_NONLINEAR {
        // The EXT swapchain-colorspace arms (linear etc.) need their own
        // transfer definitions — refused until that work exists.
        return None;
    }
    match format {
        types::Format::B8G8R8A8_UNORM
        | types::Format::R8G8B8A8_UNORM
        | types::Format::A8B8G8R8_UNORM_PACK32 => Some(DisplayTransfer::ShaderSrgbEncode),
        types::Format::B8G8R8A8_SRGB
        | types::Format::R8G8B8A8_SRGB
        | types::Format::A8B8G8R8_SRGB_PACK32 => Some(DisplayTransfer::HardwareSrgbWrite),
        _ => None,
    }
}

/// The presentation ladder's supported swapchain formats, in preference
/// order: the classic 24-bit surfaces whose transfer the shader-encoded
/// post generation performs.
pub const SUPPORTED_SURFACE_FORMATS: [types::Format; 3] = [
    types::Format::B8G8R8A8_UNORM,
    types::Format::R8G8B8A8_UNORM,
    types::Format::A8B8G8R8_UNORM_PACK32,
];

/// §3.3 (the sRGB post generation): the ladder's sRGB-ATTACHMENT tier —
/// the `*_SRGB` surfaces the no-encode post generation serves, in the
/// UNORM tier's own preference order. Admitted ONLY when no plain-UNORM
/// pair is offered (the additive property: a surface offering both
/// keeps its exact UNORM pick and the encode generation, so every
/// existing consumer's path is unchanged).
pub const SUPPORTED_SURFACE_SRGB_FORMATS: [types::Format; 3] = [
    types::Format::B8G8R8A8_SRGB,
    types::Format::R8G8B8A8_SRGB,
    types::Format::A8B8G8R8_SRGB_PACK32,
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
    available: &[(types::Format, types::ColorSpaceKHR)],
) -> Result<(types::Format, types::ColorSpaceKHR, DisplayTransfer), RendererError> {
    if available.is_empty() {
        return Err(RendererError::Vulkan("surface has no formats".into()));
    }
    for preferred in SUPPORTED_SURFACE_FORMATS {
        if available.iter().any(|(format, space)| {
            *format == preferred && *space == types::ColorSpaceKHR::SRGB_NONLINEAR
        }) {
            return Ok((
                preferred,
                types::ColorSpaceKHR::SRGB_NONLINEAR,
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
            *format == preferred && *space == types::ColorSpaceKHR::SRGB_NONLINEAR
        }) {
            return Ok((
                preferred,
                types::ColorSpaceKHR::SRGB_NONLINEAR,
                DisplayTransfer::HardwareSrgbWrite,
            ));
        }
    }
    // The refusal's currencies (the flip's bounded, intentional text
    // change — seam 10's form: same codes, same refusals, same arms):
    // the two SUPPORTED tables render by their registry NAMES (the
    // transcriptions carry no Debug for the enum newtypes; the literals
    // stay tied to the tables above — the G5 contract's own words), and
    // the offered pairs render by their registry CODES (unknown formats
    // stay representable and honest).
    let offered: Vec<String> = available
        .iter()
        .map(|(format, space)| format!("{}+{}", format.as_raw(), space.as_raw()))
        .collect();
    Err(RendererError::Vulkan(format!(
        "no supported surface pair: the presentation contract supports \
         B8G8R8A8_UNORM, R8G8B8A8_UNORM, A8B8G8R8_UNORM_PACK32 or \
         B8G8R8A8_SRGB, R8G8B8A8_SRGB, A8B8G8R8_SRGB_PACK32 \
         + SRGB_NONLINEAR (the shader-encoded and hardware-write post generations); \
         non-sRGB-nonlinear color spaces are refused until their transfer definitions \
         exist; offered [{}]",
        offered.join(", ")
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
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TextureUploadPlan {
    pub semantics: ColorSemantics,
    pub format: types::Format,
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

/// R4 (owner ruling, bounded single-scene prototype): the policy
/// oracle's CONTENT identity for one [`TextureAsset`](crate::TextureAsset)
/// — the SAME derivation the upload funnels perform (the plan's format
/// and depth, the cooked chain when present, the generated chain
/// otherwise), so a slice-side policy computation and the mechanism's
/// registration agree byte for byte. A chain-bearing asset whose
/// generated chain refuses (a malformed base — the attach would refuse
/// at the same generator) digests its BASE bytes instead: total,
/// deterministic, and never compared (the attach fails before any
/// binding happens).
pub fn texture_identity_for_asset(
    asset: &crate::TextureAsset,
) -> crate::residency::TextureIdentity {
    let plan = plan_texture_upload(asset.role, (asset.extent.width, asset.extent.height));
    let format_raw = plan.format.as_raw();
    if plan.mip_levels > 1 {
        let chain: Vec<MipLevel> = match &asset.cooked {
            Some(chain) => chain.clone(),
            None => {
                match generate_mip_chain(
                    plan.semantics,
                    types::Extent2D {
                        width: asset.extent.width,
                        height: asset.extent.height,
                    },
                    &asset.bytes,
                ) {
                    Ok(chain) => chain,
                    Err(_) => {
                        return crate::residency::identity_single_level(
                            format_raw,
                            asset.extent.width,
                            asset.extent.height,
                            &asset.bytes,
                        );
                    }
                }
            }
        };
        crate::residency::identity_chain(format_raw, &chain)
    } else {
        crate::residency::identity_single_level(
            format_raw,
            asset.extent.width,
            asset.extent.height,
            &asset.bytes,
        )
    }
}

impl ColorSemantics {
    /// The RGBA8 image format carrying these bytes: the `_SRGB` view
    /// (hardware decode at sample) for authored color, plain UNORM for
    /// linear data.
    pub fn vulkan_format(self) -> types::Format {
        match self {
            ColorSemantics::Srgb => types::Format::R8G8B8A8_SRGB,
            ColorSemantics::LinearData => types::Format::R8G8B8A8_UNORM,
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
#[derive(Clone, PartialEq, Eq)]
pub struct MipLevel {
    pub extent: types::Extent2D,
    pub texels: Vec<u8>,
}

// The transcription's Extent2D carries no Debug (the flip's bounded
// text-change law), so the level's Debug states the extent as the
// width×height pair the format's own refusals print — and the texels
// by LENGTH (TextureAsset's Debug stays usable with cooked chains
// instead of flooding megabytes of bytes).
impl core::fmt::Debug for MipLevel {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("MipLevel")
            .field("extent", &(self.extent.width, self.extent.height))
            .field("texels_len", &self.texels.len())
            .finish()
    }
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
    extent: types::Extent2D,
    base_texels: &[u8],
) -> Result<Vec<MipLevel>, RendererError> {
    let tightly_packed = (extent.width as usize) * (extent.height as usize) * 4;
    if base_texels.len() != tightly_packed {
        // The extent renders as WIDTH×HEIGHT (the transcriptions carry
        // no Debug for Extent2D — the flip's bounded, intentional text
        // change — seam 10's form: same refusal, same arms, both sides
        // of the disagreement still named).
        return Err(RendererError::Vulkan(format!(
            "a mip chain's base level is {} bytes but its extent {}×{} \
             tightly packs {} (RGBA8, 4 B/texel) — the base and the extent \
             disagree on the texel size (author 4-byte RGBA8 texels)",
            base_texels.len(),
            extent.width,
            extent.height,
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
        let level_extent = types::Extent2D {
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
pub(crate) fn texel_bytes(format: types::Format) -> Result<u64, RendererError> {
    match format {
        types::Format::R8_UNORM => Ok(1),
        types::Format::R8G8B8A8_UNORM | types::Format::R8G8B8A8_SRGB => Ok(4),
        _ => Err(RendererError::Vulkan("unsupported texture format".into())),
    }
}

#[derive(Default, Clone)]
pub struct Texture {
    pub image: types::Image,
    pub memory: types::DeviceMemory,
    pub view: types::ImageView,
    pub format: types::Format,
    pub extent: types::Extent2D,
    pub(crate) allocation_bytes: u64,
    /// R4 residency prototype (ContentAddressed mode): this texture's
    /// CONTENT identity — the destroy's currency for the cache-aware
    /// release ([`crate::residency::release`]). `None` on every
    /// Off-renderer texture and on every build that has not registered
    /// yet — the landed raw-release law untouched.
    pub(crate) identity: Option<crate::residency::TextureIdentity>,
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
        format: types::Format,
        extent: types::Extent2D,
        texels: &[u8],
    ) -> Result<Self, RendererError> {
        // R4 residency intercept (ContentAddressed mode ONLY — the
        // active() gate keeps every Off renderer's upload the landed
        // path with ZERO added work): an identity HIT re-binds the
        // resident texture (nothing staged, one reference); a MISS
        // uploads as before and registers.
        if !crate::residency::active(ctx) {
            return Self::upload_uncached(ctx, format, extent, texels);
        }
        let identity = crate::residency::identity_single_level(
            format.as_raw(),
            extent.width,
            extent.height,
            texels,
        );
        if let Some(texture) = crate::residency::adopt(ctx, identity)? {
            return Ok(texture);
        }
        let mut texture = Self::upload_uncached(ctx, format, extent, texels)?;
        crate::residency::record_upload(ctx, identity, &mut texture, texels.len() as u64);
        Ok(texture)
    }

    /// The upload body (the R4 wrapper above; the landed form
    /// verbatim between the intercepts).
    fn upload_uncached(
        ctx: &VulkanContext,
        format: types::Format,
        extent: types::Extent2D,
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
                    // No submission was successfully made, so no
                    // pending copy references the destination and the
                    // partial texture can be destroyed.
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
        format: types::Format,
        extent: types::Extent2D,
        texels: &[u8],
    ) -> Result<Self, RendererError> {
        // R4 residency intercept (the `upload` wrapper's own form —
        // the pooled single-level arm; the active() gate keeps every
        // Off renderer verbatim; a hit stages NOTHING into the
        // caller's batch and takes no destination registration).
        if !crate::residency::active(ctx) {
            return Self::upload_in_uncached(batch, ctx, format, extent, texels);
        }
        let identity = crate::residency::identity_single_level(
            format.as_raw(),
            extent.width,
            extent.height,
            texels,
        );
        if let Some(texture) = crate::residency::adopt(ctx, identity)? {
            return Ok(texture);
        }
        let mut texture = Self::upload_in_uncached(batch, ctx, format, extent, texels)?;
        crate::residency::record_upload(ctx, identity, &mut texture, texels.len() as u64);
        Ok(texture)
    }

    /// The batched upload body (the R4 wrapper above; the landed form
    /// verbatim between the intercepts).
    fn upload_in_uncached(
        batch: &mut StagingBatch<'_>,
        ctx: &VulkanContext,
        format: types::Format,
        extent: types::Extent2D,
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
        format: types::Format,
        extent: types::Extent2D,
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
        format: types::Format,
        extent: types::Extent2D,
    ) -> Result<(), RendererError> {
        let usage = types::ImageUsageFlags::TRANSFER_DST | types::ImageUsageFlags::SAMPLED;
        // L3k COLLAPSED (the L3h-held face — the §3 seam 1's textures
        // riders): the context's `ffi_instance` accessor landed at the
        // context-residue landing, so this format/usage query rides our
        // instance chain — the wrapper carries the unsafe inside (the
        // manifest's Lifetime invariant: the context's own live handles);
        // the result rides UNMAPPED (the choke below keeps the
        // device-loss typing). The physical-device field is the ffi
        // transcription, so the query reads it directly.
        let limits = ctx
            .ffi_instance()
            .get_physical_device_image_format_properties(
                ctx.physical_device,
                format,
                types::ImageType::TYPE_2D,
                types::ImageTiling::OPTIMAL,
                usage,
                types::ImageCreateFlags::empty(),
            )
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
        format: types::Format,
        extent: types::Extent2D,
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
        format: types::Format,
        extent: types::Extent2D,
        mip_levels: u32,
    ) -> Result<Self, RendererError> {
        Self::validate_extent(ctx, format, extent)?;
        let usage = types::ImageUsageFlags::TRANSFER_DST | types::ImageUsageFlags::SAMPLED;
        let mut texture = Self {
            format,
            extent,
            ..Default::default()
        };
        let image_extent = types::Extent3D {
            width: extent.width,
            height: extent.height,
            depth: 1,
        };
        // SAFETY: handles are owned immediately, released on every exit below.
        let result = (|| unsafe {
            // The create-info construction is MANUAL (the L2b standing
            // law + the §4b builder-derived-count extension): the ash
            // builder chain's setters derive NOTHING (verified at the
            // ash definitions source — every setter is a plain field
            // assignment), so the pair rides its Default zeros and the
            // code states it as integers: EXCLUSIVE sharing has no
            // queue families — count 0, pointer null.
            let info = types::ImageCreateInfo {
                image_type: types::ImageType::TYPE_2D,
                format,
                extent: image_extent,
                mip_levels,
                array_layers: 1,
                samples: types::SampleCountFlags::TYPE_1,
                tiling: types::ImageTiling::OPTIMAL,
                usage,
                sharing_mode: types::SharingMode::EXCLUSIVE,
                queue_family_index_count: 0,
                p_queue_family_indices: core::ptr::null(),
                ..Default::default()
            };
            texture.image = ctx
                .ffi_device()
                .create_image(&info)
                .map_err(|e| RendererError::vk(e, "create texture image"))?;
            let image_req = ctx
                .ffi_device()
                .get_image_memory_requirements(texture.image);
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
                // L3k COLLAPSED (the L3g seam): this module's currency
                // is the ffi transcription now — the request's flags
                // are this module's own (the edge's round-trip is
                // DELETED, not accumulated — the L3b truth-up law).
                types::MemoryPropertyFlags::DEVICE_LOCAL,
            )
            .ok_or_else(|| RendererError::NoDevice("no DEVICE_LOCAL texture memory".into()))?;
            // The allocation info is the ffi transcription; the
            // context's allocate_memory wrapper takes it directly
            // (the residue sweep's same-typed handoff).
            let alloc = types::MemoryAllocateInfo {
                memory_type_index: memory_type,
                allocation_size: image_req.size,
                ..Default::default()
            };
            // The allocation result is the ffi transcription already
            // (the wrapper returns the transcribed handle), so the
            // assignment is a direct handoff.
            let memory = ctx
                .allocate_memory(&alloc)
                .map_err(|e| RendererError::vk(e, "allocate texture image memory"))?;
            texture.memory = memory;
            ctx.texture_allocations
                .set(ctx.texture_allocations.get() + 1);
            texture.allocation_bytes = image_req.size;
            ctx.ffi_device()
                .bind_image_memory(texture.image, texture.memory, 0)
                .map_err(|e| RendererError::vk(e, "bind texture image"))?;
            // The view's construction is MANUAL (same law — the
            // subresource range states its counts; the base pair rides
            // the zeros the ash builder defaulted).
            let view_info = types::ImageViewCreateInfo {
                image: texture.image,
                view_type: types::ImageViewType::TYPE_2D,
                format,
                subresource_range: types::ImageSubresourceRange {
                    aspect_mask: types::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: mip_levels,
                    base_array_layer: 0,
                    layer_count: 1,
                },
                ..Default::default()
            };
            texture.view = ctx
                .ffi_device()
                .create_image_view(&view_info)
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
        format: types::Format,
        extent: types::Extent2D,
        texels: &[u8],
    ) -> Result<Self, RendererError> {
        let mut texture = Self::create_pooled_image(ctx, format, extent, texels.len() as u64)?;
        // L3k COLLAPSED (the L3i seam — §3a row L3i-3's textures row):
        // staging.rs's record face is ffi and this module's currency is
        // ffi too, so the extent's local + the handles are SAME-TYPED
        // handoffs (the value-identical raw seams this site used to
        // convert are DELETED, not accumulated — the L3b truth-up law).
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
            batch.record_texture_copy(texture.image, image_extent, region);
            // T03 §3.3: the destination registers with the open
            // batch — on a `SubmittedUnwaited` flush the registration
            // moves to the ticket's quarantine (the caller is then
            // forbidden to destroy the texture: a submitted copy may
            // still reference the image); on every other disposition
            // the registration is discarded (the caller owns it).
            batch.register_destination(super::staging::StagingDestination::Image {
                image: texture.image,
                memory: texture.memory,
                view: texture.view,
                identity: texture.identity,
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
        format: types::Format,
        extent: types::Extent2D,
        texels: &[u8],
    ) -> Result<Self, RendererError> {
        // The shared validation prefix, verbatim (the format domain
        // includes the sRGB view since G5 — see [`texel_bytes`]).
        Self::validate_upload(ctx, format, extent, texels)?;
        let usage = types::ImageUsageFlags::TRANSFER_DST | types::ImageUsageFlags::SAMPLED;
        let mut texture = Self {
            format,
            extent,
            ..Default::default()
        };
        let mut staging = types::Buffer::null();
        let size = texels.len() as u64;
        let image_extent = types::Extent3D {
            width: extent.width,
            height: extent.height,
            depth: 1,
        };
        let range = types::ImageSubresourceRange {
            aspect_mask: types::ImageAspectFlags::COLOR,
            level_count: 1,
            layer_count: 1,
            ..Default::default()
        };
        // SAFETY: handles are owned immediately, released on every exit below.
        // The temporary buffer outlives the copy fence; only the image/view and
        // their single backing allocation survive initialization.
        let result = (|| unsafe {
            // The create-info constructions are MANUAL (the L2b law —
            // every count the ash builder derived or defaulted is
            // stated explicitly; verified at the ash definitions
            // source: the setter chains derive NOTHING, so the
            // queue-family pairs ride their Default zeros stated as
            // integers — EXCLUSIVE sharing has no queue families).
            let info = types::ImageCreateInfo {
                image_type: types::ImageType::TYPE_2D,
                format,
                extent: image_extent,
                mip_levels: 1,
                array_layers: 1,
                samples: types::SampleCountFlags::TYPE_1,
                tiling: types::ImageTiling::OPTIMAL,
                usage,
                sharing_mode: types::SharingMode::EXCLUSIVE,
                queue_family_index_count: 0,
                p_queue_family_indices: core::ptr::null(),
                ..Default::default()
            };
            texture.image = ctx
                .ffi_device()
                .create_image(&info)
                .map_err(|e| RendererError::vk(e, "create texture image"))?;
            let buffer_info = types::BufferCreateInfo {
                size: size.next_multiple_of(4),
                usage: types::BufferUsageFlags::TRANSFER_SRC
                    | types::BufferUsageFlags::TRANSFER_DST,
                sharing_mode: types::SharingMode::EXCLUSIVE,
                queue_family_index_count: 0,
                p_queue_family_indices: core::ptr::null(),
                ..Default::default()
            };
            staging = ctx
                .ffi_device()
                .create_buffer(&buffer_info)
                .map_err(|e| RendererError::vk(e, "create texture staging buffer"))?;
            let image_req = ctx
                .ffi_device()
                .get_image_memory_requirements(texture.image);
            let stage_req = ctx.ffi_device().get_buffer_memory_requirements(staging);
            // L3k COLLAPSED (the L3h-held face): the properties query
            // rides our instance chain (the wrapper carries the unsafe
            // inside; the manifest's Lifetime invariant unchanged).
            let granularity = ctx
                .ffi_instance()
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
            let local = types::MemoryPropertyFlags::DEVICE_LOCAL;
            let mapped_type = find_memory_type(
                ctx,
                compatible,
                // L3k COLLAPSED (the L3g seam): this module's currency
                // is the ffi transcription now — the request's flags
                // are this module's own (the edge's round-trip is
                // DELETED, not accumulated — the L3b truth-up law).
                local
                    | types::MemoryPropertyFlags::HOST_VISIBLE
                    | types::MemoryPropertyFlags::HOST_COHERENT,
            );
            let memory_type = mapped_type
                .or_else(|| find_memory_type(ctx, compatible, local))
                .ok_or_else(|| {
                    RendererError::NoDevice("no compatible DEVICE_LOCAL texture memory".into())
                })?;
            // The allocation info is the ffi transcription; the
            // context's allocate_memory wrapper takes it directly
            // (the residue sweep's same-typed handoff).
            let alloc = types::MemoryAllocateInfo {
                memory_type_index: memory_type,
                allocation_size: texture.allocation_bytes,
                ..Default::default()
            };
            // The allocation result is the ffi transcription already
            // (the wrapper returns the transcribed handle), so the
            // assignment is a direct handoff.
            let memory = ctx
                .allocate_memory(&alloc)
                .map_err(|e| RendererError::vk(e, "allocate texture image and staging memory"))?;
            texture.memory = memory;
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
            ctx.ffi_device()
                .bind_image_memory(texture.image, texture.memory, 0)
                .map_err(|e| RendererError::vk(e, "bind texture image"))?;
            ctx.ffi_device()
                .bind_buffer_memory(staging, texture.memory, stage_offset)
                .map_err(|e| RendererError::vk(e, "bind texture staging buffer"))?;
            if mapped_type.is_some() {
                let dst = ctx
                    .ffi_device()
                    .map_memory(
                        texture.memory,
                        stage_offset,
                        size,
                        types::MemoryMapFlags::empty(),
                    )
                    .map_err(|e| RendererError::vk(e, "map texture staging buffer"))?;
                std::ptr::copy_nonoverlapping(texels.as_ptr(), dst.cast(), texels.len());
                ctx.ffi_device().unmap_memory(texture.memory);
            }
            with_upload_commands(ctx, |cmd| {
                // L3k COLLAPSED (the L3g seam): with_upload_commands
                // hands its ffi command buffer and this module records
                // through it natively — the ash-twin conversions are
                // DELETED, not accumulated.
                if mapped_type.is_none() {
                    // On devices with unmappable VRAM, UpdateBuffer stages host
                    // bytes in command storage. Vulkan requires word alignment
                    // and at most 64 KiB per update.
                    let whole = texels.len() / 4 * 4;
                    for (i, chunk) in texels[..whole].chunks(65536).enumerate() {
                        ctx.ffi_device()
                            .cmd_update_buffer(cmd, staging, (i * 65536) as u64, chunk);
                    }
                    if whole < texels.len() {
                        let mut last = [0; 4];
                        last[..texels.len() - whole].copy_from_slice(&texels[whole..]);
                        ctx.ffi_device()
                            .cmd_update_buffer(cmd, staging, whole as u64, &last);
                    }
                }
                // The barrier base + its two derived snapshots (the
                // ash-era builder consumed its receiver by value — the
                // same two derivations, stated as explicit literals
                // over one base; the staging replay executor's idiom).
                let barrier = types::ImageMemoryBarrier {
                    image: texture.image,
                    subresource_range: range,
                    src_queue_family_index: types::QUEUE_FAMILY_IGNORED,
                    dst_queue_family_index: types::QUEUE_FAMILY_IGNORED,
                    ..Default::default()
                };
                // Queue submission makes coherent host writes visible. The
                // transfer dependency covers the UpdateBuffer path as well.
                let staging_ready = types::MemoryBarrier {
                    src_access_mask: types::AccessFlags::TRANSFER_WRITE,
                    dst_access_mask: types::AccessFlags::TRANSFER_READ,
                    ..Default::default()
                };
                ctx.ffi_device().cmd_pipeline_barrier(
                    cmd,
                    types::PipelineStageFlags::TRANSFER,
                    types::PipelineStageFlags::TRANSFER,
                    types::DependencyFlags::empty(),
                    &[staging_ready],
                    &[],
                    &[types::ImageMemoryBarrier {
                        old_layout: types::ImageLayout::UNDEFINED,
                        new_layout: types::ImageLayout::TRANSFER_DST_OPTIMAL,
                        dst_access_mask: types::AccessFlags::TRANSFER_WRITE,
                        ..barrier
                    }],
                );
                let copy = types::BufferImageCopy {
                    image_extent,
                    image_subresource: types::ImageSubresourceLayers {
                        aspect_mask: types::ImageAspectFlags::COLOR,
                        layer_count: 1,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                ctx.ffi_device().cmd_copy_buffer_to_image(
                    cmd,
                    staging,
                    texture.image,
                    types::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &[copy],
                );
                ctx.ffi_device().cmd_pipeline_barrier(
                    cmd,
                    types::PipelineStageFlags::TRANSFER,
                    types::PipelineStageFlags::FRAGMENT_SHADER,
                    types::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[types::ImageMemoryBarrier {
                        old_layout: types::ImageLayout::TRANSFER_DST_OPTIMAL,
                        new_layout: types::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                        src_access_mask: types::AccessFlags::TRANSFER_WRITE,
                        dst_access_mask: types::AccessFlags::SHADER_READ,
                        ..barrier
                    }],
                );
            })?;
            // The view's construction is MANUAL (the L2b law — the
            // subresource range states its counts; the base pair rides
            // the zeros the ash builder defaulted).
            let view_info = types::ImageViewCreateInfo {
                image: texture.image,
                view_type: types::ImageViewType::TYPE_2D,
                format,
                subresource_range: range,
                ..Default::default()
            };
            texture.view = ctx
                .ffi_device()
                .create_image_view(&view_info)
                .map_err(|e| RendererError::vk(e, "create texture view"))?;
            Ok(())
        })();
        // upload is complete, failed before submission, or device lost.
        // (The wrapper carries the unsafe inside — the SAFETY contract
        // text rides on as a comment; the staging buffer is this
        // closure's own one-shot.)
        ctx.ffi_device().destroy_buffer(staging);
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
        format: types::Format,
        chain: &[MipLevel],
    ) -> Result<Self, RendererError> {
        // R4 residency intercept (the `upload` wrapper's own form —
        // the retained per-object chain arm; the active() gate keeps
        // every Off renderer verbatim; a hit stages NOTHING and takes
        // no registration).
        if !crate::residency::active(ctx) {
            return Self::upload_mip_chain_uncached(ctx, format, chain);
        }
        let identity = crate::residency::identity_chain(format.as_raw(), chain);
        if let Some(texture) = crate::residency::adopt(ctx, identity)? {
            return Ok(texture);
        }
        let mut texture = Self::upload_mip_chain_uncached(ctx, format, chain)?;
        crate::residency::record_upload(
            ctx,
            identity,
            &mut texture,
            chain.iter().map(|mip| mip.texels.len() as u64).sum(),
        );
        Ok(texture)
    }

    /// The retained chain upload body (the R4 wrapper above; the
    /// landed form verbatim between the intercepts).
    fn upload_mip_chain_uncached(
        ctx: &VulkanContext,
        format: types::Format,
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
            let expected = types::Extent2D {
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
        let usage = types::ImageUsageFlags::TRANSFER_DST | types::ImageUsageFlags::SAMPLED;
        // L3k COLLAPSED (the L3h-held face — the §3 seam 1's textures
        // riders): the context's `ffi_instance` accessor landed at the
        // context-residue landing, so this format/usage query rides our
        // instance chain — the wrapper carries the unsafe inside (the
        // manifest's Lifetime invariant: the context's own live handles);
        // the result rides UNMAPPED (the choke below keeps the
        // device-loss typing). The physical-device field is the ffi
        // transcription, so the query reads it directly.
        let limits = ctx
            .ffi_instance()
            .get_physical_device_image_format_properties(
                ctx.physical_device,
                format,
                types::ImageType::TYPE_2D,
                types::ImageTiling::OPTIMAL,
                usage,
                types::ImageCreateFlags::empty(),
            )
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
        let mut staging = types::Buffer::null();
        let size = total;
        let image_extent = types::Extent3D {
            width: base.extent.width,
            height: base.extent.height,
            depth: 1,
        };
        let range = types::ImageSubresourceRange {
            aspect_mask: types::ImageAspectFlags::COLOR,
            level_count: chain.len() as u32,
            layer_count: 1,
            ..Default::default()
        };
        // SAFETY: handles are owned immediately, released on every exit below.
        // The temporary buffer outlives the copy fence; only the image/view and
        // their single backing allocation survive initialization.
        let result = (|| unsafe {
            // The create-info constructions are MANUAL (the L2b law —
            // every count the ash builder derived or defaulted is
            // stated explicitly; verified at the ash definitions
            // source: the setter chains derive NOTHING, so the
            // queue-family pairs ride their Default zeros stated as
            // integers — EXCLUSIVE sharing has no queue families).
            let info = types::ImageCreateInfo {
                image_type: types::ImageType::TYPE_2D,
                format,
                extent: image_extent,
                mip_levels: chain.len() as u32,
                array_layers: 1,
                samples: types::SampleCountFlags::TYPE_1,
                tiling: types::ImageTiling::OPTIMAL,
                usage,
                sharing_mode: types::SharingMode::EXCLUSIVE,
                queue_family_index_count: 0,
                p_queue_family_indices: core::ptr::null(),
                ..Default::default()
            };
            texture.image = ctx
                .ffi_device()
                .create_image(&info)
                .map_err(|e| RendererError::vk(e, "create texture image"))?;
            let buffer_info = types::BufferCreateInfo {
                size,
                usage: types::BufferUsageFlags::TRANSFER_SRC
                    | types::BufferUsageFlags::TRANSFER_DST,
                sharing_mode: types::SharingMode::EXCLUSIVE,
                queue_family_index_count: 0,
                p_queue_family_indices: core::ptr::null(),
                ..Default::default()
            };
            staging = ctx
                .ffi_device()
                .create_buffer(&buffer_info)
                .map_err(|e| RendererError::vk(e, "create texture staging buffer"))?;
            let image_req = ctx
                .ffi_device()
                .get_image_memory_requirements(texture.image);
            let stage_req = ctx.ffi_device().get_buffer_memory_requirements(staging);
            // L3k COLLAPSED (the L3h-held face): the properties query
            // rides our instance chain (the wrapper carries the unsafe
            // inside; the manifest's Lifetime invariant unchanged).
            let granularity = ctx
                .ffi_instance()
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
            let local = types::MemoryPropertyFlags::DEVICE_LOCAL;
            let mapped_type = find_memory_type(
                ctx,
                compatible,
                // L3k COLLAPSED (the L3g seam): this module's currency
                // is the ffi transcription now — the request's flags
                // are this module's own (the edge's round-trip is
                // DELETED, not accumulated — the L3b truth-up law).
                local
                    | types::MemoryPropertyFlags::HOST_VISIBLE
                    | types::MemoryPropertyFlags::HOST_COHERENT,
            );
            let memory_type = mapped_type
                .or_else(|| find_memory_type(ctx, compatible, local))
                .ok_or_else(|| {
                    RendererError::NoDevice("no compatible DEVICE_LOCAL texture memory".into())
                })?;
            // The allocation info is the ffi transcription; the
            // context's allocate_memory wrapper takes it directly
            // (the residue sweep's same-typed handoff).
            let alloc = types::MemoryAllocateInfo {
                memory_type_index: memory_type,
                allocation_size: texture.allocation_bytes,
                ..Default::default()
            };
            // The allocation result is the ffi transcription already
            // (the wrapper returns the transcribed handle), so the
            // assignment is a direct handoff.
            let memory = ctx
                .allocate_memory(&alloc)
                .map_err(|e| RendererError::vk(e, "allocate texture image and staging memory"))?;
            texture.memory = memory;
            ctx.texture_allocations
                .set(ctx.texture_allocations.get() + 1);
            // P5 R0 (§9.4): the retained combined allocation's permanent
            // staging tail, recorded for the census row (the same
            // attribution the single-level retained path reports).
            ctx.record_texture_staging_tail(
                texture.allocation_bytes.saturating_sub(image_req.size),
            );
            ctx.ffi_device()
                .bind_image_memory(texture.image, texture.memory, 0)
                .map_err(|e| RendererError::vk(e, "bind texture image"))?;
            ctx.ffi_device()
                .bind_buffer_memory(staging, texture.memory, stage_offset)
                .map_err(|e| RendererError::vk(e, "bind texture staging buffer"))?;
            if mapped_type.is_some() {
                let dst = ctx
                    .ffi_device()
                    .map_memory(
                        texture.memory,
                        stage_offset,
                        size,
                        types::MemoryMapFlags::empty(),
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
                ctx.ffi_device().unmap_memory(texture.memory);
            }
            with_upload_commands(ctx, |cmd| {
                // L3k COLLAPSED (the L3g seam): with_upload_commands
                // hands its ffi command buffer and this module records
                // through it natively — the ash-twin conversions are
                // DELETED, not accumulated.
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
                                ctx.ffi_device().cmd_update_buffer(
                                    cmd,
                                    staging,
                                    buffer_offset + copied as u64,
                                    &last,
                                );
                                break;
                            }
                            ctx.ffi_device().cmd_update_buffer(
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
                // The barrier base + its two derived snapshots (the
                // ash-era builder consumed its receiver by value — the
                // same two derivations, stated as explicit literals
                // over one base; the staging replay executor's idiom).
                let barrier = types::ImageMemoryBarrier {
                    image: texture.image,
                    subresource_range: range,
                    src_queue_family_index: types::QUEUE_FAMILY_IGNORED,
                    dst_queue_family_index: types::QUEUE_FAMILY_IGNORED,
                    ..Default::default()
                };
                // Queue submission makes coherent host writes visible. The
                // transfer dependency covers the UpdateBuffer path as well.
                let staging_ready = types::MemoryBarrier {
                    src_access_mask: types::AccessFlags::TRANSFER_WRITE,
                    dst_access_mask: types::AccessFlags::TRANSFER_READ,
                    ..Default::default()
                };
                ctx.ffi_device().cmd_pipeline_barrier(
                    cmd,
                    types::PipelineStageFlags::TRANSFER,
                    types::PipelineStageFlags::TRANSFER,
                    types::DependencyFlags::empty(),
                    &[staging_ready],
                    &[],
                    &[types::ImageMemoryBarrier {
                        old_layout: types::ImageLayout::UNDEFINED,
                        new_layout: types::ImageLayout::TRANSFER_DST_OPTIMAL,
                        dst_access_mask: types::AccessFlags::TRANSFER_WRITE,
                        ..barrier
                    }],
                );
                // ONE copy with one region per level: each level's staging
                // offset, extent, and mip level — the chain's whole content
                // in a single command.
                let regions: Vec<types::BufferImageCopy> = chain
                    .iter()
                    .zip(&packed)
                    .enumerate()
                    .map(|(level, (mip, buffer_offset))| types::BufferImageCopy {
                        buffer_offset: *buffer_offset,
                        image_subresource: types::ImageSubresourceLayers {
                            aspect_mask: types::ImageAspectFlags::COLOR,
                            mip_level: level as u32,
                            layer_count: 1,
                            ..Default::default()
                        },
                        image_extent: types::Extent3D {
                            width: mip.extent.width,
                            height: mip.extent.height,
                            depth: 1,
                        },
                        ..Default::default()
                    })
                    .collect();
                ctx.ffi_device().cmd_copy_buffer_to_image(
                    cmd,
                    staging,
                    texture.image,
                    types::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &regions,
                );
                ctx.ffi_device().cmd_pipeline_barrier(
                    cmd,
                    types::PipelineStageFlags::TRANSFER,
                    types::PipelineStageFlags::FRAGMENT_SHADER,
                    types::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[types::ImageMemoryBarrier {
                        old_layout: types::ImageLayout::TRANSFER_DST_OPTIMAL,
                        new_layout: types::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                        src_access_mask: types::AccessFlags::TRANSFER_WRITE,
                        dst_access_mask: types::AccessFlags::SHADER_READ,
                        ..barrier
                    }],
                );
            })?;
            // The view's construction is MANUAL (the L2b law — the
            // subresource range states its counts; the base pair rides
            // the zeros the ash builder defaulted).
            let view_info = types::ImageViewCreateInfo {
                image: texture.image,
                view_type: types::ImageViewType::TYPE_2D,
                format,
                subresource_range: range,
                ..Default::default()
            };
            texture.view = ctx
                .ffi_device()
                .create_image_view(&view_info)
                .map_err(|e| RendererError::vk(e, "create texture view"))?;
            Ok(())
        })();
        // upload is complete, failed before submission, or device lost.
        // (The wrapper carries the unsafe inside — the SAFETY contract
        // text rides on as a comment; the staging buffer is this
        // closure's own one-shot.)
        ctx.ffi_device().destroy_buffer(staging);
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
        format: types::Format,
        chain: &[MipLevel],
    ) -> Result<Self, RendererError> {
        // R4 residency intercept (the attach path's ONE-submit chain
        // arm; the active() gate keeps every Off renderer verbatim —
        // a hit stages NOTHING into the caller's batch and takes no
        // destination registration).
        if !crate::residency::active(ctx) {
            return Self::upload_mip_chain_in_uncached(batch, ctx, format, chain);
        }
        let identity = crate::residency::identity_chain(format.as_raw(), chain);
        if let Some(texture) = crate::residency::adopt(ctx, identity)? {
            return Ok(texture);
        }
        let mut texture = Self::upload_mip_chain_in_uncached(batch, ctx, format, chain)?;
        crate::residency::record_upload(
            ctx,
            identity,
            &mut texture,
            chain.iter().map(|mip| mip.texels.len() as u64).sum(),
        );
        Ok(texture)
    }

    /// The batched chain upload body (the R4 wrapper above; the landed
    /// form verbatim between the intercepts).
    fn upload_mip_chain_in_uncached(
        batch: &mut StagingBatch<'_>,
        ctx: &VulkanContext,
        format: types::Format,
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
        // L3k COLLAPSED (the L3i seam — §3a row L3i-3's textures row):
        // the planner's and the batch's extent faces are ffi and this
        // module's currency is ffi too (MipLevel's own extent flipped
        // with it), so `base.extent` IS the planner's base — the
        // identity reconstruction is DELETED, not accumulated (the L3b
        // truth-up law).
        let planned =
            super::staging::plan_mip_levels(base.extent, chain.len() as u32, bytes_per_pixel);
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
            let region = batch.stage_mip_chain(bytes_per_pixel, base.extent, &slices)?;
            batch.record_texture_mip_chain(
                texture.image,
                base.extent,
                chain.len() as u32,
                bytes_per_pixel,
                region,
            );
            // T03 §3.3: the destination registers with the open
            // batch — on a `SubmittedUnwaited` flush the registration
            // moves to the ticket's quarantine (the single-level
            // pooled form's own discipline).
            batch.register_destination(super::staging::StagingDestination::Image {
                image: texture.image,
                memory: texture.memory,
                view: texture.view,
                identity: texture.identity,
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
        // R4 residency intercept: the cache consumes the release for a
        // resident identity — `Kept` (still referenced by a live
        // generation: nothing to destroy, the entry stays) or
        // `Evicted` (the last reference released: the entry is gone
        // from the table and the device destroys run HERE, the
        // retirement's own fence-waited legality carrying them). Every
        // other case resolves to the landed raw release verbatim (mode
        // off, abandoned teardown, unknown identity).
        let destroys_device_objects = matches!(
            crate::residency::release(ctx, &texture),
            crate::residency::Release::Raw | crate::residency::Release::Evicted
        );
        if !destroys_device_objects {
            return;
        }
        // idle or partial init. Every caller is an error path
        // on a never-installed texture (the never-submitted upload
        // rule) or a state teardown after `device_wait_idle` (the
        // destruction-order manifest in `vulkan.rs`, the guarantor);
        // the handles are this texture's own, and Vulkan accepts
        // null handles in these destructors, so a partial init
        // releases only what was created, exactly once. (The wrapper
        // carries the unsafe inside — the SAFETY contract text rides on
        // as a comment.)
        ctx.ffi_device().destroy_image_view(texture.view);
        ctx.ffi_device().destroy_image(texture.image);
        ctx.ffi_device().free_memory(texture.memory);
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
    format: types::Format,
    chain: &[MipLevel],
) -> Result<u64, RendererError> {
    let bytes_per_pixel = texel_bytes(format)?;
    let Some(base) = chain.first() else {
        return Err(RendererError::Vulkan(
            "expected a nonempty mip chain".into(),
        ));
    };
    // L3k COLLAPSED (the L3i seam — the same face upload_mip_chain_in
    // names): the planner's extent face is ffi and this module's
    // `base.extent` is too — the identity reconstruction is DELETED,
    // not accumulated (the L3b truth-up law).
    Ok(
        super::staging::plan_mip_levels(base.extent, chain.len() as u32, bytes_per_pixel)
            .last()
            .map_or(0, |level| level.offset + level.len),
    )
}

/// The asset-class sampler create-info — the policy's pure
/// construction table (the pool's two arms are its only consumers;
/// the in-source witness pins the LOD contract every device sample
/// rides). The construction is MANUAL (the L2b law — the setter chain
/// the ash builder ran derives NOTHING, verified at the ash
/// definitions source).
fn asset_sampler_info(
    policy: AssetSamplerPolicy,
    address: types::SamplerAddressMode,
) -> types::SamplerCreateInfo {
    match policy {
        // Single-level views: the lod/compare/anisotropy zeros are the
        // contract, not an omission — a [0, 0] LOD clamp samples
        // exactly the one level these roles upload.
        AssetSamplerPolicy::Nearest => types::SamplerCreateInfo {
            mag_filter: types::Filter::NEAREST,
            min_filter: types::Filter::NEAREST,
            mipmap_mode: types::SamplerMipmapMode::NEAREST,
            address_mode_u: address,
            address_mode_v: address,
            address_mode_w: address,
            border_color: types::BorderColor::FLOAT_OPAQUE_WHITE,
            ..Default::default()
        },
        // LINEAR/LINEAR/MIPMAP_LINEAR over the offline chain. maxLod is
        // the clamp on the computed LOD (VkSamplerCreateInfo: "To avoid
        // clamping the maximum value, set maxLod to the constant
        // VK_LOD_CLAMP_NONE"), so it must NOT ride the Default's 0.0 —
        // a zero maxLod "would cause magnification to always be
        // performed", stranding the chain the WorldMaterial pipeline
        // uploads. The registry sentinel is the bound this pipeline
        // asks for: [`plan_texture_upload`] mints the FULL chain boxed
        // down to 1×1, so a level past the chain's top does not exist
        // to clamp to — every plannable extent (and any mixed-extent
        // texture sharing this sampler under the binding) tops out at
        // its own last level. minLod stays 0.0: selection starts at
        // the authored base level.
        AssetSamplerPolicy::Trilinear => types::SamplerCreateInfo {
            mag_filter: types::Filter::LINEAR,
            min_filter: types::Filter::LINEAR,
            mipmap_mode: types::SamplerMipmapMode::LINEAR,
            address_mode_u: address,
            address_mode_v: address,
            address_mode_w: address,
            border_color: types::BorderColor::FLOAT_OPAQUE_WHITE,
            max_lod: types::VK_LOD_CLAMP_NONE,
            ..Default::default()
        },
    }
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
    nearest: types::Sampler,
    trilinear: types::Sampler,
    address: types::SamplerAddressMode,
}
impl SamplerPool {
    pub(crate) fn new(ctx: &VulkanContext) -> Result<Self, RendererError> {
        Self::with_address_mode(ctx, types::SamplerAddressMode::CLAMP_TO_BORDER)
    }
    pub(super) fn with_address_mode(
        ctx: &VulkanContext,
        address: types::SamplerAddressMode,
    ) -> Result<Self, RendererError> {
        let info = asset_sampler_info(AssetSamplerPolicy::Nearest, address);
        // one live device owns this sampler until descriptor teardown.
        let nearest = ctx
            .ffi_device()
            .create_sampler(&info)
            .map_err(|e| RendererError::vk(e, "create texture sampler"))?;
        ctx.sampler_creations.set(ctx.sampler_creations.get() + 1);
        Ok(Self {
            nearest,
            trilinear: types::Sampler::null(),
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
    ) -> Result<types::Sampler, RendererError> {
        match policy {
            AssetSamplerPolicy::Nearest => Ok(self.nearest),
            AssetSamplerPolicy::Trilinear => {
                if self.trilinear == types::Sampler::null() {
                    let info = asset_sampler_info(AssetSamplerPolicy::Trilinear, self.address);
                    // one live device owns this sampler until
                    // descriptor teardown (destroyed with the pool).
                    self.trilinear = ctx
                        .ffi_device()
                        .create_sampler(&info)
                        .map_err(|e| RendererError::vk(e, "create texture sampler"))?;
                    ctx.sampler_creations.set(ctx.sampler_creations.get() + 1);
                }
                Ok(self.trilinear)
            }
        }
    }
    pub(crate) fn nearest(&self) -> types::Sampler {
        self.nearest
    }
    pub(crate) fn destroy(&mut self, ctx: &VulkanContext) {
        // no descriptors are in flight, null is a valid no-op. (The
        // wrapper carries the unsafe inside — the SAFETY contract text
        // rides on as a comment.)
        ctx.ffi_device()
            .destroy_sampler(std::mem::take(&mut self.nearest));
        ctx.ffi_device()
            .destroy_sampler(std::mem::take(&mut self.trilinear));
    }
}

#[cfg(test)]
mod sampler_lod {
    use super::*;

    /// Astra finding 7 — the trilinear maxLOD clamp. The WorldMaterial
    /// pipeline plans the FULL offline chain ([`plan_texture_upload`]:
    /// mip_levels = 1 + ilog2(max axis), boxed down to 1×1), and the
    /// Vulkan sampler contract makes `maxLod` the clamp on the
    /// computed LOD: "using a maxLod of zero would cause magnification
    /// to always be performed, and the magFilter to always be used"
    /// (VkSamplerCreateInfo). A trilinear sampler that leaves maxLod at
    /// the transcription Default's 0.0 uploads a chain it can never
    /// select — every sample clamps back to mip 0. The registry's
    /// no-clamp sentinel is the bound this full-chain pipeline asks
    /// for: a chain boxed down to 1×1 tops out at its own last level,
    /// so nothing beyond it exists to clamp to.
    #[test]
    fn trilinear_max_lod_permits_the_offline_chain() {
        let info = asset_sampler_info(
            AssetSamplerPolicy::Trilinear,
            types::SamplerAddressMode::REPEAT,
        );
        assert_eq!(
            info.max_lod,
            types::VK_LOD_CLAMP_NONE,
            "the offline chain's levels must be selectable: a 0.0 maxLod \
             clamps every sample back to mip 0 (VkSamplerCreateInfo: 'a \
             maxLod of zero would cause magnification to always be \
             performed')"
        );
        assert_eq!(
            info.min_lod, 0.0,
            "selection starts at the authored base level"
        );
        // The ffi newtypes carry no Debug (the transcription's law), so
        // the enum-field pins ride `assert!` with the field named in
        // the message.
        assert!(
            info.mag_filter == types::Filter::LINEAR,
            "trilinear magnification filter is LINEAR"
        );
        assert!(
            info.min_filter == types::Filter::LINEAR,
            "trilinear minification filter is LINEAR"
        );
        assert!(
            info.mipmap_mode == types::SamplerMipmapMode::LINEAR,
            "trilinear mipmap mode is MIPMAP_LINEAR (the third leg)"
        );
        assert!(
            info.address_mode_u == types::SamplerAddressMode::REPEAT
                && info.address_mode_v == types::SamplerAddressMode::REPEAT
                && info.address_mode_w == types::SamplerAddressMode::REPEAT,
            "the pool's address mode rides all three axes"
        );
        // The sentinel genuinely covers the chains this pipeline mints:
        // even a 4096² world material tops out at level 12.
        let plan = plan_texture_upload(TextureRole::WorldMaterial, (4096, 4096));
        assert_eq!(plan.mip_levels, 13);
        assert!(
            types::VK_LOD_CLAMP_NONE >= (plan.mip_levels - 1) as f32,
            "the no-clamp sentinel sits above every plannable chain top"
        );
    }

    /// The nearest grandfather keeps its zeros (the D-G5-1 pin): a
    /// single-level view is exactly what a [0, 0] LOD clamp samples,
    /// so the fix must not move this arm.
    #[test]
    fn nearest_sampler_keeps_its_single_level_zeros() {
        let info = asset_sampler_info(
            AssetSamplerPolicy::Nearest,
            types::SamplerAddressMode::CLAMP_TO_BORDER,
        );
        assert_eq!(info.max_lod, 0.0);
        assert_eq!(info.min_lod, 0.0);
        assert!(
            info.mag_filter == types::Filter::NEAREST
                && info.min_filter == types::Filter::NEAREST
                && info.mipmap_mode == types::SamplerMipmapMode::NEAREST,
            "the nearest arm stays NEAREST/NEAREST/NEAREST"
        );
        assert!(
            info.address_mode_u == types::SamplerAddressMode::CLAMP_TO_BORDER,
            "the pool's address mode rides the axes"
        );
    }
}
