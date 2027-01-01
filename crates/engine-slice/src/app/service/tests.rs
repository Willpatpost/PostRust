use crate::app::scene::SceneDefinition;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use engine_core::Encoder;
use engine_persist::hash::{Hash, hash_object};
use engine_persist::{
    CanonicalMedium, SqliteFaultAction, SqliteFaultControl, SqliteFaultPoint, SqliteMedium,
    SqliteMediumConfig, SyncTier, UnknownReason,
};

use super::super::{AssetError, AssetKind, AssetRef};
use super::*;

static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

fn scratch_root() -> PathBuf {
    let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
        "postrust-service-{}-{seq}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    root
}

/// Scratch cleanup is test mechanics only. Windows cannot unlink
/// a database another handle still has open, and even after every
/// owner has dropped, the OS/AV release can lag the final close.
/// Retry only that sharing violation, bounded; every other error
/// and an exhausted budget stay a hard failure.
#[cfg(windows)]
fn remove_scratch_root(root: &Path) {
    use std::time::{Duration, Instant};

    let started = Instant::now();
    let mut backoff = Duration::from_millis(10);
    loop {
        match fs::remove_dir_all(root) {
            Ok(()) => break,
            Err(error)
                if error.raw_os_error() == Some(32)
                    && started.elapsed() < Duration::from_secs(2) =>
            {
                std::thread::sleep(backoff);
                backoff = (backoff * 2).min(Duration::from_millis(50));
            }
            Err(error) => panic!("remove scratch project {}: {error}", root.display()),
        }
    }
}

#[cfg(not(windows))]
fn remove_scratch_root(root: &Path) {
    fs::remove_dir_all(root).unwrap();
}

/// A real pre-D2 project: runtime snapshot plus v1 scene
/// revisions through the frozen test-tier v1 seam.
fn create_v1_project(dir: &Path, moves: &[[f32; 3]]) {
    let runtime = ProjectRuntime::create(dir).unwrap();
    let mut medium = SqliteMedium::open_existing(runtime.root.join("store.db")).unwrap();
    let mut object = SceneObject::default();
    scene::save(&mut medium, &object, runtime.spine.clock().as_u64()).unwrap();
    for translation in moves {
        object.translation = *translation;
        scene::save(&mut medium, &object, runtime.spine.clock().as_u64()).unwrap();
    }
    drop(medium);
    runtime.close().unwrap();
}

/// Production retains the session writer. This test opens the
/// same store with the existing SQLite fault seam and/or places
/// one foreign write after the service's advisory parent read.
/// Every other step is the production outcome-adoption path:
/// the raw `AppendOutcome` is absorbed exactly as `append_document`
/// absorbs it, so the witnesses below are about real persistence
/// outcomes, not fabricated enum values.
impl ProjectService {
    fn append_document_for_test(
        &mut self,
        document: &SceneDocument,
        fault: Option<SqliteFaultControl>,
        before_append: impl FnOnce() -> Result<(), String>,
    ) -> ServiceResult<AppendOutcome> {
        if let Some(refusal) = &self.write_refusal {
            return Err(ServiceError::Durability(refusal.clone()));
        }
        self.runtime
            .assert_authoritative()
            .map_err(ServiceError::Refusal)?;
        let mut medium = SqliteMedium::open_with(
            self.root().join("store.db"),
            &SqliteMediumConfig::default(),
            fault,
        )
        .map_err(|error| ServiceError::Refusal(format!("open project database: {error}")))?;
        let outcome = scene::save_document_with_before_append(
            &mut medium,
            document,
            self.runtime.spine.clock().as_u64(),
            before_append,
        )
        .map_err(ServiceError::Refusal)?;
        self.absorb_outcome(document, &outcome);
        Ok(outcome)
    }
}

/// The authored-scene head's content bytes from a project's
/// store — the same read-only head-to-parent family walk the
/// service's load performs (the document battery's
/// `scene_content` shape).
fn scene_content_bytes(medium: &mut SqliteMedium) -> Vec<u8> {
    let mut next = medium.head().unwrap();
    while let Some(id) = next {
        let record = medium.read_record(&id).unwrap();
        if record
            .idempotency_key
            .as_deref()
            .is_some_and(|key| key.starts_with(b"postrust/editor-scene/"))
        {
            let [hash] = record.content_refs.as_slice() else {
                panic!("the authored scene revision references one object");
            };
            return medium.read_object(hash).unwrap();
        }
        next = record.parent;
    }
    panic!("no authored scene revision");
}

fn admitted_asset(domain: &str, payload: &[u8]) -> Vec<u8> {
    let mut encoder = Encoder::new();
    encoder.write_str(domain);
    encoder.write_bytes(payload);
    encoder.into_bytes()
}

/// D2 (a): create/open/close are one boundary, and the born
/// document is the v2 one-object value. The load/save half is
/// asserted against the same service value, never by composing
/// journal and campaign internals in the caller.
#[test]
fn the_service_owns_create_open_load_save_and_close() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    assert_eq!(service.root(), dir.canonicalize().unwrap());
    assert_eq!(service.name(), "project");
    assert_eq!(service.objects().len(), 1);
    assert_eq!(service.object().id, 1);
    assert_eq!(service.document().next_id(), 2);
    assert_eq!(service.load_document().unwrap(), *service.document());
    assert!(!service.recovery_required());

    let mut edited = service.document().clone();
    let mut object = service.object().clone();
    object.translation = [1.25, 0.0, -1.5];
    edited = edited.with_object(object).unwrap();
    let initial_walk = service.writer.walk_stats().cold_walk_records;
    let outcome = service.save_document(&edited).unwrap();
    assert!(outcome.changed);
    let Some(AppendOutcome::Accepted { id, .. }) = outcome.durability else {
        panic!("the edit must commit");
    };
    // Independent reads must not replace the verified writer. Its
    // head advances without walking the already validated prefix.
    assert_eq!(service.writer.verified_head(), Some(id));
    assert_eq!(service.writer.walk_stats().cold_walk_records, initial_walk);
    assert_eq!(service.writer.walk_stats().last_append_walked, 0);
    assert_eq!(service.document(), &edited);
    assert_eq!(service.load_document().unwrap(), edited);
    service.close().unwrap();

    let reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(reopened.document(), &edited);
    assert_eq!(reopened.object().translation, [1.25, 0.0, -1.5]);
    reopened.close().unwrap();
    remove_scratch_root(&root);
}

/// D2 (b): register/read/verify are service operations; the
/// typed asset refusals survive the boundary unchanged, and
/// verification notices corruption rather than repairing it.
#[test]
fn the_service_registers_reads_and_verifies_assets_with_typed_refusals() {
    let root = scratch_root();
    let dir = root.join("project");
    let service = ProjectService::create(&dir).unwrap();
    let bytes = admitted_asset("postrust/test-asset/1", b"mesh-bytes");
    let reference = service
        .register_asset(AssetKind::StaticMesh, bytes.clone())
        .unwrap()
        .reference;
    assert_eq!(
        service
            .register_asset(AssetKind::StaticMesh, bytes.clone())
            .unwrap()
            .reference,
        reference,
        "the same admitted bytes dedup to one identity"
    );
    assert_eq!(service.read_asset(&reference).unwrap(), bytes);
    service.verify_asset(&reference).unwrap();

    let missing = AssetRef {
        kind: AssetKind::StaticMesh,
        hash: hash_object(b"a different asset"),
    };
    assert!(matches!(
        service.read_asset(&missing),
        Err(AssetError::Missing { hash }) if hash == missing.hash
    ));
    assert!(matches!(
        service.verify_asset(&missing),
        Err(AssetError::Missing { hash }) if hash == missing.hash
    ));

    let inadmissible = service
        .register_asset(AssetKind::StaticMesh, b"not canonical".to_vec())
        .unwrap_err();
    assert!(matches!(inadmissible, AssetError::Inadmissible { .. }));

    let path = dir.join("assets").join(reference.hash.hex());
    fs::write(&path, b"corrupted evidence").unwrap();
    assert!(matches!(
        service.read_asset(&reference),
        Err(AssetError::Corrupt { hash }) if hash == reference.hash
    ));
    assert!(matches!(
        service.verify_asset(&reference),
        Err(AssetError::Corrupt { hash }) if hash == reference.hash
    ));
    assert!(
        path.exists(),
        "corruption is evidence: verify/read never repair or delete it"
    );
    service.close().unwrap();
    remove_scratch_root(&root);
}

/// D2 (c): the validated edit operation is value-producing,
/// its ordinary refusals stay typed, and a no-op appends
/// nothing (no durability claim without a durable event).
#[test]
fn the_service_validates_edits_and_keeps_no_ops_honest() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let id = service.object().id;
    let born = service.object().translation;

    let non_finite = service
        .apply_edit(EditOp::MoveObject {
            id,
            translation: [f32::NAN, 0.0, 0.0],
        })
        .unwrap_err();
    assert_eq!(
        non_finite,
        ServiceError::Refusal("translation coordinates must be finite".to_owned())
    );
    let unknown = service
        .apply_edit(EditOp::MoveObject {
            id: id + 100,
            translation: [1.0, 2.0, 3.0],
        })
        .unwrap_err();
    assert_eq!(
        unknown,
        ServiceError::Refusal(format!("the scene has no object with ID {}", id + 100))
    );

    let no_op = service
        .apply_edit(EditOp::MoveObject {
            id,
            translation: born,
        })
        .unwrap();
    assert!(!no_op.changed);
    assert_eq!(no_op.durability, None);
    assert_eq!(service.object().translation, born);

    let moved = service
        .apply_edit(EditOp::MoveObject {
            id,
            translation: [1.0, 2.0, 3.0],
        })
        .unwrap();
    assert!(moved.changed);
    assert!(matches!(
        moved.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    assert_eq!(service.object().translation, [1.0, 2.0, 3.0]);
    service.close().unwrap();
    attachment_classification_covers_combined_successors(&root);
    skin_reference_validation_is_feature_independent(&root);
    remove_scratch_root(&root);
}

/// D2 (c), the FA-05 service leg: the value-op admission gap the
/// audit reproduced THROUGH this boundary. `attach_asset` edits
/// the one object through `with_object`, so at the base tree the
/// 4,097th reference SAVED a revision whose decode refuses at
/// reopen — a legal identity with an unreadable payload. The
/// admission rule (one rule set with the decoder) must refuse
/// the 4,097th reference typed at the attach, having appended
/// nothing: the old head, the old object, and every recorded
/// reference remain readable, and the project reopens clean at
/// the 4,096-reference ceiling.
#[test]
fn the_service_never_saves_a_revision_the_reopen_refuses() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    // The ceiling through the service's own value seam: 4,096
    // ascending identities on the one object — one save, and the
    // project reopens at the ceiling.
    let ceiling: Vec<AssetRef> = (0..4096u64)
        .map(|index| AssetRef {
            kind: AssetKind::StaticMesh,
            hash: Hash::from_bytes(&index.to_be_bytes().repeat(4)).unwrap(),
        })
        .collect();
    let mut object = service.object().clone();
    object.assets = ceiling;
    let edited = service.document().with_object(object).unwrap();
    let saved = service.save_document(&edited).unwrap();
    assert!(saved.changed);
    assert!(matches!(
        saved.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    service.close().unwrap();
    let reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(reopened.document(), &edited);
    assert_eq!(reopened.object().assets.len(), 4096);
    reopened.close().unwrap();

    // The 4,097th reference through the public attach operation
    // refuses typed (the shared parse's own error, carried
    // through the service's edit mapping) and appends nothing.
    let mut service = ProjectService::open(&dir).unwrap();
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    let head = audit.head().unwrap();
    drop(audit);
    let over = AssetRef {
        kind: AssetKind::StaticMesh,
        hash: Hash::from_bytes(&4096u64.to_be_bytes().repeat(4)).unwrap(),
    };
    let refusal = service
        .attach_asset(service.object().id, over)
        .unwrap_err()
        .to_string();
    assert!(
        refusal.contains("asset-reference count 4097")
            && refusal.contains("exceeds its maximum 4096"),
        "the refusal is the decoder's own typed error: {refusal}"
    );
    // The old head, object, and references remain readable.
    assert_eq!(
        service.load_document().unwrap(),
        edited,
        "the refused attach left the authored value untouched"
    );
    assert_eq!(service.object().assets.len(), 4096);
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(
        audit.head().unwrap(),
        head,
        "the refused attach appended nothing"
    );
    drop(audit);
    service.close().unwrap();
    // And the project still reopens clean at the ceiling.
    let reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(reopened.document(), &edited);
    assert_eq!(reopened.object().assets.len(), 4096);
    reopened.close().unwrap();
    remove_scratch_root(&root);
}

/// D2 (c), the lineage half: a raw document save may change the
/// existing objects' values, but it may not lower the persisted
/// watermark or smuggle in D3 structural changes. A refused
/// candidate leaves the journal and the known-good value
/// untouched, and it is not a durability outcome.
#[test]
fn raw_saves_refuse_watermark_regression_and_d2_structure_changes() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let known = service.document().clone();
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    let head = audit.head().unwrap();
    drop(audit);

    let empty = SceneDocument::empty();
    let refusal = service.save_document(&empty).unwrap_err();
    assert!(
        matches!(refusal, ServiceError::Refusal(ref message) if message.contains("watermark")),
        "{refusal:?}"
    );
    assert_eq!(service.document(), &known);
    assert!(!service.recovery_required());
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(
        audit.head().unwrap(),
        head,
        "the refused save appended nothing"
    );
    drop(audit);

    let mut multi = SceneDocument::from_v1_object(service.object()).unwrap();
    multi.create("Second".to_owned(), [1.0, 0.0, 0.0]).unwrap();
    let refusal = service.save_document(&multi).unwrap_err();
    assert!(
        matches!(refusal, ServiceError::Refusal(ref message) if message.contains("structure")),
        "{refusal:?}"
    );
    assert_eq!(service.document(), &known);
    assert!(!service.recovery_required());
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(
        audit.head().unwrap(),
        head,
        "a D3 structural change cannot enter through raw D2 save"
    );
    drop(audit);
    service.close().unwrap();
    remove_scratch_root(&root);
}

/// Attachment classification follows existing rows, not collection lengths.
/// Combined successors must not hide an attachment edit or misclassify a
/// same-count structural replacement as one.
fn attachment_classification_covers_combined_successors(root: &Path) {
    let dir = root.join("classification");
    let mut service = ProjectService::create(&dir).unwrap();
    let second = service
        .create_object("Second".to_owned(), [1.0, 0.0, 0.0])
        .unwrap();
    let first_art = service
        .register_asset(
            AssetKind::StaticMesh,
            admitted_asset("postrust/test/classification-first/1", b"first"),
        )
        .unwrap()
        .reference;
    let second_art = service
        .register_asset(
            AssetKind::StaticMesh,
            admitted_asset("postrust/test/classification-second/1", b"second"),
        )
        .unwrap()
        .reference;

    let mut attached = service.object_with(1).unwrap().clone();
    attached.assets.push(first_art);
    let mut combined = service.document().with_object(attached).unwrap();
    combined.remove(second).unwrap();
    assert!(
        service.validate_revision_references(&combined).unwrap(),
        "an attachment edit remains visible when another object is removed"
    );

    let mut replacement = service.document().clone();
    replacement.remove(1).unwrap();
    replacement
        .create("Replacement".to_owned(), [2.0, 0.0, 0.0])
        .unwrap();
    assert_eq!(
        replacement.objects().len(),
        service.document().objects().len()
    );
    assert!(
        !service.validate_revision_references(&replacement).unwrap(),
        "a same-count structural replacement is not an attachment edit"
    );

    let definition = service
        .create_definition("Kit".to_owned(), vec![first_art])
        .unwrap();
    let mut edited = service.definition_with(definition).unwrap().clone();
    edited.assets = vec![second_art];
    let mut definition_edit = service.document().clone();
    definition_edit.remove_definition(definition).unwrap();
    definition_edit = definition_edit.with_restored_definition(edited).unwrap();
    assert!(
        service
            .validate_revision_references(&definition_edit)
            .unwrap(),
        "an existing definition's reference edit is an attachment edit"
    );

    let mut creation = service.document().clone();
    creation
        .create_definition("Unused".to_owned(), vec![first_art])
        .unwrap();
    assert!(
        !service.validate_revision_references(&creation).unwrap(),
        "a new definition belongs to structural history, not attachment invalidation"
    );
    service.close().unwrap();
}

/// The single-player rule is feature-independent. Direct and inherited
/// references on one object count once, unused definitions do not count,
/// restoration rechecks the complete room, and transform-only saves keep
/// their existing independence even for a seeded legacy conflict.
fn skin_reference_validation_is_feature_independent(root: &Path) {
    for inherited in [false, true] {
        let dir = root.join(if inherited {
            "skin-inherited"
        } else {
            "skin-direct"
        });
        let mut service = ProjectService::create(&dir).unwrap();
        let skin = service
            .register_asset(
                AssetKind::SkinnedMesh,
                crate::admitted_skin::pusher_skin_source_bytes(),
            )
            .unwrap()
            .reference;
        let definition = service
            .create_definition("Player".to_owned(), vec![skin])
            .unwrap();
        let player = service
            .create_object("Player".to_owned(), [0.0, 0.0, 2.5])
            .unwrap();
        if inherited {
            service
                .set_object_definition(player, Some(definition))
                .unwrap();
        }
        // With `inherited`, this same object carries the skin both ways and
        // still counts as one placement. The unused definition is inert.
        service.attach_asset(player, skin).unwrap();
        service
            .create_definition("Unused".to_owned(), vec![skin])
            .unwrap();
        let plain = service
            .create_object("Plain".to_owned(), [1.0, 0.0, 0.0])
            .unwrap();

        let mut second = service.object_with(plain).unwrap().clone();
        second.assets.push(skin);
        let conflicting = service.document().with_object(second).unwrap();
        assert!(
            service.validate_revision_references(&conflicting).is_err(),
            "a second placement refuses before any journal work"
        );

        // Seed the legacy conflict through the test-only persistence seam,
        // then use the real structural restoration door against it.
        let outcome = service
            .append_document_for_test(&conflicting, None, || Ok(()))
            .unwrap();
        assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
        service.close().unwrap();
        let mut service = ProjectService::open(&dir).unwrap();
        let removed = service.remove_object(player).unwrap();
        let saved = service.document().encode();
        assert!(
            service.restore_object(removed.clone()).is_err(),
            "restoration refuses to mint a second player"
        );
        assert_eq!(service.document().encode(), saved);

        let restored = service.document().with_restored_object(removed).unwrap();
        service
            .append_document_for_test(&restored, None, || Ok(()))
            .unwrap();
        service.close().unwrap();
        let mut service = ProjectService::open(&dir).unwrap();
        let mut moved = service.object_with(plain).unwrap().clone();
        moved.translation[0] = 2.0;
        let transformed = service.document().with_object(moved).unwrap();
        let outcome = service.save_document(&transformed).unwrap();
        assert!(
            outcome.changed,
            "a transform-only revision remains independent of reference validation"
        );
        service.close().unwrap();
    }
}

/// History must recheck the object against the room at restore time,
/// including when the player comes entirely from a shared definition.
#[cfg(feature = "presentation")]
fn player_restoration_is_transactional(root: &Path, inherited: bool) {
    let dir = root.join(if inherited { "inherited" } else { "direct" });
    let mut project = ProjectService::create(&dir).unwrap();
    let skin = project
        .register_asset(
            AssetKind::SkinnedMesh,
            crate::admitted_skin::pusher_skin_source_bytes(),
        )
        .unwrap()
        .reference;
    let definition = project
        .create_definition("Player".into(), vec![skin])
        .unwrap();
    let player = project
        .create_object("Player".into(), [0., 0., 2.5])
        .unwrap();
    if inherited {
        project
            .set_object_definition(player, Some(definition))
            .unwrap();
    } else {
        project.attach_asset(player, skin).unwrap();
    }
    project.assign_collider(player).unwrap();
    let removed = project.remove_object(player).unwrap();
    project.record_removed(removed).unwrap();
    project.set_object_definition(1, Some(definition)).unwrap();
    let saved = project.document().encode();
    for reopen in [false, true] {
        if reopen {
            project.close().unwrap();
            project = ProjectService::open(&dir).unwrap();
        }
        let depth = project.undo_depth();
        assert!(
            project
                .undo()
                .unwrap_err()
                .to_string()
                .contains("only one Pusher")
        );
        assert_eq!(project.undo_depth(), depth);
        assert!(!project.can_redo());
        assert_eq!(project.document().encode(), saved);
        assert_eq!(project.load_document().unwrap().encode(), saved);
    }
    // Removing the conflict allows the very same step to be retried.
    project.set_object_definition(1, None).unwrap();
    assert!(project.undo().unwrap().applied);
    project.derive_saved_play_for_object(1).unwrap();
    let saved = project.document().encode();
    assert!(project.set_object_definition(1, Some(definition)).is_err());
    assert!(project.attach_asset(1, skin).is_err());
    assert_eq!(project.load_document().unwrap().encode(), saved);
    assert!(project.can_redo());
    assert!(!project.set_object_definition(1, None).unwrap().changed);
    assert!(project.can_redo());
    // Keep another removed player for a record-less restore between
    // undo and redo. A stale redo must not mint a second placement.
    assert!(project.redo().unwrap().applied);
    project.set_object_definition(1, Some(definition)).unwrap();
    let other = project.remove_object(1).unwrap();
    assert!(project.undo().unwrap().applied);
    let restored = project.object_with(player).unwrap().clone();
    project.record_created(restored).unwrap();
    assert!(project.undo().unwrap().applied);
    project.restore_object(other).unwrap();
    let saved = project.document().encode();
    assert!(
        project
            .redo()
            .unwrap_err()
            .to_string()
            .contains("only one Pusher")
    );
    assert!(project.can_redo());
    assert_eq!(project.document().encode(), saved);
    assert_eq!(project.load_document().unwrap().encode(), saved);
    project.set_object_definition(1, None).unwrap();
    assert!(!project.can_redo());
    project.close().unwrap();
}

/// Existing-definition edits clear redo only after acceptance; an
/// uncertain append preserves both the known-good document and the branch.
#[cfg(feature = "presentation")]
fn attachment_redo_is_transactional(root: &Path) {
    let dir = root.join("definition-redo");
    let mut service = ProjectService::create(&dir).unwrap();
    let first = service
        .register_asset(
            AssetKind::StaticMesh,
            admitted_asset("postrust/test/redo-first/1", b"first"),
        )
        .unwrap()
        .reference;
    let second = service
        .register_asset(
            AssetKind::StaticMesh,
            admitted_asset("postrust/test/redo-second/1", b"second"),
        )
        .unwrap()
        .reference;
    let definition = service
        .create_definition("Kit".to_owned(), vec![first])
        .unwrap();
    service.move_object(1, [1.0, 0.0, 0.0]).unwrap();
    assert!(service.undo().unwrap().applied);
    assert!(service.can_redo());

    let mut edited = service.definition_with(definition).unwrap().clone();
    edited.assets = vec![second];
    let mut candidate = service.document().clone();
    candidate.remove_definition(definition).unwrap();
    candidate = candidate.with_restored_definition(edited).unwrap();
    let outcome = service.append_structural_document(&candidate).unwrap();
    assert!(matches!(outcome, AppendOutcome::Accepted { .. }));
    assert!(!service.can_redo());
    service.close().unwrap();

    let dir = root.join("uncertain-redo");
    let mut service = ProjectService::create(&dir).unwrap();
    let art = service
        .register_asset(
            AssetKind::StaticMesh,
            admitted_asset("postrust/test/redo-uncertain/1", b"art"),
        )
        .unwrap()
        .reference;
    service.move_object(1, [1.0, 0.0, 0.0]).unwrap();
    assert!(service.undo().unwrap().applied);
    assert!(service.can_redo());
    let mut object = service.object().clone();
    object.assets.push(art);
    let candidate = service.document().with_object(object).unwrap();
    let fault = SqliteFaultControl::new().arm(
        SqliteFaultPoint::CommitFailure,
        SqliteFaultAction::InjectError,
    );
    service.writer = SqliteMedium::open_with(
        dir.join("store.db"),
        &SqliteMediumConfig::default(),
        Some(fault),
    )
    .unwrap();
    let outcome = service.append_document(&candidate).unwrap();
    assert_eq!(
        outcome,
        AppendOutcome::Unknown {
            reason: UnknownReason::CommitUncertain
        }
    );
    assert!(service.can_redo());
    assert!(service.recovery_required());
    assert!(service.object().assets.is_empty());
    service.close().unwrap();
}

/// D2 (e): undo/redo are service operations, and the journal is
/// the durable history: a restart rebuilds the tail while the
/// in-session op stack starts empty.
#[cfg(feature = "presentation")]
#[test]
fn the_service_undoes_redoes_and_recovers_history_after_restart() {
    let root = scratch_root();
    for inherited in [false, true] {
        player_restoration_is_transactional(&root, inherited);
    }
    attachment_redo_is_transactional(&root);
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let id = service.object().id;
    service
        .apply_edit(EditOp::MoveObject {
            id,
            translation: [1.0, 0.0, 0.0],
        })
        .unwrap();
    service
        .apply_edit(EditOp::MoveObject {
            id,
            translation: [2.0, 0.0, 0.0],
        })
        .unwrap();
    assert_eq!(service.in_session_undo_depth(), 2);
    assert_eq!(service.undo_depth(), 2);

    let undone = service.undo().unwrap();
    assert!(undone.applied);
    assert_eq!(undone.translation, Some([1.0, 0.0, 0.0]));
    assert!(matches!(
        undone.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    assert_eq!(service.object().translation, [1.0, 0.0, 0.0]);
    assert!(service.can_redo());
    let redone = service.redo().unwrap();
    assert_eq!(redone.translation, Some([2.0, 0.0, 0.0]));
    assert_eq!(service.object().translation, [2.0, 0.0, 0.0]);
    service.close().unwrap();

    // A separate clean session: two saved moves, then restart.
    // The recovered tail is journal-derived, not the dead
    // session's op stack.
    let restart = root.join("restart");
    let mut service = ProjectService::create(&restart).unwrap();
    for translation in [[1.0, 0.0, 0.0], [2.0, 0.0, 0.0]] {
        service
            .apply_edit(EditOp::MoveObject { id, translation })
            .unwrap();
    }
    service.close().unwrap();

    let mut reopened = ProjectService::open(&restart).unwrap();
    assert_eq!(reopened.in_session_undo_depth(), 0);
    assert_eq!(reopened.undo_depth(), 2, "the journal tail recovered");
    assert_eq!(reopened.undo().unwrap().translation, Some([1.0, 0.0, 0.0]));
    assert_eq!(reopened.undo().unwrap().translation, Some([0.0, 0.0, 0.0]));
    assert_eq!(reopened.redo().unwrap().translation, Some([1.0, 0.0, 0.0]));
    assert_eq!(reopened.redo().unwrap().translation, Some([2.0, 0.0, 0.0]));
    assert!(!reopened.can_redo());
    reopened.close().unwrap();
    remove_scratch_root(&root);
}

/// FA-24 (the audit's reproduced defect), the base-shape RED:
/// saving the UNCHANGED document appends a real revision every
/// time — 129 such saves consume the recovery walk's whole
/// content allowance, so undo after reopen offers nothing (the
/// base behavior this test pins the DEPARTURE from: 129
/// Accepted head-advances, undo depth 0 after reopen). The
/// ruled contract: the unchanged save is an honest no-op at the
/// writable service boundary — the receipt mirroring
/// `apply_edit`'s no-op (`changed: false`, `durability: None`),
/// appending nothing, leaving the head identity and byte
/// content untouched, and keeping the walk's allowance
/// available for real edits. The write gate still precedes the
/// no-op (a stale or uncertain append refuses first — the
/// durability battery's own witnesses), and the first v1→v2
/// upgrade is NEVER suppressed (a migrated head's first save is
/// a real revision).
#[test]
fn repeated_saves_of_an_unchanged_document_append_nothing() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let id = service.object().id;
    // One meaningful edit — the real revision the history should
    // retain.
    service
        .apply_edit(EditOp::MoveObject {
            id,
            translation: [1.0, 0.0, 0.0],
        })
        .unwrap();
    service.close().unwrap();
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    let head = audit.head().unwrap();
    drop(audit);

    // 129 identical saves — the count that consumed the walk's
    // entire content allowance at the base tree. Each is the
    // honest no-op: no revision, no durability claim.
    let mut service = ProjectService::open(&dir).unwrap();
    let identical = service.document().clone();
    for _ in 0..129 {
        let outcome = service.save_document(&identical).unwrap();
        assert!(!outcome.changed, "the unchanged save is a no-op");
        assert_eq!(
            outcome.durability, None,
            "no durability claim without a durable event"
        );
    }
    // The head identity is unchanged — and because the revision
    // identity is the content hash over the stored bytes, an
    // unchanged head is unchanged BYTE CONTENT.
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(
        audit.head().unwrap(),
        head,
        "129 unchanged saves appended nothing"
    );
    drop(audit);
    assert_eq!(
        service.load_document().unwrap(),
        identical,
        "the stored value is the saved value"
    );
    assert!(!service.recovery_required());
    service.close().unwrap();

    // Undo after reopen still reaches the real edit — at the
    // base tree the identical revisions consumed the walk's
    // whole allowance and the recovered depth was 0. Ordinary
    // undo/redo work after the no-ops. (The undo surface is the
    // presentation composition's; the headless build carries
    // the same journal, witnessed by the history batteries.)
    #[cfg(feature = "presentation")]
    {
        // The born translation (the state before the edit) is
        // this block's witness — the binding lives with it so
        // the headless composition compiles clean.
        let born = [0.0f32, 0.0, 0.0];
        let mut reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened.undo_depth(),
            1,
            "the real edit is the recoverable history"
        );
        let undone = reopened.undo().unwrap();
        assert!(undone.applied);
        assert_eq!(undone.translation, Some(born));
        assert_eq!(reopened.object().translation, born);
        let redone = reopened.redo().unwrap();
        assert_eq!(redone.translation, Some([1.0, 0.0, 0.0]));
        assert_eq!(reopened.object().translation, [1.0, 0.0, 0.0]);
        reopened.close().unwrap();
    }

    // Edit-away-and-back, a repeated explicit Save of the
    // returned value, and a real content change after a no-op:
    // every real change appends exactly once, every unchanged
    // save appends nothing, and the history reflects the real
    // edits only.
    let mut service = ProjectService::open(&dir).unwrap();
    let id = service.object().id;
    service
        .apply_edit(EditOp::MoveObject {
            id,
            translation: [2.0, 0.0, 0.0],
        })
        .unwrap();
    let away = service.document().clone();
    let repeated = service.save_document(&away).unwrap();
    assert!(!repeated.changed);
    assert_eq!(repeated.durability, None);
    service
        .apply_edit(EditOp::MoveObject {
            id,
            translation: [1.0, 0.0, 0.0],
        })
        .unwrap();
    let back = service.document().clone();
    for _ in 0..3 {
        let again = service.save_document(&back).unwrap();
        assert!(!again.changed);
    }
    // The real change after a no-op is a real revision.
    service
        .apply_edit(EditOp::MoveObject {
            id,
            translation: [3.0, 0.0, 0.0],
        })
        .unwrap();
    let real = service.save_document(&service.document().clone()).unwrap();
    assert!(!real.changed, "apply_edit already journaled the value");
    assert_eq!(real.durability, None);
    service
        .apply_edit(EditOp::MoveObject {
            id,
            translation: [4.0, 0.0, 0.0],
        })
        .unwrap();
    let next_real = service.save_document(&service.document().clone()).unwrap();
    assert!(!next_real.changed);
    service.close().unwrap();

    let reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(reopened.object().translation, [4.0, 0.0, 0.0]);
    // The journal holds exactly the real transitions — the five
    // authored edits (born→1, 1→2, 2→1, 1→3, 3→4) plus the
    // undo/redo pair's own journaled revisions (1→0, 0→1: the
    // journal IS the history) — seven transitions, not one per
    // no-op (the depth surface is the presentation
    // composition's).
    #[cfg(feature = "presentation")]
    assert_eq!(reopened.undo_depth(), 7, "only real edits are history");
    reopened.close().unwrap();
    remove_scratch_root(&root);
}

/// FA-24 (b) on the REAL edit paths (the review's blocker 1,
/// reproduced): the equality no-op in `apply_edit_inner` fired
/// on translation equality ALONE, so on a v1 head a same-value
/// edit through `move_object` (the CLI's route) or the hub's
/// save gesture (`save_working_transform`) appended nothing —
/// the v1→v2 upgrade never landed. The no-op now requires the
/// head to already store the document: on a v1 head the
/// equal-value edit appends the REQUIRED upgrade revision (the
/// head content becomes the v2 form), and only the saves after
/// it are no-ops.
#[test]
fn the_first_v1_upgrade_lands_through_the_edit_paths() {
    let root = scratch_root();
    // The CLI's route: move_object to the SAME translation.
    let dir = root.join("cli-route");
    create_v1_project(&dir, &[[1.25, 0.0, -1.5]]);
    let mut service = ProjectService::open(&dir).unwrap();
    let id = service.object().id;
    let migrated = service.document().clone();

    // Before: the head content is the v1 form.
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    let v1_head = audit.head().unwrap();
    let v1_bytes = scene_content_bytes(&mut audit);
    drop(audit);
    assert_ne!(v1_bytes, migrated.encode());

    // The same-value move: the upgrade revision lands.
    service.move_object(id, [1.25, 0.0, -1.5]).unwrap();
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_ne!(
        audit.head().unwrap(),
        v1_head,
        "the equal-value edit on a v1 head appended the upgrade revision"
    );
    assert_eq!(
        scene_content_bytes(&mut audit),
        migrated.encode(),
        "the head content is now the v2 form"
    );
    drop(audit);
    // And the head now stores the value: the identical move is
    // the honest no-op (the head identity stands).
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    let upgraded_head = audit.head().unwrap();
    drop(audit);
    service.move_object(id, [1.25, 0.0, -1.5]).unwrap();
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(
        audit.head().unwrap(),
        upgraded_head,
        "the identical move after the upgrade appends nothing"
    );
    drop(audit);
    // History consistency (the re-review's phantom-step blocker):
    // the upgrade is a real revision but minted NO undo pair
    // (the translation did not change) — the in-session depth is
    // exactly the one real move, and the reopened walk agrees.
    #[cfg(feature = "presentation")]
    assert_eq!(
        service.undo_depth(),
        1,
        "no phantom pair for the equal-value upgrade: the one real move is the history"
    );
    service.close().unwrap();
    #[cfg(feature = "presentation")]
    {
        let mut reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened.undo_depth(),
            1,
            "the reopened walk offers the same depth the session did"
        );
        // The undo serves the REAL move honestly — never a
        // before==after phantom step.
        let undone = reopened.undo().unwrap();
        assert!(undone.applied);
        assert_eq!(
            undone.translation,
            Some([0.0, 0.0, 0.0]),
            "the real move's before-value, not a phantom no-op"
        );
        assert!(matches!(
            undone.durability,
            Some(AppendOutcome::Accepted { .. })
        ));
        reopened.close().unwrap();
    }

    // The hub's save gesture (the presentation route): the same
    // v1 shape through save_working_transform.
    #[cfg(feature = "presentation")]
    {
        let dir = root.join("hub-route");
        create_v1_project(&dir, &[[1.25, 0.0, -1.5]]);
        let mut service = ProjectService::open(&dir).unwrap();
        let id = service.object().id;
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        let v1_head = audit.head().unwrap();
        drop(audit);
        let durability = service
            .save_working_transform(id, [1.25, 0.0, -1.5], [0.0; 3], [1.0; 3])
            .unwrap();
        assert!(
            matches!(durability, Some(AppendOutcome::Accepted { .. })),
            "the hub's unchanged save on a v1 head carries the upgrade's durability: {durability:?}"
        );
        let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
        assert_ne!(audit.head().unwrap(), v1_head);
        drop(audit);
        // The stored value now no-ops the gesture.
        assert_eq!(
            service
                .save_working_transform(id, [1.25, 0.0, -1.5], [0.0; 3], [1.0; 3])
                .unwrap(),
            None,
            "the hub's unchanged save after the upgrade appends nothing"
        );
        assert_eq!(
            service.undo_depth(),
            1,
            "the upgrade through the gesture mints no phantom pair either"
        );
        service.close().unwrap();
    }
    remove_scratch_root(&root);
}

/// FA-24 (b), the direct-save leg's twin through the edit door
/// (kept from the original corpus): the scaffold-era project's
/// first scene event through apply_edit is real too.
#[test]
fn a_scaffold_era_projects_first_edit_is_a_real_revision() {
    let root = scratch_root();
    let dir = root.join("project");
    ProjectRuntime::create(&dir).unwrap().close().unwrap();
    let mut service = ProjectService::open(&dir).unwrap();
    let id = service.object().id;
    let born = service.object().translation;

    // The equal-value edit on an unfounded chain: the first
    // durable scene event, a real revision.
    let edited = service
        .apply_edit(EditOp::MoveObject {
            id,
            translation: born,
        })
        .unwrap();
    assert!(edited.changed, "the first durable scene event is real");
    assert!(matches!(
        edited.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    // And now the head stores the value: the identical edit is
    // the honest no-op.
    let repeated = service
        .apply_edit(EditOp::MoveObject {
            id,
            translation: born,
        })
        .unwrap();
    assert!(!repeated.changed);
    assert_eq!(repeated.durability, None);
    // History consistency (the re-review's phantom-step blocker):
    // the first event minted NO undo pair (the translation did
    // not change) — the depth is zero in-session, zero after
    // reopen, and a REAL move then mints exactly one pair that
    // undo serves honestly.
    #[cfg(feature = "presentation")]
    assert_eq!(
        service.undo_depth(),
        0,
        "no phantom pair for the equal-value first event"
    );
    service
        .apply_edit(EditOp::MoveObject {
            id,
            translation: [9.0, 0.0, 0.0],
        })
        .unwrap();
    #[cfg(feature = "presentation")]
    assert_eq!(service.undo_depth(), 1, "the real move mints its one pair");
    service.close().unwrap();
    #[cfg(feature = "presentation")]
    {
        let mut reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(reopened.undo_depth(), 1, "the reopened walk agrees");
        let undone = reopened.undo().unwrap();
        assert_eq!(
            undone.translation,
            Some(born),
            "the real move's before-value"
        );
        reopened.close().unwrap();
    }
    remove_scratch_root(&root);
}

/// FA-24 (b), the upgrade leg: the first v1→v2 upgrade is NEVER
/// suppressed. A migrated head does not store the document's
/// bytes (the head content is the v1 form), so the unchanged
/// migrated document's first save is the REQUIRED upgrade — a
/// real revision carrying the v2 form — and only the saves
/// after it are no-ops.
#[test]
fn the_first_v1_upgrade_save_is_a_real_revision_never_a_no_op() {
    let root = scratch_root();
    let dir = root.join("project");
    create_v1_project(&dir, &[[1.25, 0.0, -1.5]]);
    let mut service = ProjectService::open(&dir).unwrap();
    let migrated = service.document().clone();
    assert_eq!(migrated.next_id(), 2);

    // The required first upgrade: a real revision.
    let first = service.save_document(&migrated).unwrap();
    assert!(first.changed, "the v1→v2 upgrade is a real revision");
    assert!(matches!(
        first.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    // The stored head now carries the v2 form: the revision's
    // content bytes are exactly the migrated document's encode.
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    let head = audit.head().unwrap().unwrap();
    let record = audit.read_record(&head).unwrap();
    let [content] = record.content_refs.as_slice() else {
        panic!("one content object per revision");
    };
    assert_eq!(
        audit.read_object(content).unwrap(),
        migrated.encode(),
        "the upgrade revision stores the v2 form"
    );
    drop(audit);

    // And now the head stores the value: the identical save is
    // the honest no-op.
    let repeated = service.save_document(&migrated).unwrap();
    assert!(!repeated.changed);
    assert_eq!(repeated.durability, None);
    service.close().unwrap();

    // The reopened project holds the v2 head with the same
    // authored value, and the walk's history is the real
    // transitions only.
    let reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(reopened.document(), &migrated);
    assert_eq!(reopened.object().translation, [1.25, 0.0, -1.5]);
    #[cfg(feature = "presentation")]
    assert_eq!(
        reopened.undo_depth(),
        1,
        "the v1→v2 upgrade pair is translation-unchanged (skipped); the one real move recovers"
    );
    reopened.close().unwrap();
    remove_scratch_root(&root);
}

/// FA-24 (b), the unfounded leg: a scaffold-era project (a
/// founded campaign with NO scene-family revision) owes its
/// first durable scene event — the recovery default's first
/// save is a real revision, never a no-op, mirroring
/// [`ProjectService::create`]'s deliberate first append.
#[test]
fn a_scaffold_era_projects_first_scene_save_is_a_real_revision() {
    let root = scratch_root();
    let dir = root.join("project");
    ProjectRuntime::create(&dir).unwrap().close().unwrap();
    let mut service = ProjectService::open(&dir).unwrap();
    let document = service.document().clone();
    assert_eq!(
        document,
        SceneDocument::from_v1_object(&SceneObject::default()).unwrap()
    );

    let first = service.save_document(&document).unwrap();
    assert!(first.changed, "the first durable scene event is real");
    assert!(matches!(
        first.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    let second = service.save_document(&document).unwrap();
    assert!(!second.changed, "the stored value now no-ops");
    assert_eq!(second.durability, None);
    service.close().unwrap();

    let reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(reopened.document(), &document);
    reopened.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (P2-2, the external review's finding): the empty
/// scene is EXPLICIT at every door that consumes the D2
/// single-object compatibility view. Deletion-to-empty is
/// OD-1's owner-ruled product state (a real count-0 revision on
/// the journal), and the boundary must not alias it onto the
/// born default: `object()`'s stand-in is the documented
/// read-only D2 presentation shape (D3's stable selection
/// replaces it), while every WRITE door refuses on the empty
/// document BY NAME — the edit channel names the missing id,
/// the raw save refuses the structural change, and the asset
/// attach names the empty scene itself (never the fabricated
/// stand-in's unknown-id confusion the base tree produced).
/// No door fabricates data: nothing an emptied scene presents
/// ever reaches the journal.
#[test]
fn the_empty_scene_is_explicit_at_every_door() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let born = service.object().clone();

    // Deletion-to-empty: OD-1's product state, a real revision.
    service.remove_object(1).unwrap();
    assert!(service.document().objects().is_empty());
    service.close().unwrap();
    let mut reopened = ProjectService::open(&dir).unwrap();
    assert!(
        reopened.document().objects().is_empty(),
        "the count-0 revision reopens as the empty scene"
    );

    // The D2 compatibility view's DOCUMENTED shape: the born
    // default stands in for the empty scene (read-only; the
    // v1-unfounded-chain presentation precedent) — pinned here
    // as the contract D3's stable-selection rework replaces.
    assert_eq!(reopened.object(), &born);
    // The document's own collection views carry the explicit
    // truth.
    assert!(reopened.objects().is_empty());
    assert!(reopened.object_with(1).is_none());
    assert!(reopened.asset_references().is_empty());

    // THE EDIT DOOR names the missing object.
    let edit = reopened
        .apply_edit(EditOp::MoveObject {
            id: 1,
            translation: [1.0, 0.0, 0.0],
        })
        .unwrap_err();
    assert_eq!(
        edit,
        ServiceError::Refusal("the scene has no object with ID 1".to_owned())
    );
    // THE RAW-SAVE DOOR refuses the structural change.
    let mut phantom = born.clone();
    phantom.translation = [9.0, 0.0, 0.0];
    let one_object = SceneDocument::from_v1_object(&phantom).unwrap();
    let structural = reopened.save_document(&one_object).unwrap_err();
    assert_eq!(
        structural,
        ServiceError::Refusal(
            "the authored scene save changes the document structure outside the \
             service's edit operations"
                .to_owned()
        )
    );
    // THE ASSET-ATTACH DOOR names the empty scene itself — at
    // the base tree it cloned the compatibility stand-in and
    // refused with the fabricated object's unknown-id (the
    // review's indistinguishability: the emptied scene read as
    // a born crate that then was not there).
    let bytes = admitted_asset("postrust/test-asset/1", b"mesh-bytes");
    let reference = reopened
        .register_asset(AssetKind::StaticMesh, bytes)
        .unwrap()
        .reference;
    let attach = reopened.attach_asset(1, reference).unwrap_err();
    assert_eq!(
        attach,
        ServiceError::Refusal(
            "the empty scene holds no object to reference assets on — create an \
             object first"
                .to_owned()
        )
    );

    // Nothing was fabricated: the head still stores the empty
    // document after the refusal storm.
    reopened.close().unwrap();
    let rechecked = ProjectService::open(&dir).unwrap();
    assert!(rechecked.document().objects().is_empty());
    rechecked.close().unwrap();
    remove_scratch_root(&root);
}

/// D2 (e), the direct-save half: an accepted raw document save
/// is immediately undoable in the same session. The journal is
/// the one history; the in-session stack must not disagree with
/// what a reopen would recover.
#[cfg(feature = "presentation")]
#[test]
fn an_accepted_direct_save_is_undoable_in_the_same_session() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let born = service.document().clone();
    let mut edited_object = service.object().clone();
    edited_object.translation = [4.0, 0.5, -2.0];
    let edited = born.with_object(edited_object).unwrap();

    let outcome = service.save_document(&edited).unwrap();
    assert!(outcome.changed);
    assert!(matches!(
        outcome.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    assert_eq!(service.in_session_undo_depth(), 1);
    let undone = service.undo().unwrap();
    assert!(undone.applied);
    assert_eq!(undone.translation, Some(born.objects()[0].translation));
    assert_eq!(service.document(), &born);
    let redone = service.redo().unwrap();
    assert!(redone.applied);
    assert_eq!(redone.translation, Some([4.0, 0.5, -2.0]));
    assert_eq!(service.document(), &edited);
    service.close().unwrap();
    remove_scratch_root(&root);
}

/// D3 (plan §2 item 6, the structural core): the object
/// lifecycle through the service's validated structural
/// operations — create two, delete either, delete to empty,
/// create again — with strictly ordered IDs minted from the
/// persisted watermark (never reused across delete and
/// create-again), selection by ID stable across reorder, delete,
/// and reopen, the undo-of-a-removal-after-a-later-allocation
/// (the restored object keeps its ORIGINAL id while the
/// watermark has moved past ids minted in between — the
/// never-reuse guarantee), and save/reopen equality at every
/// checkpoint.
#[test]
fn structural_operations_create_remove_restore_and_reopen() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    assert_eq!(service.object().id, 1, "the born crate");

    // Create two more: ids strictly ordered from the watermark.
    let second = service
        .create_object("Pallet".to_owned(), [1.0, 0.0, 0.0])
        .unwrap();
    let third = service
        .create_object("Lamp".to_owned(), [2.0, 0.0, 0.0])
        .unwrap();
    assert_eq!((second, third), (2, 3));
    assert_eq!(service.document().next_id(), 4);
    assert_eq!(
        service
            .objects()
            .iter()
            .map(|object| object.id)
            .collect::<Vec<_>>(),
        vec![1, 2, 3],
        "the collection is strictly ordered"
    );
    // Select by ID.
    assert_eq!(service.object_with(2).unwrap().name, "Pallet");
    assert!(service.object_with(9).is_none());
    // Save/reopen equality at the populated checkpoint.
    service.close().unwrap();
    let mut reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(reopened.objects().len(), 3);
    assert_eq!(
        reopened.object_with(third).unwrap().translation,
        [2.0, 0.0, 0.0]
    );
    assert_eq!(reopened.document().next_id(), 4);

    // Delete either: the removed value returns (the restore
    // primitive's input), the watermark holds.
    let removed = reopened.remove_object(second).unwrap();
    assert_eq!(removed.id, 2);
    assert_eq!(removed.name, "Pallet");
    assert!(reopened.object_with(second).is_none());
    assert_eq!(
        reopened.document().next_id(),
        4,
        "removal never lowers the watermark"
    );
    // Delete to empty: the OD-1 product state, round-tripping.
    reopened.remove_object(1).unwrap();
    reopened.remove_object(third).unwrap();
    assert!(reopened.objects().is_empty());
    assert_eq!(reopened.document().next_id(), 4);
    reopened.close().unwrap();
    let mut reopened = ProjectService::open(&dir).unwrap();
    assert!(reopened.objects().is_empty());
    assert_eq!(
        reopened.document().next_id(),
        4,
        "the empty state reopens with the watermark"
    );

    // Create again: a FRESH id (never-reuse across the emptying).
    let fresh = reopened
        .create_object("Sign".to_owned(), [3.0, 0.0, 0.0])
        .unwrap();
    assert_eq!(fresh, 4);
    assert_eq!(reopened.document().next_id(), 5);
    reopened.close().unwrap();

    // The undo of a removal after a later allocation: restore
    // the removed object at its ORIGINAL id while the watermark
    // has moved past every id minted in between — no collision,
    // the same value, a real revision.
    let mut service = ProjectService::open(&dir).unwrap();
    service.restore_object(removed).unwrap();
    assert_eq!(service.object_with(2).unwrap().name, "Pallet");
    assert_eq!(
        service.object_with(2).unwrap().translation,
        [1.0, 0.0, 0.0],
        "the restored value is the recorded one"
    );
    assert_eq!(service.object_with(fresh).unwrap().name, "Sign");
    assert_eq!(
        service
            .objects()
            .iter()
            .map(|object| object.id)
            .collect::<Vec<_>>(),
        vec![2, 4],
        "the restored id sits at its canonical position beside the later id"
    );
    assert_eq!(service.document().next_id(), 5);
    service.close().unwrap();
    let reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(
        reopened
            .objects()
            .iter()
            .map(|object| object.id)
            .collect::<Vec<_>>(),
        vec![2, 4],
        "the restoration survives the reopen"
    );
    assert_eq!(
        reopened.object_with(2).unwrap().translation,
        [1.0, 0.0, 0.0]
    );
    reopened.close().unwrap();
    remove_scratch_root(&root);
}

/// D3: the structural refusals are typed and append nothing —
/// an unknown removal, a restore of a held id, a restore of an
/// unminted id (at or above the watermark — that is
/// create_object's), and FA-05's admission rules through the
/// structural operations themselves.
#[test]
fn structural_refusals_are_typed_and_append_nothing() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    service
        .create_object("Pallet".to_owned(), [1.0, 0.0, 0.0])
        .unwrap();
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    let head = audit.head().unwrap();
    drop(audit);

    let unknown = service.remove_object(9).unwrap_err();
    assert_eq!(
        unknown,
        ServiceError::Refusal("the scene has no object with ID 9".to_owned())
    );
    let held = service
        .restore_object(SceneObject {
            id: 1,
            name: "Imposter".to_owned(),
            translation: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0, 1.0, 1.0],
            parent: None,
            assets: Vec::new(),
            definition: None,
        })
        .unwrap_err()
        .to_string();
    assert!(
        held.contains("duplicate identity"),
        "a held id refuses the restore: {held}"
    );
    let unminted = service
        .restore_object(SceneObject {
            id: 7,
            name: "Never Minted".to_owned(),
            translation: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0, 1.0, 1.0],
            parent: None,
            assets: Vec::new(),
            definition: None,
        })
        .unwrap_err()
        .to_string();
    assert!(
        unminted.contains("id-above-watermark"),
        "an unminted id refuses the restore: {unminted}"
    );
    let blank = service
        .create_object("   ".to_owned(), [0.0; 3])
        .unwrap_err()
        .to_string();
    assert!(blank.contains("invalid-object"), "{blank}");
    let non_finite = service
        .create_object("NaN".to_owned(), [f32::NAN, 0.0, 0.0])
        .unwrap_err()
        .to_string();
    assert!(non_finite.contains("invalid-object"), "{non_finite}");

    assert_eq!(service.objects().len(), 2, "the refusals mutated nothing");
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(audit.head().unwrap(), head, "the refusals appended nothing");
    drop(audit);
    service.close().unwrap();
    remove_scratch_root(&root);
}

/// D3: a stale structural edit refuses. A foreign writer commits
/// between the service's advisory parent read and its CAS
/// append; the structural candidate is not installed, and the
/// write channel closes until reopen (the existing durability
/// law, holding for the structural door exactly as it holds for
/// the edit door).
#[test]
fn a_stale_structural_edit_refuses() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    // The structural successor a create would append, raced by
    // a foreign write through the battery's CAS-window seam.
    let mut successor = service.document().clone();
    successor
        .create("Raced".to_owned(), [1.0, 0.0, 0.0])
        .unwrap();
    let foreign_dir = dir.clone();
    let foreign_write = successor.clone();
    let outcome = service
        .append_document_for_test(&successor, None, || {
            let mut foreign = SqliteMedium::open_existing(foreign_dir.join("store.db"))
                .map_err(|error| error.to_string())?;
            match scene::save_document(&mut foreign, &foreign_write, 0)? {
                AppendOutcome::Accepted { .. } => Ok(()),
                other => Err(format!("the foreign write was not accepted: {other:?}")),
            }
        })
        .unwrap();
    assert!(matches!(outcome, AppendOutcome::RejectedStaleParent { .. }));
    // The stale outcome closes the structural door too: the
    // next create refuses with the durability refusal, never a
    // write derived from the now-untrusted value.
    assert!(matches!(
        service.create_object("After The Race".to_owned(), [2.0, 0.0, 0.0]),
        Err(ServiceError::Durability(
            AppendOutcome::RejectedStaleParent { .. }
        ))
    ));
    service.close().unwrap();
    // Reopen reconciles: the foreign revision is the head.
    let reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(reopened.objects().len(), 2);
    assert_eq!(reopened.object_with(2).unwrap().name, "Raced");
    reopened.close().unwrap();
    remove_scratch_root(&root);
}

/// D3 + P0-EDITOR-2, the walk-boundary witness: a structural
/// revision is a revision boundary for the TRANSLATION history —
/// the recovery walk pairs an object only with ITSELF, so a
/// removal that changes which object the walk's first-object
/// projection names mints no PHANTOM translation step for an
/// object that never moved (the whole-document walk recovers the
/// create and the removal as their OWN structural ops instead —
/// the surviving object's translation never enters the history).
#[cfg(feature = "presentation")]
#[test]
fn a_structural_boundary_mints_no_phantom_translation_step() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    // The born crate at the origin; a second object elsewhere.
    service
        .create_object("Pallet".to_owned(), [5.0, 0.0, 0.0])
        .unwrap();
    // Remove the FIRST object: the walk's projection now names
    // the second object — which never moved.
    service.remove_object(1).unwrap();
    service.close().unwrap();
    let mut reopened = ProjectService::open(&dir).unwrap();
    let mut structural = 0;
    while reopened.can_undo() {
        let step = reopened.undo().unwrap();
        assert!(step.applied);
        assert!(
            step.translation.is_none(),
            "no translation step spans the structural boundary: the surviving \
             object never moved"
        );
        assert!(
            step.rotation.is_none() && step.scale.is_none(),
            "no transform step spans the structural boundary"
        );
        structural += 1;
    }
    assert_eq!(
        structural, 2,
        "the create and the removal each recovered as their OWN structural op"
    );
    // The drained walk's end state (the LIFO walk restored the
    // removal's inverse, then undid the create): the first object
    // is back at its recorded value, and the pallet's create is
    // undone — the object it minted is gone.
    assert!(
        reopened.object_with(2).is_none(),
        "the create's undo removed the pallet (the structural walk's own end state)"
    );
    assert_eq!(
        reopened.object_with(1).unwrap().translation,
        [0.0, 0.0, 0.0],
        "the removal's inverse restored the first object at its recorded value"
    );
    reopened.close().unwrap();
    remove_scratch_root(&root);
}

/// The schema ladder, step 1 (the definition lifecycle through
/// the service's validated structural operations): register
/// real art, create two definitions sharing it, instantiate
/// objects onto them, save/reopen equality at every checkpoint
/// (the document value AND the head's content bytes —
/// byte-identical), remove-while-instantiated refuses (detach
/// first), delete-to-empty keeps the ADVANCED definition
/// watermark through the round trip (the count-0 section),
/// create-again mints a fresh id, and the restore of a removal
/// after a later allocation reoccupies its ORIGINAL id (the
/// never-reuse guarantee, mirrored).
#[test]
fn definitions_create_remove_restore_and_reopen() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    // Real art: two admitted assets, one shared by both
    // definitions (the joint-acceptance shape, one level up).
    let shared = service
        .register_asset(
            AssetKind::StaticMesh,
            admitted_asset("postrust/ladder-shared/1", b"ladder-shared-art"),
        )
        .unwrap()
        .reference;
    let distinct = service
        .register_asset(
            AssetKind::StaticMesh,
            admitted_asset("postrust/ladder-distinct/1", b"ladder-distinct-art"),
        )
        .unwrap()
        .reference;
    let second = service
        .create_object("Pallet".to_owned(), [1.0, 0.0, 0.0])
        .unwrap();
    // Create two definitions: ids strictly ordered from the
    // definition watermark.
    let first_definition = service
        .create_definition("Crate Kit".to_owned(), vec![shared, distinct])
        .unwrap();
    let second_definition = service
        .create_definition("Pallet Kit".to_owned(), vec![shared])
        .unwrap();
    assert_eq!((first_definition, second_definition), (1, 2));
    assert_eq!(service.document().next_definition_id(), 3);
    assert_eq!(
        service
            .document()
            .definitions()
            .iter()
            .map(|definition| definition.id)
            .collect::<Vec<_>>(),
        vec![1, 2],
        "the collection is strictly ordered"
    );
    // Select by ID.
    assert_eq!(
        service.definition_with(first_definition).unwrap().name,
        "Crate Kit"
    );
    assert!(service.definition_with(9).is_none());
    // Instantiate: both objects onto the first definition.
    service
        .set_object_definition(1, Some(first_definition))
        .unwrap();
    let instantiated = service
        .set_object_definition(second, Some(first_definition))
        .unwrap();
    assert!(instantiated.changed);
    assert_eq!(service.object_with(1).unwrap().definition, Some(1));
    assert_eq!(service.object_with(second).unwrap().definition, Some(1));
    // The derived table counts the definitions' art beside the
    // objects' own (none carried directly): the shared identity
    // appears ONCE — the deduped union.
    let mut expected_table = vec![shared, distinct];
    expected_table.sort_by_key(|reference| reference.hash);
    assert_eq!(service.document().asset_table(), expected_table);
    // Save/reopen equality at the populated checkpoint — the
    // document value AND the head's exact content bytes.
    let populated = service.document().clone();
    service.close().unwrap();
    let mut reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(reopened.document(), &populated);
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(
        scene_content_bytes(&mut audit),
        populated.encode(),
        "the head content is exactly the document's bytes"
    );
    drop(audit);
    assert_eq!(reopened.document().next_definition_id(), 3);

    // Remove-while-instantiated refuses (the one rule, the
    // service's own message), appending nothing.
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    let head = audit.head().unwrap();
    drop(audit);
    let in_use = reopened.remove_definition(first_definition).unwrap_err();
    assert_eq!(
        in_use,
        ServiceError::Refusal(format!(
            "the definition {first_definition} is referenced by an object (detach the \
             instances first)"
        ))
    );
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(audit.head().unwrap(), head, "the refusal appended nothing");
    drop(audit);
    // Detach, then remove: the value returns (the restore
    // primitive's input), the watermark holds.
    reopened.set_object_definition(1, None).unwrap();
    reopened.set_object_definition(second, None).unwrap();
    let removed = reopened.remove_definition(first_definition).unwrap();
    assert_eq!(removed.id, 1);
    assert_eq!(removed.name, "Crate Kit");
    assert_eq!(removed.assets.len(), 2);
    assert!(reopened.definition_with(1).is_none());
    assert_eq!(
        reopened.document().next_definition_id(),
        3,
        "removal never lowers the watermark"
    );
    // Delete to empty: the count-0 section state, round-tripping.
    reopened.remove_definition(second_definition).unwrap();
    assert!(reopened.document().definitions().is_empty());
    assert_eq!(reopened.document().next_definition_id(), 3);
    reopened.close().unwrap();
    let mut reopened = ProjectService::open(&dir).unwrap();
    assert!(reopened.document().definitions().is_empty());
    assert_eq!(
        reopened.document().next_definition_id(),
        3,
        "the empty state reopens with the watermark"
    );
    // Create again: a FRESH id (never-reuse across the emptying).
    let fresh = reopened
        .create_definition("Sign Kit".to_owned(), vec![shared])
        .unwrap();
    assert_eq!(fresh, 3);
    assert_eq!(reopened.document().next_definition_id(), 4);
    reopened.close().unwrap();

    // The undo of a definition removal after a later allocation:
    // restore at its ORIGINAL id while the watermark has moved
    // past every id minted in between — no collision, the same
    // value, a real revision.
    let mut service = ProjectService::open(&dir).unwrap();
    service.restore_definition(removed.clone()).unwrap();
    assert_eq!(
        service.definition_with(first_definition).unwrap().name,
        "Crate Kit"
    );
    assert_eq!(
        service
            .document()
            .definitions()
            .iter()
            .map(|definition| definition.id)
            .collect::<Vec<_>>(),
        vec![1, 3],
        "the restored id sits at its canonical position beside the later id"
    );
    assert_eq!(service.document().next_definition_id(), 4);
    service.close().unwrap();
    let reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(
        reopened
            .document()
            .definitions()
            .iter()
            .map(|definition| definition.id)
            .collect::<Vec<_>>(),
        vec![1, 3],
        "the restoration survives the reopen"
    );
    assert_eq!(
        reopened.definition_with(first_definition).unwrap().assets,
        removed.assets,
        "the restored value is the recorded one"
    );
    reopened.close().unwrap();
    remove_scratch_root(&root);
}

/// The schema ladder, step 1 (the typed refusals, appending
/// nothing): an unknown removal, a restore of a held id, a
/// restore of an unminted id, the admission rules through the
/// structural operations themselves (blank name, empty and
/// noncanonical reference sets), and the write gate — a
/// durability-closed service refuses the definition door too
/// (the same door every structural edit takes).
#[test]
fn definition_refusals_are_typed_and_append_nothing() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let reference = service
        .register_asset(
            AssetKind::StaticMesh,
            admitted_asset("postrust/ladder-refusal/1", b"ladder-refusal-art"),
        )
        .unwrap()
        .reference;
    service
        .create_definition("Held".to_owned(), vec![reference])
        .unwrap();
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    let head = audit.head().unwrap();
    drop(audit);

    let unknown = service.remove_definition(9).unwrap_err();
    assert_eq!(
        unknown,
        ServiceError::Refusal("the scene has no definition with ID 9".to_owned())
    );
    let held = service
        .restore_definition(SceneDefinition {
            id: 1,
            name: "Imposter".to_owned(),
            assets: vec![reference],
        })
        .unwrap_err()
        .to_string();
    assert!(
        held.contains("duplicate identity"),
        "a held id refuses the restore: {held}"
    );
    let unminted = service
        .restore_definition(SceneDefinition {
            id: 7,
            name: "Never Minted".to_owned(),
            assets: vec![reference],
        })
        .unwrap_err()
        .to_string();
    assert!(
        unminted.contains("definition-id-above-watermark"),
        "an unminted id refuses the restore: {unminted}"
    );
    let blank = service
        .create_definition("   ".to_owned(), vec![reference])
        .unwrap_err()
        .to_string();
    assert!(blank.contains("invalid-definition"), "{blank}");
    let empty = service
        .create_definition("Empty".to_owned(), Vec::new())
        .unwrap_err()
        .to_string();
    assert!(empty.contains("empty-asset-section"), "{empty}");
    let noncanonical = service
        .create_definition("Backwards".to_owned(), vec![reference, reference])
        .unwrap_err()
        .to_string();
    assert!(noncanonical.contains("duplicate"), "{noncanonical}");

    assert_eq!(
        service.document().definitions().len(),
        1,
        "the refusals mutated nothing"
    );
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(audit.head().unwrap(), head, "the refusals appended nothing");
    drop(audit);

    // The write gate: after a non-accepted outcome the
    // definition door closes exactly like the edit door — no
    // definition write is derived from the untrusted value.
    let stale = AppendOutcome::RejectedStaleParent {
        observed: Some(engine_persist::hash::hash_object(b"foreign winner")),
    };
    let current = service.document().clone();
    service.absorb_outcome(&current, &stale);
    assert!(matches!(
        service.create_definition("After The Refusal".to_owned(), vec![reference]),
        Err(ServiceError::Durability(
            AppendOutcome::RejectedStaleParent { .. }
        ))
    ));
    drop(service);
    // Reopen reconciles: the definition survives, the head
    // stands where the accepted appends left it.
    let reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(reopened.document().definitions().len(), 1);
    reopened.close().unwrap();
    remove_scratch_root(&root);
}

/// The schema ladder, step 1 (the instance-reference edit
/// seam): the FA-24 no-op law carries — setting the reference
/// to the value the head already stores appends nothing
/// (`changed: false`), the same edit on a v1 head is the
/// REQUIRED first v1→v2 upgrade (a real revision, never
/// suppressed), an unknown definition refuses typed (the one
/// admission rule), and the change records no translation undo
/// pair (the M5 asset-only transition's own recorded choice —
/// the walk's pair-diff skips it, and a definition-only
/// structural revision is not a translation step either).
#[test]
fn instance_reference_edits_follow_the_no_op_law_and_leave_history_honest() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let reference = service
        .register_asset(
            AssetKind::StaticMesh,
            admitted_asset("postrust/ladder-instance/1", b"ladder-instance-art"),
        )
        .unwrap()
        .reference;
    let definition = service
        .create_definition("Crate Kit".to_owned(), vec![reference])
        .unwrap();
    let id = service.object().id;

    // An unknown definition refuses typed through the service
    // seam (the decoder's own rule, mapped).
    let dangling = service.set_object_definition(id, Some(9)).unwrap_err();
    assert!(
        dangling.to_string().contains("unknown-definition"),
        "the refusal is the decoder's own typed error: {dangling}"
    );
    // The real instantiation: a real revision.
    let instantiated = service.set_object_definition(id, Some(definition)).unwrap();
    assert!(instantiated.changed);
    assert!(matches!(
        instantiated.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    assert_eq!(
        service.object_with(id).unwrap().definition,
        Some(definition)
    );
    // The no-op: setting the SAME reference again appends
    // nothing (the FA-24 law, the same receipt shape).
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    let head = audit.head().unwrap();
    drop(audit);
    let no_op = service.set_object_definition(id, Some(definition)).unwrap();
    assert!(!no_op.changed, "the equal-value set is a no-op");
    assert_eq!(no_op.durability, None);
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(audit.head().unwrap(), head, "the no-op appended nothing");
    drop(audit);
    // The instance-reference change is not a translation move:
    // no undo pair for it (in-session and after reopen).
    #[cfg(feature = "presentation")]
    {
        assert_eq!(
            service.undo_depth(),
            0,
            "an instance-reference change mints no translation pair"
        );
    }
    // Detach: a real revision returning to None.
    let detached = service.set_object_definition(id, None).unwrap();
    assert!(detached.changed);
    assert_eq!(service.object_with(id).unwrap().definition, None);
    service.close().unwrap();
    let reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(reopened.object_with(id).unwrap().definition, None);
    #[cfg(feature = "presentation")]
    assert_eq!(
        reopened.undo_depth(),
        0,
        "the reopened walk offers no phantom step for the instance edits"
    );
    reopened.close().unwrap();

    // The v1-head leg: the same-value set on a migrated head is
    // the REQUIRED first v1→v2 upgrade — a real revision (the
    // FA-24 law through the new seam).
    let v1_dir = root.join("v1-route");
    create_v1_project(&v1_dir, &[[1.25, 0.0, -1.5]]);
    let mut service = ProjectService::open(&v1_dir).unwrap();
    let id = service.object().id;
    let mut audit = SqliteMedium::open_read_only(v1_dir.join("store.db")).unwrap();
    let v1_head = audit.head().unwrap();
    drop(audit);
    // The equal-value detach (None -> None) on a v1 head: the
    // upgrade revision lands.
    let upgrade = service.set_object_definition(id, None).unwrap();
    assert!(upgrade.changed, "the v1 head's first scene event is real");
    assert!(matches!(
        upgrade.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    let mut audit = SqliteMedium::open_read_only(v1_dir.join("store.db")).unwrap();
    assert_ne!(
        audit.head().unwrap(),
        v1_head,
        "the equal-value set on a v1 head appended the upgrade revision"
    );
    assert_eq!(
        scene_content_bytes(&mut audit),
        service.document().encode(),
        "the head content is now the v2 form"
    );
    drop(audit);
    // And the stored value now no-ops.
    let repeated = service.set_object_definition(id, None).unwrap();
    assert!(!repeated.changed);
    service.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (the unified bit-exact no-op law — the #224 hotfix's
/// P2-1 carried to its COMPLETE form over the ladder's fields):
/// a candidate whose save bytes differ from the head's is a
/// REAL revision, never a suppressed edit. RED at the
/// pre-unification tree on the signed-zero arm: `PartialEq` and
/// `f32 ==` equate −0.0/+0.0 while the wire writes `to_bits()`,
/// so a sign-only flip was swallowed by the no-op on BOTH doors
/// (the raw save and apply_edit). The composition arm guards
/// the #224 merge hazard: candidates differing ONLY in the
/// ladder's fields (the instance reference, the definitions
/// collection's values) are real revisions — an incomplete
/// bit-identity form would silently drop them from the journal.
#[test]
fn the_no_op_law_is_bit_exact_and_composition_complete() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let id = service.object().id;
    // The born translation is [0.0; 3] and the head stores it:
    // a sign-only flip is a real revision through the raw-save
    // door (RED at base: the no-op swallowed it).
    let mut flipped = service.object().clone();
    flipped.translation = [-0.0, 0.0, 0.0];
    let edited = service.document().with_object(flipped).unwrap();
    let saved = service.save_document(&edited).unwrap();
    assert!(
        saved.changed,
        "a signed-zero flip is a real revision, never a no-op"
    );
    assert!(matches!(
        saved.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    assert_eq!(service.object().translation, [-0.0, 0.0, 0.0]);
    // The equal-BITS save still no-ops (the law's honest arm).
    let repeated = service.save_document(&edited).unwrap();
    assert!(!repeated.changed);
    assert_eq!(repeated.durability, None);
    // The edit door agrees: the flip back is real (RED at base:
    // the equal-value no-op read the flipped bits as equal),
    // and the equal-bits edit then no-ops.
    let back = service
        .apply_edit(EditOp::MoveObject {
            id,
            translation: [0.0, 0.0, 0.0],
        })
        .unwrap();
    assert!(back.changed, "the flip back through the edit door is real");
    let repeated = service
        .apply_edit(EditOp::MoveObject {
            id,
            translation: [0.0, 0.0, 0.0],
        })
        .unwrap();
    assert!(!repeated.changed);
    service.close().unwrap();

    // The composition arm: definition-only and instance-only
    // changes are real revisions (an incomplete bit-identity
    // form — the #224 hazard — would no-op them away).
    let mut service = ProjectService::open(&dir).unwrap();
    let reference = service
        .register_asset(
            AssetKind::StaticMesh,
            admitted_asset("postrust/unify-guard/1", b"unify-guard-art"),
        )
        .unwrap()
        .reference;
    let definition = service
        .create_definition("Kit".to_owned(), vec![reference])
        .unwrap();
    // A definition VALUE edit through the public seams: remove
    // (not yet instantiated) + restore at the same id with a
    // new name — two real structural revisions.
    let removed = service.remove_definition(definition).unwrap();
    let mut renamed = removed.clone();
    renamed.name = "Renamed Kit".to_owned();
    service.restore_definition(renamed).unwrap();
    // An instance-reference-only change: a real revision.
    let instantiated = service.set_object_definition(id, Some(definition)).unwrap();
    assert!(
        instantiated.changed,
        "an instance-reference-only change is a real revision"
    );
    service.close().unwrap();
    // Every real revision is durable — nothing was swallowed.
    let reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(reopened.object().translation, [0.0, 0.0, 0.0]);
    assert_eq!(
        reopened.object_with(id).unwrap().definition,
        Some(definition)
    );
    assert_eq!(
        reopened.definition_with(definition).unwrap().name,
        "Renamed Kit"
    );
    reopened.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (the definition half of the #224 hazard, pinned at
/// the raw-save door — the review's finding 2): a candidate
/// differing from the head ONLY in a definition's VALUE (the
/// rename) or ONLY in the definition watermark is NOT a no-op —
/// the value edit is a real revision the reopen carries, and
/// the watermark-only difference reaches the successor law's
/// TYPED structure refusal, never a silent swallow. The
/// structural seams (remove/restore/create) bypass
/// `save_document`'s no-op entirely, so only THIS door pins the
/// comparison's definition coverage: an incomplete
/// `SceneDocument::same_encoding` (the hotfix's pre-#221 form) would
/// no-op the rename away and swallow the watermark difference
/// where the law should refuse it loudly.
#[test]
fn definition_value_edits_through_the_raw_save_door_are_real_revisions() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let reference = service
        .register_asset(
            AssetKind::StaticMesh,
            admitted_asset("postrust/definition-door/1", b"definition-door-art"),
        )
        .unwrap()
        .reference;
    service
        .create_definition("Kit".to_owned(), vec![reference])
        .unwrap();
    let stored = service.document().clone();
    service.close().unwrap();
    let mut service = ProjectService::open(&dir).unwrap();
    assert_eq!(service.document(), &stored);

    // The rename candidate: the SAME construction replayed with
    // the new name — identical ids, watermarks, and structure;
    // the ONLY difference is the definition's value. Built by
    // construction (the document's fields are private to its
    // module; the replay is the value-level twin).
    let mut renamed = SceneDocument::empty();
    renamed.create("Crate".to_owned(), [0.0; 3]).unwrap();
    renamed
        .create_definition("Renamed Kit".to_owned(), vec![reference])
        .unwrap();
    assert_eq!(renamed.next_id(), stored.next_id());
    assert_eq!(renamed.next_definition_id(), stored.next_definition_id());
    let saved = service.save_document(&renamed).unwrap();
    assert!(
        saved.changed,
        "a definition-value-only edit is a real revision, never a no-op"
    );
    assert!(matches!(
        saved.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    // The reopen carries it — nothing was swallowed.
    service.close().unwrap();
    let reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(
        reopened.definition_with(1).unwrap().name,
        "Renamed Kit",
        "the rename is durable"
    );
    assert_eq!(reopened.document().definitions().len(), 1);
    drop(reopened);

    // The watermark arm: a candidate identical except the
    // definition watermark (one extra mint, since removed — the
    // same held collection) must NOT no-op; it reaches the
    // successor law's typed structure refusal, the honest loud
    // outcome an incomplete comparison would silence.
    let mut watermark = SceneDocument::empty();
    watermark.create("Crate".to_owned(), [0.0; 3]).unwrap();
    watermark
        .create_definition("Renamed Kit".to_owned(), vec![reference])
        .unwrap();
    watermark
        .create_definition("Extra".to_owned(), vec![reference])
        .unwrap();
    watermark.remove_definition(2).unwrap();
    assert_eq!(watermark.next_definition_id(), 3);
    let mut reopened = ProjectService::open(&dir).unwrap();
    let refused = reopened.save_document(&watermark).unwrap_err();
    assert!(
        matches!(refused, ServiceError::Refusal(ref message) if message.contains("structure")),
        "the watermark-only difference refuses loudly at the successor law: {refused:?}"
    );
    reopened.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (the history consumers, isolated per site — the
/// review's finding 3): every "did the value change" decision
/// that MINTS history has its own witness, so a regression at
/// any one site fails its own test. The raw-save door's
/// transition (`record_saved_transition`): a signed-zero flip
/// saved through the raw door lands AND mints the undo pair.
#[cfg(feature = "presentation")]
#[test]
fn a_signed_zero_raw_save_mints_the_undo_transition() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let mut flipped = service.object().clone();
    flipped.translation = [-0.0, 0.0, 0.0];
    let edited = service.document().with_object(flipped).unwrap();
    let saved = service.save_document(&edited).unwrap();
    assert!(saved.changed, "the flip is a real revision");
    assert_eq!(
        service.in_session_undo_depth(),
        1,
        "the raw save's transition mints the undo pair for the flip"
    );
    let undone = service.undo().unwrap();
    assert!(undone.applied);
    assert_eq!(
        undone.translation,
        Some([0.0, 0.0, 0.0]),
        "the pair's before-value is the pre-flip bits"
    );
    assert_eq!(service.object().translation, [0.0, 0.0, 0.0]);
    service.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (the history consumers, site 2): the edit door's own
/// pair (`apply_edit_inner`'s history mint) — a signed-zero flip
/// through `apply_edit` lands AND records, and the undo serves
/// the pre-flip bits.
#[cfg(feature = "presentation")]
#[test]
fn a_signed_zero_edit_mints_the_undo_pair() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let id = service.object().id;
    let edited = service
        .apply_edit(EditOp::MoveObject {
            id,
            translation: [-0.0, 0.0, 0.0],
        })
        .unwrap();
    assert!(edited.changed, "the flip through the edit door is real");
    assert_eq!(
        service.in_session_undo_depth(),
        1,
        "the edit's history pair mints for the flip"
    );
    let undone = service.undo().unwrap();
    assert_eq!(
        undone.translation,
        Some([0.0, 0.0, 0.0]),
        "the pair's before-value is the pre-flip bits"
    );
    service.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (the history consumers, site 3 — fully isolated at
/// base): the hub-gesture seam's own gate
/// (`record_completed_edit`): a sign-only flip between the
/// gesture's before and after RECORDS (the pre-fix `!=` read it
/// as no change — RED at base with no other site involved: the
/// seam is called directly with the pair).
#[cfg(feature = "presentation")]
#[test]
fn a_signed_zero_gesture_records_its_history_entry() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let id = service.object().id;
    assert_eq!(service.in_session_undo_depth(), 0);
    service
        .record_completed_edit(id, [0.0, 0.0, 0.0], [-0.0, 0.0, 0.0])
        .unwrap();
    assert_eq!(
        service.in_session_undo_depth(),
        1,
        "a sign-only flip between the gesture's before and after records"
    );
    let undone = service.undo().unwrap();
    assert_eq!(
        undone.translation,
        Some([0.0, 0.0, 0.0]),
        "the recorded pair's before-value is the pre-flip bits"
    );
    service.close().unwrap();
    remove_scratch_root(&root);
}

/// (The wave-1a integration exit) Builds the backup lane's
/// joint-acceptance fixture archive — the RATIFIED oracle
/// inputs (plan §2 Wave-1b): a closed disposable v2 project
/// whose two objects carry two references to SHARED content
/// and one reference to a DISTINCT payload, plus a real v1
/// project (the migration fixture), plus the oracle manifest
/// (the acknowledged head, IDs, translations, the
/// referenced-asset inventory, and every asset's identity and
/// byte length). `#[ignore]`d — the sample-generator precedent:
/// it writes REAL projects at a chosen target, never a scratch
/// witness; run explicitly with the archive path deliberate:
/// `WAVE_1A_FIXTURE_ARCHIVE=<dir> cargo test -p engine-slice
/// --lib archive_joint_acceptance_fixtures -- --ignored`.
#[test]
#[ignore = "writes the real fixture archive (set WAVE_1A_FIXTURE_ARCHIVE)"]
fn archive_joint_acceptance_fixtures() {
    let archive = std::env::var("WAVE_1A_FIXTURE_ARCHIVE")
        .expect("the archive path is deliberate: set WAVE_1A_FIXTURE_ARCHIVE=<dir>");
    let target = std::path::PathBuf::from(archive);
    let _ = fs::remove_dir_all(&target);
    fs::create_dir_all(&target).unwrap();

    // The v2 project: shared + distinct art across two objects.
    let dir = target.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    assert_eq!(service.object().id, 1);
    let shared_bytes = admitted_asset("postrust/joint-shared/1", b"joint-acceptance-shared");
    let distinct_bytes = admitted_asset("postrust/joint-distinct/1", b"joint-acceptance-distinct");
    let shared = service
        .register_asset(AssetKind::StaticMesh, shared_bytes.clone())
        .unwrap()
        .reference;
    let distinct = service
        .register_asset(AssetKind::StaticMesh, distinct_bytes.clone())
        .unwrap()
        .reference;
    // Object 1 carries the shared reference; a real move records
    // a distinct translation.
    service.attach_asset(service.object().id, shared).unwrap();
    service
        .apply_edit(EditOp::MoveObject {
            id: 1,
            translation: [1.25, 0.0, -1.5],
        })
        .unwrap();
    // Object 2 carries the shared reference AND the distinct
    // one — two references to the shared content in one
    // document, plus another distinct payload.
    let second = service
        .create_object("Pallet".to_owned(), [3.0, 4.0, -5.0])
        .unwrap();
    let mut object = service.object_with(second).unwrap().clone();
    object.assets = vec![shared, distinct];
    object.assets.sort_by_key(|reference| reference.hash);
    let edited = service.document().with_object(object).unwrap();
    let saved = service.save_document(&edited).unwrap();
    assert!(
        saved.changed,
        "the second object's references are a real revision"
    );

    // The v1 project: one moved object, no assets — checkpointed
    // so the fixture's store.db is self-contained (no live WAL:
    // a copier taking the database alone must not miss frames).
    let v1_dir = target.join("v1-project");
    create_v1_project(&v1_dir, &[[1.25, 0.0, -1.5]]);

    // The oracle manifest: everything the backup lane's joint
    // acceptance compares — the acknowledged head, the IDs and
    // translations, the referenced-asset inventory (bound to the
    // same head), and every asset's identity and byte length.
    // Capture the oracle's view before the close consumes the
    // service.
    let next_id = service.document().next_id();
    let objects: Vec<(u64, String, [f32; 3], Vec<AssetRef>)> = service
        .objects()
        .iter()
        .map(|object| {
            (
                object.id,
                object.name.clone(),
                object.translation,
                object.assets.clone(),
            )
        })
        .collect();
    service.close().unwrap();
    let mut medium = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    let head = medium.head().unwrap().expect("a founded project");
    drop(medium);
    let inventory = super::scene::referenced_assets_root(&dir).unwrap();
    assert_eq!(inventory.head, Some(head));
    let super::scene::AssetInventoryScope::HeadAndRetainedUndo { revisions_walked } =
        inventory.scope;
    let mut manifest = String::new();
    manifest.push_str("# wave-1a joint-acceptance fixture oracle\n");
    manifest.push_str(
        "# generated by archive_joint_acceptance_fixtures (the service battery's\n\
         # #[ignore]d entry; the generator is the provenance)\n\n",
    );
    manifest.push_str("[project]\n");
    manifest.push_str(&format!("root = {}\n", dir.display()));
    manifest.push_str(&format!("acknowledged_head = {}\n", head.hex()));
    manifest.push_str(&format!(
        "inventory_revisions_walked = {revisions_walked}\n"
    ));
    manifest.push_str(&format!("next_id = {next_id}\n"));
    for (id, name, translation, references) in &objects {
        manifest.push_str(&format!("object {id} {name:?} at {translation:?}\n"));
        for reference in references {
            manifest.push_str(&format!(
                "  reference {} {}\n",
                reference.hash.hex(),
                engine_persist::hash::hash_object(
                    &fs::read(dir.join("assets").join(reference.hash.hex())).unwrap()
                )
                .hex()
            ));
        }
    }
    manifest.push_str("\n[v1-project]\n");
    manifest.push_str(&format!("root = {}\n", v1_dir.display()));
    let mut audit = SqliteMedium::open_read_only(v1_dir.join("store.db")).unwrap();
    manifest.push_str(&format!(
        "acknowledged_head = {}\n",
        audit.head().unwrap().expect("a founded project").hex()
    ));
    drop(audit);
    manifest.push_str("\n[assets]\n");
    for (label, bytes, reference) in [
        ("shared", shared_bytes.clone(), shared),
        ("distinct", distinct_bytes.clone(), distinct),
    ] {
        let stored = fs::read(dir.join("assets").join(reference.hash.hex())).unwrap();
        assert_eq!(stored, bytes, "the stored bytes are the offered bytes");
        manifest.push_str(&format!(
            "{label} = {} bytes={}\n",
            reference.hash.hex(),
            bytes.len()
        ));
    }
    // The archive's own acceptance: the project reopens with
    // the oracle's values and every reference resolves.
    let reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(
        reopened.object_with(1).unwrap().translation,
        [1.25, 0.0, -1.5]
    );
    assert_eq!(
        reopened.object_with(second).unwrap().translation,
        [3.0, 4.0, -5.0]
    );
    assert_eq!(reopened.read_asset(&shared).unwrap(), shared_bytes);
    assert_eq!(reopened.read_asset(&distinct).unwrap(), distinct_bytes);
    reopened.close().unwrap();

    // The archive's final shape: both databases checkpointed —
    // self-contained, no live WAL (a copier taking store.db
    // alone must not miss frames) — and the empty sidecars a
    // read connection may have created removed (the projects
    // are closed; the lock files are inert relics).
    for project in [&dir, &v1_dir] {
        let mut checkpoint = SqliteMedium::open_existing(project.join("store.db")).unwrap();
        engine_persist::CanonicalMedium::checkpoint(&mut checkpoint).unwrap();
        drop(checkpoint);
        for sidecar in ["store.db-wal", "store.db-shm", "journal.t1.lock"] {
            let _ = fs::remove_file(project.join(sidecar));
        }
    }
    fs::write(target.join("ORACLE.txt"), manifest).unwrap();
}

/// D2 (f): play derives from the authored value by value; the
/// runtime session can advance without reaching back into the
/// service's document.
#[test]
fn the_service_derives_an_isolated_play_instance() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    service
        .apply_edit(EditOp::MoveObject {
            id: service.object().id,
            translation: [1.5, 0.0, -2.0],
        })
        .unwrap();
    let authored = service.document().clone();
    let mut play = service.derive_saved_play_instance();
    play.pause();
    assert_eq!(
        play.step(engine_core::MoveIntent::default()),
        crate::app::play::StepGesture::Advanced
    );
    play.toggle_camera();
    assert_eq!(
        service.document(),
        &authored,
        "runtime changes never reach the authored document"
    );
    assert_eq!(service.object().translation, [1.5, 0.0, -2.0]);
    drop(play);
    assert_eq!(service.document(), &authored, "stopping is dropping");
    measure_checked_start(&mut service);
    service.close().unwrap();
    remove_scratch_root(&root);
}

/// Compare checked startup to the legacy translation-only oracle on
/// supported rooms. All fixture writes and comparisons are outside timing.
fn measure_checked_start(service: &mut ProjectService) {
    let art = service
        .register_asset(
            AssetKind::StaticMesh,
            admitted_asset("postrust/test-derivation/1", b"shared"),
        )
        .unwrap()
        .reference;
    let shared = service
        .create_definition("Shared".into(), vec![art])
        .unwrap();
    let root = service.object().id;
    let mut ids = Vec::new();
    for count in [8, 32, 64] {
        let mut authored = service.document().clone();
        while ids.len() < count {
            ids.push(
                authored
                    .create(format!("Box {}", ids.len()), [1. / 128., 0., 0.])
                    .unwrap(),
            );
        }
        for shape in ["siblings", "chain", "shared-definition", "direct-repeat"] {
            let mut parent = root;
            for &id in &ids {
                let mut object = authored
                    .objects()
                    .iter()
                    .find(|o| o.id == id)
                    .unwrap()
                    .clone();
                object.parent = Some(parent);
                object.definition = (shape == "shared-definition").then_some(shared);
                object.assets.clear();
                if shape == "direct-repeat" {
                    object.assets.push(art);
                }
                if shape == "chain" {
                    parent = id;
                }
                authored = authored.with_object(object).unwrap();
            }
            let saved = service.append_structural_document(&authored).unwrap();
            assert!(matches!(saved, AppendOutcome::Accepted { .. }));
            let baseline = service.derive_saved_play_instance();
            let derive = || service.derive_saved_play_instance_checked().unwrap();
            let proxies = |play: &PlaySession| {
                play.collision_world()
                    .colliders()
                    .iter()
                    .map(|c| (c.min.map(f32::to_bits), c.max.map(f32::to_bits)))
                    .collect::<Vec<_>>()
            };
            let expected = proxies(&baseline);
            let warm = derive();
            assert_eq!(proxies(&warm), expected);
            assert_eq!(warm.dynamics_state(), baseline.dynamics_state());
            assert_eq!(warm.readout(), baseline.readout());
            let (calls, bytes, _) = crate::test_allocations::measure(1, derive);
            let mut samples = [0; 101];
            for sample in &mut samples {
                let start = std::time::Instant::now();
                let session = derive();
                *sample = start.elapsed().as_nanos();
                assert_eq!(proxies(&session), expected);
            }
            samples.sort_unstable();
            println!(
                "PLAY_START shape={shape} children={count} samples=101 median_ns={} p99_ns={} allocations={calls} bytes={bytes}",
                samples[50], samples[99]
            );
            assert_eq!(service.document().encode(), authored.encode());
        }
    }
}

/// D2 (g): reopen-and-walk is the interruption recovery. An
/// ungraceful drop leaves the accepted journal head authoritative;
/// the service's recovery entry rebuilds value and history.
#[test]
fn the_service_recovers_from_an_interrupted_session() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    service
        .apply_edit(EditOp::MoveObject {
            id: service.object().id,
            translation: [3.0, 1.0, -2.0],
        })
        .unwrap();
    // No close checkpoint: this is the interrupted-session shape.
    drop(service);

    let recovered = ProjectService::recover_from_interruption(&dir).unwrap();
    assert_eq!(recovered.object().translation, [3.0, 1.0, -2.0]);
    assert!(!recovered.recovery_required());
    assert_eq!(
        recovered.load_document().unwrap(),
        *recovered.document(),
        "the recovered value is the journal head"
    );
    recovered.close().unwrap();
    remove_scratch_root(&root);
}

/// D2 (g), the old-project leg: the service opens a v1 head by
/// explicit migration, in memory, with the `id + 1` watermark;
/// an unmigratable head fails closed without writing the
/// journal, and the old v1 content remains decodable.
#[test]
fn the_service_opens_v1_heads_by_migration_and_fails_closed_without_writes() {
    let root = scratch_root();
    let dir = root.join("project");
    create_v1_project(&dir, &[[1.25, 0.0, -1.5]]);
    let service = ProjectService::open(&dir).unwrap();
    assert_eq!(service.document().next_id(), 2);
    assert_eq!(service.object().translation, [1.25, 0.0, -1.5]);
    assert_eq!(
        service.document(),
        &SceneDocument::from_v1_object(&SceneObject {
            translation: [1.25, 0.0, -1.5],
            ..SceneObject::default()
        })
        .unwrap()
    );
    service.close().unwrap();

    // The id-ceiling v1 head is v1-valid but has no v2 watermark.
    let runtime = ProjectRuntime::open(&dir).unwrap();
    let mut medium = SqliteMedium::open_existing(runtime.root.join("store.db")).unwrap();
    let ceiling = SceneObject {
        id: u64::MAX,
        name: "Ceiling".to_owned(),
        ..SceneObject::default()
    };
    scene::save(&mut medium, &ceiling, runtime.spine.clock().as_u64()).unwrap();
    drop(medium);
    runtime.close().unwrap();
    let journal = dir.join("journal.t1");
    let before = fs::read(&journal).unwrap();
    let refusal = ProjectService::open(&dir).unwrap_err().to_string();
    assert!(refusal.contains("checked arithmetic overflow"), "{refusal}");
    assert_eq!(
        fs::read(&journal).unwrap(),
        before,
        "the failed service migration wrote nothing"
    );
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    let old = scene::load(&mut audit).unwrap();
    assert_eq!(old.id, u64::MAX);
    assert_eq!(old.name, "Ceiling");
    drop(audit);
    remove_scratch_root(&root);
}

/// D2 (h): `Accepted`, `RejectedStaleParent`, and `Unknown` stay
/// three different facts. The first advances the value; the
/// second is a definite rejected write with a reopen refusal;
/// the third is uncertainty and the recovery obligation. Neither
/// non-accepted outcome permits a follow-on write from the stale
/// in-memory value, and neither turns into a success.
#[test]
fn durability_outcomes_are_never_blurred_or_silently_retried() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let born = service.document().clone();
    let mut moved = born.clone();
    let mut object = service.object().clone();
    object.translation = [9.0, 0.0, 0.0];
    moved = moved.with_object(object).unwrap();

    let accepted = AppendOutcome::Accepted {
        id: hash_object(b"accepted"),
        tier: SyncTier::FullPosixSequence,
    };
    service.absorb_outcome(&moved, &accepted);
    assert_eq!(service.document(), &moved);
    assert!(!service.recovery_required());
    assert_eq!(
        ProjectService::require_accepted(accepted.clone()),
        Ok(accepted)
    );

    // A different candidate must never replace known-good state
    // on a stale rejection.
    let observed = Some(hash_object(b"foreign winner"));
    let stale = AppendOutcome::RejectedStaleParent { observed };
    let known = service.document().clone();
    service.absorb_outcome(&born, &stale);
    assert_eq!(service.document(), &known);
    assert!(
        !service.recovery_required(),
        "a definite stale rejection is not uncertainty"
    );
    assert_eq!(
        ProjectService::require_accepted(stale.clone()),
        Err(ServiceError::Durability(stale.clone()))
    );
    assert_eq!(
        ServiceError::Durability(stale.clone()).to_string(),
        "the project changed during the edit. Reopen it before retrying"
    );
    assert_eq!(
        service.append_document(&born),
        Err(ServiceError::Durability(stale.clone())),
        "no write is derived from the stale value"
    );

    // Unknown is the distinct uncertain fact: it names its
    // reason, requires recovery, and blocks every further write.
    let unknown = AppendOutcome::Unknown {
        reason: UnknownReason::CommitUncertain,
    };
    service.absorb_outcome(&born, &unknown);
    assert_eq!(service.document(), &known);
    assert!(service.recovery_required());
    assert_eq!(
        ProjectService::require_accepted(unknown.clone()),
        Err(ServiceError::Durability(unknown.clone()))
    );
    assert_eq!(
        ServiceError::Durability(unknown.clone()).to_string(),
        "the scene save outcome is uncertain (CommitUncertain). Reopen the project to \
         recover it"
    );
    assert_eq!(
        service.apply_edit(EditOp::MoveObject {
            id: service.object().id,
            translation: [10.0, 0.0, 0.0],
        }),
        Err(ServiceError::Durability(unknown.clone())),
        "uncertainty never becomes a silent retry"
    );
    assert_eq!(
        service.save_document(&born).unwrap_err(),
        ServiceError::Durability(unknown.clone())
    );
    drop(service);

    // The only way past either non-accepted state is the
    // recovery boundary, which derives value from the journal.
    let recovered = ProjectService::recover_from_interruption(&dir).unwrap();
    assert!(!recovered.recovery_required());
    assert_eq!(
        recovered.document(),
        &born,
        "recovery re-derives from the real journal, never the simulated in-memory candidate"
    );
    recovered.close().unwrap();
    remove_scratch_root(&root);
}

/// D2 (h), the real stale-parent leg: a foreign writer commits
/// between the service's advisory parent read and its SQLite
/// CAS append. The outcome is the medium's genuine
/// `RejectedStaleParent` (with the foreign head observed), the
/// candidate is not installed, and the service's known-good
/// value and write channel stay closed until reopen.
#[test]
fn stale_parent_is_a_real_sqlite_cas_outcome() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let born = service.document().clone();
    let mut candidate_object = service.object().clone();
    candidate_object.translation = [9.0, 0.0, 0.0];
    let candidate = born.with_object(candidate_object).unwrap();
    let mut foreign_object = service.object().clone();
    foreign_object.translation = [7.0, 0.0, 0.0];
    let foreign_document = born.with_object(foreign_object).unwrap();

    let foreign_dir = dir.clone();
    let foreign_write = foreign_document.clone();
    let outcome = service
        .append_document_for_test(&candidate, None, || {
            let mut foreign = SqliteMedium::open_existing(foreign_dir.join("store.db"))
                .map_err(|error| error.to_string())?;
            match scene::save_document(&mut foreign, &foreign_write, 0)? {
                AppendOutcome::Accepted { .. } => Ok(()),
                other => Err(format!("the foreign write was not accepted: {other:?}")),
            }
        })
        .unwrap();
    let stale = match outcome {
        AppendOutcome::RejectedStaleParent { observed } => {
            AppendOutcome::RejectedStaleParent { observed }
        }
        other => panic!("expected a genuine stale-parent rejection, got {other:?}"),
    };
    let AppendOutcome::RejectedStaleParent { observed } = stale else {
        unreachable!()
    };
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(observed, audit.head().unwrap());
    // Windows cannot remove a directory while the audit connection
    // still holds the database open; release it before cleanup.
    drop(audit);
    assert_eq!(
        service.load_document().unwrap(),
        foreign_document,
        "the foreign revision is authoritative; the stale candidate did not install"
    );
    assert_eq!(service.document(), &born);
    assert!(
        !service.recovery_required(),
        "a definite stale rejection is not uncertainty"
    );
    assert_eq!(
        service.apply_edit(EditOp::MoveObject {
            id: service.object().id,
            translation: [10.0, 0.0, 0.0],
        }),
        Err(ServiceError::Durability(stale.clone())),
        "no write is derived from the stale in-memory value"
    );
    assert_eq!(
        service.apply_edit(EditOp::MoveObject {
            id: service.object().id,
            translation: born.objects()[0].translation,
        }),
        Err(ServiceError::Durability(stale.clone())),
        "a no-op after a stale rejection cannot claim success"
    );
    assert_eq!(
        service.save_document(&born),
        Err(ServiceError::Durability(stale.clone())),
        "a no-op save after a stale rejection cannot claim success"
    );
    assert_eq!(
        ServiceError::Durability(stale).to_string(),
        "the project changed during the edit. Reopen it before retrying"
    );
    service.close().unwrap();

    // A different writer can also win *before* save preparation.
    // The session must still compare against its original snapshot.
    let mut service = ProjectService::open(&dir).unwrap();
    let mut other = SqliteMedium::open_existing(dir.join("store.db")).unwrap();
    let AppendOutcome::Accepted { id, .. } = scene::save_document(&mut other, &born, 0).unwrap()
    else {
        panic!("foreign write must win");
    };
    drop(other);
    assert_eq!(
        service.save_document(&candidate).unwrap().durability,
        Some(AppendOutcome::RejectedStaleParent { observed: Some(id) })
    );
    assert_eq!(service.document(), &foreign_document);
    assert_eq!(service.load_document().unwrap(), born);
    service.close().unwrap();
    remove_scratch_root(&root);
}

/// P0 D2 (the parent door's write gate): after an UNCERTAIN append
/// closes the write channel, the parent value op refuses with the
/// uncertain durability carried as-is — never a silent success,
/// never a guessed failure — exactly as the edit channel and the
/// definition door do. The hub's parent commit routes the same
/// outcome through the shared inspector mapping, so the uncertain
/// refusal reaches the inspector's error line identically.
#[test]
fn the_parent_door_refuses_after_an_uncertain_append() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let root_id = service.object().id;
    let child = service
        .create_object("Pallet".to_owned(), [1.0, 0.0, 0.0])
        .unwrap();
    let current = service.document().clone();
    let unknown = AppendOutcome::Unknown {
        reason: UnknownReason::CommitUncertain,
    };
    service.absorb_outcome(&current, &unknown);
    assert_eq!(
        service.set_object_parent(child, Some(root_id)),
        Err(ServiceError::Durability(unknown)),
        "the uncertain outcome closes the parent door — carried as-is"
    );
    drop(service);
    let recovered = ProjectService::recover_from_interruption(&dir).unwrap();
    assert!(!recovered.recovery_required());
    assert_eq!(
        recovered.object_with(child).unwrap().parent,
        None,
        "recovery re-derives from the real journal — the candidate never installed"
    );
    recovered.close().unwrap();
    remove_scratch_root(&root);
}

/// D2 (h), the real uncertainty legs: the existing SQLite fault
/// seam produces `Unknown{CommitUncertain}` at the two distinct
/// commit windows. The service exposes the raw outcome and
/// recovery obligation without guessing; reopen establishes the
/// different durable truths (rolled back vs. installed).
#[test]
fn unknown_outcomes_are_real_sqlite_commit_windows() {
    let root = scratch_root();
    for (name, point, installed) in [
        ("commit-failure", SqliteFaultPoint::CommitFailure, false),
        ("after-commit", SqliteFaultPoint::AfterCommit, true),
    ] {
        let dir = root.join(name);
        let mut service = ProjectService::create(&dir).unwrap();
        let born = service.document().clone();
        let mut candidate_object = service.object().clone();
        candidate_object.translation = [9.0, 0.0, 0.0];
        let candidate = born.with_object(candidate_object).unwrap();
        let fault = SqliteFaultControl::new().arm(point, SqliteFaultAction::InjectError);

        let outcome = service
            .append_document_for_test(&candidate, Some(fault), || Ok(()))
            .unwrap();
        assert_eq!(
            outcome,
            AppendOutcome::Unknown {
                reason: UnknownReason::CommitUncertain
            }
        );
        assert!(service.recovery_required());
        assert_eq!(
            service.document(),
            &born,
            "Unknown never adopts the candidate into the known-good value"
        );
        let durable = service.load_document().unwrap();
        assert_eq!(
            durable,
            if installed {
                candidate.clone()
            } else {
                born.clone()
            },
            "the fault window's durable truth is established by a fresh read"
        );
        assert_eq!(
            service.apply_edit(EditOp::MoveObject {
                id: service.object().id,
                translation: [10.0, 0.0, 0.0],
            }),
            Err(ServiceError::Durability(outcome.clone())),
            "uncertainty never becomes a silent retry"
        );
        // The no-op paths are write claims too: a save/undo/redo
        // that would have returned Ok (or a no-op receipt) must
        // not report success while recovery is owed.
        assert_eq!(
            service.apply_edit(EditOp::MoveObject {
                id: service.object().id,
                translation: born.objects()[0].translation,
            }),
            Err(ServiceError::Durability(outcome.clone())),
            "a no-op edit cannot clear the recovery obligation"
        );
        assert_eq!(
            service.save_document(&born),
            Err(ServiceError::Durability(outcome.clone())),
            "a no-op save cannot claim success while recovery is owed"
        );
        #[cfg(feature = "presentation")]
        {
            assert_eq!(
                service.save_working_transform(
                    service.object().id,
                    born.objects()[0].translation,
                    born.objects()[0].rotation,
                    born.objects()[0].scale,
                ),
                Err(ServiceError::Durability(outcome.clone())),
                "the hub's save gesture cannot clear dirty after Unknown"
            );
            assert_eq!(
                service.undo(),
                Err(ServiceError::Durability(outcome.clone())),
                "undo cannot report success while recovery is owed"
            );
            assert_eq!(
                service.redo(),
                Err(ServiceError::Durability(outcome.clone())),
                "redo cannot report success while recovery is owed"
            );
        }
        drop(service);

        let recovered = ProjectService::recover_from_interruption(&dir).unwrap();
        assert!(!recovered.recovery_required());
        assert_eq!(
            recovered.document(),
            if installed { &candidate } else { &born },
            "reopen reconciles the actual durable chain, never the service's guess"
        );
        recovered.close().unwrap();
    }
    remove_scratch_root(&root);
}
/// The schema ladder, step 2 (the transform value ops' no-op law
/// and history honesty — the set_object_definition twin): a
/// real rotation change is a real revision the reopen carries;
/// the same-value set appends NOTHING (the FA-24 law through
/// the bit-exact document identity); the same-value set on a
/// v1 head is the REQUIRED first v1→v2 upgrade (never
/// suppressed); an unknown id and a non-finite value refuse
/// typed appending nothing; and a transform change is not a
/// translation move — no undo pair in-session and no phantom
/// step after the reopen (the #211 lesson).
#[test]
fn transform_value_edits_follow_the_no_op_law_and_leave_history_honest() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let id = service.object().id;

    // The unknown id and the non-finite value refuse typed
    // (the one admission rule, mapped), appending nothing.
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    let head = audit.head().unwrap();
    drop(audit);
    let unknown = service.set_object_rotation(9, [1.0, 0.0, 0.0]).unwrap_err();
    assert_eq!(
        unknown,
        ServiceError::Refusal("the scene has no object with ID 9".to_owned())
    );
    let non_finite = service
        .set_object_rotation(id, [f32::NAN, 0.0, 0.0])
        .unwrap_err()
        .to_string();
    assert!(
        non_finite.contains("invalid-object"),
        "the non-finite rotation is the field-integrity gate's own error: {non_finite}"
    );
    let non_finite_scale = service
        .set_object_scale(id, [1.0, f32::INFINITY, 1.0])
        .unwrap_err()
        .to_string();
    assert!(
        non_finite_scale.contains("invalid-object"),
        "{non_finite_scale}"
    );
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(audit.head().unwrap(), head, "the refusals appended nothing");
    drop(audit);

    // The real rotation change: a real revision.
    let rotated = service.set_object_rotation(id, [90.0, 0.0, 0.0]).unwrap();
    assert!(rotated.changed);
    assert!(matches!(
        rotated.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    assert_eq!(service.object_with(id).unwrap().rotation, [90.0, 0.0, 0.0]);
    // The scale beside it: a second real revision, and the
    // head's content bytes are exactly the document's encode
    // (save/reopen equality at the populated checkpoint).
    let scaled = service.set_object_scale(id, [2.0, 2.0, 2.0]).unwrap();
    assert!(scaled.changed);
    let populated = service.document().clone();
    service.close().unwrap();
    let mut reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(reopened.document(), &populated);
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(
        scene_content_bytes(&mut audit),
        populated.encode(),
        "the head content is exactly the document's bytes"
    );
    drop(audit);
    assert_eq!(reopened.object_with(id).unwrap().rotation, [90.0, 0.0, 0.0]);
    assert_eq!(reopened.object_with(id).unwrap().scale, [2.0, 2.0, 2.0]);

    // The no-op: setting the SAME rotation and scale appends
    // nothing (the FA-24 law, the same receipt shape).
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    let head = audit.head().unwrap();
    drop(audit);
    let no_op = reopened.set_object_rotation(id, [90.0, 0.0, 0.0]).unwrap();
    assert!(!no_op.changed, "the equal-value rotation set is a no-op");
    assert_eq!(no_op.durability, None);
    let no_op = reopened.set_object_scale(id, [2.0, 2.0, 2.0]).unwrap();
    assert!(!no_op.changed);
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(audit.head().unwrap(), head, "the no-ops appended nothing");
    drop(audit);
    // A value equal to the DEFAULT by bits is a real revision
    // through this door too — the section DROPS from the
    // successor's bytes (the absent-when-default law: the
    // save bytes differ).
    let defaulted = reopened.set_object_rotation(id, [0.0, 0.0, 0.0]).unwrap();
    assert!(
        defaulted.changed,
        "returning to the no-rotation default is a real revision — the section drops"
    );
    assert!(matches!(
        defaulted.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    assert_eq!(reopened.object_with(id).unwrap().rotation, [0.0; 3]);
    reopened.close().unwrap();
    let defaulted_reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(
        defaulted_reopened.object_with(id).unwrap().rotation,
        [0.0; 3]
    );
    defaulted_reopened.close().unwrap();

    // History honesty (GIZMO-2 — the one-op law on the value-op
    // doors): an ACCEPTED, changed transform revision mints its OWN
    // reversible pair in-session (the same op the gesture's working
    // commit mints — no phantom translation step for it), and the
    // reopened walk recovers the same pair (the journal-recovery
    // extension, the reparent landing's own pattern).
    #[cfg(feature = "presentation")]
    {
        let mut service = ProjectService::open(&dir).unwrap();
        assert_eq!(
            service.undo_depth(),
            3,
            "the walk recovers the chain's three transform pairs (rot 90, scale 2, \
             rot back to the default)"
        );
        service.set_object_scale(id, [3.0, 3.0, 3.0]).unwrap();
        assert_eq!(
            service.undo_depth(),
            4,
            "an accepted transform change mints its own pair in-session"
        );
        service.close().unwrap();
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened.undo_depth(),
            4,
            "the reopened walk recovers all four transform pairs"
        );
        assert_eq!(reopened.object_with(id).unwrap().scale, [3.0, 3.0, 3.0]);
        reopened.close().unwrap();
    }

    // The v1-head leg: the same-value set on a migrated head is
    // the REQUIRED first v1→v2 upgrade — a real revision (the
    // FA-24 law through the new seams).
    let v1_dir = root.join("v1-route");
    create_v1_project(&v1_dir, &[[1.25, 0.0, -1.5]]);
    let mut service = ProjectService::open(&v1_dir).unwrap();
    let id = service.object().id;
    let mut audit = SqliteMedium::open_read_only(v1_dir.join("store.db")).unwrap();
    let v1_head = audit.head().unwrap();
    drop(audit);
    // The equal-DEFAULT set (None -> absent) on a v1 head: the
    // upgrade revision lands.
    let upgrade = service.set_object_rotation(id, [0.0, 0.0, 0.0]).unwrap();
    assert!(upgrade.changed, "the v1 head's first scene event is real");
    assert!(matches!(
        upgrade.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    let mut audit = SqliteMedium::open_read_only(v1_dir.join("store.db")).unwrap();
    assert_ne!(
        audit.head().unwrap(),
        v1_head,
        "the equal-value set on a v1 head appended the upgrade revision"
    );
    assert_eq!(
        scene_content_bytes(&mut audit),
        service.document().encode(),
        "the head content is now the v2 form"
    );
    drop(audit);
    // And the stored value now no-ops.
    let repeated = service.set_object_rotation(id, [0.0, 0.0, 0.0]).unwrap();
    assert!(!repeated.changed);
    service.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (the unified bit-exact no-op law, the #226 hazard's
/// step-2 arm — pinned at the raw-save door): a candidate
/// differing from the head ONLY in a rotation or ONLY in a
/// scale is a REAL revision, never a suppressed edit — an
/// incomplete `SceneDocument::same_encoding` (one that omitted the
/// transform comparisons) would no-op them away and silently
/// drop them from the journal. The candidates are built through
/// the value seams (identical ids, watermarks, and structure —
/// the successor law admits a VALUE change on the existing
/// objects).
#[test]
fn transform_only_changes_are_real_revisions_through_the_raw_save_door() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let id = service.object().id;
    service.set_object_rotation(id, [45.0, 0.0, 0.0]).unwrap();
    service.set_object_scale(id, [2.0, 1.0, 1.0]).unwrap();
    let stored = service.document().clone();
    service.close().unwrap();
    let mut service = ProjectService::open(&dir).unwrap();
    assert_eq!(service.document(), &stored);

    // The rotation-only candidate: the SAME value construction
    // replayed with one rotation axis moved — the ONLY
    // difference is the rotation value.
    let mut rotated = stored.clone();
    let mut object = rotated.objects()[0].clone();
    object.rotation = [90.0, 0.0, 0.0];
    rotated = rotated.with_object(object).unwrap();
    let saved = service.save_document(&rotated).unwrap();
    assert!(
        saved.changed,
        "a rotation-only edit is a real revision, never a no-op"
    );
    assert!(matches!(
        saved.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    // The scale-only candidate: the same shape on the scale.
    let mut scaled = service.document().clone();
    let mut object = scaled.objects()[0].clone();
    object.scale = [2.0, 4.0, 1.0];
    scaled = scaled.with_object(object).unwrap();
    let saved = service.save_document(&scaled).unwrap();
    assert!(
        saved.changed,
        "a scale-only edit is a real revision, never a no-op"
    );
    // The signed-zero arm (the #226 law's own class on the new
    // triples): a sign-only flip on a rotation axis is REAL.
    let mut flipped = service.document().clone();
    let mut object = flipped.objects()[0].clone();
    object.rotation = [90.0, -0.0, 0.0];
    flipped = flipped.with_object(object).unwrap();
    let saved = service.save_document(&flipped).unwrap();
    assert!(
        saved.changed,
        "a signed-zero rotation flip is a real revision — the wire bits differ"
    );
    assert_eq!(
        service.object_with(id).unwrap().rotation.map(f32::to_bits),
        [90.0, -0.0, 0.0].map(f32::to_bits),
        "the signed-zero flip is stored as its own bits (the == form equates it)"
    );
    // Every real revision is durable — nothing was swallowed.
    service.close().unwrap();
    let reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(
        reopened.object_with(id).unwrap().rotation.map(f32::to_bits),
        [90.0, -0.0, 0.0].map(f32::to_bits),
        "the signed-zero flip reopened as its own bits (the == form equates it)"
    );
    assert_eq!(reopened.object_with(id).unwrap().scale, [2.0, 4.0, 1.0]);
    reopened.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (the ladder's step 2, save/reopen equality at the
/// value boundaries — the bounds measured from the wire form):
/// the f32 boundary values (±MAX, the smallest subnormal, the
/// signed zeros) set through the service's value ops save,
/// close, and reopen BIT-EXACTLY — the head's content bytes are
/// exactly the document's encode — and the signed-zero rotation
/// rides its section as a REAL value (the absent-when-default
/// law compares bits, never `f32 ==`).
#[test]
fn transform_boundaries_save_and_reopen_bit_exactly_through_the_service() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let id = service.object().id;
    let rotation = [f32::MAX, f32::from_bits(1), -0.0];
    let scale = [-f32::MAX, f32::MIN_POSITIVE, 1.0e-45];
    assert!(service.set_object_rotation(id, rotation).unwrap().changed);
    assert!(service.set_object_scale(id, scale).unwrap().changed);
    let stored = service.document().clone();
    service.close().unwrap();

    let reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(reopened.document(), &stored);
    let object = reopened.object_with(id).unwrap();
    assert_eq!(
        object.rotation.map(f32::to_bits),
        rotation.map(f32::to_bits),
        "the rotation boundary values reopen bit-exactly"
    );
    assert_eq!(
        object.scale.map(f32::to_bits),
        scale.map(f32::to_bits),
        "the scale boundary values reopen bit-exactly"
    );
    assert_eq!(
        object.rotation[2].to_bits(),
        (-0.0f32).to_bits(),
        "the signed zero survives the round trip as its own bits"
    );
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(
        scene_content_bytes(&mut audit),
        stored.encode(),
        "the head content is exactly the document's bytes"
    );
    drop(audit);
    reopened.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (the ladder's step 3, the parent value op's whole
/// law set): a real re-parent is a real revision the reopen
/// carries; the same-value set appends nothing (the FA-24 law
/// through the parent comparison); a detach to `None` DROPS
/// the section — a real revision, exactly as a re-parent is;
/// the unknown id and the bad edges (self, dangling,
/// cycle-forming) refuse typed appending nothing; a parent
/// change is not a translation move — no undo pair in-session
/// and no phantom step after the reopen (the step-1/2 recorded
/// choice); and the same-value set on a v1 head is the
/// REQUIRED first v1→v2 upgrade (never suppressed).
#[test]
fn parent_value_edits_follow_the_no_op_law_and_leave_history_honest() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let root_id = service.object().id;
    let child = service
        .create_object("Pallet".to_owned(), [1.0, 0.0, 0.0])
        .unwrap();

    // The unknown id and the bad edges refuse typed (the one
    // admission rule set, mapped), appending nothing.
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    let head = audit.head().unwrap();
    drop(audit);
    let unknown = service.set_object_parent(9, Some(root_id)).unwrap_err();
    assert_eq!(
        unknown,
        ServiceError::Refusal("the scene has no object with ID 9".to_owned())
    );
    let self_parent = service
        .set_object_parent(child, Some(child))
        .unwrap_err()
        .to_string();
    assert!(
        self_parent.contains("self-parent"),
        "the self-parent is the admission's own error: {self_parent}"
    );
    let dangling = service
        .set_object_parent(child, Some(99))
        .unwrap_err()
        .to_string();
    assert!(
        dangling.contains("dangling-parent"),
        "the dangling parent is the admission's own error: {dangling}"
    );
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(audit.head().unwrap(), head, "the refusals appended nothing");
    drop(audit);

    // The real re-parent: a real revision, durable and carried
    // by the reopen.
    let parented = service.set_object_parent(child, Some(root_id)).unwrap();
    assert!(parented.changed);
    assert!(matches!(
        parented.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    assert_eq!(service.object_with(child).unwrap().parent, Some(root_id));
    let stored = service.document().clone();
    service.close().unwrap();
    let mut reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(reopened.document(), &stored);
    assert_eq!(reopened.object_with(child).unwrap().parent, Some(root_id));
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(
        scene_content_bytes(&mut audit),
        stored.encode(),
        "the head content is exactly the document's bytes"
    );
    drop(audit);

    // The no-op: setting the SAME parent appends nothing (the
    // FA-24 law, the same receipt shape).
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    let head = audit.head().unwrap();
    drop(audit);
    let no_op = reopened.set_object_parent(child, Some(root_id)).unwrap();
    assert!(!no_op.changed, "the equal-value parent set is a no-op");
    assert_eq!(no_op.durability, None);
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(audit.head().unwrap(), head, "the no-op appended nothing");
    drop(audit);

    // The cycle-forming edge: parenting the ROOT to its own
    // child would close the ring — refused typed, appending
    // nothing.
    let cycle = reopened
        .set_object_parent(root_id, Some(child))
        .unwrap_err()
        .to_string();
    assert!(
        cycle.contains("parent-cycle"),
        "the cycle-forming parent is the forest rule's own error: {cycle}"
    );
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(
        audit.head().unwrap(),
        head,
        "the cycle refusal appended nothing"
    );
    drop(audit);

    // The detach: `None` DROPS the section from the successor's
    // bytes — a real revision (the absent-when-None law), not a
    // suppressed edit.
    let detached = reopened.set_object_parent(child, None).unwrap();
    assert!(
        detached.changed,
        "the detach-to-root is a real revision — the section drops"
    );
    assert!(matches!(
        detached.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    assert_eq!(reopened.object_with(child).unwrap().parent, None);
    reopened.close().unwrap();
    let detached_reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(detached_reopened.object_with(child).unwrap().parent, None);
    detached_reopened.close().unwrap();

    // History honesty (the #211 lesson, carried through
    // P0-EDITOR-2's whole-document walk): the parent edits recover
    // as the COMBINED Reparent ops — the recorded parent ref and
    // local triple restore together, never a phantom
    // translation-only pair (and never invisible: the base tree's
    // first-object projection dropped a non-first object's parent
    // edits entirely, so this chain recovered nothing).
    #[cfg(feature = "presentation")]
    {
        let mut service = ProjectService::open(&dir).unwrap();
        assert_eq!(
            service.undo_depth(),
            3,
            "the attach, the detach, and the create each recover as their own op"
        );
        // Newest first: the detach's inverse restores the parent
        // edge and the local together, bit-exactly.
        let step = service.undo().unwrap();
        assert_eq!(step.object, Some(child));
        assert_eq!(
            service.object_with(child).unwrap().parent,
            Some(root_id),
            "the detach's inverse restored the parent edge"
        );
        assert_eq!(
            service.object_with(child).unwrap().translation,
            [1.0, 0.0, 0.0],
            "the recorded local restored verbatim"
        );
        // An in-session parent edit mints no pair (the hub's record
        // seam owns the in-session op — and the same-parent set
        // here is the identity no-op besides).
        service.set_object_parent(child, Some(root_id)).unwrap();
        assert_eq!(
            service.undo_depth(),
            2,
            "the in-session parent edit minted no pair"
        );
        service.close().unwrap();
        let reopened = ProjectService::open(&dir).unwrap();
        assert_eq!(
            reopened.undo_depth(),
            4,
            "the reopened walk serves the parent edits and the undo's own inverse append"
        );
        assert_eq!(reopened.object_with(child).unwrap().parent, Some(root_id));
        reopened.close().unwrap();
    }

    // The v1-head leg: the same-value set (None -> absent) on a
    // migrated head is the REQUIRED first v1→v2 upgrade — a
    // real revision (the FA-24 law through the new seam).
    let v1_dir = root.join("v1-route");
    create_v1_project(&v1_dir, &[[1.25, 0.0, -1.5]]);
    let mut service = ProjectService::open(&v1_dir).unwrap();
    let id = service.object().id;
    let mut audit = SqliteMedium::open_read_only(v1_dir.join("store.db")).unwrap();
    let v1_head = audit.head().unwrap();
    drop(audit);
    let upgrade = service.set_object_parent(id, None).unwrap();
    assert!(upgrade.changed, "the v1 head's first scene event is real");
    assert!(matches!(
        upgrade.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    let mut audit = SqliteMedium::open_read_only(v1_dir.join("store.db")).unwrap();
    assert_ne!(
        audit.head().unwrap(),
        v1_head,
        "the equal-value set on a v1 head appended the upgrade revision"
    );
    assert_eq!(
        scene_content_bytes(&mut audit),
        service.document().encode(),
        "the head content is now the v2 form"
    );
    drop(audit);
    // And the stored value now no-ops.
    let repeated = service.set_object_parent(id, None).unwrap();
    assert!(!repeated.changed);
    service.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (the unified bit-exact no-op law, the #226 hazard's
/// step-3 arm — pinned at the raw-save door): a candidate
/// differing from the head ONLY in a parent edge is a REAL
/// revision, never a suppressed edit — an incomplete
/// `SceneDocument::same_encoding` (one that omitted the parent
/// comparison) would no-op it away and silently drop it from
/// the journal. The candidates are built through the value
/// seams (identical ids, watermarks, and structure — the
/// successor law admits a VALUE change on the existing
/// objects).
#[test]
fn parent_only_changes_are_real_revisions_through_the_raw_save_door() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let root_id = service.object().id;
    let child = service
        .create_object("Pallet".to_owned(), [1.0, 0.0, 0.0])
        .unwrap();
    service.set_object_parent(child, Some(root_id)).unwrap();
    let stored = service.document().clone();
    service.close().unwrap();
    let mut service = ProjectService::open(&dir).unwrap();
    assert_eq!(service.document(), &stored);

    // The re-parent-only candidate: the ONLY difference is the
    // parent edge (a grandchild chain — the second object
    // re-parented to a THIRD minted object, then that object
    // removed... the simple form: the same two objects, the
    // child detached and re-parented — each edit changes only
    // the parent field).
    let mut detached = stored.clone();
    let mut object = detached.objects()[1].clone();
    object.parent = None;
    detached = detached.with_object(object).unwrap();
    let saved = service.save_document(&detached).unwrap();
    assert!(
        saved.changed,
        "a detach-only edit is a real revision, never a no-op"
    );
    assert!(matches!(
        saved.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    // The re-parent-only candidate: the child re-parented back.
    let mut reparented = service.document().clone();
    let mut object = reparented.objects()[1].clone();
    object.parent = Some(root_id);
    reparented = reparented.with_object(object).unwrap();
    let saved = service.save_document(&reparented).unwrap();
    assert!(
        saved.changed,
        "a re-parent-only edit is a real revision, never a no-op"
    );
    // Every real revision is durable — nothing was swallowed.
    service.close().unwrap();
    let reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(
        reopened.object_with(child).unwrap().parent,
        Some(root_id),
        "the parent-only revisions reopened as their final value"
    );
    reopened.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (the ladder's step 3, the in-use removal — the
/// remove_definition precedent): an object another object
/// parents to refuses removal (the successor would strand the
/// children's parent edges — a document whose decode refuses),
/// the refusal appends nothing, and the removal proceeds once
/// the child detaches; the reopened project holds the honest
/// post-removal state, and the D3 restore primitive re-admits
/// the removed object with a legal parent edge.
#[test]
fn remove_object_refuses_while_parented_to() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let root_id = service.object().id;
    let child = service
        .create_object("Pallet".to_owned(), [1.0, 0.0, 0.0])
        .unwrap();
    service.set_object_parent(child, Some(root_id)).unwrap();
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    let head = audit.head().unwrap();
    drop(audit);

    // The in-use refusal: the parented-to object refuses the
    // removal, appending nothing.
    let refusal = service.remove_object(root_id).unwrap_err();
    assert_eq!(
        refusal,
        ServiceError::Refusal(
            "the object 1 is parented to by another object (detach the children first)".to_owned()
        )
    );
    let mut audit = SqliteMedium::open_read_only(dir.join("store.db")).unwrap();
    assert_eq!(
        audit.head().unwrap(),
        head,
        "the in-use refusal appended nothing"
    );
    drop(audit);

    // Detached, the removal proceeds — and the D3 restore
    // primitive re-admits the removed object with a LEGAL
    // parent edge (the child re-parented to the restored
    // root).
    service.set_object_parent(child, None).unwrap();
    let removed = service.remove_object(root_id).unwrap();
    assert_eq!(removed.id, root_id);
    service.restore_object(removed).unwrap();
    service.set_object_parent(child, Some(root_id)).unwrap();
    service.close().unwrap();
    let reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(reopened.objects().len(), 2);
    assert_eq!(reopened.object_with(child).unwrap().parent, Some(root_id));
    reopened.close().unwrap();
    remove_scratch_root(&root);
}

/// journal.rs:312's pattern, verbatim in shape (the audit's own
/// unrelated-record fixture — the FA-07 batteries' K dial).
fn append_unrelated_records(dir: &Path, count: usize) {
    use engine_persist::{AppendOutcome, RevisionRecord};
    let mut medium = SqliteMedium::open_existing(dir.join("store.db")).unwrap();
    let mut head = medium
        .head()
        .unwrap()
        .expect("a created project has a head");
    for step in 0..count {
        let epoch = medium.read_record(&head).unwrap().epoch;
        let record = RevisionRecord::regular(head, epoch, 10_000 + step as u64)
            .with_idempotency_key(format!("postrust/test-history-noise/{step}").into_bytes());
        head = match medium.append(&record, &[], Some(head)).unwrap() {
            AppendOutcome::Accepted { id, .. } => id,
            other => panic!("the unrelated append must be accepted: {other:?}"),
        };
    }
}

/// The FA-07 K-slope battery (the RED witness at base 64766cfb
/// measured this invariant through the then-production walk and
/// FAILED at [4, 20, 260] — the audited 1/17/257 class; evidence
/// ~/.local/state/opencode/fa07-evidence/red-at-base-64766cfb.txt;
/// the pre-remediation head b7d5c8de additionally failed the forged
/// prior-revision witness — red-prior-revision-at-b7d5c8de.txt):
/// the latest-document lookup's record reads are FLAT in unrelated
/// history. The measurement drives the production seam
/// `ProjectService::load_document` delegates to (the session's
/// walk-proven facts + the at-rest re-verification), and the reads
/// are the medium's own deterministic counters, never asserted.
#[test]
fn fa07_latest_document_lookup_reads_are_flat_in_unrelated_history() {
    let mut reads = Vec::new();
    for unrelated in [0usize, 16, 256] {
        let root = scratch_root();
        let dir = root.join("project");
        let service = ProjectService::create(&dir).unwrap();
        let born = service.document().encode();
        service.close().unwrap();
        append_unrelated_records(&dir, unrelated);
        // The open's mandatory walk proves the session anchor (the
        // observed head and the newest scene record under it); the
        // production lookup then serves from those facts.
        let service = ProjectService::open(&dir).unwrap();
        let (served, report) = crate::app::scene::load_latest_document(
            &dir.join("store.db"),
            &service.latest,
            &service.authority_row,
            &DOCUMENT_DECODE_LIMITS,
        )
        .unwrap();
        assert_eq!(
            report.path,
            crate::app::scene::LatestLookupPath::Anchored,
            "the session anchor serves the lookup"
        );
        assert_eq!(served.encode(), born, "the same authored bytes at every K");
        // The public API delegates to the same seam.
        assert_eq!(service.load_document().unwrap().encode(), born);
        reads.push(report.record_reads);
        drop(service);
        remove_scratch_root(&root);
    }
    assert!(
        reads.iter().all(|count| *count <= 2) && reads[1] == reads[2],
        "the latest-document lookup's reads are a CONSTANT bounded by the head \
         record and the named scene record, never growing with unrelated history \
         (measured {reads:?} at K=0/16/256 — K=0 reads one fewer because the head \
         IS the named scene record)"
    );
    assert_eq!(
        reads[1], 2,
        "the anchored lookup reads exactly the head record and the named scene record"
    );
}

/// The acceptance's same-authored-bytes law at every K, over all
/// three audited scenarios: the v2 born document, the runtime-only
/// legacy root (the walk-proven absence — zero record reads), and
/// the v1 migrated head. The anchored document must be
/// byte-identical to the verified walk's own selection.
#[test]
fn fa07_the_anchor_serves_the_same_authored_bytes_at_every_k() {
    for unrelated in [0usize, 16, 256] {
        // ---- the v2 born document.
        let root = scratch_root();
        let dir = root.join("project");
        let service = ProjectService::create(&dir).unwrap();
        let born = service.document().encode();
        service.close().unwrap();
        append_unrelated_records(&dir, unrelated);
        let service = ProjectService::open(&dir).unwrap();
        let (served, report) = crate::app::scene::load_latest_document(
            &dir.join("store.db"),
            &service.latest,
            &service.authority_row,
            &DOCUMENT_DECODE_LIMITS,
        )
        .unwrap();
        assert_eq!(report.path, crate::app::scene::LatestLookupPath::Anchored);
        assert_eq!(served.encode(), born);
        drop(service);
        remove_scratch_root(&root);

        // ---- the runtime-only legacy root: no scene-family
        // revision exists; the walk-proven absence serves the
        // recovery default with ZERO record reads, matching the
        // verified walk's own unfounded selection.
        let root = scratch_root();
        let dir = root.join("project");
        let runtime = crate::app::ProjectRuntime::create(&dir).unwrap();
        runtime.close().unwrap();
        append_unrelated_records(&dir, unrelated);
        let default_bytes = SceneDocument::from_v1_object(&SceneObject::default())
            .unwrap()
            .encode();
        let service = ProjectService::open(&dir).unwrap();
        // The unfounded form NEVER serves flat (an absence claim has
        // no bounded sound re-verification): the walked fallback
        // establishes the recovery default exactly as the
        // pre-locator lookup did.
        let (served, report) = crate::app::scene::load_latest_document(
            &dir.join("store.db"),
            &service.latest,
            &service.authority_row,
            &DOCUMENT_DECODE_LIMITS,
        )
        .unwrap();
        assert_eq!(
            report.path,
            crate::app::scene::LatestLookupPath::Walk,
            "the absence claim always takes the walked fallback"
        );
        assert_eq!(served.encode(), default_bytes);
        drop(service);
        remove_scratch_root(&root);

        // ---- the v1 migrated head: the anchor names the v1 scene
        // record; the served document is its explicit migration,
        // byte-identical to the verified walk's selection.
        let root = scratch_root();
        let dir = root.join("project");
        create_v1_project(&dir, &[[4.0, 0.0, 0.0]]);
        append_unrelated_records(&dir, unrelated);
        let (mut walk_medium, record) = SqliteMedium::open_read_only_with_latest(
            dir.join("store.db"),
            crate::app::scene::SCENE_FAMILY.as_bytes(),
        )
        .unwrap();
        let walked = match crate::app::scene::decode_document_record(
            &mut walk_medium,
            record,
            &DOCUMENT_DECODE_LIMITS,
        )
        .unwrap()
        {
            crate::app::scene::DocumentHead::Document(document)
            | crate::app::scene::DocumentHead::Migrated(document) => document,
            crate::app::scene::DocumentHead::Unfounded(_) => panic!("a v1 project has a head"),
        };
        drop(walk_medium);
        let service = ProjectService::open(&dir).unwrap();
        let (served, report) = crate::app::scene::load_latest_document(
            &dir.join("store.db"),
            &service.latest,
            &service.authority_row,
            &DOCUMENT_DECODE_LIMITS,
        )
        .unwrap();
        assert_eq!(
            report.path,
            crate::app::scene::LatestLookupPath::Anchored,
            "a migrated head is served by the anchor (its own domain decoder)"
        );
        // The bounded constant (the head record plus the named scene
        // record — one fewer when the head IS the named record).
        assert!(report.record_reads <= 2);
        assert_eq!(served.encode(), walked.encode());
        drop(service);
        remove_scratch_root(&root);
    }
}

/// The compatible historical lookup + the unproven-facts case: a
/// lookup with no walk-proven anchor (the pre-locator shape — every
/// chain ever written serves here) is served by the mandatory
/// verified walk — the legacy cost, with its honest measured slope —
/// and the service open's own walk establishes the anchor.
#[test]
fn fa07_unproven_facts_fall_back_to_the_verified_walk_and_the_open_proves_them() {
    let mut reads = Vec::new();
    for unrelated in [0usize, 256] {
        let root = scratch_root();
        let dir = root.join("project");
        create_v1_project(&dir, &[[2.0, 0.0, 0.0]]);
        append_unrelated_records(&dir, unrelated);
        // No service boundary has opened this project: no walk has
        // proven any anchor — the pre-locator compatibility shape.
        let unproven = crate::app::scene::LatestSceneFacts {
            proven_head: engine_persist::Hash::ZERO,
            scene: None,
        };
        let (served, report) = crate::app::scene::load_latest_document(
            &dir.join("store.db"),
            &unproven,
            &[],
            &DOCUMENT_DECODE_LIMITS,
        )
        .unwrap();
        assert_eq!(
            report.path,
            crate::app::scene::LatestLookupPath::Walk,
            "unproven facts degrade to the verified walk"
        );
        reads.push(report.record_reads);
        // The walk's own answer, bit-compared.
        let (mut walk_medium, record) = SqliteMedium::open_read_only_with_latest(
            dir.join("store.db"),
            crate::app::scene::SCENE_FAMILY.as_bytes(),
        )
        .unwrap();
        let walked = match crate::app::scene::decode_document_record(
            &mut walk_medium,
            record,
            &DOCUMENT_DECODE_LIMITS,
        )
        .unwrap()
        {
            crate::app::scene::DocumentHead::Document(document)
            | crate::app::scene::DocumentHead::Migrated(document) => document,
            crate::app::scene::DocumentHead::Unfounded(_) => panic!("a v1 project has a head"),
        };
        drop(walk_medium);
        assert_eq!(served.encode(), walked.encode());
        // The service open's walk proves the anchor.
        let service = ProjectService::open(&dir).unwrap();
        let (proven, report) = crate::app::scene::load_latest_document(
            &dir.join("store.db"),
            &service.latest,
            &service.authority_row,
            &DOCUMENT_DECODE_LIMITS,
        )
        .unwrap();
        assert_eq!(report.path, crate::app::scene::LatestLookupPath::Anchored);
        assert_eq!(proven.encode(), walked.encode());
        drop(service);
        remove_scratch_root(&root);
    }
    assert_eq!(
        reads[1] - reads[0],
        256,
        "the fallback walk's honest slope: one record read per unrelated revision (measured {reads:?})"
    );
}

/// THE RECENCY WITNESS (the review's BLOCKER, at its remediated
/// shape): once a NEWER scene revision exists above the facts'
/// scene record — a foreign scene append moving the head — the
/// lookup must NEVER serve the facts' record as latest. The head
/// drift degrades to the walk, which selects the NEWEST family
/// record; the same holds for an uncertain append (`Unknown`:
/// installed → the head drifts and the walk reconciles; not
/// installed → the head holds and the facts remain the proven
/// truth — pinned by `unknown_outcomes_are_real_sqlite_commit_windows`).
#[test]
fn fa07_a_newer_scene_revision_never_serves_stale_facts() {
    let root = scratch_root();
    let dir = root.join("project");
    let service = ProjectService::create(&dir).unwrap();
    let born = service.document().encode();
    drop(service);
    // The OLD facts, captured BEFORE the newer scene revision lands
    // (a walk over the born document's state: its head and its
    // scene record).
    let (walk_medium, record) = SqliteMedium::open_read_only_with_latest(
        dir.join("store.db"),
        crate::app::scene::SCENE_FAMILY.as_bytes(),
    )
    .unwrap();
    let prior_scene = record.as_ref().unwrap().id();
    let prior_content = record.unwrap().content_refs[0];
    let stale_head = walk_medium.verified_head().unwrap();
    let authority = walk_medium.authority_row_bytes().unwrap().unwrap();
    drop(walk_medium);
    // A second, NEWER scene revision through the frozen v1 seam on
    // the closed project (the review's prior-revision attack
    // material, now on the OTHER side: the facts name the OLD
    // revision and the chain moved above it).
    {
        let mut medium = SqliteMedium::open_existing(dir.join("store.db")).unwrap();
        let object = SceneObject {
            translation: [6.0, 0.0, 0.0],
            ..SceneObject::default()
        };
        crate::app::scene::save(&mut medium, &object, 77).unwrap();
        drop(medium);
    }
    let stale_facts = crate::app::scene::LatestSceneFacts {
        proven_head: stale_head,
        scene: Some((prior_scene, prior_content)),
    };
    let (served, report) = crate::app::scene::load_latest_document(
        &dir.join("store.db"),
        &stale_facts,
        &authority,
        &DOCUMENT_DECODE_LIMITS,
    )
    .unwrap();
    assert_eq!(
        report.path,
        crate::app::scene::LatestLookupPath::Walk,
        "stale facts never serve once the head moved"
    );
    assert_ne!(
        served.encode(),
        born,
        "the NEWEST scene revision serves — never the stale facts' record"
    );
    // And the in-session shape: an open service whose head drifts
    // under it (a rogue writer bypassing the journal lock) also
    // degrades to the walk and serves the newest revision.
    let service = ProjectService::open(&dir).unwrap();
    {
        let mut medium = SqliteMedium::open_existing(dir.join("store.db")).unwrap();
        let object = SceneObject {
            translation: [8.0, 0.0, 0.0],
            ..SceneObject::default()
        };
        crate::app::scene::save(&mut medium, &object, 78).unwrap();
        drop(medium);
    }
    let durable = service.load_document().unwrap();
    assert_ne!(
        durable.encode(),
        born,
        "the newest revision serves through the service"
    );
    drop(service);
    remove_scratch_root(&root);
}

/// The invalid-anchor shapes (the review's forged-locator classes at
/// their remediated form — facts that fail re-verification): facts
/// naming a nonexistent record, a real record outside the scene
/// family, a mismatched content commitment, a nonexistent head
/// record, and a wrong authority-row copy — every shape degrades to
/// the walk and stays correct. The positive control: the exact
/// walked truth serves.
#[test]
fn fa07_facts_that_fail_reverification_fall_back() {
    let root = scratch_root();
    let dir = root.join("project");
    let service = ProjectService::create(&dir).unwrap();
    let born = service.document().encode();
    drop(service);
    let service = ProjectService::open(&dir).unwrap();
    // The walked truth (the positive control's material) and a real
    // non-scene record for the wrong-family shape.
    let (walk_medium, record) = SqliteMedium::open_read_only_with_latest(
        dir.join("store.db"),
        crate::app::scene::SCENE_FAMILY.as_bytes(),
    )
    .unwrap();
    let scene_record = record.as_ref().unwrap().id();
    let scene_content = record.unwrap().content_refs[0];
    let proven_head = walk_medium.verified_head().unwrap();
    let authority = walk_medium.authority_row_bytes().unwrap().unwrap();
    drop(walk_medium);
    let unrelated_record = {
        let mut medium = SqliteMedium::open_existing(dir.join("store.db")).unwrap();
        let mut id = medium.head().unwrap().unwrap();
        loop {
            let record = medium.read_record(&id).unwrap();
            let is_scene = record
                .idempotency_key
                .as_deref()
                .is_some_and(|key| key.starts_with(crate::app::scene::SCENE_FAMILY.as_bytes()));
            if !is_scene {
                break id;
            }
            id = record.parent.expect("the chain reaches non-scene records");
        }
    };
    drop(service);

    let lookup = |facts: &crate::app::scene::LatestSceneFacts, authority: &[u8]| {
        crate::app::scene::load_latest_document(
            &dir.join("store.db"),
            facts,
            authority,
            &DOCUMENT_DECODE_LIMITS,
        )
        .unwrap()
    };
    let facts = |scene: Option<(engine_persist::Hash, engine_persist::Hash)>| {
        crate::app::scene::LatestSceneFacts { proven_head, scene }
    };
    let bogus = hash_object(b"a record that does not exist");
    let invalid_shapes = [
        facts(Some((bogus, bogus))),
        facts(Some((unrelated_record, hash_object(b"anything")))),
        facts(Some((scene_record, engine_persist::Hash::ZERO))),
        facts(None),
    ];
    for invalid in &invalid_shapes {
        let (served, report) = lookup(invalid, &authority);
        assert_eq!(
            report.path,
            crate::app::scene::LatestLookupPath::Walk,
            "facts that fail re-verification never serve ({invalid:?})"
        );
        assert_eq!(served.encode(), born, "the fallback stays correct");
    }
    // A nonexistent head record degrades identically.
    let headless = crate::app::scene::LatestSceneFacts {
        proven_head: bogus,
        scene: Some((scene_record, scene_content)),
    };
    let (served, report) = lookup(&headless, &authority);
    assert_eq!(report.path, crate::app::scene::LatestLookupPath::Walk);
    assert_eq!(served.encode(), born);
    // A wrong authority-row copy (the post-walk tamper shape — the
    // comparison is symmetric) degrades identically.
    let (served, report) = lookup(&facts(Some((scene_record, scene_content))), b"not the row");
    assert_eq!(report.path, crate::app::scene::LatestLookupPath::Walk);
    assert_eq!(served.encode(), born);
    // The positive control: the exact walked truth serves flat (the
    // head record plus the named scene record — one fewer when the
    // head IS the named record, this project's shape after create).
    let (served, report) = lookup(&facts(Some((scene_record, scene_content))), &authority);
    assert_eq!(report.path, crate::app::scene::LatestLookupPath::Anchored);
    assert!(report.record_reads <= 2);
    assert_eq!(served.encode(), born);
    remove_scratch_root(&root);
}

/// The publication cost, recorded separately (the acceptance's own
/// accounting): an accepted save re-establishes the anchor from the
/// append's own receipt at ZERO additional record reads — the one
/// record read on the publication path is the pre-existing
/// parent-epoch check — and the re-anchored lookup serves the saved
/// document's bytes (the scene record IS the head: one record read).
#[test]
fn fa07_a_save_reanchors_at_zero_additional_record_reads() {
    let root = scratch_root();
    let dir = root.join("project");
    let service = ProjectService::create(&dir).unwrap();
    let born_root = service.root().to_path_buf();
    drop(service);
    let mut service = ProjectService::open(&born_root).unwrap();
    let before = service.writer.walk_stats().direct_record_reads;
    let mut object = service.object().clone();
    object.translation = [7.0, 0.0, 0.0];
    let next = service.document().with_object(object).unwrap();
    let receipt = service.save_document(&next).unwrap();
    assert!(receipt.changed);
    let after = service.writer.walk_stats().direct_record_reads;
    assert_eq!(
        after - before,
        1,
        "the publication path reads exactly the parent-epoch record; the anchor adds none"
    );
    let (served, report) = crate::app::scene::load_latest_document(
        &dir.join("store.db"),
        &service.latest,
        &service.authority_row,
        &DOCUMENT_DECODE_LIMITS,
    )
    .unwrap();
    assert_eq!(report.path, crate::app::scene::LatestLookupPath::Anchored);
    assert_eq!(report.record_reads, 1, "the new scene record is the head");
    assert_eq!(served.encode(), next.encode());
    service.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (Phase 1, slice d — the reparenting ruling's requirement
/// 8, the MEASURED numerical boundary of the world-preserving
/// recompute): at ROOM SCALE the round trip is EXACT (the composed
/// world returns bit-identically — the chain-sum arithmetic stays
/// on the f32 grid); at larger magnitudes the cancellation error of
/// the re-association grows with the ulp of the chain's
/// intermediates (MEASURED: a representative 1e6-scale chain with
/// opposite-sign ancestors round-trips one ulp off, 0.03125), and
/// the deterministic tolerance REFUSES the op typed — installing
/// NOTHING — once that error crosses
/// [`REPARENT_WORLD_TOLERANCE`]; the overflow arm (requirement 7)
/// refuses a recompute that leaves the finite domain BEFORE any
/// successor is built. The boundary the measurements pin: the
/// tolerance admits every reparent whose chain arithmetic stays
/// within the ~2^14 room-scale band (ulp/2 < 1e-3); beyond it the
/// refusal names the boundary (the policy PROPOSED for the owner's
/// ratification — the bound is on the ERROR, never on coordinates).
#[test]
fn author1_d_the_reparent_world_preservation_boundary_is_measured() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let parent = service
        .create_object("Parent".to_owned(), [2.0, 0.0, 1.0])
        .unwrap();
    let child = service
        .create_object("Child".to_owned(), [3.5, 0.0, 1.25])
        .unwrap();

    // ROOM SCALE: the attach preserves the world EXACTLY (the
    // offset local recomputes on the grid, and the re-composed
    // world returns bit-identically).
    service.set_object_parent(child, Some(parent)).unwrap();
    assert_eq!(
        service
            .object_with(child)
            .unwrap()
            .translation
            .map(f32::to_bits),
        [1.5, 0.0, 0.25].map(f32::to_bits),
        "the local recomputed to the exact offset"
    );
    let world = crate::app::scene::composed_world_translation(service.objects(), child).unwrap();
    assert_eq!(
        world.map(f32::to_bits),
        [3.5, 0.0, 1.25].map(f32::to_bits),
        "the room-scale round trip is bit-exact"
    );
    // The detach round-trips back exactly (the world becomes the
    // local again).
    service.set_object_parent(child, None).unwrap();
    assert_eq!(
        service
            .object_with(child)
            .unwrap()
            .translation
            .map(f32::to_bits),
        [3.5, 0.0, 1.25].map(f32::to_bits),
        "the detach restores the world as the local, exactly"
    );

    // THE MEASURED CANCELLATION (the ruling's drift, quantified): a
    // representative large-magnitude attach — opposite-sign
    // coordinates at the 1e5–1e6 scale, where the local recompute
    // (world − parent) leaves the f32 grid and the re-compose
    // rounds a material distance off. The measured round trip is
    // printed for the record; the service refuses the attach typed
    // (the tolerance), installing NOTHING.
    let far_moved = service
        .create_object("Far Moved".to_owned(), [458_890.6, 0.0, 0.0])
        .unwrap();
    let far_anchor = service
        .create_object("Far Anchor".to_owned(), [-424_124.5, 0.0, 0.0])
        .unwrap();
    let (world_old, anchor): (f32, f32) = (458_890.6, -424_124.5);
    let round_trip = {
        let local = world_old - anchor;
        let world = local + anchor;
        println!(
            "measured cancellation: local {local:?} round-trip world {world:?} error {:?}",
            (world - world_old).abs()
        );
        world
    };
    assert!(
        (round_trip - world_old).abs() > super::edits::REPARENT_WORLD_TOLERANCE,
        "the representative attach's cancellation is material (an f32 grid step at the 1e6 scale)"
    );
    let refusal = service
        .set_object_parent(far_moved, Some(far_anchor))
        .unwrap_err()
        .to_string();
    assert!(
        refusal.contains("cannot preserve the world position"),
        "the tolerance refusal names the boundary: {refusal}"
    );
    assert_eq!(
        service.object_with(far_moved).unwrap().parent,
        None,
        "the refused op installed nothing (the parent)"
    );
    assert_eq!(
        service
            .object_with(far_moved)
            .unwrap()
            .translation
            .map(f32::to_bits),
        [458_890.6, 0.0, 0.0].map(f32::to_bits),
        "the refused op installed nothing (the local)"
    );

    // THE OVERFLOW ARM (requirement 7): a recompute that leaves the
    // finite domain refuses typed BEFORE any successor is built.
    let huge_negative = service
        .create_object("Huge Negative".to_owned(), [-3.0e38, 0.0, 0.0])
        .unwrap();
    let huge_child = service
        .create_object("Huge Child".to_owned(), [3.0e38, 0.0, 0.0])
        .unwrap();
    let overflow = service
        .set_object_parent(huge_child, Some(huge_negative))
        .unwrap_err()
        .to_string();
    assert!(
        overflow.contains("non-finite"),
        "the overflow arm refuses before mutation: {overflow}"
    );
    assert_eq!(
        service.object_with(huge_child).unwrap().parent,
        None,
        "the overflow refusal installed nothing"
    );
    service.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (C — the owner's third case, the codex probe
/// `local_review_nonfirst_reopen`): the journal recovery diffs WHOLE
/// documents — a non-first object's edits recover as their own undo
/// steps in ACTUAL REVISION ORDER, so the newest revision (the
/// child's reparent) is the FIRST undo offered, never an older
/// first-object move silently served across it; the reparent's
/// inverse restores the parent edge and the local together,
/// bit-exactly. At the base tree the walk projected every revision
/// onto the first object alone, so the child's reparent was
/// invisible and the first undo moved object 1 back while object 2
/// stayed attached (its world silently displaced).
#[test]
fn p0e2_c_multi_object_history_recovers_in_revision_order() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let first = service.object().id;
    let second = service
        .create_object("Child".to_owned(), [3.0, 0.0, 0.0])
        .unwrap();
    service.move_object(first, [2.0, 0.0, 0.0]).unwrap();
    assert!(
        service
            .set_object_parent(second, Some(first))
            .unwrap()
            .changed
    );
    service.close().unwrap();

    #[cfg_attr(
        not(feature = "presentation"),
        expect(
            unused_mut,
            reason = "the undo walk below is the presentation composition's alone"
        )
    )]
    let mut service = ProjectService::open(&dir).unwrap();
    // The recovery + undo walk is the presentation composition's
    // history surface (the headless service battery runs the same
    // open without it).
    #[cfg(feature = "presentation")]
    {
        assert_eq!(
            service.undo_depth(),
            3,
            "the move, the reparent, and the create each recover (their own steps)"
        ); // The FIRST undo is the NEWEST revision — the child's reparent,
        // restored parent + local together, bit-exactly.
        let step = service.undo().unwrap();
        assert!(step.applied);
        assert_eq!(
            step.object,
            Some(second),
            "the newest revision is the child's reparent (never an older move across it)"
        );
        assert_eq!(service.object_with(second).unwrap().parent, None);
        assert_eq!(
            service.object_with(second).unwrap().translation,
            [3.0, 0.0, 0.0],
            "the reparent's inverse restored the recorded local bit-exactly"
        );
        assert_eq!(
            service.object_with(first).unwrap().translation,
            [2.0, 0.0, 0.0],
            "the older move is untouched by the reparent's undo"
        );
        // The SECOND undo is the first object's move.
        let step = service.undo().unwrap();
        assert!(step.applied);
        assert_eq!(step.object, Some(first));
        assert_eq!(
            service.object_with(first).unwrap().translation,
            [0.0, 0.0, 0.0],
            "the move's inverse restored the born translation"
        );
        // The THIRD undo is the create itself — its own structural op
        // (the undo REMOVES the minted object).
        let step = service.undo().unwrap();
        assert!(step.applied);
        assert_eq!(step.object, Some(second));
        assert!(
            service.object_with(second).is_none(),
            "the create's inverse removed the minted object"
        );
        assert!(!service.can_undo(), "the recovered history drained exactly");
    }
    service.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (TRS-EXP item 3, RED — the stuck repair history, the
/// handoff's verified repro): a legacy zero-scale save (the
/// permissive raw door) repaired through the value op mints
/// `SceneOp::Scale{before: [0,1,1]}`; the undo re-enters the
/// op-kind-agnostic zero door and refuses — the history STUCK at
/// the repair forever (the second undo the same refusal; nothing
/// before the repair reachable). The repair-i law (item 3 of the
/// ratified brief) restores the recorded preimage verbatim through
/// the HISTORY route alone — this witness pins the defect the
/// implementation closes.
#[cfg(feature = "presentation")]
#[test]
fn trsexp_i3_the_repair_undo_restores_the_recorded_zero_preimage() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let id = service.object().id;
    // An EARLIER unrelated history entry below the legacy state
    // (the matrix arm: the walk must continue past the repair to
    // it).
    service.move_object(id, [2.0, 0.0, 0.0]).unwrap();
    // The legacy zero-scale state: the permissive raw door (the
    // ONLY way the fixture enters — the edit doors refuse new
    // zeroes, correctly).
    let zero = {
        let mut object = service.object_with(id).unwrap().clone();
        object.scale = [0.0, 1.0, 1.0];
        object
    };
    let edited = service.document().with_object(zero).unwrap();
    service.save_document(&edited).unwrap();
    // The repair: a nonzero value through the value op.
    service.set_object_scale(id, [1.0, 1.0, 1.0]).unwrap();
    // THE UNDO: restores the EXACT recorded preimage [0, 1, 1]
    // (the history-only restoration — the value door still refuses
    // NEW zero edits) and the history continues to the earlier
    // unrelated entry below.
    let step = service.undo().unwrap();
    assert!(step.applied, "the repair's undo applied");
    assert_eq!(step.object, Some(id));
    assert_eq!(
        service.object_with(id).unwrap().scale,
        [0.0, 1.0, 1.0],
        "the history route restored the recorded preimage verbatim (including the \
         zero axis)"
    );
    // The SECOND undo: the earlier unrelated history (the move
    // below the legacy state) — the walk is NOT stuck at the
    // repair.
    let step = service.undo().unwrap();
    assert!(step.applied, "the history continues past the repair");
    assert_eq!(step.object, Some(id));
    assert_eq!(
        service.object_with(id).unwrap().translation,
        [0.0, 0.0, 0.0],
        "the earlier unrelated move's inverse applied (the walk reached past the \
         repair)"
    );
    // The REDOS (the LIFO branch): the move's forward first, then
    // the repair's after-value.
    let step = service.redo().unwrap();
    assert!(step.applied, "the move's forward re-applied");
    assert_eq!(
        service.object_with(id).unwrap().translation,
        [2.0, 0.0, 0.0],
        "the earlier unrelated move's forward restored"
    );
    let step = service.redo().unwrap();
    assert!(step.applied);
    assert_eq!(
        service.object_with(id).unwrap().scale,
        [1.0, 1.0, 1.0],
        "the redo re-applied the repair"
    );
    service.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (TRS-EXP item 3 — the repair-i matrix): the full
/// ratified-brief list around the history-only restoration —
/// signed zero and multiple zero axes restore verbatim (the
/// history route's own form, the equality-zero law); the REOPEN
/// and the recovered journal history serve the same restoration
/// (the walk's Scale arm routes through the history path too);
/// the FAILED WRITE retains the op (the history unchanged); and
/// ORDINARY EDITING never manufactures an invalid scale (the
/// public doors still refuse every zero shape, the standing law).
#[cfg(feature = "presentation")]
#[test]
fn trsexp_i3_the_repair_restoration_matrix() {
    let root = scratch_root();
    // SIGNED ZERO + MULTIPLE ZERO AXES: the recorded preimage
    // restores verbatim through the history route.
    {
        let dir = root.join("signed");
        let mut service = ProjectService::create(&dir).unwrap();
        let id = service.object().id;
        let zero = {
            let mut object = service.object_with(id).unwrap().clone();
            object.scale = [-0.0, 0.0, 1.0];
            object
        };
        let edited = service.document().with_object(zero).unwrap();
        service.save_document(&edited).unwrap();
        service.set_object_scale(id, [1.0, 1.0, 1.0]).unwrap();
        service.undo().unwrap();
        assert_eq!(
            service.object_with(id).unwrap().scale.map(f32::to_bits),
            [-0.0f32, 0.0, 1.0].map(f32::to_bits),
            "the signed zero and the second zero axis restored verbatim (the bits)"
        );
        service.close().unwrap();
    }
    // THE REOPEN + THE RECOVERED HISTORY: the journal walk serves
    // the same restoration (the Scale arm's undo across the
    // restart).
    {
        let dir = root.join("recovered");
        let mut service = ProjectService::create(&dir).unwrap();
        let id = service.object().id;
        let zero = {
            let mut object = service.object_with(id).unwrap().clone();
            object.scale = [0.0, 1.0, 1.0];
            object
        };
        let edited = service.document().with_object(zero).unwrap();
        service.save_document(&edited).unwrap();
        service.set_object_scale(id, [2.0, 1.0, 1.0]).unwrap();
        service.close().unwrap();
        let mut reopened = ProjectService::open(&dir).unwrap();
        let step = reopened.undo().unwrap();
        assert!(
            step.applied,
            "the recovered repair pair served across the reopen"
        );
        assert_eq!(
            reopened.object_with(id).unwrap().scale,
            [0.0, 1.0, 1.0],
            "the recovered history restored the recorded zero preimage"
        );
        reopened.close().unwrap();
    }
    // THE FAILED WRITE: the uncertain append refuses the history
    // step AND retains the op (the history unchanged — the
    // restoration is not lost, the retry after reopen serves it).
    {
        let dir = root.join("failed");
        let mut service = ProjectService::create(&dir).unwrap();
        let id = service.object().id;
        let zero = {
            let mut object = service.object_with(id).unwrap().clone();
            object.scale = [0.0, 1.0, 1.0];
            object
        };
        let edited = service.document().with_object(zero).unwrap();
        service.save_document(&edited).unwrap();
        service.set_object_scale(id, [1.0, 1.0, 1.0]).unwrap();
        service
            .enter_uncertain_commit_for_test()
            .expect("the fault armed");
        assert!(service.undo().is_err(), "the failed write refused the step");
        assert_eq!(
            service.undo_depth(),
            1,
            "the history retained the repair op (nothing lost)"
        );
        service.close().unwrap();
    }
    // ORDINARY EDITING NEVER MANUFACTURES an invalid scale: the
    // public doors refuse every zero shape (the standing law,
    // untouched by the history-only exception).
    {
        let dir = root.join("ordinary");
        let mut service = ProjectService::create(&dir).unwrap();
        let id = service.object().id;
        assert!(service.set_object_scale(id, [0.0, 1.0, 1.0]).is_err());
        assert!(service.set_object_scale(id, [1.0, -0.0, 1.0]).is_err());
        assert!(service.set_object_scale(id, [0.0, 0.0, 0.0]).is_err());
        assert_eq!(
            service.object_with(id).unwrap().scale,
            [1.0, 1.0, 1.0],
            "no refusal installed anything"
        );
        service.close().unwrap();
    }
    remove_scratch_root(&root);
}

/// WITNESS (P0-EDITOR-2 PHASE 2 — the owner's item-4 authorized
/// shape: reject newly authored zero scale through all editing
/// paths): every scale EDIT door refuses a zero axis typed (the
/// value op and the inspector's numeric commit — the gesture path
/// already holds at zero, the F landing), while an EXISTING save
/// that carries a zero scale still OPENS unchanged and repairs
/// through the same door (the decode and the raw-save doors stay
/// permissive — the repair is a nonzero value).
#[cfg(feature = "presentation")]
#[test]
fn p0e2_trs_newly_authored_zero_scale_refuses_at_every_edit_door() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let id = service.object().id;
    // The value-op door: every zero-axis shape refuses typed,
    // nothing appended.
    let refusal = service.set_object_scale(id, [0.0, 1.0, 1.0]).unwrap_err();
    assert!(
        refusal.to_string().contains("cannot be zero"),
        "the value op names the singular rule: {refusal}"
    );
    let refusal = service.set_object_scale(id, [2.0, 0.0, 2.0]).unwrap_err();
    assert!(refusal.to_string().contains("cannot be zero"));
    assert_eq!(
        service.object_with(id).unwrap().scale,
        [1.0, 1.0, 1.0],
        "the refused edits installed nothing"
    );
    // The value-op door's control: the nonzero repair through the
    // same door is accepted (the door refuses exactly the zero
    // axis, never the scale itself).
    service.set_object_scale(id, [2.0, 3.0, 4.0]).unwrap();
    // An EXISTING save that carries a zero scale still OPENS
    // unchanged and repairs through the same door (the decode and
    // the raw-save doors stay permissive — the repair is a nonzero
    // value).
    let zero = {
        let mut object = service.object_with(id).unwrap().clone();
        object.scale = [0.0, 1.0, 1.0];
        object
    };
    let edited = service.document().with_object(zero).unwrap();
    service.save_document(&edited).unwrap();
    service.close().unwrap();
    let mut reopened = ProjectService::open(&dir).unwrap();
    assert_eq!(
        reopened.object_with(id).unwrap().scale,
        [0.0, 1.0, 1.0],
        "the existing zero-scale save opens unchanged (the decode stays permissive)"
    );
    reopened
        .set_object_scale(id, [1.0, 1.0, 1.0])
        .unwrap()
        .changed
        .then_some(())
        .expect("the repair through the same door is accepted");
    reopened.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (P0-EDITOR-2 PHASE 2 — the inverse-unavailable
/// refusal): a SINGULAR new parent chain (a zero scale axis up it)
/// makes the world-preserving local underivable — the reparent
/// refuses typed BEFORE any arithmetic (nothing installed), and the
/// repaired parent (a nonzero scale through the edit door) accepts
/// the same reparent.
#[cfg(feature = "presentation")]
#[test]
fn p0e2_trs_a_singular_parent_chain_refuses_the_reparent() {
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let parent = service.object().id;
    let child = service
        .create_object("Child".to_owned(), [1.0, 0.0, 0.0])
        .unwrap();
    // The singular parent: a raw-saved zero scale axis (the edit
    // doors refuse authoring it — the raw save door is the
    // existing-save form).
    let singular = {
        let mut object = service.object_with(parent).unwrap().clone();
        object.scale = [1.0, 0.0, 1.0];
        object
    };
    let edited = service.document().with_object(singular).unwrap();
    service.save_document(&edited).unwrap();
    let refusal = service
        .set_object_parent(child, Some(parent))
        .expect_err("the singular parent chain refuses the reparent");
    assert!(
        refusal.to_string().contains("singular"),
        "the refusal names the inverse-unavailable rule: {refusal}"
    );
    assert_eq!(
        service.object_with(child).unwrap().parent,
        None,
        "the refused op installed nothing"
    );
    assert_eq!(
        service.object_with(child).unwrap().translation,
        [1.0, 0.0, 0.0],
        "the refused op installed NEITHER field"
    );
    // The repair: a nonzero scale through the edit door, then the
    // same reparent accepts (the world preserved within the
    // tolerance — the chain is translation-contributing again).
    service.set_object_scale(parent, [1.0, 1.0, 1.0]).unwrap();
    service.set_object_parent(child, Some(parent)).unwrap();
    assert_eq!(service.object_with(child).unwrap().parent, Some(parent));
    service.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (D — the owner's fourth case, the codex probe
/// `local_review_descendant_world`): the reparent's
/// world-preservation tolerance covers the ENTIRE affected subtree —
/// a descendant whose composed world cannot be preserved within the
/// 1e-3 per-axis tolerance refuses the op ATOMICALLY (nothing
/// installed, descendant locals untouched), never the silent
/// catastrophic displacement the base tree produced (the child at
/// local X = 1 under a subtree rooted at X = 0 reparented under
/// X = 1e8 SNAPPED to 0 — a 1.0 world error through the f32 chain
/// sum). The room-scale control preserves the subtree exactly.
#[test]
fn p0e2_d_a_reparent_preserves_the_whole_subtree_within_the_tolerance() {
    use crate::app::scene::composed_world_translation;
    let root = scratch_root();
    let dir = root.join("project");
    let mut service = ProjectService::create(&dir).unwrap();
    let top = service
        .create_object("Far".to_owned(), [100_000_000.0, 0.0, 0.0])
        .unwrap();
    let middle = service
        .create_object("Middle".to_owned(), [0.0, 0.0, 0.0])
        .unwrap();
    let leaf = service
        .create_object("Leaf".to_owned(), [1.0, 0.0, 0.0])
        .unwrap();
    service.set_object_parent(leaf, Some(middle)).unwrap();
    let before = composed_world_translation(service.objects(), leaf).unwrap();
    assert_eq!(before, [1.0, 0.0, 0.0]);

    // The subtree's root reparents under the far parent: the f32
    // chain cannot preserve the LEAF's world within 1e-3 — the op
    // REFUSES atomically, naming the subtree displacement.
    let refusal = service
        .set_object_parent(middle, Some(top))
        .expect_err("the subtree's displacement exceeds the tolerance");
    assert!(
        refusal.to_string().contains("tolerance"),
        "the refusal names the tolerance boundary: {refusal}"
    );
    assert_eq!(
        service.object_with(middle).unwrap().parent,
        None,
        "the refused op installed nothing"
    );
    assert_eq!(
        service.object_with(middle).unwrap().translation,
        [0.0, 0.0, 0.0],
        "the refused op installed NEITHER field"
    );
    assert_eq!(
        service.object_with(leaf).unwrap().translation,
        [1.0, 0.0, 0.0],
        "the descendant local is untouched"
    );
    let after = composed_world_translation(service.objects(), leaf).unwrap();
    assert!(
        (after[0] - before[0]).abs() <= 1e-3,
        "the refusal preserved the subtree's composed worlds: {after:?}"
    );

    // The room-scale control: the same reparent under a near parent
    // preserves the WHOLE subtree within the tolerance.
    let near = service
        .create_object("Near".to_owned(), [10.0, 0.0, 0.0])
        .unwrap();
    service.set_object_parent(middle, Some(near)).unwrap();
    let after = composed_world_translation(service.objects(), leaf).unwrap();
    assert!(
        (after[0] - before[0]).abs() <= 1e-3,
        "the room-scale reparent preserved the leaf's world: {after:?}"
    );
    assert_eq!(
        service.object_with(leaf).unwrap().translation,
        [1.0, 0.0, 0.0],
        "the accepted reparent kept the descendant local verbatim"
    );
    service.close().unwrap();
    remove_scratch_root(&root);
}
#[cfg(feature = "presentation")]
#[test]
fn review218_scale_fault() {
    let root = scratch_root();
    let dir = root.join("f");
    let mut s = ProjectService::create(&dir).unwrap();
    let id = s.object().id;
    s.set_object_scale(id, [2., 1., 1.]).unwrap();
    let fault = SqliteFaultControl::new().arm(
        SqliteFaultPoint::CommitFailure,
        SqliteFaultAction::InjectError,
    );
    s.writer = SqliteMedium::open_with(
        dir.join("store.db"),
        &SqliteMediumConfig::default(),
        Some(fault),
    )
    .unwrap();
    let before = s.undo_depth();
    let u = s.undo().map(|o| o.applied);
    println!(
        "fault DURING undo={u:?} recovery_required={} depth={before}->{} scale={:?}",
        s.recovery_required(),
        s.undo_depth(),
        s.object().scale
    );
    s.close().unwrap();
    remove_scratch_root(&root);
    assert!(
        !matches!(u, Ok(true)),
        "do not report applied on uncertain commit"
    );
}

/// WITNESS (N2, handoff-21814363 — the uncertain-commit repair's
/// recovery and retry legs): a commit failure armed on the
/// service's own writer DURING a scale undo leaves the step
/// unreported, the history RETAINED, and the write channel closed —
/// and reopen is the reconciliation: the journal head still stores
/// the saved edit (the uncertain inverse never installed), the
/// recovered tail serves the same op, and the RETRIED undo applies
/// it cleanly (with the redo branch behind it). The blocker's own
/// shape, closed end to end.
#[cfg(feature = "presentation")]
#[test]
fn e1_uncertain_commit_during_scale_undo_recovers_and_retries() {
    let root = scratch_root();
    let dir = root.join("f");
    let mut service = ProjectService::create(&dir).unwrap();
    let id = service.object().id;
    service.set_object_scale(id, [2.0, 1.0, 1.0]).unwrap();
    let fault = SqliteFaultControl::new().arm(
        SqliteFaultPoint::CommitFailure,
        SqliteFaultAction::InjectError,
    );
    service.writer = SqliteMedium::open_with(
        dir.join("store.db"),
        &SqliteMediumConfig::default(),
        Some(fault),
    )
    .unwrap();
    // THE FAULT DURING THE UNDO: the step refuses with the raw
    // uncertain outcome, the depth is RETAINED, the known-good
    // value stays visible, and recovery is owed.
    assert_eq!(
        service.undo(),
        Err(ServiceError::Durability(AppendOutcome::Unknown {
            reason: UnknownReason::CommitUncertain
        })),
        "the uncertain step is never reported applied"
    );
    assert_eq!(service.undo_depth(), 1, "the history retained the op");
    assert_eq!(service.in_session_undo_depth(), 1);
    assert!(service.recovery_required(), "the recovery obligation set");
    assert_eq!(
        service.object_with(id).unwrap().scale,
        [2.0, 1.0, 1.0],
        "the in-memory value stays at the last known-good state (the old scale \
         still visible — never a guessed failure)"
    );
    // STOP WRITES: the closed channel refuses the retry and every
    // further write through the same door.
    assert_eq!(
        service.undo(),
        Err(ServiceError::Durability(AppendOutcome::Unknown {
            reason: UnknownReason::CommitUncertain
        })),
        "the closed channel refuses the retry"
    );
    assert_eq!(
        service.set_object_scale(id, [3.0, 1.0, 1.0]),
        Err(ServiceError::Durability(AppendOutcome::Unknown {
            reason: UnknownReason::CommitUncertain
        })),
        "the value door refuses while recovery is owed"
    );
    service.close().unwrap();
    // RECONCILE ON REOPEN: the head stores the SAVED edit (the
    // uncertain inverse never installed), no recovery is owed, and
    // the recovered tail serves the same op.
    let mut recovered = ProjectService::open(&dir).unwrap();
    assert!(!recovered.recovery_required());
    assert_eq!(
        recovered.object_with(id).unwrap().scale,
        [2.0, 1.0, 1.0],
        "the journal head kept the saved edit"
    );
    assert_eq!(recovered.undo_depth(), 1, "the tail recovered the op");
    // THE RETRY: the same step applies on the clean writer.
    let step = recovered.undo().unwrap();
    assert!(step.applied, "the retried undo applied");
    assert_eq!(step.scale, Some([1.0, 1.0, 1.0]));
    assert_eq!(recovered.object_with(id).unwrap().scale, [1.0, 1.0, 1.0]);
    assert!(recovered.can_redo(), "the retry left the redo branch armed");
    let step = recovered.redo().unwrap();
    assert!(step.applied, "the redo re-applied the edit");
    assert_eq!(recovered.object_with(id).unwrap().scale, [2.0, 1.0, 1.0]);
    recovered.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (N2 — the Rotate arm's own leg): the same armed commit
/// fault DURING a rotation undo refuses with the uncertain outcome
/// and retains the history (the arm gained the durability
/// propagation with this repair; at the base it discarded the
/// outcome and reported applied=true).
#[cfg(feature = "presentation")]
#[test]
fn e1_uncertain_commit_during_rotate_undo_retains_history() {
    let root = scratch_root();
    let dir = root.join("f");
    let mut service = ProjectService::create(&dir).unwrap();
    let id = service.object().id;
    service.set_object_rotation(id, [0.4, 0.0, 0.0]).unwrap();
    let fault = SqliteFaultControl::new().arm(
        SqliteFaultPoint::CommitFailure,
        SqliteFaultAction::InjectError,
    );
    service.writer = SqliteMedium::open_with(
        dir.join("store.db"),
        &SqliteMediumConfig::default(),
        Some(fault),
    )
    .unwrap();
    assert_eq!(
        service.undo(),
        Err(ServiceError::Durability(AppendOutcome::Unknown {
            reason: UnknownReason::CommitUncertain
        })),
        "the Rotate arm carries the uncertain outcome (never applied=true)"
    );
    assert_eq!(service.undo_depth(), 1, "the history retained the op");
    assert!(service.recovery_required());
    assert_eq!(
        service.object_with(id).unwrap().rotation,
        [0.4, 0.0, 0.0],
        "the known-good rotation stays visible"
    );
    service.close().unwrap();
    let mut recovered = ProjectService::open(&dir).unwrap();
    assert_eq!(
        recovered.object_with(id).unwrap().rotation,
        [0.4, 0.0, 0.0],
        "the head kept the saved edit"
    );
    let step = recovered.undo().unwrap();
    assert!(step.applied, "the retried undo applied");
    assert_eq!(step.rotation, Some([0.0, 0.0, 0.0]));
    recovered.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (N2 — the Reparent arm's own leg): the armed commit
/// fault DURING a reparent undo refuses with the uncertain outcome
/// and retains the history (the arm already carried the durability
/// result through `require_accepted`; this pins the law stayed
/// closed under the repair).
#[cfg(feature = "presentation")]
#[test]
fn e1_uncertain_commit_during_reparent_undo_retains_history() {
    let root = scratch_root();
    let dir = root.join("f");
    let mut service = ProjectService::create(&dir).unwrap();
    let root_id = service.object().id;
    let child = service
        .create_object("Pallet".to_owned(), [1.0, 0.0, 0.0])
        .unwrap();
    let local_before = service.object_with(child).unwrap().translation;
    service.set_object_parent(child, Some(root_id)).unwrap();
    let local_after = service.object_with(child).unwrap().translation;
    service
        .record_reparent(child, None, Some(root_id), local_before, local_after)
        .unwrap();
    let fault = SqliteFaultControl::new().arm(
        SqliteFaultPoint::CommitFailure,
        SqliteFaultAction::InjectError,
    );
    service.writer = SqliteMedium::open_with(
        dir.join("store.db"),
        &SqliteMediumConfig::default(),
        Some(fault),
    )
    .unwrap();
    assert_eq!(
        service.undo(),
        Err(ServiceError::Durability(AppendOutcome::Unknown {
            reason: UnknownReason::CommitUncertain
        })),
        "the Reparent arm carries the uncertain outcome (never applied=true)"
    );
    assert_eq!(service.undo_depth(), 1, "the history retained the op");
    assert_eq!(
        service.object_with(child).unwrap().parent,
        Some(root_id),
        "the known-good parent edge stays visible"
    );
    service.close().unwrap();
    let mut recovered = ProjectService::open(&dir).unwrap();
    assert_eq!(
        recovered.object_with(child).unwrap().parent,
        Some(root_id),
        "the head kept the saved reparent"
    );
    let step = recovered.undo().unwrap();
    assert!(step.applied, "the retried undo applied");
    assert_eq!(recovered.object_with(child).unwrap().parent, None);
    assert_eq!(
        recovered.object_with(child).unwrap().translation,
        local_before,
        "the recorded local restored verbatim"
    );
    recovered.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (N2 — the structural Create arm's own leg): the armed
/// commit fault DURING an undo-of-a-create (the mint's removal)
/// refuses with the uncertain outcome and retains both the history
/// and the minted object (the structural arms already refused
/// through `require_accepted` before any advance; this pins the
/// law under the repair's advancement rule).
#[cfg(feature = "presentation")]
#[test]
fn e1_uncertain_commit_during_structural_undo_retains_history() {
    let root = scratch_root();
    let dir = root.join("f");
    let mut service = ProjectService::create(&dir).unwrap();
    let minted = service
        .create_object("Crate".to_owned(), [2.0, 0.0, 0.0])
        .unwrap();
    let recorded = service.object_with(minted).unwrap().clone();
    service.record_created(recorded).unwrap();
    let fault = SqliteFaultControl::new().arm(
        SqliteFaultPoint::CommitFailure,
        SqliteFaultAction::InjectError,
    );
    service.writer = SqliteMedium::open_with(
        dir.join("store.db"),
        &SqliteMediumConfig::default(),
        Some(fault),
    )
    .unwrap();
    assert_eq!(
        service.undo(),
        Err(ServiceError::Durability(AppendOutcome::Unknown {
            reason: UnknownReason::CommitUncertain
        })),
        "the structural arm carries the uncertain outcome (never applied=true)"
    );
    assert_eq!(service.undo_depth(), 1, "the history retained the op");
    assert!(
        service.object_with(minted).is_some(),
        "the known-good document keeps the minted object"
    );
    service.close().unwrap();
    let mut recovered = ProjectService::open(&dir).unwrap();
    assert!(
        recovered.object_with(minted).is_some(),
        "the head kept the minted object"
    );
    let step = recovered.undo().unwrap();
    assert!(step.applied, "the retried undo applied");
    assert!(
        recovered.object_with(minted).is_none(),
        "the create's inverse removed the minted object"
    );
    recovered.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (N2 — the REDO side's own leg): the armed commit fault
/// DURING a scale redo refuses with the uncertain outcome and
/// leaves the redo branch armed (the step is never consumed); the
/// reopen keeps the undone value and the retried redo re-applies
/// the edit.
#[cfg(feature = "presentation")]
#[test]
fn e1_uncertain_commit_during_scale_redo_retains_history() {
    let root = scratch_root();
    let dir = root.join("f");
    let mut service = ProjectService::create(&dir).unwrap();
    let id = service.object().id;
    service.set_object_scale(id, [2.0, 1.0, 1.0]).unwrap();
    let undone = service.undo().unwrap();
    assert!(undone.applied);
    assert_eq!(service.object_with(id).unwrap().scale, [1.0, 1.0, 1.0]);
    let fault = SqliteFaultControl::new().arm(
        SqliteFaultPoint::CommitFailure,
        SqliteFaultAction::InjectError,
    );
    service.writer = SqliteMedium::open_with(
        dir.join("store.db"),
        &SqliteMediumConfig::default(),
        Some(fault),
    )
    .unwrap();
    assert_eq!(
        service.redo(),
        Err(ServiceError::Durability(AppendOutcome::Unknown {
            reason: UnknownReason::CommitUncertain
        })),
        "the uncertain redo is never reported applied"
    );
    assert!(
        service.can_redo(),
        "the redo branch retained the op (nothing consumed)"
    );
    assert_eq!(
        service.object_with(id).unwrap().scale,
        [1.0, 1.0, 1.0],
        "the known-good undone value stays visible"
    );
    service.close().unwrap();
    // The reopen keeps the undone value (the uncertain forward
    // never installed); the redo branch itself is session-local
    // (it dies at close — the documented law), so the recovery's
    // retry is the TAIL's service of the same transition: undoing
    // the journal's newest revision restores the edit, and the
    // redo branch behind it re-applies the undone value.
    let mut recovered = ProjectService::open(&dir).unwrap();
    assert_eq!(
        recovered.object_with(id).unwrap().scale,
        [1.0, 1.0, 1.0],
        "the head kept the undone value"
    );
    let step = recovered.undo().unwrap();
    assert!(step.applied, "the recovered tail served the transition");
    assert_eq!(step.scale, Some([2.0, 1.0, 1.0]));
    assert_eq!(recovered.object_with(id).unwrap().scale, [2.0, 1.0, 1.0]);
    let step = recovered.redo().unwrap();
    assert!(step.applied, "the redo re-applied the undone value");
    assert_eq!(recovered.object_with(id).unwrap().scale, [1.0, 1.0, 1.0]);
    recovered.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (N2 — the REJECTED leg, a real SQLite CAS outcome): a
/// foreign writer commits between the scale edit and its undo, so
/// the undo's own append observes the foreign head and refuses
/// `RejectedStaleParent` — a DEFINITE rejection (never
/// uncertainty), the history retained, the write channel closed,
/// and the reopen establishing the foreign revision as the
/// authoritative truth.
#[cfg(feature = "presentation")]
#[test]
fn e1_stale_parent_during_scale_undo_retains_history() {
    let root = scratch_root();
    let dir = root.join("f");
    let mut service = ProjectService::create(&dir).unwrap();
    let id = service.object().id;
    service.set_object_scale(id, [2.0, 1.0, 1.0]).unwrap();
    let foreign_object = {
        let mut object = service.object_with(id).unwrap().clone();
        object.translation = [7.0, 0.0, 0.0];
        object
    };
    let foreign = service.document().with_object(foreign_object).unwrap();
    let mut other = SqliteMedium::open_existing(dir.join("store.db")).unwrap();
    let AppendOutcome::Accepted { id: head, .. } =
        scene::save_document(&mut other, &foreign, 0).unwrap()
    else {
        panic!("the foreign write must win");
    };
    drop(other);
    let refusal = service.undo().unwrap_err();
    assert_eq!(
        refusal,
        ServiceError::Durability(AppendOutcome::RejectedStaleParent {
            observed: Some(head)
        }),
        "the undo carries the definite stale rejection (never applied=true)"
    );
    assert_eq!(service.undo_depth(), 1, "the history retained the op");
    assert!(
        !service.recovery_required(),
        "a definite stale rejection is not uncertainty"
    );
    assert_eq!(
        service.object_with(id).unwrap().scale,
        [2.0, 1.0, 1.0],
        "the known-good value stays (the stale candidate installed nothing)"
    );
    service.close().unwrap();
    // The reopen reconciles to the FOREIGN revision — the journal's
    // head is the truth, never the stale in-memory value.
    let recovered = ProjectService::open(&dir).unwrap();
    assert_eq!(
        recovered.object_with(id).unwrap().translation,
        [7.0, 0.0, 0.0],
        "the foreign revision is authoritative"
    );
    assert!(!recovered.recovery_required());
    recovered.close().unwrap();
    remove_scratch_root(&root);
}

/// WITNESS (N2 — the ACCEPTED and VERIFIED-NO-OP advancement legs):
/// a step whose append is accepted carries the accepted receipt and
/// advances; a step whose inverse the head already stores (the
/// never-journaled draft's own op — the raw-save door moved the
/// document back to the op's before-value without minting anything)
/// is a VERIFIED no-op (`durability: None`) that still advances —
/// the only two shapes the advancement law admits beside refusal.
#[cfg(feature = "presentation")]
#[test]
fn e1_accepted_and_verified_noop_history_steps_advance() {
    let root = scratch_root();
    let dir = root.join("f");
    let mut service = ProjectService::create(&dir).unwrap();
    let id = service.object().id;
    // The ACCEPTED leg: a real change undoing through a real
    // append.
    service.set_object_rotation(id, [0.4, 0.0, 0.0]).unwrap();
    let step = service.undo().unwrap();
    assert!(step.applied);
    assert_eq!(step.rotation, Some([0.0, 0.0, 0.0]));
    assert!(matches!(
        step.durability,
        Some(AppendOutcome::Accepted { .. })
    ));
    assert_eq!(service.undo_depth(), 0, "the accepted step advanced");
    // The VERIFIED-NO-OP leg: the op's before-value is already the
    // head-stored value, so the inverse appends NOTHING — the step
    // still advances (the value is durable; nothing is owed).
    service.set_object_rotation(id, [0.4, 0.0, 0.0]).unwrap();
    let backed_out = {
        let mut object = service.object_with(id).unwrap().clone();
        object.rotation = [0.0, 0.0, 0.0];
        object
    };
    let edited = service.document().with_object(backed_out).unwrap();
    let save = service.save_document(&edited).unwrap();
    assert!(save.changed, "the raw save is a real revision");
    let step = service.undo().unwrap();
    assert!(step.applied, "the verified no-op step still applies");
    assert_eq!(step.durability, None, "nothing appended, nothing owed");
    assert_eq!(service.object_with(id).unwrap().rotation, [0.0, 0.0, 0.0]);
    assert_eq!(service.undo_depth(), 0, "the verified no-op advanced");
    service.close().unwrap();
    remove_scratch_root(&root);
}
