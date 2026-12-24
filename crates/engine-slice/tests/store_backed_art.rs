#![cfg(all(feature = "sqlite", feature = "presentation"))]

use engine_persist::hash::{Hash, hash_object};
use engine_persist::{CanonicalMedium, SqliteMedium};
use engine_renderer::textures::TextureRole;
use engine_renderer::{
    TextureAsset, TextureExtent,
    cook::{SourceIdentity, cook_asset},
};
use engine_slice::app::gltf;
use engine_slice::app::{AssetKind, AssetRef, DocumentDecodeLimits, ProjectService, SceneDocument};
use engine_slice::backup::{backup_campaign, read_asset_inventory, restore_backup};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const MOVED: [f32; 3] = [1.25, -0.0, -2.5];
const ORIGINAL: [f32; 3] = [1.25, 4.0, -2.5];
static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

fn scratch_root() -> PathBuf {
    let sequence = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "postrust-store-backed-art-{}-{sequence}-{nonce}",
        std::process::id()
    ));
    std::fs::create_dir(&root).unwrap();
    root
}

#[derive(Debug)]
struct Fixture {
    first: u64,
    second: u64,
    third: u64,
    sign: AssetRef,
}

fn texture(marker: u8) -> TextureAsset {
    TextureAsset {
        bytes: vec![marker; 4 * 4 * 4],
        extent: TextureExtent {
            width: 4,
            height: 4,
            bytes_per_texel: 4,
        },
        role: TextureRole::WorldMaterial,
        cooked: None,
    }
}

fn publish(project: &ProjectService, source: TextureAsset, name: &str) -> AssetRef {
    let cooked = cook_asset(
        &source,
        &SourceIdentity {
            name: name.to_owned(),
            license: "PostRust store-art disposable fixture".to_owned(),
            source_sha256: engine_core::sha256::digest(&source.bytes),
        },
    )
    .unwrap();
    project.register_cooked_texture(&cooked).unwrap().reference
}

fn populate(project: &mut ProjectService) -> Fixture {
    let first = project.object().id;
    project
        .set_object_rotation(first, [0.0, -0.0, 0.25])
        .unwrap();
    project.set_object_scale(first, [1.0, 1.5, -2.0]).unwrap();

    let source = include_bytes!("../../../sample/crate-mesh.glb");
    let (_, envelope) = gltf::import_for_store(source).unwrap();
    let mesh = project
        .register_asset(AssetKind::StaticMesh, envelope)
        .unwrap()
        .reference;
    let shared = project
        .create_definition("Shared sample crate".to_owned(), vec![mesh])
        .unwrap();
    project.set_object_definition(first, Some(shared)).unwrap();

    let second = project
        .create_object("Shared sibling".to_owned(), ORIGINAL)
        .unwrap();
    project
        .set_object_rotation(second, [0.1, 0.2, 0.3])
        .unwrap();
    project.set_object_scale(second, [1.0, 2.0, 3.0]).unwrap();
    project.set_object_definition(second, Some(shared)).unwrap();

    let third = project
        .create_object("Sign sibling".to_owned(), [-1.0, -0.0, 2.0])
        .unwrap();
    let sign = publish(project, texture(0x5a), "Active sign");
    project.bind_sign(third, sign).unwrap();
    let alternate = publish(project, texture(0xa5), "Alternate sign");
    project
        .create_definition("Alternate sign choice".to_owned(), vec![alternate])
        .unwrap();

    assert_eq!(
        project.object_with(first).unwrap().definition,
        project.object_with(second).unwrap().definition
    );
    assert_eq!(project.active_sign(third).unwrap().1, sign);
    Fixture {
        first,
        second,
        third,
        sign,
    }
}

fn create_fixture(root: &Path) -> (ProjectService, Fixture) {
    let mut project = ProjectService::create(root).unwrap();
    let fixture = populate(&mut project);
    (project, fixture)
}

fn bits(triple: [f32; 3]) -> [u32; 3] {
    triple.map(f32::to_bits)
}

fn assert_unaffected(project: &ProjectService, fixture: &Fixture, second: [f32; 3]) {
    let first = project.object_with(fixture.first).unwrap();
    assert_eq!(bits(first.translation), bits([0.0; 3]));
    assert_eq!(bits(first.rotation), bits([0.0, -0.0, 0.25]));
    assert_eq!(bits(first.scale), bits([1.0, 1.5, -2.0]));
    let sibling = project.object_with(fixture.second).unwrap();
    assert_eq!(bits(sibling.translation), bits(second));
    assert_eq!(bits(sibling.rotation), bits([0.1, 0.2, 0.3]));
    assert_eq!(bits(sibling.scale), bits([1.0, 2.0, 3.0]));
    assert_eq!(sibling.definition, first.definition);
    let sign_sibling = project.object_with(fixture.third).unwrap();
    assert_eq!(bits(sign_sibling.translation), bits([-1.0, -0.0, 2.0]));
    assert_eq!(project.active_sign(fixture.third).unwrap().1, fixture.sign);
}

#[derive(Debug, PartialEq)]
struct ContentManifest {
    revision: Hash,
    scene_content: Hash,
    tick: u64,
    stored_scene_bytes: Vec<u8>,
    document: SceneDocument,
    assets: Vec<(AssetRef, u64)>,
}

fn scene_revision(root: &Path) -> (Hash, Hash, Vec<u8>, u64) {
    let mut medium = SqliteMedium::open_read_only(root.join("store.db")).unwrap();
    let mut next = medium.head().unwrap();
    while let Some(id) = next {
        let record = medium.read_record(&id).unwrap();
        if record
            .idempotency_key
            .as_deref()
            .is_some_and(|key| key.starts_with(b"postrust/editor-scene/"))
        {
            let [content] = record.content_refs.as_slice() else {
                panic!("one authored scene content object");
            };
            let bytes = medium.read_object(content).unwrap();
            return (id, *content, bytes, record.tick);
        }
        next = record.parent;
    }
    panic!("no authored scene revision in {}", root.display());
}

fn manifest_at(root: &Path) -> ContentManifest {
    let project = ProjectService::open(root).unwrap();
    let document = project.document().clone();
    let assets: Vec<_> = project
        .document()
        .asset_table()
        .into_iter()
        .map(|reference| {
            let length = project.read_asset(&reference).unwrap().len() as u64;
            (reference, length)
        })
        .collect();
    project.close().unwrap();

    let (revision, scene_content, stored_scene_bytes, tick) = scene_revision(root);
    let decoded = SceneDocument::decode(
        &stored_scene_bytes,
        &DocumentDecodeLimits::new(64 * 1024 * 1024),
    )
    .unwrap();
    assert_eq!(decoded, document);
    assert_eq!(decoded.encode(), stored_scene_bytes);
    assert_eq!(hash_object(&stored_scene_bytes), scene_content);
    ContentManifest {
        revision,
        scene_content,
        tick,
        stored_scene_bytes,
        document,
        assets,
    }
}

fn file_stats(root: &Path) -> (u64, u64) {
    fn visit(directory: &Path, files: &mut u64, bytes: &mut u64) {
        for entry in std::fs::read_dir(directory).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                visit(&entry.path(), files, bytes);
            } else {
                *files += 1;
                *bytes += entry.metadata().unwrap().len();
            }
        }
    }
    let (mut files, mut bytes) = (0, 0);
    visit(root, &mut files, &mut bytes);
    (files, bytes)
}

#[test]
fn shared_art_service_cli_history_backup_and_exact_restore_manifest() {
    let root = scratch_root();
    let service_root = root.join("service");
    let cli_root = root.join("cli");
    let (service, fixture) = create_fixture(&service_root);
    let service_baseline = service.document().encode();
    service.close().unwrap();

    let (cli, cli_fixture) = create_fixture(&cli_root);
    assert_eq!(cli.document().encode(), service_baseline);
    // Match the exact root bound by the service even when the caller
    // entered through a short Windows name or the macOS /var alias.
    let cli_root = cli.root().to_path_buf();
    assert_eq!(cli_root, root.join("cli").canonicalize().unwrap());
    cli.close().unwrap();

    let mut service = ProjectService::open(&service_root).unwrap();
    service.move_object(fixture.second, MOVED).unwrap();
    assert_unaffected(&service, &fixture, MOVED);
    service.undo().unwrap();
    assert_unaffected(&service, &fixture, ORIGINAL);
    service.redo().unwrap();
    assert_unaffected(&service, &fixture, MOVED);
    service.close().unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_engine-slice"))
        .args(["--app", "move"])
        .arg(&cli_root)
        .arg(cli_fixture.second.to_string())
        .args(["1.25", "-0", "-2.5"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let service_manifest = manifest_at(&service_root);
    let cli_manifest = manifest_at(&cli_root);
    assert_eq!(
        service_manifest.stored_scene_bytes,
        cli_manifest.stored_scene_bytes
    );
    assert_eq!(service_manifest.scene_content, cli_manifest.scene_content);
    assert_eq!(service_manifest.document, cli_manifest.document);
    let mut reopened = ProjectService::open(&service_root).unwrap();
    assert_unaffected(&reopened, &fixture, MOVED);
    reopened.undo().unwrap();
    assert_unaffected(&reopened, &fixture, ORIGINAL);
    reopened.redo().unwrap();
    assert_unaffected(&reopened, &fixture, MOVED);
    reopened.close().unwrap();

    let backup = root.join("backup");
    backup_campaign(
        &cli_root.join("store.db"),
        &cli_root.join("journal.t1"),
        &backup,
    )
    .unwrap();
    let inventory = read_asset_inventory(&backup).unwrap().unwrap();
    assert_eq!(inventory.references.len(), cli_manifest.assets.len());
    for (reference, length) in &cli_manifest.assets {
        assert!(inventory.references.contains(&(reference.hash, *length)));
    }

    let original = root.join("cli-original");
    std::fs::rename(&cli_root, &original).unwrap();
    std::fs::create_dir(&cli_root).unwrap();
    restore_backup(
        &backup,
        &cli_root.join("store.db"),
        &cli_root.join("journal.t1"),
    )
    .unwrap();
    let restored_manifest = manifest_at(&cli_root);
    assert_eq!(restored_manifest, cli_manifest);
    let restored = ProjectService::open(&cli_root).unwrap();
    assert_unaffected(&restored, &cli_fixture, MOVED);
    restored.close().unwrap();
    assert_eq!(manifest_at(&cli_root), cli_manifest);

    let (files, bytes) = file_stats(&cli_root);
    println!(
        "STORE_ART_RESTORE files={files} stored_bytes={bytes} objects={} definitions={} assets={} manifest_asset_reads={} scene_sha256={} revision={}",
        cli_manifest.document.objects().len(),
        cli_manifest.document.definitions().len(),
        cli_manifest.assets.len(),
        cli_manifest.assets.len(),
        cli_manifest.scene_content.hex(),
        cli_manifest.revision.hex()
    );
    std::fs::remove_dir_all(root).unwrap();
}
