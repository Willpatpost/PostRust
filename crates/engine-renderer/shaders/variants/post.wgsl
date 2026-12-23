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
// @core:post_encode

// @core:post_stage
    let hdr = textureSample(scene_color, scene_sampler, uv).rgb;
// @core:post_composite
