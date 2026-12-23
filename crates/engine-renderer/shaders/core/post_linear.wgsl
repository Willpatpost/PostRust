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
