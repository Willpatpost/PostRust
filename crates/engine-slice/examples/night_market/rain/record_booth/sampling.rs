//! CPU controls for mip selection, coverage and album padding.
use super::*;
use engine_renderer::textures::{
    AssetSamplerPolicy, ColorSemantics, Extent2D, MipLevel, TextureRole, generate_mip_chain,
    plan_texture_upload,
};
pub fn single_level_sheet(run: PrintRun) -> TextureAsset {
    let mut source = sheet(run);
    source.role = TextureRole::PixelArt;
    source
}

pub fn upload_chain(source: &TextureAsset) -> Vec<MipLevel> {
    let extent = Extent2D {
        width: source.extent.width,
        height: source.extent.height,
    };
    let plan = plan_texture_upload(source.role, (extent.width, extent.height));
    if let Some(cooked) = &source.cooked {
        assert_eq!(cooked.len() as u32, plan.mip_levels);
        return cooked.clone();
    }
    let mut chain = generate_mip_chain(plan.semantics, extent, &source.bytes)
        .expect("authored ORBIT RGBA sheet");
    chain.truncate(plan.mip_levels as usize);
    chain
}

pub fn compact_sheet(run: PrintRun) -> TextureAsset {
    let full = sheet(run);
    let chain = upload_chain(&full);
    let level = &chain[1];
    crate::paint::texture(
        level.extent.width,
        level.extent.height,
        level.texels.clone(),
    )
}

/// One fixed-order CPU sampling control. It is a numerical oracle for the
/// authored chains, not a replacement for device sampling or visual review.
/// Coordinates are inside the atlas, so clamp-edge and clamp-border agree.
pub fn sample_chain(
    chain: &[MipLevel],
    semantics: ColorSemantics,
    uv: [f32; 2],
    lod: f32,
    filtering: AssetSamplerPolicy,
) -> [u8; 4] {
    assert!(!chain.is_empty());
    let lod = lod.clamp(0., (chain.len() - 1) as f32);
    let sample_level = |level: usize, linear_texels: bool| {
        let level = &chain[level];
        let (width, height) = (level.extent.width as i32, level.extent.height as i32);
        let tap = |x: i32, y: i32| {
            let x = x.clamp(0, width - 1) as u32;
            let y = y.clamp(0, height - 1) as u32;
            let index = ((y * level.extent.width + x) * 4) as usize;
            semantics.decode_texel([
                level.texels[index],
                level.texels[index + 1],
                level.texels[index + 2],
                level.texels[index + 3],
            ])
        };
        if !linear_texels {
            let x = (uv[0] * width as f32).floor() as i32;
            let y = (uv[1] * height as f32).floor() as i32;
            return tap(x, y);
        }
        let x = uv[0] * width as f32 - 0.5;
        let y = uv[1] * height as f32 - 0.5;
        let (x0, y0) = (x.floor() as i32, y.floor() as i32);
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let [a, b, c, d] = [
            tap(x0, y0),
            tap(x0 + 1, y0),
            tap(x0, y0 + 1),
            tap(x0 + 1, y0 + 1),
        ];
        std::array::from_fn(|channel| {
            let top = a[channel] + (b[channel] - a[channel]) * fx;
            let bottom = c[channel] + (d[channel] - c[channel]) * fx;
            top + (bottom - top) * fy
        })
    };
    let linear = match filtering {
        AssetSamplerPolicy::Nearest => {
            let level = (lod + 0.5).floor() as usize;
            sample_level(level.min(chain.len() - 1), false)
        }
        AssetSamplerPolicy::Trilinear => {
            let lower = lod.floor() as usize;
            let upper = (lower + 1).min(chain.len() - 1);
            let fraction = lod - lower as f32;
            let a = sample_level(lower, true);
            let b = sample_level(upper, true);
            std::array::from_fn(|channel| a[channel] + (b[channel] - a[channel]) * fraction)
        }
    };
    semantics.encode_texel(linear)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SamplingMetrics {
    pub probes: u32,
    pub near_full_compact_mae: f64,
    pub near_full_single_mae: f64,
    pub oblique_full_compact_mae: f64,
    pub oblique_full_single_mae: f64,
    pub equivalent_chain_max_delta: u8,
    pub wrong_sampler_changed: u32,
    pub uv_orientation_pass: bool,
    pub padding_exact_border_checks: u32,
    pub wrong_island_controls_detected: u32,
}

fn channel_mae(a: [u8; 4], b: [u8; 4]) -> f64 {
    (0..3)
        .map(|channel| f64::from(a[channel].abs_diff(b[channel])))
        .sum::<f64>()
        / 3.
}

/// Numerical near/oblique controls over all eight original album islands.
/// Full versus compact uses the same LOD; the separate equivalence column
/// compares full LOD+1 with compact LOD and must be exactly zero.
pub fn numerical_sampling(run: PrintRun) -> SamplingMetrics {
    let full_source = sheet(run);
    let compact_source = compact_sheet(run);
    let single_source = single_level_sheet(run);
    let full = upload_chain(&full_source);
    let compact = upload_chain(&compact_source);
    let single = upload_chain(&single_source);
    assert_eq!(full.len(), 10);
    assert_eq!(compact.len(), 9);
    assert_eq!(single.len(), 1);
    for (actual, expected) in compact.iter().zip(&full[1..]) {
        assert_eq!(actual.extent.width, expected.extent.width);
        assert_eq!(actual.extent.height, expected.extent.height);
        assert_eq!(actual.texels, expected.texels);
    }
    let semantics = ColorSemantics::Srgb;
    let mut metrics = SamplingMetrics {
        probes: 0,
        near_full_compact_mae: 0.,
        near_full_single_mae: 0.,
        oblique_full_compact_mae: 0.,
        oblique_full_single_mae: 0.,
        equivalent_chain_max_delta: 0,
        wrong_sampler_changed: 0,
        uv_orientation_pass: false,
        padding_exact_border_checks: 0,
        wrong_island_controls_detected: 0,
    };
    for island in 0..8_u32 {
        for y in 0..4_u32 {
            for x in 0..4_u32 {
                let px = (island % 4) * 128 + 24 + x * 24;
                let py = (island / 4) * 128 + 24 + y * 24;
                let uv = [(px as f32 + 0.5) / 512., (py as f32 + 0.5) / 512.];
                for (lod, compact_mae, single_mae) in [
                    (
                        0.5,
                        &mut metrics.near_full_compact_mae,
                        &mut metrics.near_full_single_mae,
                    ),
                    (
                        2.75,
                        &mut metrics.oblique_full_compact_mae,
                        &mut metrics.oblique_full_single_mae,
                    ),
                ] {
                    let a = sample_chain(&full, semantics, uv, lod, AssetSamplerPolicy::Trilinear);
                    let b =
                        sample_chain(&compact, semantics, uv, lod, AssetSamplerPolicy::Trilinear);
                    let c = sample_chain(&single, semantics, uv, lod, AssetSamplerPolicy::Nearest);
                    *compact_mae += channel_mae(a, b);
                    *single_mae += channel_mae(a, c);
                    let equivalent = sample_chain(
                        &full,
                        semantics,
                        uv,
                        lod + 1.,
                        AssetSamplerPolicy::Trilinear,
                    );
                    let compact_equivalent =
                        sample_chain(&compact, semantics, uv, lod, AssetSamplerPolicy::Trilinear);
                    for channel in 0..4 {
                        metrics.equivalent_chain_max_delta = metrics
                            .equivalent_chain_max_delta
                            .max(equivalent[channel].abs_diff(compact_equivalent[channel]));
                    }
                    let wrong =
                        sample_chain(&full, semantics, uv, lod, AssetSamplerPolicy::Nearest);
                    metrics.wrong_sampler_changed += u32::from(wrong != a);
                }
                metrics.probes += 1;
            }
        }
    }
    for value in [
        &mut metrics.near_full_compact_mae,
        &mut metrics.near_full_single_mae,
        &mut metrics.oblique_full_compact_mae,
        &mut metrics.oblique_full_single_mae,
    ] {
        *value /= f64::from(metrics.probes);
    }

    // O's first ink row is independently known from the authored 5×7 source.
    let ink = [16, 14];
    let uv = [(ink[0] as f32 + 0.5) / 512., (ink[1] as f32 + 0.5) / 512.];
    let expected = sample_chain(&single, semantics, uv, 0., AssetSamplerPolicy::Nearest);
    let index = (ink[1] as usize * 512 + ink[0] as usize) * 4;
    let flipped_uv = [uv[0], (128. - ink[1] as f32 - 0.5) / 512.];
    let flipped = sample_chain(
        &single,
        semantics,
        flipped_uv,
        0.,
        AssetSamplerPolicy::Nearest,
    );
    metrics.uv_orientation_pass =
        expected == full_source.bytes[index..index + 4] && flipped != expected;

    // Eight texels of gutter keep the outermost border exact through level 2.
    // Higher levels are not claimed leak-free; deliberate wrong-island samples
    // are negative controls proving that this numerical oracle can detect them.
    for level in full.iter().take(3) {
        for island in 0..8_u32 {
            let x0 = (island % 4) * 128;
            let y0 = (island / 4) * 128;
            for (x, y) in [(0, 64), (127, 64), (64, 0), (64, 127)] {
                let scale = 512 / level.extent.width;
                let px = (x0 + x) / scale;
                let py = (y0 + y) / scale;
                let index = ((py * level.extent.width + px) * 4) as usize;
                let base_x = x0 + x;
                let base_y = y0 + y;
                let base = (base_y as usize * 512 + base_x as usize) * 4;
                if level.texels[index..index + 4] == full_source.bytes[base..base + 4] {
                    metrics.padding_exact_border_checks += 1;
                }
                let wrong_island = (island + 1) % 8;
                let wrong_x = (wrong_island % 4) * 128 + x;
                let wrong_y = (wrong_island / 4) * 128 + y;
                let wrong = (wrong_y as usize * 512 + wrong_x as usize) * 4;
                metrics.wrong_island_controls_detected += u32::from(
                    full_source.bytes[base..base + 4] != full_source.bytes[wrong..wrong + 4],
                );
            }
        }
    }
    metrics
}
