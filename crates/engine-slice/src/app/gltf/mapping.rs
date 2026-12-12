//! Assemble one admitted renderer program from the decoded mesh and material.
use super::{
    ImportRefusal,
    material::{Factors, map_material},
};
use engine_renderer::{
    IndexStream, IndexedGeometry, SceneBounds, SceneMesh, SceneProgram, lit_mesh::LitVertex,
};
use std::ops::Range;

pub(super) fn program(
    vertices: Vec<LitVertex>,
    stream: Option<IndexStream>,
    factors: Factors,
) -> Result<SceneProgram, ImportRefusal> {
    let (material, albedo) = map_material(&factors);
    let bounds = mesh_bounds(&vertices);
    let vertex_count = u32::try_from(vertices.len())
        .map_err(|_| ImportRefusal::Admission("the mesh exceeds the u32 vertex domain".into()))?;
    // The one material's draw tables: a single span covering the
    // whole buffer (the vertex shadow) and the whole stream (the
    // live draws) — one entry per material, the M5 count.
    let vertex_spans: Vec<Range<u32>> = std::iter::once(0..vertex_count).collect();
    let (draws, indexed) = match &stream {
        None => (vertex_spans, None),
        Some(stream) => (
            vertex_spans,
            Some(IndexedGeometry {
                stream: stream.clone(),
                draws: std::iter::once(0..stream.len()).collect(),
                primitive_bounds: vec![Some(bounds)],
                groups: Vec::new(),
            }),
        ),
    };
    Ok(SceneProgram {
        mesh: SceneMesh { vertices, draws },
        indexed,
        materials: vec![material],
        textures: vec![albedo],
        bounds,
        ground: None,
    })
}

/// The whole mesh's world AABB — the importer's OWN fixed-order walk
/// over the position data (never the file's advisory min/max, which
/// a file could get wrong; determinism owns the bounds). Pure.
fn mesh_bounds(vertices: &[LitVertex]) -> SceneBounds {
    let mut min = vertices[0].pos;
    let mut max = vertices[0].pos;
    for vertex in &vertices[1..] {
        for axis in 0..3 {
            min[axis] = min[axis].min(vertex.pos[axis]);
            max[axis] = max[axis].max(vertex.pos[axis]);
        }
    }
    SceneBounds { min, max }
}
