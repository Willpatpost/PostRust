//! The G5 color-and-sampling contract witnesses (review-audit R2, lane
//! `ee/review-g5` @ base `f34bfaa`; the decisions live in
//! `docs/engineering-excellence/DECISIONS.md#g5-color-and-sampling`).
//!
//! THE WITNESS DISCIPLINE (per the campaign rule: red first, committed
//! before the fix):
//!
//! - The five WIRING witnesses (`the_post_shader_applies...`,
//!   `the_surface_pick_routes...`, `the_scene_upload_consumes...`,
//!   `texture_uploads_admit...`, `the_sampler_pool_serves...`) are
//!   source-verified constraints in the audit's own currency ("Source-
//!   verified constraints, no measured quality or throughput result in
//!   this pass"): they read the real shader/source files and assert the
//!   DESIRED contract's presence. They compile and run RED at the
//!   literal base `f34bfaa` — post.wgsl:90 writes tone-mapped values
//!   directly, context.rs:1629 takes the first available format,
//!   corner.rs:196/221/253 uploads UNORM + nearest with no planner,
//!   and textures.rs:171/315/515 creates one mip level with a
//!   nearest-only sampler — exactly the audit's four defects.
//! - `srgb_color_assets_upload_in_the_srgb_view_format` holds the
//!   pre-fix answer (`vulkan_format` returns UNORM for both semantics —
//!   today's behavior) so it is red at this commit and turns green when
//!   the fix applies the per-texture semantics decode.
//! - `a_malformed_base_refuses_typed_rather_than_panicking`
//!   (nov29audit RENDER-02's chain half) is red at the pre-nov29audit
//!   tree — the generator's assert_eq PANICKED on a base whose bytes
//!   match their own 2-B/texel extent but not the RGBA8 plan a
//!   chain-bearing role carries — and holds the fix's contract: the
//!   malformed base refuses TYPED, never an assert-panic on the
//!   public attach path.
//! - The remaining tests are the contract's REFERENCE pins (the sRGB
//!   transfer math, the display-transfer accounting, the swatch table
//!   on both presentation paths, the surface ladder, the sampler-policy
//!   table, the linear-light mip downsampling, the residency estimate,
//!   and the overlay blend reference) — green here, pinning the
//!   reference calculations the audit asks to be recorded.

// L3k's disclosure flip: the contract's vk-typed literals arrive as the
// ffi transcription's own names through textures' re-export (the module
// is on the ffi chain now — the names below are the SAME registry bits
// the ash-era vk:: spellings named (retired at the final removal); every comparison moved to the same-bit
// as_raw form the transcription's missing Debug requires — the
// established ffi-type pattern, itemized line-by-line in the landing's
// disclosure proof).
use engine_renderer::textures::{
    AssetSamplerPolicy, ColorSemantics, ColorSpaceKHR, DisplayTransfer, Extent2D, Format, MipLevel,
    TextureRole,
};

fn source(relative: &str) -> String {
    let path = format!("{}/{}", env!("CARGO_MANIFEST_DIR"), relative);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {path}: {error}"))
}

/// One COMPOSED shader source (§3.3: post.wgsl and post_srgb.wgsl are
/// S5 composed variants — shells + shared cores spliced at build
/// time). The dump under `OUT_DIR/composed/` is always inspectable,
/// greppable, diffable; reading THE COMPOSED artifact (not the shell)
/// is what makes the wiring witnesses truthful about what compiles.
fn composed(variant: &str) -> String {
    let path = format!("{}/composed/{}", env!("OUT_DIR"), variant);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {path}: {error}"))
}

// ═══════════════════ the RED witnesses (wiring) ═══════════════════

/// WITNESS (missing display transfer, the UNORM path — audit
/// post.wgsl:90): the post shader must ENCODE its tonemapped
/// display-referred linear values before the store — the one transfer
/// a plain UNORM attachment under SRGB_NONLINEAR presentation requires.
/// Red at base: the shader writes tone-mapped values directly.
/// §3.3: post.wgsl is now an S5 COMPOSED variant (the shell + the
/// shared cores), so the witness reads the composed artifact the
/// build actually compiles.
#[test]
fn the_post_shader_applies_the_presentation_encode() {
    let shader = composed("post.wgsl");
    assert!(
        shader.contains("fn presentation_encode"),
        "the composed encode generation defines the presentation transfer"
    );
    assert!(
        shader.contains("presentation_encode(tonemap("),
        "the final store routes the tonemapped channels through the transfer"
    );
}

/// WITNESS (first-available surface pick — audit context.rs:1629): the
/// surface decision must route through the contract ladder
/// (`surface_format_decision`), which prefers the supported UNORM pairs
/// and refuses unsupported ones fail-visibly. Red at base: the pick is
/// a find-then-first with no decision function.
#[test]
fn the_surface_pick_routes_through_the_contract_ladder() {
    let context = source("src/vulkan/context.rs");
    assert!(
        context.contains("surface_format_decision("),
        "pick_surface_format routes through the contract ladder"
    );
}

/// WITNESS (no per-texture semantics at the upload — audit
/// corner.rs:196/221/253): the scene attach must consume the planner
/// (`plan_texture_upload` + `TextureRole`) so the semantics, format and
/// sampler policy are decided per texture before authoring. Red at
/// base: the attach hardcodes R8G8B8A8_UNORM and the nearest sampler.
#[test]
fn the_scene_upload_consumes_the_planner() {
    let corner = source("src/vulkan/passes/corner.rs");
    assert!(
        corner.contains("plan_texture_upload("),
        "the scene attach plans its uploads through the role table"
    );
}

/// WITNESS (one-mip upload surface — audit textures.rs:171/315): the
/// upload surface must admit a planned mip CHAIN — one image with N
/// levels and per-level copies (`upload_mip_chain`). Red at base: both
/// upload implementations create exactly one mip level.
#[test]
fn texture_uploads_admit_planned_mip_chains() {
    let textures = source("src/textures.rs");
    assert!(
        textures.contains("fn upload_mip_chain"),
        "the upload surface admits a full offline mip chain"
    );
    // L3k's mechanism truth-up: the ash-era `.mip_level(` builder call
    // is gone — the chain's per-level copies now state their level as
    // the ImageSubresourceLayers FIELD's value (same invariant, the
    // transcription's own currency).
    assert!(
        textures.contains("mip_level: level as u32"),
        "the chain's copies address each level"
    );
}

/// WITNESS (nearest-only sampler policy — audit textures.rs:515): the
/// sampler pool must serve the asset policy — the trilinear sampler
/// (`MIPMAP_LINEAR`) exists for world materials, nearest kept for the
/// glyph atlas and pixel art. Red at base: the pool creates one
/// nearest sampler and nothing else.
#[test]
fn the_sampler_pool_serves_the_asset_policy() {
    let textures = source("src/textures.rs");
    assert!(
        textures.contains("ensure_for"),
        "the pool serves the planned policy"
    );
    assert!(
        textures.contains("SamplerMipmapMode::LINEAR"),
        "the trilinear sampler's mip filtering exists"
    );
}

// ═══════════════ the RED witness (semantics decode) ═══════════════

/// WITNESS (no per-texture semantics decode — audit albedo_sample.wgsl
/// reads authored values directly): sRGB color assets must upload in
/// the `_SRGB` view format so the hardware decodes exactly once at
/// sample time; linear data keeps plain UNORM. Red at this commit (the
/// mapping holds today's UNORM-for-everything answer); green when the
/// contract is applied.
#[test]
fn srgb_color_assets_upload_in_the_srgb_view_format() {
    // L3k: same-bit comparison via as_raw (the transcription carries no
    // Debug — the established ffi-type pattern).
    assert_eq!(
        ColorSemantics::Srgb.vulkan_format().as_raw(),
        Format::R8G8B8A8_SRGB.as_raw(),
        "authored sRGB color decodes through the view format"
    );
    assert_eq!(
        ColorSemantics::LinearData.vulkan_format().as_raw(),
        Format::R8G8B8A8_UNORM.as_raw(),
        "linear data passes through unchanged"
    );
}

// ═══════════════════ the reference pins ═══════════════════

/// The sRGB transfer REFERENCE (the calculation D-G5-3 records): the
/// Khronos piecewise decode and its exact inverse — the implicit
/// conversion VkColorSpaceKHR::SRGB_NONLINEAR assigns to the
/// application, mirrored by post.wgsl's `presentation_encode`.
#[test]
fn the_srgb_transfer_reference_matches_the_khronos_piecewise() {
    use engine_renderer::textures::{srgb_decode_unit, srgb_encode_unit};
    // Fixed points and the linear segment (bit-equal arithmetic).
    assert_eq!(srgb_decode_unit(0.0), 0.0);
    assert_eq!(srgb_decode_unit(1.0), 1.0);
    assert_eq!(srgb_decode_unit(0.03), 0.03 / 12.92, "the linear segment");
    assert_eq!(srgb_encode_unit(0.0), 0.0);
    // The curve's f32 form lands one ulp under 1.0 at the top anchor
    // (1.055·1 − 0.055 in f32) — documented; the quantized byte is
    // exactly 255 either way.
    assert!((srgb_encode_unit(1.0) - 1.0).abs() < 1e-6);
    assert_eq!(srgb_encode_unit(0.002), 12.92 * 0.002, "the linear segment");
    // The curve segment's published anchors (hand-derived, ±5e-4).
    for (encoded, linear) in [
        (0.5, 0.214_041),
        (128.0 / 255.0, 0.215_863),
        (188.0 / 255.0, 0.502_935),
    ] {
        assert!(
            (srgb_decode_unit(encoded) - linear).abs() < 5e-4,
            "decode({encoded}) ≈ {linear}"
        );
    }
    assert!((srgb_encode_unit(0.5) - 0.735_357).abs() < 5e-4);
    assert!((srgb_encode_unit(0.18) - 0.461_387).abs() < 5e-4);
    // The pair is inverse up to float rounding on the unit domain.
    for value in [0.02f32, 0.18, 0.5, 0.9] {
        let roundtrip = srgb_encode_unit(srgb_decode_unit(value));
        assert!(
            (roundtrip - value).abs() < 1e-4,
            "encode(decode({value})) ≈ {value} (got {roundtrip})"
        );
    }
}

/// The display-transfer ACCOUNTING: precisely one transfer per
/// supported (format, color space) pair, `None` (a typed refusal at
/// surface pick) for everything else.
#[test]
fn display_transfer_accounting_covers_both_presentation_paths() {
    use engine_renderer::textures::display_transfer_for;
    let srgb = ColorSpaceKHR::SRGB_NONLINEAR;
    assert_eq!(
        display_transfer_for(Format::B8G8R8A8_UNORM, srgb),
        Some(DisplayTransfer::ShaderSrgbEncode),
        "the preferred pair: the post shader encodes"
    );
    assert_eq!(
        display_transfer_for(Format::R8G8B8A8_UNORM, srgb),
        Some(DisplayTransfer::ShaderSrgbEncode)
    );
    assert_eq!(
        display_transfer_for(Format::B8G8R8A8_SRGB, srgb),
        Some(DisplayTransfer::HardwareSrgbWrite),
        "an _SRGB attachment: the hardware encodes on write"
    );
    assert_eq!(
        display_transfer_for(Format::R8G8B8A8_SRGB, srgb),
        Some(DisplayTransfer::HardwareSrgbWrite)
    );
    // Unsupported pairs are refused, never guessed.
    assert_eq!(
        display_transfer_for(
            Format::B8G8R8A8_UNORM,
            // VK_COLOR_SPACE_PASS_THROUGH_EXT — the registry's own
            // code (v1.3.281): offset 13 of VK_EXT_swapchain_colorspace
            // (extension 105) = 1_000_104_013. The transcription's
            // named-constants set carries only the variants the measured
            // surface reads; the newtype keeps the value honest (the
            // review's correction: the original from_raw(2) was NOT this
            // variant's code — an undefined value wearing a false
            // provenance comment).
            ColorSpaceKHR::from_raw(1_000_104_013),
        ),
        None,
        "non-sRGB-nonlinear color spaces need their own transfer definitions"
    );
    assert_eq!(
        display_transfer_for(Format::R5G6B5_UNORM_PACK16, srgb),
        None,
        "formats outside the presentation contract are refused"
    );
}

/// The SWATCH table (the audit's known color swatches, verified on BOTH
/// presentation paths — CPU-side): the same display-referred linear
/// value presents the SAME byte on the plain-UNORM path (shader
/// transfer) and the _SRGB attachment path (hardware transfer), and —
/// for mid-tones — DIFFERS from today's untransferred store, recording
/// D-G5-3's intended visual delta (mid-tones brighten per the OETF).
#[test]
fn known_swatches_present_identically_on_both_presentation_paths() {
    use engine_renderer::textures::{presented_byte_srgb_attachment, presented_byte_unorm};
    // (display-referred linear, presented byte) — the OETF table.
    for (linear, byte) in [
        (0.0f32, 0u8),
        (1.0, 255),
        (0.5, 188),
        (0.18, 118),
        (0.215_863, 128),
        (0.003, 10),
    ] {
        assert_eq!(
            presented_byte_unorm(linear),
            byte,
            "the UNORM path presents linear {linear} as {byte}"
        );
        assert_eq!(
            presented_byte_srgb_attachment(linear),
            byte,
            "the sRGB attachment path presents the SAME byte (one transfer either way)"
        );
    }
    // The intended delta, recorded: the defective untransferred store
    // quantized linear values directly (0.5 → 128, 0.18 → 46); the
    // transfer moves every mid-tone up the OETF.
    for (linear, old_byte) in [(0.5f32, 128u8), (0.18, 46)] {
        assert_ne!(
            presented_byte_unorm(linear),
            old_byte,
            "D-G5-3: linear {linear} no longer presents as the raw quantized {old_byte}"
        );
    }
}

/// The surface ladder: the supported UNORM pairs in preference order
/// (list position never overrides the ladder), the §3.3 sRGB tier
/// composing through the no-encode generation (the narrowed refusal —
/// see `an_srgb_attachment_only_surface_composes_through_the_ladder`
/// for the red-first witness of that narrowing), and fail-visible
/// refusals for exotic-color-space-only and empty offerings (replacing
/// "take the first available format"). Before §3.3 this test pinned
/// the sRGB-attachment-only REFUSAL the ladder carried while the
/// no-encode generation did not exist (D-G5-3's recorded condition);
/// the narrowing moves exactly that pin — every still-unsupported
/// shape keeps its refusal.
#[test]
fn surface_decision_prefers_unorm_srgb_nonlinear_and_refuses_unsupported_pairs() {
    use engine_renderer::textures::surface_format_decision;
    let srgb = ColorSpaceKHR::SRGB_NONLINEAR;
    // VK_COLOR_SPACE_PASS_THROUGH_EXT (registry v1.3.281): offset 13 of
    // VK_EXT_swapchain_colorspace (extension 105) = 1_000_104_013 (the
    // review's correction — the original from_raw(2) was an undefined
    // value wearing a false provenance comment).
    let pass_through = ColorSpaceKHR::from_raw(1_000_104_013);
    // The classic pair wins wherever it sits in the list.
    let offered = [
        (Format::B8G8R8A8_SRGB, srgb),
        (Format::B8G8R8A8_UNORM, srgb),
    ];
    let (format, space, transfer) =
        surface_format_decision(&offered).expect("the supported pair is present");
    // L3k: same-bit comparisons via as_raw (the transcription carries
    // no Debug — the established ffi-type pattern).
    assert_eq!(
        (format.as_raw(), space.as_raw()),
        (Format::B8G8R8A8_UNORM.as_raw(), srgb.as_raw())
    );
    assert_eq!(transfer, DisplayTransfer::ShaderSrgbEncode);
    // The ladder's order beats the list's order.
    let offered = [
        (Format::A8B8G8R8_UNORM_PACK32, srgb),
        (Format::R8G8B8A8_UNORM, srgb),
    ];
    let (format, _, _) = surface_format_decision(&offered).expect("two supported pairs");
    assert_eq!(
        format.as_raw(),
        Format::R8G8B8A8_UNORM.as_raw(),
        "the ladder's order"
    );
    // The third supported pair stands alone.
    let offered = [(Format::A8B8G8R8_UNORM_PACK32, srgb)];
    let (format, _, _) = surface_format_decision(&offered).expect("the third supported pair");
    assert_eq!(format.as_raw(), Format::A8B8G8R8_UNORM_PACK32.as_raw());
    // §3.3: an sRGB-attachment-only surface COMPOSES through the
    // ladder's second tier (the hardware-write transfer, the
    // no-encode post generation serving it) — the narrowed refusal.
    let offered = [(Format::B8G8R8A8_SRGB, srgb)];
    let (format, _, transfer) = surface_format_decision(&offered).expect("the sRGB tier");
    assert_eq!(format.as_raw(), Format::B8G8R8A8_SRGB.as_raw());
    assert_eq!(transfer, DisplayTransfer::HardwareSrgbWrite);
    // An exotic color space is refused the same way.
    let offered = [(Format::B8G8R8A8_UNORM, pass_through)];
    assert!(surface_format_decision(&offered).is_err());
    // A format outside BOTH tiers is refused (never guessed).
    let offered = [(Format::R5G6B5_UNORM_PACK16, srgb)];
    assert!(surface_format_decision(&offered).is_err());
    // Empty is the existing refusal shape. (L3k's rewire: the Ok type
    // no longer carries Debug — the match form is expect_err's exact
    // semantics, its message included.)
    let error = match surface_format_decision(&[]) {
        Ok(_) => panic!("empty refuses"),
        Err(error) => error,
    };
    let text = format!("{error:?}");
    assert!(text.contains("surface has no formats"), "{text}");
}

/// WITNESS (§3.3, the sRGB post generation — the G5-recorded refusal
/// narrowing): an sRGB-attachment-ONLY surface COMPOSES through the
/// ladder once the no-encode post generation exists, exactly as
/// DECISION-G5's contract item 3 records (the ladder "refuses
/// sRGB-attachment-only surfaces fail-visibly rather than
/// double-encode. Follow-up flagged... the device wiring needs a
/// second, no-encode post shader generation"). Red at base
/// `8590e1d`: the ladder refuses every `*_SRGB` pair (the generation
/// does not exist); green when the second generation lands.
#[test]
fn an_srgb_attachment_only_surface_composes_through_the_ladder() {
    use engine_renderer::textures::surface_format_decision;
    let srgb = ColorSpaceKHR::SRGB_NONLINEAR;
    // Each sRGB-attachment format stands alone — the hardware-write
    // transfer arm (the no-encode post generation serves it).
    for format in [
        Format::B8G8R8A8_SRGB,
        Format::R8G8B8A8_SRGB,
        Format::A8B8G8R8_SRGB_PACK32,
    ] {
        let offered = [(format, srgb)];
        let (picked, space, transfer) =
            surface_format_decision(&offered).expect("the sRGB-attachment pair composes");
        // L3k: same-bit comparison via as_raw (the transcription carries
        // no Debug — the established ffi-type pattern).
        assert_eq!(
            (picked.as_raw(), space.as_raw()),
            (format.as_raw(), srgb.as_raw())
        );
        assert_eq!(
            transfer,
            DisplayTransfer::HardwareSrgbWrite,
            "the pair's ONE transfer is the hardware write"
        );
    }
    // The sRGB tier mirrors the UNORM ladder's preference ORDER (the
    // offering's list order never overrides it).
    let offered = [
        (Format::A8B8G8R8_SRGB_PACK32, srgb),
        (Format::R8G8B8A8_SRGB, srgb),
    ];
    let (picked, _, _) = surface_format_decision(&offered).expect("two sRGB pairs offered");
    // L3k: same-bit comparison via as_raw (the transcription carries no
    // Debug — the established ffi-type pattern).
    assert_eq!(
        picked.as_raw(),
        Format::R8G8B8A8_SRGB.as_raw(),
        "the sRGB tier's order"
    );
}

/// WITNESS (§3.3, the no-encode generation): the SECOND post
/// generation exists, differs from the encode generation exactly at
/// the transfer, and keeps the shared stage + the uniform contract.
/// The composed sources carry the SAME `presentation_encode(tonemap(`
/// routing (the fullscreen stage is the shared core — only the
/// transfer BODIES differ: the OETF curve vs the identity the
/// hardware-write path wants), and the two compiled SPIR-V blobs
/// differ. The PostParams layout pin (the p4-s5 mechanism extended to
/// the post pair) asserts the uniform contract at BUILD time — both
/// generations' PostParams must pin-identically or the build fails.
#[test]
fn the_no_encode_post_generation_exists_and_differs() {
    let encode = composed("post.wgsl");
    let no_encode = composed("post_srgb.wgsl");
    for (label, shader) in [("post", &encode), ("post_srgb", &no_encode)] {
        assert!(
            shader.contains("fn presentation_encode"),
            "{label}: the transfer function exists"
        );
        assert!(
            shader.contains("presentation_encode(tonemap("),
            "{label}: the shared stage routes the store through the transfer"
        );
    }
    assert!(
        encode.contains("1.055 * pow(c, 1.0 / 2.4) - 0.055"),
        "the encode generation carries the OETF curve"
    );
    assert!(
        !no_encode.contains("pow("),
        "the no-encode generation stays LINEAR (the hardware encodes on write — \
         an in-shader encode here is the double-encode the ladder used to refuse)"
    );
    // The two compiled generations genuinely differ (a shell that
    // accidentally spliced the encode transfer would collapse them).
    let encode_spv: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/post.spv"));
    let no_encode_spv: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/post_srgb.spv"));
    assert_ne!(
        encode_spv, no_encode_spv,
        "the two post generations are distinct compiles"
    );
    for (native, smooth) in [
        (&encode, composed("post_smooth.wgsl")),
        (&no_encode, composed("post_smooth_srgb.wgsl")),
    ] {
        // The native shells carry historical comments above the first binding.
        let (before, after) = native[native.find("@group(0)").unwrap()..]
            .split_once("    let hdr = textureSample(scene_color, scene_sampler, uv).rgb;")
            .unwrap();
        assert!(
            smooth.starts_with(before),
            "the display transfer must match its native variant"
        );
        assert!(
            smooth.ends_with(after.trim_start_matches(['\r', '\n'])),
            "bloom and tonemap must match their native variant"
        );
        assert_eq!(smooth.matches("textureSample(scene_color,").count(), 5);
    }
    // The wiring: the pipeline build selects the generation through
    // the display-transfer accounting, and the build composes the
    // second generation under its own out_name.
    let post_draw = source("src/vulkan/passes/post_draw.rs");
    assert!(
        post_draw.contains("display_transfer_for("),
        "post_draw selects the post generation by the display transfer"
    );
    assert!(
        post_draw.contains("post_srgb.spv"),
        "the no-encode generation's module is bound at pipeline build"
    );
    let build = source("build.rs");
    assert!(
        build.contains("\"post_srgb.wgsl\", \"post_srgb.spv\""),
        "build.rs composes the no-encode generation"
    );
}

/// The sampler-policy table (the audit's asset policy): world materials
/// plan trilinear over a full offline chain; pixel art and the glyph
/// atlas keep nearest at a single level; the procedural scene set is
/// D-G5-1's grandfather (linear data, nearest, single level — today's
/// exact device behavior, every pin preserved).
#[test]
fn world_materials_plan_trilinear_offline_mip_chains() {
    use engine_renderer::textures::plan_texture_upload;
    let world = plan_texture_upload(TextureRole::WorldMaterial, (256, 256));
    assert_eq!(world.semantics, ColorSemantics::Srgb);
    assert_eq!(world.filtering, AssetSamplerPolicy::Trilinear);
    assert_eq!(world.mip_levels, 9, "256² carries the full chain");
    let rectangular = plan_texture_upload(TextureRole::WorldMaterial, (300, 256));
    assert_eq!(rectangular.mip_levels, 9, "1 + floor(log2(max axis))");
    let pixel_art = plan_texture_upload(TextureRole::PixelArt, (256, 256));
    assert_eq!(pixel_art.semantics, ColorSemantics::Srgb);
    assert_eq!(pixel_art.filtering, AssetSamplerPolicy::Nearest);
    assert_eq!(pixel_art.mip_levels, 1, "pixel art stays at native scale");
    let atlas = plan_texture_upload(TextureRole::GlyphAtlas, (512, 512));
    assert_eq!(atlas.filtering, AssetSamplerPolicy::Nearest);
    assert_eq!(
        atlas.mip_levels, 1,
        "the glyph atlas keeps its nearest single level"
    );
    let procedural = plan_texture_upload(TextureRole::ProceduralSceneAlbedo, (256, 256));
    assert_eq!(procedural.semantics, ColorSemantics::LinearData);
    assert_eq!(procedural.filtering, AssetSamplerPolicy::Nearest);
    assert_eq!(
        procedural.mip_levels, 1,
        "D-G5-1: the grandfathered single level"
    );
    // L3k: same-bit comparison via as_raw (the transcription carries no
    // Debug — the established ffi-type pattern).
    assert_eq!(
        procedural.format.as_raw(),
        Format::R8G8B8A8_UNORM.as_raw(),
        "D-G5-1: exactly today's upload format"
    );
}

/// The audit's sRGB checker, downsampled in LINEAR light: the 2×2
/// 255/0 checker's level-1 texel is the linear average 0.5 re-encoded
/// (byte 188), not the encoded-space average (128). Linear data boxes
/// directly (128). Alpha is not a color — it averages linearly and
/// never rides the curve.
#[test]
fn srgb_checkers_downsample_in_linear_light() {
    use engine_renderer::textures::generate_mip_chain;
    let texel = |shade: u8| [shade, shade, shade, 255u8];
    // A 2×2 checker: two white texels, two black.
    let base: Vec<u8> = [texel(255), texel(0), texel(255), texel(0)].concat();
    let extent = Extent2D {
        width: 2,
        height: 2,
    };
    let srgb_chain = generate_mip_chain(ColorSemantics::Srgb, extent, &base)
        .expect("the 2×2 checker is tightly packed RGBA8");
    assert_eq!(srgb_chain.len(), 2, "2×2 carries one derived level");
    let level1 = &srgb_chain[1];
    assert_eq!((level1.extent.width, level1.extent.height), (1, 1));
    assert_eq!(
        &level1.texels,
        &[188, 188, 188, 255],
        "LINEAR-light average 0.5 re-encoded is byte 188 (not 128)"
    );
    // The same checker as LINEAR data boxes directly.
    let linear_chain = generate_mip_chain(ColorSemantics::LinearData, extent, &base)
        .expect("the same checker, tightly packed");
    assert_eq!(
        &linear_chain[1].texels,
        &[128, 128, 128, 255],
        "linear data averages in place (127.5 rounds to 128)"
    );
    // A uniform field is a quantization fixed point through the chain.
    let uniform: Vec<u8> = [[128u8, 128, 128, 255]; 4].concat();
    let chain = generate_mip_chain(ColorSemantics::Srgb, extent, &uniform)
        .expect("the uniform field is tightly packed");
    assert_eq!(&chain[1].texels, &[128, 128, 128, 255]);
    // The real procedural texture chains with its base preserved
    // verbatim (D-G5-1's byte stability, through the generator).
    let procedural = engine_renderer::proc_texture::procedural_texture(0);
    let chain = generate_mip_chain(
        ColorSemantics::LinearData,
        Extent2D {
            width: 256,
            height: 256,
        },
        &procedural,
    )
    .expect("the procedural base is tightly packed RGBA8");
    assert_eq!(chain.len(), 9);
    assert_eq!(chain[0].texels, procedural, "the base level rides verbatim");
    assert_eq!(
        (chain[8].extent.width, chain[8].extent.height),
        (1, 1),
        "the floor-halving ladder ends at 1×1"
    );
}

/// The residency-budget estimate (D-G5-4): a 256² RGBA8 chain costs
/// 349,524 B (base 262,144 B + 87,380 B overhead = 33.33% — the
/// audit's "about one third"); documented, no RSS required.
#[test]
fn mip_chains_cost_the_documented_third_of_base_storage() {
    use engine_renderer::textures::{
        generate_mip_chain, mip_chain_overhead_ratio, mip_chain_storage_bytes,
    };
    let base = vec![96u8; 256 * 256 * 4];
    let chain = generate_mip_chain(
        ColorSemantics::LinearData,
        Extent2D {
            width: 256,
            height: 256,
        },
        &base,
    )
    .expect("the residency fixture's base is tightly packed RGBA8");
    assert_eq!(mip_chain_storage_bytes(&chain), 349_524);
    let ratio = mip_chain_overhead_ratio(&chain);
    assert!(
        (ratio - 1.0 / 3.0).abs() < 1e-4,
        "the overhead is the documented ~1/3 of base: {ratio}"
    );
    // Level extents follow Vulkan's floor rule (level k = base >> k).
    let extents: Vec<(u32, u32)> = chain
        .iter()
        .map(|level: &MipLevel| (level.extent.width, level.extent.height))
        .collect();
    assert_eq!(
        extents,
        [
            (256, 256),
            (128, 128),
            (64, 64),
            (32, 32),
            (16, 16),
            (8, 8),
            (4, 4),
            (2, 2),
            (1, 1)
        ]
    );
}

/// RENDER-02 (nov29audit, the chain half): a malformed base
/// refuses TYPED — no assert-panic on the public attach path (the
/// crate's contract: refusals happen device-free, whole, before
/// anything is built). The malformed shape is the admission gap's
/// own: a 128×128 base authored 2 B/texel (32,768 bytes — bytes
/// that match their OWN extent but not the RGBA8 plan a
/// chain-bearing role carries). Red at the pre-fix tree: the call
/// PANICKED on the generator's assert_eq — the panic
/// `Renderer::attach_program` reached on a WorldMaterial role —
/// so the witness runs the pure function directly under
/// `catch_unwind` and holds the no-panic property permanently.
#[test]
fn a_malformed_base_refuses_typed_rather_than_panicking() {
    use engine_renderer::textures::generate_mip_chain;
    let base = vec![7_u8; 128 * 128 * 2];
    let extent = Extent2D {
        width: 128,
        height: 128,
    };
    let outcome =
        std::panic::catch_unwind(|| generate_mip_chain(ColorSemantics::Srgb, extent, &base));
    let refusal = outcome.expect(
        "the malformed base must refuse typed, not panic — no \
         assert-panic on a public path (RENDER-02)",
    );
    // L3k's rewire: the Ok type no longer carries Debug — the match
    // form is expect_err's exact semantics, its message included (the
    // chain's level count stands in for the unformattable value).
    let error = match refusal {
        Ok(chain) => panic!(
            "the 2-B/texel base refuses typed: got {} levels — no \
             assert-panic on a public path (RENDER-02)",
            chain.len()
        ),
        Err(error) => error,
    };
    let engine_renderer::RendererError::Vulkan(text) = &error else {
        panic!("the refusal is a Vulkan error: {error:?}");
    };
    assert!(
        text.contains("is 32768 bytes") && text.contains("tightly packs 65536"),
        "the refusal names both sides of the disagreement: {text}"
    );
}

/// The overlay blend REFERENCE (the audit's "overlay blending checked
/// against a reference computation"): the exact equation the overlay
/// pipeline state (SRC_ALPHA / ONE_MINUS_SRC_ALPHA on RGB, ONE / ZERO
/// on alpha) and overlay_atlas.wgsl's `fs_main` (source alpha =
/// `lum · tint.a`) implement — HUD tints are display-referred and
/// blend AFTER the display transfer (D-G5-2).
#[test]
fn overlay_blending_matches_the_pipeline_reference() {
    use engine_renderer::textures::overlay_source_over;
    // A hand-computed glyph: full coverage over a mid background.
    let dst = [0.2, 0.2, 0.2, 1.0];
    let tint = [0.72, 1.0, 0.78, 0.85];
    let blended = overlay_source_over(dst, tint, 1.0);
    let src_a = 0.85f32;
    let expected = [
        0.72 * src_a + 0.2 * (1.0 - src_a),
        1.0 * src_a + 0.2 * (1.0 - src_a),
        0.78 * src_a + 0.2 * (1.0 - src_a),
        src_a,
    ];
    for channel in 0..4 {
        assert!(
            (blended[channel] - expected[channel]).abs() < 1e-6,
            "channel {channel}: {} vs {}",
            blended[channel],
            expected[channel]
        );
    }
    // Partial coverage scales the source alpha first (lum · tint.a).
    let blended = overlay_source_over(dst, tint, 0.5);
    let src_a = 0.5f32 * 0.85;
    assert!((blended[3] - src_a).abs() < 1e-6, "alpha is lum·tint.a");
    assert!(
        (blended[0] - (0.72 * src_a + 0.2 * (1.0 - src_a))).abs() < 1e-6,
        "rgb weights the scaled source alpha"
    );
    // A solid rectangle (coverage 1, opaque tint) fully replaces.
    let blended = overlay_source_over(dst, [0.1, 0.2, 0.3, 1.0], 1.0);
    assert_eq!(blended, [0.1, 0.2, 0.3, 1.0]);
}
