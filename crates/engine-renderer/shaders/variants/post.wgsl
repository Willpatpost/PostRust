// The post-processing shader (Era-1) — WGSL, the post.rs equations
// mirrored term-for-term: the bright pass, the separable bloom
// composite, and the ACES tonemap. The implementer wires the
// render-target chain (the HDR scene target -> the post pass ->
// the swapchain) and the downsampled bloom mip; the EQUATIONS
// below are the pinned part (the brief's acceptance criteria
// compare them against post.rs's CPU forms).
//
// THE EQUATIONS (post.rs):
//   bright(x)  = smoothstep(1.0, 1.5, x) * x
//   tonemap(x) = clamp(x(2.51x+0.03) / (x(2.43x+0.59)+0.14), 0, 1)
//   bloom      = the 5-tap separable [1,4,6,4,1]/16 Gaussian over
//                the bright-passed downsample, composited additively
//                before the tonemap.
//
// BINDINGS: 0 = the HDR scene color target (sampled), 4 = the
// downsampled bloom mip (sampled), 2 = the sampler, 3 = the
// PostParams uniform. Binding 4 — NOT 1 — for the mip: the build's
// pinned naga binding map remaps WGSL binding 1 onto descriptor 0
// (the 6-A atlas texture+sampler share), so a binding-1 texture
// would alias the scene target; binding 4 keeps its own descriptor
// (the 6-F shadow map's own convention, see build.rs's map).

// @core:post_prelude
// G5 (audit R2, D-G5-3) — THE DISPLAY TRANSFER for the plain-UNORM
// presentation path: the IEC 61966-2-1 inverse EOTF, mirroring
// textures.rs's srgb_encode_unit (the CPU reference; the witnesses in
// tests/color_contract.rs pin the swatch table on both presentation
// paths). The surface ladder (textures.rs::surface_format_decision,
// routed through pick_surface_format) guarantees the acquired
// attachment is a plain UNORM 8:8:8:8 under the SRGB_NONLINEAR
// presentation color space — the pair whose ONE transfer is this
// encode; an _SRGB attachment (the hardware-encode arm) is refused at
// pick until the no-encode post generation exists, so the transfer is
// applied exactly once. The tonemap's output is already clamped to
// [0, 1]; the clamp below is defense-in-depth for the pow.
fn presentation_encode(x: f32) -> f32 {
    let c = clamp(x, 0.0, 1.0);
    if c <= 0.0031308 {
        return 12.92 * c;
    }
    return 1.055 * pow(c, 1.0 / 2.4) - 0.055;
}

// @core:post_stage
