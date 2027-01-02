//! Shared application lighting settings. The renderer accepts the bias
//! explicitly so other scenes remain free to choose their own values.

/// The editor preview, corner and garage use the same 1024² cascade policy.
pub(crate) const SCENE_SHADOW_BIAS: engine_renderer::shadows::ShadowBias =
    engine_renderer::shadows::ShadowBias {
        constant: 0.0015,
        slope_scale: 0.002,
    };
