//! CPU geometry for the editor's reference room and placed meshes.

use engine_renderer::SceneProgram;
use engine_renderer::lit_mesh::LitVertex;

use super::{ProjectService, admitted_mesh_source, gltf, viewport};
use crate::app::scene::{AssetRef, SceneObject};

/// The room and expanded imported triangles share a 64 MiB vertex budget.
pub(super) const MAX_PREVIEW_VERTICES: usize = 64 * 1024 * 1024 / size_of::<LitVertex>();

/// One object's mesh placement (Phase 1, slice c): the pose the
/// object's OWN references place at — the per-object generalization
/// of the M5 single-mesh placement (which addressed the first
/// object alone). The references resolve from the object's own
/// asset section UNION its instantiated definition's set (the
/// shared-art shape), deduplicated by identity (an object naming
/// the same asset both ways draws it once).
pub(super) struct Placement {
    pub(super) id: u64,
    pub(super) translation: [f32; 3],
    pub(super) references: Vec<AssetRef>,
}

/// Resolves one object's reference set — its own asset section plus
/// its instantiated definition's, deduplicated by identity and kept
/// in the canonical hash-ascending order (the union the placement
/// draws; both sets are canonical, the merge is the decoder's own
/// two-pointer shape, bounded by the per-object reference ceiling).
pub(super) fn object_references(project: &ProjectService, object: &SceneObject) -> Vec<AssetRef> {
    let definition = object.definition.and_then(|id| project.definition_with(id));
    let (own, shared) = match definition {
        Some(definition) => (&object.assets, &definition.assets),
        None => return object.assets.clone(),
    };
    let mut merged = Vec::with_capacity(own.len() + shared.len());
    let (mut left, mut right) = (0, 0);
    while left < own.len() || right < shared.len() {
        match (own.get(left), shared.get(right)) {
            (Some(own_ref), Some(shared_ref)) => {
                match own_ref.hash.as_bytes().cmp(shared_ref.hash.as_bytes()) {
                    std::cmp::Ordering::Less => {
                        merged.push(*own_ref);
                        left += 1;
                    }
                    std::cmp::Ordering::Greater => {
                        merged.push(*shared_ref);
                        right += 1;
                    }
                    // The equal-hash pair: one identity draws once.
                    std::cmp::Ordering::Equal => {
                        merged.push(*own_ref);
                        left += 1;
                        right += 1;
                    }
                }
            }
            (Some(own_ref), None) => {
                merged.push(*own_ref);
                left += 1;
            }
            (None, Some(shared_ref)) => {
                merged.push(*shared_ref);
                right += 1;
            }
            (None, None) => break,
        }
    }
    merged
}

pub(super) fn expanded_vertices(mesh: &SceneProgram) -> usize {
    match &mesh.indexed {
        Some(indexed) => indexed.stream.len() as usize,
        None => mesh.mesh.vertices.len(),
    }
}

pub(super) fn checked_preview_vertices(
    current: usize,
    additional: usize,
    limit: usize,
) -> Result<usize, String> {
    current
        .checked_add(additional)
        .filter(|total| *total <= limit)
        .ok_or_else(|| "The scene exceeds the editor preview geometry limit.".to_owned())
}

pub(super) fn read_placed_mesh(
    project: &ProjectService,
    reference: &AssetRef,
) -> Result<SceneProgram, String> {
    let envelope = project
        .read_asset(reference)
        .map_err(|error| format!("The placed mesh is unusable. {error}"))?;
    let source = admitted_mesh_source(&envelope)
        .map_err(|error| format!("The placed mesh {} is unusable. {error}", reference.hash))?;
    gltf::import(source)
        .map_err(|error| format!("The placed mesh {} is unusable. {error}", reference.hash))
}

/// The composed scene program (Phase 1, slice c — the per-object
/// placement): the reference room MERGED with every object's static
/// meshes, EACH translated to ITS object's current pose (the
/// multi-object generalization of the M5 single-mesh placement —
/// the first object's mesh still places exactly as it did; a mesh
/// any OTHER object references now places at that object's pose
/// too). Deterministic: the document's canonical object order, each
/// object's references in canonical order, the meshes' original
/// draw order.
pub(super) fn composed_scene(
    project: &ProjectService,
    placements: &[Placement],
    limit: usize,
) -> Result<SceneProgram, String> {
    let mut composed = viewport::room_description().into_program();
    checked_preview_vertices(0, composed.mesh.vertices.len(), limit)?;
    for placement in placements {
        for reference in &placement.references {
            let mesh = read_placed_mesh(project, reference)?;
            merge_program(&mut composed, &mesh, placement.translation, limit)?;
        }
    }
    Ok(composed)
}

fn merge_program(
    composed: &mut SceneProgram,
    mesh: &SceneProgram,
    translation: [f32; 3],
    limit: usize,
) -> Result<(), String> {
    let vertices = &mut composed.mesh.vertices;
    let base = vertices.len();
    let additional = expanded_vertices(mesh);
    let total = checked_preview_vertices(base, additional, limit)?;
    if total > vertices.capacity() {
        let capacity = vertices.capacity().saturating_mul(2).max(total).min(limit);
        vertices
            .try_reserve_exact(capacity - base)
            .map_err(|error| format!("Reserve the editor preview geometry. {error}"))?;
    }

    // Expansion and draw ranges follow the admitted mesh's original draw order.
    let draws = match &mesh.indexed {
        Some(indexed) => {
            vertices.extend((0..indexed.stream.len()).map(|position| {
                translated(
                    mesh.mesh.vertices[indexed.stream.index(position) as usize],
                    translation,
                )
            }));
            &indexed.draws
        }
        None => {
            vertices.extend(
                mesh.mesh
                    .vertices
                    .iter()
                    .map(|vertex| translated(*vertex, translation)),
            );
            &mesh.mesh.draws
        }
    };

    let texture_base = composed.textures.len() as u32;
    for material in &mesh.materials {
        let mut material = *material;
        material.texture += texture_base;
        composed.materials.push(material);
    }
    composed.textures.extend(mesh.textures.iter().cloned());
    let base = base as u32;
    composed.mesh.draws.extend(
        draws
            .iter()
            .map(|range| base + range.start..base + range.end),
    );
    for (axis, offset) in translation.into_iter().enumerate() {
        composed.bounds.min[axis] = composed.bounds.min[axis].min(mesh.bounds.min[axis] + offset);
        composed.bounds.max[axis] = composed.bounds.max[axis].max(mesh.bounds.max[axis] + offset);
    }
    Ok(())
}

fn translated(mut vertex: LitVertex, translation: [f32; 3]) -> LitVertex {
    for (position, offset) in vertex.pos.iter_mut().zip(translation) {
        *position += offset;
    }
    vertex
}
