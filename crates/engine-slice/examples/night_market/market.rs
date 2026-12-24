//! Forty metres of shopfronts. All small props share one palette draw.
use crate::paint::{self, Rgb, SHOPS, noise};
use engine_renderer::{
    GroundPlan, GroundRole, LitVertex, SceneBounds, SceneMesh, SceneProgram, TextureAsset,
    glyph_atlas::GlyphAtlas, lit_scene::Material, textures::TextureRole,
};

type Point = [f32; 3];
const IRON: Rgb = [11, 15, 25];
const TRIM: Rgb = [30, 39, 50];
const LAMP: Rgb = [227, 151, 77];

fn quad(out: &mut Vec<LitVertex>, corners: [Point; 4], normal: Point, uv: [[f32; 2]; 4]) {
    for i in [0, 1, 2, 0, 2, 3] {
        out.push(LitVertex {
            pos: corners[i],
            normal,
            uv: uv[i],
        });
    }
}

#[derive(Default)]
struct Blocks {
    vertices: Vec<LitVertex>,
    colors: Vec<Rgb>,
}

// A door occupies one bay in each shop. The imported counters and the
// reference furnishings must agree on the other three placements.
pub const FOOD_LOTS: [usize; 2] = [1, 4];

pub fn bays(lot: usize) -> impl Iterator<Item = (f32, bool)> {
    (0..4).map(move |bay| {
        let x = lot as f32 * 8. + (bay as f32 - 1.5) * 1.82;
        (x, bay == [1, 3, 0, 2, 1][lot])
    })
}

impl Blocks {
    // Centre in X and Z, base in Y. Winding follows cyclic axis order.
    fn block(&mut self, [x, y, z]: Point, [w, h, d]: Point, color: Rgb) {
        let index = self
            .colors
            .iter()
            .position(|&c| c == color)
            .unwrap_or_else(|| {
                self.colors.push(color);
                self.colors.len() - 1
            });
        let uv = [(index as f32 + 0.5) / 256., 0.5];
        let min = [x - w / 2., y, z - d / 2.];
        let max = [x + w / 2., y + h, z + d / 2.];
        for axis in 0..3 {
            let u = (axis + 1) % 3;
            let v = (axis + 2) % 3;
            for sign in [-1., 1.] {
                let mut normal = [0.; 3];
                normal[axis] = sign;
                let mut corners = [min; 4];
                for (i, p) in corners.iter_mut().enumerate() {
                    if sign > 0. {
                        p[axis] = max[axis];
                    }
                    if i == 1 || i == 2 {
                        p[u] = max[u];
                    }
                    if i >= 2 {
                        p[v] = max[v];
                    }
                }
                if sign < 0. {
                    corners.swap(1, 3);
                }
                quad(&mut self.vertices, corners, normal, [uv; 4]);
            }
        }
    }

    fn shop(&mut self, lot: usize, x: f32, accent: Rgb, shops: bool) {
        let wall = [
            [35, 50, 63],
            [57, 29, 31],
            [24, 50, 53],
            [43, 35, 61],
            [44, 39, 40],
        ][lot];
        let floors = [3, 2, 4, 2, 3][lot];
        self.block([x, 0., -2.6], [7.98, 4.4 + 2.6 * floors as f32, 4.], wall);
        // Glazed upper floors, lintels and illuminated reveals.
        for floor in 0..floors {
            let y = 4.35 + floor as f32 * 2.6;
            self.block([x, y, -0.34], [8., 0.23, 0.76], IRON);
            for bay in 0..7 {
                let bx = x + (bay as f32 - 3.) * 1.04;
                let n = noise(bay + 10 * lot as u32, floor);
                let glass = [
                    IRON,
                    [23, 37, 54],
                    [23, 37, 54],
                    [74, 96, 114],
                    [110, 79, 51],
                ][(n % 5) as usize];
                self.block([bx, y + 0.42, -0.57], [0.88, 1.72, 0.09], glass);
                self.block([bx, y + 1.65, -0.5], [0.91, 0.06, 0.08], TRIM);
                if n % 3 == 1 {
                    for l in 0..4 {
                        self.block(
                            [bx, y + 1.48 - 0.105 * l as f32, -0.5],
                            [0.88, 0.05, 0.06],
                            IRON,
                        );
                    }
                }
            }
            self.block([x - 3.58, y + 0.25, -0.21], [0.13, 2.36, 0.16], accent);
        }

        // The shelves, menu boards, rails, and door sit at distinct depths.
        self.block([x, 0., -0.2], [7.65, 0.09, 0.96], TRIM);
        self.block([x, 0., -0.53], [7.8, 3., 0.16], IRON);
        for (bay, (bx, door)) in bays(lot).enumerate() {
            if shops && !door {
                self.block([bx - 0.91, 0., 0.], [0.095, 2.88, 0.28], IRON);
                continue;
            }
            self.block(
                [bx, 0.08, -0.39],
                [1.71, 2.52, 0.08],
                if door { [15, 28, 39] } else { wall },
            );
            self.block([bx, 2.46, -0.22], [1.54, 0.045, 0.11], LAMP);
            if door {
                self.block([bx + 0.57, 0.76, 0.03], [0.055, 0.75, 0.08], LAMP);
                for y in [0.26, 2.18] {
                    self.block([bx, y, 0.01], [1.7, 0.04, 0.07], accent);
                }
                self.block([bx, 1.63, -0.16], [0.65, 0.24, 0.08], IRON);
                self.block([bx, 1.71, -0.11], [0.46, 0.06, 0.02], accent);
            } else if lot == 3 {
                // Three different backlit movie posters.
                self.block([bx, 0.25, -0.12], [1.51, 2.01, 0.16], IRON);
                self.block(
                    [bx, 0.42, 0.],
                    [1.35, 1.56, 0.12],
                    [[100, 23, 53], [15, 65, 92], IRON, [87, 51, 26]][bay],
                );
                self.block([bx, 1.15, 0.09], [0.69, 0.69, 0.06], LAMP);
                for j in 0..8 {
                    let height = 0.2 + (noise(bay as u32, j) % 11) as f32 * 0.07;
                    self.block(
                        [bx - 0.56 + j as f32 * 0.16, 0.42, 0.15],
                        [0.16, height, 0.04],
                        IRON,
                    );
                }
                self.block([bx, 2.05, 0.01], [0.94, 0.045, 0.08], accent);
            } else {
                for shelf in 0..3 {
                    let y = 0.76 + shelf as f32 * 0.49;
                    self.block([bx, y, -0.19], [1.7, 0.055, 0.29], TRIM);
                    for item in 0..7 {
                        let n = noise(item + lot as u32 * 12, bay as u32 * 7 + shelf);
                        let c = [IRON, TRIM, accent, [93, 69, 40], [40, 60, 62]][(n % 5) as usize];
                        self.block(
                            [bx + 0.212 * (item as f32 - 3.), y + 0.055, -0.21],
                            [0.14, 0.11 + 0.052 * ((n >> 4) % 5) as f32, 0.1],
                            c,
                        );
                    }
                }
                self.block([bx, 0., 0.], [1.84, 0.7, 0.36], wall);
                self.block([bx, 0.62, 0.2], [1.82, 0.04, 0.06], accent);
                if FOOD_LOTS.contains(&lot) {
                    self.block([bx, 0.86, 0.32], [1.82, 0.095, 0.74], [84, 44, 25]);
                    self.block([bx, 0., 1.02], [0.12, 0.58, 0.12], TRIM);
                    self.block([bx, 0.54, 1.02], [0.43, 0.095, 0.43], accent);
                    self.block([bx, 2.04, 0.53], [0.26, 0.69, 0.26], IRON);
                    self.block([bx, 2.1, 0.53], [0.32, 0.49, 0.32], accent);
                    self.block([bx, 2.24, 0.53], [0.33, 0.17, 0.33], LAMP);
                }
            }
            self.block([bx - 0.91, 0., 0.], [0.095, 2.88, 0.28], IRON);
        }
        for side in [-1., 1.] {
            self.block([x + 3.83 * side, 0., 0.], [0.34, 4.4, 1.31], TRIM);
            self.block([x + 3.83 * side, 0.42, 0.67], [0.064, 3.55, 0.04], accent);
        }
        self.block([x, 2.71, 0.35], [7.66, 0.26, 1.8], IRON);
        self.block([x, 2.76, 1.26], [7.6, 0.07, 0.04], accent);
        self.block([x, 2.97, -0.05], [7.44, 1.39, 0.62], TRIM);
        // Backlit hanging blades face pedestrians approaching from either end.
        self.block([x + 3.56, 5.18, 0.6], [0.08, 0.095, 2.46], IRON);
        self.block([x + 3.56, 3.26, 1.22], [0.2, 1.93, 0.94], IRON);
        for i in 0..3 {
            self.block(
                [x + 3.56, 3.48 + 0.52 * i as f32, 1.22],
                [0.23, 0.38, 0.64],
                accent,
            );
        }
    }
}

pub fn program(shops: bool) -> SceneProgram {
    furnished(shops, false)
}

pub fn furnished(shops: bool, orbit: bool) -> SceneProgram {
    let font = GlyphAtlas::new();
    with_signs(
        SHOPS.iter().enumerate().map(|(i, _)| paint::sign(&font, i)),
        shops,
        orbit,
    )
}

pub fn with_signs(
    signs: impl ExactSizeIterator<Item = TextureAsset>,
    shops: bool,
    orbit: bool,
) -> SceneProgram {
    assert_eq!(signs.len(), SHOPS.len());
    let mut vertices = Vec::new();
    quad(
        &mut vertices,
        [
            [-52., 0., 24.],
            [84., 0., 24.],
            [84., 0., 0.],
            [-52., 0., 0.],
        ],
        [0., 1., 0.],
        [[0., 2.], [17., 2.], [17., 0.], [0., 0.]],
    );
    let mut draws = Vec::new();
    draws.push(0..6);
    let mut textures = vec![paint::paving()];
    let mut blocks = Blocks::default();
    for (lot, (&(_, _, accent), sign)) in SHOPS.iter().zip(signs).enumerate() {
        let x = lot as f32 * 8.;
        blocks.shop(
            lot,
            x,
            accent,
            (shops && FOOD_LOTS.contains(&lot)) || (orbit && lot == 0),
        );
        let start = vertices.len() as u32;
        quad(
            &mut vertices,
            [
                [x - 3.55, 3.01, 0.28],
                [x + 3.55, 3.01, 0.28],
                [x + 3.55, 4.33, 0.28],
                [x - 3.55, 4.33, 0.28],
            ],
            [0., 0., 1.],
            [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
        );
        draws.push(start..vertices.len() as u32);
        textures.push(sign);
    }
    // Cool distant towers close both sight lines down the lane.
    for i in 0..25 {
        let x = i as f32 * 6. - 56.;
        let h = 7. + (noise(i, 0) % 20) as f32;
        blocks.block([x, 0., -13.], [5.85, h, 6.], [29, 39, 61]);
        for j in 0..(h / 2.) as u32 {
            blocks.block(
                [x, 1. + 2. * j as f32, -9.95],
                [4.8, 0.42, 0.12],
                if noise(i, j).is_multiple_of(4) {
                    [61, 90, 120]
                } else {
                    [23, 30, 48]
                },
            );
        }
    }
    // Return the shopfronts into the side streets. A dark enclosure also
    // keeps the presentation clear colour out of the mirrored skyline.
    blocks.block([16., -1., -26.], [132., 72., 1.], [37, 35, 74]);
    blocks.block([16., -1., 36.], [132., 72., 1.], [35, 37, 72]);
    // Stop the backfill at the shop line. Extending it under the street
    // would hide the lamps from the mirrored camera below the paving.
    blocks.block([16., -0.24, -13.], [130., 0.21, 26.], IRON);
    blocks.block([16., 62., 6.], [130., 1., 64.], IRON);
    for (x, side) in [(-29., 1.), (61., -1.)] {
        let end = x + side * 23.;
        blocks.block([end, 0., -2.], [3.84, 3.6, 4.], TRIM);
        for slat in 0..19 {
            blocks.block(
                [end, 0.12 + 0.16 * slat as f32, 0.02],
                [3.6, 0.115, 0.09],
                IRON,
            );
        }
        blocks.block([end, 3.23, 0.12], [3.4, 0.063, 0.17], [89, 140, 166]);
        blocks.block([x, 0., 6.], [2., 66., 60.], [25, 29, 56]);
        for i in 0..6 {
            let z = -6. + i as f32 * 5.;
            let h = 6 + noise(i, 16) % 11;
            let bx = x + side * (3. + (noise(i, 8) % 7) as f32);
            blocks.block([bx, 0., z], [4., 2.2 * h as f32, 4.8], [19, 28, 45]);
            for j in 0..h {
                let neon = [[26, 42, 69], [51, 65, 91], [32, 59, 79], [72, 57, 58]]
                    [(noise(i, j) % 4) as usize];
                blocks.block(
                    [bx + side * 2., 0.7 + 2.2 * j as f32, z],
                    [0.06, 0.82, 3.85],
                    neon,
                );
            }
        }
        blocks.block([x + side * 17., 3.7, 7.], [1., 1.21, 23.], IRON);
        blocks.block(
            [x + side * 17.52, 4.5, 7.],
            [0.05, 0.09, 23.],
            [56, 112, 187],
        );
        for z in [-1., 14.] {
            blocks.block([x + side * 17., 0., z], [1., 4., 1.], TRIM);
        }
    }
    let start = vertices.len() as u32;
    vertices.extend(blocks.vertices);
    draws.push(start..vertices.len() as u32);
    assert!(blocks.colors.len() <= 256);
    blocks.colors.resize(256, IRON);
    let mut palette = paint::texture(
        256,
        1,
        blocks
            .colors
            .into_iter()
            .flat_map(|[r, g, b]| [r, g, b, 255])
            .collect(),
    );
    palette.role = TextureRole::PixelArt;
    textures.push(palette);
    let mut roles = draws.iter().enumerate().map(|(i, range)| GroundRole {
        primitive: i as u32,
        range: range.clone(),
    });
    let ground = Some(GroundPlan {
        receiver: roles.next().unwrap(),
        receiver_plane_y: 0.,
        reflected: roles.collect(),
    });
    SceneProgram {
        indexed: None,
        materials: (0..textures.len() as u32)
            .map(|texture| Material {
                texture,
                specular: [0.; 3],
                shininess: 4,
            })
            .collect(),
        mesh: SceneMesh { vertices, draws },
        textures,
        bounds: SceneBounds {
            min: [-60., -1., -27.],
            max: [92., 71., 37.],
        },
        ground,
    }
}

/// One deterministic sign for a district row and lot. Every third shop
/// repeats an original identity; the others receive unique lettering.
#[cfg(any(feature = "sqlite", test))]
pub fn district_sign(font: &GlyphAtlas, row: usize, lot: usize) -> TextureAsset {
    if (row + lot).is_multiple_of(3) {
        paint::sign(font, (row + lot) % SHOPS.len())
    } else {
        let name = format!("R{row} L{lot}");
        paint::face(font, lot, &name, "DISTRICT", SHOPS[lot].2)
    }
}

/// The single-row reference is the original program byte-for-byte. Larger
/// districts use the same procedural shop geometry and palette with rows
/// translated along Z, leaving the first row as the fixed visible control.
#[cfg(any(feature = "sqlite", test))]
pub fn district(rows: usize) -> SceneProgram {
    assert!(rows > 0, "the district needs at least one row");
    if rows == 1 {
        return program(false);
    }
    let font = GlyphAtlas::new();
    let signs = (0..rows * SHOPS.len())
        .map(|index| district_sign(&font, index / SHOPS.len(), index % SHOPS.len()));
    district_with_signs(rows, signs)
}

/// Build a district from already authored sign assets. The caller owns
/// identity and persistence; this function only composes geometry.
#[cfg(any(feature = "sqlite", test))]
pub fn district_with_signs(
    rows: usize,
    signs: impl ExactSizeIterator<Item = TextureAsset>,
) -> SceneProgram {
    assert!(rows > 0, "the district needs at least one row");
    let slots = (0..signs.len() as u32).collect::<Vec<_>>();
    district_with_bindings(rows, 0..rows, signs.collect(), &slots)
}

/// Slots are assigned in first-use order. The ground and one shared
/// building palette surround the unique sign textures in the table.
#[cfg(any(feature = "sqlite", test))]
pub fn district_with_bindings(
    rows: usize,
    active: std::ops::Range<usize>,
    signs: Vec<TextureAsset>,
    slots: &[u32],
) -> SceneProgram {
    assert!(!active.is_empty() && active.end <= rows);
    assert_eq!(slots.len(), active.len() * SHOPS.len());
    assert!(slots.iter().all(|&i| (i as usize) < signs.len()));
    let far = 24. + rows as f32 * 16.;
    let mut vertices = Vec::new();
    quad(
        &mut vertices,
        [
            [-52., 0., far],
            [84., 0., far],
            [84., 0., 0.],
            [-52., 0., 0.],
        ],
        [0., 1., 0.],
        [[0., 2.], [17., 2.], [17., 0.], [0., 0.]],
    );
    let mut draws = Vec::with_capacity(1 + slots.len() * 2);
    draws.push(0..6);
    let mut textures = Vec::with_capacity(signs.len() + 2);
    textures.push(paint::paving());
    textures.extend(signs);
    let mut blocks = Blocks::default();
    let mut block_ranges = Vec::with_capacity(slots.len());
    for row in active {
        let z = row as f32 * 16.;
        for (lot, &(_, _, accent)) in SHOPS.iter().enumerate() {
            let x = lot as f32 * 8.;
            let first = blocks.vertices.len();
            blocks.shop(lot, x, accent, false);
            for vertex in &mut blocks.vertices[first..] {
                vertex.pos[2] += z;
            }
            block_ranges.push((first, blocks.vertices.len()));
            let start = vertices.len() as u32;
            quad(
                &mut vertices,
                [
                    [x - 3.55, 3.01, z + 0.28],
                    [x + 3.55, 3.01, z + 0.28],
                    [x + 3.55, 4.33, z + 0.28],
                    [x - 3.55, 4.33, z + 0.28],
                ],
                [0., 0., 1.],
                [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
            );
            draws.push(start..vertices.len() as u32);
        }
    }
    let start = vertices.len() as u32;
    vertices.extend(blocks.vertices);
    assert!(blocks.colors.len() <= 256);
    blocks.colors.resize(256, IRON);
    let mut palette = paint::texture(
        256,
        1,
        blocks
            .colors
            .into_iter()
            .flat_map(|[r, g, b]| [r, g, b, 255])
            .collect(),
    );
    palette.role = TextureRole::PixelArt;
    for (first, last) in block_ranges {
        draws.push(start + first as u32..start + last as u32);
    }
    let palette_slot = textures.len() as u32;
    textures.push(palette);
    let mut roles = draws.iter().enumerate().map(|(i, range)| GroundRole {
        primitive: i as u32,
        range: range.clone(),
    });
    let ground = Some(GroundPlan {
        receiver: roles.next().unwrap(),
        receiver_plane_y: 0.,
        reflected: roles.collect(),
    });
    SceneProgram {
        indexed: None,
        materials: std::iter::once(0)
            .chain(slots.iter().map(|i| i + 1))
            .chain(std::iter::repeat_n(palette_slot, slots.len()))
            .map(|texture| Material {
                texture,
                specular: [0.; 3],
                shininess: 4,
            })
            .collect(),
        mesh: SceneMesh { vertices, draws },
        textures,
        bounds: SceneBounds {
            min: [-60., -1., -27.],
            max: [92., 71., far + 13.],
        },
        ground,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_row_district_is_the_original_reference() {
        let expected = program(false);
        let actual = district(1);
        assert_eq!(actual.mesh.vertices, expected.mesh.vertices);
        assert_eq!(actual.mesh.draws, expected.mesh.draws);
        assert_eq!(actual.materials.len(), expected.materials.len());
        assert_eq!(actual.textures.len(), expected.textures.len());
        for (actual, expected) in actual.textures.iter().zip(&expected.textures) {
            assert_eq!(actual.bytes, expected.bytes);
            assert_eq!(actual.extent.width, expected.extent.width);
            assert_eq!(actual.extent.height, expected.extent.height);
        }
        assert_eq!(actual.bounds.min, expected.bounds.min);
        assert_eq!(actual.bounds.max, expected.bounds.max);
    }

    #[test]
    fn project_district_one_row_has_its_own_baseline() {
        let font = GlyphAtlas::new();
        let signs = (0..SHOPS.len()).map(|lot| district_sign(&font, 0, lot));
        let actual = district_with_signs(1, signs);
        assert_eq!(actual.mesh.draws.len(), 11);
        assert_eq!(actual.mesh.vertices.len() / 3, 10_956);
        assert_ne!(actual.mesh.draws, program(false).mesh.draws);
    }
}
