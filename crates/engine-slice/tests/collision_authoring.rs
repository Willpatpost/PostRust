#![cfg(feature = "sqlite")]

mod common;

use engine_core::npc_locomotion::{RouteExecution, RouteExecutionOutcome};
use engine_core::{Encoder, MoveIntent, StaticCollider};
use engine_slice::admitted_skin::pusher_skin_source_bytes;
use engine_slice::app::play::{PlaySession, RoomGoal};
use engine_slice::app::{AssetKind, ProjectService, ServiceResult};
use std::fs;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    common::temp_root(&format!("collision-authoring-{name}"))
}

fn close(service: ProjectService, root: &Path) {
    service.close().unwrap();
    fs::remove_dir_all(root).unwrap();
}

fn refusal(result: ServiceResult<PlaySession>) -> String {
    match result {
        Ok(_) => panic!("the unsupported Play derivation unexpectedly succeeded"),
        Err(error) => error.to_string(),
    }
}

fn admitted_asset(domain: &str, payload: &[u8]) -> Vec<u8> {
    let mut encoder = Encoder::new();
    encoder.write_str(domain);
    encoder.write_bytes(payload);
    encoder.into_bytes()
}

fn unit_at(pose: [f32; 3]) -> StaticCollider {
    const MIN: [f32; 3] = [-0.5, 0.0, -0.5];
    const MAX: [f32; 3] = [0.5, 1.0, 0.5];
    StaticCollider {
        min: std::array::from_fn(|axis| MIN[axis] + pose[axis]),
        max: std::array::from_fn(|axis| MAX[axis] + pose[axis]),
    }
}

fn attach_static(service: &mut ProjectService, object: u64, domain: &str) {
    let reference = service
        .register_asset(
            AssetKind::StaticMesh,
            admitted_asset(domain, b"collision-authoring-mesh"),
        )
        .unwrap()
        .reference;
    service.attach_asset(object, reference).unwrap();
}

#[test]
fn checked_matches_legacy_for_supported_hierarchy_and_stop() {
    let root = scratch("supported-hierarchy");
    let project_root = root.join("project");
    let mut service = ProjectService::create(&project_root).unwrap();
    let parent = service
        .create_object("Parent".to_owned(), [2.0, 0.0, 0.0])
        .unwrap();
    let child = service.create_object("Child".to_owned(), [0.0; 3]).unwrap();
    service.set_object_parent(child, Some(parent)).unwrap();
    // A committed local edit makes the parent and child coincident while
    // preserving canonical document order and deterministic contact ties.
    service.move_object(child, [0.0; 3]).unwrap();
    service
        .create_object("Independent".to_owned(), [-2.0, 0.0, 0.0])
        .unwrap();
    service
        .create_object("Stacked".to_owned(), [2.0, 1.0, 0.0])
        .unwrap();
    service
        .create_object("Shared edge".to_owned(), [3.0, 0.0, 0.0])
        .unwrap();
    let mesh = service
        .create_object("Shared visual".to_owned(), [0.0, 0.0, -2.0])
        .unwrap();
    let reference = service
        .register_asset(
            AssetKind::StaticMesh,
            admitted_asset("postrust/test-shared-mesh/1", b"shared-visual"),
        )
        .unwrap()
        .reference;
    let definition = service
        .create_definition("Shared visual mesh".to_owned(), vec![reference])
        .unwrap();
    service
        .set_object_definition(mesh, Some(definition))
        .unwrap();

    assert!(refusal(service.derive_saved_play_for_object(mesh)).contains("StaticMesh"));
    let mut legacy = service.derive_saved_play_instance();
    let mut checked = service.derive_saved_play_instance_checked().unwrap();
    assert_eq!(
        legacy.collision_world().colliders(),
        checked.collision_world().colliders()
    );
    assert_eq!(legacy.dynamics_state(), checked.dynamics_state());
    assert_eq!(legacy.fingerprint_hex(), checked.fingerprint_hex());
    assert_eq!(legacy.crate_translation(), checked.crate_translation());
    let goal = RoomGoal::at(0.0, -2.5).unwrap();
    let path = checked.route_from_spawn(goal).unwrap();
    assert_eq!(legacy.route_from_spawn(goal).unwrap(), path);
    let start_walk = |session: &PlaySession| {
        RouteExecution::new(&path, session.config(), 7, 1.0, 1.0, 0, 0, 0.125).unwrap()
    };
    let mut walk = start_walk(&checked);
    assert_eq!(
        walk.run(checked.collision_world(), 256),
        RouteExecutionOutcome::Arrival
    );
    assert_eq!(walk.position(), [0.0, -2.5]);

    let colliders = checked.collision_world().colliders();
    assert_eq!(
        colliders
            .iter()
            .filter(|collider| **collider == unit_at([2.0, 0.0, 0.0]))
            .count(),
        2,
        "the coincident parent and child remain separate ordered statics"
    );
    let stacked = unit_at([2.0, 1.0, 0.0]);
    let shared_edge = unit_at([3.0, 0.0, 0.0]);
    assert!(colliders.contains(&stacked));
    assert!(colliders.contains(&shared_edge));
    let parent_only = engine_core::CollisionWorld::new(0.0).with_collider(unit_at([2.0, 0.0, 0.0]));
    assert!(
        !parent_only.box_overlaps(stacked.min, stacked.max),
        "the vertical stack's exact shared face is contact, not strict overlap"
    );
    assert!(
        !parent_only.box_overlaps(shared_edge.min, shared_edge.max),
        "the side-by-side exact shared face is contact, not strict overlap"
    );
    assert!(
        !colliders.contains(&unit_at([0.0, 0.0, -2.0])),
        "the shared-definition render mesh remains visual-only"
    );

    let authored = service.document().encode();
    for session in [&mut legacy, &mut checked] {
        session.run_scripted(45, |tick| MoveIntent {
            forward: if tick < 30 { 1 } else { 0 },
            ..MoveIntent::default()
        });
    }
    assert_eq!(legacy.dynamics_state(), checked.dynamics_state());
    assert_eq!(legacy.fingerprint_hex(), checked.fingerprint_hex());
    assert_eq!(
        legacy.collision_world().colliders(),
        checked.collision_world().colliders()
    );
    assert_eq!(legacy.crate_translation(), checked.crate_translation());
    assert_eq!(
        legacy.readout().player.position,
        checked.readout().player.position
    );
    drop(legacy);
    drop(checked);
    assert_eq!(
        service.document().encode(),
        authored,
        "runtime movement and Stop leave authored bytes unchanged"
    );

    let authored_value = service.document().clone();
    let no_op = service.save_document(&authored_value).unwrap();
    assert!(!no_op.changed, "the follow-up save is an honest no-op");
    service.close().unwrap();

    let mut reopened = ProjectService::open(&project_root).unwrap();
    assert_eq!(reopened.document().encode(), authored);
    let reopened_legacy = reopened.derive_saved_play_instance();
    let reopened_checked = reopened.derive_saved_play_instance_checked().unwrap();
    assert_eq!(
        reopened_legacy.collision_world().colliders(),
        reopened_checked.collision_world().colliders()
    );
    assert_eq!(reopened_checked.route_from_spawn(goal).unwrap(), path);
    let mut stale = start_walk(&reopened_checked);
    assert_eq!(
        stale.step(reopened_checked.collision_world()),
        RouteExecutionOutcome::Progress
    );
    // Change the actual project after planning. The held snapshot stays
    // usable, while both a fresh query and the old walker see the new box.
    reopened
        .create_object("Blocked goal".to_owned(), [0.0, 0.0, -2.5])
        .unwrap();
    let changed = reopened.derive_saved_play_instance_checked().unwrap();
    assert_eq!(
        changed.route_from_spawn(goal),
        Err(engine_core::navigation::RouteError::GoalBlocked)
    );
    assert_eq!(
        stale.run(changed.collision_world(), 256),
        RouteExecutionOutcome::Obstruction
    );
    assert_ne!(stale.position(), walk.position());
    assert_eq!(reopened_checked.route_from_spawn(goal).unwrap(), path);
    close(reopened, &root);
}

#[test]
fn mesh_roles_refuse_without_mutating_authored_bytes() {
    let root = scratch("mesh-roles");

    let mut direct = ProjectService::create(&root.join("direct")).unwrap();
    let direct_id = direct.object().id;
    attach_static(&mut direct, direct_id, "postrust/test-direct-mesh/1");
    let direct_before = direct.document().encode();
    let error = refusal(direct.derive_saved_play_instance_checked());
    assert!(error.contains("StaticMesh"), "{error}");
    assert!(error.contains(&direct_id.to_string()), "{error}");
    assert_eq!(direct.document().encode(), direct_before);
    // A mesh may be first in the document. Select a real box by ID,
    // using its composed pose while leaving the visual parent out of physics.
    direct.move_object(direct_id, [2.0, 0.0, 0.0]).unwrap();
    let child = direct.create_object("Child".to_owned(), [0.0; 3]).unwrap();
    direct.set_object_parent(child, Some(direct_id)).unwrap();
    direct.move_object(child, [-0.5, 0.0, 0.0]).unwrap();
    let saved = direct.document().encode();
    direct.close().unwrap();
    let query = |verb: &str, args: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_engine-slice"))
            .args(["--app", verb])
            .arg(root.join("direct"))
            .args(args)
            .output()
            .unwrap()
    };
    let listed = query("objects", &[]);
    assert!(listed.status.success());
    let rows = String::from_utf8(listed.stdout).unwrap();
    assert!(rows.contains(r#""geometry":"static_mesh""#));
    assert!(rows.contains(r#""name":"Child","parent":1,"translation":[-0.5,0,0]"#));
    let default = query("route", &["1.5", "0"]);
    assert!(!default.status.success() && default.stdout.is_empty());
    assert!(
        String::from_utf8(default.stderr)
            .unwrap()
            .contains("StaticMesh")
    );
    let chosen = query("route", &["1.5", "0", &child.to_string()]);
    assert!(chosen.status.success());
    assert_eq!(
        String::from_utf8(chosen.stdout).unwrap().trim(),
        r#"{"reachable":false,"reason":"goal_blocked"}"#
    );
    let mut direct = ProjectService::open(&root.join("direct")).unwrap();
    assert!(refusal(direct.derive_saved_play_instance_checked()).contains("StaticMesh"));
    let selected = direct.derive_saved_play_for_object(child).unwrap();
    assert_eq!(selected.crate_translation(), [1.5, 0.0, 0.0]);
    assert_eq!(
        selected.collision_world().colliders().last(),
        Some(&unit_at([1.5, 0.0, 0.0]))
    );
    assert!(
        !selected
            .collision_world()
            .colliders()
            .contains(&unit_at([2.0, 0.0, 0.0]))
    );
    assert_eq!(direct.document().encode(), saved);
    // Shared artwork is valid. A collider copied into a definition
    // is never a substitute for an instance assignment.
    direct.assign_collider(direct_id).unwrap();
    let refs = direct.object_with(direct_id).unwrap().assets.clone();
    let definition = direct
        .create_definition("With collider".into(), refs)
        .unwrap();
    let instance = direct
        .create_object("Instance".into(), [-2., 0., 0.])
        .unwrap();
    direct
        .set_object_definition(instance, Some(definition))
        .unwrap();
    let before = direct.document().encode();
    let reason = "assign colliders directly to instances";
    assert!(refusal(direct.derive_saved_play_for_object(child)).contains(reason));
    assert!(
        direct
            .assign_collider(instance)
            .unwrap_err()
            .to_string()
            .contains(reason)
    );
    // Role errors on the selected artwork still take precedence.
    assert!(refusal(direct.derive_saved_play_for_object(instance)).contains("StaticMesh"));
    assert_eq!(direct.document().encode(), before);
    direct.set_object_definition(instance, None).unwrap();
    direct.derive_saved_play_for_object(child).unwrap();
    direct.close().unwrap();

    let mut skinned = ProjectService::create(&root.join("skinned")).unwrap();
    skinned.move_object(1, [3.0, 0.0, 0.0]).unwrap();
    let other = skinned
        .create_object("Skinned artwork".to_owned(), [0.0, 0.0, -2.0])
        .unwrap();
    let skin = skinned
        .register_asset(AssetKind::SkinnedMesh, pusher_skin_source_bytes())
        .unwrap()
        .reference;
    skinned.attach_asset(other, skin).unwrap();
    let skinned_before = skinned.document().encode();
    let error = refusal(skinned.derive_saved_play_instance_checked());
    assert!(error.contains("SkinnedMesh"), "{error}");
    assert!(error.contains(&other.to_string()), "{error}");
    assert_eq!(skinned.document().encode(), skinned_before);
    skinned.close().unwrap();

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn blocked_spawn_and_empty_scene_refuse_without_mutation() {
    let root = scratch("blocked-and-empty");

    let mut blocked = ProjectService::create(&root.join("blocked")).unwrap();
    blocked.move_object(1, [3.0, 0.0, 0.0]).unwrap();
    let obstacle = blocked
        .create_object("Entrance obstacle".to_owned(), [0.0, 0.0, 2.5])
        .unwrap();
    let blocked_before = blocked.document().encode();
    let error = refusal(blocked.derive_saved_play_instance_checked());
    assert!(error.contains("blocked"), "{error}");
    assert!(error.contains(&obstacle.to_string()), "{error}");
    assert_eq!(blocked.document().encode(), blocked_before);
    blocked.close().unwrap();

    let mut empty = ProjectService::create(&root.join("empty")).unwrap();
    empty.remove_object(1).unwrap();
    let empty_before = empty.document().encode();
    let error = refusal(empty.derive_saved_play_instance_checked());
    assert!(error.contains("empty scene"), "{error}");
    assert_eq!(empty.document().encode(), empty_before);
    empty.close().unwrap();

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn non_finite_and_out_of_bounds_poses_refuse_without_mutation() {
    let root = scratch("invalid-poses");

    let mut outside = ProjectService::create(&root.join("outside")).unwrap();
    outside.move_object(1, [3.0, 0.0, 0.0]).unwrap();
    let object = outside
        .create_object("Outside".to_owned(), [9.0, 0.0, 0.0])
        .unwrap();
    let outside_before = outside.document().encode();
    // Selection is checked before other room defects. A stale ID must
    // never cause the first box to be substituted as the moving body.
    let missing = object + 1;
    let error = refusal(outside.derive_saved_play_for_object(missing));
    assert!(
        error.contains(&format!("no object with ID {missing}")),
        "{error}"
    );
    let selected = refusal(outside.derive_saved_play_for_object(object));
    assert!(
        selected.contains(&format!("object {object} lies outside")),
        "{selected}"
    );
    let error = refusal(outside.derive_saved_play_instance_checked());
    assert!(error.contains("outside"), "{error}");
    assert!(error.contains(&object.to_string()), "{error}");
    assert_eq!(outside.document().encode(), outside_before);
    outside.close().unwrap();

    let mut overflow = ProjectService::create(&root.join("overflow")).unwrap();
    let parent = overflow
        .create_object("Parent".to_owned(), [0.0; 3])
        .unwrap();
    let child = overflow
        .create_object("Child".to_owned(), [0.0; 3])
        .unwrap();
    let mut edited = overflow.document().clone();
    let mut parent_value = overflow.object_with(parent).unwrap().clone();
    parent_value.translation = [f32::MAX; 3];
    edited = edited.with_object(parent_value).unwrap();
    let mut child_value = overflow.object_with(child).unwrap().clone();
    child_value.parent = Some(parent);
    child_value.translation = [f32::MAX; 3];
    edited = edited.with_object(child_value).unwrap();
    overflow.save_document(&edited).unwrap();

    let overflow_before = overflow.document().encode();
    let selected = refusal(overflow.derive_saved_play_for_object(child));
    assert!(
        selected.contains(&format!(
            "object {child} has a non-finite composed Play position"
        )),
        "{selected}"
    );
    let error = refusal(overflow.derive_saved_play_instance_checked());
    assert!(error.contains("non-finite"), "{error}");
    assert!(error.contains(&child.to_string()), "{error}");
    assert_eq!(overflow.document().encode(), overflow_before);
    overflow.close().unwrap();

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn collision_authoring_ca001_moving_body_overlap_preserves_legacy_first_step() {
    let root = scratch("ca001-moving-overlap");
    let mut service = ProjectService::create(&root.join("project")).unwrap();
    service.move_object(1, [0.0, 0.0, 2.5]).unwrap();
    let authored = service.document().encode();
    let mut legacy = service.derive_saved_play_instance();
    let mut checked = match service.derive_saved_play_instance_checked() {
        Ok(session) => session,
        Err(error) => panic!("CA-001 checked path refused the legacy moving-body overlap: {error}"),
    };

    for session in [&mut legacy, &mut checked] {
        session.run_scripted(1, |_| MoveIntent::default());
    }
    assert_eq!(
        legacy.readout().player.position,
        checked.readout().player.position,
        "checked and legacy first-step depenetration must be identical"
    );
    assert_ne!(
        checked.readout().player.position,
        [0.0, 0.0, 2.5],
        "the compatibility witness must exercise actual depenetration"
    );
    assert_eq!(legacy.dynamics_state(), checked.dynamics_state());
    assert_eq!(legacy.fingerprint_hex(), checked.fingerprint_hex());
    assert_eq!(
        legacy.collision_world().colliders(),
        checked.collision_world().colliders()
    );
    drop(legacy);
    drop(checked);
    assert_eq!(service.document().encode(), authored);
    close(service, &root);
}

fn save_transform(service: &mut ProjectService, rotation: [f32; 3], scale: [f32; 3]) {
    let edited = service.document().clone();
    let mut object = service.object().clone();
    object.rotation = rotation;
    object.scale = scale;
    let edited = edited.with_object(object).unwrap();
    service.save_document(&edited).unwrap();
}

fn assert_checked_transform_refusal(service: &ProjectService, field: &str) {
    let id = service.object().id;
    let before = service.document().encode();
    let error = refusal(service.derive_saved_play_instance_checked());
    assert!(error.contains(field), "{error}");
    assert!(error.contains(&id.to_string()), "{error}");
    assert_eq!(service.document().encode(), before);

    // The legacy public fallback is deliberately unchanged and is not claimed
    // as full-TRS validation: it still derives the original unit AABB.
    let legacy = service.derive_saved_play_instance();
    let expected = unit_at([0.0; 3]);
    assert_eq!(legacy.crate_bounds(), (expected.min, expected.max));
}

#[test]
fn collision_authoring_ca002_yaw_is_refused_only_by_checked_api() {
    let root = scratch("ca002-yaw");
    let mut service = ProjectService::create(&root.join("project")).unwrap();
    save_transform(&mut service, [0.5, 0.0, 0.0], [1.0; 3]);
    assert_checked_transform_refusal(&service, "rotation");
    close(service, &root);
}

#[test]
fn collision_authoring_ca002_scale_is_refused_only_by_checked_api() {
    let root = scratch("ca002-scale");
    let mut service = ProjectService::create(&root.join("project")).unwrap();
    save_transform(&mut service, [0.0; 3], [2.0, 1.0, 1.0]);
    assert_checked_transform_refusal(&service, "scale");
    close(service, &root);
}

#[test]
fn collision_authoring_ca002_reflection_is_refused_only_by_checked_api() {
    let root = scratch("ca002-reflection");
    let mut service = ProjectService::create(&root.join("project")).unwrap();
    save_transform(&mut service, [0.0; 3], [-1.0, 1.0, 1.0]);
    assert_checked_transform_refusal(&service, "scale");
    close(service, &root);
}

#[test]
fn collision_authoring_ca002_zero_scale_is_refused_only_by_checked_api() {
    let root = scratch("ca002-zero-scale");
    let mut service = ProjectService::create(&root.join("project")).unwrap();
    save_transform(&mut service, [0.0; 3], [0.0, 1.0, 1.0]);
    assert_checked_transform_refusal(&service, "scale");
    close(service, &root);
}
