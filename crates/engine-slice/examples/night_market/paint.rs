//! Original shop fronts and wet paving. Generated once, before attachment.
use engine_renderer::{
    TextureAsset, TextureExtent,
    glyph_atlas::{ATLAS_WIDTH, GlyphAtlas},
    textures::TextureRole,
};

pub type Rgb = [u8; 3];
pub const SHOPS: [(&str, &str, Rgb); 5] = [
    ("ORBIT", "RECORDS", [19, 174, 213]),
    ("MISO", "NOODLE BAR", [242, 65, 24]),
    ("KITE", "ELECTRIC", [18, 182, 134]),
    ("LUNA", "CINEMA", [226, 37, 94]),
    ("HACHI", "NIGHT CAFE", [238, 113, 20]),
];

pub fn texture(width: u32, height: u32, bytes: Vec<u8>) -> TextureAsset {
    TextureAsset {
        bytes,
        extent: TextureExtent {
            width,
            height,
            bytes_per_texel: 4,
        },
        role: TextureRole::WorldMaterial,
        cooked: None,
    }
}

// Deterministic fine grain, independent of the order surfaces are built.
pub fn noise(x: u32, y: u32) -> u32 {
    let a = x.wrapping_mul(0x9e3779b9) ^ y.wrapping_mul(0x85ebca6b);
    let b = (a ^ (a >> 16)).wrapping_mul(0x7feb352d);
    b ^ (b >> 15)
}

// Reference the actual atlas ink, with top-left texel coordinates.
pub fn ink(font: &GlyphAtlas, text: &str, x: u32, y: u32, scale: u32) -> bool {
    let (x, y) = (x / scale, y / scale);
    if y >= 8 {
        return false;
    }
    let Some(&c) = text.as_bytes().get((x / 8) as usize) else {
        return false;
    };
    let u = u32::from(c % 16) * 8 + x % 8;
    let v = u32::from(c / 16) * 8 + y;
    font.atlas_bitmap()[(v * ATLAS_WIDTH + u) as usize] != 0
}

pub fn sign(font: &GlyphAtlas, lot: usize) -> TextureAsset {
    let (name, kind, accent) = SHOPS[lot];
    face(font, lot, name, kind, accent)
}

#[cfg(feature = "sqlite")]
pub fn pulse(font: &GlyphAtlas) -> TextureAsset {
    face(font, SHOPS.len(), "PULSE", "SYNTH LAB", [248, 47, 138])
}

pub fn face(font: &GlyphAtlas, lot: usize, name: &str, kind: &str, accent: Rgb) -> TextureAsset {
    let mut pixels = Vec::with_capacity(512 * 96 * 4);
    for y in 0_u32..96 {
        for x in 0_u32..512 {
            let radius = x.abs_diff(51).pow(2) + y.abs_diff(48).pow(2);
            let icon = match lot {
                0 => (200..870).contains(&radius) || radius < 40,
                1 => {
                    (y >= 47 && radius < 890)
                        || (x.abs_diff(51) < 21 && (20..41).contains(&y) && x % 15 < 5)
                }
                2 => x.abs_diff(51) + y.abs_diff(48) < 30 && x.abs_diff(51) > 3,
                3 => radius < 870 && x.abs_diff(64).pow(2) + y.abs_diff(39).pow(2) > 595,
                // A mirrored bank of equalizer bars.
                #[cfg(feature = "sqlite")]
                5 => {
                    let column = x.abs_diff(51);
                    column <= 29
                        && (column + 2) % 8 < 5
                        && y.abs_diff(48) <= [27, 15, 21, 9][((column + 2) / 8) as usize]
                }
                _ => radius < 840 && (y < 49 || y % 8 < 4),
            };
            let color = if ink(font, name, x.wrapping_sub(88), y.wrapping_sub(27), 6) {
                [238, 218, 173]
            } else if icon
                || ink(font, kind, x.wrapping_sub(337), y.wrapping_sub(42), 2)
                || ((336..498).contains(&x) && (y == 29 || y == 65))
                || ((4..508).contains(&x) && (y.abs_diff(47) == 43 || x.abs_diff(256) == 251))
            {
                accent
            } else {
                let glow = 3 + (x.abs_diff(50) / 10).min(25);
                std::array::from_fn(|i| [8, 13, 21][i] + accent[i] / glow as u8)
            };
            pixels.extend(color);
            pixels.push(255);
        }
    }
    texture(512, 96, pixels)
}

pub fn paving() -> TextureAsset {
    // One eight-metre tile per shop. The markings run continuously along
    // the row. Reflection is a separate live planar pass above this paint.
    let mut bytes = Vec::with_capacity(512 * 768 * 4);
    for y in 0..768 {
        for x in 0..512 {
            let n = noise(x, y);
            let grain = (n % 11 + noise(x / 8, y) % 5) as u8;
            let mut color = if y < 135 {
                if x % 48 < 2 || y % 45 < 2 {
                    [9, 13, 21]
                } else {
                    [26, 32, 40]
                }
            } else if y < 145 {
                if x % 64 < 36 {
                    [139, 85, 32]
                } else {
                    [23, 26, 32]
                }
            } else if (153..158).contains(&y) || (167..170).contains(&y) {
                [119, 66, 12]
            } else if (422..431).contains(&y) && x < 222 {
                [104, 117, 123]
            } else {
                [12, 19, 29]
            };
            for c in &mut color {
                *c += grain;
            }
            bytes.extend(color);
            bytes.push(255);
        }
    }
    texture(512, 768, bytes)
}
