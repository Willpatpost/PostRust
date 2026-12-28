//! Layered utility lines, third-floor galleries and ribbed paper lamps.
//! The wet receiver uses a continuous painted road over the playable bay.
mod lighting;
use super::*;

const LENS_Z: f32 = 4.185;
const LENS: Rgb = [185, 226, 255];
pub(super) const LANTERN_Z: f32 = 1.028;
const PAPER: Rgb = [246, 94, 29];

pub(super) fn lanterns(lot: usize) -> impl Iterator<Item = f32> {
    let count = if crate::market::FOOD_LOTS.contains(&lot) {
        7
    } else {
        0
    };
    (0..count).map(move |i| 8. * lot as f32 + (i as f32 - 3.) * 0.989)
}

pub(super) const POSTS: [f32; 3] = [4.35, 19.65, 28.4];
pub(super) const POST_Z: f32 = 2.23;
pub(super) const BOLLARD_Z: f32 = 2.145;

pub(super) fn bollards(lot: usize) -> impl Iterator<Item = f32> {
    // A lamp replaces the bollard at a shared anchor.
    [-3.52, 3.52]
        .into_iter()
        .map(move |dx| 8. * lot as f32 + dx)
        .filter(|x| POSTS.iter().all(|post| (x - post).abs() > 0.2))
}

pub(super) fn build(
    m: &mut Finish,
    scene: &mut SceneProgram,
    road_size: Road,
    seats: Option<&[P; 6]>,
    booths: Option<&[[f32; 5]; 9]>,
) {
    let tile = [
        [-44., 0., 24.],
        [76., 0., 24.],
        [76., 0., 0.],
        [-44., 0., 0.],
    ];
    for (v, i) in scene.mesh.vertices[..6].iter_mut().zip([0, 1, 2, 0, 2, 3]) {
        v.pos = tile[i];
        v.uv = [(tile[i][0] + 4.) / 40., tile[i][2] / 12.];
    }
    scene.textures[0] = road(road_size, seats, booths);
    for x in POSTS {
        let at = |y, z| [x, y, z];
        m.tube(
            at(0., POST_Z),
            at(4.54, POST_Z),
            [0.076, 0.043],
            GUNMETAL,
            10,
        );
        m.tube(at(0., POST_Z), at(0.65, POST_Z), [0.133, 0.086], BLACK, 10);
        m.rod(at(0.46, POST_Z), at(0.53, POST_Z), 0.108, WARM);
        m.rod(at(4.53, POST_Z), at(4.91, 2.68), 0.054, GUNMETAL);
        m.rod(at(4.91, 2.68), at(4.91, 4.76), 0.083, GUNMETAL);
        // A dark overhanging housing frames two recessed LED strips.
        for (y, width, color) in [(4.98, 0.19, GUNMETAL), (4.86, 0.18, BLACK)] {
            m.panel(
                [
                    [x - width, y, LENS_Z - 0.6],
                    [x + width, y, LENS_Z - 0.6],
                    [x + width, y, LENS_Z + 0.6],
                    [x - width, y, LENS_Z + 0.6],
                ],
                [0., y - 4.92, 0.],
                color,
            );
        }
        for side in [-1., 1.] {
            let edge = |z| [x + side * 0.156, 4.92, LENS_Z + z];
            m.rod(edge(-0.6), edge(0.6), 0.063, STEEL);
            let diode = |z| [x + side * 0.078, 4.84, LENS_Z + z];
            m.rod(diode(-0.515), diode(0.515), 0.055, LENS);
        }
        // Angled service braces and twin bands at eye level.
        m.rod(at(3.95, POST_Z), at(4.91, 3.33), 0.024, STEEL);
        for y in [1.22, 1.33] {
            m.rod(at(y, POST_Z), at(y + 0.049, POST_Z), 0.078, ICE);
        }
    }
    for (lot, (_, _, accent)) in paint::SHOPS.into_iter().enumerate() {
        let x = lot as f32 * 8.;
        for y in [4.58, 7.18] {
            let deck = |d, h| [x + d, y + h, 0.685];
            for h in [0., 0.154, 0.845] {
                m.rod(
                    deck(-3.8, h),
                    deck(3.8, h),
                    if h == 0. { 0.069 } else { 0.028 },
                    GUNMETAL,
                );
            }
            for i in 0..23 {
                let d = (i as f32 - 11.) * 0.34;
                m.rod(deck(d, 0.), deck(d, 0.846), 0.021, GUNMETAL);
                if i % 4 == 0 {
                    m.rod(deck(d, 0.), [x + d, y - 0.48, 0.01], 0.043, BLACK);
                }
            }
            m.panel(
                [
                    deck(-3.8, 0.),
                    deck(3.8, 0.),
                    [x + 3.8, y, -0.57],
                    [x - 3.8, y, -0.57],
                ],
                [0., -1., 0.],
                GUNMETAL,
            );
            m.rod(deck(-3.72, -0.05), deck(3.72, -0.05), 0.018, accent);
        }
        // Each lantern has a luminous core, hand-painted hoops and dark caps.
        for cx in lanterns(lot) {
            m.rod([cx, 2.72, LANTERN_Z], [cx, 2.57, LANTERN_Z], 0.013, BLACK);
            let mut last = 0.104;
            for j in 0..10 {
                let y = 2.564 - j as f32 * 0.052;
                let (s, _) = circle(j + 1, 20);
                let r = 0.104 + 0.092 * s;
                m.tube(
                    [cx, y, LANTERN_Z],
                    [cx, y - 0.052, LANTERN_Z],
                    [last, r],
                    if j == 0 || j == 9 {
                        BLACK
                    } else if j == 2 || j == 7 {
                        RED
                    } else {
                        PAPER
                    },
                    12,
                );
                last = r;
            }
        }
        // Cantilevered louvres above the glazing.
        for i in 0..11 {
            let dz = 0.105 * i as f32;
            m.rod([x - 3.7, 2.68, dz], [x + 3.7, 2.68, dz], 0.038, GUNMETAL);
        }
        for bx in bollards(lot) {
            m.rod([bx, 0.06, 0.36], [bx, 8.6, 0.36], 0.075, GUNMETAL);
            m.rod([bx, 0.06, 0.443], [bx, 2.5, 0.443], 0.014, accent);
            m.rod([bx, 0., BOLLARD_Z], [bx, 0.705, BOLLARD_Z], 0.061, BLACK);
            m.rod([bx, 0.52, BOLLARD_Z], [bx, 0.622, BOLLARD_Z], 0.064, WARM);
        }
        if lot == 4 {
            continue;
        }
        for n in 0..5 {
            let point = |i: f32| {
                let t = i / 16.;
                [
                    x + 3.5 + t * 8.,
                    6.7 + n as f32 * 0.115 - (3. + n as f32 * 0.57) * t * (1. - t),
                    1.04 + 0.11 * n as f32,
                ]
            };
            for i in 0..16 {
                m.rod(point(i as f32), point((i + 1) as f32), 0.014, BLACK);
            }
        }
    }
}

const WIDTH: u32 = 2048;
const HEIGHT: u32 = 640;
fn column(x: f32) -> u32 {
    ((x + 4.) * WIDTH as f32 / 40.) as u32
}
fn world_x(i: u32) -> f32 {
    i as f32 * 40. / WIDTH as f32 - 4.
}

// Only the first three metres of this street contain the seated and walking
// positions. Stamp small occlusion ellipses there at construction, so no
// texel has to scan the population and no contact work reaches the frame.
fn sidewalk_contacts(seats: Option<&[P; 6]>, booths: Option<&[[f32; 5]; 9]>) -> Vec<u8> {
    const ROWS: u32 = HEIGHT / 4;
    let mut mask = vec![0; (WIDTH * ROWS) as usize];
    let mut stamp = |cx: f32, cz: f32, rx: f32, rz: f32, strength: f32| {
        let pz = |z: f32| (z * HEIGHT as f32 / 12.) as u32;
        for j in pz(cz - rz)..=pz(cz + rz).min(ROWS - 1) {
            let v = (j as f32 * 12. / HEIGHT as f32 - cz) / rz;
            for i in column(cx - rx)..=column(cx + rx).min(WIDTH - 1) {
                let u = (world_x(i) - cx) / rx;
                let fade = (1. - u * u - v * v).max(0.);
                let a = &mut mask[(j * WIDTH + i) as usize];
                *a = (*a).max((strength * fade * fade) as u8);
            }
        }
    };
    for x in POSTS {
        stamp(x, POST_Z, 0.42, 0.32, 228.);
    }
    for lot in 0..paint::SHOPS.len() {
        for x in bollards(lot) {
            stamp(x, BOLLARD_Z, 0.18, 0.19, 198.);
        }
    }
    for &[x, _, z] in seats.into_iter().flatten() {
        stamp(x, z + 1.03, 0.43, 0.34, 198.);
        stamp(x, z + 0.16, 1.4, 0.62, 211.);
    }
    for &[x, z, rx, rz, strength] in booths.into_iter().flatten() {
        stamp(x, z, rx, rz, strength);
    }
    for ([x, _, z], direction, size, _, _) in crowd::WALKERS {
        stamp(x, z, 0.72, 0.32, 96.);
        for s in [-1., 1.] {
            let shift = direction * size;
            stamp(
                x + (0.035 + 0.226 * s) * shift,
                z + 0.099 * s * shift,
                0.26,
                0.126,
                211.,
            );
        }
    }
    mask
}

fn road_texel(i: u32, j: u32, contacts: &[u8], light: &[P]) -> [u8; 4] {
    let z = j as f32 * 12. / HEIGHT as f32;
    let x = world_x(i);
    let n = paint::noise(i, j);
    let grit = (n % 16 + paint::noise(i / 5, j / 2) % 8) as u8;
    let mut base = if j < 120 {
        if i % 36 < 2 || j % 30 < 2 {
            [10, 12, 16]
        } else {
            [32, 35, 43]
        }
    } else if j < 129 {
        if i % 56 < 32 {
            [168, 119, 40]
        } else {
            [31, 30, 33]
        }
    } else if j < 142 {
        if i % 4 < 2 || j.is_multiple_of(12) {
            [32, 38, 48]
        } else {
            [4, 6, 12]
        }
    } else if ((146..150).contains(&j) || (155..157).contains(&j)) && n % 11 > 1 {
        [164, 91, 24]
    } else if ((345..353).contains(&j) && i % 256 < 143
        || (680..802).contains(&i) && (163..533).contains(&j) && j % 33 < 20)
        && n % 13 > 1
    {
        [114, 130, 145]
    } else {
        [8, 13, 21]
    };
    let pool = |a: f32, b: f32, width: f32, length: f32| {
        let u = (x - a) / width;
        let v = (z - b) / length;
        (1. - u * u - v * v).max(0.)
    };
    let ao = 1. - 0.91 * pool(coupe::ORIGIN[0], coupe::ORIGIN[2], 3.05, 1.48);
    let ao = match contacts.get((j * WIDTH + i) as usize) {
        Some(&shade) => ao * (1. - f32::from(shade) / 255.),
        None => ao,
    };
    // Wet aggregate breaks up the light. Preserve grout, chipped paint and
    // drain slots instead of washing them out with a uniform additive tint.
    let albedo = if base[0] <= 4 || (j < 120 && base[0] == 10) {
        0.12
    } else if base[0] >= 110 {
        1.24
    } else {
        0.61 + f32::from(grit) * 0.032
    };
    let energy = light[((j % 2) * WIDTH + i) as usize];
    for k in 0..3 {
        let c = f32::from(base[k] + grit);
        base[k] = ((c * c + energy[k] * albedo).sqrt() * ao) as u8;
    }
    [base[0], base[1], base[2], 255]
}

// Sample the same painted coordinates in both modes. Match the renderer's
// linear-light box filter without materializing the discarded top level.
fn compact_texel(x: u32, y: u32, contacts: &[u8], light: &[P]) -> [u8; 4] {
    use engine_renderer::textures::ColorSemantics::Srgb;
    let tap = |dx, dy| Srgb.decode_texel(road_texel(x * 2 + dx, y * 2 + dy, contacts, light));
    let [a, b, c, d] = [tap(0, 0), tap(1, 0), tap(0, 1), tap(1, 1)];
    Srgb.encode_texel(std::array::from_fn(|k| {
        ((a[k] + b[k]) + (c[k] + d[k])) * 0.25
    }))
}

fn road(
    size: Road,
    seats: Option<&[P; 6]>,
    booths: Option<&[[f32; 5]; 9]>,
) -> engine_renderer::TextureAsset {
    let contacts = sidewalk_contacts(seats, booths);
    let lights = lighting::fixtures(seats, booths);
    let mut strip = vec![[0.; 3]; (2 * WIDTH) as usize];
    let (width, height) = match size {
        Road::Full => (WIDTH, HEIGHT),
        Road::Compact => (WIDTH / 2, HEIGHT / 2),
    };
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let first = y * (HEIGHT / height);
        if first.is_multiple_of(2) {
            let (even, odd) = strip.split_at_mut(WIDTH as usize);
            lighting::row(&lights, first, even);
            lighting::row(&lights, first + 1, odd);
        }
        for x in 0..width {
            pixels.extend(match size {
                Road::Full => road_texel(x, y, &contacts, &strip),
                Road::Compact => compact_texel(x, y, &contacts, &strip),
            });
        }
    }
    paint::texture(width, height, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    use engine_renderer::textures::{Extent2D, generate_mip_chain, plan_texture_upload};

    #[test]
    fn compact_pavement_matches_every_retained_full_resolution_mip() {
        let chain = |road: engine_renderer::TextureAsset| {
            let extent = Extent2D {
                width: road.extent.width,
                height: road.extent.height,
            };
            let plan = plan_texture_upload(road.role, (extent.width, extent.height));
            generate_mip_chain(plan.semantics, extent, &road.bytes).unwrap()
        };
        let seats = counter::locations();
        let stamps = record_booth::contact_stamps();
        for (shops, booths) in [
            (None, None),
            (Some(&seats), None),
            (Some(&seats), Some(&stamps)),
        ] {
            let full = chain(road(Road::Full, shops, booths));
            let compact = chain(road(Road::Compact, shops, booths));
            assert_eq!(compact.len() + 1, full.len());
            for (actual, expected) in compact.iter().zip(&full[1..]) {
                assert_eq!(actual.extent.width, expected.extent.width);
                assert_eq!(actual.extent.height, expected.extent.height);
                assert!(
                    actual.texels == expected.texels,
                    "mismatch at width {}",
                    actual.extent.width
                );
            }
        }
    }
}
