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
// @core:post_linear

// @core:post_stage
    let hdr = textureSample(scene_color, scene_sampler, uv).rgb;
// @core:post_composite
