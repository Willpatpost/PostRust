// THE LEGACY SCENE FRAGMENT SHADER — the E6-0 WGSL port of the former
// scene.frag (GLSL; depelim E-6, docs/depelim-e6-brief.md §1). The
// corpus is now 100% WGSL-authored; naga's GLSL front end has zero
// consumers remaining (its removal is E6-5's).
//
// INTERFACE PIN: input vcol @location(0) vec3 (the scene vert's
// passthrough), output @location(0) vec4 with alpha 1.0 — unchanged
// by the port.
//
// COORDINATE BASELINE: no position output; the fragment carries no
// coordinate adjustment (the orientation pin's negative control pins
// the absence). The equation is the legacy passthrough verbatim.
@fragment
fn main(@location(0) vcol: vec3<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(vcol, 1.0);
}
