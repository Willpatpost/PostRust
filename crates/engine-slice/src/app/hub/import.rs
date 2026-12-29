//! Import dialog, bounded source admission and durable mesh envelopes.
use super::{Hub, PathField, Screen, composition::expanded_vertices};
use crate::app::{gltf, scene::AssetKind};
#[cfg(test)]
pub(super) use gltf::{MAX_SOURCE_BYTES as MAX_MESH_BYTES, admitted_mesh_envelope};
use std::path::PathBuf;

impl Hub {
    pub(super) fn assign_collider(&mut self) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        if let Some(why) = super::structural_edit_refusal(state) {
            self.error = Some(why.into());
            return;
        }
        if state.inspector.is_active() || state.edit.grounded() {
            self.error = Some("Finish editing and select artwork first.".into());
            return;
        }
        self.error = state
            .service
            .assign_collider(state.edit.held())
            .err()
            .map(|e| e.to_string());
    }

    /// M5: opens the import form — the modal path entry for the
    /// glTF file. The never-fight contract gates the open exactly
    /// as play is gated: an in-flight drag owns the working
    /// translation and a live inspector entry owns the keyboard,
    /// so the form REFUSES until the interaction ends (the refusal
    /// names the correction path in the error line). Unreachable
    /// while playing (the play surface's button row offers no
    /// Import), guarded anyway.
    pub(super) fn open_import_form(&mut self, pusher: bool) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        if state.play.is_some() {
            return;
        }
        if state.edit.drag_in_flight() {
            self.error = Some("Release the drag before importing.".to_owned());
            return;
        }
        if state.inspector.is_active() {
            self.error = Some("Commit or cancel the entry before importing.".to_owned());
            return;
        }
        self.error = None;
        state.importing_pusher = pusher;
        state.import = Some(PathField::default());
    }

    /// M5: cancels the live import form — the draft discards (never
    /// a surprise import) and the editor routing returns.
    pub(super) fn cancel_import(&mut self) {
        if let Screen::Project(state) = &mut self.screen {
            state.import = None;
            self.error = None;
        }
    }

    /// M5: confirms the import form — the import/place flow. The
    /// order is the fail-early contract (m5a's documented seam):
    /// read the file's bytes (a missing or unreadable file refuses
    /// typed into the error line, the form stays live — the
    /// correction path), IMPORT THE SOURCE FIRST (the pure,
    /// admit-verified parse refuses every out-of-subset input
    /// BEFORE anything is written — the store never receives
    /// bytes whose source cannot parse), then register the
    /// admitted-mesh envelope (the store's own
    /// admission-before-write; a reimport of the same file dedups
    /// onto the same identity — §1d's source-hash reimport
    /// detection), then attach the reference (the journaled scene
    /// append — an asset-only transition, not an undoable move),
    /// then place: the composition goes stale and the next hub
    /// frame attaches the room-plus-mesh scene in place of the
    /// crate mesh. Every refusal surfaces TYPED, never repaired:
    /// the last working asset and the placed composition are
    /// exactly what they were (the failed-reimport leg the M5 exit
    /// demonstration names).
    pub(super) fn confirm_import(&mut self, limit: usize) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        let Some(field) = state.import.as_ref() else {
            return;
        };
        if field.value.is_empty() {
            self.error = Some("Enter the glTF file's path.".to_owned());
            // Every refusal keeps the form live — the field retakes
            // keyboard focus so typing continues (the confirm press
            // may have left it on the button).
            self.refocus_path_field();
            return;
        }
        let path = PathBuf::from(&field.value);
        // FA-14: the ceiling applies to the OPENED handle BEFORE the
        // whole-file allocation, and the read is capped at ceiling + 1
        // so a file that grows after metadata inspection cannot pull
        // an unbounded allocation into the UI handler. Every refusal
        // keeps the form live and the last working composition intact.
        let source = match gltf::read_source(&path) {
            Ok(source) => source,
            Err(error) => {
                self.error = Some(match error {
                    gltf::SourceReadError::TooLarge { .. } => format!(
                        "the mesh file {} is larger than the M5 import ceiling",
                        path.display()
                    ),
                    other => other.to_string(),
                });
                self.refocus_path_field();
                return;
            }
        };
        let target = state
            .outliner
            .selected()
            .or_else(|| state.service.objects().first().map(|object| object.id));
        if state.importing_pusher {
            let result = state
                .outliner
                .selected()
                .ok_or_else(|| "Select a box for the player first.".to_owned())
                .and_then(|id| {
                    state
                        .service
                        .import_pusher(id, &source)
                        .map_err(String::from)
                });
            if let Err(why) = result {
                self.error = Some(why);
                self.refocus_path_field();
                return;
            }
            state.import = None;
            state.composition.stale = true;
            self.error = None;
            return;
        }
        if target
            .and_then(|id| state.service.object_with(id))
            .is_some_and(|o| {
                o.play_geometry(state.service.document()) == crate::app::PlayGeometry::SkinnedMesh
                    || o.assets.iter().any(|a| a.kind == AssetKind::Collider)
            })
        {
            self.error = Some("Choose a separate object for the static mesh.".into());
            self.refocus_path_field();
            return;
        }
        let (candidate, envelope) = match gltf::import_for_store(&source) {
            Ok((program, envelope)) => (expanded_vertices(&program), envelope),
            Err(refusal) => {
                self.error = Some(format!("Import the mesh. {refusal}"));
                self.refocus_path_field();
                return;
            }
        };
        if let Err(refusal) = state.check_import_preview(&envelope, candidate, limit) {
            self.error = Some(format!("Import the mesh. {refusal}"));
            self.refocus_path_field();
            return;
        }
        let reference = match state
            .service
            .register_asset(AssetKind::StaticMesh, envelope)
        {
            Ok(registered) => registered.reference,
            Err(error) => {
                self.error = Some(format!("Register the mesh. {error}"));
                self.refocus_path_field();
                return;
            }
        };
        // P0-EDITOR-2 (the owner's finding 4): the attach addresses
        // the SELECTION — the outliner's stable id, falling back to
        // the document's first object when nothing is selected (the
        // D2 compatibility view's own target, the M5 flow's born
        // crate; the empty scene takes the service's explicit
        // refusal at the door).
        let attach = match target {
            Some(target) => state.service.attach_asset(target, reference),
            None => Err(crate::app::ServiceError::Refusal(
                "the empty scene holds no object to reference assets on — create an \
                 object first"
                    .to_owned(),
            )),
        };
        if let Err(error) = attach {
            self.error = Some(format!("Attach the mesh reference. {error}"));
            self.refocus_path_field();
            return;
        }
        // Placed: the form ends on success, the composition goes
        // stale (the next hub frame merges the room with the
        // mesh), and the store's readback is the compose's own
        // source — the decoded program derives from the STORED
        // bytes, never from a stale in-memory copy.
        state.import = None;
        state.composition.stale = true;
        self.error = None;
    }
}

#[cfg(test)]
mod tests {
    use super::super::battery::tests::{scratch_root, test_hub};
    use super::super::{Action, ProjectChoice, Screen};
    use crate::app::inspector::TransformGroup;
    use crate::app::{AssetKind, AssetRef, ProjectService, gltf};
    use engine_persist::hash::hash_object;
    use engine_renderer::textures::TextureRole;
    use engine_renderer::{
        TextureAsset, TextureExtent,
        cook::{SourceIdentity, cook_asset},
    };
    const ORIGINAL: [f32; 3] = [1.25, 4.0, -2.5];
    const MOVED: [f32; 3] = [1.25, -0.0, -2.5];
    const EXPECTED_SCENE: &str = "d558092faf1154c2cab9e31956be494fefc6cf9c72e4c34c405a3d385551b6a8";

    const REFUSAL_QUAD_JSON: &str = r#"{
      "asset": { "version": "2.0" },
      "meshes": [ { "primitives": [ {
        "attributes": { "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2 },
        "indices": 3, "material": 0, "mode": 4
      } ] } ],
      "materials": [ { "pbrMetallicRoughness": {
        "baseColorFactor": [0.8, 0.4, 0.2, 1.0],
        "metallicFactor": 0.25, "roughnessFactor": 0.5
      } } ],
      "buffers": [ { "byteLength": 140 } ],
      "bufferViews": [
        { "buffer": 0, "byteOffset": 0, "byteLength": 48, "target": 34962 },
        { "buffer": 0, "byteOffset": 48, "byteLength": 48, "target": 34962 },
        { "buffer": 0, "byteOffset": 96, "byteLength": 32, "target": 34962 },
        { "buffer": 0, "byteOffset": 128, "byteLength": 12, "target": 34963 }
      ],
      "accessors": [
        { "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3" },
        { "bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC3" },
        { "bufferView": 2, "componentType": 5126, "count": 4, "type": "VEC2" },
        { "bufferView": 3, "componentType": 5123, "count": 6, "type": "SCALAR" }
      ]
    }"#;

    fn refusal_quad_payload() -> Vec<u8> {
        let mut bytes = Vec::new();
        for position in [
            [-1.0f32, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 1.0],
            [-1.0, 0.0, 1.0],
        ] {
            for component in position {
                bytes.extend_from_slice(&component.to_le_bytes());
            }
        }
        for _ in 0..4 {
            for component in [0.0f32, 1.0, 0.0] {
                bytes.extend_from_slice(&component.to_le_bytes());
            }
        }
        for uv in [[0.0f32, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]] {
            for component in uv {
                bytes.extend_from_slice(&component.to_le_bytes());
            }
        }
        for index in [0u16, 1, 2, 0, 2, 3] {
            bytes.extend_from_slice(&index.to_le_bytes());
        }
        bytes
    }

    fn refusal_glb(json: &str, bin: &[u8]) -> Vec<u8> {
        let mut json = json.as_bytes().to_vec();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let mut bin = bin.to_vec();
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"glTF");
        bytes.extend_from_slice(&2u32.to_le_bytes());
        bytes.extend_from_slice(&(12 + 8 + json.len() as u32 + 8 + bin.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&(json.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
        bytes.extend_from_slice(&json);
        bytes.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        bytes.extend_from_slice(&bin);
        bytes
    }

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

        let source = include_bytes!("../../../../../sample/crate-mesh.glb");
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
        Fixture {
            first,
            second,
            third,
            sign,
        }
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

    #[test]
    fn editor_reducer_move_matches_service_cli_scene_bytes() {
        let root = scratch_root();
        let directory = root.join("reducer");
        let mut project = ProjectService::create(&directory).unwrap();
        let fixture = populate(&mut project);
        project.close().unwrap();

        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::Open));
        hub.text(directory.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the reducer project did not open");
            };
            let original = state.service.object_with(fixture.second).unwrap().clone();
            state.outliner.select(original.id);
            state.edit.select_object(
                original.id,
                original.translation,
                original.rotation,
                original.scale,
            );
            state.commit_numeric(TransformGroup::Translation, 1, -0.0);
            assert_eq!(state.edit.translation(), MOVED);
            assert_eq!(
                state
                    .service
                    .object_with(fixture.second)
                    .unwrap()
                    .translation,
                ORIGINAL,
                "the working reducer edit is not durable before Save"
            );
            assert_unaffected(&state.service, &fixture, ORIGINAL);
        }
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        let tick = {
            let Screen::Project(state) = &hub.screen else {
                panic!("Save left the project screen");
            };
            assert_unaffected(&state.service, &fixture, MOVED);
            state.service.clock_tick()
        };
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        let mut reopened = ProjectService::open(&directory).unwrap();
        assert_eq!(
            reopened.clock_tick(),
            tick,
            "clock tick changed across reopen"
        );
        let bytes = reopened.load_document().unwrap().encode();
        let identity = hash_object(&bytes);
        assert_eq!(identity.hex(), EXPECTED_SCENE);
        assert_eq!(reopened.document().encode(), bytes);
        assert_unaffected(&reopened, &fixture, MOVED);
        reopened.undo().unwrap();
        assert_unaffected(&reopened, &fixture, ORIGINAL);
        reopened.redo().unwrap();
        assert_unaffected(&reopened, &fixture, MOVED);
        let reopened_bytes = reopened.load_document().unwrap().encode();
        assert_eq!(reopened_bytes, bytes);
        assert_eq!(hash_object(&reopened_bytes), identity);
        reopened.close().unwrap();
        println!(
            "STORE_ART_REDUCER scene_sha256={} bytes={} tick={tick}",
            identity.hex(),
            bytes.len()
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn import_refusals_preserve_the_working_scene_before_replacement() {
        let root = scratch_root();
        let directory = root.join("refusals");
        let valid = refusal_glb(REFUSAL_QUAD_JSON, &refusal_quad_payload());
        let valid_path = root.join("valid.glb");
        std::fs::write(&valid_path, &valid).unwrap();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(directory.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.apply(Action::Import);
        hub.text(valid_path.to_str().unwrap());
        hub.apply(Action::ConfirmImport);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        let (
            before_program,
            before_document,
            before_references,
            before_placed,
            before_stale,
            before_assets,
        ) = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the valid import did not open the project screen");
            };
            let program = state
                .composed_program()
                .expect("the valid import composes the positive control");
            let references = state.service.asset_references().to_vec();
            let placed = state.composition.placed_vertices;
            let stale = state.composition.stale;
            let document = state.service.document().encode();
            let assets = std::fs::read_dir(directory.join("assets")).unwrap().count();
            (program, document, references, placed, stale, assets)
        };

        let write = |name: &str, bytes: &[u8]| {
            let path = root.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let mut trailing = valid.clone();
        trailing.push(0);
        let mut invalid_index = refusal_quad_payload();
        invalid_index[138..140].copy_from_slice(&9u16.to_le_bytes());
        let wrong_extent = REFUSAL_QUAD_JSON.replacen(
            "\"byteOffset\": 0, \"byteLength\": 48",
            "\"byteOffset\": 0, \"byteLength\": 44",
            1,
        );
        let mut invalid_normal = refusal_quad_payload();
        invalid_normal[48..52].copy_from_slice(&f32::NAN.to_le_bytes());
        let oversized = root.join("oversized.glb");
        std::fs::File::create(&oversized)
            .unwrap()
            .set_len(gltf::MAX_SOURCE_BYTES + 1)
            .unwrap();
        let cases = vec![
            ("missing", root.join("missing.glb")),
            ("trailing", write("trailing.glb", &trailing)),
            ("empty", write("empty.glb", b"")),
            ("truncated", write("truncated.glb", &valid[..40])),
            (
                "invalid-index",
                write(
                    "invalid-index.glb",
                    &refusal_glb(REFUSAL_QUAD_JSON, &invalid_index),
                ),
            ),
            (
                "wrong-extent",
                write(
                    "wrong-extent.glb",
                    &refusal_glb(&wrong_extent, &refusal_quad_payload()),
                ),
            ),
            (
                "invalid-normal",
                write(
                    "invalid-normal.glb",
                    &refusal_glb(REFUSAL_QUAD_JSON, &invalid_normal),
                ),
            ),
            ("oversized", oversized),
        ];

        for (name, path) in &cases {
            hub.apply(Action::Import);
            assert!(hub.error.is_none(), "{name}: {:?}", hub.error);
            hub.text(path.to_str().unwrap());
            hub.apply(Action::ConfirmImport);
            assert!(hub.error.is_some(), "{name} was accepted");
            {
                let Screen::Project(state) = &mut hub.screen else {
                    panic!("{name} left the project screen");
                };
                assert!(state.import.is_some(), "{name} closed the correction form");
                assert_eq!(state.composition.stale, before_stale, "{name}");
                assert_eq!(state.composition.placed_vertices, before_placed, "{name}");
                assert!(
                    state.composed_program().is_none(),
                    "{name} recomposed during refusal"
                );
                assert_eq!(state.service.document().encode(), before_document, "{name}");
                assert_eq!(
                    state.service.asset_references(),
                    before_references.as_slice(),
                    "{name}"
                );
                assert_eq!(
                    std::fs::read_dir(directory.join("assets")).unwrap().count(),
                    before_assets,
                    "{name} registered an asset"
                );
                state.composition.stale = true;
                assert_eq!(
                    state.composed_program().as_ref(),
                    Some(&before_program),
                    "{name} changed the emitted scene bytes"
                );
            }
            hub.apply(Action::CancelImport);
            assert!(hub.error.is_none(), "{name}: {:?}", hub.error);
        }
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        println!(
            "STORE_ART_REFUSALS cases={} scene_bytes={}",
            cases.len(),
            before_document.len()
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
