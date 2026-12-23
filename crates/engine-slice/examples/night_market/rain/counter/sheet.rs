//! Paint the 8 × 4 trim layout authored by examples/night-counter/build.py.
//! UVs sit five texels inside each island. Wide signs span several cells.
use crate::paint::{self, Rgb, ink, noise};
use engine_renderer::{TextureAsset, glyph_atlas::GlyphAtlas};

const PORCELAIN: Rgb = [233, 201, 151];
const INK: Rgb = [15, 14, 23];

struct Finish<'a> {
    font: &'a GlyphAtlas,
    cafe: bool,
    accent: Rgb,
    glow: Rgb,
}

impl Finish<'_> {
    fn menu(&self, x: u32, y: u32) -> Rgb {
        let labels = if self.cafe {
            ["COFFEE", "MATCHA", "MOCHI"]
        } else {
            ["RAMEN", "GYOZA", "UDON"]
        };
        if !(9..247).contains(&x) || !(9..55).contains(&y) {
            return self.accent;
        }
        let col = ((x - 9) / 80) as usize;
        let u = (x - 9) % 80;
        if ink(
            self.font,
            labels[col],
            u.wrapping_sub(10),
            y.wrapping_sub(16),
            1,
        ) {
            PORCELAIN
        } else if ink(
            self.font,
            ["08", "05", "07"][col],
            u.wrapping_sub(20),
            y.wrapping_sub(29),
            2,
        ) || y == 26
            || u == 0
        {
            self.glow
        } else {
            INK
        }
    }

    fn emblem(&self, x: u32, y: u32) -> Rgb {
        let dx = x.abs_diff(64) / 2;
        let r = dx * dx + y.abs_diff(32).pow(2);
        if (482..565).contains(&r) {
            return PORCELAIN;
        }
        if r > 482 {
            return self.accent;
        }
        let steam = (14..27).contains(&y) && dx <= 10 && (dx + ((y / 4) % 2)) % 5 < 2;
        let bowl = if self.cafe {
            (29..43).contains(&y) && dx <= 9
                || (8..24).contains(
                    &(x.abs_diff(86) / 2)
                        .pow(2)
                        .saturating_add(y.abs_diff(35).pow(2)),
                )
        } else {
            (29..44).contains(&y) && dx * dx + (y - 29) * (y - 29) < 249
        };
        if steam || bowl || ((45..47).contains(&y) && dx < 12) {
            PORCELAIN
        } else {
            INK
        }
    }

    // Tile 30 sits on the 1740 × 948 mm counter. The same five-texel
    // inset as the source UVs maps the utensil pots to (13,24) and (51,24).
    fn worktop(&self, u: u32, v: u32) -> Rgb {
        let shadow = |x| (u.abs_diff(x) * 2).pow(2) + v.abs_diff(24).pow(2);
        let distance = shadow(13).min(shadow(51));
        let light = 30 + (u.min(64 - u).min(v).saturating_sub(5) * 6).min(65);
        let shade = (distance * 3).clamp(15, 100);
        let speck = noise(u, v) % 27;
        [89, 64, 60].map(|c| ((c + speck) * light * shade / 10000) as u8)
    }

    fn paint(&self, x: u32, y: u32) -> Rgb {
        let tile = y / 64 * 8 + x / 64;
        let u = x % 64;
        let v = y % 64;
        let grain = noise(x, y);
        let wood = noise(x / 3, y / 23) % 18 + grain % 6;
        let warm = if self.cafe {
            [59, 41, 34]
        } else {
            [104, 46, 21]
        };
        let (color, value) = match tile {
            0 => ([24, 26, 34], 110 - v / 2),
            1 => (
                [194, 115, 48],
                75 + 65_u32.saturating_sub(v.abs_diff(24) * 3),
            ),
            2 => (warm, 83 + wood),
            3 => (PORCELAIN, 92 + grain % 9),
            4 => (self.accent, 103 - v / 2),
            5 => (self.glow, 110),
            6 => ([105, 125, 154], 55 + u.abs_diff(28) * 2),
            7 => (INK, 100),
            8 => {
                let grout = u.is_multiple_of(9) || v.is_multiple_of(8);
                let light = 27
                    + (u.min(64 - u).saturating_sub(5) * 3).min(30)
                    + 34_u32.saturating_sub(v.abs_diff(39) * 3)
                    + noise(u / 9, v / 8) % 14;
                (if grout { INK } else { self.accent }, light)
            }
            9 => (
                warm,
                ([24, 135, 102, 75, 57, 33][u as usize % 6] + wood)
                    * (36 + 64_u32.saturating_sub(v.abs_diff(16) * 2))
                    / 100,
            ),
            10 => (
                if (9..15).contains(&v) || (48..53).contains(&v) {
                    self.accent
                } else {
                    PORCELAIN
                },
                96 - v / 2,
            ),
            11 => (
                [64, 49, 49],
                if v < 9 || u < 8 { 155 } else { 70 + grain % 42 },
            ),
            12..=15 => (
                [[91, 41, 14], [198, 37, 19], [39, 121, 83], PORCELAIN][(tile - 12) as usize],
                69 + u.abs_diff(28) + grain % 18,
            ),
            16..=19 => return self.menu(x, v),
            20..=21 => {
                let name = if self.cafe { "BEAN" } else { "SOBA" };
                let text = ink(
                    self.font,
                    name,
                    (x % 128).wrapping_sub(17),
                    v.wrapping_sub(17),
                    3,
                );
                (if text { INK } else { self.glow }, 100)
            }
            22..=23 => {
                let label = if self.cafe { "HACHI" } else { "MISO" };
                let text = ink(
                    self.font,
                    label,
                    (x % 128).wrapping_sub(if self.cafe { 23 } else { 32 }),
                    v.wrapping_sub(24),
                    2,
                );
                (
                    if text || v == 48 || v == 51 {
                        PORCELAIN
                    } else {
                        self.accent
                    },
                    105 - u.abs_diff(32) / 2 - (u % 12).abs_diff(6) * 4 + grain % 9,
                )
            }
            24..=25 => return self.emblem(x % 128, v),
            26..=27 => (if (x + v) % 17 < 6 { INK } else { self.accent }, 103),
            28 => (
                if grain.is_multiple_of(7) {
                    [66, 117, 35]
                } else {
                    PORCELAIN
                },
                78 + grain % 38,
            ),
            29 => ([79, 24, 11], 92 + grain % 15),
            30 => return self.worktop(u, v),
            31 => {
                let shadow = |x| u.abs_diff(x).pow(2) * 3 + v.abs_diff(32).pow(2);
                let edge = shadow(22).min(shadow(50) * 2).min(200);
                (
                    warm,
                    (if v % 3 == 1 { 55 } else { 110 }) * (edge + 35) / 235 + grain % 12,
                )
            }
            _ => unreachable!(),
        };
        color.map(|channel| (u32::from(channel) * value / 100).min(255) as u8)
    }
}

pub(super) fn paint_sheet() -> TextureAsset {
    let font = GlyphAtlas::new();
    let mut pixels = Vec::with_capacity(512 * 512 * 4);
    for finish in [
        Finish {
            font: &font,
            cafe: false,
            accent: [166, 31, 18],
            glow: [255, 163, 62],
        },
        Finish {
            font: &font,
            cafe: true,
            accent: [14, 94, 111],
            glow: [109, 228, 217],
        },
    ] {
        for y in 0..256 {
            for x in 0..512 {
                pixels.extend(finish.paint(x, y));
                pixels.push(255);
            }
        }
    }
    paint::texture(512, 512, pixels)
}
