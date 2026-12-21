//! The reference block mesh has one constant palette sample per face.
//! Replace that palette in the study with a small baked tile per quad.
//! Lantern spill, lintel shade and distant haze cost no per-frame lights.
use super::*;

pub(super) fn bake(scene: &mut SceneProgram) {
    let range = scene.mesh.draws.last().unwrap().clone();
    let faces = &mut scene.mesh.vertices[range.start as usize..range.end as usize];
    let atlas = scene.textures.last_mut().unwrap();
    assert_eq!(atlas.role, TextureRole::PixelArt);
    assert!(faces.len().is_multiple_of(6));
    const TILE: usize = 12;
    const STRIDE: usize = 96 * TILE;
    let height = (faces.len() / 6).div_ceil(96) * TILE;
    let mut pixels = vec![255; STRIDE * height * 4];
    for (i, quad) in faces.as_chunks_mut::<6>().0.iter_mut().enumerate() {
        let col = (i % 96) * TILE;
        let row = (i / 96) * TILE;
        let sample = (quad[0].uv[0] * atlas.extent.width as f32) as usize;
        let rgb = std::array::from_fn(|k| atlas.bytes[sample * 4 + k]);
        let origin = quad[0].pos;
        let u = diff(quad[1].pos, origin);
        let v = diff(quad[5].pos, origin);
        for y in 0..TILE {
            for x in 0..TILE {
                let ratio = |t: usize| ((t as f32 - 1.) / (TILE - 3) as f32).clamp(0., 1.);
                let p = plus(origin, plus(scale(u, ratio(x)), scale(v, ratio(y))));
                let offset = 4 * ((row + y) * STRIDE + col + x);
                pixels[offset..offset + 3].copy_from_slice(&light(rgb, p));
            }
        }
        for (vertex, (u, v)) in
            quad.iter_mut()
                .zip([(0, 0), (1, 0), (1, 1), (0, 0), (1, 1), (0, 1)])
        {
            vertex.uv = [
                ((col + u * (TILE - 3)) as f32 + 1.5) / STRIDE as f32,
                ((row + v * (TILE - 3)) as f32 + 1.5) / height as f32,
            ];
        }
    }
    *atlas = paint::texture(STRIDE as u32, height as u32, pixels);
    // Baking changes the pixels, not the authored sampling role.
    atlas.role = TextureRole::PixelArt;
}
fn light(c: Rgb, [x, y, z]: P) -> Rgb {
    if !(-4.1..=36.1).contains(&x) || z < -6. || z > 3. {
        let h = (1. - y / 24.).clamp(0., 1.);
        return std::array::from_fn(|i| (f32::from(c[i]) * 0.47 + [7., 14., 21.][i] * h) as u8);
    }
    if c.into_iter().max().unwrap() > 140 {
        return c;
    }
    let lot = ((x + 4.) / 8.).clamp(0., 4.) as usize;
    let lateral = x - 8. * lot as f32;
    let glow = |d: f32| 1. / (1. + d * d);
    let mut light = glow((y - 3.55) * 1.25) * 0.36 + glow((lateral.abs() - 3.83) * 2.5) * 0.17;
    if lot == 1 || lot == 4 {
        let dx = lateral - lateral.round().clamp(-3., 3.);
        light += glow((y - 2.26) * 1.42) * glow(dx * 1.78) * 0.36;
    }
    let shade = 0.39 + 0.49 * ((y - 0.08) * 1.8).clamp(0., 1.);
    std::array::from_fn(|i| {
        let accent = paint::SHOPS[lot].2[i];
        (f32::from(c[i]) * shade + f32::from(accent) * light) as u8
    })
}

/// Two faces of the far transit building. Deep blue glazing behind
/// illuminated offices, broken up with vertical service shafts.
pub(super) fn towers(m: &mut Finish) {
    for (x, side) in [(40., -1.), (-9., 1.)] {
        let normal = [side, 0., 0.];
        for wing in 0..5 {
            let z = wing as f32 * 7. - 7.;
            let plane = x + (wing % 2) as f32 * side * 1.3;
            let corners = |depth: f32, a, b, c, d| {
                let x = plane + depth * side;
                [[x, a, z + c], [x, a, z + d], [x, b, z + d], [x, b, z + c]]
            };
            m.face(
                corners(0., 0., 34., -3.5, 3.5),
                normal,
                [25, 43, 69],
                [1., 1., 0.11, 0.11],
            );
            for floor in 0..14 {
                let y = 0.8 + 2.33 * floor as f32;
                m.panel(
                    corners(0.01, y - 0.5, y - 0.18, -3.48, 3.48),
                    normal,
                    [10, 18, 38],
                );
                for window in 0..8 {
                    let a = -3.32 + window as f32 * 0.837;
                    let k = paint::noise(wing * 13 + window, floor);
                    let glass = match k % 12 {
                        0 => [170, 106, 67],
                        1 => [78, 120, 168],
                        2 | 3 => [38, 72, 107],
                        _ => [18, 28, 55],
                    };
                    m.face(
                        corners(0.027, y, y + 1.33, a, a + 0.753),
                        normal,
                        glass,
                        [0.26, 0.26, 1., 1.],
                    );
                    m.panel(
                        corners(0.04, y + 0.91, y + 0.982, a, a + 0.753),
                        normal,
                        GUNMETAL,
                    );
                }
            }
            let trim = if wing % 2 == 1 {
                [32, 101, 148]
            } else {
                [149, 39, 81]
            };
            m.panel(corners(0.08, 0.7, 28., -3.5, -3.44), normal, trim);
            for h in [3.9, 4.14, 4.27] {
                m.panel(corners(0.11, h, h + 0.064, -3.5, 3.5), normal, trim);
            }
        }
    }
}
