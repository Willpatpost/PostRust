    // G5 (audit R2) — the per-texture semantics contract, pinned here
    // at the sampling boundary: this line receives LINEAR light on
    // every path. Authored sRGB color uploads through the R8G8B8A8_SRGB
    // view format and the HARDWARE decodes at sample time; linear data
    // uploads through R8G8B8A8_UNORM and passes through unchanged
    // (textures.rs::ColorSemantics). The decode happens exactly once,
    // in the view format — never re-decode here, and never author sRGB
    // bytes into a UNORM view.
    let albedo = textureSample(albedo_tex, albedo_sampler, uv).rgb;
