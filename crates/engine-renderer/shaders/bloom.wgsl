// The bloom chain shader (Era-1 package 6 — see
// docs/CYCLE6-ERA1-BRIEF.md) — the post.rs chain mirrored
// term-for-term: the centre or full-coverage downsample to the 1/4
// mip, then the separable [1,4,6,4,1]/16 blur. The composite
// (tonemap + the bloom add-back) lives in post.wgsl, unchanged
// from the scaffold.
//
// THE EQUATIONS (post.rs):
//   downsample(i,j) = bright((a + b + c + d) · 0.25) over scene
//                    texels (4i+1, 4j+1)..(4i+2, 4j+2) — exactly
//                    the four texels a bilinear 1/4 downsample
//                    would weight 0.25 each
//   blur(texel)     = Σ_k w_k · mip[clamp(texel + off_k)] with
//                    w = [1,4,6,4,1]/16 (bit-equal to
//                    post.rs's BLOOM_WEIGHTS — power-of-two
//                    fractions) and off = −2..+2 on ONE axis
//
// EXACTNESS: every fetch is a textureLoad (an exact texel read —
// the CPU oracle reads the same texels; no filter ambiguity).
// The edge taps clamp to the mip range (the CLAMP_TO_EDGE
// convention post.rs's blur_texel mirrors); the accumulation
// order is fixed tap order (left to right), the CPU's order.
//
// FINDING 17(b) correction: For extents of 1 or 2 texels, the
// 4i+1 / 4i+2 taps fall outside the image. The CPU zero-fills
// OOB fetches; the shader now mirrors this explicitly.
//
// BINDINGS: 0 = the source image (the HDR scene target for the
// downsample pass, the previous mip for the blur passes). No
// sampler (nothing is filtered) and no uniforms (the extents come
// from textureDimensions) — the binding layout post.wgsl's map
// covers, finalized and documented by this package.

@group(0) @binding(0)
var src_tex: texture_2d<f32>;

fn smoothstep_f(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

// Mirrors post.rs :: bright_pass exactly (the 1.0→1.5 knee).
fn bright_pass(x: f32) -> f32 {
    return smoothstep_f(1.0, 1.5, x) * x;
}

// This fragment's texel index: frag.xy is (i + 0.5, j + 0.5) —
// the +0.5 is exact in f32 at every rasterized extent this
// renderer handles, so the truncation below is exact.
fn frag_texel(frag: vec4<f32>) -> vec2<i32> {
    return vec2<i32>(frag.xy - vec2<f32>(0.5, 0.5));
}

fn clamp_texel(texel: vec2<i32>, extent: vec2<i32>) -> vec2<i32> {
    return clamp(texel, vec2<i32>(0, 0), extent - vec2<i32>(1, 1));
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    // The fullscreen triangle (the standard 3-vertex cover); the
    // bloom passes need no varyings — everything derives from
    // frag_coord.
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0),
    );
    let p = positions[index];
    return vec4<f32>(p, 0.0, 1.0);
}

// Safe textureLoad with explicit bounds check: returns zero if
// the texel is outside the image, otherwise loads from texture.
// This mirrors post.rs's downsample_texel zero-fill for OOB fetches.
fn safe_load(src: texture_2d<f32>, pos: vec2<i32>, extent: vec2<i32>) -> vec3<f32> {
    if (pos.x < 0 || pos.y < 0 || pos.x >= extent.x || pos.y >= extent.y) {
        return vec3<f32>(0.0, 0.0, 0.0);
    }
    return textureLoad(src, pos, 0).rgb;
}

@fragment
fn fs_bright(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let scene_extent = vec2<i32>(textureDimensions(src_tex));
    let texel = frag_texel(frag);
    // The 2×2 bilinear footprint in the scene image (the box a
    // linear-filtered 1/4 downsample would average).
    // For an extent of 1 or 2, the 4i+1 / 4i+2 taps fall outside;
    // the CPU zero-fills OOB fetches (post.rs :: downsample_texel).
    // Use safe_load to explicitly check bounds.
    let base = texel * 4 + vec2<i32>(1, 1);
    let a = safe_load(src_tex, base, scene_extent);
    let b = safe_load(src_tex, base + vec2<i32>(1, 0), scene_extent);
    let c = safe_load(src_tex, base + vec2<i32>(0, 1), scene_extent);
    let d = safe_load(src_tex, base + vec2<i32>(1, 1), scene_extent);
    // Fixed order: ((a + b) + c) + d, then the 0.25 scale.
    let avg = (a + b + c + d) * 0.25;
    return vec4<f32>(bright_pass(avg.r), bright_pass(avg.g), bright_pass(avg.b), 1.0);
}

// Measure intervals in units of 1/mip_size of a scene pixel. A mip cell
// spans exactly scene_size units, even when the drawable has a remainder.
// Keeping boundaries integral prevents dropped or doubled edge samples.
fn coverage_weight(i: i32, scale: i32, lo: i32, hi: i32) -> f32 {
    let overlap = min((i + 1) * scale, hi) - max(i * scale, lo);
    let span = hi - lo;
    return f32(overlap) / f32(span);
}

// The floor-sized mip leaves at most three scene pixels per axis.
// Divide the accumulated remainder by scale with two integer comparisons
// (the quotient is 0, 1 or 2). For sub-four sizes the only cell is zero.
fn first_offset(remainder: i32, scale: i32) -> i32 {
    return select(0, 1, remainder >= scale) + select(0, 1, remainder >= scale * 2);
}

// Threshold before reduction so a narrow emitter survives motion through
// every phase of the downsample grid. The largest footprint is 7x7 (7x7
// scene, 1x1 mip). A multiple of four needs exactly 4x4 source reads.
@fragment
fn fs_coverage(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(src_tex));
    let scale = max(vec2<i32>(vec2<f32>(size) * 0.25), vec2<i32>(1, 1));
    let cell = frag_texel(frag);
    let base = cell * 4;
    // Local coordinates keep even very wide drawables in integer range.
    let lo = cell * (size - scale * 4);
    let hi = lo + size;
    let first_x = first_offset(lo.x, scale.x);
    let first_y = first_offset(lo.y, scale.y);
    var sum = vec3<f32>(0.0, 0.0, 0.0);
    for (var y = first_y; y * scale.y < hi.y; y = y + 1) {
        var row = vec3<f32>(0.0, 0.0, 0.0);
        for (var x = first_x; x * scale.x < hi.x; x = x + 1) {
            let v = textureLoad(src_tex, base + vec2<i32>(x, y), 0).rgb;
            let bright = vec3<f32>(bright_pass(v.r), bright_pass(v.g), bright_pass(v.b));
            row = row + bright * coverage_weight(x, scale.x, lo.x, hi.x);
        }
        sum = sum + row * coverage_weight(y, scale.y, lo.y, hi.y);
    }
    return vec4<f32>(sum, 1.0);
}

@fragment
fn fs_blur_h(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let extent = vec2<i32>(textureDimensions(src_tex));
    let texel = frag_texel(frag);
    var acc = vec3<f32>(0.0, 0.0, 0.0);
    // The five taps at −2..+2 on the x axis, fixed order, edge
    // clamped — post.rs :: blur_texel(…, true), term for term.
    acc = acc + textureLoad(src_tex, clamp_texel(texel + vec2<i32>(-2, 0), extent), 0).rgb * 0.0625;
    acc = acc + textureLoad(src_tex, clamp_texel(texel + vec2<i32>(-1, 0), extent), 0).rgb * 0.25;
    acc = acc + textureLoad(src_tex, clamp_texel(texel + vec2<i32>( 0, 0), extent), 0).rgb * 0.375;
    acc = acc + textureLoad(src_tex, clamp_texel(texel + vec2<i32>( 1, 0), extent), 0).rgb * 0.25;
    acc = acc + textureLoad(src_tex, clamp_texel(texel + vec2<i32>( 2, 0), extent), 0).rgb * 0.0625;
    return vec4<f32>(acc, 1.0);
}

@fragment
fn fs_blur_v(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let extent = vec2<i32>(textureDimensions(src_tex));
    let texel = frag_texel(frag);
    var acc = vec3<f32>(0.0, 0.0, 0.0);
    // The same five taps on the y axis — post.rs :: blur_texel(…,
    // false). (`0 + v` is bit-identical to `v`, so the acc form
    // is the CPU's chained sum exactly.)
    acc = acc + textureLoad(src_tex, clamp_texel(texel + vec2<i32>(0, -2), extent), 0).rgb * 0.0625;
    acc = acc + textureLoad(src_tex, clamp_texel(texel + vec2<i32>(0, -1), extent), 0).rgb * 0.25;
    acc = acc + textureLoad(src_tex, clamp_texel(texel + vec2<i32>(0,  0), extent), 0).rgb * 0.375;
    acc = acc + textureLoad(src_tex, clamp_texel(texel + vec2<i32>(0,  1), extent), 0).rgb * 0.25;
    acc = acc + textureLoad(src_tex, clamp_texel(texel + vec2<i32>(0,  2), extent), 0).rgb * 0.0625;
    return vec4<f32>(acc, 1.0);
}
