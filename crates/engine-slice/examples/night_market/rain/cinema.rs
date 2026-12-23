//! Three original prints on a single shared sheet. Each print has a
//! dark border so filtering across the trim cannot splice adjacent titles.
use super::{
    View, append_draw,
    paint::{self, Rgb},
};
use engine_renderer::{
    LitVertex, SceneProgram, TextureAsset, glyph_atlas::GlyphAtlas, lit_scene::Material,
};

pub const SIZE: (u32, u32) = (768, 352);
pub const PREMIERE: View = View {
    x: 20.57,
    z: 2.53,
    yaw: -0.51,
    pitch: -0.15,
};
pub const MATINEE: View = View {
    x: 26.7,
    z: 2.41,
    yaw: 0.,
    pitch: -0.16,
};
const PAPER: Rgb = [255, 226, 168];
const INK: Rgb = [9, 12, 28];

fn mix(a: Rgb, b: Rgb, t: i32) -> Rgb {
    let t = t.clamp(0, 255);
    std::array::from_fn(|i| ((a[i] as i32 * (255 - t) + b[i] as i32 * t + 127) / 255) as u8)
}

fn planet(x: i32, y: i32, n: u32) -> Rgb {
    let radius = (x - 128).pow(2) + (y - 124).pow(2);
    let mut c = if radius < 96 * 96 {
        if (y + 4) % 23 < y / 38 {
            [106, 35, 75]
        } else {
            mix(PAPER, [249, 48, 85], y)
        }
    } else if n % 313 < 4 {
        PAPER
    } else {
        mix([10, 11, 47], [190, 35, 112], y)
    };
    let streak = 2 * x + 5 * y;
    if (740..=764).contains(&streak) && (x - 128).abs() < 119 {
        c = if streak % 11 < 2 {
            INK
        } else {
            [255, 186, 123]
        };
    }
    // The near ridge and launch gantry cross the rings.
    for layer in 0..3 {
        let span = 14 + layer * 5;
        let block = x / span;
        let k = paint::noise(block as u32, layer as u32);
        let roof = 205 + layer * 18 - (k % 62) as i32;
        if y >= roof || (x % span == 4 && y > roof - 14) {
            c = if x % span > 3 && x % 5 < 2 && y % 6 < 2 && n % 9 < 5 {
                [239, 93, 67]
            } else {
                [[111, 33, 85], [49, 23, 67], INK][layer as usize]
            };
        }
    }
    c
}

fn rail(x: i32, y: i32, n: u32) -> Rgb {
    let d = (x - 113).abs();
    let mut c = mix([7, 14, 57], [57, 233, 224], y * 2);
    if y < 128 && n.is_multiple_of(211) {
        c = PAPER;
    }
    if (x - 165).pow(2) + (y - 83).pow(2) < 31 * 31 {
        c = [237, 255, 231];
    }
    // Receding viaduct and a passing silver train, seen head on.
    if y > 138 {
        let t = y - 138;
        c = if (d * 5 - 2 * t).abs() < 5 + t / 8 {
            [252, 196, 133]
        } else if d < t && (t * t / 112) % 9 < 2 {
            [47, 96, 132]
        } else {
            mix([39, 103, 133], INK, t * 2)
        };
    }
    if d > 65 && y > 135 - ((d - 55) * 2 + (n % 6) as i32) {
        c = if (x + 3 * y) % 21 == 0 {
            [23, 126, 139]
        } else {
            [16, 39, 68]
        };
    }
    if (95..178).contains(&y) && d < 39 && d * 2 + (y - 138).abs() < 104 {
        c = if y < 104 || (y > 146 && y < 155) {
            [245, 69, 66]
        } else if (111..137).contains(&y) && d < 33 && d > 2 {
            [9, 25, 52]
        } else if (d - 24).pow(2) + (y - 159).pow(2) < 20 {
            PAPER
        } else if y > 170 {
            INK
        } else {
            mix([178, 236, 218], [28, 72, 123], d * 5)
        };
    }
    if (y - 159).abs() < 2 && d < 63 {
        c = PAPER;
    }
    c
}

fn summit(x: i32, y: i32) -> Rgb {
    let mut c = if (x - 134).pow(2) + (y - 106).pow(2) < 77 * 77 {
        [241, 45, 33]
    } else {
        mix([249, 144, 72], PAPER, y)
    };
    for (peak, top, color) in [
        (81, 112, [202, 83, 57]),
        (171, 126, [117, 47, 55]),
        (58, 162, [63, 24, 44]),
    ] {
        let slope = (x - peak).abs();
        if y > top + slope * 3 / 5 + (x % 9) / 4 {
            c = if y < top + 19 + (x % 12) / 2 {
                PAPER
            } else {
                color
            };
        }
    }
    // Three upturned tiled roofs silhouetted against the evening sun.
    let dx = (x - 143).abs();
    if (y >= 105 && dx <= 1) || (y >= 137 && dx < 15) {
        c = INK;
    }
    for i in 0..3 {
        let h = y - 128 - i * 23;
        if dx < 30 + i * 6 && (h - dx / 3).abs() < 6 && h < 13 - dx / 15 {
            c = INK;
        }
        if (15..22).contains(&h) && dx < 11 && dx % 5 < 2 {
            c = PAPER;
        }
    }
    if y > 220 - (x - 96).abs() / 4 {
        c = INK;
    }
    c
}

pub fn sheet() -> TextureAsset {
    let font = GlyphAtlas::new();
    let mut bytes = Vec::with_capacity((SIZE.0 * SIZE.1 * 4) as usize);
    for j in 0..SIZE.1 {
        for i in 0..SIZE.0 {
            let (x, y) = (i % 256, j);
            let panel = (i / 256) as usize;
            let n = paint::noise(i, j);
            let (title, line, accent) = [
                ("ORBIT", "A DISTANT SIGNAL", [255, 78, 104]),
                ("NIGHT", "THE LAST EXPRESS", [91, 231, 218]),
                ("EMBER", "THE SILENT RIDGE", [255, 106, 52]),
            ][panel];
            let edge = x.min(255 - x).min(y.min(351 - y));
            let color = if edge < 8 {
                INK
            } else if edge < 10 || y == 250 || y == 305 {
                accent
            } else if edge < 15 {
                INK
            } else if y < 246 {
                let (a, b) = (x as i32, y as i32);
                let image = match panel {
                    0 => planet(a, b, n),
                    1 => rail(a, b, n),
                    _ => summit(a, b),
                };
                image.map(|v| v.saturating_sub((n % 13) as u8))
            } else if (28..228).contains(&x)
                && (259..299).contains(&y)
                && paint::ink(&font, title, x - 28, y - 259, 5)
            {
                PAPER
            } else if ((64..192).contains(&x)
                && (315..323).contains(&y)
                && paint::ink(&font, line, x - 64, y - 315, 1))
                || ((330..333).contains(&y) && (111..145).contains(&x))
            {
                accent
            } else {
                INK
            };
            bytes.extend(color);
            bytes.push(255);
        }
    }
    paint::texture(SIZE.0, SIZE.1, bytes)
}

pub(super) fn attach(scene: &mut SceneProgram, texture: TextureAsset) {
    let mut vertices = Vec::with_capacity(18);
    for (i, (x, _)) in crate::market::bays(3).filter(|(_, door)| !door).enumerate() {
        for [u, v] in [[0., 1.], [1., 1.], [1., 0.], [0., 1.], [1., 0.], [0., 0.]] {
            vertices.push(LitVertex {
                pos: [x + (u - 0.5) * 1.46, 2.25 - v * 2.01, 0.19],
                uv: [
                    (256. * i as f32 + 4. + 248. * u) / SIZE.0 as f32,
                    (4. + 344. * v) / SIZE.1 as f32,
                ],
                normal: [0., 0., 1.],
            });
        }
    }
    append_draw(
        scene,
        vertices,
        texture,
        Material {
            texture: 0,
            specular: [0.; 3],
            shininess: 1,
        },
    );
}
