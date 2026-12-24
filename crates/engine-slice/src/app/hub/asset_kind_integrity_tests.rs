//! Crate-internal regressions for asset-kind integrity in static placement.

use super::{
    MAX_PREVIEW_VERTICES, Placement, composed_scene, expanded_vertices, object_references,
    read_placed_mesh,
};
use crate::admitted_skin::pusher_skin_source_bytes;
use crate::app::{AssetKind, AssetRef, ProjectService, gltf, viewport};
use engine_core::Encoder;
use engine_renderer::SceneProgram;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const COUNTER_SOURCE: &[u8] = include_bytes!("../../../../../examples/night-counter/counter.glb");
const RAMP_SOURCE: &[u8] =
    include_bytes!("../../../../../examples/blender-loading-ramp/loading-ramp.glb");

fn scratch_root(label: &str) -> PathBuf {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "postrust-hub-kind-{label}-{}-{sequence}-{nonce}",
        std::process::id()
    ));
    std::fs::create_dir(&root).unwrap();
    root
}

fn close_and_remove(project: ProjectService, root: &Path) {
    project.close().unwrap();
    std::fs::remove_dir_all(root).unwrap();
}

fn static_envelope(source: &[u8]) -> Vec<u8> {
    gltf::import_for_store(source).unwrap().1
}

fn malformed_static_envelope() -> Vec<u8> {
    let mut encoder = Encoder::new();
    encoder.write_str("postrust/admitted-mesh/1");
    encoder.write_bytes(b"this is not a glTF source");
    encoder.into_bytes()
}

fn expanded_positions(mesh: &SceneProgram) -> Vec<[f32; 3]> {
    match &mesh.indexed {
        Some(indexed) => (0..indexed.stream.len())
            .map(|position| mesh.mesh.vertices[indexed.stream.index(position) as usize].pos)
            .collect(),
        None => mesh.mesh.vertices.iter().map(|vertex| vertex.pos).collect(),
    }
}

fn translated_positions(mesh: &SceneProgram, translation: [f32; 3]) -> Vec<[f32; 3]> {
    expanded_positions(mesh)
        .into_iter()
        .map(|mut position| {
            for (axis, offset) in translation.into_iter().enumerate() {
                position[axis] += offset;
            }
            position
        })
        .collect()
}

fn placed_only(mut program: SceneProgram) -> SceneProgram {
    let placed = program.mesh.vertices.split_off(viewport::ROOM_VERTICES);
    program.mesh.vertices = placed;
    program
}

#[test]
fn placed_mesh_refuses_a_foreign_kind_before_reading_or_decoding() {
    let root = scratch_root("foreign-kind");
    let project = ProjectService::create(&root.join("project")).unwrap();
    let envelope = static_envelope(COUNTER_SOURCE);
    let registered = project
        .register_asset(AssetKind::StaticMesh, envelope)
        .unwrap()
        .reference;
    let foreign = AssetRef {
        kind: AssetKind::SkinnedMesh,
        hash: registered.hash,
    };

    let refusal = read_placed_mesh(&project, &foreign)
        .expect_err("a skinned-mesh reference must not decode as a static mesh");
    assert!(refusal.contains("SkinnedMesh"), "{refusal}");
    assert!(refusal.contains(&foreign.hash.hex()), "{refusal}");

    // The same refusal must win even when no bytes exist to read. This is the
    // retained reproducer's fail-early half, not merely a decode-error check.
    std::fs::remove_file(project.root().join("assets").join(foreign.hash.hex())).unwrap();
    let missing_bytes_refusal = read_placed_mesh(&project, &foreign)
        .expect_err("the kind refusal must precede the missing-file read");
    assert_eq!(missing_bytes_refusal, refusal);

    close_and_remove(project, &root);
}

#[test]
fn mixed_definition_reopen_preserves_kind_identity_bytes_and_static_transforms() {
    let root = scratch_root("mixed-reopen");
    let mut project = ProjectService::create(&root.join("project")).unwrap();
    let object_id = project.object().id;
    let translation = [1.25, -2.5, 3.75];
    project.move_object(object_id, translation).unwrap();
    project
        .set_object_rotation(object_id, [0.25, -0.5, 0.75])
        .unwrap();
    project
        .set_object_scale(object_id, [1.5, 2.0, 0.75])
        .unwrap();

    let first_envelope = static_envelope(COUNTER_SOURCE);
    let second_envelope = static_envelope(RAMP_SOURCE);
    let skin_envelope = pusher_skin_source_bytes();
    let first_static = project
        .register_asset(AssetKind::StaticMesh, first_envelope.clone())
        .unwrap()
        .reference;
    let second_static = project
        .register_asset(AssetKind::StaticMesh, second_envelope.clone())
        .unwrap()
        .reference;
    let skin = project
        .register_asset(AssetKind::SkinnedMesh, skin_envelope.clone())
        .unwrap()
        .reference;
    let equal_hash_foreign = project
        .register_asset(AssetKind::SkinnedMesh, first_envelope.clone())
        .unwrap()
        .reference;
    assert_eq!(equal_hash_foreign.hash, first_static.hash);
    assert_ne!(equal_hash_foreign.kind, first_static.kind);

    project.attach_asset(object_id, first_static).unwrap();
    project.attach_asset(object_id, second_static).unwrap();
    let mut definition_references = vec![equal_hash_foreign, skin];
    definition_references.sort_unstable_by_key(|reference| reference.hash);
    let definition = project
        .create_definition("Mixed pipelines".to_owned(), definition_references)
        .unwrap();
    project
        .set_object_definition(object_id, Some(definition))
        .unwrap();

    let before_document = project.document().encode();
    let before_object = project.object().clone();
    let before_definition = project.definition_with(definition).unwrap().clone();
    let before_table = project.document().asset_table();
    assert!(before_table.contains(&first_static));
    assert!(before_table.contains(&equal_hash_foreign));
    assert_eq!(before_table.len(), 4);
    let before_bytes: Vec<(AssetRef, Vec<u8>)> = before_table
        .iter()
        .map(|reference| (*reference, project.read_asset(reference).unwrap()))
        .collect();

    let references = object_references(&project, project.object());
    assert_eq!(
        references, before_table,
        "the own-plus-definition union must use the document's (hash, kind) order"
    );
    assert!(references.contains(&first_static));
    assert!(references.contains(&equal_hash_foreign));

    let placement = Placement {
        id: object_id,
        translation,
        references: references.clone(),
    };
    assert_eq!(placement.id, object_id);
    let composed = composed_scene(&project, &[placement], MAX_PREVIEW_VERTICES)
        .expect("non-mesh references must not enter the static decoder");
    let static_references: Vec<AssetRef> = references
        .iter()
        .copied()
        .filter(|reference| reference.kind == AssetKind::StaticMesh)
        .collect();
    assert_eq!(static_references.len(), 2);
    assert!(static_references.contains(&first_static));
    assert!(static_references.contains(&second_static));
    let static_only = composed_scene(
        &project,
        &[Placement {
            id: object_id,
            translation,
            references: static_references.clone(),
        }],
        MAX_PREVIEW_VERTICES,
    )
    .unwrap();
    assert_eq!(composed, static_only);

    {
        let composed = placed_only(composed.clone());
        let mut expected_positions = Vec::new();
        for reference in &static_references {
            let mesh = read_placed_mesh(&project, reference).unwrap();
            expected_positions.extend(translated_positions(&mesh, translation));
        }
        let actual_positions: Vec<[f32; 3]> = composed
            .mesh
            .vertices
            .iter()
            .map(|vertex| vertex.pos)
            .collect();
        assert_eq!(actual_positions, expected_positions);
        assert_eq!(
            composed.mesh.vertices.len(),
            static_references
                .iter()
                .map(|reference| {
                    expanded_vertices(&read_placed_mesh(&project, reference).unwrap())
                })
                .sum::<usize>()
        );
    }

    let non_mesh_only = composed_scene(
        &project,
        &[Placement {
            id: object_id,
            translation,
            references: vec![equal_hash_foreign, skin],
        }],
        MAX_PREVIEW_VERTICES,
    )
    .unwrap();
    assert_eq!(non_mesh_only, viewport::room_description().into_program());

    project.close().unwrap();
    let reopened = ProjectService::open(&root.join("project")).unwrap();
    assert_eq!(reopened.document().encode(), before_document);
    assert_eq!(reopened.object(), &before_object);
    assert_eq!(
        reopened.definition_with(definition).unwrap(),
        &before_definition
    );
    assert_eq!(reopened.document().asset_table(), before_table);
    for (reference, bytes) in &before_bytes {
        assert_eq!(&reopened.read_asset(reference).unwrap(), bytes);
    }
    assert!(
        before_bytes
            .iter()
            .any(|(reference, bytes)| *reference == first_static && *bytes == first_envelope)
    );
    assert!(
        before_bytes
            .iter()
            .any(|(reference, bytes)| { *reference == second_static && *bytes == second_envelope })
    );
    assert!(
        before_bytes
            .iter()
            .any(|(reference, bytes)| *reference == skin && *bytes == skin_envelope)
    );

    let reopened_references = object_references(&reopened, reopened.object());
    assert_eq!(reopened_references, before_table);
    let reopened_composed = composed_scene(
        &reopened,
        &[Placement {
            id: object_id,
            translation,
            references: reopened_references,
        }],
        MAX_PREVIEW_VERTICES,
    )
    .unwrap();
    assert_eq!(reopened_composed, composed);

    close_and_remove(reopened, &root);
}

#[test]
fn static_envelope_refusal_preserves_prior_program_document_bytes_and_transforms() {
    let root = scratch_root("static-refusal");
    let mut project = ProjectService::create(&root.join("project")).unwrap();
    let object_id = project.object().id;
    let translation = [-3.0, 0.5, 2.25];
    project.move_object(object_id, translation).unwrap();
    project
        .set_object_rotation(object_id, [-0.25, 0.5, -0.75])
        .unwrap();
    project
        .set_object_scale(object_id, [0.75, 1.25, 1.5])
        .unwrap();

    let valid_envelope = static_envelope(COUNTER_SOURCE);
    let skin_envelope = pusher_skin_source_bytes();
    let valid = project
        .register_asset(AssetKind::StaticMesh, valid_envelope.clone())
        .unwrap()
        .reference;
    let skin = project
        .register_asset(AssetKind::SkinnedMesh, skin_envelope.clone())
        .unwrap()
        .reference;
    project.attach_asset(object_id, valid).unwrap();
    let definition = project
        .create_definition("Skin sibling".to_owned(), vec![skin])
        .unwrap();
    project
        .set_object_definition(object_id, Some(definition))
        .unwrap();

    let prior = composed_scene(
        &project,
        &[Placement {
            id: object_id,
            translation,
            references: vec![valid],
        }],
        MAX_PREVIEW_VERTICES,
    )
    .unwrap();

    let malformed_envelope = malformed_static_envelope();
    let malformed = project
        .register_asset(AssetKind::StaticMesh, malformed_envelope.clone())
        .unwrap()
        .reference;
    project.attach_asset(object_id, malformed).unwrap();
    let before_document = project.document().encode();
    let before_object = project.object().clone();
    let before_table = project.document().asset_table();
    let before_bytes: Vec<(AssetRef, Vec<u8>)> = before_table
        .iter()
        .map(|reference| (*reference, project.read_asset(reference).unwrap()))
        .collect();

    let refusal = composed_scene(
        &project,
        &[Placement {
            id: object_id,
            translation,
            references: object_references(&project, project.object()),
        }],
        MAX_PREVIEW_VERTICES,
    )
    .expect_err("the malformed static envelope must refuse the whole compose");
    assert!(refusal.contains(&malformed.hash.hex()), "{refusal}");
    assert_eq!(project.document().encode(), before_document);
    assert_eq!(project.object(), &before_object);
    for (reference, bytes) in &before_bytes {
        assert_eq!(&project.read_asset(reference).unwrap(), bytes);
    }
    assert!(
        before_bytes
            .iter()
            .any(|(reference, bytes)| *reference == malformed && *bytes == malformed_envelope)
    );
    assert!(
        before_bytes
            .iter()
            .any(|(reference, bytes)| *reference == skin && *bytes == skin_envelope)
    );

    let valid_sibling = composed_scene(
        &project,
        &[Placement {
            id: object_id,
            translation,
            references: vec![valid],
        }],
        MAX_PREVIEW_VERTICES,
    )
    .unwrap();
    assert_eq!(valid_sibling, prior);
    assert_eq!(project.read_asset(&valid).unwrap(), valid_envelope);

    close_and_remove(project, &root);
}
