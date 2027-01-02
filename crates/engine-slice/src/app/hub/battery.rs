//! Replay project, modal, editor and preview interactions through the hub.
use super::{
    composition::{Placement, composed_scene},
    import::{MAX_MESH_BYTES, admitted_mesh_envelope},
};
use crate::app::scene::AssetKind;
use engine_persist::hash::hash_object;
use engine_renderer::SceneProgram;
use std::time::Duration;
use std::{
    f32::consts::FRAC_PI_3,
    path::{Path, PathBuf},
};

use super::super::inspector::TransformGroup;
use super::view::{HubView, Layout, MENU_SIZE};
use super::*;

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::app::play::PlayPhase;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use engine_renderer::lit_scene::Material;
    use engine_renderer::textures::TextureRole;
    use engine_renderer::{LitVertex, TextureAsset, TextureExtent};

    /// The monotonic per-process scratch counter. The lib battery's
    /// parallel test threads can draw the SAME nanosecond timestamp
    /// on clocks with coarse practical granularity (observed on the
    /// macOS ARM64 runner: PR #85's run 46359072636, job
    /// 141649851284 — `AlreadyExists` at this helper's create_dir),
    /// so the timestamp alone is not a nonce. The counter makes
    /// same-process collisions impossible; the pid separates
    /// processes.
    static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

    pub(in crate::app::hub) fn scratch_root() -> PathBuf {
        let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "postrust-hub-{}-{seq}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        root
    }

    pub(in crate::app::hub) fn test_hub(root: &Path) -> Hub {
        Hub::new(Ok(PreferencesStore::in_directory(root.join("preferences"))))
    }

    // Independent launch-size witnesses for the reflowed editor.
    const OUTLINER_POINT: [f32; 2] = [100.0, 165.0];
    const INSPECTOR_X_POINT: [f32; 2] = [650.0, 180.0];
    const INSPECTOR_Y_POINT: [f32; 2] = [650.0, 208.0];

    #[test]
    fn editor_layout_reuses_the_warmed_overlay_buffer() {
        fn measure(hub: &Hub, name: &str, extent: (u32, u32)) -> u64 {
            use std::time::Instant;

            const SAMPLES: usize = 256;
            let layout = Layout::new(extent);
            let mut view = HubView::default();
            view.build(layout, hub);
            let reference = engine_animation::pod::cast_slice::<_, u8>(&view.vertices).to_vec();
            let vertices = view.vertices.len();
            let capacity = view.vertices.capacity();
            let mut time = [0; SAMPLES];
            let (allocations, _, _) = crate::test_allocations::measure(1, || {
                for sample in &mut time {
                    let start = Instant::now();
                    view.build(layout, hub);
                    *sample = start.elapsed().as_nanos();
                    assert_eq!(view.vertices.len(), vertices);
                    assert_eq!(view.vertices.capacity(), capacity);
                    assert_eq!(
                        engine_animation::pod::cast_slice::<_, u8>(&view.vertices),
                        reference.as_slice()
                    );
                }
            });
            time.sort_unstable();
            println!(
                "{name} {extent:?} vertices={vertices} samples={SAMPLES} median_ns={} p99_ns={} allocations={allocations}",
                time[SAMPLES / 2],
                time[(SAMPLES * 99).div_ceil(100) - 1]
            );
            allocations
        }

        let root = scratch_root();
        let mut hub = test_hub(&root);
        assert_eq!(measure(&hub, "home", MENU_SIZE), 0);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(
            root.join("Workshop Lighting and Placement Review")
                .to_str()
                .unwrap(),
        );
        hub.apply(Action::Confirm);
        assert!(matches!(hub.screen, Screen::Project(_)));
        assert_eq!(measure(&hub, "editor", MENU_SIZE), 0);
        assert_eq!(measure(&hub, "editor compact", (560, 320)), 0);
        assert!(matches!(
            hub.project_press(None, Some(0), None, false),
            ProjectPress::Hud
        ));
        assert_eq!(measure(&hub, "editor compact selected", (560, 320)), 0);
        hub.apply(Action::Import);
        hub.text("missing workshop asset.glb");
        hub.apply(Action::ConfirmImport);
        assert_eq!(measure(&hub, "import error", MENU_SIZE), 0);
        hub.apply(Action::CancelImport);
        hub.apply(Action::Play);
        hub.apply(Action::Pause);
        assert_eq!(measure(&hub, "paused", MENU_SIZE), 0);
        hub.apply(Action::Stop);
        hub.close_project().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn hub_keeps_a_refused_path_editable_and_reopens_after_close() {
        let root = scratch_root();
        let project = root.join("Café Project");
        let mut hub = test_hub(&root);

        hub.apply(Action::Choose(ProjectChoice::Open));
        hub.text(project.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(
            hub.error
                .as_deref()
                .unwrap()
                .contains("open project directory")
        );
        let Screen::Path { field, .. } = &mut hub.screen else {
            panic!("open refusal left the form");
        };
        assert_eq!(Path::new(&field.value), project);
        field.move_caret(Keycode::Home);
        field.insert("ñ").unwrap();
        field.delete(true);
        assert_eq!(Path::new(&field.value), project);
        hub.apply(Action::Back);
        assert!(!project.exists());

        // The OS gives New Project an existing parent. A selected parent alone
        // leaves the caret ready for the project name; browsing again keeps it.
        hub.apply(Action::Choose(ProjectChoice::New));
        assert_eq!(
            hub.key_route(Keycode::F3, false, false),
            KeyRoute::Action(Action::Browse)
        );
        hub.finish_browse(Ok(Some(root.clone())));
        hub.text("Café Project");
        hub.finish_browse(Ok(Some(root.clone())));
        hub.finish_browse(Err("picker unavailable".to_owned()));
        assert!(hub.error.as_deref().unwrap().contains("picker unavailable"));
        hub.keyboard_focus = Some(FocusTarget::Button(Action::Browse));
        hub.finish_browse(Ok(None));
        assert!(hub.path_focused());
        assert!(
            matches!(&hub.screen, Screen::Path { field, .. } if Path::new(&field.value) == project)
        );
        hub.apply(Action::Back);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(project.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        let Screen::Project(active) = &hub.screen else {
            panic!("new did not open a project");
        };
        assert_eq!(active.service.name(), "Café Project");
        let mut competing = test_hub(&root);
        competing.apply(Action::Choose(ProjectChoice::Open));
        competing.text("earlier draft");
        competing.finish_browse(Ok(Some(project.clone())));
        competing.finish_browse(Ok(None));
        competing.apply(Action::Confirm);
        assert!(matches!(competing.screen, Screen::Path { .. }));
        assert!(
            competing
                .error
                .as_deref()
                .unwrap()
                .contains("already open for writing")
        );
        hub.apply(Action::Quit);
        assert!(hub.quit);
        hub.close_project().unwrap();

        let mut relaunched = test_hub(&root);
        relaunched.apply(Action::Choose(ProjectChoice::Open));
        relaunched.text(project.to_str().unwrap());
        relaunched.apply(Action::Confirm);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        let Screen::Project(active) = &relaunched.screen else {
            panic!("open did not recover a project");
        };
        assert_eq!(active.service.object().id, 1);
        assert_eq!(active.service.object().translation, [0.0; 3]);
        relaunched.apply(Action::Close);
        assert!(matches!(relaunched.screen, Screen::Home) && relaunched.error.is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn hub_reopens_recents_and_can_remove_a_missing_project() {
        let root = scratch_root();
        let directory = root.join("Préfèrred");
        let project = directory.join("Café Project");
        fs::create_dir(&directory).unwrap();

        let mut hub = test_hub(&root);
        hub.apply(Action::ShowSettings);
        hub.finish_browse(Ok(Some(directory.clone())));
        hub.apply(Action::Confirm);
        let canonical_directory = directory.canonicalize().unwrap();
        assert_eq!(
            hub.preferences.project_directory(),
            Some(canonical_directory.as_path())
        );
        hub.apply(Action::Back);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text("Café Project");
        hub.apply(Action::Confirm);
        let canonical_project = project.canonicalize().unwrap();
        assert!(
            matches!(&hub.screen, Screen::Project(active) if active.service.root() == canonical_project)
        );
        hub.apply(Action::Close);
        assert!(hub.error.is_none());

        let mut launched = test_hub(&root);
        launched.apply(Action::ShowRecent);
        assert_eq!(
            launched.visible_recents(),
            std::slice::from_ref(&canonical_project)
        );
        launched.apply(Action::OpenRecent(0));
        assert!(
            matches!(&launched.screen, Screen::Project(active) if active.service.root() == canonical_project)
        );
        launched.apply(Action::Close);

        let mut without_settings = Hub::new(Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "settings unavailable",
        )));
        without_settings.apply(Action::Choose(ProjectChoice::Open));
        without_settings.text(project.to_str().unwrap());
        without_settings.apply(Action::Confirm);
        assert!(matches!(without_settings.screen, Screen::Project(_)));
        assert!(without_settings.preferences_error.is_some());
        without_settings.apply(Action::Close);

        fs::rename(project, directory.join("Moved campaign")).unwrap();
        launched.apply(Action::ShowRecent);
        launched.apply(Action::OpenRecent(0));
        assert!(matches!(launched.screen, Screen::Recent { page: 0 }));
        assert!(
            launched
                .error
                .as_deref()
                .unwrap()
                .contains("open project directory")
        );
        assert_eq!(launched.visible_recents(), &[canonical_project]);
        launched.apply(Action::RemoveRecent(0));
        assert!(launched.visible_recents().is_empty());
        assert!(launched.error.is_none());
        launched.apply(Action::Back);
        launched.apply(Action::ShowGuides);
        assert!(matches!(launched.screen, Screen::Guides));
        launched.apply(Action::Back);
        assert!(matches!(launched.screen, Screen::Home));
        let mut reopened = test_hub(&root);
        reopened.apply(Action::ShowRecent);
        assert!(reopened.visible_recents().is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    /// The pointer-PIXEL aim helper for the interactive-edit
    /// witnesses: a world point's renderer pixel through the landed
    /// editor camera (the m2a camera battery's column-major clip
    /// product, inverted to pixels). The hub window's renderer
    /// pixels equal SDL points (its logical size is the menu size).
    pub(in crate::app::hub) fn pointer_pixel(point: [f32; 3]) -> [f32; 2] {
        let extent = MENU_SIZE;
        let aspect = extent.0 as f32 / extent.1 as f32;
        let view_proj = viewport::editor_view_projection(aspect);
        let mut clip = [0.0f32; 4];
        for row in 0..4 {
            clip[row] = view_proj[0][row] * point[0]
                + view_proj[1][row] * point[1]
                + view_proj[2][row] * point[2]
                + view_proj[3][row];
        }
        [
            (clip[0] / clip[3] + 1.0) * 0.5 * extent.0 as f32,
            (1.0 - clip[1] / clip[3]) * 0.5 * extent.1 as f32,
        ]
    }

    /// The m2b Esc cancel edge: one fresh Esc press aborted the
    /// pending drag (the raw press still lands in `keys_pressed`
    /// beside the edge — the machine consumes only the edge).
    fn esc_cancel() -> engine_shell::InputSnapshot {
        engine_shell::InputSnapshot {
            cancelled: true,
            keys_pressed: vec![engine_shell::Keycode::Escape],
            ..Default::default()
        }
    }

    /// One interactive-edit frame: the snapshot shape the hub's loop
    /// hands the edit machine on the project screen (the viewport
    /// owns focus; the pointer is SDL points).
    fn edit_frame(
        position: [f32; 2],
        pressed: bool,
        released: bool,
    ) -> engine_shell::InputSnapshot {
        engine_shell::InputSnapshot {
            pointer_position: Some((position[0], position[1])),
            focus_owner: Some(edit::VIEWPORT),
            mouse_pressed: if pressed {
                vec![engine_shell::MouseButton::Left]
            } else {
                Vec::new()
            },
            mouse_released: if released {
                vec![engine_shell::MouseButton::Left]
            } else {
                Vec::new()
            },
            ..Default::default()
        }
    }

    /// Drives one full interactive drag through the edit machine —
    /// the exact frames the hub loop steps (press on the crate,
    /// ground-plane motion, release) — and leaves the machine at
    /// the committed translation.
    fn drag_the_crate(state: &mut ProjectScreen) {
        let extent = MENU_SIZE;
        let press = pointer_pixel([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press, extent);
        let anchor = viewport::ground_point(origin, direction)
            .expect("the crate's center aims below the horizon");
        state.step_edit(&edit_frame(press, true, false), extent, extent);
        // The layout's framed walkthrough edit as the drag target:
        // the ground point 1.25 m +X, 1.5 m −Z from the grab.
        let target = pointer_pixel([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        state.step_edit(&edit_frame(target, false, false), extent, extent);
        state.step_edit(&edit_frame(target, false, true), extent, extent);
    }

    /// The authored-scene revision's own bytes from a project's
    /// store — the save path's writes (the revision tick, the
    /// content hash, and the content object), read through the same
    /// read-only head→parent walk `scene::load` performs.
    fn scene_revision(root: &std::path::Path) -> (u64, [u8; 32], Vec<u8>) {
        use engine_persist::CanonicalMedium;
        let mut medium = engine_persist::SqliteMedium::open_read_only(root.join("store.db"))
            .map_err(|error| error.to_string())
            .unwrap();
        let mut next = medium.head().map_err(|error| error.to_string()).unwrap();
        while let Some(id) = next {
            let record = medium
                .read_record(&id)
                .map_err(|error| error.to_string())
                .unwrap();
            if record
                .idempotency_key
                .as_deref()
                .is_some_and(|key| key.starts_with(b"postrust/editor-scene/"))
            {
                let [hash] = record.content_refs.as_slice() else {
                    panic!("the authored scene revision references one object");
                };
                let content = medium
                    .read_object(hash)
                    .map_err(|error| error.to_string())
                    .unwrap();
                return (record.tick, *hash.as_bytes(), content);
            }
            next = record.parent;
        }
        panic!("no authored scene revision in {}", root.display());
    }

    /// WITNESS 6 (save + reopen, the M2 exit demonstration's CPU
    /// half): the interactive drag moves the crate, the hub's Save
    /// action writes through [`ProjectService::move_object`] — and for the
    /// same final translation the bytes THE SAVE WRITES (the
    /// authored-scene revision: content object, content hash,
    /// revision tick) are BYTE-IDENTICAL to the `--app move`
    /// terminal scaffold's (main.rs's `Command::AppProject` `Move` arm:
    /// `ProjectService::open` → `move_object` → `close`, the exact
    /// sequence this witness twins; the store file beyond the scene
    /// chain carries the instance-specific initial snapshot, so the
    /// save path's own bytes are the honest bar — see the
    /// comparison below). After save + close + reopen the object ID
    /// and translation recover exactly, and the reopened editor
    /// starts clean (no dirty flag, the working translation reset
    /// to the durable one).
    #[test]
    fn the_interactive_edit_saves_reopens_and_matches_the_scaffold_store_bytes() {
        let root = scratch_root();
        // Both projects carry the SAME folder name — the campaign
        // name enters the store, so the byte comparison must hold
        // the name fixed and vary only the parent.
        fs::create_dir(root.join("interactive")).unwrap();
        fs::create_dir(root.join("scaffold")).unwrap();
        let interactive_dir = root.join("interactive/project");
        let scaffold_dir = root.join("scaffold/project");

        // The interactive path: the hub creates the project, the
        // edit machine drags the crate (the same frames the loop
        // steps), the Save action writes, Close ends the session.
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(interactive_dir.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        let translation = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            drag_the_crate(state);
            let translation = state.edit.translation();
            assert!(state.edit.dirty(), "the completed drag set the dirty flag");
            assert!(
                (translation[0] - 1.25).abs() < 0.05
                    && translation[1] == 0.0
                    && (translation[2] + 1.5).abs() < 0.05,
                "the drag performs the layout's walkthrough edit: {translation:?}"
            );
            translation
        };
        hub.apply(Action::Save);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("save left the project screen");
            };
            assert!(!state.edit.dirty(), "the save cleared the dirty flag");
            assert_eq!(
                state.service.object().translation,
                translation,
                "the hub save wrote the working translation through move_object"
            );
        }
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // The scaffold twin: main.rs's `--app move` call sequence,
        // verbatim — create, open is implicit in create's session,
        // move_object at the SAME final translation, close.
        let mut scaffold = ProjectService::create(&scaffold_dir).unwrap();
        let id = scaffold.object().id;
        scaffold.move_object(id, translation).unwrap();
        scaffold.close().unwrap();

        // The determinism bar, on the bytes THE EDIT WRITES: the
        // authored-scene revision's content object (the encoded
        // `SceneObject` the save appends), its content hash, and
        // its revision tick — byte-identical across the two paths
        // for the same final translation. The store FILE beyond
        // the scene chain carries the campaign's initial snapshot,
        // whose bytes are instance-specific (two `--app new`
        // campaigns with identical names already differ at byte
        // ~8102 — measured; a pre-existing property outside this
        // lane's ownership, flagged in its report), so whole-file
        // comparison is not the honest bar — the save path's own
        // bytes are.
        let interactive = scene_revision(&interactive_dir);
        let scaffold = scene_revision(&scaffold_dir);
        assert_eq!(
            interactive.0, scaffold.0,
            "the save lands at the same campaign tick on both paths"
        );
        assert_eq!(interactive.1, scaffold.1, "the content hash is identical");
        assert_eq!(
            interactive.2, scaffold.2,
            "the interactive save and the --app move scaffold write byte-identical scene content"
        );

        // The restart check, interactive form: reopen recovers the
        // ID and translation exactly, and starts clean.
        let mut relaunched = test_hub(&root);
        relaunched.apply(Action::Choose(ProjectChoice::Open));
        relaunched.text(interactive_dir.to_str().unwrap());
        relaunched.apply(Action::Confirm);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        {
            let Screen::Project(state) = &relaunched.screen else {
                panic!("open did not recover a project");
            };
            assert_eq!(state.service.object().id, 1);
            assert_eq!(
                state.service.object().translation,
                translation,
                "the ID and translation recover exactly"
            );
            assert_eq!(state.edit.translation(), translation);
            assert!(!state.edit.dirty(), "reopen starts clean");
        }
        relaunched.apply(Action::Close);
        fs::remove_dir_all(root).unwrap();
    }

    /// Drives one full interactive drag through the project
    /// screen's edit step (the ordered transitions, op minting,
    /// and selection mirror also used by the live router). The m2c helper above drives the
    /// machine half alone; this drives the M3 loop path. The press
    /// aims at the crate's CURRENT center — the pick follows the
    /// object, so the helper works from any starting pose.
    fn drag_the_crate_stepwise(state: &mut ProjectScreen) -> [f32; 3] {
        let extent = MENU_SIZE;
        let current = state.edit.translation();
        let press = pointer_pixel([current[0], 0.5, current[2]]);
        let (origin, direction) = viewport::pointer_ray(press, extent);
        let anchor = viewport::ground_point(origin, direction)
            .expect("the crate's center aims below the horizon");
        state.step_edit(&edit_frame(press, true, false), extent, extent);
        // The layout's framed walkthrough edit as the drag target:
        // the ground point 1.25 m +X, 1.5 m −Z from the grab.
        let target = pointer_pixel([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        state.step_edit(&edit_frame(target, false, false), extent, extent);
        state.step_edit(&edit_frame(target, false, true), extent, extent);
        state.edit.translation()
    }

    /// M3 WITNESS (the exit demonstration, headless — EDITOR-ROADMAP
    /// M3's own line): drag the crate, change its transform
    /// numerically, undo twice, redo twice, save, and reopen. The
    /// numeric edit routes through the SAME operation the completed
    /// drag committed (two ops for two edits); each undo restores
    /// the prior op's before-value and the second undo returns the
    /// working translation to the SAVED one — the dirty flag
    /// honestly clears; redo re-applies both; the save writes; the
    /// reopen recovers the exact translation with the IN-MEMORY
    /// op-stack born empty (its own m3e contract — the journal's
    /// surviving history is the m4 witnesses' subject); and the
    /// save bytes the undo/redo-mediated session writes are
    /// byte-identical to the `--app move` scaffold's at the same
    /// final translation (the journaled inverse/forward
    /// transactions append revisions, but the HEAD scene content
    /// the save leaves is the same bytes the direct scaffold
    /// writes).
    #[test]
    fn the_m3_exit_demonstration_undo_redo_save_and_reopen() {
        let root = scratch_root();
        fs::create_dir(root.join("edited")).unwrap();
        fs::create_dir(root.join("scaffold")).unwrap();
        let edited_dir = root.join("edited/project");
        let scaffold_dir = root.join("scaffold/project");

        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(edited_dir.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // DRAG the crate — the loop's own per-frame drive.
        let dragged = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            let dragged = drag_the_crate_stepwise(state);
            assert_eq!(
                state.service.in_session_undo_depth(),
                1,
                "one undo entry per completed drag (the owner's ruling)"
            );
            assert_eq!(
                state.outliner.selected(),
                Some(1),
                "the drag's press selected the crate — the viewport pick mirrors into the outliner"
            );
            assert!(state.edit.dirty());
            dragged
        };

        // CHANGE THE TRANSFORM NUMERICALLY — the loop's own pointer
        // and commit decisions: the outliner row click (the sync
        // ruling's panel half), then the field entry and its
        // commit. The row click routes through the layout's real
        // hit test.
        let layout = Layout::new(MENU_SIZE);
        let row = layout.outliner_row_at(MENU_SIZE, OUTLINER_POINT);
        assert_eq!(row, Some(0), "the row's hit rect selects slot 0");
        match hub.project_press(None, row, None, false) {
            ProjectPress::Hud => {}
            other => panic!("a row click is a HUD press, not {other:?}"),
        }
        let field = layout.inspector_field_at(MENU_SIZE, INSPECTOR_X_POINT);
        assert_eq!(field, Some(0), "the X field's hit rect selects axis 0");
        match hub.project_press(field, None, None, false) {
            ProjectPress::BeginEntry => {}
            other => panic!("a field press begins the entry, not {other:?}"),
        }
        hub.text("2.5");
        hub.commit_inspector_entry();
        let numeric = {
            let Screen::Project(state) = &hub.screen else {
                panic!("the commit left the project screen");
            };
            assert!(!state.inspector.is_active(), "the commit ended the entry");
            assert_eq!(
                state.service.in_session_undo_depth(),
                2,
                "the numeric edit committed the SAME op type"
            );
            assert_eq!(
                state.edit.translation(),
                [2.5, dragged[1], dragged[2]],
                "one axis changes; the other two hold"
            );
            assert!(state.edit.dirty());
            state.edit.translation()
        };

        // UNDO TWICE: the numeric edit first, then the drag — the
        // second undo returns the working translation to the SAVED
        // (born) one, so the dirty flag honestly clears.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("undo left the project screen");
            };
            assert!(state.undo());
            assert_eq!(
                state.edit.translation(),
                dragged,
                "undo restores the numeric edit's before"
            );
            assert!(state.undo());
            assert_eq!(
                state.edit.translation(),
                [0.0; 3],
                "the second undo restores the drag's before — the born pose"
            );
            assert!(
                !state.edit.dirty(),
                "undo returning to the saved translation clears the dirty flag honestly"
            );
            assert!(!state.undo(), "the history is empty");
            // REDO TWICE: both edits re-apply in order.
            assert!(state.redo());
            assert_eq!(state.edit.translation(), dragged);
            assert!(state.redo());
            assert_eq!(state.edit.translation(), numeric);
            assert!(!state.redo(), "the branch is empty");
            // N1 (handoff-21814363): the redo's baseline reconcile
            // leaves the machine HONESTLY CLEAN — the re-applied
            // value is durable the moment the step accepted, so a
            // dirty flag over it would be the stale-baseline lie the
            // repair closes (the release blocker's own face).
            assert!(
                !state.edit.dirty(),
                "the redo's re-applied value is durable — the flag reads clean honestly"
            );
        }

        // SAVE: the working translation becomes durable.
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("save left the project screen");
            };
            assert!(!state.edit.dirty());
            assert_eq!(
                state.service.object().translation,
                numeric,
                "the hub save wrote the working translation through move_object"
            );
            assert_eq!(
                state.service.in_session_undo_depth(),
                2,
                "the save keeps the in-session history"
            );
        }
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // The scaffold twin at the SAME final translation — the
        // determinism bar: the undo/redo-mediated session's save
        // bytes are byte-identical to the direct scaffold's.
        let mut scaffold = ProjectService::create(&scaffold_dir).unwrap();
        scaffold.move_object(1, numeric).unwrap();
        scaffold.close().unwrap();
        let edited = scene_revision(&edited_dir);
        let twin = scene_revision(&scaffold_dir);
        assert_eq!(edited.0, twin.0, "the save lands at the same campaign tick");
        assert_eq!(edited.1, twin.1, "the content hash is identical");
        assert_eq!(
            edited.2, twin.2,
            "the undo/redo-mediated save and the --app move scaffold write byte-identical scene content"
        );

        // REOPEN: the ID and translation recover exactly — and the
        // IN-MEMORY op-stack does not survive the restart (born
        // empty at open — its own m3e contract, the assertions
        // below). The M4 journal-as-undo adapter recovers the
        // journal's surviving history into its tail BESIDE the
        // stack (the m4 witnesses pin that survival); this
        // demonstration's session left the stack's contract
        // untouched.
        let mut relaunched = test_hub(&root);
        relaunched.apply(Action::Choose(ProjectChoice::Open));
        relaunched.text(edited_dir.to_str().unwrap());
        relaunched.apply(Action::Confirm);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        {
            let Screen::Project(state) = &relaunched.screen else {
                panic!("open did not recover a project");
            };
            assert_eq!(state.service.object().id, 1);
            assert_eq!(
                state.service.object().translation,
                numeric,
                "the ID and translation recover exactly"
            );
            assert_eq!(state.edit.translation(), numeric);
            assert!(!state.edit.dirty(), "reopen starts clean");
            assert_eq!(state.outliner.selected(), None, "reopen selects nothing");
            assert!(!state.inspector.is_active());
            assert_eq!(
                state.service.in_session_undo_depth(),
                0,
                "undo history does not survive restart at M3 (the owner's ruling)"
            );
            assert!(!state.service.in_session_can_undo() && !state.service.in_session_can_redo());
        }
        relaunched.apply(Action::Close);
        fs::remove_dir_all(root).unwrap();
    }

    /// M3/#226 WITNESS (the bit-exact numeric law at the hub's own
    /// door): a typed −0.0 over a +0.0 axis COMMITS — the wire bits
    /// differ, so the edit restores the working translation, records
    /// its history entry, and sets dirty like any real edit — never
    /// the `f32 ==` that read a sign-only flip as "equal to the
    /// axis's current one" and returned before the restore/record
    /// (the exact class the #226 seam retires; RED at base at the
    /// hub's own gate, which this witness isolates from the service
    /// seam below it).
    #[test]
    fn a_signed_zero_numeric_edit_commits_and_records() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("flipped").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // The born crate sits at [0.0; 3]: typing "-0" into the X
        // field is a sign-only flip. The field needs a selection
        // first (the m2c clean-start contract: nothing selected on a
        // fresh project) — the outliner's row press selects WITHOUT
        // moving, keeping the translation at the born pose.
        match hub.project_press(None, Some(0), None, false) {
            ProjectPress::Hud => {}
            other => panic!("a row press selects, not {other:?}"),
        }
        let layout = Layout::new(MENU_SIZE);
        let field = layout.inspector_field_at(MENU_SIZE, INSPECTOR_X_POINT);
        match hub.project_press(field, None, None, false) {
            ProjectPress::BeginEntry => {}
            other => panic!("a field press begins the entry, not {other:?}"),
        }
        hub.text("-0");
        hub.commit_inspector_entry();
        assert!(
            hub.error.is_none(),
            "the flip is a legal value: {:?}",
            hub.error
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the commit left the project screen");
            };
            assert!(!state.inspector.is_active(), "the commit ended the entry");
            assert!(
                state.edit.dirty(),
                "the sign-only flip is a real unsaved edit"
            );
            assert_eq!(
                state.service.in_session_undo_depth(),
                1,
                "the flip recorded its history entry"
            );
            assert_eq!(
                state.edit.translation()[0].to_bits(),
                (-0.0f32).to_bits(),
                "the working translation carries the flipped bits"
            );
            assert_eq!(
                state.edit.translation()[1..],
                [0.0f32, 0.0][..],
                "the other axes hold"
            );
        }
        hub.apply(Action::Quit);
        let _ = fs::remove_dir_all(root);
    }

    /// M3 WITNESS (the correction path, the roadmap's exit line):
    /// INVALID numeric input refuses the commit, names the field in
    /// the error line, leaves the entry LIVE with the author's
    /// draft, and the last valid value holds — then the corrected
    /// draft commits, and the viewport stays usable throughout: a
    /// fresh drag after the entry closes commits through the
    /// machine exactly as before (the never-fight arbitration
    /// returns the keyboard and the pointer to the viewport).
    #[test]
    fn invalid_numeric_input_leaves_a_correction_path_and_the_viewport_usable() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("corrected").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        let held = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            let held = drag_the_crate_stepwise(state);
            assert!(state.edit.dirty());
            held
        };
        // Begin the X field's entry through the pointer decision.
        let layout = Layout::new(MENU_SIZE);
        let field = layout.inspector_field_at(MENU_SIZE, INSPECTOR_X_POINT);
        match hub.project_press(field, None, None, false) {
            ProjectPress::BeginEntry => {}
            other => panic!("a field press begins the entry, not {other:?}"),
        }
        // Type garbage and commit: the refusal names the field, the
        // entry stays live, and the last valid value holds.
        hub.text("soon");
        hub.commit_inspector_entry();
        assert!(
            hub.error.as_deref().unwrap().contains("X"),
            "the refusal names the field: {:?}",
            hub.error
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the refusal left the project screen");
            };
            assert!(
                state.inspector.is_active(),
                "the entry stays live (the correction path)"
            );
            assert_eq!(
                state.edit.translation(),
                held,
                "the last valid value holds — never state a store could not hold"
            );
            assert_eq!(
                state.service.in_session_undo_depth(),
                1,
                "the refused commit minted no op"
            );
        }
        // The keyboard suspension while the entry is live: an S
        // routes into the entry, not Save (the never-fight key
        // half).
        assert_eq!(
            hub.key_route(Keycode::S, false, false),
            KeyRoute::Entry,
            "an S typed into the field must not Save"
        );
        // The correction: replace the draft and commit.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the correction left the project screen");
            };
            state.inspector.select_whole_draft();
        }
        hub.text("3.5");
        hub.commit_inspector_entry();
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the corrected commit left the project screen");
            };
            assert!(hub.error.is_none(), "{:?}", hub.error);
            assert!(!state.inspector.is_active());
            assert_eq!(state.edit.translation(), [3.5, held[1], held[2]]);
            assert_eq!(
                state.service.in_session_undo_depth(),
                2,
                "the corrected draft committed one op"
            );
        }
        // The cancel path: begin the Y field, type garbage, cancel —
        // the draft discards and the value holds.
        let field = layout.inspector_field_at(MENU_SIZE, INSPECTOR_Y_POINT);
        assert_eq!(field, Some(1), "the Y field's hit rect selects axis 1");
        match hub.project_press(field, None, None, false) {
            ProjectPress::BeginEntry => {}
            other => panic!("a field press begins the entry, not {other:?}"),
        }
        hub.text("nope");
        hub.cancel_inspector_entry();
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the cancel left the project screen");
            };
            assert!(!state.inspector.is_active(), "the cancel ended the entry");
            assert_eq!(
                state.edit.translation(),
                [3.5, held[1], held[2]],
                "the cancel discards the draft — the last valid value holds"
            );
        }
        // THE VIEWPORT STAYS USABLE: a fresh drag commits through
        // the machine exactly as before (the keyboard and pointer
        // returned to the viewport with the entry closed).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the drag left the project screen");
            };
            let again = drag_the_crate_stepwise(state);
            assert_ne!(
                again,
                [3.5, held[1], held[2]],
                "the fresh drag moved the crate"
            );
            assert_eq!(
                state.service.in_session_undo_depth(),
                3,
                "the drag committed through the same op type"
            );
            assert!(state.edit.dirty());
        }
        hub.apply(Action::Close);
        fs::remove_dir_all(root).unwrap();
    }

    /// M3 WITNESS (the keyboard routing): the project screen's keys
    /// route through the never-fight contract — with NO entry
    /// live, the m2c button shortcuts hold and Ctrl+Z/Ctrl+Y route
    /// undo/redo; with an entry LIVE, every key routes into the
    /// entry (button shortcuts, undo, and redo all suspend); and
    /// the m2c routing on the other screens is unchanged.
    #[test]
    fn the_keyboard_routes_through_the_never_fight_contract() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("routed").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // No entry live: the m2c shortcuts hold; undo/redo route.
        assert_eq!(
            hub.key_route(Keycode::S, false, false),
            KeyRoute::Action(Action::Save)
        );
        assert_eq!(hub.key_route(Keycode::Z, true, false), KeyRoute::Undo);
        assert_eq!(hub.key_route(Keycode::Y, true, false), KeyRoute::Redo);
        assert_eq!(hub.key_route(Keycode::Z, true, true), KeyRoute::None);
        // An entry live: everything routes into it.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            state.outliner.select(1);
            state.inspector.begin(2, state.edit.translation());
        }
        for key in [Keycode::S, Keycode::C, Keycode::Q] {
            assert_eq!(
                hub.key_route(key, false, false),
                KeyRoute::Entry,
                "{key:?} typed into the field must not fire its button"
            );
        }
        assert_eq!(
            hub.key_route(Keycode::Z, true, false),
            KeyRoute::Entry,
            "undo suspends while the entry owns the keyboard"
        );
        assert_eq!(
            hub.key_route(Keycode::Y, true, false),
            KeyRoute::Entry,
            "redo suspends while the entry owns the keyboard"
        );
        assert_eq!(
            hub.key_route(Keycode::Return, false, false),
            KeyRoute::CommitEntry
        );
        assert_eq!(
            hub.key_route(Keycode::KpEnter, false, false),
            KeyRoute::CommitEntry
        );
        assert_eq!(
            hub.key_route(Keycode::Escape, false, false),
            KeyRoute::CancelEntry
        );
        // A draft edit routes into the entry and edits the draft.
        assert_eq!(
            hub.key_route(Keycode::Backspace, false, false),
            KeyRoute::Entry
        );
        hub.cancel_inspector_entry();
        // The m2c routing on the other screens is unchanged: Home's
        // N opens the new-project path; the path screen's Enter
        // confirms.
        hub.apply(Action::Close);
        hub.apply(Action::Back);
        assert!(matches!(hub.screen, Screen::Home));
        assert_eq!(
            hub.key_route(Keycode::N, false, false),
            KeyRoute::Action(Action::Choose(ProjectChoice::New))
        );
        hub.apply(Action::Choose(ProjectChoice::New));
        assert_eq!(
            hub.key_route(Keycode::Return, false, false),
            KeyRoute::Action(Action::Confirm)
        );
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS 5 (dirty indicator, view half): the project screen's
    /// view carries the dirty indicator while the edit is unsaved —
    /// and the save's clearing changes the rendered surface back.
    /// The summary line shows the WORKING translation (the current
    /// authored state), not the durable one.
    #[test]
    fn the_project_view_shows_the_dirty_indicator_until_the_save() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("indicator").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        let extent = MENU_SIZE;
        let layout = Layout::new(extent);
        let mut view = HubView::default();
        // Before any edit: clean.
        view.build(layout, &hub);
        let clean = view.vertices.len();
        // A completed drag: dirty — the view gains the indicator.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            drag_the_crate(state);
            let translation = state.edit.translation();
            assert!(state.edit.dirty());
            assert_ne!(
                state.service.object().translation,
                translation,
                "the working translation is ahead of the durable one"
            );
        }
        view.build(layout, &hub);
        let dirty = view.vertices.len();
        assert!(
            dirty > clean,
            "the dirty indicator adds to the rendered surface ({dirty} vs {clean})"
        );
        // The save clears it: the indicator's quads leave the
        // surface (the summary keeps showing the now-durable
        // translation, so the exact count is the clean shape plus
        // the translation's own text — the invariant is the
        // indicator's presence and absence).
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        view.build(layout, &hub);
        let saved = view.vertices.len();
        assert!(
            saved < dirty,
            "the save's clearing removes the indicator's quads ({saved} vs {dirty})"
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("save left the project screen");
            };
            assert!(!state.edit.dirty());
            assert_eq!(state.service.object().translation, state.edit.translation());
        }
        hub.apply(Action::Close);
        fs::remove_dir_all(root).unwrap();
    }

    /// A walking intent for the play-frame drives (the same intent
    /// the loop's mapping produces for a held W).
    fn play_forward() -> engine_core::MoveIntent {
        engine_core::MoveIntent {
            forward: 1,
            ..engine_core::MoveIntent::default()
        }
    }

    /// M4 WITNESS (the exit demonstration's play legs, headless —
    /// EDITOR-ROADMAP M4's own line): edit the room, play, pause,
    /// advance exactly one tick, stop — the authored room returns
    /// with its original state. The isolation contract is proven at
    /// every leg: the store's authored-scene revision (tick, content
    /// hash, content bytes) and the editor's WHOLE state (working
    /// translation, dirty flag, op depth, selection) hold through
    /// the session — MID-SESSION, while the runtime player has
    /// demonstrably diverged from the spawn — and return identically
    /// after the stop. The keyboard routes name the never-fight
    /// contract at each transition.
    #[test]
    fn the_m4_play_legs_edit_play_pause_step_stop_and_the_authored_room_returns() {
        let root = scratch_root();
        fs::create_dir(root.join("edited")).unwrap();
        let project_dir = root.join("edited/project");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(project_dir.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // EDIT the room — the M3 exit demonstration's own drag (the
        // loop's own per-frame drive).
        let (working, dirty, ops, selected) = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            let working = drag_the_crate_stepwise(state);
            assert!(state.edit.dirty());
            (
                working,
                state.edit.dirty(),
                state.service.in_session_undo_depth(),
                state.outliner.selected(),
            )
        };
        assert_eq!(ops, 1, "the completed drag minted its one op");
        let revision_before = scene_revision(&project_dir);

        // PLAY: the P route (the keyboard contract) starts the
        // session — the runtime instance derives from the authored
        // scene at play-start.
        assert_eq!(
            hub.key_route(Keycode::P, false, false),
            KeyRoute::Action(Action::Play)
        );
        hub.apply(Action::Play);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // The §1a PLAYER scenario: the reference room's player spawn
        // (the layout's feet, facing into the room), and the runtime
        // DIVERGES while the authored room holds — frames with a
        // walking intent move the player (the loop's own frame
        // drive: the same `play.frame` call).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("play left the project screen");
            };
            let play = state.play.as_mut().expect("the play session");
            let readout = play.readout();
            assert_eq!(readout.player.position, [0.0, 0.0, 2.5], "the §1a spawn");
            assert_eq!(readout.player.yaw, 0.0);
            assert_eq!(readout.phase, PlayPhase::Running);
            for _ in 0..30 {
                play.frame(Duration::from_millis(16), play_forward());
            }
            let readout = play.readout();
            assert!(readout.tick >= 25, "the live clock executed its ticks");
            assert!(
                readout.player.position[2] < 2.4,
                "the player walked into the room (the runtime diverges): {:?}",
                readout.player.position
            );
        }
        // The isolation contract, MID-SESSION: no save happened and
        // the editor state held.
        assert_eq!(
            scene_revision(&project_dir),
            revision_before,
            "the authored-scene revision is untouched while playing"
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the mid-session check left the project screen");
            };
            assert_eq!(state.edit.translation(), working);
            assert_eq!(state.edit.dirty(), dirty);
            assert_eq!(state.service.in_session_undo_depth(), ops);
            assert_eq!(state.outliner.selected(), selected);
        }

        // A step request while RUNNING is the silent no-op (the live
        // clock owns advancement — the request never queues).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the step check left the project screen");
            };
            let play = state.play.as_mut().unwrap();
            let ticks = play.readout().tick;
            play.request_step();
            play.frame(Duration::ZERO, engine_core::MoveIntent::default());
            assert_eq!(play.readout().tick, ticks);
        }

        // PAUSE: the P route toggles the freeze; frozen frames with
        // a walking intent change NOTHING.
        assert_eq!(
            hub.key_route(Keycode::P, false, false),
            KeyRoute::Action(Action::Pause)
        );
        hub.apply(Action::Pause);
        let frozen = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("pause left the project screen");
            };
            let play = state.play.as_mut().unwrap();
            assert_eq!(play.phase(), PlayPhase::Paused);
            let frozen = play.readout();
            for _ in 0..10 {
                play.frame(Duration::from_millis(16), play_forward());
            }
            assert_eq!(play.readout(), frozen, "the freeze holds");
            frozen
        };

        // STEP: exactly one tick — the T route's request, consumed
        // by the frame's drive with the frame's intent.
        assert_eq!(
            hub.key_route(Keycode::T, false, false),
            KeyRoute::Action(Action::Step)
        );
        hub.apply(Action::Step);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the step left the project screen");
            };
            let play = state.play.as_mut().unwrap();
            play.frame(Duration::ZERO, play_forward());
            assert_eq!(
                play.readout().tick,
                frozen.tick + 1,
                "the step advanced EXACTLY one tick"
            );
            assert!(
                play.readout().player.position[2] < frozen.player.position[2],
                "the stepped tick walked the player one tick's walk"
            );
        }

        // STOP: the Esc route ends the session — the authored room
        // returns with its original state (the isolation contract's
        // own bar: the store's revision bytes AND the editor's whole
        // state).
        assert_eq!(
            hub.key_route(Keycode::Escape, false, false),
            KeyRoute::Action(Action::Stop)
        );
        hub.apply(Action::Stop);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("stop left the project screen");
            };
            assert!(state.play.is_none(), "the session ended");
            assert_eq!(
                state.edit.translation(),
                working,
                "the working translation returns"
            );
            assert_eq!(state.edit.dirty(), dirty, "the dirty flag returns");
            assert_eq!(
                state.service.in_session_undo_depth(),
                ops,
                "the op history returns"
            );
            assert_eq!(state.outliner.selected(), selected, "the selection returns");
            assert!(!state.inspector.is_active());
        }
        assert_eq!(
            scene_revision(&project_dir),
            revision_before,
            "the authored-scene revision is byte-identical through the \
             whole play session"
        );
        // The editor routing returns: S saves again.
        assert_eq!(
            hub.key_route(Keycode::S, false, false),
            KeyRoute::Action(Action::Save)
        );

        // The session replays from the same authored state: a second
        // play derives again (and stops clean).
        hub.apply(Action::Play);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        assert!(hub.playing());
        hub.apply(Action::Stop);
        assert_eq!(
            scene_revision(&project_dir),
            revision_before,
            "the second session changed nothing either"
        );
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        fs::remove_dir_all(root).unwrap();
    }

    /// M4 WITNESS (the never-fight contract's play half): play
    /// REFUSES to start while a drag is in flight or an inspector
    /// entry is live (the interaction owns the working translation /
    /// the keyboard — the same refusal shape undo/redo take), and
    /// while playing the editor shortcuts SUSPEND (Save, Close,
    /// undo, redo — the play surface owns the keyboard; Quit stays,
    /// the player is never trapped), panel presses are consumed (no
    /// entry begins, no row selects), and text routes nowhere. After
    /// the stop the editor routing returns EXACTLY.
    #[test]
    fn play_suspends_the_editor_surface_and_refuses_to_start_mid_interaction() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("routing").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // Refused while a DRAG is in flight: the press aims at the
        // crate and holds (the m2c in-flight form).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            let current = state.edit.translation();
            let press = pointer_pixel([current[0], 0.5, current[2]]);
            state.step_edit(&edit_frame(press, true, false), MENU_SIZE, MENU_SIZE);
            assert!(state.edit.drag_in_flight(), "the drag is in flight");
        }
        hub.apply(Action::Play);
        assert!(
            hub.error.as_deref().unwrap().contains("drag"),
            "the refusal names the drag: {:?}",
            hub.error
        );
        assert!(!hub.playing(), "the refusal started no session");
        {
            // Release at the grab point: the drag ends (a click —
            // selection only, no op).
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the release left the project screen");
            };
            let current = state.edit.translation();
            let press = pointer_pixel([current[0], 0.5, current[2]]);
            state.step_edit(&edit_frame(press, false, true), MENU_SIZE, MENU_SIZE);
            assert!(!state.edit.drag_in_flight());
        }

        // Refused while an INSPECTOR ENTRY is live (the selection
        // from the click lets the field press begin one).
        let layout = Layout::new(MENU_SIZE);
        let field = layout.inspector_field_at(MENU_SIZE, INSPECTOR_X_POINT);
        assert_eq!(field, Some(0), "the X field's hit rect selects axis 0");
        match hub.project_press(field, None, None, false) {
            ProjectPress::BeginEntry => {}
            other => panic!("a field press begins the entry, not {other:?}"),
        }
        hub.apply(Action::Play);
        assert!(
            hub.error.as_deref().unwrap().contains("entry"),
            "the refusal names the entry: {:?}",
            hub.error
        );
        assert!(!hub.playing());
        hub.cancel_inspector_entry();

        // Playing: the editor shortcuts suspend; the play actions
        // route; Quit stays.
        hub.apply(Action::Play);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        assert_eq!(
            hub.key_route(Keycode::S, false, false),
            KeyRoute::None,
            "Save suspends while playing"
        );
        assert_eq!(
            hub.key_route(Keycode::C, false, false),
            KeyRoute::None,
            "Close suspends while playing"
        );
        assert_eq!(
            hub.key_route(Keycode::Z, true, false),
            KeyRoute::None,
            "undo suspends while playing (the history is frozen)"
        );
        assert_eq!(
            hub.key_route(Keycode::Y, true, false),
            KeyRoute::None,
            "redo suspends while playing"
        );
        assert_eq!(
            hub.key_route(Keycode::P, false, false),
            KeyRoute::Action(Action::Pause)
        );
        assert_eq!(
            hub.key_route(Keycode::T, false, false),
            KeyRoute::Action(Action::Step)
        );
        assert_eq!(
            hub.key_route(Keycode::Escape, false, false),
            KeyRoute::Action(Action::Stop)
        );
        assert_eq!(
            hub.key_route(Keycode::Q, false, false),
            KeyRoute::Action(Action::Quit),
            "Quit stays while playing — the player is never trapped"
        );

        // The pointer: panel presses are consumed while playing (no
        // entry begins; the frozen editor state — including the
        // outliner's pre-play selection — holds unchanged).
        let selected_before = {
            let Screen::Project(state) = &hub.screen else {
                panic!("the pointer check left the project screen");
            };
            state.outliner.selected()
        };
        match hub.project_press(field, None, None, false) {
            ProjectPress::Hud => {}
            other => panic!("a field press while playing is consumed, not {other:?}"),
        }
        let row = layout.outliner_row_at(MENU_SIZE, OUTLINER_POINT);
        assert_eq!(row, Some(0), "the row's hit rect selects slot 0");
        match hub.project_press(None, row, None, false) {
            ProjectPress::Hud => {}
            other => panic!("a row press while playing is consumed, not {other:?}"),
        }
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the pointer check left the project screen");
            };
            assert!(!state.inspector.is_active(), "no entry began");
            assert_eq!(
                state.outliner.selected(),
                selected_before,
                "the frozen selection holds — a row press while playing \
                 selects nothing"
            );
        }
        // Text routes nowhere while playing.
        hub.text("garbage");
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // Stop: the editor routing returns EXACTLY.
        hub.apply(Action::Stop);
        assert_eq!(
            hub.key_route(Keycode::S, false, false),
            KeyRoute::Action(Action::Save)
        );
        assert_eq!(hub.key_route(Keycode::Z, true, false), KeyRoute::Undo);
        assert_eq!(hub.key_route(Keycode::Y, true, false), KeyRoute::Redo);
        hub.apply(Action::Close);
        fs::remove_dir_all(root).unwrap();
    }

    /// M4 WITNESS (the readout, view half): the playing surface
    /// renders the phase, the tick, and the player state (a distinct
    /// surface from the editor's project screen), the PAUSED phase
    /// redraws its own surface (the phase word and the pause
    /// toggle's label change), and the stop returns the editor's
    /// surface.
    #[test]
    fn the_play_readout_renders_the_phase_tick_and_player_state() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        // The project name is deliberately LONG AND FIXED: the editor
        // surface renders the project path (clipped to 77) and the
        // project name (clipped to 51), and a SHORT name lets the
        // scratch root's run-to-run length (pid digits, the
        // scheduling-dependent scratch seq) leak into the compared
        // vertex counts — on one CI run the shift landed the editor
        // surface exactly ON the playing surface's count and the
        // distinctness assert failed (run 46610261074: 1248 == 1248).
        // A name past BOTH clip windows pins both lines to their
        // fixed-length truncated forms — the surfaces are compared
        // as CONSTANTS, environment-independent (the determinism
        // pillar's own bar for a witness).
        hub.text(
            root.join("readout-surface-witness-name-fixed-long-past-both-clip-windows")
                .to_str()
                .unwrap(),
        );
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        let extent = MENU_SIZE;
        let layout = Layout::new(extent);
        let mut view = HubView::default();
        view.build(layout, &hub);
        let editor_surface = view.vertices.len();

        hub.apply(Action::Play);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // The playing frame advances (the readout is live).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("play left the project screen");
            };
            let play = state.play.as_mut().unwrap();
            for _ in 0..5 {
                play.frame(Duration::from_millis(16), play_forward());
            }
        }
        view.build(layout, &hub);
        let playing_surface = view.vertices.len();
        assert_ne!(
            playing_surface, editor_surface,
            "the play readout replaces the editor panels on the surface"
        );

        hub.apply(Action::Pause);
        view.build(layout, &hub);
        let paused_surface = view.vertices.len();
        assert_ne!(
            paused_surface, playing_surface,
            "the PAUSED phase and the Resume label change the surface"
        );

        hub.apply(Action::Stop);
        view.build(layout, &hub);
        assert_eq!(
            view.vertices.len(),
            editor_surface,
            "the stop returns the editor's surface exactly"
        );
        hub.apply(Action::Close);
        fs::remove_dir_all(root).unwrap();
    }

    /// M4 WITNESS (the playing frame's submission): the camera is
    /// the PRESENTED pose's own product (the E9 interpolated read —
    /// computed independently here through the same Stage-2 helpers,
    /// never re-derived differently in two places), the eye is the
    /// presented camera position, the layers carry the composed
    /// world and the HUD, and the scene half is EXACTLY the editor
    /// frame's dry lit room (the same attached scene renders under
    /// play as under editing — the authored room's own bytes).
    #[test]
    fn the_play_submission_presents_the_interpolated_camera_over_the_authored_room() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("submission").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.apply(Action::Play);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // Settle the spawn and pre-walk one moving tick, then read
        // the submission MID-FRACTION (three quarters into the tick
        // window, no tick due — the interpolated pose differs from
        // the authoritative one).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("play left the project screen");
            };
            let play = state.play.as_mut().unwrap();
            let period = Duration::from_nanos(16_666_666);
            for _ in 0..10 {
                play.frame(period, engine_core::MoveIntent::default());
            }
            play.frame(period, play_forward());
            play.frame(
                Duration::from_nanos(3 * 16_666_666 / 4),
                engine_core::MoveIntent::default(),
            );
        }
        let mut world = Vec::new();
        let submission = {
            let Screen::Project(state) = &hub.screen else {
                panic!("play left the project screen");
            };
            let play = state.play.as_ref().unwrap();
            let aspect = MENU_SIZE.0 as f32 / MENU_SIZE.1 as f32;
            push_play_crate(&mut world, state, play);
            play_submission(aspect, MENU_SIZE, &world, &[], play)
        };

        // The camera: the presented pose's own product.
        let Screen::Project(state) = &hub.screen else {
            panic!("the submission check left the project screen");
        };
        let play = state.play.as_ref().unwrap();
        let pose = play.camera_pose();
        let authoritative = play.readout().player;
        assert!(
            pose.position[2] > authoritative.position[2],
            "mid-fraction the presented camera lags the authoritative \
             pose by the interpolation window ({} vs {})",
            pose.position[2],
            authoritative.position[2]
        );
        let view = crate::math::camera_view(pose.position, pose.yaw, pose.pitch, pose.roll);
        let projection = crate::math::perspective(
            FRAC_PI_3,
            MENU_SIZE.0 as f32 / MENU_SIZE.1 as f32,
            0.1,
            200.0,
        );
        assert_eq!(
            submission.camera.view_proj,
            crate::math::mul(&projection, &view),
            "the camera is the presented pose's own product"
        );
        assert_eq!(submission.camera.eye, pose.position);
        assert_eq!(submission.output.window_size, MENU_SIZE);

        // The scene half: EXACTLY the editor frame's dry lit room
        // (field-for-field — the same day-preset light, the same
        // off passes; `SceneFrame` carries non-PartialEq layers).
        let editor = viewport::project_submission(
            crate::app::nav::NavCamera::default(),
            MENU_SIZE.0 as f32 / MENU_SIZE.1 as f32,
            MENU_SIZE,
            &[],
            &[],
        );
        let scene = submission
            .scene
            .as_ref()
            .expect("the play frame declares the room");
        let editor_scene = editor
            .scene
            .as_ref()
            .expect("the editor frame declares the room");
        assert_eq!(scene.light, editor_scene.light, "the same day-preset light");
        assert!(scene.shadows.is_none() && editor_scene.shadows.is_none());
        assert!(scene.population.is_none() && editor_scene.population.is_none());
        assert!(scene.population_snapshot.is_none() && editor_scene.population_snapshot.is_none());
        assert!(scene.sky.is_none() && editor_scene.sky.is_none());
        assert!(!scene.post && !editor_scene.post);
        assert!(scene.wet.is_none() && editor_scene.wet.is_none());
        assert_eq!(scene.light, viewport::editor_light());
        assert!(
            !submission.layers.world.is_empty(),
            "the crate rides the world layer"
        );
        assert!(submission.layers.hud.is_empty(), "the passed HUD rides");
        hub.apply(Action::Stop);
        hub.apply(Action::Close);
        fs::remove_dir_all(root).unwrap();
    }

    /// Exercise the window's retained world buffer against independently
    /// rebuilt boxes. The caller supplies the expected visible poses in order.
    fn measure_play_world(state: &ProjectScreen, workload: &str, poses: &[[f32; 3]]) {
        use engine_animation::pod::cast_slice;
        use std::time::Instant;

        let play = state.play.as_ref().unwrap();
        assert!(!play.driver_continuation().record_trace);
        let expected: Vec<_> = poses
            .iter()
            .copied()
            .flat_map(viewport::crate_world_vertices)
            .collect();
        let mut world = Vec::new();
        push_play_crate(&mut world, state, play);
        let capacity = world.capacity();
        let mut times = [0; 101];
        let (calls, _, _) = crate::test_allocations::measure(1, || {
            for time in &mut times {
                let start = Instant::now();
                push_play_crate(&mut world, state, play);
                *time = start.elapsed().as_nanos();
                assert_eq!(world.capacity(), capacity);
                assert_eq!(cast_slice::<_, u8>(&world), cast_slice::<_, u8>(&expected));
            }
        });
        assert_eq!(calls, 0, "warmed Play vertices allocated");
        times.sort_unstable();
        println!(
            "PLAY_HUB workload={workload} vertices={} samples=101 median_ns={} p99_ns={} allocation_calls={calls}",
            world.len(),
            times[50],
            times[99]
        );
    }

    /// R4-1c WITNESS (the hub fallback box): the playing frame's
    /// world layer renders the DYNAMIC crate — the session body's
    /// current box, pushed clear of the authored translation by the
    /// walking player — through the same composition the run loop
    /// uses, never the frozen edit translation. The authored room
    /// is untouched (the isolation contract's other leg), so the
    /// edit translation still names the spawn while the fallback
    /// box rides the body.
    #[test]
    fn the_play_world_layer_tracks_the_dynamic_crate_box() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("dynamic-crate").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.apply(Action::Play);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // Settle the spawn, then walk into the crate: the player
        // pushes it across the room (the dynamic course).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("play left the project screen");
            };
            let play = state.play.as_mut().unwrap();
            let period = Duration::from_nanos(16_666_666);
            for _ in 0..40 {
                play.frame(period, engine_core::MoveIntent::default());
            }
            for _ in 0..90 {
                play.frame(period, play_forward());
            }
        }

        let Screen::Project(state) = &hub.screen else {
            panic!("the world-layer check left the project screen");
        };
        let play = state.play.as_ref().unwrap();
        let authored = state.edit.translation();
        let dynamic = play.crate_translation();
        measure_play_world(state, "pushed-body", &[dynamic]);
        assert!(
            dynamic[2] < authored[2] - 0.5,
            "the player pushed the crate clear of its authored \\
             translation (authored {authored:?}, dynamic {dynamic:?})"
        );

        // The run loop's composition: the fallback box at the
        // BODY's read, not the edit translation.
        let mut world = Vec::new();
        push_play_crate(&mut world, state, play);
        assert_eq!(
            world,
            viewport::crate_world_vertices(dynamic),
            "the fallback box is the body's box"
        );
        assert_ne!(
            world,
            viewport::crate_world_vertices(authored),
            "the pushed crate no longer renders at the authored spot"
        );
        assert_eq!(
            state.edit.translation(),
            authored,
            "the runtime push never moved the authored translation"
        );

        hub.apply(Action::Stop);
        hub.apply(Action::Close);
        fs::remove_dir_all(root).unwrap();
    }

    /// M4 WITNESS (the exit demonstration's undo legs — the
    /// journal-as-undo adapter, the M4M5 chain directive §1b,
    /// OWNER-RATIFIED): the m3e authoring session, ONE undo, save,
    /// quit, and reopen. The undo is the JOURNALED INVERSE — the
    /// op's before-value commits as a new authored-scene revision
    /// through the same append path [`ProjectService::move_object`]
    /// drives — so the journal holds the transition the restart
    /// recovers the history from: the in-memory op-stack still
    /// dies at the close (the m3e contract, asserted by the m3e
    /// exit demonstration), but the reopened project OFFERS the
    /// history again — a further undo restores the PRE-EDIT value
    /// (the born pose) through a second journaled inverse, redo
    /// re-applies it, and the recovered depth is exactly the
    /// journaled transitions (one pair here; the next undo
    /// refuses). The byte-identity bar: the undo-mediated session's
    /// head scene revision is byte-identical to the `--app move`
    /// scaffold's at the same final translation. RED at base:
    /// before the adapter, the history died with the close — the
    /// reopened undo refused (m3e's own module doc said so).
    #[test]
    fn the_m4_undo_history_survives_the_restart() {
        let root = scratch_root();
        fs::create_dir(root.join("edited")).unwrap();
        fs::create_dir(root.join("scaffold")).unwrap();
        let edited_dir = root.join("edited/project");
        let scaffold_dir = root.join("scaffold/project");

        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(edited_dir.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // The m3e authoring session: drag the crate (edit 1), then
        // change the transform numerically (edit 2) through the
        // loop's own pointer and commit decisions.
        let dragged = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            let dragged = drag_the_crate_stepwise(state);
            assert_eq!(
                state.service.in_session_undo_depth(),
                1,
                "the drag minted its one op"
            );
            dragged
        };
        {
            let layout = Layout::new(MENU_SIZE);
            let row = layout.outliner_row_at(MENU_SIZE, OUTLINER_POINT);
            assert_eq!(row, Some(0), "the row's hit rect selects slot 0");
            match hub.project_press(None, row, None, false) {
                ProjectPress::Hud => {}
                other => panic!("a row click is a HUD press, not {other:?}"),
            }
            let field = layout.inspector_field_at(MENU_SIZE, INSPECTOR_X_POINT);
            assert_eq!(field, Some(0), "the X field's hit rect selects axis 0");
            match hub.project_press(field, None, None, false) {
                ProjectPress::BeginEntry => {}
                other => panic!("a field press begins the entry, not {other:?}"),
            }
            hub.text("2.5");
            hub.commit_inspector_entry();
            let Screen::Project(state) = &hub.screen else {
                panic!("the commit left the project screen");
            };
            assert_eq!(
                state.service.in_session_undo_depth(),
                2,
                "the numeric edit committed an op"
            );
        }

        // UNDO — the journaled inverse: the op's before-value (the
        // drag's result) commits as a new authored-scene revision,
        // so the durable scene holds it BEFORE any save gesture.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("undo left the project screen");
            };
            assert!(state.undo());
            assert_eq!(
                state.edit.translation(),
                dragged,
                "undo restores the numeric edit's before"
            );
            assert_eq!(
                state.service.object().translation,
                dragged,
                "the inverse transaction committed the before-value durably"
            );
            // N1 (handoff-21814363): the baseline reconciles at the
            // accepted history step — the restored value IS the
            // journal head's, so the machine reads honestly CLEAN
            // (the old save-gesture marker semantics was the stale
            // baseline that manufactured the release blocker: a
            // later re-entry compared clean against it and the save
            // gesture's clean-skip dropped the edit).
            assert!(
                !state.edit.dirty(),
                "the journaled inverse made the restored value durable — the flag \
                 reads clean honestly (the baseline reconciled)"
            );
        }

        // SAVE: the working translation is already durable (the
        // inverse committed it); the flush set is honestly EMPTY
        // (the clean-skip is truthful — the value at the journal
        // head is the working one), so the gesture writes nothing.
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("save left the project screen");
            };
            assert!(!state.edit.dirty());
            assert_eq!(state.service.object().translation, dragged);
            assert_eq!(
                state.service.in_session_undo_depth(),
                1,
                "the in-session stack keeps the surviving edit (the undo \
                 popped the numeric one onto its redo branch)"
            );
        }
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // The scaffold twin at the SAME final translation — the
        // byte-identity bar: the undo-mediated session's head scene
        // revision (the inverse's append) is byte-identical to the
        // direct scaffold's save.
        let mut scaffold = ProjectService::create(&scaffold_dir).unwrap();
        scaffold.move_object(1, dragged).unwrap();
        scaffold.close().unwrap();
        let edited = scene_revision(&edited_dir);
        let twin = scene_revision(&scaffold_dir);
        assert_eq!(edited.0, twin.0, "the save lands at the same campaign tick");
        assert_eq!(edited.1, twin.1, "the content hash is identical");
        assert_eq!(
            edited.2, twin.2,
            "the undo-mediated session and the --app move scaffold write \
             byte-identical scene content"
        );

        // REOPEN: the translation recovers exactly; the in-memory
        // stack is born empty (the m3e contract); the history is
        // OFFERABLE again — recovered from the journal's chain
        // [born, dragged]: one before/after pair.
        let mut relaunched = test_hub(&root);
        relaunched.apply(Action::Choose(ProjectChoice::Open));
        relaunched.text(edited_dir.to_str().unwrap());
        relaunched.apply(Action::Confirm);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        {
            let Screen::Project(state) = &mut relaunched.screen else {
                panic!("open did not recover a project");
            };
            assert_eq!(state.service.object().translation, dragged);
            assert_eq!(state.edit.translation(), dragged);
            assert!(!state.edit.dirty(), "reopen starts clean");
            assert_eq!(
                state.service.in_session_undo_depth(),
                0,
                "the in-memory op-stack dies at the close (the m3e contract)"
            );
            // The further undo — the survival: it restores the
            // PRE-EDIT (born) value through a second journaled
            // inverse.
            assert!(
                state.undo(),
                "the undo history survived the restart — the journal's \
                 transition is offerable again"
            );
            assert_eq!(
                state.edit.translation(),
                [0.0; 3],
                "the further undo restores the pre-edit value"
            );
            assert_eq!(state.service.object().translation, [0.0; 3]);
            // N1 (handoff-21814363): the second inverse's restored
            // value is durable and the baseline reconciled to it —
            // the machine reads honestly clean (the save-gesture
            // marker semantics this asserted was the stale baseline
            // the release blocker rode).
            assert!(
                !state.edit.dirty(),
                "the second inverse made the born pose durable — the flag \
                 reads clean honestly (the baseline reconciled)"
            );
            // The recovered depth was exactly the journaled
            // transitions — one pair: the next undo refuses.
            assert!(
                !state.undo(),
                "nothing beyond the journaled transition is offerable"
            );
            // REDO re-applies it — the forward transaction.
            assert!(state.redo());
            assert_eq!(state.edit.translation(), dragged);
            assert_eq!(state.service.object().translation, dragged);
        }
        relaunched.apply(Action::Close);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        fs::remove_dir_all(root).unwrap();
    }

    /// M4 WITNESS (the exit demonstration's own undo legs,
    /// EDITOR-ROADMAP M4's line): undo twice, redo twice, save,
    /// quit, reopen — the undo history SURVIVES the restart. The
    /// in-session legs are the m3e exit demonstration's own (its
    /// witness asserts them — the second undo returns the working
    /// translation to the saved one so the dirty flag honestly
    /// clears, the redos re-apply, the save's bytes byte-identical
    /// to the scaffold twin); each undo/redo is a journaled
    /// inverse/forward transaction, so the restart's chain holds
    /// every transition — the two edits plus the four undo/redo
    /// appends — and the reopened project walks the recovered
    /// history: two undos restore the PRE-EDIT (born) pose, two
    /// redos re-apply the authored one. RED at base: the reopened
    /// undo refused.
    #[test]
    fn the_m4_exit_demonstration_undo_redo_save_quit_and_reopen() {
        let root = scratch_root();
        fs::create_dir(root.join("edited")).unwrap();
        let edited_dir = root.join("edited/project");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(edited_dir.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // The m3e authoring session: drag, then the numeric edit.
        let (dragged, numeric) = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            let dragged = drag_the_crate_stepwise(state);
            (dragged, [2.5, dragged[1], dragged[2]])
        };
        let layout = Layout::new(MENU_SIZE);
        let row = layout.outliner_row_at(MENU_SIZE, OUTLINER_POINT);
        match hub.project_press(None, row, None, false) {
            ProjectPress::Hud => {}
            other => panic!("a row click is a HUD press, not {other:?}"),
        }
        let field = layout.inspector_field_at(MENU_SIZE, INSPECTOR_X_POINT);
        match hub.project_press(field, None, None, false) {
            ProjectPress::BeginEntry => {}
            other => panic!("a field press begins the entry, not {other:?}"),
        }
        hub.text("2.5");
        hub.commit_inspector_entry();
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the commit left the project screen");
            };
            assert_eq!(state.edit.translation(), numeric);
        }

        // UNDO TWICE, REDO TWICE — each a journaled transaction.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("undo left the project screen");
            };
            assert!(state.undo());
            assert_eq!(state.edit.translation(), dragged);
            assert!(state.undo());
            assert_eq!(
                state.edit.translation(),
                [0.0; 3],
                "the second undo returns the working translation to the \
                 saved one — the dirty flag honestly clears"
            );
            assert!(!state.edit.dirty());
            assert!(state.redo());
            assert_eq!(state.edit.translation(), dragged);
            assert!(state.redo());
            assert_eq!(state.edit.translation(), numeric);
        }

        // SAVE, QUIT.
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // REOPEN — the history survived: the recovered walk restores
        // the pre-edit pose in two undos and re-applies the authored
        // one in two redos.
        let mut relaunched = test_hub(&root);
        relaunched.apply(Action::Choose(ProjectChoice::Open));
        relaunched.text(edited_dir.to_str().unwrap());
        relaunched.apply(Action::Confirm);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        {
            let Screen::Project(state) = &mut relaunched.screen else {
                panic!("open did not recover a project");
            };
            assert_eq!(state.service.object().translation, numeric);
            assert_eq!(
                state.service.in_session_undo_depth(),
                0,
                "the in-memory stack died at the close"
            );
            assert!(state.undo(), "the undo history survived the restart");
            assert_eq!(state.edit.translation(), dragged);
            assert!(state.undo(), "the recovered walk reaches the pre-edit pose");
            assert_eq!(
                state.edit.translation(),
                [0.0; 3],
                "two undos restore the born pose — the pre-edit value"
            );
            assert!(state.redo());
            assert_eq!(state.edit.translation(), dragged);
            assert!(state.redo());
            assert_eq!(
                state.edit.translation(),
                numeric,
                "two redos re-apply the authored pose"
            );
        }
        relaunched.apply(Action::Close);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        fs::remove_dir_all(root).unwrap();
    }

    /// M4 WITNESS (the survival's honest boundary — NO second
    /// journal, the owner's §1b constraint): the history survives
    /// ONLY through transitions the journal actually stored. An
    /// edit whose undo never journaled — the working translation
    /// returned to the durable one, so the inverse commits nothing
    /// — leaves the chain at the born revision: the reopened
    /// project offers NO history. GREEN at base too (the boundary's
    /// other side, recorded as such, never faked red): it pins that
    /// the adapter recovers the JOURNAL's transitions, never a
    /// persisted op-stack.
    #[test]
    fn an_unjournaled_undo_leaves_no_history_to_survive() {
        let root = scratch_root();
        fs::create_dir(root.join("edited")).unwrap();
        fs::create_dir(root.join("scaffold")).unwrap();
        let edited_dir = root.join("edited/project");
        let scaffold_dir = root.join("scaffold/project");

        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(edited_dir.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // One edit, never saved: the journal holds only the born
        // revision.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            drag_the_crate_stepwise(state);
            assert!(state.edit.dirty());
            // The undo returns the working translation to the
            // durable one — the inverse commits NOTHING (the append
            // path refuses the no-op transition).
            assert!(state.undo());
            assert_eq!(state.edit.translation(), [0.0; 3]);
            assert!(!state.edit.dirty());
        }
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // The chain never grew: the edited project's head scene
        // revision is byte-identical to a fresh scaffold's born one.
        let scaffold = ProjectService::create(&scaffold_dir).unwrap();
        scaffold.close().unwrap();
        assert_eq!(
            scene_revision(&edited_dir),
            scene_revision(&scaffold_dir),
            "the unjournaled undo appended nothing — the born revision \
             is still the head"
        );

        // REOPEN: no transition was ever journaled, so no history
        // is offerable.
        let mut relaunched = test_hub(&root);
        relaunched.apply(Action::Choose(ProjectChoice::Open));
        relaunched.text(edited_dir.to_str().unwrap());
        relaunched.apply(Action::Confirm);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        {
            let Screen::Project(state) = &mut relaunched.screen else {
                panic!("open did not recover a project");
            };
            assert_eq!(state.service.object().translation, [0.0; 3]);
            assert_eq!(state.service.in_session_undo_depth(), 0);
            assert!(
                !state.undo(),
                "an edit whose inverse never journaled leaves no history \
                 to survive"
            );
            assert_eq!(state.edit.translation(), [0.0; 3]);
        }
        relaunched.apply(Action::Close);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        fs::remove_dir_all(root).unwrap();
    }

    // ═══════════════ the M5 import/place battery (the m5c lane) ═══════════════

    /// The admitted glTF fixture — a NONINDEXED triangle (the
    /// m5a subset's flat form): three vertices carrying
    /// POSITION/NORMAL/TEXCOORD_0, one dielectric material
    /// (metallic 0 — the F0 is exactly [0.04; 3], hand-provable),
    /// roughness 0.5 (the ladder's 16 rung). Every component is
    /// exactly representable; the payload is 96 bytes (36 + 36 +
    /// 24), built from the literals below — the same construction
    /// discipline as m5a's hermetic fixtures, committed as the
    /// document text plus a byte builder over exact f32 patterns.
    const TRIANGLE_GLB_JSON: &str = r#"{"asset":{"version":"2.0"},"meshes":[{"primitives":[{"attributes":{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2},"material":0,"mode":4}]}],"materials":[{"pbrMetallicRoughness":{"baseColorFactor":[0.25,0.5,0.75,1.0],"metallicFactor":0.0,"roughnessFactor":0.5}}],"buffers":[{"byteLength":96}],"bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":36,"target":34962},{"buffer":0,"byteOffset":36,"byteLength":36,"target":34962},{"buffer":0,"byteOffset":72,"byteLength":24,"target":34962}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","max":[1.0,1.0,0.0],"min":[0.0,0.0,0.0]},{"bufferView":1,"componentType":5126,"count":3,"type":"VEC3"},{"bufferView":2,"componentType":5126,"count":3,"type":"VEC2"}]}"#;

    /// The fixture's BIN payload: the triangle's positions, then
    /// its normals (all +Z), then its UVs — little-endian f32
    /// bits, the m5a payload-builder discipline.
    fn triangle_payload() -> Vec<u8> {
        let mut bytes = Vec::new();
        for position in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for component in position {
                bytes.extend_from_slice(&component.to_le_bytes());
            }
        }
        for _ in 0..3 {
            for component in [0.0f32, 0.0, 1.0] {
                bytes.extend_from_slice(&component.to_le_bytes());
            }
        }
        for uv in [[0.0f32, 0.0], [1.0, 0.0], [0.0, 1.0]] {
            for component in uv {
                bytes.extend_from_slice(&component.to_le_bytes());
            }
        }
        assert_eq!(bytes.len(), 96, "the document's declared buffer length");
        bytes
    }

    /// The fixture's GLB container (m5a's own construction shape:
    /// space-padded JSON chunk, zero-padded BIN chunk, 4-byte
    /// alignment everywhere; the chunk-type markers are "JSON" and
    /// "BIN\0" as the little-endian u32 the header carries).
    fn triangle_glb() -> Vec<u8> {
        let mut json = TRIANGLE_GLB_JSON.as_bytes().to_vec();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let mut bin = triangle_payload();
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(12 + 8 + json.len() as u32 + 8 + bin.len() as u32).to_le_bytes());
        out.extend_from_slice(&(json.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
        out.extend_from_slice(&json);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        out.extend_from_slice(&bin);
        out
    }

    /// Writes the fixture to a scratch file — the import flow's
    /// own fs discipline (the hub reads a PATH).
    fn write_triangle(root: &Path, name: &str) -> PathBuf {
        let path = root.join(name);
        fs::write(&path, triangle_glb()).unwrap();
        path
    }

    /// Drives the import action through the hub's own decisions:
    /// the I route opens the form, the typed path confirms it.
    fn import_through_the_hub(hub: &mut Hub, path: &Path) {
        assert_eq!(
            hub.key_route(Keycode::I, false, false),
            KeyRoute::Action(Action::Import),
            "the I shortcut opens the import form"
        );
        hub.apply(Action::Import);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.text(path.to_str().unwrap());
        hub.apply(Action::ConfirmImport);
        assert!(hub.error.is_none(), "{:?}", hub.error);
    }

    /// The hand-composed placed scene — the ORACLE, independent of
    /// `merge_program`'s code path: the reference room's own
    /// program with the fixture's triangle merged by hand (three
    /// translated vertices, the re-based material, the quantized
    /// albedo, the appended draw, the bounds union). The room's
    /// 144-vertex mesh is the m3r battery's pinned fact.
    fn expected_composition(translation: [f32; 3]) -> SceneProgram {
        let mut composed = viewport::room_description().into_program();
        // The triangle's own vertex table (position, uv) — the
        // fixture's literals, translated by the object's.
        for (position, uv) in [
            ([0.0f32, 0.0, 0.0], [0.0f32, 0.0]),
            ([1.0, 0.0, 0.0], [1.0, 0.0]),
            ([0.0, 1.0, 0.0], [0.0, 1.0]),
        ] {
            composed.mesh.vertices.push(LitVertex {
                pos: [
                    position[0] + translation[0],
                    position[1] + translation[1],
                    position[2] + translation[2],
                ],
                normal: [0.0, 0.0, 1.0],
                uv,
            });
        }
        // The triangle's local AABB (the bounds union's mesh term).
        let local_min = [0.0f32, 0.0, 0.0];
        let local_max = [1.0f32, 1.0, 0.0];
        let min = std::array::from_fn(|axis| {
            composed.bounds.min[axis].min(local_min[axis] + translation[axis])
        });
        let max = std::array::from_fn(|axis| {
            composed.bounds.max[axis].max(local_max[axis] + translation[axis])
        });
        composed.bounds.min = min;
        composed.bounds.max = max;
        composed.mesh.draws.push(144..147);
        composed.materials.push(Material {
            texture: 1,
            specular: [0.04; 3],
            shininess: 16,
        });
        composed.textures.push(TextureAsset {
            bytes: vec![64, 128, 191, 255],
            extent: TextureExtent {
                width: 1,
                height: 1,
                bytes_per_texel: 4,
            },
            role: TextureRole::ProceduralSceneAlbedo,
            cooked: None,
        });
        composed
    }

    /// M5 WITNESS (the import/place flow, the crate-mesh
    /// replacement): the import action registers the source under
    /// the admitted-mesh envelope, records the reference through
    /// the journaled append, and PLACES the mesh — the composition
    /// offers the room MERGED with the imported program (every
    /// field hand-computed, the whole program compared), and the
    /// crate's world-layer box is REPLACED (the gizmo condition
    /// closes). The un-placed control pins the room form and the
    /// crate mesh's own path; the same file reimports as the SAME
    /// identity (§1d's source-hash reimport detection); the
    /// readout carries the placed state.
    #[test]
    fn the_import_action_places_the_mesh_and_replaces_the_crate() {
        let root = scratch_root();
        let mesh_path = write_triangle(&root, "triangle.glb");

        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("placed").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // The readout before the placement (the un-placed surface).
        let layout = Layout::new(MENU_SIZE);
        let mut view = HubView::default();
        view.build(layout, &hub);
        let unplaced_surface = view.vertices.len();

        // THE UN-PLACED CONTROL: the open's staleness composes the
        // ROOM form (the hub loop deduplicates it against its live
        // attach) and the crate mesh IS the object's screen
        // presence — the pre-M5 path, unregressed.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            assert!(
                state.crate_gizmo(),
                "the crate mesh renders while un-placed"
            );
            let room_form = state
                .composed_program()
                .expect("the open's staleness composes");
            assert_eq!(
                room_form,
                viewport::room_description().into_program(),
                "the un-placed composition is the room form"
            );
            assert!(
                state.composed_program().is_none(),
                "the composition is current — no per-frame re-compose"
            );
            assert!(state.crate_gizmo(), "the room form keeps the crate mesh");
        }

        // THE IMPORT.
        import_through_the_hub(&mut hub, &mesh_path);
        let reference = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the import left the project screen");
            };
            assert!(state.import.is_none(), "the form ended on success");
            let references = state.service.asset_references();
            assert_eq!(references.len(), 1, "one reference recorded");
            let reference = references[0];
            assert_eq!(reference.kind, AssetKind::StaticMesh);

            // THE PLACED COMPOSITION — every field hand-computed.
            let program = state
                .composed_program()
                .expect("the import's staleness composes the placed scene");
            assert_eq!(
                program,
                expected_composition([0.0; 3]),
                "the placed scene is the room merged with the imported \
                 triangle at the born translation"
            );
            assert!(
                !state.crate_gizmo(),
                "the crate mesh is REPLACED — the box's world layer empties"
            );
            assert!(
                state.composed_program().is_none(),
                "the composition is current again"
            );
            reference
        };

        // The registered identity names the SOURCE FILE: the
        // store's file holds the envelope, readback verifies it,
        // and the assets directory holds exactly one file named by
        // the identity.
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the readback left the project screen");
            };
            assert_eq!(
                state.service.read_asset(&reference).unwrap(),
                admitted_mesh_envelope(&triangle_glb()),
                "the stored bytes are the admitted-mesh envelope over the source"
            );
            let store = root.join("placed/assets");
            let names: Vec<String> = fs::read_dir(&store)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            assert_eq!(
                names,
                [reference.hash.hex()],
                "one file, named by the identity"
            );
        }

        // The readout: the placed surface carries the asset line.
        view.build(layout, &hub);
        let placed_surface = view.vertices.len();
        assert!(
            placed_surface > unplaced_surface,
            "the readout adds the imported-asset line ({placed_surface} vs \
             {unplaced_surface})"
        );
        // The line names the fixed-width identity, so it is a
        // constant quad count of its own — the surface's only
        // translation dependence is the summary line's working
        // translation text (the pre-M3 behavior, not this lane's).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the readout check left the project screen");
            };
            drag_the_crate_stepwise(state);
            let _ = state
                .composed_program()
                .expect("the commit recomposes the placed scene");
        }

        // THE REIMPORT DETECTION: the same file imports again as
        // the SAME identity (the envelope is the fixed tag over
        // the same source), the attach is the pipeline's own
        // no-op, and the composition offers the same program (the
        // hub loop's dedup base — no re-attach).
        hub.apply(Action::Import);
        assert_eq!(
            hub.key_route(Keycode::F3, false, false),
            KeyRoute::Action(Action::Browse)
        );
        hub.finish_browse(Ok(Some(mesh_path.clone())));
        hub.keyboard_focus = Some(FocusTarget::Button(Action::Browse));
        hub.finish_browse(Ok(None));
        assert!(hub.path_focused());
        hub.apply(Action::ConfirmImport);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the reimport left the project screen");
            };
            assert_eq!(
                state.service.asset_references(),
                &[reference],
                "the same file reimports as the same reference"
            );
            assert_eq!(
                fs::read_dir(root.join("placed/assets")).unwrap().count(),
                1,
                "still one asset file"
            );
            assert_eq!(
                state
                    .composed_program()
                    .expect("the reimport's staleness composes"),
                expected_composition(state.edit.translation()),
                "the recomposed placed scene is the same program"
            );
        }

        // THE TWIN: a second project fed the same file composes the
        // SAME program (the platform-uniform identity and the
        // deterministic merge — the double-run identity).
        {
            let mut twin = test_hub(&root);
            twin.apply(Action::Choose(ProjectChoice::New));
            twin.text(root.join("twin").to_str().unwrap());
            twin.apply(Action::Confirm);
            assert!(twin.error.is_none(), "{:?}", twin.error);
            import_through_the_hub(&mut twin, &mesh_path);
            let Screen::Project(state) = &mut twin.screen else {
                panic!("the twin's import left the project screen");
            };
            let twin_reference = state.service.asset_references()[0];
            assert_eq!(
                twin_reference, reference,
                "the identity is stable across projects"
            );
            assert_eq!(
                state
                    .composed_program()
                    .expect("the twin's import composes"),
                expected_composition([0.0; 3]),
                "the twin composes the same placed scene"
            );
            twin.apply(Action::Close);
            assert!(twin.error.is_none(), "{:?}", twin.error);
        }
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        fs::remove_dir_all(root).unwrap();
    }

    /// M5 WITNESS (the M2-authoring-session repeat — EDITOR-ROADMAP
    /// M5's own line: "replace the crate mesh with an imported
    /// asset and repeat the same authoring session"): select,
    /// move, undo/redo, save, quit, reopen, undo through the m4b
    /// adapter — the imported mesh and its reference SURVIVING
    /// every leg, the placed composition following the authored
    /// translation at each committed state (every program
    /// hand-computed), the byte-identity of the recomposed scene
    /// across the restart, and the pick still selecting (the
    /// crate box remains the pick target while placed). The same
    /// session against the CRATE MESH stays green — the
    /// un-replaced twin control pins the boundary.
    #[test]
    fn the_m2_authoring_session_repeats_against_the_imported_asset() {
        let root = scratch_root();
        fs::create_dir(root.join("edited")).unwrap();
        fs::create_dir(root.join("crate")).unwrap();
        let mesh_path = write_triangle(&root, "triangle.glb");

        // THE IMPORTED SESSION.
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("edited/project").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        import_through_the_hub(&mut hub, &mesh_path);
        let reference = {
            let Screen::Project(state) = &hub.screen else {
                panic!("the import left the project screen");
            };
            state.service.asset_references()[0]
        };

        // SELECT + MOVE — the drag: the press aims at the crate
        // box (the pick target the pick math tests regardless of
        // the rendered mesh), the machine picks, the commit fires,
        // and the composition follows the COMMITTED translation
        // (the same frame the gizmo condition closes).
        let dragged = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the drag left the project screen");
            };
            assert!(state.crate_gizmo(), "the mesh placed at the born pose");
            assert_eq!(
                state.outliner.selected(),
                None,
                "reopen/import select nothing"
            );
            let dragged = drag_the_crate_stepwise(state);
            assert_eq!(
                state.service.in_session_undo_depth(),
                1,
                "the completed drag minted its one op"
            );
            assert_eq!(
                state.outliner.selected(),
                Some(1),
                "the drag's press selected the object — the pick still works"
            );
            assert!(
                state
                    .composed_program()
                    .is_some_and(|program| program == expected_composition(dragged)),
                "the commit recomposed the placed scene at the dragged pose"
            );
            assert!(
                !state.crate_gizmo(),
                "the mesh renders at the committed pose — the box's gizmo cleared"
            );
            dragged
        };

        // THE NUMERIC EDIT — X 10.5: the bounds union pokes OUTSIDE
        // the room (the composed max X 11.5 vs the room's 4.2), the
        // one merge fact a translation inside the room cannot show.
        let layout = Layout::new(MENU_SIZE);
        let row = layout.outliner_row_at(MENU_SIZE, OUTLINER_POINT);
        assert_eq!(row, Some(0), "the row's hit rect selects slot 0");
        match hub.project_press(None, row, None, false) {
            ProjectPress::Hud => {}
            other => panic!("a row click is a HUD press, not {other:?}"),
        }
        let field = layout.inspector_field_at(MENU_SIZE, INSPECTOR_X_POINT);
        assert_eq!(field, Some(0), "the X field's hit rect selects axis 0");
        match hub.project_press(field, None, None, false) {
            ProjectPress::BeginEntry => {}
            other => panic!("a field press begins the entry, not {other:?}"),
        }
        hub.text("10.5");
        hub.commit_inspector_entry();
        let numeric = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the commit left the project screen");
            };
            let numeric = [10.5, dragged[1], dragged[2]];
            assert_eq!(state.edit.translation(), numeric);
            assert_eq!(
                state.service.in_session_undo_depth(),
                2,
                "the numeric edit committed an op"
            );
            let program = state
                .composed_program()
                .expect("the numeric commit recomposes the placed scene");
            assert_eq!(program, expected_composition(numeric));
            assert_eq!(
                program.bounds.max[0], 11.5,
                "the bounds union pokes outside the room (the room's own max X is 4.2)"
            );
            numeric
        };

        // UNDO TWICE, REDO TWICE — each a journaled transaction; the
        // composition follows every restore (the second undo returns
        // the working translation to the born one, so the dirty flag
        // honestly clears — the m3e line).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("undo left the project screen");
            };
            assert!(state.undo());
            assert_eq!(state.edit.translation(), dragged);
            assert!(
                state
                    .composed_program()
                    .is_some_and(|program| program == expected_composition(dragged)),
                "the inverse recomposed the placed scene at the restored pose"
            );
            assert!(state.undo());
            assert_eq!(state.edit.translation(), [0.0; 3]);
            assert!(
                !state.edit.dirty(),
                "undo to the saved pose clears the flag"
            );
            assert!(
                state
                    .composed_program()
                    .is_some_and(|program| program == expected_composition([0.0; 3])),
                "the second inverse recomposed the born pose"
            );
            assert!(state.redo());
            assert!(state.redo());
            assert_eq!(state.edit.translation(), numeric);
            assert!(
                state
                    .composed_program()
                    .is_some_and(|program| program == expected_composition(numeric)),
                "the redos recomposed the authored pose"
            );
        }

        // SAVE, QUIT.
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("save left the project screen");
            };
            assert!(!state.edit.dirty());
            assert_eq!(state.service.object().translation, numeric);
        }
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // REOPEN — the reference and the mesh SURVIVE: the
        // composition reproduces the pre-close program
        // byte-identically (the determinism bar composed through
        // the restart), the box stays replaced, and UNDO through
        // the m4b adapter restores the pre-edit pose with the
        // composition following.
        let mut relaunched = test_hub(&root);
        relaunched.apply(Action::Choose(ProjectChoice::Open));
        relaunched.text(root.join("edited/project").to_str().unwrap());
        relaunched.apply(Action::Confirm);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        {
            let Screen::Project(state) = &mut relaunched.screen else {
                panic!("open did not recover a project");
            };
            assert_eq!(
                state.service.asset_references(),
                &[reference],
                "the reference survived the restart"
            );
            assert_eq!(state.service.object().translation, numeric);
            assert_eq!(
                state.service.in_session_undo_depth(),
                0,
                "the m3e contract: the stack died at close"
            );
            let program = state
                .composed_program()
                .expect("the open composes the placed scene");
            assert_eq!(
                program,
                expected_composition(numeric),
                "the reopened composition is byte-identical to the pre-close one"
            );
            assert!(
                !state.crate_gizmo(),
                "the box stays replaced after the reopen"
            );
            assert!(
                state.undo(),
                "the undo history survived the restart — the m4b adapter's recovered tail"
            );
            assert_eq!(state.edit.translation(), dragged);
            assert!(
                state
                    .composed_program()
                    .is_some_and(|program| program == expected_composition(dragged)),
                "the recovered undo recomposed the restored pose"
            );
        }
        relaunched.apply(Action::Close);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);

        // THE UN-REPLACED TWIN — the same session against the crate
        // mesh stays green (the un-regression control at the
        // replacement boundary): the crate box is the object's
        // presence at every leg and the composition stays the room
        // form.
        let mut twin = test_hub(&root);
        twin.apply(Action::Choose(ProjectChoice::New));
        twin.text(root.join("crate/project").to_str().unwrap());
        twin.apply(Action::Confirm);
        assert!(twin.error.is_none(), "{:?}", twin.error);
        {
            let Screen::Project(state) = &mut twin.screen else {
                panic!("new did not open the twin");
            };
            let room_form = viewport::room_description().into_program();
            let dragged = drag_the_crate_stepwise(state);
            assert!(state.crate_gizmo(), "the crate mesh renders — un-replaced");
            assert_eq!(
                state.composed_program(),
                Some(room_form.clone()),
                "the crate-mesh session's composition stays the room form"
            );
            let numeric = [10.5, dragged[1], dragged[2]];
            state.commit_numeric(TransformGroup::Translation, 0, 10.5);
            assert_eq!(state.edit.translation(), numeric);
            assert_eq!(
                state.composed_program(),
                Some(room_form),
                "the numeric edit's composition stays the room form"
            );
            assert!(state.crate_gizmo(), "the crate mesh renders at every leg");
            assert!(state.undo() && state.undo());
            assert_eq!(state.edit.translation(), [0.0; 3]);
            assert!(state.crate_gizmo());
        }
        twin.apply(Action::Save);
        twin.apply(Action::Close);
        assert!(twin.error.is_none(), "{:?}", twin.error);
        fs::remove_dir_all(root).unwrap();
    }

    /// M5 WITNESS (the failed-reimport leg, the M5 exit
    /// demonstration's own refusal — hub-level): a corrupt file
    /// reimported over a working placed mesh refuses TYPED at the
    /// import (fail-early: the parse runs before the store is
    /// touched), the form stays live (the correction path), the
    /// last working asset and the placed composition are EXACTLY
    /// what they were (the store never received the corrupt
    /// bytes — the m5b preservation witness composed through the
    /// hub), and the project stays usable.
    #[test]
    fn a_failed_reimport_refuses_typed_with_the_project_usable() {
        let root = scratch_root();
        let mesh_path = write_triangle(&root, "triangle.glb");
        let corrupt_path = root.join("corrupt.glb");
        fs::write(&corrupt_path, b"not a glTF file at all").unwrap();

        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("project").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        import_through_the_hub(&mut hub, &mesh_path);
        let reference = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the import left the project screen");
            };
            let reference = state.service.asset_references()[0];
            let _ = state
                .composed_program()
                .expect("the working import composed the placed scene");
            assert!(!state.crate_gizmo());
            reference
        };

        // THE FAILED REIMPORT: the corrupt source refuses at the
        // import, with the importer's own typed message.
        hub.apply(Action::Import);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.text(corrupt_path.to_str().unwrap());
        hub.apply(Action::ConfirmImport);
        assert!(
            hub.error
                .as_deref()
                .unwrap()
                .contains("neither a GLB container nor a JSON text document"),
            "the refusal is the importer's typed message: {:?}",
            hub.error
        );
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the failed reimport left the project screen");
            };
            assert!(
                state.import.is_some(),
                "the form stays live — the correction path"
            );
            assert!(
                state.composed_program().is_none(),
                "the refusal cleared the staleness without touching the composition"
            );
            assert!(
                state.composition.placed_vertices.is_some(),
                "the placed composition is exactly what it was"
            );
            assert!(!state.crate_gizmo(), "the placed mesh still renders");
            assert_eq!(
                state.service.asset_references(),
                &[reference],
                "the scene keeps the working reference"
            );
            assert_eq!(
                state.service.read_asset(&reference).unwrap(),
                admitted_mesh_envelope(&triangle_glb()),
                "the working asset's bytes are unchanged"
            );
            assert_eq!(
                fs::read_dir(root.join("project/assets")).unwrap().count(),
                1,
                "the corrupt file was never registered — the store is untouched"
            );
        }
        // The correction path ends; the project stays usable: an
        // edit commits, saves, and the round trip recovers the
        // reference and the asset.
        hub.apply(Action::CancelImport);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        assert_eq!(
            hub.key_route(Keycode::S, false, false),
            KeyRoute::Action(Action::Save),
            "the editor routing returned with the cancel"
        );
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the correction left the project screen");
            };
            drag_the_crate_stepwise(state);
        }
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        let mut relaunched = test_hub(&root);
        relaunched.apply(Action::Choose(ProjectChoice::Open));
        relaunched.text(root.join("project").to_str().unwrap());
        relaunched.apply(Action::Confirm);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        {
            let Screen::Project(state) = &mut relaunched.screen else {
                panic!("open did not recover a project");
            };
            assert_eq!(state.service.asset_references(), &[reference]);
            assert!(
                state.service.read_asset(&reference).is_ok(),
                "the working asset round-trips"
            );
        }
        relaunched.apply(Action::Close);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        fs::remove_dir_all(root).unwrap();
    }

    /// M5 WITNESS (the missing-asset leg, the M5 exit
    /// demonstration's other refusal — hub-level): a scene
    /// reference whose asset file is gone refuses TYPED AT USE (the
    /// compose's read), once per staleness, with the project
    /// usable — the open is clean, the crate-mesh FALLBACK renders
    /// (the object stays visible, pickable, and editable), the
    /// reference stays recorded, edits still save — and restoring
    /// the file HEALS at the next composition (content
    /// addressing). A tampered file at the identity path refuses
    /// typed as corrupt, never repaired.
    #[test]
    fn a_missing_asset_refuses_at_use_with_the_project_usable() {
        let root = scratch_root();
        let mesh_path = write_triangle(&root, "triangle.glb");

        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("project").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        import_through_the_hub(&mut hub, &mesh_path);
        let reference = {
            let Screen::Project(state) = &hub.screen else {
                panic!("the import left the project screen");
            };
            state.service.asset_references()[0]
        };
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // THE MISSING ASSET: the file is gone; the reopen is CLEAN.
        let asset_path = root.join("project/assets").join(reference.hash.hex());
        fs::remove_file(&asset_path).unwrap();
        // Keep project A's scene resident while the same hub opens project B.
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("previous-project").to_str().unwrap());
        hub.apply(Action::Confirm);
        import_through_the_hub(&mut hub, &mesh_path);
        let mut attached = None;
        let Screen::Project(state) = &mut hub.screen else {
            panic!("the import left the project screen");
        };
        run::update_scene(state, &mut attached, |_| Ok(())).unwrap();
        let room = viewport::room_description().into_program();
        assert_ne!(attached.as_ref().unwrap(), &room);
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        hub.apply(Action::Choose(ProjectChoice::Open));
        hub.text(root.join("project").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(
            hub.error.is_none(),
            "the open is clean — the missing asset refuses at USE, not at open: {:?}",
            hub.error
        );
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("open did not recover a project");
            };
            assert_eq!(
                state.service.asset_references(),
                &[reference],
                "the scene keeps the reference"
            );
            // The compose refuses TYPED — the store's own Missing,
            // surfaced through the screen's refusal slot.
            let mut submitted = None;
            run::update_scene(state, &mut attached, |program| {
                submitted = Some(program);
                Ok(())
            })
            .unwrap();
            assert!(
                submitted.as_ref() == Some(&room),
                "project B submits the room"
            );
            assert!(attached.as_ref() == Some(&room));
            let refusal = state.take_refusal().unwrap();
            assert!(
                refusal.contains("is missing from the project's assets store"),
                "the refusal is the store's typed Missing: {refusal}"
            );
            assert!(
                state.crate_gizmo(),
                "the crate-mesh FALLBACK renders — the object stays visible and editable"
            );
            assert!(
                state.composition.placed_vertices.is_none(),
                "no composition holds while the asset is unusable"
            );
            // The project stays usable: an edit commits and saves
            // (the compose retries at the commit and refuses again —
            // once per staleness).
            drag_the_crate_stepwise(state);
            run::update_scene(state, &mut attached, |_| {
                panic!("the room is already resident")
            })
            .unwrap();
            assert!(attached.as_ref() == Some(&room));
            assert!(
                state
                    .take_refusal()
                    .unwrap()
                    .contains("is missing from the project's assets store"),
                "the retried compose refused again, once per staleness"
            );
        }
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // THE CORRUPT ASSET: garbage at the identity path refuses
        // typed as corrupt — never repaired, the fallback renders.
        fs::write(&asset_path, b"tampered").unwrap();
        let mut again = test_hub(&root);
        again.apply(Action::Choose(ProjectChoice::Open));
        again.text(root.join("project").to_str().unwrap());
        again.apply(Action::Confirm);
        assert!(again.error.is_none(), "{:?}", again.error);
        {
            let Screen::Project(state) = &mut again.screen else {
                panic!("open did not recover a project");
            };
            assert_eq!(state.composed_program(), Some(room));
            assert!(
                state
                    .take_refusal()
                    .unwrap()
                    .contains("does not match its identity"),
                "the refusal is the store's typed Corrupt"
            );
            assert!(state.crate_gizmo(), "the fallback renders");
        }
        again.apply(Action::Close);
        assert!(again.error.is_none(), "{:?}", again.error);

        // THE HEAL: restoring the file (any copy of the right
        // bytes) heals at the next composition — an edit's commit.
        fs::write(&asset_path, admitted_mesh_envelope(&triangle_glb())).unwrap();
        let mut healed = test_hub(&root);
        healed.apply(Action::Choose(ProjectChoice::Open));
        healed.text(root.join("project").to_str().unwrap());
        healed.apply(Action::Confirm);
        assert!(healed.error.is_none(), "{:?}", healed.error);
        {
            let Screen::Project(state) = &mut healed.screen else {
                panic!("open did not recover a project");
            };
            drag_the_crate_stepwise(state);
            let program = state
                .composed_program()
                .expect("the restored file heals — the commit's compose succeeds");
            assert_eq!(
                program,
                expected_composition(state.edit.translation()),
                "the healed composition is the placed scene at the committed pose"
            );
            assert!(!state.crate_gizmo(), "the mesh renders again");
        }
        healed.apply(Action::Close);
        assert!(healed.error.is_none(), "{:?}", healed.error);
        fs::remove_dir_all(root).unwrap();
    }

    /// M5 WITNESS (the import form's never-fight contract): the I
    /// shortcut opens the form; the open REFUSES while a drag is
    /// in flight or an inspector entry is live (the correction
    /// path named in the error line); while the form is live it
    /// OWNS the keyboard (button shortcuts, undo/redo all suspend;
    /// Enter confirms, Esc cancels, Ctrl+V pastes a path, the
    /// editing keys work) and the pointer (presses are consumed —
    /// no entry begins, no row selects); a missing file refuses
    /// with the form STILL live (the correction path); the cancel
    /// returns the editor routing exactly; and while playing the
    /// I route is nowhere (the play surface's button row offers no
    /// Import).
    #[test]
    fn the_import_form_routes_through_the_never_fight_contract() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("routing").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // The open refuses while a DRAG is in flight.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            let current = state.edit.translation();
            let press = pointer_pixel([current[0], 0.5, current[2]]);
            state.step_edit(&edit_frame(press, true, false), MENU_SIZE, MENU_SIZE);
            assert!(state.edit.drag_in_flight(), "the drag is in flight");
        }
        hub.apply(Action::Import);
        assert!(
            hub.error.as_deref().unwrap().contains("drag"),
            "the refusal names the drag: {:?}",
            hub.error
        );
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the release left the project screen");
            };
            let current = state.edit.translation();
            let press = pointer_pixel([current[0], 0.5, current[2]]);
            state.step_edit(&edit_frame(press, false, true), MENU_SIZE, MENU_SIZE);
            assert!(!state.edit.drag_in_flight());
        }

        // The open refuses while an INSPECTOR ENTRY is live.
        let layout = Layout::new(MENU_SIZE);
        let field = layout.inspector_field_at(MENU_SIZE, INSPECTOR_X_POINT);
        assert_eq!(field, Some(0), "the X field's hit rect selects axis 0");
        match hub.project_press(field, None, None, false) {
            ProjectPress::BeginEntry => {}
            other => panic!("a field press begins the entry, not {other:?}"),
        }
        hub.apply(Action::Import);
        assert!(
            hub.error.as_deref().unwrap().contains("entry"),
            "the refusal names the entry: {:?}",
            hub.error
        );
        hub.cancel_inspector_entry();

        // The form opens and owns the keyboard: the editor
        // shortcuts and undo/redo suspend, the form's own keys
        // route, and the draft edits work.
        hub.apply(Action::Import);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        for key in [Keycode::S, Keycode::C, Keycode::P, Keycode::Q] {
            assert_eq!(
                hub.key_route(key, false, false),
                KeyRoute::ImportEntry,
                "{key:?} typed into the form must not fire its button"
            );
        }
        assert_eq!(
            hub.key_route(Keycode::Z, true, false),
            KeyRoute::ImportEntry,
            "undo suspends while the form owns the keyboard"
        );
        assert_eq!(
            hub.key_route(Keycode::Y, true, false),
            KeyRoute::ImportEntry,
            "redo suspends while the form owns the keyboard"
        );
        assert_eq!(
            hub.key_route(Keycode::Return, false, false),
            KeyRoute::Action(Action::ConfirmImport),
            "Enter confirms the form"
        );
        assert_eq!(
            hub.key_route(Keycode::KpEnter, false, false),
            KeyRoute::Action(Action::ConfirmImport)
        );
        assert_eq!(
            hub.key_route(Keycode::Escape, false, false),
            KeyRoute::Action(Action::CancelImport),
            "Esc cancels the form"
        );
        assert_eq!(
            hub.key_route(Keycode::V, true, false),
            KeyRoute::PastePath,
            "Ctrl+V pastes a path into the form"
        );
        hub.text("/mesh");
        assert_eq!(
            hub.key_route(Keycode::Backspace, false, false),
            KeyRoute::ImportEntry,
            "the editing keys route into the draft"
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the form left the project screen");
            };
            assert_eq!(
                state.import.as_ref().unwrap().value,
                "/mes",
                "the text routed into the draft and the key edited it"
            );
        }

        // The form owns the pointer: presses are consumed (no entry
        // begins, no row selects). The pre-form selection holds —
        // the frozen editor state (the m4a play-surface witness's
        // own shape: a row press while a modal surface owns the
        // screen selects nothing).
        let selected_before = {
            let Screen::Project(state) = &hub.screen else {
                panic!("the pointer check left the project screen");
            };
            state.outliner.selected()
        };
        let row = layout.outliner_row_at(MENU_SIZE, OUTLINER_POINT);
        assert_eq!(row, Some(0), "the row's hit rect selects slot 0");
        match hub.project_press(field, None, None, false) {
            ProjectPress::Hud => {}
            other => panic!("a field press while the form is live is consumed, not {other:?}"),
        }
        match hub.project_press(None, row, None, false) {
            ProjectPress::Hud => {}
            other => panic!("a row press while the form is live is consumed, not {other:?}"),
        }
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the pointer check left the project screen");
            };
            assert!(!state.inspector.is_active(), "no entry began");
            assert_eq!(
                state.outliner.selected(),
                selected_before,
                "the pre-form selection holds — a row press while the form is \
                 live selects nothing"
            );
        }

        // A missing file refuses with the form STILL live (the
        // correction path — the hub's own fs discipline).
        hub.text(root.join("no-such-mesh.glb").to_str().unwrap());
        hub.apply(Action::ConfirmImport);
        assert!(
            hub.error.as_deref().unwrap().contains("read the mesh file"),
            "the refusal names the read: {:?}",
            hub.error
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the refusal left the project screen");
            };
            assert!(state.import.is_some(), "the form stays live");
        }

        // The cancel returns the editor routing exactly.
        hub.apply(Action::CancelImport);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        assert_eq!(
            hub.key_route(Keycode::S, false, false),
            KeyRoute::Action(Action::Save)
        );
        assert_eq!(hub.key_route(Keycode::Z, true, false), KeyRoute::Undo);

        // While playing, the I route is nowhere (the play surface's
        // button row offers no Import — the form cannot open over a
        // session).
        hub.apply(Action::Play);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        assert_eq!(
            hub.key_route(Keycode::I, false, false),
            KeyRoute::None,
            "the play surface owns the keyboard — no Import route"
        );
        hub.apply(Action::Stop);
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        fs::remove_dir_all(root).unwrap();
    }

    // ═══════════════ FA-14: the source ceiling (wave-2c) ═══════════════

    /// A sparse file of exactly `len` bytes (metadata only — the
    /// fixture costs no disk blocks, so a huge boundary is cheap).
    fn sparse_file(root: &Path, name: &str, len: u64) -> PathBuf {
        let path = root.join(name);
        let file = fs::File::create(&path).unwrap();
        file.set_len(len).unwrap();
        path
    }

    /// FA-14 WITNESS (the UI contract): an over-ceiling source
    /// refuses typed into the error line while the form stays live,
    /// the placed composition keeps rendering the OLD mesh, and the
    /// next valid import succeeds. Latency is measured separately
    /// (the refusal path must be metadata-bound, not read-bound).
    #[test]
    fn fa14_an_over_ceiling_import_keeps_the_form_and_the_old_mesh_usable() {
        let root = scratch_root();
        let mesh_path = write_triangle(&root, "triangle.glb");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("project").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        import_through_the_hub(&mut hub, &mesh_path);
        let (reference, composed_before) = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the import left the project screen");
            };
            let reference = state.service.asset_references()[0];
            let composed = state
                .composed_program()
                .expect("the working import composes the placed scene");
            assert!(!state.crate_gizmo(), "the imported mesh renders");
            (reference, composed)
        };

        // The over-ceiling source: sparse, so the fixture costs no
        // disk; the refusal must come from the opened handle's
        // metadata, measured under the peak-byte scope.
        let huge = sparse_file(&root, "huge.glb", MAX_MESH_BYTES + 1);
        hub.apply(Action::Import);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.text(huge.to_str().unwrap());
        let started = std::time::Instant::now();
        hub.apply(Action::ConfirmImport);
        let elapsed = started.elapsed();
        assert!(
            hub.error
                .as_deref()
                .unwrap()
                .contains("larger than the M5 import ceiling"),
            "the typed ceiling refusal: {:?}",
            hub.error
        );
        println!("FA14_UI oversize_refusal_us={}", elapsed.as_micros());
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the refusal left the project screen");
            };
            assert!(state.import.is_some(), "the form stays live");
            assert!(
                state.composed_program().is_none(),
                "the refusal did not dirty the working composition"
            );
            assert!(!state.crate_gizmo(), "the old mesh still renders");
            assert_eq!(
                state.service.asset_references(),
                &[reference],
                "the working reference is untouched"
            );
            assert_eq!(
                state.service.read_asset(&reference).unwrap(),
                admitted_mesh_envelope(&triangle_glb()),
                "the working asset's bytes are untouched"
            );
        }

        // The correction path: cancel, then a valid import succeeds.
        hub.apply(Action::CancelImport);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        let started = std::time::Instant::now();
        import_through_the_hub(&mut hub, &mesh_path);
        println!(
            "FA14_UI valid_reimport_us={}",
            started.elapsed().as_micros()
        );
        let Screen::Project(state) = &mut hub.screen else {
            panic!("the reimport left the project screen");
        };
        assert!(state.import.is_none(), "the valid import completed");
        assert_eq!(
            state.service.asset_references(),
            &[reference],
            "the same source reimports as the same identity"
        );
        assert_eq!(
            state
                .composed_program()
                .expect("the reimport composes the same placed scene"),
            composed_before,
            "the next valid import succeeds"
        );
        // A second valid source fits the per-file limit but would exceed the
        // combined preview limit. Exercise both the placed and cold size paths
        // with the same limit as the existing preview.
        let limit = composed_before.mesh.vertices.len();
        let second_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sample/crate-mesh.glb");
        let second = fs::read(&second_path).unwrap();
        let second_program = gltf::import(&second).unwrap();
        let stream = &second_program.indexed.as_ref().unwrap().stream;
        assert!(stream.len() as usize > second_program.mesh.vertices.len());
        let second_hash = hash_object(&admitted_mesh_envelope(&second));
        let second_asset = root.join("project/assets").join(second_hash.hex());

        for cold in [false, true] {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("open did not recover a project");
            };
            state.composition.stale = cold;
            hub.apply(Action::Import);
            hub.text(second_path.to_str().unwrap());
            hub.confirm_import(limit);
            assert!(
                hub.error
                    .as_deref()
                    .is_some_and(|error| error.contains("editor preview geometry limit")),
                "{:?}",
                hub.error
            );
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the budget refusal left the project screen");
            };
            assert!(state.import.is_some(), "the form stays live");
            assert_eq!(state.service.asset_references(), &[reference]);
            assert_eq!(state.composition.stale, cold);
            assert!(!state.crate_gizmo(), "the old mesh still renders");
            assert!(
                !second_asset.exists(),
                "the refused mesh was never registered"
            );
            hub.apply(Action::CancelImport);
        }

        // Reimporting the existing identity fits at exactly the ceiling.
        hub.apply(Action::Import);
        hub.text(mesh_path.to_str().unwrap());
        hub.confirm_import(limit);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        let Screen::Project(state) = &mut hub.screen else {
            panic!("the reimport left the project screen");
        };
        assert_eq!(state.service.asset_references(), &[reference]);
        assert!(state.composed_program().as_ref() == Some(&composed_before));

        // Older projects can already hold geometries beyond the preview limit.
        import_through_the_hub(&mut hub, &second_path);
        let Screen::Project(state) = &mut hub.screen else {
            panic!("the import left the project screen");
        };
        let recorded = state.service.asset_references();
        let placements = vec![Placement {
            id: 1,
            translation: state.edit.translation(),
            references: recorded.to_vec(),
        }];
        assert_eq!(recorded.len(), 2);
        assert!(
            composed_scene(&state.service, &placements, limit)
                .err()
                .is_some_and(|error| error.contains("editor preview geometry limit"))
        );
        let exact_limit = limit + stream.len() as usize;
        assert!(
            composed_scene(&state.service, &placements, exact_limit - 1).is_err(),
            "an indexed mesh consumes its expanded count"
        );
        let composed = composed_scene(&state.service, &placements, exact_limit).unwrap();
        assert_eq!(composed.mesh.vertices.len(), exact_limit);
        let indexed_base = if recorded[0].hash == second_hash {
            viewport::ROOM_VERTICES
        } else {
            limit
        };
        let expected: Vec<_> = (0..stream.len())
            .map(|offset| {
                let mut vertex = second_program.mesh.vertices[stream.index(offset) as usize];
                vertex.pos =
                    std::array::from_fn(|axis| vertex.pos[axis] + placements[0].translation[axis]);
                vertex
            })
            .collect();
        use engine_renderer::lit_mesh::LitVertex;
        assert_eq!(
            engine_animation::pod::cast_slice::<LitVertex, u8>(
                &composed.mesh.vertices[indexed_base..indexed_base + expected.len()]
            ),
            engine_animation::pod::cast_slice::<LitVertex, u8>(&expected)
        );
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        fs::remove_dir_all(root).unwrap();
    }

    /// FA-14 WITNESS (empty and truncated UI sources): both refuse
    /// typed with the form live and the old mesh rendering — the
    /// failure paths the source ceiling must not regress.
    #[test]
    fn fa14_empty_and_truncated_sources_keep_the_working_mesh() {
        let root = scratch_root();
        let mesh_path = write_triangle(&root, "triangle.glb");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("project").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        import_through_the_hub(&mut hub, &mesh_path);
        let reference = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the import left the project screen");
            };
            let reference = state.service.asset_references()[0];
            let _ = state
                .composed_program()
                .expect("the working import composes the placed scene");
            assert!(!state.crate_gizmo(), "the imported mesh renders");
            reference
        };

        let empty = root.join("empty.glb");
        fs::write(&empty, b"").unwrap();
        let truncated = root.join("truncated.glb");
        fs::write(&truncated, &triangle_glb()[..40]).unwrap();
        for path in [&empty, &truncated] {
            hub.apply(Action::Import);
            hub.text(path.to_str().unwrap());
            hub.apply(Action::ConfirmImport);
            assert!(
                hub.error.is_some(),
                "the empty/truncated source refuses typed"
            );
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the refusal left the project screen");
            };
            assert!(state.import.is_some(), "the form stays live");
            assert!(
                state.composed_program().is_none(),
                "the refusal did not dirty the working composition"
            );
            assert!(!state.crate_gizmo(), "the old mesh still renders");
            assert_eq!(state.service.asset_references(), &[reference]);
            hub.apply(Action::CancelImport);
            assert!(hub.error.is_none(), "{:?}", hub.error);
        }
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        fs::remove_dir_all(root).unwrap();
    }

    // ═══════════════ FA-18: poll-partition-independent gestures ═══════════════

    /// One ordered-edge snapshot for the hub battery (the production
    /// shape): the final pointer position is the last positioned
    /// edge, and the viewport owns focus.
    fn edge_snapshot(edges: Vec<engine_shell::InputEdge>) -> engine_shell::InputSnapshot {
        let pointer_position = edges.iter().rev().find_map(|edge| match *edge {
            engine_shell::InputEdge::Motion { position, .. }
            | engine_shell::InputEdge::Press { position, .. }
            | engine_shell::InputEdge::Release { position, .. } => Some(position),
            engine_shell::InputEdge::FocusLost | engine_shell::InputEdge::Cancel => None,
        });
        engine_shell::InputSnapshot {
            input_edges: edges,
            pointer_position,
            focus_owner: Some(edit::VIEWPORT),
            ..Default::default()
        }
    }

    fn edge_press_at(pixel: [f32; 2]) -> engine_shell::InputEdge {
        engine_shell::InputEdge::Press {
            button: engine_shell::MouseButton::Left,
            position: (pixel[0], pixel[1]),
            focus_owner: Some(edit::VIEWPORT),
        }
    }

    fn edge_motion_at(pixel: [f32; 2]) -> engine_shell::InputEdge {
        engine_shell::InputEdge::Motion {
            position: (pixel[0], pixel[1]),
            focus_owner: Some(edit::VIEWPORT),
        }
    }

    fn edge_release_at(pixel: [f32; 2]) -> engine_shell::InputEdge {
        engine_shell::InputEdge::Release {
            button: engine_shell::MouseButton::Left,
            position: (pixel[0], pixel[1]),
            focus_owner: Some(edit::VIEWPORT),
        }
    }

    /// FA-18 WITNESS (through the hub's edit step): the same ordered
    /// press/move/release sequence in one poll, many polls, or split
    /// across polls produces the same selected ID, translation bits,
    /// drag-in-flight, dirty state and undo count — exactly one undo
    /// entry for the one completed gesture.
    #[test]
    fn fa18_one_completed_gesture_is_one_edit_across_poll_partitions() {
        let root = scratch_root();
        let press = pointer_pixel([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press, MENU_SIZE);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let first = pointer_pixel([anchor[0] + 0.5, 0.0, anchor[2] - 0.25]);
        let second = pointer_pixel([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        let release = pointer_pixel([anchor[0] - 0.5, 0.0, anchor[2] + 0.5]);
        let edges = vec![
            edge_press_at(press),
            edge_motion_at(first),
            edge_motion_at(second),
            edge_release_at(release),
        ];
        let partitions: Vec<Vec<Vec<engine_shell::InputEdge>>> = vec![
            vec![edges.clone()],
            vec![
                vec![edges[0]],
                vec![edges[1]],
                vec![edges[2]],
                vec![edges[3]],
            ],
            vec![vec![edges[0], edges[1]], vec![edges[2], edges[3]]],
        ];
        let mut results = Vec::new();
        for (index, groups) in partitions.iter().enumerate() {
            let mut hub = test_hub(&root);
            hub.apply(Action::Choose(ProjectChoice::New));
            hub.text(root.join(format!("partition-{index}")).to_str().unwrap());
            hub.apply(Action::Confirm);
            assert!(hub.error.is_none(), "{:?}", hub.error);
            {
                let Screen::Project(state) = &mut hub.screen else {
                    panic!("new did not open a project");
                };
                for group in groups {
                    let _ = state.step_edit(&edge_snapshot(group.clone()), MENU_SIZE, MENU_SIZE);
                }
            }
            let Screen::Project(state) = &hub.screen else {
                panic!("the partition left the project screen");
            };
            results.push((
                state.outliner.selected(),
                state.edit.translation().map(f32::to_bits),
                state.edit.drag_in_flight(),
                state.edit.dirty(),
                state.service.in_session_undo_depth(),
            ));
            hub.apply(Action::Close);
            assert!(hub.error.is_none(), "{:?}", hub.error);
        }
        assert_eq!(results[0], results[1], "one poll vs many polls");
        assert_eq!(results[0], results[2], "one poll vs split polls");
        let (selected, _, drag, dirty, undo) = results[0];
        assert_eq!(selected, Some(1), "the crate is selected");
        assert!(!drag, "the drag completed");
        assert!(dirty, "the completed edit is dirty");
        assert_eq!(undo, 1, "one completed gesture is one edit");
        fs::remove_dir_all(root).unwrap();
    }

    /// WAVE-1A STEP-2 WITNESS (the inspector's transform groups
    /// through the FULL UI path — the selector row, the field
    /// press, the typed draft, the Enter commit): selecting the
    /// Turn group and typing a rotation commits through the
    /// service's value op — the value is DURABLE the moment it
    /// commits (there is no scale/rotation drag, so no working
    /// state: the dirty flag — the translation's own derivation —
    /// never lies about it), the reopened project carries the
    /// rotation bit-exactly (save/reopen equality), the same-value
    /// commit appends nothing (the bit-exact no-op law), a
    /// signed-zero rotation is a REAL edit (the #226 law on the
    /// new triples), and the group switch mid-entry discards the
    /// draft (the click-away rule). The Move group's flow is
    /// unchanged (the m3 batteries' own witnesses).
    ///
    /// GIZMO-2 (the working-triple unification): the SELECTED —
    /// held — object's rotation and scale commits ride the M3
    /// WORKING-EDIT flow exactly as the translation group's always
    /// have: the commit writes the machine's working triple and
    /// mints ONE record, nothing is durable until the save gesture,
    /// and the reopen carries the SAVED bits (the witness saves
    /// before closing).
    #[test]
    fn the_inspector_edits_rotation_and_scale_through_the_service_seam() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("turned").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // The field needs a selection first (the m2c clean-start
        // contract) — the row press selects without moving.
        match hub.project_press(None, Some(0), None, false) {
            ProjectPress::Hud => {}
            other => panic!("a row press selects, not {other:?}"),
        }
        let layout = Layout::new(MENU_SIZE);
        // The Turn slot (the selector row's second slot).
        let turn = layout.inspector_group_at(MENU_SIZE, [650.0, 150.0]);
        assert_eq!(turn, Some(TransformGroup::Rotation));
        match hub.project_press(None, None, turn, false) {
            ProjectPress::Hud => {}
            other => panic!("a group press is a HUD press, not {other:?}"),
        }
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the group press left the project screen");
            };
            assert_eq!(state.inspector.group(), TransformGroup::Rotation);
            assert!(!state.inspector.is_active(), "no entry began");
        }
        // The rotation entry: the X field seeds from the rotation
        // triple's current value (0), typing replaces it.
        let field = layout.inspector_field_at(MENU_SIZE, INSPECTOR_X_POINT);
        match hub.project_press(field, None, None, false) {
            ProjectPress::BeginEntry => {}
            other => panic!("a field press begins the entry, not {other:?}"),
        }
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the field press left the project screen");
            };
            assert_eq!(
                state.inspector.draft(),
                "0",
                "the seed is the rotation value"
            );
        }
        hub.text("1.5");
        hub.commit_inspector_entry();
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the commit left the project screen");
            };
            assert!(!state.inspector.is_active(), "the commit ended the entry");
            assert_eq!(
                state.edit.rotation(),
                [1.5, 0.0, 0.0],
                "the rotation committed to the working triple"
            );
            assert_eq!(
                state.service.object().rotation,
                [0.0, 0.0, 0.0],
                "nothing is durable before the save gesture"
            );
            assert!(
                state.edit.dirty(),
                "the committed working rotation honestly reads unsaved"
            );
            assert_eq!(
                state.service.in_session_undo_depth(),
                1,
                "the numeric rotation commit mints ONE record — the same op the ring gesture mints"
            );
        }
        // The group switch mid-entry discards the draft (the
        // click-away rule): begin a scale entry, switch groups
        // before committing, and the draft is gone.
        let field = layout.inspector_field_at(MENU_SIZE, INSPECTOR_Y_POINT);
        match hub.project_press(field, None, None, false) {
            ProjectPress::BeginEntry => {}
            other => panic!("a field press begins the entry, not {other:?}"),
        }
        hub.text("9");
        let size = layout.inspector_group_at(MENU_SIZE, [720.0, 150.0]);
        assert_eq!(size, Some(TransformGroup::Scale));
        match hub.project_press(None, None, size, false) {
            ProjectPress::Hud => {}
            other => panic!("a group press is a HUD press, not {other:?}"),
        }
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the group press left the project screen");
            };
            assert!(!state.inspector.is_active(), "the switch ended the entry");
            assert_eq!(state.inspector.group(), TransformGroup::Scale);
            assert_eq!(
                state.edit.scale(),
                [1.0, 1.0, 1.0],
                "the discarded draft committed nothing"
            );
        }
        // The scale entry on the same flow: the Y field seeds from
        // the identity scale's Y axis (1), typing replaces it.
        let field = layout.inspector_field_at(MENU_SIZE, INSPECTOR_Y_POINT);
        match hub.project_press(field, None, None, false) {
            ProjectPress::BeginEntry => {}
            other => panic!("a field press begins the entry, not {other:?}"),
        }
        hub.text("2");
        hub.commit_inspector_entry();
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the commit left the project screen");
            };
            assert_eq!(
                state.edit.scale(),
                [1.0, 2.0, 1.0],
                "the scale committed to the working triple"
            );
            assert_eq!(
                state.service.in_session_undo_depth(),
                2,
                "the numeric scale commit mints its own record"
            );
        }
        // The same-value commit appends nothing (the service's own
        // no-op law): retype the same rotation.
        let turn = layout.inspector_group_at(MENU_SIZE, [650.0, 150.0]);
        match hub.project_press(None, None, turn, false) {
            ProjectPress::Hud => {}
            other => panic!("a group press is a HUD press, not {other:?}"),
        }
        let field = layout.inspector_field_at(MENU_SIZE, INSPECTOR_X_POINT);
        match hub.project_press(field, None, None, false) {
            ProjectPress::BeginEntry => {}
            other => panic!("a field press begins the entry, not {other:?}"),
        }
        hub.text("1.5");
        hub.commit_inspector_entry();
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // The signed-zero arm (the #226 law on the new triples): a
        // typed −0 over the rotation's +0 Y axis is a REAL edit —
        // the section carries the sign bit (the absent-when-default
        // law compares bits, never `f32 ==`).
        let field = layout.inspector_field_at(MENU_SIZE, INSPECTOR_Y_POINT);
        match hub.project_press(field, None, None, false) {
            ProjectPress::BeginEntry => {}
            other => panic!("a field press begins the entry, not {other:?}"),
        }
        hub.text("-0");
        hub.commit_inspector_entry();
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the commit left the project screen");
            };
            assert_eq!(
                state.edit.rotation().map(f32::to_bits),
                [1.5, -0.0, 0.0].map(f32::to_bits),
                "the signed-zero rotation committed as its own bits"
            );
        }
        // The save gesture persists the whole working transform as
        // ONE durable revision (the working-triple unification's
        // save half) — the reopen below carries these bits.
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the save left the project screen");
            };
            assert!(!state.edit.dirty(), "the save cleared the dirty flag");
            assert_eq!(
                state.service.object().rotation.map(f32::to_bits),
                [1.5, -0.0, 0.0].map(f32::to_bits),
                "the save persisted the working rotation's bits"
            );
            assert_eq!(state.service.object().scale, [1.0, 2.0, 1.0]);
        }
        // Close (not Quit) so the session's crossing lock releases
        // before the relaunch opens the same project — the battery's
        // own close-then-reopen discipline.
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // The reopen carries every transform bit-exactly.
        let mut relaunched = test_hub(&root);
        let path = root.join("turned").canonicalize().unwrap();
        relaunched.apply(Action::Choose(ProjectChoice::Open));
        relaunched.text(path.to_str().unwrap());
        relaunched.apply(Action::Confirm);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        {
            let Screen::Project(state) = &relaunched.screen else {
                panic!("the reopen left the project screen");
            };
            assert_eq!(
                state.service.object().rotation.map(f32::to_bits),
                [1.5, -0.0, 0.0].map(f32::to_bits)
            );
            assert_eq!(state.service.object().scale, [1.0, 2.0, 1.0]);
            assert!(
                state.service.object().rotation[1].to_bits() == (-0.0f32).to_bits(),
                "the signed zero survives the reopen as its own bits"
            );
            assert!(
                !state.edit.dirty(),
                "the reopened project starts clean — the transforms are durable"
            );
        }
        relaunched.apply(Action::Quit);
        let _ = fs::remove_dir_all(root);
    }

    /// WITNESS (P0 D2 — the shared durability mapping): the
    /// inspector commit seam maps EVERY durability outcome
    /// distinctly — the honest no-op and the accepted append pass
    /// through as success; the stale-parent rejection and the
    /// uncertain outcome both refuse with their OWN messages (never
    /// conflated, never swallowed, never converted into a success
    /// claim). This is the exact seam every inspector commit routes
    /// through — the numeric fields' own route since the ladder's
    /// step 2, and the parent field's route since P0 D2 (the
    /// defect: the parent commit once checked only the `Err`
    /// channel, so a refused append carried as
    /// `Ok(SaveOutcome)` surfaced nothing).
    #[test]
    fn the_inspector_commit_result_maps_every_durability_outcome() {
        use engine_persist::{AppendOutcome, SyncTier, UnknownReason};
        let accepted = crate::app::SaveOutcome {
            changed: true,
            durability: Some(AppendOutcome::Accepted {
                id: hash_object(b"accepted"),
                tier: SyncTier::FullPosixSequence,
            }),
        };
        let no_op = crate::app::SaveOutcome {
            changed: false,
            durability: None,
        };
        let stale = crate::app::SaveOutcome {
            changed: true,
            durability: Some(AppendOutcome::RejectedStaleParent { observed: None }),
        };
        let unknown = crate::app::SaveOutcome {
            changed: true,
            durability: Some(AppendOutcome::Unknown {
                reason: UnknownReason::CommitUncertain,
            }),
        };
        assert_eq!(inspector_commit_result(no_op), Ok(()));
        assert_eq!(inspector_commit_result(accepted), Ok(()));
        let stale_refusal = inspector_commit_result(stale).unwrap_err();
        assert_eq!(
            stale_refusal.to_string(),
            "the project changed during the edit. Reopen it before retrying",
            "the stale-parent refusal keeps its own message"
        );
        let unknown_refusal = inspector_commit_result(unknown).unwrap_err();
        assert_eq!(
            unknown_refusal.to_string(),
            "the scene save outcome is uncertain (CommitUncertain). Reopen the project to \
             recover it",
            "the uncertain outcome keeps its own message — never a failure claim, never a \
             success claim"
        );
    }
    #[test]
    fn missing_meshes_can_be_restored_independently() {
        let root = scratch_root();
        let dir = root.join("Project");
        let mut hub = test_hub(&root);
        let a = write_triangle(&root, "a.glb");
        let b = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../sample/crate-mesh.glb")
            .canonicalize()
            .unwrap();
        hub.opened_project(ProjectService::create(&dir));
        import_through_the_hub(&mut hub, &a);
        import_through_the_hub(&mut hub, &b);
        let Screen::Project(state) = &mut hub.screen else {
            panic!()
        };
        assert_eq!(state.service.asset_references().len(), 2);
        assert!(state.composed_program().is_some());
        assert!(state.take_refusal().is_none());
        let saved = state.service.asset_references().to_vec();
        hub.close_project().unwrap();
        for r in &saved {
            fs::remove_file(dir.join("assets").join(r.hash.hex())).unwrap();
        }
        hub.opened_project(ProjectService::open(&dir));
        let Screen::Project(state) = &mut hub.screen else {
            panic!()
        };
        state.composed_program();
        assert!(state.take_refusal().is_some());
        for source in [a, b] {
            hub.apply(Action::Import);
            hub.text(source.to_str().unwrap());
            hub.apply(Action::ConfirmImport);
            assert!(hub.error.is_none(), "{:?}", hub.error);
        }
        let Screen::Project(state) = &mut hub.screen else {
            panic!()
        };
        assert_eq!(
            saved
                .iter()
                .filter(|r| state.service.verify_asset(r).is_ok())
                .count(),
            2
        );

        assert!(state.composed_program().is_some());
        assert!(state.take_refusal().is_none());
        // Older documents may also inherit a skin. The single-art
        // collider rule must not hide the restored static placements.
        let vertices = state.composition.placed_vertices.unwrap();
        let skin = state
            .service
            .register_asset(
                AssetKind::SkinnedMesh,
                crate::admitted_skin::pusher_skin_source_bytes(),
            )
            .unwrap()
            .reference;
        let shared = state
            .service
            .create_definition("Skin".into(), vec![skin])
            .unwrap();
        state
            .service
            .set_object_definition(1, Some(shared))
            .unwrap();
        hub.close_project().unwrap();
        hub.opened_project(ProjectService::open(&dir));
        let state = editor_probe_state(&mut hub);
        assert_eq!(
            state.composed_program().unwrap().mesh.vertices.len(),
            vertices
        );
        assert_eq!(state.composition.player.as_ref().unwrap().0, 1);
        assert!(state.take_refusal().is_none());
        assert!(state.service.assign_collider(1).is_err());
        assert!(state.service.duplicate_object(1, [0.; 3]).is_err());
        hub.close_project().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn inspector_preserves_both_nonaccepted_durability_outcomes() {
        use engine_persist::{AppendOutcome, UnknownReason};
        for outcome in [
            AppendOutcome::RejectedStaleParent { observed: None },
            AppendOutcome::Unknown {
                reason: UnknownReason::CommitUncertain,
            },
        ] {
            let save = crate::app::SaveOutcome {
                changed: true,
                durability: Some(outcome.clone()),
            };
            assert_eq!(
                inspector_commit_result(save),
                Err(crate::app::ServiceError::Durability(outcome))
            );
        }
    }

    /// WITNESS (Phase 1, slice a — the stable-ID unification's drag
    /// half, through the LIVE step seam): selecting the SECOND
    /// object through the outliner's row press retargets the machine
    /// to it, and the ground-plane drag — the M3 gizmo — LIFTS to
    /// the selected object: a press through the pallet's OWN world
    /// box begins the drag, the release commits the PALLET's working
    /// translation (one undo entry, the held object alone), and the
    /// first object is byte-unchanged throughout. The selected
    /// object's numeric translation edit takes the same M3 working
    /// flow (the value is durable the moment the SAVE gesture runs —
    /// one semantics for every object, the unification's own law).
    #[test]
    fn author1_a_the_drag_lifts_to_the_selected_object() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Lift Workshop").to_str().unwrap());
        hub.apply(Action::Confirm);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the confirm opened the project");
            };
            state
                .service
                .create_object("Pallet".to_owned(), [2.0, 0.0, 1.0])
                .unwrap();
        }
        // Select the pallet through the outliner's row press (the
        // forest's second row — the derived order).
        assert!(matches!(
            hub.project_press(None, Some(1), None, false),
            ProjectPress::Hud
        ));
        // The drag drives the live step seam inside this block; the
        // hub-level gestures below need the screen borrow back.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(state.outliner.selected(), Some(2));
            assert_eq!(
                state.edit.translation(),
                [2.0, 0.0, 1.0],
                "the machine retargeted to the pallet's durable pose, clean"
            );
            // The drag: a press through the PALLET's own world box, motion
            // to a new ground point, release — the exact frames the hub
            // loop steps.
            let press = pointer_pixel([2.0, 0.5, 1.0]);
            let (origin, direction) = viewport::pointer_ray(press, MENU_SIZE);
            let anchor = viewport::ground_point(origin, direction)
                .expect("the press aims below the horizon");
            let target = [anchor[0] + 1.0, 0.0, anchor[2] - 0.5];
            state.step_edit(&edit_frame(press, true, false), MENU_SIZE, MENU_SIZE);
            assert!(
                state.edit.drag_in_flight(),
                "the press through the pallet's box began the drag"
            );
            state.step_edit(
                &edit_frame(pointer_pixel(target), false, false),
                MENU_SIZE,
                MENU_SIZE,
            );
            let outcome = state.step_edit(
                &edit_frame(pointer_pixel(target), false, true),
                MENU_SIZE,
                MENU_SIZE,
            );
            assert!(
                !outcome.commits.is_empty(),
                "the drag on the pallet committed an op"
            );
            assert_eq!(state.undo_depth(), 1, "the committed drag minted one entry");
            // The working translation moved by the drag's delta (the
            // pixel round trip's own rounding aside); object 1 is
            // byte-unchanged.
            let moved = state.edit.translation();
            for axis in 0..3 {
                assert!(
                    (moved[axis] - [3.0, 0.0, 0.5][axis]).abs() < 1e-3,
                    "axis {axis}: the pallet followed the drag's delta: {moved:?}"
                );
            }
            assert_eq!(
                state.service.object_with(1).unwrap().translation,
                [0.0; 3],
                "the first object is byte-unchanged"
            );
            assert_eq!(
                state.service.object_with(2).unwrap().translation,
                [2.0, 0.0, 1.0],
                "the drag's working pose is not yet durable (the M3 flow)"
            );
        }
        // The numeric translation edit on the selected object takes
        // the same working flow: the field seeds from the machine's
        // working pose, the commit restores the machine, and the
        // value is durable the moment the SAVE gesture runs.
        assert!(matches!(
            hub.project_press(Some(0), None, None, false),
            ProjectPress::BeginEntry
        ));
        hub.text("4.5");
        hub.commit_inspector_entry();
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.edit.translation(),
                [4.5, 0.0, 0.5],
                "the numeric commit wrote the machine's working pose"
            );
            assert_eq!(
                state.service.object_with(2).unwrap().translation,
                [2.0, 0.0, 1.0],
                "the numeric edit is still working state (not durable)"
            );
        }
        hub.apply(Action::Save);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.service.object_with(2).unwrap().translation,
                [4.5, 0.0, 0.5],
                "the Save gesture made the working pose durable"
            );
            assert!(!state.edit.dirty(), "the save cleared the dirty flag");
            assert_eq!(
                state.service.object_with(1).unwrap().translation,
                [0.0; 3],
                "the first object stayed byte-unchanged through the save"
            );
        }
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (Phase 1, slice c — the per-object placed-mesh
    /// composition and the selection's visible representation): a
    /// mesh a SECOND object references — through its instantiated
    /// DEFINITION (the shared-art shape: the object's own empty
    /// section unioned with the definition's set) — places at THAT
    /// object's pose in the one composed program, its world-layer
    /// box suppressing while the placement holds (the per-object
    /// mesh-replacement law), while the FIRST object — no mesh of
    /// its own — keeps its box (the pinned M5 first-object law,
    /// `crate_gizmo`, unregressed). The selected object's box
    /// renders in the CHROME ACCENT (the pick's visible
    /// representation — the highlighted box and the outliner's
    /// selected row read as one selection state), and moving the
    /// mesh-bearing object returns its box as the live edit gizmo
    /// until the recompose re-places the mesh at the new pose.
    #[test]
    fn author1_c_a_second_objects_mesh_places_at_its_own_pose() {
        let root = scratch_root();
        let mesh_path = write_triangle(&root, "triangle.glb");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Per-Object").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // A second object whose mesh arrives through a definition
        // (the shared-art shape — the per-object reference
        // resolution's union path).
        let pallet = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the confirm opened the project");
            };
            let registered = state
                .service
                .register_asset(
                    AssetKind::StaticMesh,
                    crate::app::hub::import::admitted_mesh_envelope(&fs::read(&mesh_path).unwrap()),
                )
                .unwrap();
            let pallet = state
                .service
                .create_object("Pallet".to_owned(), [2.0, 0.0, 1.0])
                .unwrap();
            let definition = state
                .service
                .create_definition("Pallet Mesh".to_owned(), vec![registered.reference])
                .unwrap();
            state
                .service
                .set_object_definition(pallet, Some(definition))
                .unwrap();
            // The fixture's staleness stand-in: the definition
            // instance-reference is a service-driven value op today
            // (the editor's definition UI is a later slice's — the
            // recorded residual), so the battery marks the
            // composition stale exactly as every editor-reachable
            // reference change does.
            state.composition.stale = true;
            pallet
        };
        // THE COMPOSE: the pallet's mesh places at the PALLET'S pose
        // — the program beyond the room is the triangle translated
        // by [2, 0, 1] — and the first object holds no placement
        // (its box stays, the pinned M5 law).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            let program = state
                .composed_program()
                .expect("the staleness composed the per-object placement");
            assert!(
                program.mesh.vertices.len() > viewport::ROOM_VERTICES,
                "the pallet's mesh entered the composed program"
            );
            for vertex in &program.mesh.vertices[viewport::ROOM_VERTICES..] {
                assert!(
                    vertex.pos[0] >= 2.0
                        && vertex.pos[0] <= 3.0
                        && vertex.pos[1] >= 0.0
                        && vertex.pos[1] <= 1.0
                        && vertex.pos[2] == 1.0,
                    "the mesh vertex {:?} places at the pallet's pose [2, 0, 1]",
                    vertex.pos
                );
            }
            assert!(
                state.crate_gizmo(),
                "the FIRST object holds no placement — its box stays (the pinned M5 law)"
            );
        }
        // The per-object box-suppression through the run loop's own
        // condition, with the first object SELECTED through its row:
        // the pallet's box hides (its mesh renders), the first
        // object's box stays, in the chrome accent.
        hub.project_press(None, Some(0), None, false);
        let holds = |state: &ProjectScreen, id: u64| {
            state
                .current_translation(id)
                .is_some_and(|pose| state.placement_holds(id, pose))
        };
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(state.outliner.selected(), Some(1));
            let mut world = Vec::new();
            let held = state.edit.held();
            let working = state.edit.translation();
            let selected = state.outliner.selected();
            let objects = state.service.objects();
            let holds_now = |id: u64| holds(state, id);
            viewport::rebuild_objects_world_vertices(
                &mut world,
                objects,
                held,
                working,
                state.edit.pending_poses(),
                selected,
                &holds_now,
            );
            // One 36-vertex box renders: the pallet's hides (its
            // mesh renders instead), the first object's stays.
            assert_eq!(
                world.len(),
                36,
                "one box renders: the pallet's hides (its mesh renders), the first object's stays"
            );
            // The selected box's faces: the top face carries the
            // accent VERBATIM (push_box's 1.0 multiplier) and no
            // face renders the unselected timber.
            assert!(
                world[..6]
                    .iter()
                    .all(|vertex| vertex.col == [0.46, 0.90, 0.81]),
                "the selected object's top face carries the chrome accent verbatim"
            );
            assert!(
                world.iter().all(|vertex| vertex.col != [0.58, 0.42, 0.26]),
                "no face renders the unselected timber color"
            );
            // The live edit gizmo, per object: moving the pallet
            // past its placement returns its box until the
            // recompose re-places the mesh at the new pose.
            state.service.move_object(pallet, [3.0, 0.0, 1.0]).unwrap();
            assert!(
                !holds(state, pallet),
                "the moved pallet's placement no longer holds — its box returns as the gizmo"
            );
            state.composition.stale = true;
            let replaced = state
                .composed_program()
                .expect("the staleness recomposed at the new pose");
            for vertex in &replaced.mesh.vertices[viewport::ROOM_VERTICES..] {
                assert!(
                    vertex.pos[0] >= 3.0 && vertex.pos[0] <= 4.0 && vertex.pos[2] == 1.0,
                    "the mesh vertex {:?} re-placed at the pallet's new pose [3, 0, 1]",
                    vertex.pos
                );
            }
            assert!(holds(state, pallet), "the recomposed placement holds again");
        }
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (Phase 1's ACCEPTANCE DEMO — slice f, the phase
    /// closer): construct a meaningful multi-object scene FROM THE
    /// EDITOR (creates, independent per-object transform edits, a
    /// parented hierarchy), SAVE, CLOSE, REOPEN (the scene
    /// identical), enter PLAY (the runtime diverges — ticks
    /// advance, the player walks, the other objects render as the
    /// frozen authored boxes), and STOP — returning to an UNCHANGED
    /// authored scene (the document bytes bit-identical, the
    /// follow-up save an honest no-op). The structural gestures are
    /// refused while the session is live (the never-fight play
    /// half).
    #[test]
    fn author1_f_the_acceptance_demo_play_returns_an_unchanged_authored_scene() {
        use crate::app::ProjectService;
        let root = scratch_root();
        let project = root.join("Demo Workshop");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(project.to_str().unwrap());
        hub.apply(Action::Confirm);
        // CONSTRUCT: two creates beside the born crate.
        hub.apply(Action::CreateObject);
        hub.apply(Action::CreateObject);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(state.service.objects().len(), 3, "a three-object scene");
        }
        // MANIPULATE INDEPENDENTLY: select object 2 through its row,
        // commit a numeric translation edit (the M3 working flow),
        // and SAVE.
        hub.project_press(None, Some(1), None, false);
        assert!(matches!(
            hub.project_press(Some(0), None, None, false),
            ProjectPress::BeginEntry
        ));
        hub.text("1.5");
        hub.commit_inspector_entry();
        hub.apply(Action::Save);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state
                    .service
                    .object_with(2)
                    .unwrap()
                    .translation
                    .map(f32::to_bits),
                [1.5, 0.0, 0.0].map(f32::to_bits),
                "object 2's independent edit is durable (its spawn's Y/Z carried)"
            );
        }
        // ORGANIZE A HIERARCHY: object 3 parents to object 2 (the
        // world-preserving attach through the parent entry).
        hub.project_press(None, Some(2), None, false);
        assert!(matches!(
            hub.project_press(None, None, None, true),
            ProjectPress::BeginEntry
        ));
        hub.text("2");
        hub.commit_inspector_entry();
        assert!(hub.error.is_none(), "{:?}", hub.error);
        let authored_bytes = {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(state.service.object_with(3).unwrap().parent, Some(2));
            state.service.document().encode()
        };
        // SAVE, CLOSE, REOPEN: the scene identical.
        hub.apply(Action::Save);
        hub.close_project().unwrap();
        let service = ProjectService::open(&project).unwrap();
        assert_eq!(
            service.document().encode(),
            authored_bytes,
            "the reopened scene is identical to the authored one"
        );
        service.close().unwrap();
        hub.apply(Action::Choose(ProjectChoice::Open));
        hub.text(project.to_str().unwrap());
        hub.apply(Action::Confirm);
        // PLAY: the session derives from the held object's composed
        // pose; the runtime diverges (ticks advance); the other
        // objects render as the frozen authored boxes; the
        // structural gestures are refused while live.
        hub.apply(Action::Play);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            let play = state.play.as_mut().expect("the play session");
            let saved = state.service.derive_saved_play_instance();
            assert!(saved.driver_continuation().record_trace);
            assert!(!play.driver_continuation().record_trace);
            assert_eq!(
                play.collision_world().colliders().len(),
                6,
                "walls, two authored boxes and one mirror"
            );
            assert_eq!(
                saved.collision_world().colliders(),
                play.collision_world().colliders()
            );
            assert!(
                play.collision_world()
                    .segment_hit([1.5, 2.0, 0.0], [1.5, 0.0, 0.0], 0.0)
                    .is_some()
            );
            for _ in 0..30 {
                play.frame(
                    Duration::from_millis(16),
                    engine_core::MoveIntent::default(),
                );
            }
            let readout = play.readout();
            assert!(readout.tick >= 25, "the live clock executed its ticks");
        }
        hub.apply(Action::CreateObject);
        assert!(
            hub.error
                .as_deref()
                .unwrap_or_default()
                .contains("Stop the play session"),
            "the structural gestures are refused while the session is live: {:?}",
            hub.error
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            let play = state.play.as_ref().expect("the play session");
            let mut world = Vec::new();
            push_play_crate(&mut world, state, play);
            assert!(
                world.len() >= 2 * 36,
                "the playing frame renders the other authored objects as frozen boxes"
            );
        }
        // STOP: the authored scene UNCHANGED (bit-identical) and the
        // follow-up save an honest no-op.
        hub.apply(Action::Stop);
        let after_stop = {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert!(state.play.is_none(), "the stop ended the session");
            state.service.document().encode()
        };
        assert_eq!(
            after_stop, authored_bytes,
            "the authored scene returned UNCHANGED from play (bit-identical)"
        );
        hub.apply(Action::Save);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.service.document().encode(),
                authored_bytes,
                "the follow-up save appended nothing (the honest no-op)"
            );
        }
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the pr283 review's MEDIUM-1, RED at the pushed
    /// head): a NON-FIRST mesh-bearing object's committed move must
    /// set the composition stale — its placed mesh re-places at the
    /// new pose. At the defect the staleness gate covered the FIRST
    /// object alone (the single-object legacy), so the mesh FROZE at
    /// the old pose while the box moved.
    #[test]
    fn author1_r1_a_nonfirst_mesh_move_replaces_its_placement() {
        let root = scratch_root();
        let mesh_path = write_triangle(&root, "triangle.glb");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Stale Mesh").to_str().unwrap());
        hub.apply(Action::Confirm);
        // A second object whose mesh arrives through a definition,
        // placed at its pose (the slice-(c) fixture shape).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the confirm opened the project");
            };
            let registered = state
                .service
                .register_asset(
                    AssetKind::StaticMesh,
                    crate::app::hub::import::admitted_mesh_envelope(&fs::read(&mesh_path).unwrap()),
                )
                .unwrap();
            let pallet = state
                .service
                .create_object("Pallet".to_owned(), [2.0, 0.0, 1.0])
                .unwrap();
            let definition = state
                .service
                .create_definition("Pallet Mesh".to_owned(), vec![registered.reference])
                .unwrap();
            state
                .service
                .set_object_definition(pallet, Some(definition))
                .unwrap();
            state.composition.stale = true;
            state.composed_program().expect("the placement composed");
        }
        // Select the PALLET (row 1 — a NON-first mesh-bearing
        // object) and commit a numeric translation edit: the
        // placement must go STALE (the mesh re-places at the new
        // pose).
        hub.project_press(None, Some(1), None, false);
        assert!(matches!(
            hub.project_press(Some(0), None, None, false),
            ProjectPress::BeginEntry
        ));
        hub.text("3.0");
        hub.commit_inspector_entry();
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            assert!(
                state.composition.stale,
                "the non-first mesh-bearing object's committed move set the composition stale"
            );
            let program = state
                .composed_program()
                .expect("the staleness recomposed the placement");
            for vertex in &program.mesh.vertices[viewport::ROOM_VERTICES..] {
                assert!(
                    vertex.pos[0] >= 3.0 && vertex.pos[0] <= 4.0 && vertex.pos[2] == 1.0,
                    "the mesh re-placed at the moved pose [3, 0, 1]: {:?}",
                    vertex.pos
                );
            }
        }
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the pr283 review's MEDIUM-2, RED at the pushed
    /// head): delete-to-empty GROUNDS the machine — the Save and
    /// Play gestures on the emptied document take the
    /// empty-scene-explicit refusals (never an error naming the
    /// REMOVED object, never a phantom crate rendered by Play). At
    /// the defect the machine kept the removed id: Save errored
    /// "the scene has no object with ID …" and Play started a
    /// session rendering a 36-vertex phantom crate.
    #[test]
    fn author1_r2_delete_to_empty_grounds_the_machine_for_every_consumer() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Empty Ground").to_str().unwrap());
        hub.apply(Action::Confirm);
        // Delete down to empty through the editor (the born crate —
        // row 0).
        hub.project_press(None, Some(0), None, false);
        hub.apply(Action::DeleteObject);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert!(state.service.objects().is_empty(), "the document emptied");
        }
        // SAVE on the emptied document: the empty-scene-explicit
        // refusal, never the removed object's id.
        hub.apply(Action::Save);
        assert!(
            hub.error
                .as_deref()
                .unwrap_or_default()
                .contains("the empty scene holds no object"),
            "the emptied save names the empty scene itself: {:?}",
            hub.error
        );
        // PLAY on the emptied document: the same explicit refusal —
        // never a phantom crate.
        hub.apply(Action::Play);
        assert!(
            hub.error
                .as_deref()
                .unwrap_or_default()
                .contains("the empty scene holds no object"),
            "the emptied play names the empty scene itself: {:?}",
            hub.error
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert!(
                state.play.is_none(),
                "no play session started on the emptied document"
            );
        }
        // A fresh create re-arms the machine (the recovery path).
        hub.apply(Action::CreateObject);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.service.objects().len(),
                1,
                "the create re-armed the scene"
            );
            assert_eq!(
                state.outliner.selected(),
                Some(2),
                "the new object selected"
            );
        }
        hub.apply(Action::Play);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert!(
                state.play.is_some(),
                "the play session starts again once an object exists"
            );
        }
        hub.apply(Action::Stop);
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the pr283 confirmation's residual MEDIUM, RED at
    /// 57dceec7 — the reviewer's probe): a NON-MESH ANCESTOR's move
    /// changes its mesh-bearing descendants' composed poses — a
    /// numeric X move of a group at [1, 0, 0] whose child holds a
    /// definition-mesh must set the composition stale (the child's
    /// placed mesh re-places at its new composed pose). At the
    /// defect the gate covered the anchor and the moved object's own
    /// mesh alone, so the descendant's placed mesh FROZE while its
    /// box moved.
    #[test]
    fn author1_r3_an_ancestor_move_replaces_its_descendants_meshes() {
        let root = scratch_root();
        let mesh_path = write_triangle(&root, "triangle.glb");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Ancestor Move").to_str().unwrap());
        hub.apply(Action::Confirm);
        // A GROUP object at [1, 0, 0] (no mesh of its own — a fresh
        // root, NOT the machine-held born crate, so its durable
        // local IS its live pose) whose CHILD — parented under it —
        // holds a definition-mesh: the child's composed pose rides
        // the group's local.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the confirm opened the project");
            };
            let registered = state
                .service
                .register_asset(
                    AssetKind::StaticMesh,
                    crate::app::hub::import::admitted_mesh_envelope(&fs::read(&mesh_path).unwrap()),
                )
                .unwrap();
            let group = state
                .service
                .create_object("Group".to_owned(), [1.0, 0.0, 0.0])
                .unwrap();
            let child = state
                .service
                .create_object("Child".to_owned(), [2.0, 0.0, 1.0])
                .unwrap();
            let definition = state
                .service
                .create_definition("Child Mesh".to_owned(), vec![registered.reference])
                .unwrap();
            state
                .service
                .set_object_definition(child, Some(definition))
                .unwrap();
            state.service.set_object_parent(child, Some(group)).unwrap();
            state.composition.stale = true;
            let program = state
                .composed_program()
                .expect("the child's mesh placed at its composed pose");
            // The child's world-preserving local under the group:
            // [2, 0, 1] − [1, 0, 0] = [1, 0, 1]; its composed pose is
            // the preserved world [2, 0, 1].
            for vertex in &program.mesh.vertices[viewport::ROOM_VERTICES..] {
                assert!(
                    vertex.pos[0] >= 2.0 && vertex.pos[0] <= 3.0 && vertex.pos[2] == 1.0,
                    "the child's mesh placed at its composed pose [2, 0, 1]: {:?}",
                    vertex.pos
                );
            }
        }
        // Select the GROUP (the second root — row 1) and commit a
        // numeric X move: the CHILD's placed mesh must re-place at
        // the new composed pose ([3, 0, 1] after the group moves to
        // [2, 0, 0]).
        hub.project_press(None, Some(1), None, false);
        assert!(matches!(
            hub.project_press(Some(0), None, None, false),
            ProjectPress::BeginEntry
        ));
        hub.text("2.0");
        hub.commit_inspector_entry();
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            assert!(
                state.composition.stale,
                "the ancestor's move set the composition stale (a placed descendant's pose moved)"
            );
            let program = state
                .composed_program()
                .expect("the staleness recomposed the descendant's placement");
            for vertex in &program.mesh.vertices[viewport::ROOM_VERTICES..] {
                assert!(
                    vertex.pos[0] >= 3.0 && vertex.pos[0] <= 4.0 && vertex.pos[2] == 1.0,
                    "the child's mesh re-placed at the new composed pose [3, 0, 1]: {:?}",
                    vertex.pos
                );
            }
        }
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    // ═══════════════ the P0-EDITOR-2 battery (the owner's item-1
    // directive: protect authored work first — A/B the data-loss
    // defects, E the Local revalidation, and the full pending-edit
    // audit; RED-first at f30aeea0, the codex probes the
    // reproduction evidence) ═══════════════

    /// The audit's pending value per group: the X-axis edit the
    /// Enter gesture accepts on the created object 2 (its durable
    /// spawn is the compass point `[-2.5, 0, 0]`, so the pending
    /// value is visibly distinct from the durable one on every
    /// group).
    fn p0e2_pending_triple(group: TransformGroup) -> [f32; 3] {
        match group {
            TransformGroup::Translation => [1.5, 0.0, 0.0],
            TransformGroup::Rotation => [0.75, 0.0, 0.0],
            TransformGroup::Scale => [2.5, 1.0, 1.0],
        }
    }

    /// The project's current journal head (the no-op law's own
    /// oracle — an unchanged head means an appended-nothing save).
    fn p0e2_journal_head(project: &Path) -> Option<engine_persist::Hash> {
        use engine_persist::CanonicalMedium;
        let mut medium = engine_persist::SqliteMedium::open_read_only(project.join("store.db"))
            .expect("the project's store opens read-only");
        medium.head().expect("a created project has a head")
    }

    /// One fresh project at `root.join(name)` on a test hub — the
    /// audit's shared opener (the project screen open, nothing
    /// created yet).
    fn p0e2_fresh_project(root: &Path, name: &str) -> (PathBuf, Hub) {
        let project = root.join(name);
        let mut hub = test_hub(root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(project.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(matches!(hub.screen, Screen::Project(_)));
        (project, hub)
    }

    /// One pending numeric edit of `group` (axis X) on the SELECTED
    /// object — the panel's group slot, the field press, the typed
    /// draft, Enter: the working value [`p0e2_pending_triple`]
    /// names, accepted with no error, durable the moment a SAVE
    /// flushes it (the M3 working-edit flow, every group's own
    /// shape since GIZMO-2).
    fn p0e2_enter_pending(hub: &mut Hub, group: TransformGroup) {
        assert!(matches!(
            hub.project_press(None, None, Some(group), false),
            ProjectPress::Hud
        ));
        assert!(matches!(
            hub.project_press(Some(0), None, None, false),
            ProjectPress::BeginEntry
        ));
        hub.text(&format!("{}", p0e2_pending_triple(group)[0]));
        hub.commit_inspector_entry();
        assert!(
            hub.error.is_none(),
            "the Enter gesture accepted: {:?}",
            hub.error
        );
        let Screen::Project(state) = &hub.screen else {
            panic!("the project stays open");
        };
        assert!(state.edit.dirty(), "the accepted edit is pending (dirty)");
    }

    /// The object's durable triple per group from a REOPENED
    /// project — the audit's data-loss oracle (the value the author
    /// saw is the value the reopened document must carry).
    fn p0e2_reopened_triple(project: &Path, id: u64, group: TransformGroup) -> [f32; 3] {
        let service = crate::app::ProjectService::open(project).unwrap();
        let object = service
            .object_with(id)
            .expect("the reopened object")
            .clone();
        service.close().unwrap();
        match group {
            TransformGroup::Translation => object.translation,
            TransformGroup::Rotation => object.rotation,
            TransformGroup::Scale => object.scale,
        }
    }

    /// WITNESS (A — the owner's first data-loss defect, the codex
    /// probe `local_review_select_unsaved`): a pending translation
    /// survives the SELECTION change and the SAVE accounts for it —
    /// object 2's Enter-accepted X = 1.5 is stashed by stable ID
    /// when object 1 is selected before the save, the dirty
    /// indicator stays honest (selection alone writes nothing), and
    /// the reopened document carries the pending value (at the base
    /// tree the retarget silently discarded the working edit and the
    /// save persisted the held object alone, so object 2 reopened at
    /// its old X of -2.5).
    #[test]
    fn p0e2_a_a_pending_translation_survives_the_selection_change() {
        let root = scratch_root();
        let (project, mut hub) = p0e2_fresh_project(&root, "Authored First");
        hub.apply(Action::CreateObject);
        p0e2_enter_pending(&mut hub, TransformGroup::Translation);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(state.edit.translation(), [1.5, 0.0, 0.0]);
            assert_eq!(
                state.service.object_with(2).unwrap().translation,
                [-2.5, 0.0, 0.0],
                "the accepted edit is still working state (selection writes nothing)"
            );
        }
        // Select object 1 BEFORE the save — the defect's own gesture.
        assert!(matches!(
            hub.project_press(None, Some(0), None, false),
            ProjectPress::Hud
        ));
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(state.edit.held(), 1, "the row press retargeted the machine");
            assert!(
                state.edit.dirty(),
                "the pending edit survives the selection (the dirty indicator stays honest)"
            );
        }
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert!(!state.edit.dirty(), "the save flushed EVERY pending edit");
        }
        hub.close_project().unwrap();
        assert_eq!(
            p0e2_reopened_triple(&project, 2, TransformGroup::Translation),
            [1.5, 0.0, 0.0],
            "object 2 reopens at its pending X — the Enter-accepted edit survived"
        );
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (B — the same loss through reparenting, the codex
    /// probe `local_review_reparent_unsaved`): the visible pose
    /// survives the reparent — object 2's Enter-accepted X = 1.5
    /// composes into the world-preserving local (the recompute
    /// addresses the VISIBLE state, pending transforms included),
    /// the undo record's before-half carries the visible local so
    /// the undo restores exactly the pose the author saw, and the
    /// reopened document carries the pose (at the base tree the
    /// recompute addressed the durable world alone, so the local
    /// recomputed to the old -2.5 spawn and the edit was lost).
    #[test]
    fn p0e2_b_the_visible_pose_survives_reparenting() {
        let root = scratch_root();
        let (project, mut hub) = p0e2_fresh_project(&root, "Authored Reparent");
        hub.apply(Action::CreateObject);
        p0e2_enter_pending(&mut hub, TransformGroup::Translation);
        // Assign parent 1 to object 2 through the parent entry.
        assert!(matches!(
            hub.project_press(None, None, None, true),
            ProjectPress::BeginEntry
        ));
        hub.text("1");
        hub.commit_inspector_entry();
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(state.service.object_with(2).unwrap().parent, Some(1));
            assert_eq!(
                state.service.object_with(2).unwrap().translation,
                [1.5, 0.0, 0.0],
                "the local recomputed against the VISIBLE pose (X = 1.5, not the durable -2.5)"
            );
            // The machine (holding object 2) follows the recomputed
            // local, its translation clean — the reparent is durable
            // at commit. The history depth counts the whole session:
            // the create, the pending translation's move op, and the
            // reparent's ONE atomic record.
            assert_eq!(state.edit.translation(), [1.5, 0.0, 0.0]);
            assert_eq!(
                state.undo_depth(),
                3,
                "create + move + the reparent's ONE record"
            );
        }
        // The record's before-half is the VISIBLE local: the undo
        // restores the pending pose exactly, never the durable spawn.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open")
            };
            assert!(state.undo(), "the reparent's undo applied");
        }
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.service.object_with(2).unwrap().parent,
                None,
                "the undo restored the parent edge"
            );
            assert_eq!(
                state.service.object_with(2).unwrap().translation,
                [1.5, 0.0, 0.0],
                "the undo restored the VISIBLE local (the pending edit survived the round trip)"
            );
        }
        // Redo forward again, then the save + reopen oracle.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open")
            };
            assert!(state.redo(), "the reparent's redo applied");
        }
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.close_project().unwrap();
        assert_eq!(
            p0e2_reopened_triple(&project, 2, TransformGroup::Translation),
            [1.5, 0.0, 0.0],
            "object 2 reopens at its visible pose under the parent"
        );
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (E — the Local frame's revalidation on TARGET
    /// changes, the codex probe
    /// `local_review_local_mode_on_reselection`): a Local frame
    /// armed on a valid target falls back to World with the TRS
    /// escalation's explanation when the selection moves to an
    /// object whose ancestor fails the translation-only predicate
    /// (at the base tree the machine's frame state persisted across
    /// the retarget, so the rotated ancestor's child gestured in a
    /// frame the deferred semantics cannot derive).
    #[test]
    fn p0e2_e_the_local_frame_revalidates_when_the_target_changes() {
        let root = scratch_root();
        let (_project, mut hub) = p0e2_fresh_project(&root, "Frame Mode");
        hub.apply(Action::CreateObject);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            state
                .service
                .set_object_rotation(1, [0.0, 1.0, 0.0])
                .unwrap();
            state.service.set_object_parent(2, Some(1)).unwrap();
        }
        // Select object 1 (a root — the local frame is valid for it)
        // and arm Local.
        hub.project_press(None, Some(0), None, false);
        hub.toggle_gizmo_frame();
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.edit.gizmo_frame(),
                gizmo::GizmoFrame::Local,
                "the root object's local frame arms"
            );
        }
        // Select object 2 — its ancestor is rotated: the frame must
        // fall back to World with the explanation.
        hub.project_press(None, Some(1), None, false);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert!(
                !state.ancestors_translation_only(2),
                "the fixture: object 2's ancestor is rotated"
            );
            assert_eq!(
                state.edit.gizmo_frame(),
                gizmo::GizmoFrame::World,
                "the local frame fell back to World under the rotated ancestor"
            );
            assert!(
                state
                    .refusal
                    .as_deref()
                    .is_some_and(|text| text.contains("the world frame holds")),
                "the fallback surfaces the TRS escalation's explanation: {:?}",
                state.refusal
            );
        }
        hub.close_project().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (E, the ancestry half): a Local frame armed on a root
    /// object falls back to World when a REPARENT changes its own
    /// ancestry to a rotated ancestor — the revalidation rides the
    /// ancestry change itself, never the next L press.
    #[test]
    fn p0e2_e_the_local_frame_revalidates_when_the_ancestry_changes() {
        let root = scratch_root();
        let (_project, mut hub) = p0e2_fresh_project(&root, "Frame Ancestry");
        hub.apply(Action::CreateObject);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            state
                .service
                .set_object_rotation(2, [0.0, 1.0, 0.0])
                .unwrap();
        }
        // Object 1 (a root) selects and arms Local.
        hub.project_press(None, Some(0), None, false);
        hub.toggle_gizmo_frame();
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(state.edit.gizmo_frame(), gizmo::GizmoFrame::Local);
        }
        // Parent object 1 under the rotated object 2.
        assert!(matches!(
            hub.project_press(None, None, None, true),
            ProjectPress::BeginEntry
        ));
        hub.text("2");
        hub.commit_inspector_entry();
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(state.edit.held(), 1);
            assert_eq!(state.service.object_with(1).unwrap().parent, Some(2));
            assert_eq!(
                state.edit.gizmo_frame(),
                gizmo::GizmoFrame::World,
                "the reparent's ancestry change revalidated the frame"
            );
            assert!(
                hub.error
                    .as_deref()
                    .is_some_and(|text| text.contains("the world frame holds")),
                "the successful reparent surfaces the frame fallback's explanation: {:?}",
                hub.error
            );
        }
        hub.close_project().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (E, the history half): a Local frame re-armed after
    /// an undone reparent falls back again when the REDO restores
    /// the rotated ancestry — the revalidation rides the history
    /// step, never the next L press.
    #[test]
    fn p0e2_e_the_local_frame_revalidates_when_history_changes_the_ancestry() {
        let root = scratch_root();
        let (_project, mut hub) = p0e2_fresh_project(&root, "Frame History");
        hub.apply(Action::CreateObject);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            state
                .service
                .set_object_rotation(2, [0.0, 1.0, 0.0])
                .unwrap();
        }
        // Parent object 1 under the rotated object 2, then undo —
        // the root ancestry returns and the frame re-arms.
        hub.project_press(None, Some(0), None, false);
        assert!(matches!(
            hub.project_press(None, None, None, true),
            ProjectPress::BeginEntry
        ));
        hub.text("2");
        hub.commit_inspector_entry();
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open")
            };
            assert!(state.undo(), "the reparent's undo applied");
            assert_eq!(state.service.object_with(1).unwrap().parent, None);
        }
        hub.toggle_gizmo_frame();
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(state.edit.gizmo_frame(), gizmo::GizmoFrame::Local);
        }
        // The REDO restores the rotated ancestry through history —
        // the frame must fall back with the explanation.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open")
            };
            assert!(state.redo(), "the reparent's redo applied");
            assert_eq!(state.service.object_with(1).unwrap().parent, Some(2));
            assert_eq!(
                state.edit.gizmo_frame(),
                gizmo::GizmoFrame::World,
                "the history step revalidated the frame"
            );
        }
        hub.close_project().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the audit's ROW-SELECTION leg, every group): a
    /// pending edit of EVERY transform group survives the row
    /// selection change — the stable-ID stash holds it across the
    /// retarget, the dirty indicator stays honest (the selection
    /// wrote nothing to disk), and the SAVE gesture flushes EVERY
    /// pending edit so the reopened document carries the value.
    #[test]
    fn p0e2_pending_edits_survive_row_selection_for_every_group() {
        let root = scratch_root();
        for (name, group) in [
            ("row-translation", TransformGroup::Translation),
            ("row-rotation", TransformGroup::Rotation),
            ("row-scale", TransformGroup::Scale),
        ] {
            let (project, mut hub) = p0e2_fresh_project(&root, name);
            hub.apply(Action::CreateObject);
            p0e2_enter_pending(&mut hub, group);
            assert!(matches!(
                hub.project_press(None, Some(0), None, false),
                ProjectPress::Hud
            ));
            {
                let Screen::Project(state) = &hub.screen else {
                    panic!("the project stays open");
                };
                assert!(
                    state.edit.dirty(),
                    "{name}: the pending edit survives the selection"
                );
            }
            hub.apply(Action::Save);
            assert!(hub.error.is_none(), "{name}: {:?}", hub.error);
            hub.close_project().unwrap();
            assert_eq!(
                p0e2_reopened_triple(&project, 2, group),
                p0e2_pending_triple(group),
                "{name}: object 2 reopens at the pending value — no data loss"
            );
        }
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the audit's VIEWPORT-SELECTION leg, every group):
    /// the same survival through the VIEWPORT pick — the machine
    /// retargets INSIDE the stepped frame (the same never-fight
    /// seam production drives), and the outgoing object's pending
    /// edit survives the in-frame retarget.
    #[test]
    fn p0e2_pending_edits_survive_viewport_selection_for_every_group() {
        let root = scratch_root();
        for (name, group) in [
            ("pick-translation", TransformGroup::Translation),
            ("pick-rotation", TransformGroup::Rotation),
            ("pick-scale", TransformGroup::Scale),
        ] {
            let (project, mut hub) = p0e2_fresh_project(&root, name);
            hub.apply(Action::CreateObject);
            p0e2_enter_pending(&mut hub, group);
            // The press through object 1's box picks it (a click —
            // press then release, no motion, no commit of its own).
            {
                let Screen::Project(state) = &mut hub.screen else {
                    panic!("the project stays open");
                };
                let press = pointer_pixel([0.0, 0.5, 0.0]);
                state.step_edit(&edit_frame(press, true, false), MENU_SIZE, MENU_SIZE);
                state.step_edit(&edit_frame(press, false, true), MENU_SIZE, MENU_SIZE);
                assert_eq!(
                    state.edit.held(),
                    1,
                    "{name}: the pick retargeted the machine"
                );
                assert!(
                    state.edit.dirty(),
                    "{name}: the pending edit survived the in-frame retarget"
                );
            }
            hub.apply(Action::Save);
            assert!(hub.error.is_none(), "{name}: {:?}", hub.error);
            hub.close_project().unwrap();
            assert_eq!(
                p0e2_reopened_triple(&project, 2, group),
                p0e2_pending_triple(group),
                "{name}: object 2 reopens at the pending value — no data loss"
            );
        }
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the audit's CREATE leg, every group): the same
    /// survival through the create gesture — the mint selects the
    /// new object and the outgoing selection's pending edit
    /// survives the retarget.
    #[test]
    fn p0e2_pending_edits_survive_create_for_every_group() {
        let root = scratch_root();
        for (name, group) in [
            ("create-translation", TransformGroup::Translation),
            ("create-rotation", TransformGroup::Rotation),
            ("create-scale", TransformGroup::Scale),
        ] {
            let (project, mut hub) = p0e2_fresh_project(&root, name);
            hub.apply(Action::CreateObject);
            p0e2_enter_pending(&mut hub, group);
            hub.apply(Action::CreateObject);
            {
                let Screen::Project(state) = &hub.screen else {
                    panic!("the project stays open");
                };
                assert_eq!(state.edit.held(), 3, "{name}: the create selected the mint");
                assert!(
                    state.edit.dirty(),
                    "{name}: the earlier object's pending edit survived the create"
                );
            }
            hub.apply(Action::Save);
            assert!(hub.error.is_none(), "{name}: {:?}", hub.error);
            hub.close_project().unwrap();
            assert_eq!(
                p0e2_reopened_triple(&project, 2, group),
                p0e2_pending_triple(group),
                "{name}: object 2 reopens at the pending value — no data loss"
            );
        }
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the audit's DUPLICATE leg, every group): the same
    /// survival through the duplicate gesture — the copy selects
    /// itself and the SOURCE's pending edit survives; the copy
    /// spawns beside the source's VISIBLE local (the pose the
    /// author sees, pending transforms included — never the durable
    /// pose the selection cannot see).
    #[test]
    fn p0e2_pending_edits_survive_duplicate_for_every_group() {
        let root = scratch_root();
        for (name, group) in [
            ("duplicate-translation", TransformGroup::Translation),
            ("duplicate-rotation", TransformGroup::Rotation),
            ("duplicate-scale", TransformGroup::Scale),
        ] {
            let (project, mut hub) = p0e2_fresh_project(&root, name);
            hub.apply(Action::CreateObject);
            p0e2_enter_pending(&mut hub, group);
            hub.apply(Action::DuplicateObject);
            assert!(hub.error.is_none(), "{name}: {:?}", hub.error);
            {
                let Screen::Project(state) = &hub.screen else {
                    panic!("the project stays open");
                };
                assert_eq!(
                    state.edit.held(),
                    3,
                    "{name}: the duplicate selected the copy"
                );
                assert!(
                    state.edit.dirty(),
                    "{name}: the source's pending edit survived the duplicate"
                );
                // The copy spawns beside the source's VISIBLE
                // translation — pending when the translation group
                // holds the pending edit, the durable spawn point
                // otherwise (a pending rotation or scale does not
                // move the spawn; the DUPLICATE_SPAWN_OFFSET diagonal
                // rides the translation alone).
                let spawn = if matches!(group, TransformGroup::Translation) {
                    [1.5 + 0.75, 0.0, 0.75]
                } else {
                    [-2.5 + 0.75, 0.0, 0.75]
                };
                assert_eq!(
                    state.service.object_with(3).unwrap().translation,
                    spawn,
                    "{name}: the copy spawned beside the source's visible translation"
                );
            }
            hub.apply(Action::Save);
            assert!(hub.error.is_none(), "{name}: {:?}", hub.error);
            hub.close_project().unwrap();
            assert_eq!(
                p0e2_reopened_triple(&project, 2, group),
                p0e2_pending_triple(group),
                "{name}: object 2 reopens at the pending value — no data loss"
            );
        }
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the audit's DELETE leg, every transform group): a
    /// SURVIVOR's pending edit of EVERY group survives another
    /// object's deletion (the delete retargets the machine without
    /// touching the stash), and the DELETED object's own pending
    /// edit dies with it honestly — the dirty indicator clears
    /// (nothing pending remains), and the reopened document holds
    /// no trace of the removed object.
    #[test]
    fn p0e2_delete_keeps_survivors_pending_and_drops_the_removed_objects_own() {
        let root = scratch_root();
        for (name, group) in [
            ("delete-translation", TransformGroup::Translation),
            ("delete-rotation", TransformGroup::Rotation),
            ("delete-scale", TransformGroup::Scale),
        ] {
            // The survivor: object 2's pending edit outlives object
            // 3's deletion.
            let (project, mut hub) = p0e2_fresh_project(&root, name);
            hub.apply(Action::CreateObject);
            p0e2_enter_pending(&mut hub, group);
            hub.apply(Action::CreateObject);
            hub.apply(Action::DeleteObject);
            assert!(hub.error.is_none(), "{name}: {:?}", hub.error);
            {
                let Screen::Project(state) = &hub.screen else {
                    panic!("the project stays open");
                };
                assert!(
                    state.edit.dirty(),
                    "{name}: the survivor's pending edit outlives the deletion"
                );
            }
            hub.apply(Action::Save);
            assert!(hub.error.is_none(), "{name}: {:?}", hub.error);
            hub.close_project().unwrap();
            assert_eq!(
                p0e2_reopened_triple(&project, 2, group),
                p0e2_pending_triple(group),
                "{name}: the survivor reopens at the pending value"
            );
        }
        // The deleted object's own pending edit dies with it —
        // honestly (nothing pending remains, the dirty indicator
        // clears, and the reopened document holds no object 2).
        let (project, mut hub) = p0e2_fresh_project(&root, "Delete Own");
        hub.apply(Action::CreateObject);
        p0e2_enter_pending(&mut hub, TransformGroup::Translation);
        hub.apply(Action::DeleteObject);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert!(
                !state.edit.dirty(),
                "the removed object's pending edit died with it"
            );
        }
        hub.apply(Action::Save);
        hub.close_project().unwrap();
        let service = crate::app::ProjectService::open(&project).unwrap();
        assert!(
            service.object_with(2).is_none(),
            "the reopened document holds no trace of the removed object"
        );
        service.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the audit's SAME-PARENT NO-OP leg, every transform
    /// group): a pending edit of EVERY group survives the
    /// same-parent no-op set — the identity no-op appends nothing
    /// and touches no working state, so the dirty indicator keeps
    /// telling the truth about the un-flushed edit (at the base tree
    /// the no-op arm refreshed the machine from the durable object
    /// and marked everything saved, clearing the dirty flag over a
    /// still-pending edit).
    #[test]
    fn p0e2_the_same_parent_no_op_preserves_pending_edits() {
        let root = scratch_root();
        for (name, group) in [
            ("no-op-translation", TransformGroup::Translation),
            ("no-op-rotation", TransformGroup::Rotation),
            ("no-op-scale", TransformGroup::Scale),
        ] {
            let (project, mut hub) = p0e2_fresh_project(&root, name);
            hub.apply(Action::CreateObject);
            // Object 2 parents to object 1 first (a real, durable
            // reparent on a clean object), THEN the group's edit goes
            // pending, THEN the same-parent set repeats.
            assert!(matches!(
                hub.project_press(None, None, None, true),
                ProjectPress::BeginEntry
            ));
            hub.text("1");
            hub.commit_inspector_entry();
            assert!(hub.error.is_none(), "{name}: {:?}", hub.error);
            p0e2_enter_pending(&mut hub, group);
            let head_before = p0e2_journal_head(&project);
            assert!(matches!(
                hub.project_press(None, None, None, true),
                ProjectPress::BeginEntry
            ));
            hub.text("1");
            hub.commit_inspector_entry();
            assert!(hub.error.is_none(), "{name}: {:?}", hub.error);
            {
                let Screen::Project(state) = &hub.screen else {
                    panic!("the project stays open");
                };
                assert_eq!(
                    p0e2_journal_head(&project),
                    head_before,
                    "{name}: the same-parent set appended nothing (the identity no-op)"
                );
                assert_eq!(
                    state.transform_values(group),
                    p0e2_pending_triple(group),
                    "{name}: the pending edit survived the no-op set"
                );
                assert!(
                    state.edit.dirty(),
                    "{name}: the dirty indicator stays honest over the still-pending edit"
                );
            }
            hub.apply(Action::Save);
            assert!(hub.error.is_none(), "{name}: {:?}", hub.error);
            hub.close_project().unwrap();
            assert_eq!(
                p0e2_reopened_triple(&project, 2, group),
                p0e2_pending_triple(group),
                "{name}: object 2 reopens at its pending value"
            );
        }
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the audit's UNDO/REDO leg): history steps keep the
    /// pending stash honest — the newest op's undo reverts exactly
    /// the field it recorded IN THE STASH (the other groups' pending
    /// edits survive it), the redo re-applies the recorded value
    /// through the journal (durable, never re-pending), and the
    /// reopened document carries what survived to the save.
    #[test]
    fn p0e2_undo_redo_keep_the_pending_stash_honest() {
        let root = scratch_root();
        let (project, mut hub) = p0e2_fresh_project(&root, "History Stash");
        hub.apply(Action::CreateObject);
        p0e2_enter_pending(&mut hub, TransformGroup::Translation);
        p0e2_enter_pending(&mut hub, TransformGroup::Rotation);
        p0e2_enter_pending(&mut hub, TransformGroup::Scale);
        // Select object 1 — both pending edits stash by stable ID.
        assert!(matches!(
            hub.project_press(None, Some(0), None, false),
            ProjectPress::Hud
        ));
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert!(state.edit.dirty(), "both pending edits stashed");
        }
        // The UNDO pops the SCALE (the newest op): the stash's scale
        // reverts to the recorded before-value while the pending
        // translation and rotation survive it.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open")
            };
            assert!(state.undo(), "the scale's undo applied");
        }
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert!(
                state.edit.dirty(),
                "the pending translation and rotation survived the scale's undo"
            );
        }
        // The next UNDO pops the rotation: the stash's rotation
        // reverts while the pending translation survives.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open")
            };
            assert!(state.undo(), "the rotation's undo applied");
        }
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert!(
                state.edit.dirty(),
                "the pending translation survived the rotation's undo"
            );
        }
        // Re-select object 2: the stash loads — the translation
        // pending, the rotation reverted.
        hub.project_press(None, Some(1), None, false);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.transform_values(TransformGroup::Translation),
                [1.5, 0.0, 0.0],
                "the stash's pending translation loads on reselection"
            );
            assert_eq!(
                state.transform_values(TransformGroup::Rotation),
                [0.0, 0.0, 0.0],
                "the stash's rotation reverted with the undo"
            );
            assert_eq!(
                state.transform_values(TransformGroup::Scale),
                [1.0, 1.0, 1.0],
                "the stash's scale reverted with the undo"
            );
        }
        // The REDO re-applies the rotation then the scale through
        // the journal (durable) — the stash follows, the translation
        // still pending.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open")
            };
            assert!(state.redo(), "the rotation's redo applied");
            assert_eq!(
                state.service.object_with(2).unwrap().rotation,
                [0.75, 0.0, 0.0],
                "the redo re-applied the rotation through the journal (durable)"
            );
            assert!(state.edit.dirty(), "the translation is still pending");
            assert!(state.redo(), "the scale's redo applied");
            assert_eq!(
                state.service.object_with(2).unwrap().scale,
                [2.5, 1.0, 1.0],
                "the redo re-applied the scale through the journal (durable)"
            );
            assert!(state.edit.dirty(), "the translation is still pending");
        }
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.close_project().unwrap();
        assert_eq!(
            p0e2_reopened_triple(&project, 2, TransformGroup::Translation),
            [1.5, 0.0, 0.0],
            "the surviving pending edit reached the reopened document"
        );
        assert_eq!(
            p0e2_reopened_triple(&project, 2, TransformGroup::Rotation),
            [0.75, 0.0, 0.0],
            "the redo'd rotation reached the reopened document"
        );
        assert_eq!(
            p0e2_reopened_triple(&project, 2, TransformGroup::Scale),
            [2.5, 1.0, 1.0],
            "the redo'd scale reached the reopened document"
        );
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (TRS-EXP item 3 — the VISIBLE repair warning): the
    /// editor's undo of a repair surfaces the legacy-state warning
    /// in the screen's refusal slot (the history route
    /// legitimately returned to a recorded zero axis; the value
    /// door still refuses new zeroes — the repair path named).
    #[test]
    fn trsexp_i3_the_editor_warns_on_the_restored_zero_scale() {
        let root = scratch_root();
        let (_project, mut hub) = p0e2_fresh_project(&root, "Repair Warning");
        hub.apply(Action::CreateObject);
        // The legacy zero on the held object through the raw door,
        // then the repair through the numeric door.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            let id = state.edit.held();
            let zero = {
                let mut object = state.service.object_with(id).unwrap().clone();
                object.scale = [0.0, 1.0, 1.0];
                object
            };
            let edited = state.service.document().with_object(zero).unwrap();
            state.service.save_document(&edited).unwrap();
        }
        // Reload the machine's working triple from the legacy
        // durable state (the raw save left the held machine's
        // working scale stale at the pre-zero value — a reselection
        // reloads it, so the repair's op records the TRUE [0, 1, 1]
        // preimage).
        assert!(matches!(
            hub.project_press(None, Some(0), None, false),
            ProjectPress::Hud
        ));
        assert!(matches!(
            hub.project_press(None, Some(1), None, false),
            ProjectPress::Hud
        ));
        assert!(matches!(
            hub.project_press(None, None, Some(TransformGroup::Scale), false),
            ProjectPress::Hud
        ));
        assert!(matches!(
            hub.project_press(Some(0), None, None, false),
            ProjectPress::BeginEntry
        ));
        hub.text("2.5");
        hub.commit_inspector_entry();
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // The undo: the repair's inverse restores the recorded
        // zero axis — the VISIBLE warning surfaces.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            assert!(state.undo(), "the repair's undo applied");
        }
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert!(
                state
                    .refusal
                    .as_deref()
                    .is_some_and(|text| text.contains("restored a recorded zero scale axis")),
                "the editor surfaces the legacy-state warning: {:?}",
                state.refusal
            );
            assert_eq!(
                state.edit.scale(),
                [0.0, 1.0, 1.0],
                "the history route restored the recorded preimage (the working scale \
                 follows)"
            );
        }
        hub.close_project().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the audit's FAILED-SAVE leg, every transform
    /// group): a refused save preserves the pending edits — the
    /// real sqlite commit-failure fault closes the service's write
    /// channel (the uncertain outcome's own protection), the hub's
    /// Save gesture surfaces the typed error, and the pending stash
    /// survives the refusal (the dirty indicator stays honest;
    /// nothing was silently dropped as if saved).
    #[test]
    fn p0e2_a_failed_save_preserves_the_pending_edits() {
        let root = scratch_root();
        for (name, group) in [
            ("failed-translation", TransformGroup::Translation),
            ("failed-rotation", TransformGroup::Rotation),
            ("failed-scale", TransformGroup::Scale),
        ] {
            let (project, mut hub) = p0e2_fresh_project(&root, name);
            hub.apply(Action::CreateObject);
            p0e2_enter_pending(&mut hub, group);
            assert!(matches!(
                hub.project_press(None, Some(0), None, false),
                ProjectPress::Hud
            ));
            {
                let Screen::Project(state) = &hub.screen else {
                    panic!("the project stays open");
                };
                assert!(state.edit.dirty());
            }
            // The real commit-failure fault: the service's next append
            // reports Unknown and closes the channel until reopen (the
            // stale/uncertain write protections' own shape).
            {
                let Screen::Project(state) = &mut hub.screen else {
                    panic!("the project stays open");
                };
                state
                    .service
                    .enter_uncertain_commit_for_test()
                    .expect("the fault armed");
                assert!(state.service.recovery_required());
            }
            hub.apply(Action::Save);
            assert!(
                hub.error.is_some(),
                "{name}: the failed save surfaced its typed error"
            );
            {
                let Screen::Project(state) = &hub.screen else {
                    panic!("the project stays open");
                };
                assert!(
                    state.edit.dirty(),
                    "{name}: the pending edit survived the failed save (never dropped as \
                     if saved)"
                );
                assert!(state.service.recovery_required());
            }
            // Reopen is the correction path the error names: the fault
            // rolled the candidate back, so the durable truth is the
            // pre-save value (the machine's stash dies at close — the
            // dirty warning was the protection).
            hub.close_project().unwrap();
            let service = crate::app::ProjectService::recover_from_interruption(&project).unwrap();
            assert!(!service.recovery_required());
            // The rolled-back durable truth: the pre-edit spawn on
            // every field (the pending edit was never written, and
            // the other groups were never edited).
            assert_eq!(
                service.object_with(2).unwrap().translation,
                [-2.5, 0.0, 0.0],
                "{name}: the commit-failure window rolled the candidate back"
            );
            assert_eq!(service.object_with(2).unwrap().rotation, [0.0, 0.0, 0.0]);
            assert_eq!(service.object_with(2).unwrap().scale, [1.0, 1.0, 1.0]);
            service.close().unwrap();
        }
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (P0-EDITOR-2 finding 4 — the import misattachment,
    /// the Astra probe `editor_probe_import_selected`): the import
    /// attaches the mesh to the SELECTION — object 2 selected, the
    /// mesh lands on object 2 and the composition places it at the
    /// selected object's pose (at the base tree `attach_asset`
    /// hardcoded the document's first object, so the mesh landed on
    /// object 1 while the selected object stayed unmeshed). The
    /// nothing-selected control keeps the M5 law: the fresh
    /// project's import attaches to the first object.
    #[test]
    fn p0e2_g4_the_import_attaches_to_the_selection() {
        let root = scratch_root();
        let (project, mut hub) = p0e2_fresh_project(&root, "Import Target");
        hub.apply(Action::CreateObject);
        assert!(matches!(
            hub.project_press(None, Some(1), None, false),
            ProjectPress::Hud
        ));
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(state.edit.held(), 2);
            assert_eq!(state.outliner.selected(), Some(2));
        }
        import_through_the_hub(&mut hub, &write_triangle(&root, "triangle.glb"));
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            let program = state.composed_program().expect("the import composed");
            assert_eq!(
                program.mesh.vertices.len() - viewport::ROOM_VERTICES,
                3,
                "the fixture's triangle placed"
            );
            assert_eq!(
                state.composition.placed,
                vec![(2, [-2.5, 0.0, 0.0])],
                "the mesh placed at the SELECTED object's own pose"
            );
        }
        assert_creation_round_trip(editor_probe_state(&mut hub), 2);
        hub.close_project().unwrap();
        let service = crate::app::ProjectService::open(&project).unwrap();
        let counts = [1, 2].map(|id| service.object_with(id).unwrap().assets.len());
        service.close().unwrap();
        assert_eq!(
            counts,
            [0, 1],
            "the import targeted the SELECTED object (never the hardcoded first)"
        );

        // The nothing-selected control (the M5 law unchanged): a
        // fresh project's import attaches to the document's first
        // object.
        let (_project, mut hub) = p0e2_fresh_project(&root, "Import Default");
        import_through_the_hub(&mut hub, &write_triangle(&root, "triangle.glb"));
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            let _ = state.composed_program().expect("the import composed");
            assert_eq!(
                state.composition.placed,
                vec![(1, [0.0, 0.0, 0.0])],
                "the nothing-selected import targeted the first object (the D2 view's own)"
            );
        }
        // One identity placed twice consumes two draws. Refuse before
        // persisting anything, from either a cached or cold preview.
        hub.apply(Action::CreateObject);
        hub.project_press(None, Some(1), None, false);
        let state = editor_probe_state(&mut hub);
        assert!(!state.composition.stale);
        let limit = state.composition.placed_vertices.unwrap();
        let saved = state.service.document().encode();
        let mesh = root.join("triangle.glb");
        for cold in [false, true] {
            let state = editor_probe_state(&mut hub);
            state.composition.stale = cold;
            assert!(state.check_duplicate_preview(1, limit).is_err());
            assert!(state.check_duplicate_preview(1, limit + 3).is_ok());
            hub.apply(Action::Import);
            hub.text(mesh.to_str().unwrap());
            hub.confirm_import(limit);
            assert!(
                hub.error
                    .as_deref()
                    .unwrap()
                    .contains("preview geometry limit")
            );
            let state = editor_probe_state(&mut hub);
            assert_eq!(state.service.document().encode(), saved);
            assert_eq!(state.composition.stale, cold);
            hub.apply(Action::CancelImport);
        }
        hub.apply(Action::Import);
        hub.text(mesh.to_str().unwrap());
        hub.confirm_import(limit + 3);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        let state = editor_probe_state(&mut hub);
        assert_eq!(
            state.composed_program().unwrap().mesh.vertices.len(),
            limit + 3
        );
        state.composition.stale = true;
        assert!(state.check_duplicate_preview(1, limit + 5).is_err());
        hub.close_project().unwrap();
        fs::remove_dir_all(&root).unwrap();
    }

    /// WITNESS (P0-EDITOR-2 finding 5 — the invisible dynamic body,
    /// the Astra probe `editor_probe_visible_play_body`): a
    /// multi-object scene's dynamic session body stays VISIBLE —
    /// the meshed first object's placement never suppresses the
    /// BODY's fallback box (at the base tree the box's condition
    /// was the FIRST object's `crate_gizmo`, so an unmeshed second
    /// object playing beside a meshed first rendered nothing at
    /// all: zero world vertices). The body's box renders at the
    /// solver's pose while the meshed object's placement holds at
    /// its own (no static box for it — its mesh renders from the
    /// attached scene).
    #[test]
    fn p0e2_g5_the_dynamic_body_stays_visible_beside_a_meshed_object() {
        let root = scratch_root();
        let (_project, mut hub) = p0e2_fresh_project(&root, "Visible Body");
        import_through_the_hub(&mut hub, &write_triangle(&root, "triangle.glb"));
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            let _ = state.composed_program().expect("the import composed");
            assert_eq!(
                state.composition.placed,
                vec![(1, [0.0, 0.0, 0.0])],
                "the nothing-selected import placed the mesh on the first object"
            );
        }
        hub.apply(Action::CreateObject);
        let pose = {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(state.edit.held(), 2);
            assert!(
                state.service.object_with(2).unwrap().assets.is_empty(),
                "the dynamic body is the unmeshed second object"
            );
            state.current_translation(2).unwrap()
        };
        hub.apply(Action::Play);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            let play = state.play.as_ref().unwrap();
            assert_eq!(
                play.crate_translation(),
                pose,
                "the session derived from the held object's visible pose"
            );
            let mut world = Vec::new();
            push_play_crate(&mut world, state, play);
            assert_eq!(
                world.len(),
                36,
                "the unmeshed dynamic body renders its box (never invisible)"
            );
            assert_eq!(
                world,
                viewport::crate_world_vertices(pose),
                "the body's box renders at the solver's pose — and nothing else \
                 (the meshed object's placement holds, no static box for it)"
            );
        }
        hub.apply(Action::Stop);
        hub.close_project().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (P0-EDITOR-2 PHASE 2 — the owner's item-4 authorized
    /// shape on the INSPECTOR'S numeric door): a zero scale axis
    /// refuses at the Enter gesture — the error line names the
    /// singular rule, the working scale stays untouched (the last
    /// valid value holds, no dirty state), and the nonzero repair
    /// through the same door commits as any scale edit does. The
    /// gesture door already holds at zero (the F landing); the
    /// service's value-op door is the service battery's own
    /// witness.
    #[test]
    fn p0e2_trs_the_inspectors_zero_scale_refuses_typed() {
        let root = scratch_root();
        let (_project, mut hub) = p0e2_fresh_project(&root, "Zero Scale Door");
        hub.apply(Action::CreateObject);
        assert!(matches!(
            hub.project_press(None, None, Some(TransformGroup::Scale), false),
            ProjectPress::Hud
        ));
        assert!(matches!(
            hub.project_press(Some(0), None, None, false),
            ProjectPress::BeginEntry
        ));
        hub.text("0");
        hub.commit_inspector_entry();
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.edit.scale(),
                [1.0, 1.0, 1.0],
                "the refused numeric commit left the working scale untouched"
            );
            assert!(
                !state.edit.dirty(),
                "the refused commit left no dirty state"
            );
        }
        assert!(
            hub.error
                .as_deref()
                .is_some_and(|text| text.contains("cannot be zero")),
            "the hub error line names the rule: {:?}",
            hub.error
        );
        // The repair through the same door commits (the door
        // refuses exactly the zero axis, never the scale itself).
        assert!(matches!(
            hub.project_press(Some(0), None, None, false),
            ProjectPress::BeginEntry
        ));
        hub.text("2.5");
        hub.commit_inspector_entry();
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.edit.scale(),
                [2.5, 1.0, 1.0],
                "the nonzero scale commits as any scale edit does"
            );
            assert!(state.edit.dirty(), "the accepted edit is pending");
        }
        hub.close_project().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (P0-EDITOR-2 stage 2, the pending-poses gap — the
    /// handoff analysis's exact repro): the visible box AND the
    /// ray pick follow the PENDING pose — object 2's Enter-accepted
    /// X = 1.5, stashed by the #295 stable-id law when object 1 is
    /// selected before the save, draws its box centered at 1.5 and
    /// PICKS at 1.5 (the press aimed at the pending pose selects
    /// object 2; the press aimed at the stale durable −2.5 selects
    /// nothing). At the base tree the box spans the durable pose
    /// and the pick follows it (the single-pair substitution seam
    /// never consults the stash — the gizmo and the Play body DO,
    /// so the same object showed two different poses).
    #[test]
    fn p0e2_s2_the_box_and_pick_follow_the_pending_pose() {
        let root = scratch_root();
        let (_project, mut hub) = p0e2_fresh_project(&root, "Pending Pose");
        hub.apply(Action::CreateObject);
        p0e2_enter_pending(&mut hub, TransformGroup::Translation);
        // Select object 1 BEFORE the save — the pending edit stashes.
        assert!(matches!(
            hub.project_press(None, Some(0), None, false),
            ProjectPress::Hud
        ));
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.current_translation(2),
                Some([1.5, 0.0, 0.0]),
                "the pose-resolving seam already serves the pending pose"
            );
            // THE DRAW: the editing frame's world-layer box for
            // object 2 (the run loop's own emitter) centers at the
            // PENDING pose — never the durable −2.5.
            let vertices = viewport::objects_world_vertices(
                state.service.objects(),
                state.edit.held(),
                state.edit.translation(),
                state.edit.pending_poses(),
                state.outliner.selected(),
                &|_| false,
            );
            let box_x = vertices
                .iter()
                .map(|vertex| vertex.pos[0])
                .fold(f32::MIN, f32::max);
            let box_min = vertices
                .iter()
                .map(|vertex| vertex.pos[0])
                .fold(f32::MAX, f32::min);
            assert!(
                box_min >= -0.5 && box_x > 1.5,
                "the drawn boxes live in the pending-posed region (object 1 at the \
                 origin [−0.5, 0.5], object 2 at its pending 1.5 [1.0, 2.0]) — min \
                 {box_min}, max {box_x}"
            );
            assert!(
                !(-3.2..=-1.8).contains(&box_min) || vertices.is_empty(),
                "no box spans the stale durable −2.5 region: min {box_min}"
            );
        }
        // THE PICK: a press aimed at the pending pose selects object
        // 2 (the machine's pick follows the pending pose); a press
        // aimed at the stale durable pose selects NOTHING.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            // The press aims INSIDE object 2's pending box but clear
            // of object 1's own gizmo handles (below the X shaft's
            // height and outside the ring's radius).
            state.step_edit(
                &edit_frame(pointer_pixel([1.5, 0.25, 0.0]), true, false),
                MENU_SIZE,
                MENU_SIZE,
            );
            state.step_edit(
                &edit_frame(pointer_pixel([1.5, 0.25, 0.0]), false, true),
                MENU_SIZE,
                MENU_SIZE,
            );
            assert_eq!(
                state.edit.held(),
                2,
                "the press at the pending pose picked object 2 (the stash reloaded)"
            );
            assert_eq!(
                state.edit.translation(),
                [1.5, 0.0, 0.0],
                "the stash's pending pose reloaded on the reselection"
            );
        }
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            state.step_edit(
                &edit_frame(pointer_pixel([-2.5, 0.5, 0.0]), true, false),
                MENU_SIZE,
                MENU_SIZE,
            );
            state.step_edit(
                &edit_frame(pointer_pixel([-2.5, 0.5, 0.0]), false, true),
                MENU_SIZE,
                MENU_SIZE,
            );
            assert!(
                !state.edit.selected(),
                "the press at the stale durable pose picks NOTHING (object 2 is not \
                 there anymore — the selection displaces)"
            );
        }
        hub.close_project().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (P0-EDITOR-2 stage 2 — the pending-poses coverage
    /// matrix): the ONE-pose-source law across the handoff's list —
    /// ancestor drafts (a child's box under a pending ANCESTOR
    /// composes the pending local), multiple drafts (every stashed
    /// object's box follows its own), the gesture CANCEL (the stash
    /// untouched — the other object's box holds), the FAILED SAVE
    /// (the stash survives — the box stays at the pending pose),
    /// UNDO (the stash's field reverts — the box follows), REOPEN
    /// (the stash dies — the reopened box at the durable pose), and
    /// the PLAY NO-JUMP (the editing frame's box and the playing
    /// frame's box agree — the same pose law, never the visible
    /// jump at Play start the base tree showed).
    #[test]
    fn p0e2_s2_the_pending_pose_covers_the_transition_matrix() {
        let root = scratch_root();
        // ANCESTOR DRAFT: object 2 (a root) holds a pending move;
        // its CHILD's box composes the pending local.
        {
            let (_project, mut hub) = p0e2_fresh_project(&root, "Ancestor Draft");
            hub.apply(Action::CreateObject);
            hub.apply(Action::CreateObject);
            {
                let Screen::Project(state) = &mut hub.screen else {
                    panic!("the project stays open");
                };
                state.service.set_object_parent(3, Some(2)).unwrap();
            }
            // Select the PARENT (row 1 = object 2), pending X = 1.5,
            // then select object 1 — the parent's pending local
            // stashes.
            assert!(matches!(
                hub.project_press(None, Some(1), None, false),
                ProjectPress::Hud
            ));
            p0e2_enter_pending(&mut hub, TransformGroup::Translation);
            assert!(matches!(
                hub.project_press(None, Some(0), None, false),
                ProjectPress::Hud
            ));
            {
                let Screen::Project(state) = &hub.screen else {
                    panic!("the project stays open");
                };
                assert_eq!(
                    state.current_translation(3),
                    Some([4.0, 0.0, -2.5]),
                    "the child's composed pose rides the parent's pending local (the \
                     world-preserving reparent left the child's local at [2.5, 0, -2.5] \
                     under the parent's durable -2.5; the parent's pending 1.5 carries \
                     the composed world to 4.0)"
                );
                let vertices = viewport::objects_world_vertices(
                    state.service.objects(),
                    state.edit.held(),
                    state.edit.translation(),
                    state.edit.pending_poses(),
                    state.outliner.selected(),
                    &|_| false,
                );
                let max_x = vertices
                    .iter()
                    .map(|vertex| vertex.pos[0])
                    .fold(f32::MIN, f32::max);
                assert!(
                    max_x > 3.5,
                    "the child's box follows the parent's pending move (its right edge \
                     at the composed 4.0 + the box half-width, never the durable \
                     parent's composed 0.0): max {max_x}"
                );
            }
            hub.close_project().unwrap();
        }
        // MULTIPLE DRAFTS: two stashed objects — both boxes follow
        // their own pending poses.
        {
            let (_project, mut hub) = p0e2_fresh_project(&root, "Multiple Drafts");
            hub.apply(Action::CreateObject);
            p0e2_enter_pending(&mut hub, TransformGroup::Translation);
            hub.apply(Action::CreateObject);
            p0e2_enter_pending(&mut hub, TransformGroup::Rotation);
            assert!(matches!(
                hub.project_press(None, Some(0), None, false),
                ProjectPress::Hud
            ));
            {
                let Screen::Project(state) = &hub.screen else {
                    panic!("the project stays open");
                };
                assert!(state.edit.pending_translation_of(2).is_some());
                // Object 3's pending is a ROTATION — its translation
                // stays the durable spawn; object 2's pending pose
                // draws at 1.5.
                let vertices = viewport::objects_world_vertices(
                    state.service.objects(),
                    state.edit.held(),
                    state.edit.translation(),
                    state.edit.pending_poses(),
                    state.outliner.selected(),
                    &|_| false,
                );
                let min_x = vertices
                    .iter()
                    .map(|vertex| vertex.pos[0])
                    .fold(f32::MAX, f32::min);
                let max_x = vertices
                    .iter()
                    .map(|vertex| vertex.pos[0])
                    .fold(f32::MIN, f32::max);
                assert!(
                    max_x > 1.0,
                    "object 2's box draws at its pending 1.5: min {min_x}, max {max_x}"
                );
            }
            hub.close_project().unwrap();
        }
        // CANCEL: a gesture cancel on the HELD object leaves the
        // STASHED object's box at its pending pose.
        {
            let (_project, mut hub) = p0e2_fresh_project(&root, "Cancel Draft");
            hub.apply(Action::CreateObject);
            p0e2_enter_pending(&mut hub, TransformGroup::Translation);
            assert!(matches!(
                hub.project_press(None, Some(0), None, false),
                ProjectPress::Hud
            ));
            {
                let Screen::Project(state) = &mut hub.screen else {
                    panic!("the project stays open");
                };
                let press = pointer_pixel([0.0, 0.5, 0.0]);
                state.step_edit(&edit_frame(press, true, false), MENU_SIZE, MENU_SIZE);
                state.step_edit(
                    &edit_frame(pointer_pixel([1.0, 0.5, 0.0]), false, false),
                    MENU_SIZE,
                    MENU_SIZE,
                );
                state.step_edit(&esc_cancel(), MENU_SIZE, MENU_SIZE);
                assert_eq!(
                    state.edit.pending_translation_of(2),
                    Some([1.5, 0.0, 0.0]),
                    "the cancel on the held object left the stash untouched"
                );
            }
            hub.close_project().unwrap();
        }
        // FAILED SAVE + UNDO: the stash survives the refused save;
        // the undo reverts the stash's field and the pose follows.
        {
            let (_project, mut hub) = p0e2_fresh_project(&root, "Failed Save Draft");
            hub.apply(Action::CreateObject);
            p0e2_enter_pending(&mut hub, TransformGroup::Translation);
            p0e2_enter_pending(&mut hub, TransformGroup::Rotation);
            assert!(matches!(
                hub.project_press(None, Some(0), None, false),
                ProjectPress::Hud
            ));
            {
                let Screen::Project(state) = &mut hub.screen else {
                    panic!("the project stays open");
                };
                state
                    .service
                    .enter_uncertain_commit_for_test()
                    .expect("the fault armed");
            }
            hub.apply(Action::Save);
            assert!(hub.error.is_some(), "the failed save surfaced its error");
            {
                let Screen::Project(state) = &hub.screen else {
                    panic!("the project stays open");
                };
                assert_eq!(
                    state.edit.pending_translation_of(2),
                    Some([1.5, 0.0, 0.0]),
                    "the stash survived the failed save"
                );
            }
            hub.close_project().unwrap();
        }
        // REOPEN: the stash dies at close — the reopened document
        // holds the durable pose (the #295 law; the box follows).
        {
            let (project, mut hub) = p0e2_fresh_project(&root, "Reopen Draft");
            hub.apply(Action::CreateObject);
            p0e2_enter_pending(&mut hub, TransformGroup::Translation);
            hub.close_project().unwrap();
            assert_eq!(
                p0e2_reopened_triple(&project, 2, TransformGroup::Translation),
                [-2.5, 0.0, 0.0],
                "the un-flushed pending edit never reached the reopened document"
            );
        }
        // UNDO: the history step reverts the stash's field — the
        // box follows the reverted pose (the #295 audit's undo arm,
        // the box/pick leg).
        {
            let (_project, mut hub) = p0e2_fresh_project(&root, "Undo Draft");
            hub.apply(Action::CreateObject);
            p0e2_enter_pending(&mut hub, TransformGroup::Translation);
            assert!(matches!(
                hub.project_press(None, Some(0), None, false),
                ProjectPress::Hud
            ));
            {
                let Screen::Project(state) = &mut hub.screen else {
                    panic!("the project stays open");
                };
                assert!(state.undo(), "the pending move's undo applied");
            }
            {
                let Screen::Project(state) = &hub.screen else {
                    panic!("the project stays open");
                };
                assert_eq!(
                    state.edit.pending_translation_of(2),
                    None,
                    "the undo reverted the stash's field to the recorded before — and \
                     the entry RETIRED (nothing pending about a value the durable \
                     document already holds, the #295 clean-check law)"
                );
                let vertices = viewport::objects_world_vertices(
                    state.service.objects(),
                    state.edit.held(),
                    state.edit.translation(),
                    state.edit.pending_poses(),
                    state.outliner.selected(),
                    &|_| false,
                );
                let max_x = vertices
                    .iter()
                    .map(|vertex| vertex.pos[0])
                    .fold(f32::MIN, f32::max);
                assert!(
                    max_x < 1.0,
                    "the box follows the reverted pose (object 2's box back at the \
                     durable -2.5, never the undone 1.5): max {max_x}"
                );
            }
            hub.close_project().unwrap();
        }
        // THE PLAY NO-JUMP: the editing frame's box and the playing
        // frame's box agree on the same object's pose (the base
        // tree's editing box at durable vs the Play body at pending
        // — the visible jump).
        {
            let (_project, mut hub) = p0e2_fresh_project(&root, "Play Jump");
            hub.apply(Action::CreateObject);
            p0e2_enter_pending(&mut hub, TransformGroup::Translation);
            assert!(matches!(
                hub.project_press(None, Some(0), None, false),
                ProjectPress::Hud
            ));
            let editing_vertices = {
                let Screen::Project(state) = &hub.screen else {
                    panic!("the project stays open");
                };
                viewport::objects_world_vertices(
                    state.service.objects(),
                    state.edit.held(),
                    state.edit.translation(),
                    state.edit.pending_poses(),
                    state.outliner.selected(),
                    &|_| false,
                )
            };
            hub.apply(Action::Play);
            {
                let Screen::Project(state) = &hub.screen else {
                    panic!("the project stays open");
                };
                let play = state.play.as_ref().unwrap();
                let mut world = Vec::new();
                push_play_crate(&mut world, state, play);
                let editing_x = editing_vertices
                    .iter()
                    .map(|vertex| vertex.pos[0])
                    .fold(f32::MIN, f32::max);
                let play_x = world
                    .iter()
                    .map(|vertex| vertex.pos[0])
                    .fold(f32::MIN, f32::max);
                assert_eq!(
                    editing_x, play_x,
                    "the editing box and the play box agree (the same pose law — no \
                     visible jump at Play start): editing {editing_x}, play {play_x}"
                );
            }
            hub.apply(Action::Stop);
            hub.close_project().unwrap();
        }
        fs::remove_dir_all(root).unwrap();
    }

    fn editor_probe_project() -> (PathBuf, Hub) {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Lab").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        (root, hub)
    }

    fn editor_probe_state(hub: &mut Hub) -> &mut ProjectScreen {
        let Screen::Project(state) = &mut hub.screen else {
            panic!("expected a project");
        };
        state
    }

    fn assert_creation_round_trip(state: &mut ProjectScreen, id: u64) {
        let saved = state.service.document().encode();
        assert!(state.undo());
        assert!(state.service.object_with(id).is_none());
        assert!(state.redo());
        assert_eq!(state.service.document().encode(), saved);
        assert_eq!(state.service.load_document().unwrap().encode(), saved);
    }

    // Check an actual trace-disabled preview against a separately derived
    // saved session. The oracle supplies tick inputs, never raw frame events.
    fn compare_pusher_schedules(service: &ProjectService) {
        use engine_core::MoveIntent;
        const PERIOD: u64 = 16_666_666;
        let start = || service.derive_saved_play_for_object(1).unwrap();
        let mut grouped = start().into_live_preview();
        let mut single = start().into_live_preview();
        // This bounded test twin exposes the intermediate player states
        // without retaining a trace in the interactive preview.
        let mut traced = start();
        let mut scripted = start();
        assert!(!grouped.driver_continuation().record_trace);
        let edge = MoveIntent {
            look: (0.125, -0.0625),
            jump_pressed: true,
            ..Default::default()
        };
        // A focus loss cancels both pending edges before the next tick.
        grouped.frame(Duration::ZERO, edge);
        assert!(grouped.driver_continuation().pending_jump);
        grouped.clear_pending_input();
        assert_eq!(grouped.driver_continuation().pending_look, (0., 0.));
        assert!(!grouped.driver_continuation().pending_jump);

        let mut scratch =
            engine_animation::gltf_skin::SkinEvalScratch::new(engine_animation::HUMANOID_JOINTS);
        let mut pose = |play: &PlaySession| {
            let mut block = engine_animation::rest_pose_block();
            play.pusher
                .as_ref()
                .unwrap()
                .pose(play.readout().tick, &mut scratch, &mut block)
                .unwrap();
            engine_animation::pack_pose_bytes(&block)
        };
        for (batches, held, buffer) in [
            (18, play_forward(), false),
            (
                9,
                MoveIntent {
                    forward: -1,
                    ..Default::default()
                },
                false,
            ),
            (16, play_forward(), false),
            (
                4,
                MoveIntent {
                    strafe: 1,
                    ..Default::default()
                },
                true,
            ),
        ] {
            for batch in 0..batches {
                let pending = buffer && batch == 0;
                if pending {
                    grouped.frame(Duration::ZERO, edge);
                    traced.frame(Duration::ZERO, edge);
                }
                run::advance_play(&mut grouped, Duration::from_nanos(PERIOD * 3), held, None);
                traced.frame(Duration::from_nanos(PERIOD * 3), held);
                for index in 0..3 {
                    let consumed = if pending && index == 0 {
                        MoveIntent {
                            look: edge.look,
                            jump_pressed: true,
                            ..held
                        }
                    } else {
                        held
                    };
                    single.frame(Duration::from_nanos(PERIOD), consumed);
                    assert_eq!(scripted.run_scripted(1, |_| consumed), 1);
                    assert_eq!(single.readout(), scripted.readout());
                    assert_eq!(single.dynamics_state(), scripted.dynamics_state());
                    assert_eq!(pose(&single), pose(&scripted));
                    assert_eq!(
                        single.pusher.as_ref().unwrap().impacts,
                        scripted.pusher.as_ref().unwrap().impacts
                    );
                }
                assert_eq!(traced.fingerprint_hex(), scripted.fingerprint_hex());
                assert_eq!(traced.dynamics_state(), grouped.dynamics_state());
                assert_eq!(grouped.readout(), scripted.readout());
                assert_eq!(grouped.dynamics_state(), scripted.dynamics_state());
                assert_eq!(pose(&grouped), pose(&scripted));
                assert_eq!(
                    grouped.pusher.as_ref().unwrap().impacts,
                    scripted.pusher.as_ref().unwrap().impacts
                );
                assert_eq!(grouped.driver_continuation().pending_look, (0., 0.));
                assert!(!grouped.driver_continuation().pending_jump);
            }
        }
        for session in [&grouped, &single, &scripted, &traced] {
            assert_eq!(session.refused_steps(), (0, 0));
            assert_eq!(session.pusher.as_ref().unwrap().impacts, 2);
        }

        // Ten ticks due, eight allowed. Pausing retains the two owed
        // ticks. An explicit step is additional and zero elapsed time
        // on resume must drain the original debt with the new direction.
        let mut delayed = start();
        let mut reference = start();
        delayed.frame(Duration::ZERO, edge);
        delayed.pause();
        delayed.frame(Duration::from_secs(1), edge);
        assert_eq!(delayed.readout().tick, 0);
        delayed.pause();
        delayed.frame(Duration::from_nanos(PERIOD * 10), play_forward());
        assert_eq!(delayed.readout().tick, 8);
        assert_eq!(delayed.readout().outstanding, 2);
        delayed.pause();
        delayed.request_step();
        delayed.frame(Duration::from_secs(1), edge);
        assert_eq!(delayed.readout().tick, 9);
        assert_eq!(delayed.readout().outstanding, 2);
        delayed.frame(Duration::from_secs(1), edge);
        assert_eq!(delayed.readout().tick, 9);
        delayed.pause();
        let reverse = MoveIntent {
            forward: -1,
            ..Default::default()
        };
        delayed.frame(Duration::ZERO, reverse);
        assert_eq!(
            reference.run_scripted(11, |tick| match tick {
                0..=7 => play_forward(),
                8 => edge,
                _ => reverse,
            }),
            11
        );
        assert_eq!(delayed.readout(), reference.readout());
        assert_eq!(delayed.fingerprint_hex(), reference.fingerprint_hex());
        assert_eq!(delayed.dynamics_state(), reference.dynamics_state());
        assert_eq!(pose(&delayed), pose(&reference));
        assert_eq!(delayed.refused_steps(), (0, 0));
    }

    #[test]
    fn pusher_import_place_play_stop_reopen_and_replay() {
        use engine_animation::gltf_skin::SkinEvalScratch;
        let root = scratch_root();
        let (project, mut hub) = p0e2_fresh_project(&root, "Pusher");
        hub.apply(Action::CreateObject);
        hub.project_press(None, Some(1), None, false);
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sample/pusher.glb");
        let KeyRoute::Action(import) = hub.key_route(Keycode::K, false, false) else {
            panic!()
        };
        hub.apply(import);
        hub.text(file.to_str().unwrap());
        hub.apply(Action::ConfirmImport);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        let state = editor_probe_state(&mut hub);
        assert!(state.service.derive_saved_play_for_object(1).is_err());
        let imported = state.service.document().encode();
        state.step_edit(
            &engine_shell::InputSnapshot::default(),
            MENU_SIZE,
            MENU_SIZE,
        );
        let miss = pointer_pixel([0.0, 2.8, -4.1]);
        state.step_edit(
            &edge_snapshot(vec![edge_press_at(miss), edge_release_at(miss)]),
            MENU_SIZE,
            MENU_SIZE,
        );
        assert_eq!(state.outliner.selected(), None);
        assert_eq!(state.edit.held(), 2);
        hub.apply(Action::AssignCollider);
        assert!(hub.error.is_some());
        assert_eq!(
            editor_probe_state(&mut hub).service.document().encode(),
            imported
        );
        hub.project_press(None, Some(1), None, false);
        for (axis, value) in [(0, "0"), (2, "2.5")] {
            assert!(matches!(
                hub.project_press(Some(axis), None, None, false),
                ProjectPress::BeginEntry
            ));
            hub.text(value);
            hub.commit_inspector_entry();
            assert!(hub.error.is_none(), "{:?}", hub.error);
        }
        hub.apply(Action::Save);
        let KeyRoute::Action(assign) = hub.key_route(Keycode::G, false, false) else {
            panic!()
        };
        hub.apply(assign);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        let state = editor_probe_state(&mut hub);
        assert!(state.service.derive_saved_play_for_object(2).is_err());
        let saved = state.service.document().encode();
        let next = state.service.next_object_id();
        hub.apply(Action::DuplicateObject);
        assert!(hub.error.as_deref().unwrap().contains("only one Pusher"));
        let state = editor_probe_state(&mut hub);
        assert_eq!(state.outliner.selected(), Some(2));
        assert_eq!(state.service.next_object_id(), next);
        assert_eq!(state.service.document().encode(), saved);
        state.composed_program().unwrap();
        let (id, ready) = state.composition.player.unwrap();
        assert_eq!(id, 2);
        let mut scratch = SkinEvalScratch::new(engine_animation::HUMANOID_JOINTS);
        assert!(
            pusher_view::Figure::for_screen(state, &mut scratch)
                .unwrap()
                .is_some()
        );
        hub.project_press(None, Some(0), None, false);
        hub.apply(Action::Play);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        let state = editor_probe_state(&mut hub);
        let play = state.play.as_mut().unwrap();
        assert_eq!(play.readout().player.position, [0., 0., 2.5]);
        assert!(play.third_person());
        for _ in 0..55 {
            play.frame(Duration::from_nanos(16_666_667), play_forward());
        }
        assert_eq!(play.dynamics().tick(), 55);
        assert!(play.crate_translation()[2] < -0.5);
        let actor = play.pusher.as_ref().unwrap();
        assert_eq!(actor.impacts, 1);
        let mut expected = ready;
        actor.pose(55, &mut scratch, &mut expected).unwrap();
        assert_ne!(ready, expected);
        let scripted = state.service.pusher_replay(1).unwrap();
        // Every host must produce this same canonical document and
        // 150-tick trace, including the submitted pose palette.
        assert_eq!(
            hash_object(&saved).to_string(),
            "b7c4facc2afdba1d79aaa6657f5f6353873ae4db0ef30a20fc0e089a355e38c4"
        );
        assert_eq!(
            hash_object(scripted.as_bytes()).to_string(),
            "99b41b0f30bf51e76dc310610d1e8042cb8cdd896cccffb0c5179166a63f91c4"
        );
        assert!(scripted.lines().nth(55).unwrap().contains(&format!(
            "palette={}",
            hash_object(&engine_animation::pack_pose_bytes(&expected))
        )));
        let play = state.play.as_ref().unwrap();
        let mut world = Vec::new();
        push_play_crate(&mut world, state, play);
        assert_eq!(world.len(), 36, "only the moving crate is emitted as a box");
        let figure = pusher_view::Figure::for_screen(state, &mut scratch)
            .unwrap()
            .unwrap();
        let mut frame = play_submission(1., (256, 256), &world, &[], play);
        figure.submit(&mut frame);
        let pop = frame.scene.unwrap().population.unwrap();
        assert_eq!(pop.npc.len(), 1);
        assert_eq!(pop.npc_poses, &[expected]);
        assert_eq!(pop.npc[0].transform.pos, play.presented().position);
        hub.apply(Action::Pause);
        let state = editor_probe_state(&mut hub);
        let play = state.play.as_mut().unwrap();
        play.frame(Duration::from_secs(1), play_forward());
        assert_eq!(play.dynamics().tick(), 55);
        play.request_step();
        play.frame(Duration::ZERO, play_forward());
        assert_eq!(play.dynamics().tick(), 56);
        assert_eq!(play.pusher.as_ref().unwrap().impacts, 1);
        hub.apply(Action::Stop);
        assert_eq!(
            editor_probe_state(&mut hub).service.document().encode(),
            saved
        );
        hub.close_project().unwrap();
        hub.opened_project(ProjectService::open(&project));
        let state = editor_probe_state(&mut hub);
        assert_eq!(state.service.document().encode(), saved);
        assert_eq!(state.service.pusher_replay(1).unwrap(), scripted);
        compare_pusher_schedules(&state.service);
        state.service.move_object(2, [0., 0., 0.]).unwrap();
        assert!(state.service.pusher_replay(1).is_err());
        state.service.move_object(2, [1., 0., 2.5]).unwrap();
        let miss = state.service.pusher_replay(1).unwrap();
        assert_ne!(miss.lines().next(), scripted.lines().next());
        assert!(miss.lines().skip(1).all(|row| row.ends_with("impacts=0")));
        hub.close_project().unwrap();
        // A player created without intervening transforms exercises the
        // creation snapshot and the redo branch after a different import.
        let (_, mut hub) = p0e2_fresh_project(&root, "Player history");
        hub.apply(Action::CreateObject);
        hub.project_press(None, Some(1), None, false);
        hub.apply(Action::ImportPusher);
        hub.text(file.to_str().unwrap());
        hub.apply(Action::ConfirmImport);
        hub.apply(Action::AssignCollider);
        let state = editor_probe_state(&mut hub);
        assert_eq!(state.service.object_with(2).unwrap().assets.len(), 2);
        assert_creation_round_trip(state, 2);
        state.service.derive_saved_play_for_object(1).unwrap();
        assert!(state.undo());
        assert!(state.service.can_redo());
        state
            .service
            .import_pusher(1, &fs::read(file).unwrap())
            .unwrap();
        assert!(!state.service.can_redo());
        hub.close_project().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn explicit_art_box_collides_after_reopen_without_a_second_draw() {
        let root = scratch_root();
        let (project, mut hub) = p0e2_fresh_project(&root, "Static proxy");
        hub.apply(Action::CreateObject);
        hub.project_press(None, Some(1), None, false);
        import_through_the_hub(&mut hub, &write_triangle(&root, "wall.glb"));
        let state = editor_probe_state(&mut hub);
        let before = state.service.derive_saved_play_for_object(1).unwrap();
        let count = before.collision_world().colliders().len();
        assert!(state.service.assign_collider(1).is_err());
        state.service.assign_collider(2).unwrap();
        let saved = state.service.document().encode();
        state.service.assign_collider(2).unwrap();
        assert_eq!(saved, state.service.document().encode());
        hub.close_project().unwrap();
        hub.opened_project(ProjectService::open(&project));
        let state = editor_probe_state(&mut hub);
        assert_eq!(saved, state.service.document().encode());
        state.composed_program().unwrap();
        let play = state.service.derive_saved_play_for_object(1).unwrap();
        assert_eq!(play.collision_world().colliders().len(), count + 1);
        let mut world = Vec::new();
        push_play_crate(&mut world, state, &play);
        assert_eq!(world.len(), 36);
        // The creation entry here came from the reopened journal.
        assert_creation_round_trip(state, 2);
        let assets = state.service.object_with(2).unwrap().assets.clone();
        hub.close_project().unwrap();
        for asset in &assets {
            fs::remove_file(project.join("assets").join(asset.hash.hex())).unwrap();
        }
        hub.opened_project(ProjectService::open(&project));
        hub.project_press(None, Some(1), None, false);
        hub.apply(Action::Import);
        hub.text(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../sample/crate-mesh.glb")
                .to_str()
                .unwrap(),
        );
        hub.apply(Action::ConfirmImport);
        assert!(hub.error.as_deref().unwrap().contains("separate object"));
        hub.apply(Action::CancelImport);
        import_through_the_hub(&mut hub, &root.join("wall.glb"));
        let state = editor_probe_state(&mut hub);
        assert!(state.service.derive_saved_play_for_object(1).is_err());
        hub.apply(Action::AssignCollider);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        let state = editor_probe_state(&mut hub);
        for asset in &assets {
            state.service.verify_asset(asset).unwrap();
        }
        assert_eq!(state.service.document().encode(), saved);
        state.service.derive_saved_play_for_object(1).unwrap();

        // Never overwrite a corrupt store entry, even on explicit repair.
        let collider = assets
            .iter()
            .find(|a| a.kind == AssetKind::Collider)
            .unwrap();
        let path = project.join("assets").join(collider.hash.hex());
        fs::write(&path, b"corrupt").unwrap();
        assert!(state.service.assign_collider(2).is_err());
        assert_eq!(fs::read(path).unwrap(), b"corrupt");
        assert_eq!(state.service.document().encode(), saved);
        hub.close_project().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn review218_repeat() {
        let (root, mut hub) = editor_probe_project();
        hub.project_press(None, Some(0), None, false);
        for pass in 0..2 {
            assert!(matches!(
                hub.project_press(Some(0), None, None, false),
                ProjectPress::BeginEntry
            ));
            hub.text("1.5");
            hub.commit_inspector_entry();
            let dirty = editor_probe_state(&mut hub).edit.dirty();
            hub.apply(Action::Save);
            let state = editor_probe_state(&mut hub);
            println!(
                "pass={pass} dirty before Save={dirty}, after={} working={:?} durable={:?}",
                state.edit.dirty(),
                state.edit.translation(),
                state.service.object_with(1).unwrap().translation
            );
            if pass == 0 {
                assert!(state.undo());
            }
        }
        hub.close_project().unwrap();
        let s = ProjectService::open(&root.join("Lab")).unwrap();
        let x = s.object_with(1).unwrap().translation[0];
        println!("reopened x={x}");
        s.close().unwrap();
        fs::remove_dir_all(root).unwrap();
        assert_eq!(x, 1.5);
    }

    #[test]
    fn review218_repeat_repair() {
        let root = scratch_root();
        let (_project, mut hub) = p0e2_fresh_project(&root, "Repair Warning");
        hub.apply(Action::CreateObject);
        // The legacy zero on the held object through the raw door,
        // then the repair through the numeric door.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            let id = state.edit.held();
            let zero = {
                let mut object = state.service.object_with(id).unwrap().clone();
                object.scale = [0.0, 1.0, 1.0];
                object
            };
            let edited = state.service.document().with_object(zero).unwrap();
            state.service.save_document(&edited).unwrap();
        }
        // Reload the machine's working triple from the legacy
        // durable state (the raw save left the held machine's
        // working scale stale at the pre-zero value — a reselection
        // reloads it, so the repair's op records the TRUE [0, 1, 1]
        // preimage).
        assert!(matches!(
            hub.project_press(None, Some(0), None, false),
            ProjectPress::Hud
        ));
        assert!(matches!(
            hub.project_press(None, Some(1), None, false),
            ProjectPress::Hud
        ));
        assert!(matches!(
            hub.project_press(None, None, Some(TransformGroup::Scale), false),
            ProjectPress::Hud
        ));
        assert!(matches!(
            hub.project_press(Some(0), None, None, false),
            ProjectPress::BeginEntry
        ));
        hub.text("2.5");
        hub.commit_inspector_entry();
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.apply(Action::Save); // The undo: the repair's inverse restores the recorded
        // zero axis — the VISIBLE warning surfaces.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            assert!(state.undo(), "the repair's undo applied");
        }
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert!(
                state
                    .refusal
                    .as_deref()
                    .is_some_and(|text| text.contains("restored a recorded zero scale axis")),
                "the editor surfaces the legacy-state warning: {:?}",
                state.refusal
            );
            assert_eq!(
                state.edit.scale(),
                [0.0, 1.0, 1.0],
                "the history route restored the recorded preimage (the working scale \
                 follows)"
            );
        }
        assert!(matches!(
            hub.project_press(Some(0), None, None, false),
            ProjectPress::BeginEntry
        ));
        hub.text("2.5");
        hub.commit_inspector_entry();
        let dirty = editor_probe_state(&mut hub).edit.dirty();
        hub.apply(Action::Save);
        let state = editor_probe_state(&mut hub);
        let durable = state.service.object_with(state.edit.held()).unwrap().scale;
        println!(
            "repeat repair dirty before={dirty} after={} working={:?} durable={:?}",
            state.edit.dirty(),
            state.edit.scale(),
            durable
        );
        hub.close_project().unwrap();
        fs::remove_dir_all(root).unwrap();
        assert_eq!(durable, [2.5, 1., 1.]);
    }

    /// WITNESS (N1, handoff-21814363 — the baseline-reconciliation
    /// repair's per-group coverage): the release blocker's own
    /// shape for EVERY transform group — enter a value, Save, Undo,
    /// re-enter the SAME value, Save — the repeated edit must
    /// survive to the ACTUAL reopen (at the base the re-entry
    /// compared clean against the STALE pre-undo baseline, the save
    /// gesture's clean-skip flushed nothing, and the durable object
    /// kept the UNDO's write). Ordinary editing, the whole matrix.
    #[test]
    fn e1_repeated_edits_survive_save_undo_reentry_for_every_group() {
        for (group, value, born) in [
            (TransformGroup::Translation, "1.5", [0.0, 0.0, 0.0]),
            (TransformGroup::Rotation, "0.75", [0.0, 0.0, 0.0]),
            (TransformGroup::Scale, "2.5", [1.0, 1.0, 1.0]),
        ] {
            let (root, mut hub) = editor_probe_project();
            hub.project_press(None, Some(0), None, false);
            for pass in 0..2 {
                assert!(matches!(
                    hub.project_press(None, None, Some(group), false),
                    ProjectPress::Hud
                ));
                assert!(matches!(
                    hub.project_press(Some(0), None, None, false),
                    ProjectPress::BeginEntry
                ));
                hub.text(value);
                hub.commit_inspector_entry();
                let dirty = editor_probe_state(&mut hub).edit.dirty();
                assert!(dirty, "pass {pass}: the edit is pending before the save");
                hub.apply(Action::Save);
                let state = editor_probe_state(&mut hub);
                assert!(
                    !state.edit.dirty(),
                    "pass {pass}: the save cleared the dirty flag"
                );
                let durable = match group {
                    TransformGroup::Translation => {
                        state.service.object_with(1).unwrap().translation
                    }
                    TransformGroup::Rotation => state.service.object_with(1).unwrap().rotation,
                    TransformGroup::Scale => state.service.object_with(1).unwrap().scale,
                };
                let working = match group {
                    TransformGroup::Translation => state.edit.translation(),
                    TransformGroup::Rotation => state.edit.rotation(),
                    TransformGroup::Scale => state.edit.scale(),
                };
                assert_eq!(
                    working, durable,
                    "pass {pass}: the working value is durable"
                );
                if pass == 0 {
                    // THE UNDO: the working value reverts AND the
                    // field's saved baseline reconciles to it (the
                    // affected-field repair) — the re-entry that
                    // follows must compare honestly DIRTY.
                    assert!(state.undo(), "pass {pass}: the undo applied");
                    let state = editor_probe_state(&mut hub);
                    let working = match group {
                        TransformGroup::Translation => state.edit.translation(),
                        TransformGroup::Rotation => state.edit.rotation(),
                        TransformGroup::Scale => state.edit.scale(),
                    };
                    assert_eq!(
                        working, born,
                        "pass {pass}: the undo restored the born value"
                    );
                    assert!(
                        !state.edit.dirty(),
                        "pass {pass}: the undo's baseline reconcile left the field clean"
                    );
                }
            }
            // THE ACTUAL REOPEN: the repeated edit survived.
            hub.close_project().unwrap();
            let service = crate::app::ProjectService::open(&root.join("Lab")).unwrap();
            let reopened = match group {
                TransformGroup::Translation => service.object_with(1).unwrap().translation,
                TransformGroup::Rotation => service.object_with(1).unwrap().rotation,
                TransformGroup::Scale => service.object_with(1).unwrap().scale,
            };
            service.close().unwrap();
            fs::remove_dir_all(root).unwrap();
            let expected = match group {
                TransformGroup::Translation => [1.5, 0.0, 0.0],
                TransformGroup::Rotation => [0.75, 0.0, 0.0],
                TransformGroup::Scale => [2.5, 1.0, 1.0],
            };
            assert_eq!(
                reopened, expected,
                "{group:?}: the repeated edit survived the save-undo-reentry cycle"
            );
        }
    }

    /// WITNESS (N1 — the REDO side's own coverage): a redo that
    /// re-applies a saved value reconciles the field's baseline
    /// (without the repair the machine stays falsely DIRTY over a
    /// durable value), and the undo-redo-undo-reenter cycle that
    /// traverses BOTH history directions keeps the repeated edit
    /// surviving to the reopen.
    #[test]
    fn e1_redo_reconciles_the_saved_baseline() {
        let (root, mut hub) = editor_probe_project();
        hub.project_press(None, Some(0), None, false);
        assert!(matches!(
            hub.project_press(Some(0), None, None, false),
            ProjectPress::BeginEntry
        ));
        hub.text("1.5");
        hub.commit_inspector_entry();
        hub.apply(Action::Save);
        let state = editor_probe_state(&mut hub);
        assert!(state.undo(), "the undo applied");
        assert!(state.redo(), "the redo re-applied the edit");
        let state = editor_probe_state(&mut hub);
        assert_eq!(state.edit.translation(), [1.5, 0.0, 0.0]);
        assert_eq!(
            state.service.object_with(1).unwrap().translation,
            [1.5, 0.0, 0.0],
            "the redo's value is durable"
        );
        assert!(
            !state.edit.held_transform_dirty(),
            "the redo's baseline reconcile left the machine honestly clean (a falsely \
             dirty machine over a durable value is the same defect's redo face)"
        );
        // The cycle through BOTH directions: undo again, re-enter,
        // save — the repeated edit must survive.
        assert!(state.undo(), "the second undo applied");
        assert!(matches!(
            hub.project_press(Some(0), None, None, false),
            ProjectPress::BeginEntry
        ));
        hub.text("1.5");
        hub.commit_inspector_entry();
        assert!(
            editor_probe_state(&mut hub).edit.dirty(),
            "the re-entry after the undo-redo-undo cycle is honestly dirty"
        );
        hub.apply(Action::Save);
        let state = editor_probe_state(&mut hub);
        assert_eq!(
            state.service.object_with(1).unwrap().translation,
            [1.5, 0.0, 0.0]
        );
        hub.close_project().unwrap();
        let service = crate::app::ProjectService::open(&root.join("Lab")).unwrap();
        let x = service.object_with(1).unwrap().translation[0];
        service.close().unwrap();
        fs::remove_dir_all(root).unwrap();
        assert_eq!(x, 1.5);
    }

    /// WITNESS (N1 — the affected-fields-only law, multi-selection):
    /// a translation undo's baseline reconcile touches ONLY the
    /// translation field — a PENDING ROTATION draft on the held
    /// object (entered before the translation draft, so the
    /// translation's own op is the one the undo pops) AND a pending
    /// rotation draft stashed on ANOTHER object both survive the
    /// step untouched and flush at the next save. A whole
    /// `mark_saved` at the history absorb would reset the held
    /// object's rotation baseline too — lying clean over the draft
    /// and silently dropping it (the wrong-fix shape this witness's
    /// teeth pin).
    #[test]
    fn e1_history_reconcile_touches_only_the_affected_field() {
        let root = scratch_root();
        let (project, mut hub) = p0e2_fresh_project(&root, "Fields Apart");
        hub.apply(Action::CreateObject);
        // Object 2 (selected, held): a pending ROTATION draft that
        // will STASH when the selection moves.
        p0e2_enter_pending(&mut hub, TransformGroup::Rotation);
        // Select object 1 — object 2's draft stashes by stable id.
        assert!(matches!(
            hub.project_press(None, Some(0), None, false),
            ProjectPress::Hud
        ));
        // Object 1 (selected, held): a pending ROTATION draft first
        // (below the translation draft's op in the stack)…
        assert!(matches!(
            hub.project_press(None, None, Some(TransformGroup::Rotation), false),
            ProjectPress::Hud
        ));
        assert!(matches!(
            hub.project_press(Some(0), None, None, false),
            ProjectPress::BeginEntry
        ));
        hub.text("0.3");
        hub.commit_inspector_entry();
        // …then the pending TRANSLATION draft (the NEWEST op — the
        // one the undo pops).
        assert!(matches!(
            hub.project_press(None, None, Some(TransformGroup::Translation), false),
            ProjectPress::Hud
        ));
        assert!(matches!(
            hub.project_press(Some(0), None, None, false),
            ProjectPress::BeginEntry
        ));
        hub.text("1.5");
        hub.commit_inspector_entry();
        // THE UNDO of object 1's translation draft (its own newest
        // op — a verified no-op step): the absorb reconciles object
        // 1's TRANSLATION baseline ALONE.
        assert!(editor_probe_state(&mut hub).undo());
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert!(
                state.edit.dirty(),
                "the held object's ROTATION draft survived the translation undo's \
                 reconcile (a whole mark_saved would lie clean over it)"
            );
            assert_eq!(state.edit.rotation(), [0.3, 0.0, 0.0]);
            assert_eq!(state.edit.translation(), [0.0, 0.0, 0.0]);
            let (_, rotation, _) = state
                .edit
                .pending_entry(2)
                .expect("object 2's stash entry survived the translation undo");
            assert_eq!(
                rotation,
                [0.75, 0.0, 0.0],
                "the stashed rotation draft survived the translation undo's reconcile \
                 (the affected-fields-only law)"
            );
        }
        // The save flushes BOTH surviving drafts; the reopen carries
        // them (and object 1's translation stays at its born value —
        // the undone draft never flushes).
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.close_project().unwrap();
        assert_eq!(
            p0e2_reopened_triple(&project, 1, TransformGroup::Rotation),
            [0.3, 0.0, 0.0],
            "the held object's surviving rotation draft flushed to the durable document"
        );
        assert_eq!(
            p0e2_reopened_triple(&project, 2, TransformGroup::Rotation),
            [0.75, 0.0, 0.0],
            "the stashed rotation draft flushed to the durable document"
        );
        assert_eq!(
            p0e2_reopened_triple(&project, 1, TransformGroup::Translation),
            [0.0, 0.0, 0.0],
            "the undone translation draft never flushed"
        );
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (N2 at the composition — the uncertain commit DURING
    /// a hub undo): a real commit failure armed on the service's
    /// own writer fires inside the undo of a SAVED scale edit. The
    /// hub never reports the step applied, surfaces the EXPLICIT
    /// recovery state (the uncertainty and the reopen instruction
    /// in the error line), keeps the machine's working values and
    /// pending stash bit-identical (no draft loss — the visible
    /// value stays the last known-good one), retains the history
    /// depth, refuses every further write through the closed
    /// channel, and the reopen reconciles: the head keeps the saved
    /// edit, the recovered tail serves the same op, and the RETRY
    /// applies it.
    ///
    /// (The LIFO order guarantees the machine holds no pending
    /// draft above the faulting op at this moment: the save that
    /// made the op real flushed every pending entry, and any later
    /// draft's own newer op would pop first as a verified no-op —
    /// the rotation draft below is exactly that shape, undone by
    /// its own step before the fault can fire.)
    #[test]
    fn e1_uncertain_commit_during_undo_reports_recovery_and_keeps_the_machine() {
        let (root, mut hub) = editor_probe_project();
        hub.project_press(None, Some(0), None, false);
        // A SAVED scale edit — the op the fault will hit.
        assert!(matches!(
            hub.project_press(None, None, Some(TransformGroup::Scale), false),
            ProjectPress::Hud
        ));
        assert!(matches!(
            hub.project_press(Some(0), None, None, false),
            ProjectPress::BeginEntry
        ));
        hub.text("2.5");
        hub.commit_inspector_entry();
        hub.apply(Action::Save);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(state.service.object_with(1).unwrap().scale, [2.5, 1.0, 1.0]);
            assert_eq!(state.undo_depth(), 1, "the saved edit minted its op");
        }
        // A rotation draft ABOVE it (the newest op): its own undo is
        // a verified no-op that never reaches the writer.
        assert!(matches!(
            hub.project_press(None, None, Some(TransformGroup::Rotation), false),
            ProjectPress::Hud
        ));
        assert!(matches!(
            hub.project_press(Some(0), None, None, false),
            ProjectPress::BeginEntry
        ));
        hub.text("0.4");
        hub.commit_inspector_entry();
        // Arm the REAL commit failure on the service's own writer.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            state
                .service
                .arm_writer_commit_fault_for_test()
                .expect("the fault armed");
        }
        // Undo 1: the rotation draft's own step — a verified no-op
        // (the value was never journaled), no append, no fault.
        assert!(
            editor_probe_state(&mut hub).undo(),
            "the draft's own undo applied (a verified no-op step)"
        );
        // Capture the whole machine state the fault must preserve.
        let before = {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            (
                state.edit.translation(),
                state.edit.rotation(),
                state.edit.scale(),
                state.edit.pending_poses().to_vec(),
                state.undo_depth(),
            )
        };
        // Undo 2: the SAVED scale op — the inverse append hits the
        // armed commit fault. THE EXPLICIT UNCERTAINTY.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            assert!(
                !state.undo(),
                "the uncertain step is never reported applied"
            );
            assert!(
                state
                    .refusal
                    .as_deref()
                    .is_some_and(|text| text.contains("uncertain") && text.contains("Reopen")),
                "the uncertainty and the recovery instruction surface explicitly: {:?}",
                state.refusal
            );
        }
        let after = {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            (
                state.edit.translation(),
                state.edit.rotation(),
                state.edit.scale(),
                state.edit.pending_poses().to_vec(),
                state.undo_depth(),
            )
        };
        assert_eq!(
            before, after,
            "the failed step changed nothing (no draft loss; the visible scale stays \
             the last known-good value)"
        );
        assert_eq!(after.4, 1, "the history depth retained the op");
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            assert!(
                state.service.recovery_required(),
                "the recovery obligation set"
            );
        }
        // STOP WRITES: the closed channel refuses the retry.
        assert!(
            !editor_probe_state(&mut hub).undo(),
            "the retry refuses while recovery is owed"
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert!(
                state
                    .refusal
                    .as_deref()
                    .is_some_and(|text| text.contains("uncertain")),
                "the refusal names the uncertainty: {:?}",
                state.refusal
            );
        }
        // RECONCILE ON REOPEN: the head keeps the saved edit (the
        // uncertain inverse never installed); the recovered tail
        // serves the same op; the RETRY applies it.
        hub.close_project().unwrap();
        let mut recovered = crate::app::ProjectService::open(&root.join("Lab")).unwrap();
        assert!(!recovered.recovery_required());
        assert_eq!(
            recovered.object_with(1).unwrap().scale,
            [2.5, 1.0, 1.0],
            "the journal head kept the saved edit"
        );
        assert_eq!(recovered.undo_depth(), 1, "the tail recovered the op");
        let step = recovered.undo().unwrap();
        assert!(step.applied, "the retried undo applied");
        assert_eq!(recovered.object_with(1).unwrap().scale, [1.0, 1.0, 1.0]);
        recovered.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    /// EXPERIENCE-CONNECT (the HUMAN half of the shared sign
    /// command): the hub's bind form drives `ProjectService::bind_sign`
    /// — the same implementation `--app bind-sign` drives — through
    /// the assignment door. The leg witnesses the full human flow:
    /// B opens the form; the form owns the keyboard (every button
    /// shortcut suspends — an S typed into the field never Saves, a B
    /// never re-opens) and consumes the pointer; malformed and
    /// unregistered identities refuse TYPED with the form live and
    /// nothing committed; a well-formed registered identity binds the
    /// outliner's selection; SAVE + genuine REOPEN name the binding
    /// active by the recovery law (object → instantiated definition →
    /// its single kind-2 reference — read from the reopened project
    /// alone); a SECOND bind through the same keys switches the active
    /// assignment and leaves the prior definition standing. The pixel
    /// twin and the scripted-twin identity ride the street batteries;
    /// this leg holds the human door.
    #[test]
    fn bind_sign_drives_the_shared_command_through_the_human_surface() {
        use crate::app::scene::{AssetKind, AssetRef};

        /// THE RECOVERY LAW (the active-sign cold-start battery's,
        /// mirrored): from the GIVEN project alone, object →
        /// instantiated definition → its single kind-2 reference,
        /// which the object must NOT also carry on its attach set.
        fn active_assignment(
            service: &crate::app::ProjectService,
            object: u64,
        ) -> Option<(u64, AssetRef)> {
            let document = service.document();
            let held = document.objects().iter().find(|held| held.id == object)?;
            let definition = document.definition_with(held.definition?)?;
            let [reference] = definition.assets.as_slice() else {
                return None;
            };
            if reference.kind != AssetKind::CookedTexture {
                return None;
            }
            if held
                .assets
                .iter()
                .any(|recorded| recorded.hash == reference.hash)
            {
                return None;
            }
            Some((definition.id, *reference))
        }

        /// One generated cooked sign identity (distinct seed → distinct
        /// cook → distinct content hash).
        fn sign_cooked(seed: u8) -> engine_renderer::cook::CookedAsset {
            let (width, height) = (17_u32, 9_u32);
            let mut bytes = vec![0_u8; (width * height * 4) as usize];
            for (i, byte) in bytes.iter_mut().enumerate() {
                *byte = seed ^ ((i * 7 + 3) % 251) as u8;
            }
            for alpha in bytes.iter_mut().skip(3).step_by(4) {
                *alpha = 255;
            }
            let source = TextureAsset {
                bytes,
                extent: TextureExtent {
                    width,
                    height,
                    bytes_per_texel: 4,
                },
                role: TextureRole::WorldMaterial,
                cooked: None,
            };
            engine_renderer::cook::cook_asset(
                &source,
                &engine_renderer::cook::SourceIdentity {
                    name: format!("the bind-leg sign {seed}"),
                    license: "generated — no acquired content".to_owned(),
                    source_sha256: engine_core::sha256::digest(&source.bytes),
                },
            )
            .expect("the sign cooks")
        }

        let root = scratch_root();
        let dir = root.join("Bind Market");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(dir.to_str().unwrap());
        hub.apply(Action::Confirm);
        let Screen::Project(state) = &mut hub.screen else {
            panic!("the confirm opened the project");
        };
        let first = state
            .service
            .register_cooked_texture(&sign_cooked(0x11))
            .expect("the first sign registers");
        let second = state
            .service
            .register_cooked_texture(&sign_cooked(0x77))
            .expect("the second sign registers");
        assert_ne!(first.reference, second.reference, "distinct identities");
        let crate_id = state.service.objects()[0].id;

        // THE KEYBOARD DOOR: B (the button table's key) opens the form.
        assert_eq!(
            hub.key_route(Keycode::B, false, false),
            KeyRoute::Action(Action::BindSign)
        );
        hub.apply(Action::BindSign);

        // THE FORM OWNS THE KEYBOARD: the editing routes stay in the
        // draft — a B is a draft character (never a re-open), an S is
        // a draft character (never the Save gesture).
        assert_eq!(hub.key_route(Keycode::B, false, false), KeyRoute::BindEntry);
        assert_eq!(hub.key_route(Keycode::S, false, false), KeyRoute::BindEntry);
        // THE FORM OWNS THE POINTER: the press is consumed — no row
        // selects while the modal is live.
        assert!(matches!(
            hub.project_press(None, Some(0), None, false),
            ProjectPress::Hud
        ));

        // TYPED REFUSALS, form live throughout. Empty Enter refuses
        // with the correction named…
        hub.apply(Action::ConfirmBind);
        let refusal = hub.error.clone().expect("an empty entry refuses");
        assert!(refusal.contains("64-hex"), "{refusal}");
        // …a malformed identity refuses with the shape named…
        hub.text("deadbeef");
        hub.apply(Action::ConfirmBind);
        let refusal = hub.error.clone().expect("a malformed identity refuses");
        assert!(refusal.contains("64 hex"), "{refusal}");
        // …and a WELL-FORMED but UNREGISTERED identity refuses with
        // the store's own recoverable class (the D2A gate at the
        // journal door — the same refusal `--app bind-sign` prints).
        // The replacement is the human's own path: Ctrl+A selects the
        // draft, the next insertion replaces it.
        assert_eq!(hub.key_route(Keycode::A, true, false), KeyRoute::BindEntry);
        hub.text(&"ab".repeat(32));
        hub.apply(Action::ConfirmBind);
        let refusal = hub.error.clone().expect("an unregistered identity refuses");
        assert!(refusal.contains("recoverable missing-asset"), "{refusal}");
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the refusals kept the screen");
            };
            assert!(state.bind.is_some(), "every refusal keeps the form live");
            assert!(
                state.service.document().definitions().is_empty(),
                "the refused binds minted no definition"
            );
            assert_eq!(
                state.service.objects()[0].definition,
                None,
                "the refused binds moved no pointer"
            );
        }
        // Esc cancels — the draft discards (never a surprise bind).
        assert_eq!(
            hub.key_route(Keycode::Escape, false, false),
            KeyRoute::Action(Action::CancelBind)
        );
        hub.apply(Action::CancelBind);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!()
            };
            assert!(state.bind.is_none(), "the cancel ends the form");
        }

        // THE BIND, driven by keys: select the crate's row (the
        // selection IS the target — the import flow's own law), open,
        // type the registered identity, Enter.
        assert!(matches!(
            hub.project_press(None, Some(0), None, false),
            ProjectPress::Hud
        ));
        hub.apply(Action::BindSign);
        hub.text(&first.reference.hash.hex());
        assert_eq!(
            hub.key_route(Keycode::Return, false, false),
            KeyRoute::Action(Action::ConfirmBind)
        );
        hub.apply(Action::ConfirmBind);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!()
            };
            assert!(state.bind.is_none(), "the success ends the form");
        }

        // SAVE + GENUINE REOPEN: the reopened project ALONE names the
        // binding active (the recovery law, no supplied reference).
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.opened_project(ProjectService::open(&dir));
        let Screen::Project(state) = &hub.screen else {
            panic!()
        };
        let (definition_one, active) =
            active_assignment(&state.service, crate_id).expect("the reopen names an active sign");
        assert_eq!(active, first.reference, "the active sign IS the bind");
        state
            .service
            .read_cooked_texture(&active)
            .expect("the store serves the active sign");

        // A no-op and a refused edit preserve the pending redo. A new
        // sign binding must invalidate it after the append succeeds.
        let service = &mut editor_probe_state(&mut hub).service;
        service.move_object(crate_id, [1., 0., 0.]).unwrap();
        assert!(service.undo().unwrap().applied);
        assert_eq!(
            service.bind_sign(crate_id, first.reference).unwrap(),
            definition_one
        );
        assert!(service.bind_sign(u64::MAX, second.reference).is_err());
        assert!(service.can_redo());

        // THE SWITCH through the SAME keys: the second identity becomes
        // the active assignment through the same shared command.
        hub.apply(Action::BindSign);
        hub.text(&second.reference.hash.hex());
        hub.apply(Action::ConfirmBind);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        assert!(!editor_probe_state(&mut hub).service.can_redo());
        hub.apply(Action::Save);
        hub.apply(Action::Close);
        hub.opened_project(ProjectService::open(&dir));
        let Screen::Project(state) = &hub.screen else {
            panic!()
        };
        let (definition_two, active) =
            active_assignment(&state.service, crate_id).expect("the reopen names the switch");
        assert_eq!(active, second.reference, "the active sign IS the switch");
        assert_ne!(definition_two, definition_one, "the instance pointer moved");
        let prior = state
            .service
            .definition_with(definition_one)
            .expect("the superseded definition stands in the document");
        assert_eq!(prior.assets.as_slice(), [first.reference]);
        assert!(
            state
                .service
                .document()
                .objects()
                .iter()
                .all(|held| held.definition != Some(definition_one)),
            "no object instantiates the superseded definition (history, never active)"
        );
        // A cleared or overwritten preset must never win over the visible draft.
        hub.apply(Action::BindSign);
        hub.key_route(Keycode::Down, false, false);
        hub.key_route(Keycode::Backspace, false, false);
        hub.apply(Action::ConfirmBind);
        assert!(hub.error.is_some(), "empty preset draft must refuse");
        let Screen::Project(state) = &hub.screen else {
            panic!()
        };
        assert!(state.bind.as_ref().unwrap().value.is_empty());
        assert_eq!(state.bind_presets.as_ref().unwrap().selected, None);
        assert_eq!(
            state.service.active_sign(crate_id),
            Some((definition_two, second.reference))
        );
        hub.key_route(Keycode::Down, false, false);
        assert!(hub.error.is_none());
        hub.text(&second.reference.hash.hex());
        let Screen::Project(state) = &hub.screen else {
            panic!()
        };
        assert_eq!(state.bind_presets.as_ref().unwrap().selected, None);
        hub.apply(Action::ConfirmBind);
        assert!(hub.error.is_none());
        let Screen::Project(state) = &hub.screen else {
            panic!()
        };
        assert_eq!(
            state.service.active_sign(crate_id),
            Some((definition_two, second.reference))
        );

        // Reusing an existing sign definition is an attachment edit too.
        {
            let service = &mut editor_probe_state(&mut hub).service;
            service.move_object(crate_id, [2., 0., 0.]).unwrap();
            assert!(service.undo().unwrap().applied);
            assert!(service.can_redo());
        }

        // THE PRESET KEYBOARD DOOR: Down/Down/Up selects the first readable
        // definition, Enter confirms it through the same command, and the
        // alternating switch reuses rather than minting a definition.
        hub.apply(Action::BindSign);
        assert_eq!(
            hub.key_route(Keycode::Down, false, false),
            KeyRoute::BindEntry
        );
        assert_eq!(
            hub.key_route(Keycode::Down, false, false),
            KeyRoute::BindEntry
        );
        assert_eq!(
            hub.key_route(Keycode::Up, false, false),
            KeyRoute::BindEntry
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!()
            };
            let presets = state.bind_presets.as_ref().expect("presets are offered");
            assert_eq!(presets.selected, Some(0));
            assert_eq!(
                state.bind.as_ref().unwrap().value,
                first.reference.hash.hex()
            );
        }
        assert_eq!(
            hub.key_route(Keycode::Return, false, false),
            KeyRoute::Action(Action::ConfirmBind)
        );
        hub.apply(Action::ConfirmBind);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        assert!(!editor_probe_state(&mut hub).service.can_redo());
        {
            let Screen::Project(state) = &hub.screen else {
                panic!()
            };
            assert!(state.bind.is_none());
            assert!(state.bind_presets.is_none());
            assert_eq!(
                state.service.active_sign(crate_id),
                Some((definition_one, first.reference))
            );
            assert_eq!(state.service.document().definitions().len(), 2);
        }
        hub.apply(Action::Save);
        hub.apply(Action::Close);
        hub.opened_project(ProjectService::open(&dir));
        let Screen::Project(state) = &hub.screen else {
            panic!()
        };
        assert_eq!(
            state.service.active_sign(crate_id),
            Some((definition_one, first.reference)),
            "the preset selection survives a fresh reopen"
        );
        hub.close_project().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn collision_authoring_selected_shared_mesh_is_refused() {
        let root = scratch_root();
        let mesh_path = write_triangle(&root, "triangle.glb");
        let (_project, mut hub) = p0e2_fresh_project(&root, "Selected Shared Mesh");
        let mesh = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            let registered = state
                .service
                .register_asset(
                    AssetKind::StaticMesh,
                    crate::app::hub::import::admitted_mesh_envelope(&fs::read(&mesh_path).unwrap()),
                )
                .unwrap();
            let mesh = state
                .service
                .create_object("Shared mesh".to_owned(), [2.0, 0.0, 1.0])
                .unwrap();
            let definition = state
                .service
                .create_definition("Shared Mesh".to_owned(), vec![registered.reference])
                .unwrap();
            state
                .service
                .set_object_definition(mesh, Some(definition))
                .unwrap();
            state.composition.stale = true;
            mesh
        };
        hub.project_press(None, Some(1), None, false);
        let before = {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(state.edit.held(), mesh);
            state.service.document().encode()
        };

        hub.apply(Action::Play);

        let (playing, error, after) = {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            (
                state.play.is_some(),
                hub.error.clone().unwrap_or_default(),
                state.service.document().encode(),
            )
        };
        hub.close_project().unwrap();
        fs::remove_dir_all(root).unwrap();

        assert!(
            !playing,
            "a selected render mesh became a Play body: {error}"
        );
        assert!(
            error.contains("StaticMesh") && error.contains(&mesh.to_string()),
            "the refusal names the mesh kind and object id: {error}"
        );
        assert_eq!(after, before, "refusal leaves authored bytes unchanged");
    }

    #[test]
    fn collision_authoring_blocked_spawn_preserves_pending_state() {
        let root = scratch_root();
        let (_project, mut hub) = p0e2_fresh_project(&root, "Blocked Entrance");
        let obstacle = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            state.service.move_object(1, [3.0, 0.0, 0.0]).unwrap();
            state.edit.restore([3.0, 0.0, 0.0]);
            state.edit.mark_saved();
            state
                .service
                .create_object("Entrance obstacle".to_owned(), [2.0, 0.0, 0.0])
                .unwrap()
        };
        let before = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            state
                .edit
                .upsert_pending(obstacle, [0.0, 0.0, 2.5], [0.0; 3], [1.0; 3]);
            (
                state.service.document().encode(),
                state.edit.translation(),
                state.edit.rotation(),
                state.edit.scale(),
                state.edit.pending_poses().to_vec(),
            )
        };

        hub.apply(Action::Play);

        let (playing, error, after) = {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            (
                state.play.is_some(),
                hub.error.clone().unwrap_or_default(),
                (
                    state.service.document().encode(),
                    state.edit.translation(),
                    state.edit.rotation(),
                    state.edit.scale(),
                    state.edit.pending_poses().to_vec(),
                ),
            )
        };
        hub.close_project().unwrap();
        fs::remove_dir_all(root).unwrap();

        assert!(
            !playing,
            "Play started inside the authored obstacle: {error}"
        );
        assert!(
            error.contains("blocked") && error.contains(&obstacle.to_string()),
            "the refusal names the blocked spawn and object id: {error}"
        );
        assert_eq!(
            after, before,
            "refusal preserves every working/pending byte"
        );
    }

    #[test]
    fn collision_authoring_selection_difference_and_stop_preserve_authorship() {
        let root = scratch_root();
        let mesh_path = write_triangle(&root, "triangle.glb");
        let (project, mut hub) = p0e2_fresh_project(&root, "Selection And Stop");
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            let parent = state
                .service
                .create_object("Parent".to_owned(), [2.0, 0.0, 0.0])
                .unwrap();
            let child = state
                .service
                .create_object("Child".to_owned(), [0.0; 3])
                .unwrap();
            state
                .service
                .set_object_parent(child, Some(parent))
                .unwrap();
            state.service.move_object(child, [0.0; 3]).unwrap();

            let registered = state
                .service
                .register_asset(
                    AssetKind::StaticMesh,
                    crate::app::hub::import::admitted_mesh_envelope(&fs::read(&mesh_path).unwrap()),
                )
                .unwrap();
            let mesh = state
                .service
                .create_object("Shared visual".to_owned(), [0.0, 0.0, -2.0])
                .unwrap();
            let definition = state
                .service
                .create_definition("Shared visual mesh".to_owned(), vec![registered.reference])
                .unwrap();
            state
                .service
                .set_object_definition(mesh, Some(definition))
                .unwrap();
            state.composition.stale = true;

            // A committed parent/child edit and an unsaved independent edit
            // coexist with the shared-definition artwork.
            state.edit.restore([0.0, 0.0, 1.0]);
        }
        // Selecting the parent stashes object 1's pending edit and makes the
        // parent the desktop dynamic body; saved derivation still uses object 1.
        hub.project_press(None, Some(1), None, false);
        let (saved, before) = {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(state.edit.held(), 2);
            assert_eq!(state.edit.pending_translation_of(1), Some([0.0, 0.0, 1.0]));
            (
                state.service.derive_saved_play_instance(),
                (
                    state.service.document().encode(),
                    state.edit.translation(),
                    state.edit.rotation(),
                    state.edit.scale(),
                    state.edit.pending_poses().to_vec(),
                    state.outliner.selected(),
                ),
            )
        };

        hub.apply(Action::Play);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            let play = state.play.as_ref().expect("the valid scene plays");
            assert_ne!(
                saved.collision_world().colliders(),
                play.collision_world().colliders(),
                "selection and pending pose deliberately change the derived world"
            );
            assert_eq!(
                saved.collision_world().colliders().last().unwrap().min[0],
                -0.5
            );
            assert_eq!(
                play.collision_world().colliders().last().unwrap().min[0],
                1.5
            );
            // Held parent, stashed crate, composed child. The shared
            // static mesh must never add a fourth box to the world layer.
            measure_play_world(
                state,
                "pending-hierarchy",
                &[[2.0, 0.0, 0.0], [0.0, 0.0, 1.0], [2.0, 0.0, 0.0]],
            );
            let play = state.play.as_mut().unwrap();
            for _ in 0..30 {
                play.frame(
                    Duration::from_millis(16),
                    engine_core::MoveIntent::default(),
                );
            }
        }
        hub.apply(Action::Stop);
        let after = {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert!(state.play.is_none());
            (
                state.service.document().encode(),
                state.edit.translation(),
                state.edit.rotation(),
                state.edit.scale(),
                state.edit.pending_poses().to_vec(),
                state.outliner.selected(),
            )
        };
        // Move the selected parent without saving. Its child must move
        // by the same amount, while the saved query still sees the old room.
        editor_probe_state(&mut hub).edit.restore([3., 0., 0.]);
        hub.apply(Action::Play);
        let preview = {
            let state = editor_probe_state(&mut hub);
            let saved = state.service.derive_saved_play_for_object(2).unwrap();
            assert_eq!(saved.crate_translation(), [2., 0., 0.]);
            let live = state.play.as_ref().unwrap();
            assert_eq!(live.crate_translation(), [3., 0., 0.]);
            let boxes = live.collision_world().colliders();
            // The last two proxies are the child and the moving parent.
            assert_eq!(boxes[boxes.len() - 2].min, [2.5, 0., -0.5]);
            assert_eq!(boxes.last().unwrap().min, [2.5, 0., -0.5]);
            boxes.to_vec()
        };
        hub.apply(Action::Stop);
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.close_project().unwrap();
        hub.opened_project(ProjectService::open(&project));
        let saved = editor_probe_state(&mut hub)
            .service
            .derive_saved_play_for_object(2)
            .unwrap();
        assert_eq!(saved.collision_world().colliders(), preview);
        hub.close_project().unwrap();
        fs::remove_dir_all(root).unwrap();
        assert_eq!(
            after, before,
            "Stop preserves document and complete editor state"
        );
    }

    #[test]
    fn collision_authoring_ca002_pending_scale_is_refused() {
        let root = scratch_root();
        let (_project, mut hub) = p0e2_fresh_project(&root, "Pending Scale");
        let obstacle = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            state.service.move_object(1, [3.0, 0.0, 0.0]).unwrap();
            state.edit.restore([3.0, 0.0, 0.0]);
            state.edit.mark_saved();
            state
                .service
                .create_object("Scaled obstacle".to_owned(), [2.0, 0.0, 0.0])
                .unwrap()
        };
        let before = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            state
                .edit
                .upsert_pending(obstacle, [2.0, 0.0, 0.0], [0.0; 3], [2.0, 1.0, 1.0]);
            (
                state.service.document().encode(),
                state.edit.translation(),
                state.edit.rotation(),
                state.edit.scale(),
                state.edit.pending_poses().to_vec(),
            )
        };

        hub.apply(Action::Play);

        let (playing, error, after) = {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            (
                state.play.is_some(),
                hub.error.clone().unwrap_or_default(),
                (
                    state.service.document().encode(),
                    state.edit.translation(),
                    state.edit.rotation(),
                    state.edit.scale(),
                    state.edit.pending_poses().to_vec(),
                ),
            )
        };
        hub.close_project().unwrap();
        fs::remove_dir_all(root).unwrap();

        assert!(
            !playing,
            "checked Play accepted a pending non-identity scale"
        );
        assert!(
            error.contains("scale") && error.contains(&obstacle.to_string()),
            "the transform refusal names the field and object id: {error}"
        );
        assert_eq!(after, before, "transform refusal preserves pending state");
    }
}
