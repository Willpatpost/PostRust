//! One imported stall shell, placed on both sides of the street's two food-shop doors.
//! The glTF subset supplies positions, normals, UVs, indices and scalar material.
//! Both finishes share one sheet, generated or resolved from project storage.
use super::*;
use crate::market::{FOOD_LOTS, bays};
use engine_renderer::TextureAsset;
use engine_slice::app::gltf;

mod sheet;

pub(crate) const MODEL: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/night-counter/counter.glb"
));

pub const MISO: View = View {
    x: 9.74,
    z: 3.36,
    yaw: 0.49,
    pitch: -0.07,
};
pub const HACHI: View = View {
    x: 31.81,
    z: 3.26,
    yaw: -0.50,
    pitch: -0.065,
};

pub struct Kit {
    model: SceneProgram,
    finish: TextureAsset,
    pub(crate) locations: [[f32; 3]; 6],
    pub posters: Option<TextureAsset>,
}

pub fn locations() -> [[f32; 3]; 6] {
    let mut seats = FOOD_LOTS
        .into_iter()
        .flat_map(bays)
        .filter(|(_, door)| !*door);
    std::array::from_fn(|_| [seats.next().unwrap().0, 0., 0.])
}

pub fn finish() -> TextureAsset {
    sheet::paint_sheet()
}

impl Kit {
    pub fn embedded() -> Self {
        Self {
            model: gltf::import(MODEL).expect("admitted counter GLB"),
            finish: finish(),
            locations: locations(),
            posters: None,
        }
    }

    #[cfg(feature = "sqlite")]
    pub fn from_store(
        bytes: &[u8],
        finish: TextureAsset,
        locations: [[f32; 3]; 6],
        posters: TextureAsset,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let model = gltf::import(bytes)?;
        // This layout expects the indexed counter topology and trim islands.
        // Never expand an arbitrary project mesh six times without a bound.
        if model
            .indexed
            .as_ref()
            .is_none_or(|i| i.stream.len() != 5130)
            || model.bounds.min != [-0.873, 0.004, -0.394]
            || model.bounds.max != [0.873, 2.632, 1.236]
            || model
                .mesh
                .vertices
                .iter()
                .any(|v| v.uv.iter().any(|c| !(0.0..1.0).contains(c)))
        {
            return Err("incompatible Night Market counter geometry".into());
        }
        for (texture, extent) in [(&finish, (512, 512)), (&posters, super::cinema::SIZE)] {
            if texture.role != TextureRole::WorldMaterial
                || (texture.extent.width, texture.extent.height) != extent
            {
                return Err("incompatible Night Market texture role or dimensions".into());
            }
        }
        Ok(Self {
            model,
            finish,
            locations,
            posters: Some(posters),
        })
    }

    pub(super) fn attach(self, scene: &mut SceneProgram) {
        let mut asset = self.model;
        let indices = asset.indexed.expect("indexed counter").stream;
        let mut vertices = Vec::with_capacity(6 * indices.len() as usize);
        for (seat, [x, _, z]) in self.locations.into_iter().enumerate() {
            let (variant, station) = (seat / 3, seat % 3);
            for i in 0..indices.len() {
                let mut v = asset.mesh.vertices[indices.index(i) as usize];
                // Route the little lightbox (tiles 20–21) to the emblem,
                // the house special or the curtain lettering. Whole islands
                // move together, including the inset around the trim.
                if (0.5..0.75).contains(&v.uv[0]) && (0.5..0.75).contains(&v.uv[1]) {
                    let [du, dv] = [[-0.5, 0.25], [0., 0.], [0.25, 0.]][station];
                    v.uv = [v.uv[0] + du, v.uv[1] + dv];
                }
                v.pos[0] += x;
                v.pos[2] += z;
                v.uv[1] = (variant as f32 + v.uv[1]) * 0.5;
                vertices.push(v);
            }
        }
        append_draw(scene, vertices, self.finish, asset.materials.remove(0));
        if let Some(posters) = self.posters {
            super::cinema::attach(scene, posters);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_stall_is_bounded_and_preserves_uv_seams_and_winding() {
        let (_, mut stored) = gltf::import_for_store(MODEL).unwrap();
        assert_eq!(gltf::admitted_mesh_source(&stored).unwrap(), MODEL);
        assert!(gltf::admitted_mesh_source(MODEL).is_err());
        assert!(gltf::admitted_mesh_source(&stored[..stored.len() - 1]).is_err());
        stored.push(0);
        assert!(gltf::admitted_mesh_source(&stored).is_err());
        assert!(gltf::import_for_store(&MODEL[..MODEL.len() - 1]).is_err());
        let asset = gltf::import(MODEL).unwrap();
        asset.admit().unwrap();
        assert_eq!(asset.bounds.min, [-0.873, 0.004, -0.394]);
        assert_eq!(asset.bounds.max, [0.873, 2.632, 1.236]);
        let indices = &asset.indexed.as_ref().unwrap().stream;
        assert_eq!(indices.len(), 1710 * 3);
        let mut seams = std::collections::BTreeMap::new();
        let mut split = false;
        for v in &asset.mesh.vertices {
            assert!(v.uv.into_iter().all(|n| (0.0..1.0).contains(&n)));
            let key = v.pos.map(f32::to_bits);
            if let Some(prev) = seams.insert(key, v.uv) {
                split |= prev != v.uv;
            }
        }
        assert!(split, "UV splits were lost");
        for i in (0..indices.len()).step_by(3) {
            let [a, b, c] =
                [i, i + 1, i + 2].map(|j| asset.mesh.vertices[indices.index(j) as usize]);
            let n = unit(cross(diff(b.pos, a.pos), diff(c.pos, a.pos)));
            for v in [a, b, c] {
                let dot = n[0] * v.normal[0] + n[1] * v.normal[1] + n[2] * v.normal[2];
                assert!(dot > 0.999, "normal at triangle {}: {dot}", i / 3);
            }
        }
        assert!(gltf::import(&MODEL[..MODEL.len() - 1]).is_err());
    }

    #[test]
    fn shared_counter_draw_preserves_the_doors_signs_and_wet_pass() {
        let scene = dress(
            crate::market::program(true),
            Road::Full,
            Some(Kit::embedded()),
        );
        let mut changed = crate::market::program(true);
        changed.textures.swap(1, 3);
        let edited = dress(changed, Road::Full, Some(Kit::embedded()));
        let base = scene.mesh.draws.len() - 1;
        scene.admit().unwrap();
        edited.admit().unwrap();
        assert_eq!(scene.mesh.vertices, edited.mesh.vertices);
        assert_eq!(scene.mesh.draws.len(), 10);
        for tri in scene.mesh.vertices.chunks_exact(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]];
            let n = cross(diff(b.pos, a.pos), diff(c.pos, a.pos));
            let dot = n[0] * a.normal[0] + n[1] * a.normal[1] + n[2] * a.normal[2];
            assert!(dot > 0., "invalid triangle at {:?}", a.pos);
        }
        assert_eq!(scene.textures.len(), base + 1);
        assert_eq!(scene.textures[1].bytes, edited.textures[3].bytes);
        assert_eq!(scene.textures[base].bytes, edited.textures[base].bytes);
        let range = &scene.mesh.draws[base];
        let reflected = scene.ground.as_ref().unwrap().reflected.last().unwrap();
        assert_eq!(reflected.primitive, base as u32);
        assert_eq!(&reflected.range, range);
        let added = &scene.mesh.vertices[range.start as usize..range.end as usize];
        assert_eq!(added.len(), 6 * 1710 * 3);
        let mut placements = added.chunks_exact(1710 * 3);
        // Independent lot origins and door exclusions for the authored shop row.
        for (i, cx) in [5.27, 7.09, 8.91, 29.27, 32.91, 34.73]
            .into_iter()
            .enumerate()
        {
            let vertices = placements.next().unwrap();
            let half = if i < 3 { 0.0 } else { 0.5 };
            assert!(
                vertices
                    .iter()
                    .all(|v| (v.pos[0] - cx).abs() < 0.88 && (half..half + 0.5).contains(&v.uv[1]))
            );
        }
        assert!(placements.next().is_none());
    }
}
