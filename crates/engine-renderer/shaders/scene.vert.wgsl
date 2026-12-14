// THE LEGACY SCENE VERTEX SHADER — the E6-0 WGSL port of the former
// scene.vert (GLSL; depelim E-6, docs/depelim-e6-brief.md §1). The
// corpus is now 100% WGSL-authored; naga's GLSL front end has zero
// consumers remaining (its removal is E6-5's).
//
// VERTEX INPUT PIN (the renderer's vertex input state owns these —
// pipelines.rs's scene pipeline: location 0 = vec3 pos, location 1 =
// vec3 col, binding 0 stride 24, matching SceneVertex's layout):
// unchanged by the port.
//
// PUSH CONSTANT (the MVP range — UNCHANGED: the scene pipeline layout
// declares a VERTEX push-constant range of offset 0, size 64 = one
// mat4x4<f32>): naga's WGSL address-space form for the Immediate
// address space is `var<immediate>` in the pinned naga 29.0.4 — the
// GLSL `layout(push_constant) uniform Push` block parsed to the SAME
// naga IR space (AddressSpace::Immediate → the SPIR-V PushConstant
// storage class, no descriptor binding on either path).
//
// COORDINATE BASELINE (the E6-0 recorded convention — the E6-3
// emitter's epilogue spec starts here): `@builtin(position)` is
// written DIRECTLY, with no manual Y negation. The pinned naga's
// SPIR-V writer carries WriterFlags::ADJUST_COORDINATE_SPACE by
// default (both the GLSL-era compile path and the compile_wgsl path
// use the default writer options), and its write_epilogue_position_y_flip
// negates the stored Position Y — that epilogue is THIS pipeline's
// ONE Y flip: the host `perspective()` no longer compensates with its
// own (the orientation corrective A5). The GLSL-era gl_Position
// emission carried the identical backend epilogue, so the direct-NDC
// expression here renders pixel-identically to the legacy shader.
// GUARD ROLES, correctly named (the PR #280 review fold): the
// STRUCTURAL orientation pin (vulkan.rs:1672) walks the emitted words
// and pins the epilogue's Y-flip dataflow PRESENCE — it fails when
// the flip goes MISSING (the original owner-reported upside-down
// class), and it is the ONLY guard over overlay.vert.spv (which has
// no runtime consumer; the runtime overlay rides the atlas pair). It
// does NOT catch a second, SOURCE-LEVEL flip: the matcher stays GREEN
// on one. THE RUNTIME DOUBLE-FLIP CATCHER is the lavapipe
// render_orientation pixel smoke (upper_red==0 — the upper region
// carries no ground colors — marker/top-surface assertions, overlay
// glyphs top-left). No manual Y negation in this source either way.
struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) vcol: vec3<f32>,
};

struct Push {
    mvp: mat4x4<f32>,
};

var<immediate> push: Push;

@vertex
fn main(
    @location(0) pos: vec3<f32>,
    @location(1) col: vec3<f32>,
) -> VertexOut {
    var out: VertexOut;
    out.vcol = col;
    out.position = push.mvp * vec4<f32>(pos, 1.0);
    return out;
}
