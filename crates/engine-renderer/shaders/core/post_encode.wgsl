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
