//! Static triangle lists grouped by material. Each 32-byte vertex carries
//! world position, outward unit face normal and planar UVs (one tile per 4 m).
use crate::lit_scene::SceneBox;
use crate::scene_description::IndexStream;
use engine_animation::pod::{Pod, Zeroable, bytes_of};
use std::mem::{align_of, offset_of, size_of};
use std::ops::Range;

/// One lit-mesh vertex — the lit pipelines' 32-byte input (the
/// layout `lit_scene.wgsl`'s locations 0-2 read: world position,
/// outward unit face normal, planar UVs). The public type behind
/// [`crate::scene_description::SceneMesh`]'s vertex buffer.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LitVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

// (depelim E-2) The former `bytemuck::{Pod, Zeroable}` derives are
// hand-written impls against engine-animation's in-tree pod module
// (ruling DE-1) — the per-type SAFETY comments carry the contract.
// SAFETY: LitVertex is inhabited; all-zero bits are three 0.0
// vectors and two 0.0 UVs — a valid vertex (every field f32).
#[allow(unsafe_code)]
unsafe impl Zeroable for LitVertex {}
const _: () = assert!(size_of::<LitVertex>() == 32 && align_of::<LitVertex>() == 4);
const _: () = assert!(offset_of!(LitVertex, pos) == 0);
const _: () = assert!(offset_of!(LitVertex, normal) == 12);
const _: () = assert!(offset_of!(LitVertex, uv) == 24);
// SAFETY: LitVertex is #[repr(C)] (no invalid repr); all three
// fields are f32 arrays — Pod primitives in dense arrays
// (all-fields-Pod); the asserts above pin the layout dense (32
// bytes, every field at a 4-lane offset), so there is no padding in
// the middle or on the end, and every bit pattern is a valid
// instance (all-f32 lanes; NaN payloads included).
#[allow(unsafe_code)]
unsafe impl Pod for LitVertex {}

fn quad(vertices: &mut Vec<LitVertex>, corners: [[f32; 3]; 4], normal: [f32; 3], axes: [usize; 2]) {
    for i in [0, 1, 2, 0, 2, 3] {
        let pos = corners[i];
        vertices.push(LitVertex {
            pos,
            normal,
            uv: axes.map(|axis| pos[axis] / 4.0),
        });
    }
}

/// Builds a lit mesh from an authored box table (P4 S2's
/// parameterization of the former `corner_mesh()` — the emission
/// is pure MECHANISM shared by the attach path and the CPU
/// oracle; the boxes, the ground plate's extent and height, and
/// the material count are the caller's AUTHORED content). PUBLIC
/// since S6: the scene descriptions consumers attach
/// ([`crate::Renderer::attach_scene`]) are caller-built, and this
/// builder is the shared emission every box-authored scene
/// (engine-slice's corner AND the second scene) builds its mesh
/// with.
///
/// ONE draw range per material, in material order: material 0's
/// range starts with the ground quad (a `ground_extent` square at
/// `ground_y` — the wet receiver's position in the corner
/// authoring), then each material's boxes contribute their four
/// walls and roof (the underside is buried in the ground). The
/// ranges are contiguous and cover the whole vertex buffer — the
/// shape [`crate::scene_description::SceneDescription::validate`]
/// requires and the shadow depth pass's whole-mesh draw assumes —
/// and every quad emits exactly SIX vertices (two complete
/// triangles), so every boundary the builder emits is
/// TRIANGLE-ALIGNED (the CA-15 admission contract —
/// [`crate::scene_description::VERTICES_PER_TRIANGLE`]): the
/// depth pass's whole-mesh draw and the lit pass's per-material
/// ranges assemble the same primitive set for every builder-authored
/// scene.
pub fn mesh_from_boxes(
    boxes: &[SceneBox],
    ground_extent: f32,
    ground_y: f32,
    material_count: usize,
) -> (Vec<LitVertex>, Vec<Range<u32>>) {
    let mut vertices = Vec::new();
    let e = ground_extent;
    let y = ground_y;
    let draws: Vec<Range<u32>> = (0..material_count)
        .map(|material| {
            let start = vertices.len() as u32;
            if material == 0 {
                quad(
                    &mut vertices,
                    [[-e, y, e], [e, y, e], [e, y, -e], [-e, y, -e]],
                    [0., 1., 0.],
                    [0, 2],
                );
            }
            for b in boxes.iter().filter(|b| b.material as usize == material) {
                let [x, y, z] = b.min;
                let [r, t, f] = b.max;
                // Four walls and roof. The underside is buried in the ground.
                quad(
                    &mut vertices,
                    [[x, y, f], [r, y, f], [r, t, f], [x, t, f]],
                    [0., 0., 1.],
                    [0, 1],
                );
                quad(
                    &mut vertices,
                    [[r, y, z], [x, y, z], [x, t, z], [r, t, z]],
                    [0., 0., -1.],
                    [0, 1],
                );
                quad(
                    &mut vertices,
                    [[r, y, f], [r, y, z], [r, t, z], [r, t, f]],
                    [1., 0., 0.],
                    [2, 1],
                );
                quad(
                    &mut vertices,
                    [[x, y, z], [x, y, f], [x, t, f], [x, t, z]],
                    [-1., 0., 0.],
                    [2, 1],
                );
                quad(
                    &mut vertices,
                    [[x, t, f], [r, t, f], [r, t, z], [x, t, z]],
                    [0., 1., 0.],
                    [0, 2],
                );
            }
            start..vertices.len() as u32
        })
        .collect();
    (vertices, draws)
}

/// R11: indexes a flat vertex list by WHOLE-VERTEX equality — the
/// public form of the audit's "preserve imported vertex splits":
/// only byte-identical vertices merge (position AND normal AND UV
/// all equal — the duplicated corners `quad()` emits, which share
/// all three), while a UV-seam or per-face-normal split (the same
/// position, any differing attribute) stays SEPARATE vertices the
/// stream references individually. NO WELDING: the vertex buffer's
/// content is never rewritten, only deduplicated exactly — an
/// importer hand-authoring its own stream follows the same rule
/// (the admission is bounds-checking only).
///
/// The width follows the unique count (the audit's optional 16/32
/// bits): `U16` while every reference fits a `u16` (≤ 65 536 unique
/// vertices), `U32` beyond. The returned stream EXPANDS to exactly
/// the input list ([`IndexStream::expand_against`] over
/// `0..stream.len()`) — the indexed-vs-nonindexed differential's
/// construction, and the proof the two authoring forms draw the
/// same triangles in the same order.
///
/// Pure mechanism, device-free: the caller owns the authoring
/// decision (a tiny procedural scene may reasonably keep the flat
/// list — the audit's own note — and the crossover arithmetic in
/// `crate::scene_culling` records when the indexed form pays).
pub fn indexed_from_flat(vertices: &[LitVertex]) -> (Vec<LitVertex>, IndexStream) {
    let mut unique: Vec<LitVertex> = Vec::with_capacity(vertices.len());
    let mut lookup: std::collections::HashMap<[u8; size_of::<LitVertex>()], u32> =
        std::collections::HashMap::with_capacity(vertices.len());
    let mut push_index = |stream: &mut Vec<u32>, vertex: &LitVertex| {
        let key = bytes_of(vertex).try_into().expect("32-byte vertex");
        let next = unique.len() as u32;
        let index = *lookup.entry(key).or_insert_with(|| {
            unique.push(*vertex);
            next
        });
        stream.push(index);
    };
    let mut wide: Vec<u32> = Vec::with_capacity(vertices.len());
    for vertex in vertices {
        push_index(&mut wide, vertex);
    }
    let stream = if unique.len() <= usize::from(u16::MAX) + 1 {
        IndexStream::U16(wide.into_iter().map(|index| index as u16).collect())
    } else {
        IndexStream::U32(wide)
    };
    (unique, stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R11: the exact-equality indexer collapses the quad builder's
    /// duplicated corners — six full vertices per quad become FOUR
    /// unique references (the audit's defect count, recovered as
    /// authoring data: 66 flat positions, 44 unique vertices, the
    /// 66-index u16 stream) — and the width selection takes the
    /// NARROW form while every reference fits a u16.
    #[test]
    fn the_indexer_collapses_quad_corners_to_four() {
        let boxes = [
            crate::lit_scene::SceneBox {
                min: [6.0, 0.0, 6.0],
                max: [24.0, 18.0, 24.0],
                material: 1,
            },
            crate::lit_scene::SceneBox {
                min: [-24.0, 0.0, -24.0],
                max: [-6.0, 9.0, -6.0],
                material: 2,
            },
        ];
        let (flat, _) = mesh_from_boxes(&boxes, 24.0, 0.0, 3);
        let (unique, stream) = indexed_from_flat(&flat);
        assert_eq!(
            flat.len(),
            66,
            "six full vertices per quad (the audit's count)"
        );
        assert_eq!(unique.len(), 44, "four unique vertices per quad suffice");
        assert_eq!(stream.len(), 66, "one reference per flat position");
        assert!(
            matches!(stream, IndexStream::U16(_)),
            "the narrow width while every reference fits a u16"
        );
        assert_eq!(stream.byte_len(), 132, "two bytes per u16 index");
    }
}
