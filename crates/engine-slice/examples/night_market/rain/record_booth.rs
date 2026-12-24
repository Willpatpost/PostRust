//! Original ORBIT listening-booth authoring for the first shop.
//! The real glTF importer supplies one indexed static mesh. Example-only UV
//! rotation gives each placement different album art from the stored print.

use crate::View;
#[cfg(feature = "sqlite")]
use engine_renderer::textures::TextureRole;
use engine_renderer::{SceneProgram, TextureAsset};
use engine_slice::app::gltf;

pub const CRATES: View = View {
    x: 1.16,
    z: 2.47,
    yaw: 0.135,
    pitch: -0.24,
};
pub const VINYL: View = View {
    x: -3.4,
    z: 5.7,
    yaw: -0.56,
    pitch: 0.005,
};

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
#[cfg(test)]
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

    #[cfg(any(test, feature = "sqlite"))]
    pub fn triangles(self) -> u32 {
        match self {
            Self::Full => 1130,
            Self::MidDistance => 622,
        }
    }

    #[cfg(feature = "sqlite")]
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
    #[cfg(feature = "sqlite")]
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

#[cfg(test)]
mod sampling;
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

#[cfg(test)]
pub fn contact_stamps() -> [[f32; 5]; 9] {
    stamps_for(locations())
}

pub struct Kit {
    model: SceneProgram,
    prints: Vec<TextureAsset>,
    slots: [usize; 3],
    pub locations: [[f32; 3]; 3],
}

impl Kit {
    pub fn embedded(quality: Quality) -> Self {
        Self {
            model: gltf::import(quality.model()).expect("admitted ORBIT booth GLB"),
            prints: vec![sheet(PrintRun::A), sheet(PrintRun::B)],
            slots: [0, 1, 0],
            locations: locations(),
        }
    }

    #[cfg(feature = "sqlite")]
    pub fn from_store(
        bytes: &[u8],
        prints: Vec<TextureAsset>,
        slots: [usize; 3],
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
        if slots.iter().any(|&i| i >= prints.len())
            || prints.iter().any(|texture| {
                texture.role != TextureRole::WorldMaterial
                    || (texture.extent.width, texture.extent.height) != (SHEET_WIDTH, SHEET_HEIGHT)
            })
        {
            return Err("incompatible ORBIT print role or dimensions".into());
        }
        let expected = locations();
        for (actual, expected) in placements.into_iter().zip(expected) {
            if !actual[0].is_finite()
                || (actual[0] - expected[0]).abs() > 0.03
                || actual[1] != 0.
                || !(0.0..=0.2).contains(&actual[2])
            {
                return Err("ORBIT booth left its non-door bay or pavement".into());
            }
        }
        Ok(Self {
            model,
            prints,
            slots,
            locations: placements,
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
        let first = scene.textures.len() as u32;
        scene.textures.extend(self.prints);
        scene.mesh.vertices.reserve(3 * indices.len() as usize);
        for (slot, [x, _, z]) in self.locations.into_iter().enumerate() {
            let start = scene.mesh.vertices.len() as u32;
            for position in 0..indices.len() {
                let mut vertex = asset.mesh.vertices[indices.index(position) as usize];
                vertex.uv = placement_uv(vertex.uv, slot);
                vertex.pos[0] += x;
                vertex.pos[2] += z;
                scene.mesh.vertices.push(vertex);
            }
            let mut material = asset.materials[0];
            material.texture = first + self.slots[slot] as u32;
            super::finish_draw(scene, start, material);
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
            let metrics = sampling::numerical_sampling(run);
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
