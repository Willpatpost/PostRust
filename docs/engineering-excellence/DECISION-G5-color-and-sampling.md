# D-G5 — The color and sampling contract (review-audit R2, lane G5)

Date: 2026-11-29 · Lane: `ee/review-g5` @ base `f34bfaa` · Status: **OWNER-RATIFIED
2026-11-30** — all four sub-decisions accepted on the owner's rig-session review:
D-G5-1 the procedural set as LinearData (truthful to the authored bytes, every pin
preserved bit-for-bit; world-material assets Srgb + trilinear + offline mips through
`TextureRole`), D-G5-2 the display-referred HUD convention, D-G5-3 the post-path
linear→sRGB encode as an INTENDED visual delta (the audit's named defect fix —
mid-tones brighten per the OETF: linear 0.5 → byte 188, 0.18 → 118 — explicitly
acknowledged in ratification scope; the on-device visual confirmation and the
receding-checkerboard capture remain open owner-rig bars), D-G5-4 the exact mip-chain
residency accounting (the procedural set stays single-level, today's residency
unchanged). The flagged follow-ups (the `*_SRGB` post generation, the direct-path
encode, the composed-path overlay draw, the pooled mip copies) stay parked as
owner-dispatched IDEA-BOARD items, not ratification scope. The overrule clause stays
available: the named baseline movements become the override's responsibility.

The rendering audit (`audits/project-review-rendering.md` §R2) requires the color and
sampling contract to be defined *before* authoring textures, and explicitly leaves the
intended semantics of the existing procedural bytes and HUD colors as a genuine choice.
This document is that choice. The contract itself is executable in
`engine_renderer::color` (semantics, transfer functions, display-transfer accounting,
sampler policy) and `engine_renderer::textures` (offline mip chains); the tests in
`crates/engine-renderer/tests/color_contract.rs` are the witnesses.

## The contract (what every path must satisfy)

1. **Input color semantics are per texture.** `ColorSemantics::Srgb` = authored sRGB
   color bytes (photographed/painted art): they upload in `R8G8B8A8_SRGB` and the
   *hardware* decodes at sample time, so the lit shader's
   `textureSample` receives linear RGB on every path (alpha passes through undecoded —
   Vulkan applies the conversion to RGB only). `ColorSemantics::LinearData` = numbers
   that are already linear light (masks, data maps, and — per D-G5-1 below — the
   procedural set): they upload in `R8G8B8A8_UNORM` and pass through unchanged. The
   decode happens exactly once, at the sampling boundary; no shader ever re-decodes.
2. **Lighting and HDR intermediates are linear.** The scene pass and the bloom chain
   run in `R16G16B16A16_SFLOAT` (unchanged); the post composite's tonemap output is
   display-referred linear in [0, 1].
3. **Precisely one display transfer per supported surface format and color space.**
   - `B8G8R8A8_UNORM` + `SRGB_NONLINEAR` (the preferred pair, unchanged): the post
     shader encodes linear→sRGB before the store (`post.wgsl`
     `presentation_encode`) — the application-side transfer.
   - Any `*_SRGB` swapchain attachment + `SRGB_NONLINEAR`: the hardware encodes on
     write; the shader must stay linear. **CPU-verified only in this lane** — the
     device wiring needs a second, no-encode post shader generation selected at
     pipeline build (`build.rs` + `post_draw.rs`, outside G5's file ownership); the
     surface ladder therefore *refuses* sRGB-attachment-only surfaces fail-visibly
     rather than double-encode. Follow-up flagged for the orchestrator/G4.
   - Any non-`SRGB_NONLINEAR` color space (e.g. `EXT_COLORSPACE_SRGB_LINEAR`): typed
     refusal at surface pick (needs the EXT swapchain-colorspace work; out of scope).
   - **Direct (postless) rendering:** unchanged in this lane — the plain diagnostic
     path keeps its linear scene values with no display transfer (its capture
     baselines are the "plain" byte-equality surfaces). Its transfer is defined
     (shader-side encode, same as post) but lands with a future lane; flagged.
   - **Overlays/HUD:** tint colors are display-referred sRGB values authored for the
     presentation target, blended *after* the display transfer with the pipeline's
     source-over state (`SRC_ALPHA`, `ONE_MINUS_SRC_ALPHA`, alpha `ONE`/`ZERO`) —
     `color::overlay_source_over` is the CPU reference. Today the overlay draws only
     on the postless direct path (frame flow fact); the composed-path overlay draw is
     a flagged follow-up, not a baseline movement.
   - **Clears:** the HDR scene pass (and the postless main pass) clear with the
     linear ambient color — input-space/linear, no transfer. The post and bloom passes
     need no clear (fullscreen coverage / load).
4. **Sampler policy per asset class.** World materials: offline mip chains +
   trilinear (`LINEAR`/`LINEAR`/`MIPMAP_LINEAR`, repeat addressing). Pixel-art and
   the glyph atlas: nearest (`NEAREST`/`NEAREST`/`NEAREST`) at a single level. The
   procedural scene set: nearest, single level (D-G5-1).
5. **Offline mips respect per-texture semantics.** An sRGB checker downsamples in
   LINEAR light: decode the 2×2 box taps, average, re-encode (a 255/0 checker's
   level-1 texel is byte 188, not the encoded-space average 128). Linear data boxes
   directly. Chains are generated on the CPU at authoring time (`textures::
   generate_mip_chain`), fixed operation order, deterministic.

## D-G5-1 — the procedural textures are LINEAR data; their visual baseline is unchanged

`proc_texture.rs` authors every texel by fixed *linear* arithmetic (`v·255` with no
sRGB authoring step anywhere in the tree). Declaring them sRGB would be false to the
bytes and would move every capture/digest baseline for zero information gain. Decision:
the procedural scene albedo uploads `R8G8B8A8_UNORM` (linear data), samples nearest, at
a single mip level — exactly today's device behavior. Every existing pin (FNV, digest,
capture bytes) is preserved bit-for-bit. New world-material assets default to
`Srgb` + trilinear + mips through `TextureRole::WorldMaterial`; the G4 lane's per-texture
roles are the intended wiring surface.

## D-G5-2 — HUD colors are display-referred

The overlay tints (e.g. the diagnostic `[0.72, 1.0, 0.78, 0.85]`) are authored as the
values meant to appear on the display, not as linear light. The contract treats them as
display-referred sRGB blended after the transfer (the standard HUD convention), which is
also exactly what today's postless overlay draw does with them. No baseline movement.

## D-G5-3 — the post path's display transfer is an INTENDED visual delta (flagged)

`post.wgsl` gains the linear→sRGB encode on its final store. This is the audit's named
defect fix (post.wgsl:90 wrote tone-mapped values directly). The composed path's
presented bytes change on any device: mid-tones brighten per the OETF — linear 0.5 now
presents as byte 188 where it presented as 128; linear 0.18 as 118 where 46. Reference
calculation: `color::srgb_encode_unit` (the IEC 61966-2-1 inverse EOTF,
`12.92x | 1.055·x^{1/2.4}−0.055`), mirrored in WGSL. **Consequence for verification:**
G1's full-frame capture baselines on the composed (sky+post+wet) path move on the rig;
the plain path is untouched. Flagged for orchestrator verification — the lane's CPU
witnesses pin both presentation paths' swatch arithmetic; the on-device delta and the
receding-checkerboard capture are owner-rig items.

## D-G5-4 — residency accounting for mip chains

A full offline chain adds ~1/3 of base-level storage for a large square uncompressed
texture (256² RGBA8: base 262,144 B, chain 349,524 B, overhead 87,380 B = 33.33%).
`textures::mip_chain_storage_bytes` is the exact accounting function; the estimate is
documented in the module (the audit accepts a documented estimate, no RSS required).
The procedural set stays single-level, so today's measured residency is unchanged.
