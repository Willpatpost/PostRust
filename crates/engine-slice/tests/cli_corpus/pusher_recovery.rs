//! Extend the joint recovery oracle with the actual player, collider and
//! deleted art. Run every interruption in a child so destructors cannot
//! turn a partial publication into a clean rollback.
use engine_slice::app::{AssetKind, ProjectService, referenced_assets_root};
use engine_slice::backup::{backup_campaign, restore_backup, verify_backup};
use std::fs;
use std::process::Command;

const PHASE: &str = "POSTRUST_TEST_BACKUP_EXIT";

pub(super) fn child() -> bool {
    let Some(phase) = std::env::var_os(PHASE) else {
        return false;
    };
    let root = std::env::current_dir().unwrap();
    let project = root.join("room");
    let db = project.join("store.db");
    let journal = project.join("journal.t1");
    let backup = root.join("capture");
    if phase == "before-manifest" || phase == "after-manifest" {
        backup_campaign(&db, &journal, &backup).unwrap();
        panic!("missed capture interruption");
    }
    fs::create_dir(&project).unwrap();
    restore_backup(&backup, &db, &journal).unwrap();
    assert_eq!(phase, "recover");
    let restored = referenced_assets_root(&project).unwrap();
    assert_eq!(
        restored.head.unwrap().hex(),
        fs::read_to_string(root.join("head")).unwrap()
    );
    let mut service = ProjectService::open(&project).unwrap();
    assert_eq!(
        service.document().encode(),
        fs::read(root.join("scene")).unwrap()
    );
    let replay = fs::read_to_string(root.join("trace")).unwrap();
    assert_eq!(service.pusher_replay(1).unwrap(), replay);
    assert_eq!(restored.references.len(), 3);
    for asset in restored.references {
        assert_eq!(
            service.read_asset(&asset).unwrap(),
            fs::read(root.join(asset.hash.hex())).unwrap()
        );
    }
    assert!(service.object_with(3).is_none());
    assert!(service.undo().unwrap().applied);
    let art = &service.object_with(3).unwrap().assets[0];
    assert_eq!(art.kind, AssetKind::StaticMesh);
    service.verify_asset(art).unwrap();
    assert!(service.redo().unwrap().applied);
    assert_eq!(service.pusher_replay(1).unwrap(), replay);
    service.move_object(2, [1., 0., 2.5]).unwrap();
    service.close().unwrap();
    true
}

pub(super) fn exercise() {
    let root = super::fresh_dir("pusher-restore").canonicalize().unwrap();
    let project = root.join("room");
    let backup = root.join("capture");
    let mut service = ProjectService::create(&project).unwrap();
    let player = service
        .create_object("Player".into(), [0., 0., 2.5])
        .unwrap();
    service
        .import_pusher(player, include_bytes!("../../../../sample/pusher.glb"))
        .unwrap();
    service.assign_collider(player).unwrap();
    let art = service
        .create_object("Former art".into(), [2., 0., 0.])
        .unwrap();
    let (_, bytes) = engine_slice::app::gltf::import_for_store(include_bytes!(
        "../../../../sample/crate-mesh.glb"
    ))
    .unwrap();
    let old = service
        .register_asset(AssetKind::StaticMesh, bytes)
        .unwrap();
    service.attach_asset(art, old.reference).unwrap();
    let removed = service.remove_object(art).unwrap();
    service.record_removed(removed).unwrap();
    assert!(!service.document().asset_table().contains(&old.reference));
    fs::write(root.join("scene"), service.document().encode()).unwrap();
    fs::write(root.join("trace"), service.pusher_replay(1).unwrap()).unwrap();
    service.close().unwrap();
    let inventory = referenced_assets_root(&project).unwrap();
    fs::write(root.join("head"), inventory.head.unwrap().hex()).unwrap();
    assert_eq!(inventory.references.len(), 3);
    assert!(inventory.references.contains(&old.reference));
    for reference in inventory.references {
        let name = reference.hash.hex();
        fs::copy(project.join("assets").join(&name), root.join(name)).unwrap();
    }

    let run = |phase: &str, code| {
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "the_joint_acceptance_oracle_recovers_the_closed_project_and_its_art",
                "--nocapture",
            ])
            .env(PHASE, phase)
            .current_dir(&root)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(code), "{phase}: {output:?}");
    };
    run("before-manifest", 86);
    assert!(verify_backup(&backup).is_err());
    fs::rename(&backup, root.join("incomplete")).unwrap();
    run("after-manifest", 86);
    fs::remove_dir_all(&project).unwrap();
    verify_backup(&backup).unwrap();
    for phase in ["before-asset", "after-asset", "before-sync", "after-sync"] {
        run(phase, 86);
        // A retry cannot overwrite a previous process's claims.
        assert!(
            restore_backup(
                &backup,
                &project.join("store.db"),
                &project.join("journal.t1")
            )
            .is_err()
        );
        if phase == "after-sync" {
            let service = ProjectService::open(&project).unwrap();
            assert_eq!(
                service.pusher_replay(1).unwrap(),
                fs::read_to_string(root.join("trace")).unwrap()
            );
            service.close().unwrap();
        }
        fs::rename(&project, root.join(phase)).unwrap();
        verify_backup(&backup).unwrap();
    }
    run("recover", 0);
    let service = ProjectService::open(&project).unwrap();
    assert_eq!(
        service.object_with(player).unwrap().translation,
        [1., 0., 2.5]
    );
    service.close().unwrap();
    fs::remove_dir_all(root).unwrap();
}
