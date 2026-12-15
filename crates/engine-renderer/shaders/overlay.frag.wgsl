// THE LEGACY OVERLAY FRAGMENT SHADER — the E6-0 WGSL port of the
// former overlay.frag (GLSL; depelim E-6,
// docs/depelim-e6-brief.md §1). The corpus is now 100% WGSL-authored;
// naga's GLSL front end has zero consumers remaining (its removal is
// E6-5's).
//
// INTERFACE PIN: input vcol @location(0) vec4 passthrough, output
// @location(0) vec4 — unchanged by the port.
//
// COORDINATE BASELINE: no position output; the fragment carries no
// coordinate adjustment (the orientation pin's negative control pins
// the absence). The equation is the legacy passthrough verbatim.
@fragment
fn main(@location(0) vcol: vec4<f32>) -> @location(0) vec4<f32> {
    return vcol;
}
