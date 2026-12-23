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
