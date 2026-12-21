//! The checking and timing paths are separate to keep readback out of timings.
use super::{ENTRY, SIZE, View, camera, draw, paint::SHOPS};
use engine_renderer::{
    CapturedFrame, Renderer,
    glyph_atlas::{ATLAS_WIDTH, GlyphAtlas},
};
use engine_shell::ShellApp;
use engine_slice::math::percentile;
use std::{io::Write, path::Path, time::Instant};

pub(super) fn save(dir: &Path, name: &str, pixels: &CapturedFrame) {
    let mut file = std::io::BufWriter::new(
        std::fs::File::create_new(dir.join(format!("{name}.ppm"))).unwrap(),
    );
    writeln!(file, "P6\n{} {}\n255", pixels.width, pixels.height).unwrap();
    for y in 0..pixels.height {
        for x in 0..pixels.width {
            file.write_all(&pixels.pixel_rgba(x, y)[..3]).unwrap();
        }
    }
    file.flush().unwrap();
}

// Project the centre of each expected font cell independently of the
// sign painter. Verify ink AND negative space through the final tonemap.
fn contrast(frame: &CapturedFrame, view: View, name: &str, font: &GlyphAtlas) -> (u8, u8) {
    let m = camera(SIZE, view).view_proj;
    let mut dimmest = 255;
    let mut brightest = 0;
    for (letter, code) in name.bytes().enumerate() {
        for row in 0..8 {
            for col in 0..8 {
                let u = (91 + 6 * (letter as u32 * 8 + col)) as f32 / 512.;
                let v = (30 + 6 * row) as f32 / 96.;
                let x = view.x + (u - 0.5) * 7.1;
                let y = 4.33 - 1.32 * v;
                let clip = |i: usize| x * m[0][i] + y * m[1][i] + 0.28 * m[2][i] + m[3][i];
                let px = ((1. + clip(0) / clip(3)) * frame.width as f32 * 0.5) as u32;
                let py = ((1. - clip(1) / clip(3)) * frame.height as f32 * 0.5) as u32;
                let [r, g, b, _] = frame.pixel_rgba(px, py);
                let light = r.min(g).min(b);
                let atlas_x = u32::from(code % 16) * 8 + col;
                let atlas_y = u32::from(code / 16) * 8 + row;
                if font.atlas_bitmap()[(atlas_y * ATLAS_WIDTH + atlas_x) as usize] != 0 {
                    dimmest = dimmest.min(light);
                } else {
                    brightest = brightest.max(light);
                }
            }
        }
    }
    (dimmest, brightest)
}

pub(super) fn lettering(frame: &CapturedFrame, view: View, name: &str, font: &GlyphAtlas) {
    let (dimmest, brightest) = contrast(frame, view, name, font);
    println!(
        "{name} cells={} min_ink={dimmest} max_gap={brightest}",
        name.len() * 64
    );
    assert!(
        dimmest >= 180 && brightest < 120,
        "lost sign contrast on {name}"
    );
    // An alternate word of the same length must fail on these exact pixels.
    let mut wrong = name.as_bytes().to_vec();
    wrong.reverse();
    let (ink, gap) = contrast(frame, view, std::str::from_utf8(&wrong).unwrap(), font);
    assert!(
        ink < 180 || gap >= 120,
        "the mirrored word passed as {name}"
    );
}

/// The independent atlas oracle for a deliberately invalid sign. A blank,
/// blurred, reversed, or wrong word must not satisfy the expected label's
/// ink-and-negative-space contract on the final presented pixels.
pub(super) fn lettering_rejected(frame: &CapturedFrame, view: View, name: &str, font: &GlyphAtlas) {
    let (ink, gap) = contrast(frame, view, name, font);
    println!(
        "rejected {name} cells={} min_ink={ink} max_gap={gap}",
        name.len() * 64
    );
    assert!(
        ink < 180 || gap >= 120,
        "invalid sign unexpectedly passed as {name}"
    );
}

pub fn check(app: &mut ShellApp, renderer: &mut Renderer, dir: &Path) {
    std::fs::create_dir(dir).expect("provide a new capture directory");
    let mut capture = |view, wet| {
        let _ = app.frame();
        renderer.request_frame_capture().unwrap();
        assert!(draw(renderer, SIZE, view, wet).presented);
        let pixels = renderer.take_frame_capture().unwrap().unwrap();
        assert_eq!((pixels.width, pixels.height), SIZE);
        pixels
    };
    let entry = capture(ENTRY, true);
    save(dir, "entry", &entry);
    let dry = capture(ENTRY, false);
    save(dir, "dry", &dry);
    let ground_offset = entry.bytes.len() * 3 / 4;
    // Merely darkening the road passes a difference test even if an
    // opaque surface blocks the reflected camera. Require returned light.
    let brightened = entry.bytes[ground_offset..]
        .as_chunks::<4>()
        .0
        .iter()
        .zip(dry.bytes[ground_offset..].as_chunks::<4>().0)
        .filter(|(a, b)| (0..3).any(|i| a[i].saturating_sub(b[i]) > 30))
        .count();
    println!("lower quarter pixels brightened by reflections: {brightened}");
    assert!(
        brightened > 20_000,
        "shop lights are missing from the wet ground"
    );
    let font = GlyphAtlas::new();
    for (lot, (name, _, _)) in SHOPS.iter().enumerate() {
        let view = View {
            x: 8. * lot as f32,
            z: 6.,
            yaw: 0.,
            pitch: 0.1,
        };
        let pixels = capture(view, true);
        save(dir, &format!("shop-{lot}"), &pixels);
        lettering(&pixels, view, name, &font);
    }
    let end = capture(
        View {
            x: 34.,
            z: 4.6,
            yaw: 1.13,
            pitch: 0.085,
        },
        true,
    );
    save(dir, "return", &end);
    assert!(
        capture(ENTRY, true).bytes == entry.bytes,
        "entry must reproduce after toggling"
    );
    println!("validation complete, wet return identical");
}

pub fn bench(app: &mut ShellApp, renderer: &mut Renderer) {
    let mut input = engine_shell::InputSnapshot::default();
    for wet in [false, true] {
        let mut cpu = Vec::with_capacity(480);
        let mut gpu = Vec::with_capacity(480);
        for i in 0..528_i32 {
            let view = View {
                x: 0.15 * (240 - (i - 288).abs()).max(0) as f32 - 2.,
                yaw: -0.47,
                ..ENTRY
            };
            app.frame_into(&mut input);
            if input.quit_requested {
                eprintln!("benchmark cancelled before completion");
                std::process::exit(2);
            }
            assert_eq!(
                app.window_size(),
                SIZE,
                "benchmark requires a fixed drawable"
            );
            let start = Instant::now();
            let result = draw(renderer, SIZE, view, wet);
            let submit_ms = start.elapsed().as_secs_f64() * 1000.;
            assert!(result.presented);
            if i >= 48 {
                cpu.push(submit_ms);
                gpu.extend(result.gpu_render_ms);
            }
        }
        for (label, data) in [("submit", &cpu), ("gpu", &gpu)] {
            if data.is_empty() {
                println!("{label} unsupported");
                continue;
            }
            println!(
                "wet={wet} {label} samples={} p50_ms={:.4} p99_ms={:.4}",
                data.len(),
                percentile(data, 0.5),
                percentile(data, 0.99)
            );
        }
    }
}
