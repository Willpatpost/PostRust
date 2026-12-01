@group(0) @binding(0)
var scene_color: texture_2d<f32>;
@group(0) @binding(4)
var bloom_mip: texture_2d<f32>;
@group(0) @binding(2)
var scene_sampler: sampler;

struct PostParams {
    scene_texel: vec4<f32>,  // xy texel size, zw bloom texel size
    bloom_strength: f32,
};
@group(0) @binding(3)
var<uniform> params: PostParams;

fn smoothstep_f(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn bright_pass(x: f32) -> f32 {
    return smoothstep_f(1.0, 1.5, x) * x;
}

fn tonemap(x: f32) -> f32 {
    // Mirror post.rs tonemap branch structure: nonpositive inputs
    // return exactly 0.0; positive inputs use the rational polynomial.
    if x <= 0.0 {
        return 0.0;
    }
    let num = x * (2.51 * x + 0.03);
    let den = x * (2.43 * x + 0.59) + 0.14;
    return clamp(num / den, 0.0, 1.0);
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

