// The post-processing shader's NO-ENCODE generation (§3.3, the sRGB
// post generation — IDEA-BOARD / DECISION-G5 contract item 3's
// flagged follow-up, landed): the SAME shared body as the encode
// generation (variants/post.wgsl — the bindings, the bloom/tonemap
// equations, the fullscreen stage, all spliced from the same cores),
// with the presentation transfer as the IDENTITY. An `*_SRGB`
// swapchain attachment under SRGB_NONLINEAR presentation encodes on
// WRITE (the hardware applies the IEC 61966-2-1 inverse EOTF at the
// store), so the shader must stay linear — precisely one display
// transfer per pair, the hardware's. post_draw.rs selects this
// generation at pipeline build through the display-transfer
// accounting (`textures::display_transfer_for`); the swatch
// witnesses in tests/color_contract.rs pin that both presentation
// paths present identical bytes for the same linear value.
//
// BINDINGS: 0 = the HDR scene color target (sampled), 4 = the
// downsampled bloom mip (sampled), 2 = the sampler, 3 = the
// PostParams uniform. Binding 4 — NOT 1 — for the mip: the build's
// pinned naga binding map remaps WGSL binding 1 onto descriptor 0
// (the 6-A atlas texture+sampler share), so a binding-1 texture
// would alias the scene target; binding 4 keeps its own descriptor
// (the 6-F shadow map's own convention, see build.rs's map).
// @core:post_prelude
// §3.3 — THE DISPLAY TRANSFER for the `*_SRGB`-attachment
// presentation path: the IDENTITY. The hardware encodes the
// attachment's writes (the same IEC 61966-2-1 inverse EOTF the
// encode generation applies in-shader — textures.rs's
// presented_byte_srgb_attachment is the CPU reference, and the
// contract is that both presentation paths present identical bytes
// for the same linear value), so this shader stays LINEAR: applying
// the encode here would double-encode (the G5-recorded hazard the
// surface ladder used to refuse these surfaces over). The tonemap's
// output is already clamped to [0, 1]; the clamp below is
// defense-in-depth, mirroring the encode generation's own.
fn presentation_encode(x: f32) -> f32 {
    return clamp(x, 0.0, 1.0);
}

// @core:post_stage
