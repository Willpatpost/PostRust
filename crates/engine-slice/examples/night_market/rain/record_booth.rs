//! Original ORBIT listening-booth authoring, pending parent-module integration.
//! The real glTF importer supplies one indexed static mesh. Example-only UV
//! rotation gives each placement different album art from the stored print.

use engine_renderer::{
    SceneProgram, TextureAsset,
    lit_scene::Material,
    textures::{
        AssetSamplerPolicy, ColorSemantics, Extent2D, MipLevel, TextureRole, generate_mip_chain,
        plan_texture_upload,
    },
};
use engine_slice::app::gltf;

pub const MODEL: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/night-counter/record_booth/orbit_booth.glb"
));
pub const MID_MODEL: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/night-counter/record_booth/orbit_booth_mid.glb"
));
const SHEET_A: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/night-counter/record_booth/orbit_sheet_a.rgba"
));
const SHEET_B: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/night-counter/record_booth/orbit_sheet_b.rgba"
));
pub const SHEET_WIDTH: u32 = 512;
pub const SHEET_HEIGHT: u32 = 512;
pub const BOUNDS_MIN: [f32; 3] = [-0.85, 0.004, -0.38];
pub const BOUNDS_MAX: [f32; 3] = [0.85, 2.62, 1.121];
pub const SHELL_TRIANGLES: u32 = 92;

const _: () = {
    assert!(BOUNDS_MAX[0] - BOUNDS_MIN[0] <= 1.70);
    assert!(2.71 - BOUNDS_MAX[1] >= 0.09);
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    Full,
    MidDistance,
}

impl Quality {
    pub fn model(self) -> &'static [u8] {
        match self {
            Self::Full => MODEL,
            Self::MidDistance => MID_MODEL,
        }
    }

    pub fn triangles(self) -> u32 {
        match self {
            Self::Full => 1130,
            Self::MidDistance => 622,
        }
    }

    pub fn definition_name(self) -> &'static str {
        match self {
            Self::Full => "ORBIT booth full",
            Self::MidDistance => "ORBIT booth mid-distance explicit",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrintRun {
    A,
    B,
}

impl PrintRun {
    pub fn definition_name(self) -> &'static str {
        match self {
            Self::A => "ORBIT album print A",
            Self::B => "ORBIT album print B",
        }
    }

    fn source(self) -> &'static [u8] {
        match self {
            Self::A => SHEET_A,
            Self::B => SHEET_B,
        }
    }
}

pub fn sheet(run: PrintRun) -> TextureAsset {
    crate::paint::texture(SHEET_WIDTH, SHEET_HEIGHT, run.source().to_vec())
}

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

pub fn locations() -> [[f32; 3]; 3] {
    let mut seats = crate::market::bays(0).filter(|(_, door)| !*door);
    std::array::from_fn(|_| {
        let (x, _) = seats.next().expect("three non-door ORBIT bays");
        [x, 0., 0.]
    })
}

fn stamps_for(placements: [[f32; 3]; 3]) -> [[f32; 5]; 9] {
    const RELATIVE: [[f32; 5]; 3] = [
        [0., 0.36, 0.88, 0.80, 211.],
        [-0.56, 0.70, 0.24, 0.28, 198.],
        [0.60, 0.72, 0.22, 0.24, 198.],
    ];
    let mut stamps = [[0.; 5]; 9];
    for (slot, [x, _, z]) in placements.into_iter().enumerate() {
        for (index, stamp) in RELATIVE.into_iter().enumerate() {
            let mut world = stamp;
            world[0] += x;
            world[1] += z;
            stamps[slot * 3 + index] = world;
        }
    }
    stamps
}

/// World-space contact stamps at the authored pivots for standalone exports.
pub fn contact_stamps() -> [[f32; 5]; 9] {
    stamps_for(locations())
}

pub struct Kit {
    model: SceneProgram,
    prints: [TextureAsset; 3],
    pub locations: [[f32; 3]; 3],
    pub quality: Quality,
}

impl Kit {
    pub fn embedded(quality: Quality) -> Self {
        Self {
            model: gltf::import(quality.model()).expect("admitted ORBIT booth GLB"),
            prints: std::array::from_fn(|slot| {
                sheet(if slot == 1 { PrintRun::B } else { PrintRun::A })
            }),
            locations: locations(),
            quality,
        }
    }

    pub fn with_prints(mut self, prints: [TextureAsset; 3]) -> Self {
        self.prints = prints;
        self
    }

    pub fn from_store(
        bytes: &[u8],
        prints: [TextureAsset; 3],
        placements: [[f32; 3]; 3],
        quality: Quality,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let model = gltf::import(bytes)?;
        if model
            .indexed
            .as_ref()
            .is_none_or(|indexed| indexed.stream.len() != quality.triangles() * 3)
            || model.bounds.min != BOUNDS_MIN
            || model.bounds.max != BOUNDS_MAX
            || model.materials.len() != 1
            || model.mesh.vertices.iter().any(|vertex| {
                vertex
                    .uv
                    .into_iter()
                    .any(|coord| !(0.0..1.0).contains(&coord))
            })
        {
            return Err("incompatible ORBIT booth geometry".into());
        }
        if prints.iter().any(|texture| {
            texture.role != TextureRole::WorldMaterial
                || (texture.extent.width, texture.extent.height) != (SHEET_WIDTH, SHEET_HEIGHT)
        }) {
            return Err("incompatible ORBIT print role or dimensions".into());
        }
        let expected = locations();
        for (actual, expected) in placements.into_iter().zip(expected) {
            if (actual[0] - expected[0]).abs() > 0.03
                || actual[1] != 0.
                || !(0.0..=0.2).contains(&actual[2])
            {
                return Err("ORBIT booth left its non-door bay or pavement".into());
            }
        }
        Ok(Self {
            model,
            prints,
            locations: placements,
            quality,
        })
    }

    /// Contact shade follows the actual stored pivots, including an allowed
    /// sidewalk slide, rather than the generator's original coordinates.
    pub fn contact_stamps(&self) -> [[f32; 5]; 9] {
        stamps_for(self.locations)
    }

    pub fn attach(self, scene: &mut SceneProgram) {
        let asset = self.model;
        let indices = asset.indexed.expect("indexed ORBIT booth").stream;
        let material: Material = asset.materials[0];
        for (slot, ([x, _, z], print)) in self.locations.into_iter().zip(self.prints).enumerate() {
            let mut vertices = Vec::with_capacity(indices.len() as usize);
            for position in 0..indices.len() {
                let mut vertex = asset.mesh.vertices[indices.index(position) as usize];
                vertex.uv = placement_uv(vertex.uv, slot);
                vertex.pos[0] += x;
                vertex.pos[2] += z;
                vertices.push(vertex);
            }
            super::append_draw(scene, vertices, print, material);
        }
    }
}

/// Rotate whole album islands, including their padding, without rotating the
/// local UV axes. Trim UVs in the lower half are completely untouched.
pub fn placement_uv(uv: [f32; 2], slot: usize) -> [f32; 2] {
    if uv[1] >= 0.5 {
        return uv;
    }
    let column = (uv[0] * 4.).floor() as usize;
    let row = (uv[1] * 4.).floor() as usize;
    let island = row * 4 + column;
    let local = [uv[0] * 4. - column as f32, uv[1] * 4. - row as f32];
    let rotated = (island + slot * 3) % 8;
    [
        (rotated % 4) as f32 / 4. + local[0] / 4.,
        (rotated / 4) as f32 / 4. + local[1] / 4.,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_renderer::LitVertex;

    fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }

    fn diff(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|axis| a[axis] - b[axis])
    }

    fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
        (0..3).map(|axis| a[axis] * b[axis]).sum()
    }

    #[test]
    fn real_import_preserves_bounds_winding_and_display_uv_orientation() {
        for quality in [Quality::Full, Quality::MidDistance] {
            let bytes = quality.model();
            let (_, mut stored) = gltf::import_for_store(bytes).unwrap();
            assert_eq!(gltf::admitted_mesh_source(&stored).unwrap(), bytes);
            assert!(gltf::admitted_mesh_source(bytes).is_err());
            stored.push(0);
            assert!(gltf::admitted_mesh_source(&stored).is_err());
            let asset = gltf::import(bytes).unwrap();
            assert_eq!(asset.bounds.min, BOUNDS_MIN);
            assert_eq!(asset.bounds.max, BOUNDS_MAX);
            let indices = &asset.indexed.as_ref().unwrap().stream;
            assert_eq!(indices.len(), quality.triangles() * 3);
            for position in (0..indices.len()).step_by(3) {
                let [a, b, c] = [position, position + 1, position + 2]
                    .map(|index| asset.mesh.vertices[indices.index(index) as usize]);
                let normal = cross(diff(b.pos, a.pos), diff(c.pos, a.pos));
                for vertex in [a, b, c] {
                    assert!(dot(normal, vertex.normal) > 0., "reversed ORBIT triangle");
                }
            }
            let bottom = asset.mesh.vertices.iter().find(|vertex: &&LitVertex| {
                vertex.pos[1] == 1.34 && vertex.pos[2] == -0.174 && vertex.uv[1] < 0.5
            });
            let top = asset.mesh.vertices.iter().find(|vertex: &&LitVertex| {
                vertex.pos[1] == 1.76 && vertex.pos[2] == -0.174 && vertex.uv[1] < 0.5
            });
            assert!(bottom.unwrap().uv[1] > top.unwrap().uv[1]);
        }
    }

    #[test]
    fn outer_shell_is_byte_identical_between_explicit_qualities() {
        let shell = |quality: Quality| {
            let asset = gltf::import(quality.model()).unwrap();
            let indices = &asset.indexed.as_ref().unwrap().stream;
            indices.expand_against(&asset.mesh.vertices, 0..SHELL_TRIANGLES * 3)
        };
        assert_eq!(shell(Quality::Full), shell(Quality::MidDistance));
    }

    #[test]
    fn placement_rotation_preserves_local_axes_padding_and_trim() {
        for slot in 0..3 {
            for island in 0..8_usize {
                for local in [[0.07, 0.09], [0.83, 0.71], [0.41, 0.93]] {
                    let uv = [
                        (island % 4) as f32 / 4. + local[0] / 4.,
                        (island / 4) as f32 / 4. + local[1] / 4.,
                    ];
                    let placed = placement_uv(uv, slot);
                    let rotated = (island + slot * 3) % 8;
                    let expected = [
                        (rotated % 4) as f32 / 4. + local[0] / 4.,
                        (rotated / 4) as f32 / 4. + local[1] / 4.,
                    ];
                    assert!((placed[0] - expected[0]).abs() < 0.000001);
                    assert!((placed[1] - expected[1]).abs() < 0.000001);
                    assert!(placed[1] < 0.5);
                }
            }
            for uv in [[0.1, 0.5], [0.7, 0.75], [0.99, 0.99]] {
                assert_eq!(placement_uv(uv, slot), uv);
            }
        }
        assert_ne!(placement_uv([0.1, 0.1], 0), placement_uv([0.1, 0.1], 1));
    }

    #[test]
    fn sampling_controls_measure_chain_sampler_padding_and_orientation() {
        for run in [PrintRun::A, PrintRun::B] {
            let metrics = numerical_sampling(run);
            assert_eq!(metrics.probes, 128);
            assert_eq!(metrics.equivalent_chain_max_delta, 0);
            assert!(metrics.wrong_sampler_changed > 0);
            assert!(metrics.uv_orientation_pass);
            assert_eq!(metrics.padding_exact_border_checks, 3 * 8 * 4);
            assert_eq!(metrics.wrong_island_controls_detected, 3 * 8 * 4);
            assert!(metrics.oblique_full_single_mae > 0.);
            println!("{run:?} sampling: {metrics:?}");
        }
        assert_ne!(sheet(PrintRun::A).bytes, sheet(PrintRun::B).bytes);
        assert_eq!(
            sheet(PrintRun::A).bytes[256 * 512 * 4..],
            sheet(PrintRun::B).bytes[256 * 512 * 4..]
        );
    }

    #[test]
    fn layout_excludes_the_door_and_preserves_canopy_and_walk_clearance() {
        assert_eq!(locations().map(|place| place[0]), [-2.73, 0.91, 2.73]);
        assert_eq!(contact_stamps().len(), 9);
        assert!((1.50 - BOUNDS_MAX[2] - 0.379).abs() < 0.000001);
        assert_ne!(Quality::Full.triangles(), Quality::MidDistance.triangles());
    }
}
