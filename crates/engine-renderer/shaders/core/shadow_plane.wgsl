// Orthographic shadow casters. Rasterization rounds XY to a subpixel
// grid. Interpolating the original Z over the rounded triangle changes
// its plane. Choose the same grid explicitly and move Z along the face.
// The orthogonal rows x,y,z carry the cascade scales, so the clip-space
// plane normal is (dot(n,row) / dot(row,row)) for each row.
fn plane_position(world: vec4<f32>, n: vec3<f32>) -> vec4<f32> {
    let m = light.light_view_proj;
    let clip = m * world;
    let c0 = m[0].xyz;
    let c1 = m[1].xyz;
    let c2 = m[2].xyz;
    let x = vec3<f32>(c0.x, c1.x, c2.x);
    let y = vec3<f32>(c0.y, c1.y, c2.y);
    let z = vec3<f32>(c0.z, c1.z, c2.z);
    let xx = dot(x, x);
    let yy = dot(y, y);
    let zz = dot(z, z);
    let nn = dot(n, n);
    let nz = dot(n, z);
    let xy = dot(x, y);
    let xz = dot(x, z);
    let yz = dot(y, z);
    // Ordered positive tests reject NaN before any float-to-int cast or
    // division. Only orthographic, nondegenerate bases qualify. Bounding
    // squared lengths also bounds the dot products and slope arithmetic.
    if (abs(clip.x) <= 2.0 && abs(clip.y) <= 2.0 &&
        clip.z >= 0.0 && clip.z <= 1.0 && clip.w == 1.0 &&
        xx >= 1e-12 && xx <= 1e12 && yy >= 1e-12 && yy <= 1e12 &&
        zz >= 1e-12 && zz <= 1e12 && nn >= 1e-12 && nn <= 1e12 &&
        abs(nz) >= 0.000001 && abs(nz) <= 1e12 &&
        xy * xy <= 0.000001 * xx * yy &&
        xz * xz <= 0.000001 * xx * zz &&
        yz * yz <= 0.000001 * yy * zz) {
        // SHADOW_MAP_EXTENT / 2 pixels per NDC unit, 256 steps per pixel.
        let steps = 131072.0;
        let scaled = clip.xy * steps;
        let shift = vec2<f32>(select(-0.5, 0.5, scaled.x >= 0.0), select(-0.5, 0.5, scaled.y >= 0.0));
        let snapped = vec2<f32>(vec2<i32>(scaled + shift)) / steps;
        let delta = snapped - clip.xy;
        let dz = (delta.x * dot(n, x) / xx + delta.y * dot(n, y) / yy) * zz / nz;
        // Imported shading normals may differ from the face normal. Bound
        // the adjustment and reject nonfinite results or depth clipping.
        let depth = clip.z - dz;
        if (abs(dz) <= 0.00001 && depth >= 0.0 && depth <= 1.0) {
            return vec4<f32>(snapped, depth, clip.w);
        }
    }
    return clip;
}
