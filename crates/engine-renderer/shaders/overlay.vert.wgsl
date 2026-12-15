// THE LEGACY OVERLAY VERTEX SHADER — the E6-0 WGSL port of the former
// overlay.vert (GLSL; depelim E-6, docs/depelim-e6-brief.md §1). The
// corpus is now 100% WGSL-authored; naga's GLSL front end has zero
// consumers remaining (its removal is E6-5's).
//
// INTERFACE PIN (unchanged by the port): location 0 = vec2 pos,
// location 1 = vec4 col, output vcol @location(0) vec4.
//
// NOTE: the runtime overlay pipeline rides the WGSL atlas pair
// (overlay_atlas.wgsl) — this module is the faithfully ported legacy
// pair the orientation pin covers (its emitted words must carry the
// writer's coordinate epilogue like the scene vert's).
//
// COORDINATE BASELINE (the E6-0 recorded convention — shared with
// scene.vert.wgsl): authored NDC goes into `@builtin(position)`
// DIRECTLY (normalization stays CPU-side, the same append_quad
// discipline as overlay_atlas.wgsl's recorded convention). The
// pinned naga's SPIR-V writer applies its WriterFlags::ADJUST_COORDINATE_SPACE
// Y-flip epilogue on the Position store — the ONE Y flip of the chain
// (A5; perspective() uncompensated). No manual negation here — and
// note the guard roles (the PR #280 fold): the structural pin pins
// the epilogue's PRESENCE only (its unique role: these modules have
// NO runtime consumer), while a source-level DOUBLE flip would go
// undetected by it — the runtime catcher is the lavapipe
// render_orientation pixel smoke (see scene.vert.wgsl's recorded
// guard roles).
struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) vcol: vec4<f32>,
};

@vertex
fn main(
    @location(0) pos: vec2<f32>,
    @location(1) col: vec4<f32>,
) -> VertexOut {
    var out: VertexOut;
    out.vcol = col;
    out.position = vec4<f32>(pos, 0.0, 1.0);
    return out;
}
