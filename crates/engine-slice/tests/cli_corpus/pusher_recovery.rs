//! Extend the joint recovery oracle with the actual player, collider and
//! deleted art. Run every interruption in a child so destructors cannot
//! turn a partial publication into a clean rollback.
use engine_slice::app::{AssetKind, ProjectService, referenced_assets_root};
use engine_slice::backup::{
    BackupError, backup_campaign, read_asset_inventory, restore_backup, verify_backup,
};
use std::fs;
use std::path::Path;
use std::process::Command;

const PUSHER: &[u8] = include_bytes!("../../../../sample/pusher.glb");

// 129 retained documents give 128 undo steps. Put the removal on
// the oldest recoverable edge, then take one more step in a separate
// restored copy to check eviction without consuming the source.
const MOVES: usize = 127;
const PHASE: &str = "POSTRUST_TEST_PROJECT_EXIT";

pub(super) fn child() -> bool {
    let Some(phase) = std::env::var_os(PHASE) else {
        return false;
    };
    let root = std::env::current_dir().unwrap();
    let project = root.join("room");
    if phase.to_str().unwrap().starts_with("import-") {
        let mut service = ProjectService::open(&project).unwrap();
        service.import_pusher(2, PUSHER).unwrap();
        assert_eq!(phase, "import-after-ack", "missed import interruption");
        std::process::exit(86);
    }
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
    assert_eq!(service.undo_depth(), MOVES + 1);
    for remaining in (1..=MOVES).rev() {
        assert_eq!(service.object_with(2).unwrap().translation, pose(remaining));
        assert!(service.undo().unwrap().applied);
    }
    assert!(service.object_with(3).is_none());
    assert!(service.undo().unwrap().applied);
    let art = &service.object_with(3).unwrap().assets[0];
    assert_eq!(art.kind, AssetKind::StaticMesh);
    service.verify_asset(art).unwrap();
    assert!(!service.can_undo());
    assert!(service.redo().unwrap().applied);
    for step in 1..=MOVES {
        assert!(service.redo().unwrap().applied);
        assert_eq!(service.object_with(2).unwrap().translation, pose(step));
    }
    assert!(!service.can_redo());
    assert_eq!(
        service.document().encode(),
        fs::read(root.join("scene")).unwrap()
    );
    assert_eq!(service.pusher_replay(1).unwrap(), replay);
    service.move_object(2, [1., 0., 2.5]).unwrap();
    service.close().unwrap();
    true
}

fn pose(step: usize) -> [f32; 3] {
    [0., 0., if step.is_multiple_of(2) { 2.75 } else { 2.5 }]
}

fn run(root: &Path, phase: &str, code: i32) {
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "the_joint_acceptance_oracle_recovers_the_closed_project_and_its_art",
            "--nocapture",
        ])
        .env(PHASE, phase)
        .current_dir(root)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(code), "{phase}: {output:?}");
}

// Reopen through the same service used by the editor. A fully published
// file may exist before the scene references it. Retrying must converge
// on the same admitted skin, including after a lost acknowledgement.
fn interrupted_imports(root: &Path, imported: &ProjectService) {
    let attached = imported.document().encode();
    let skin = imported.object_with(2).unwrap().assets[0];
    let payload = imported.read_asset(&skin).unwrap();
    for (phase, published, committed) in [
        ("import-before-rename", false, false),
        ("import-after-rename", true, false),
        ("import-before-append", true, false),
        ("import-before-ack", true, true),
        ("import-after-ack", true, true),
    ] {
        let work = root.join(phase);
        fs::create_dir(&work).unwrap();
        let path = work.join("room");
        let mut service = ProjectService::create(&path).unwrap();
        assert_eq!(
            service
                .create_object("Player".into(), [0., 0., 2.5])
                .unwrap(),
            2
        );
        let before = service.document().encode();
        service.close().unwrap();
        let old_head = referenced_assets_root(&path).unwrap().head;
        run(&work, phase, 86);
        let asset = path.join("assets").join(skin.hash.hex());
        if published {
            assert_eq!(fs::read(asset).unwrap(), payload, "{phase}");
        } else {
            assert_eq!(
                fs::metadata(asset).unwrap_err().kind(),
                std::io::ErrorKind::NotFound
            );
        }
        let inventory = referenced_assets_root(&path).unwrap();
        assert_eq!(inventory.head != old_head, committed, "{phase}");
        assert_eq!(inventory.references.contains(&skin), committed, "{phase}");
        let mut recovered = ProjectService::open(&path).unwrap();
        assert_eq!(
            &recovered.document().encode(),
            if committed { &attached } else { &before },
            "{phase}"
        );
        recovered.import_pusher(2, PUSHER).unwrap();
        assert_eq!(recovered.document().encode(), attached, "{phase}");
        recovered.verify_asset(&skin).unwrap();
        recovered.close().unwrap();
        if committed {
            assert_eq!(
                referenced_assets_root(&path).unwrap().head,
                inventory.head,
                "retry appended a duplicate revision after {phase}"
            );
        }
    }
}

pub(super) fn exercise() {
    let root = super::fresh_dir("pusher-restore").canonicalize().unwrap();
    let project = root.join("room");
    let backup = root.join("capture");
    let mut service = ProjectService::create(&project).unwrap();
    let player = service
        .create_object("Player".into(), [0., 0., 2.5])
        .unwrap();
    service.import_pusher(player, PUSHER).unwrap();
    interrupted_imports(&root, &service);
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
    service.move_object(player, pose(0)).unwrap();
    let removed = service.remove_object(art).unwrap();
    service.record_removed(removed).unwrap();
    assert!(!service.document().asset_table().contains(&old.reference));
    for step in 1..=MOVES {
        service.move_object(player, pose(step)).unwrap();
    }
    fs::write(root.join("scene"), service.document().encode()).unwrap();
    fs::write(root.join("trace"), service.pusher_replay(1).unwrap()).unwrap();
    service.close().unwrap();
    let inventory = referenced_assets_root(&project).unwrap();
    fs::write(root.join("head"), inventory.head.unwrap().hex()).unwrap();
    assert_eq!(inventory.references.len(), 3);
    assert!(inventory.references.contains(&old.reference));
    for reference in &inventory.references {
        let name = reference.hash.hex();
        fs::copy(project.join("assets").join(&name), root.join(name)).unwrap();
    }

    run(&root, "before-manifest", 86);
    assert!(verify_backup(&backup).is_err());
    fs::rename(&backup, root.join("incomplete")).unwrap();
    run(&root, "after-manifest", 86);
    fs::remove_dir_all(&project).unwrap();
    verify_backup(&backup).unwrap();
    let assets = read_asset_inventory(&backup).unwrap().unwrap().references;
    assert_eq!(assets.len(), inventory.references.len());
    let db = project.join("store.db");
    let journal = project.join("journal.t1");
    let captured_db = fs::read(backup.join("store.db")).unwrap();
    let captured_journal = fs::read(backup.join("journal.t1")).unwrap();
    assert!(!captured_db.is_empty() && !captured_journal.is_empty());
    for (phase, published, copied_db, copied_journal) in [
        ("before-asset", 0, false, false),
        ("after-asset", 1, false, false),
        ("before-database", 3, false, false),
        ("after-database", 3, true, false),
        ("before-sync", 3, true, true),
        ("after-sync", 3, true, true),
    ] {
        run(&root, phase, 86);
        // An exclusive claim is empty until its own publication. Check
        // the content at the interruption and again after a refused retry.
        let check_claims = || {
            let check = |path: &Path, expected: &[u8]| {
                let bytes = fs::read(path).unwrap();
                assert!(bytes == expected, "{phase}: unexpected bytes at {path:?}");
            };
            check(&db, if copied_db { &captured_db } else { &[] });
            check(
                &journal,
                if copied_journal {
                    &captured_journal
                } else {
                    &[]
                },
            );
            let dir = project.join("assets");
            let staged = phase == "before-asset";
            assert_eq!(
                fs::read_dir(&dir).unwrap().count(),
                assets.len() + usize::from(staged),
                "{phase}"
            );
            for (index, (identity, _)) in assets.iter().enumerate() {
                let name = identity.hex();
                let bytes = fs::read(root.join(&name)).unwrap();
                check(
                    &dir.join(&name),
                    if index < published { &bytes } else { &[] },
                );
                if staged && index == 0 {
                    check(&dir.join(format!("{name}.staged")), &bytes);
                }
            }
        };
        check_claims();
        assert!(matches!(
            restore_backup(&backup, &db, &journal),
            Err(BackupError::Layout { .. })
        ));
        check_claims();
        if phase == "after-sync" {
            let mut service = ProjectService::open(&project).unwrap();
            assert_eq!(
                service.pusher_replay(1).unwrap(),
                fs::read_to_string(root.join("trace")).unwrap()
            );
            service.move_object(player, pose(MOVES + 1)).unwrap();
            service.close().unwrap();
            let aged = referenced_assets_root(&project).unwrap();
            let mut expected = inventory.references.clone();
            expected.retain(|reference| reference != &old.reference);
            assert_eq!(aged.references, expected, "evict only unreachable art");
            assert!(
                project
                    .join("assets")
                    .join(old.reference.hash.hex())
                    .exists(),
                "inventory must never delete a source file"
            );
        }
        fs::rename(&project, root.join(phase)).unwrap();
        verify_backup(&backup).unwrap();
    }
    run(&root, "recover", 0);
    let service = ProjectService::open(&project).unwrap();
    assert_eq!(
        service.object_with(player).unwrap().translation,
        [1., 0., 2.5]
    );
    service.close().unwrap();
    fs::remove_dir_all(root).unwrap();
}
