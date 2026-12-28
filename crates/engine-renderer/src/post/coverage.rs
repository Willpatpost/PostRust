//! Area integration for the CPU bloom reference. Use absolute endpoints in
//! u64 here so the oracle is independent of the shader's local offsets.

use super::{bloom_extent, bright_pass_rgb};

fn footprint(cell: u32, scene: u32, mip: u32) -> impl Iterator<Item = (usize, f32)> {
    // In units of 1/mip of a pixel, the cell spans scene units and
    // each source pixel spans mip units. Adjacent cells share one edge.
    let scale = u64::from(mip);
    let lo = u64::from(cell) * u64::from(scene);
    let hi = lo + u64::from(scene);
    (lo / scale..hi.div_ceil(scale)).map(move |i| {
        let overlap = hi.min((i + 1) * scale) - lo.max(i * scale);
        (i as usize, overlap as f32 / scene as f32)
    })
}

pub(super) fn bright_texel(hdr: &[[f32; 3]], size: (u32, u32), cell: (u32, u32)) -> [f32; 3] {
    let mip = bloom_extent(size);
    let mut sum = [0.0; 3];
    for (y, wy) in footprint(cell.1, size.1, mip.1) {
        let mut row = [0.0; 3];
        for (x, wx) in footprint(cell.0, size.0, mip.0) {
            let bright = bright_pass_rgb(hdr[y * size.0 as usize + x]);
            for c in 0..3 {
                row[c] += bright[c] * wx;
            }
        }
        for c in 0..3 {
            sum[c] += row[c] * wy;
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::post::{BloomFilter, bloom_mip_from_hdr, bloom_mip_with_filter};

    #[test]
    fn a_single_highlight_retains_its_energy_at_all_sixteen_grid_phases() {
        let mut missed = 0;
        for phase in 0..16 {
            let mut hdr = [[0.; 3]; 16];
            hdr[phase] = [8., 1.25, 0.75];
            let mip = bloom_mip_with_filter(&hdr, (4, 4), BloomFilter::Coverage);
            assert_eq!(mip, [[0.5, 0.625 / 16., 0.]]);
            let centre = bloom_mip_from_hdr(&hdr, (4, 4));
            assert_eq!(
                centre,
                bloom_mip_with_filter(&hdr, (4, 4), BloomFilter::Centre)
            );
            missed += usize::from(centre[0][0] == 0.);
        }
        assert_eq!(missed, 12);
    }

    #[test]
    fn coverage_partitions_every_pixel_including_tiny_and_odd_tails() {
        for scene in (1..=257).chain([719, 1081, 3843, 8191, 16383]) {
            let mip = bloom_extent((scene, 1)).0;
            let mut shares = vec![0.; scene as usize];
            for cell in 0..mip {
                let mut total = 0.;
                let mut taps = 0;
                for (pixel, weight) in footprint(cell, scene, mip) {
                    shares[pixel] += weight;
                    total += weight;
                    taps += 1;
                }
                assert!((total - 1.).abs() <= 2. * f32::EPSILON);
                assert!(taps <= 7);
            }
            for share in shares {
                assert!((share - mip as f32 / scene as f32).abs() <= f32::EPSILON);
            }
        }
    }

    #[test]
    fn coverage_splits_a_boundary_light_and_includes_the_last_corner() {
        let mut hdr = [[0.; 3]; 9 * 11];
        // Both axes bisect the centre pixel. The far corner belongs only
        // to the final cell. Each cell covers 4.5 x 5.5 source pixels.
        hdr[5 * 9 + 4] = [99., 0., 0.];
        hdr[9 * 11 - 1] = [0., 99., 0.];
        for y in 0..2 {
            for x in 0..2 {
                let [r, g, b] = bright_texel(&hdr, (9, 11), (x, y));
                assert!((r - 1.).abs() < 1e-6);
                let green = if x == 1 && y == 1 { 4. } else { 0. };
                assert!((g - green).abs() < 1e-6);
                assert_eq!(b, 0.);
            }
        }
    }
}
