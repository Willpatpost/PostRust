//! Project preview cache, import size checks and play frame composition.
use super::{
    ProjectScreen,
    composition::{
        MAX_PREVIEW_VERTICES, Placement, checked_preview_vertices, composed_scene,
        expanded_vertices, object_references, read_placed_mesh, static_mesh_references,
    },
};
use crate::app::{
    play::PlaySession,
    scene::{AssetKind, AssetRef, PlayCollisionRole, play_collision_role, triples_bit_identical},
    viewport,
};
use engine_persist::hash::{Hash, hash_object};
use engine_renderer::{
    DynamicLayers, FrameCamera, FrameSubmission, OutputTarget, SceneFrame, SceneProgram,
    scene::SceneVertex,
};
use std::collections::{BTreeMap, btree_map::Entry};
use std::f32::consts::FRAC_PI_3;
impl ProjectScreen {
    /// M5: the composed scene program when the composition is
    /// stale — the reference room MERGED with every static mesh
    /// the scene references, each translated to the object's
    /// current working translation (the crate-mesh replacement:
    /// the imported mesh renders IN PLACE of the crate's
    /// world-layer box, resident in the one attached scene — one
    /// scene per renderer, the m3r reference-room precedent
    /// composed through `Renderer::attach_program`). `None` when
    /// the composition is current (the live attach holds it). The
    /// un-placed form returns the ROOM program (the hub loop
    /// deduplicates it against the live attach — the m3r
    /// once-per-renderer reuse holds, and a project opened after a
    /// placed one correctly re-attaches the room when its
    /// composition differs). A typed refusal — a missing or
    /// corrupt asset file, a source that no longer parses — leaves
    /// the composition unproduced with the refusal in
    /// [`Self::take_refusal`]: the room replaces any formerly attached
    /// scene and the crate-mesh fallback renders,
    /// the project stays usable, and the next staleness (the next
    /// committed edit, the next open) retries — restoring the
    /// asset file heals.
    pub(super) fn composed_program(&mut self) -> Option<SceneProgram> {
        if !self.composition.stale {
            return None;
        }
        self.composition.stale = false;
        self.composition.player = None;
        // The per-object placements (Phase 1, slice c): every
        // mesh-bearing object at its CURRENT pose — its own
        // references plus its instantiated definition's (the
        // shared-art shape), placed at that object's pose (the
        // working pose while the machine holds it — the room the
        // author sees is the room that renders). The first object's
        // mesh still places exactly as the M5 single-mesh form did.
        let mut placements = Vec::new();
        for object in self.service.objects() {
            let assets = object_references(&self.service, object);
            let mut skins = assets.iter().filter(|r| r.kind == AssetKind::SkinnedMesh);
            if let Some(skin) = skins.next() {
                if skins.next().is_some() || self.composition.player.is_some() {
                    self.refusal = Some("Only one Pusher can be displayed.".into());
                } else {
                    match super::pusher_view::ready_pose(&self.service, skin) {
                        Ok(block) => self.composition.player = Some((object.id, block)),
                        Err(e) => self.refusal = Some(e),
                    }
                }
            }
            // Legacy objects can combine static art and a skin. Collision
            // eligibility is independent of the two preview pipelines.
            let references: Vec<_> = static_mesh_references(&assets).copied().collect();
            if references.is_empty() {
                continue;
            }
            let translation = self
                .current_translation(object.id)
                .expect("the iterated object is held");
            placements.push(Placement {
                id: object.id,
                translation,
                references,
            });
        }
        if placements.is_empty() {
            self.composition.placed_vertices = None;
            self.composition.placed.clear();
            return Some(viewport::room_description().into_program());
        }
        match composed_scene(&self.service, &placements, MAX_PREVIEW_VERTICES) {
            Ok(program) => {
                self.composition.placed_vertices = Some(program.mesh.vertices.len());
                self.composition.placed = placements
                    .iter()
                    .map(|placement| (placement.id, placement.translation))
                    .collect();
                Some(program)
            }
            Err(refusal) => {
                self.refusal = Some(refusal);
                self.composition.placed_vertices = None;
                self.composition.placed.clear();
                Some(viewport::room_description().into_program())
            }
        }
    }

    /// M5 + Phase 1 (c): whether an object's world-layer BOX renders
    /// this frame — the mesh-replacement law's FIRST-OBJECT form
    /// (the pinned M5 law): the box renders while no placement holds
    /// for the first object, or its placement moved past its current
    /// pose (the live edit gizmo). The per-object form the editing
    /// and playing frames consult is [`Self::placement_holds`]
    /// (P0-EDITOR-2 finding 5 retired this first-object gate's last
    /// production consumer — the play frame now consults the session
    /// body's own placement — so the seam is the battery's read of
    /// the first-object law alone).
    #[cfg(test)]
    pub(super) fn crate_gizmo(&self) -> bool {
        match self.composition.placed_vertices {
            None => true,
            // (The bit-exact move law, the #226 seam) A sign-only
            // flip between the placed composition's translation and
            // the first object's current one is a REAL move — the
            // gizmo shows, an `f32 !=` that equated the zeros would
            // hide it.
            Some(_) => !self.placement_holds(self.first_object_id(), self.first_translation()),
        }
    }

    /// Whether an object's placed mesh holds at its CURRENT pose —
    /// the per-object box-suppression condition (the editing frame
    /// consults it for every object; `false` for an object with no
    /// placement, whose box always renders — its visible
    /// representation).
    pub(super) fn placement_holds(&self, id: u64, current: [f32; 3]) -> bool {
        self.composition
            .placed
            .iter()
            .any(|(placed, pose)| *placed == id && triples_bit_identical(pose, &current))
    }

    /// An object's CURRENT COMPOSED world pose (Phase 1, slice d, +
    /// P0-EDITOR-2's visible state): the object's local — WORKING
    /// while the machine holds it, STASHED pending while an entry
    /// exists, durable otherwise, the same substitution rule every
    /// ancestor composes under — summed up its parent chain, so the
    /// pose the mesh placement places at is the pose the author
    /// sees. `None` for an id the document does not hold — a stale
    /// machine target.
    pub(super) fn current_translation(&self, id: u64) -> Option<[f32; 3]> {
        crate::app::scene::composed_world_pose(
            self.service.objects(),
            id,
            self.edit.held(),
            self.edit.translation(),
            self.edit.pending_poses(),
        )
    }

    /// An object's effective LOCAL transform for checked Play validation:
    /// held working triple, stashed pending triple, or durable triple. Every
    /// ancestor is visited independently by checked derivation, so no matrix
    /// composition or full-TRS claim is implied.
    pub(super) fn current_transform(&self, id: u64) -> Option<([f32; 3], [f32; 3], [f32; 3])> {
        let object = self.service.object_with(id)?;
        if id == self.edit.held() {
            return Some((
                self.edit.translation(),
                self.edit.rotation(),
                self.edit.scale(),
            ));
        }
        if let Some((translation, rotation, scale)) = self.edit.pending_entry(id) {
            return Some((translation, rotation, scale));
        }
        Some((object.translation, object.rotation, object.scale))
    }

    /// Return the object to attach to, or None for a store-only repair.
    /// Preserve the original static import fallback to the first object.
    pub(super) fn check_import_preview(
        &self,
        envelope: &[u8],
        candidate_vertices: usize,
        limit: usize,
    ) -> Result<Option<u64>, String> {
        let target = match self.outliner.selected() {
            Some(id) => self.service.object_with(id).ok_or("unknown mesh target")?,
            None => self.service.objects().first().ok_or(
                "the empty scene holds no object to reference assets on — create an object first",
            )?,
        };
        let candidate = AssetRef {
            hash: hash_object(envelope),
            kind: AssetKind::StaticMesh,
        };
        let assets = object_references(&self.service, target);
        if assets.contains(&candidate) {
            // No new placement. Other missing files must not prevent repair.
            checked_preview_vertices(viewport::ROOM_VERTICES, candidate_vertices, limit)?;
            return Ok(None);
        }
        if assets
            .iter()
            .any(|r| matches!(r.kind, AssetKind::Collider | AssetKind::SkinnedMesh))
        {
            return Err("Choose a separate object for the static mesh.".into());
        }
        self.check_placement_budget(
            &[candidate],
            Some((candidate.hash, candidate_vertices)),
            limit,
        )?;
        Ok(Some(target.id))
    }

    pub(super) fn check_duplicate_preview(&self, id: u64, limit: usize) -> Result<(), String> {
        let object = self
            .service
            .object_with(id)
            .ok_or("unknown duplicate target")?;
        let assets = object_references(&self.service, object);
        if static_mesh_references(&assets).next().is_none() {
            return Ok(());
        }
        self.check_placement_budget(&assets, None, limit)
    }

    fn check_placement_budget(
        &self,
        additional: &[AssetRef],
        imported: Option<(Hash, usize)>,
        limit: usize,
    ) -> Result<(), String> {
        let cached = self
            .composition
            .placed_vertices
            .filter(|_| !self.composition.stale);
        if let (Some(current), Some((_, vertices))) = (cached, imported) {
            checked_preview_vertices(current, vertices, limit)?;
            return Ok(());
        }
        let mut total = cached.unwrap_or(viewport::ROOM_VERTICES);
        let mut counts = BTreeMap::<Hash, usize>::new();
        if let Some((hash, vertices)) = imported {
            counts.insert(hash, vertices);
        }
        // Charge each placement in composition order, decoding shared
        // content just once. An import already decoded its own source.
        let mut charge = |assets: &[AssetRef]| -> Result<(), String> {
            for reference in static_mesh_references(assets) {
                let count = match counts.entry(reference.hash) {
                    Entry::Occupied(entry) => *entry.get(),
                    Entry::Vacant(entry) => {
                        let mesh = read_placed_mesh(&self.service, reference)?;
                        *entry.insert(expanded_vertices(&mesh))
                    }
                };
                total = checked_preview_vertices(total, count, limit)?;
            }
            Ok(())
        };
        charge(additional)?;
        if cached.is_none() {
            for object in self.service.objects() {
                charge(&object_references(&self.service, object))?;
            }
        }
        Ok(())
    }
}

/// A playing frame's world-layer crate — the run loop's own
/// composition, factored for the headless battery. P0-EDITOR-2
/// (the owner's finding 5 — the invisible dynamic body): the
/// fallback box's condition is the SESSION BODY's own placement —
/// the per-object mesh-replacement law on the object the session
/// derives from (the held id, frozen for the session's life),
/// never the first object's (a meshed FIRST object suppressed the
/// body's box at the base tree, so an unmeshed second object
/// playing beside a meshed first rendered nothing at all). The box
/// renders at the BODY's read — the solver's current translation:
/// a body whose placement holds AT ITS CURRENT POSE is represented
/// by the placed mesh alone (the no-double-draw law); one that
/// moved past its placement (or never had one) renders its box —
/// exactly the box the player's mirror collides. The retained
/// buffer's own warm-rebuild form (the editing frame's
/// [`viewport::rebuild_crate_world_vertices`] emitter, cleared when
/// the gizmo hides); the caller appends the player proxy after —
/// one warm-capacity world layer per frame.
pub(super) fn push_play_crate(
    world: &mut Vec<SceneVertex>,
    state: &ProjectScreen,
    play: &PlaySession,
) {
    world.clear();
    // The dynamic body (the session's derived crate — the held
    // object's visible pose at the session start): the fallback box
    // reads the same seam the player's mirror does, so the rendered
    // crate is exactly the crate the solver and the player collide.
    let body = state.edit.held();
    let body_role = state
        .service
        .object_with(body)
        .and_then(|object| play_collision_role(state.service.document(), object, body).ok());
    // CA-003: classification errors take the legacy fallback rather than
    // suppressing it. Checked start_play refuses those roles before a session
    // exists; legacy direct sessions retain their original emission.
    let render_body = !matches!(
        body_role,
        Some(PlayCollisionRole::StaticBox | PlayCollisionRole::VisualOnly)
    );
    if render_body && !state.placement_holds(body, play.crate_translation()) {
        viewport::rebuild_crate_world_vertices(world, play.crate_translation());
    }
    // Phase 1 (f): every OTHER authored object renders according to
    // the same derived role the checked session uses. Static boxes
    // render at their composed world pose; visual-only artwork never
    // gains a fallback blocker when its placement is absent or stale.
    // Role errors take the legacy fallback (CA-003); checked start_play
    // refuses those roles before a checked session exists.
    let held = state.edit.held();
    let objects = state.service.objects();
    for object in objects {
        if object.id == held {
            continue;
        }
        let role = play_collision_role(state.service.document(), object, held).ok();
        if matches!(
            role,
            Some(
                PlayCollisionRole::DynamicBox
                    | PlayCollisionRole::VisualOnly
                    | PlayCollisionRole::Player
            )
        ) {
            continue;
        }
        let Some(pose) = state.current_translation(object.id) else {
            continue;
        };
        if state.placement_holds(object.id, pose) {
            continue;
        }
        engine_renderer::scene::push_box(
            world,
            pose,
            viewport::CRATE_FOOTPRINT,
            viewport::CRATE_HEIGHT,
            viewport::CRATE_COLOR,
        );
    }
}

/// One playing frame's submission — the M4 play mode's presentation
/// shape: the PRESENTED player camera
/// ([`PlaySession::camera_pose`] — the E9 interpolated read, never
/// the raw tick pose), the projection through the shared Stage-2
/// numeric helpers at the demos' own constants (60° vertical FOV,
/// the 0.1/200 depth range), the world layer (the dynamic crate's
/// fallback box at the session body's current read plus the
/// per-frame third-person proxy), the HUD, and the room's DRY lit
/// scene half — the SAME day-preset light and pass set the editor
/// frame declares, so the attached room renders under play exactly
/// as under editing (the authored room's own bytes; the battery
/// pins the scene halves equal).
pub(super) fn play_submission<'a>(
    aspect: f32,
    extent: (u32, u32),
    world: &'a [SceneVertex],
    hud: &'a [engine_renderer::overlay::OverlayVertex],
    session: &PlaySession,
) -> FrameSubmission<'a> {
    let pose = session.camera_pose();
    let view = crate::math::camera_view(pose.position, pose.yaw, pose.pitch, pose.roll);
    let projection = crate::math::perspective(FRAC_PI_3, aspect, 0.1, 200.0);
    FrameSubmission {
        camera: FrameCamera {
            view_proj: crate::math::mul(&projection, &view),
            eye: pose.position,
        },
        output: OutputTarget {
            window_size: extent,
        },
        layers: DynamicLayers {
            world,
            hud,
            ..Default::default()
        },
        scene: Some(SceneFrame {
            light: viewport::editor_light(),
            shadows: None,
            population: None,
            population_snapshot: None,
            sky: None,
            post: false,
            wet: None,
        }),
    }
}

#[cfg(test)]
mod hub_m1_tests {
    use super::super::{Composition, ProjectScreen};
    use crate::admitted_skin::pusher_skin_source_bytes;
    use crate::app::hub::battery::tests::scratch_root;
    use crate::app::hub::composition::{expanded_vertices, read_placed_mesh};
    use crate::app::{
        AssetKind, ProjectService, edit::EditMachine, gltf, inspector::Inspector,
        outliner::Outliner, play::PlaySession, viewport,
    };
    use std::path::Path;

    const COUNTER_SOURCE: &[u8] =
        include_bytes!("../../../../../examples/night-counter/counter.glb");
    const RAMP_SOURCE: &[u8] =
        include_bytes!("../../../../../examples/blender-loading-ramp/loading-ramp.glb");

    fn static_envelope(source: &[u8]) -> Vec<u8> {
        gltf::import_for_store(source).unwrap().1
    }

    fn preview_screen(project: ProjectService) -> ProjectScreen {
        let born = project.object().clone();
        ProjectScreen {
            service: project,
            edit: EditMachine::new(born.id, born.translation, born.rotation, born.scale),
            refusal: None,
            outliner: Outliner::new(),
            inspector: Inspector::new(),
            play: None,
            preview_shadows: false,
            import: None,
            importing_pusher: false,
            bind: None,
            bind_presets: None,
            composition: Composition {
                player: None,
                placed_vertices: None,
                placed: Vec::new(),
                stale: false,
            },
        }
    }

    fn close_and_remove(project: ProjectService, root: &Path) {
        project.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn import_preview_counts_later_static_meshes_and_visible_control() {
        let root = scratch_root();
        let candidate_envelope = static_envelope(RAMP_SOURCE);
        let candidate_count = expanded_vertices(&gltf::import(RAMP_SOURCE).unwrap());

        let mut hidden_project = ProjectService::create(&root.join("hidden")).unwrap();
        let existing = hidden_project
            .register_asset(AssetKind::StaticMesh, static_envelope(COUNTER_SOURCE))
            .unwrap()
            .reference;
        let existing_count =
            expanded_vertices(&read_placed_mesh(&hidden_project, &existing).unwrap());
        let later = hidden_project
            .create_object("Later static mesh".to_owned(), [0.0; 3])
            .unwrap();
        hidden_project.attach_asset(later, existing).unwrap();
        let limit = viewport::ROOM_VERTICES + existing_count + candidate_count - 1;
        assert_eq!(limit, 5309);
        assert_eq!(limit + 1, 5310);
        let hidden_screen = preview_screen(hidden_project);
        let hidden =
            hidden_screen.check_import_preview(&candidate_envelope, candidate_count, limit);

        let mut visible_project = ProjectService::create(&root.join("visible")).unwrap();
        let existing = visible_project
            .register_asset(AssetKind::StaticMesh, static_envelope(COUNTER_SOURCE))
            .unwrap()
            .reference;
        let first = visible_project.object().id;
        visible_project.attach_asset(first, existing).unwrap();
        let visible_screen = preview_screen(visible_project);
        let visible =
            visible_screen.check_import_preview(&candidate_envelope, candidate_count, limit);

        println!(
            "hidden later static: result={hidden:?}; limit={limit}; required total={}",
            limit + 1
        );
        println!("visible first-object static control: result={visible:?}");
        assert!(
            visible.is_err(),
            "the visible-static control must enforce the limit: {visible:?}"
        );
        assert_eq!(
            visible.unwrap_err(),
            "The scene exceeds the editor preview geometry limit."
        );
        assert!(
            hidden.is_err(),
            "a later object's static mesh must count toward the whole-scene limit: {hidden:?}"
        );
        assert_eq!(
            hidden.unwrap_err(),
            "The scene exceeds the editor preview geometry limit."
        );

        visible_screen.service.close().unwrap();
        close_and_remove(hidden_screen.service, &root);
    }

    #[test]
    fn collision_authoring_visual_mesh_has_no_fallback_blocker() {
        let root = scratch_root();
        let mut project = ProjectService::create(&root.join("visual-only")).unwrap();
        let mesh = project
            .create_object("Visual only".to_owned(), [0.0, 0.0, -2.0])
            .unwrap();
        let reference = project
            .register_asset(AssetKind::StaticMesh, static_envelope(COUNTER_SOURCE))
            .unwrap()
            .reference;
        project.attach_asset(mesh, reference).unwrap();
        let screen = preview_screen(project);
        let play = screen
            .service
            .derive_play_instance_checked([0.0; 3])
            .unwrap();
        assert_eq!(
            play.collision_world().colliders().len(),
            4,
            "three walls and the held mirror; the visual mesh adds no static"
        );

        // No placement holds: a stale or missing mesh must not manufacture a
        // second, non-colliding fallback box beside the held body's own box.
        let mut world = Vec::new();
        super::push_play_crate(&mut world, &screen, &play);
        assert_eq!(world.len(), 36, "only the held dynamic body's box renders");

        drop(play);
        close_and_remove(screen.service, &root);
    }

    fn legacy_screen_with_skin(on_held: bool) -> (std::path::PathBuf, ProjectScreen) {
        let root = scratch_root();
        let mut project = ProjectService::create(&root.join("legacy-session")).unwrap();
        let target = if on_held {
            project.object().id
        } else {
            project
                .create_object("Skinned sibling".to_owned(), [0.0, 0.0, -2.0])
                .unwrap()
        };
        let skin = project
            .register_asset(AssetKind::SkinnedMesh, pusher_skin_source_bytes())
            .unwrap()
            .reference;
        project.attach_asset(target, skin).unwrap();
        let mut screen = preview_screen(project);
        screen.play = Some(PlaySession::start([0.0; 3]));
        (root, screen)
    }

    #[test]
    fn collision_authoring_ca003_legacy_held_role_error_keeps_fallback() {
        let (root, mut screen) = legacy_screen_with_skin(true);
        let play = screen.play.take().unwrap();
        let mut world = Vec::new();
        super::push_play_crate(&mut world, &screen, &play);
        assert_eq!(
            world.len(),
            36,
            "a legacy held-body role error must retain the original fallback box"
        );
        drop(play);
        close_and_remove(screen.service, &root);
    }

    #[test]
    fn collision_authoring_ca003_legacy_sibling_role_error_keeps_fallback() {
        let (root, mut screen) = legacy_screen_with_skin(false);
        let play = screen.play.take().unwrap();
        let mut world = Vec::new();
        super::push_play_crate(&mut world, &screen, &play);
        assert_eq!(
            world.len(),
            72,
            "legacy held and sibling role errors must retain both original fallback boxes"
        );
        drop(play);
        close_and_remove(screen.service, &root);
    }
}
