struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0),
    );
    let p = positions[index];
    var out: VertexOut;
    out.position = vec4<f32>(p, 0.0, 1.0);
    out.uv = (p + vec2<f32>(1.0, 1.0)) * 0.5;
    out.uv.y = 1.0 - out.uv.y;
    return out;
}

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let hdr = textureSample(scene_color, scene_sampler, uv).rgb;
    // The bloom composite: the pre-filtered mip's blurred energy,
    // scaled by the strength uniform (the separable blur itself
    // runs in the implementer's downsample chain passes; this
    // composite mirrors the CPU weights' intent — the chain's
    // blur passes use the SAME [1,4,6,4,1]/16 taps).
    let bloom = textureSample(bloom_mip, scene_sampler, uv).rgb;
    let combined = hdr + bloom * params.bloom_strength;
    // G5: the tonemapped display-referred linear values are ENCODED to
    // sRGB before the store — precisely one display transfer (see
    // presentation_encode above). The bloom/tonemap EQUATIONS above
    // are unchanged (the pinned part); this routes their result
    // through the presentation transfer.
    let displayed = vec3<f32>(
        presentation_encode(tonemap(combined.r)),
        presentation_encode(tonemap(combined.g)),
        presentation_encode(tonemap(combined.b)),
    );
    return vec4<f32>(displayed, 1.0);
}
