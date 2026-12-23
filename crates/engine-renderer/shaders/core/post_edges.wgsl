    // Five HDR samples in a cross. Smooth corners where both axes
    // change. Single-axis steps and isolated dots retain their contrast.
    let dx = vec2<f32>(params.scene_texel.x, 0.0);
    let dy = vec2<f32>(0.0, params.scene_texel.y);
    let center = textureSample(scene_color, scene_sampler, uv).rgb;
    let west = textureSample(scene_color, scene_sampler, uv - dx).rgb;
    let east = textureSample(scene_color, scene_sampler, uv + dx).rgb;
    let north = textureSample(scene_color, scene_sampler, uv - dy).rgb;
    let south = textureSample(scene_color, scene_sampler, uv + dy).rgb;
    let gx = abs(luma(east) - luma(west));
    let gy = abs(luma(north) - luma(south));
    let low = min(gx, gy);
    let high = max(gx, gy);
    // Reject low contrast texture noise and nearly straight edges.
    let amount = smoothstep_f(0.035, 0.18, low) * low / max(high, 0.001);
    let neighbours = (west + east + north + south) * 0.25;
    let hdr = center + (neighbours - center) * (0.49 * amount);
