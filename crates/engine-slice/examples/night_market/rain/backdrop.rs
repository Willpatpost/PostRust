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

/// Looking back across the road. Staggered office fronts and the nearer
/// elevated line move at different rates during a walk along the shops.
pub(super) fn opposite(m: &mut Finish) {
    let front = [0., 0., -1.];
    let rect = |z, x, right, y, top| [[x, y, z], [right, y, z], [right, top, z], [x, top, z]];
    m.face(
        rect(35., -28., 60., 0., 45.),
        front,
        [91, 92, 164],
        [1., 1., 0.06, 0.06],
    );
    for i in 0..16 {
        let x = -23. + 5. * i as f32;
        let n = paint::noise(i, 29);
        let z = 24. + (n % 8) as f32;
        let floors = 4 + (n >> 5) % 12;
        let roof = 2. * floors as f32 + 0.78;
        let trim = [[210, 77, 101], [64, 148, 203], [179, 124, 69]][i as usize % 3];
        m.face(
            rect(z, x, x + 4.94, 0., roof),
            front,
            [44, 65, 101],
            [1., 1., 0.22, 0.22],
        );
        m.panel(
            rect(z - 0.02, x, x + 4.94, roof - 0.22, roof - 0.16),
            front,
            trim,
        );
        m.panel(
            rect(z - 0.02, x + 0.14, x + 0.21, 1., roof - 0.22),
            front,
            trim,
        );
        if floors >= 10 {
            m.panel(
                rect(z, x + 0.69, x + 3.44, roof, roof + 1.05),
                front,
                GUNMETAL,
            );
            m.panel(
                rect(z, x + 1.19, x + 1.27, roof + 1.05, roof + 3.8),
                front,
                BLACK,
            );
            m.panel(
                rect(z, x + 1.16, x + 1.30, roof + 3.8, roof + 3.95),
                front,
                RED,
            );
        }
        for j in 0..floors {
            let y = 2. * j as f32 + 0.56;
            let warm = paint::noise(i, j).is_multiple_of(3);
            for bay in 0..5 {
                let start = x + 0.42 + 0.875 * bay as f32;
                let c = match paint::noise(i * 5 + bay, j) % 8 {
                    0 | 1 if warm => [221, 146, 83],
                    0 | 1 => [111, 163, 214],
                    2 | 3 => [46, 80, 124],
                    _ => [14, 22, 42],
                };
                m.face(
                    rect(z - 0.03, start, start + 0.77, y, y + 1.34),
                    front,
                    c,
                    [0.31, 0.31, 1., 1.],
                );
            }
        }
    }
    // Steel box girder on flared piers, with a pair of overhead lines.
    m.face(
        rect(17., -16., 48., 3.85, 5.15),
        front,
        GUNMETAL,
        [0.16, 0.16, 1., 1.],
    );
    for (y, h, c) in [
        (3.89, 0.08, STEEL),
        (4.88, 0.09, ICE),
        (5.03, 0.045, WARM),
        (6.94, 0.045, BLACK),
        (7.28, 0.03, BLACK),
    ] {
        m.panel(rect(16.94, -16., 48., y, y + h), front, c);
    }
    for i in 0..8 {
        let x = -12. + i as f32 * 8.;
        m.panel(rect(17., x - 0.46, x + 0.46, 0., 2.7), front, GUNMETAL);
        m.face(
            [
                [x - 0.46, 2.7, 17.],
                [x + 0.46, 2.7, 17.],
                [x + 1.7, 3.85, 17.],
                [x - 1.7, 3.85, 17.],
            ],
            front,
            GUNMETAL,
            [1., 1., 0.21, 0.21],
        );
        m.panel(rect(17., x - 0.05, x + 0.05, 5.15, 7.5), front, BLACK);
        for j in 0..8 {
            let u = x - 4. + j as f32;
            m.panel(rect(16.97, u, u + 0.054, 4., 4.83), front, BLACK);
        }
    }
    // Concrete parapet obscures the far edge of the playable road.
    m.face(
        rect(11.98, -11., 43., 0., 0.84),
        front,
        [55, 74, 98],
        [0.17, 0.17, 1., 1.],
    );
    m.panel(
        [
            [-11., 0.84, 11.98],
            [43., 0.84, 11.98],
            [43., 0.84, 12.28],
            [-11., 0.84, 12.28],
        ],
        [0., 1., 0.],
        GUNMETAL,
    );
    for y in [0.85, 1.15] {
        m.rod([-11., y, 12.], [43., y, 12.], 0.04, STEEL);
    }
    for i in 0..27 {
        let x = -10. + i as f32 * 2.;
        m.rod([x, 0.83, 12.], [x, 1.18, 12.], 0.038, GUNMETAL);
        m.panel(rect(11.97, x - 0.14, x + 0.14, 0.64, 0.71), front, WARM);
    }
}
