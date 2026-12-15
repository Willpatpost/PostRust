//! Project preview cache, import size checks and play frame composition.
use super::{
    ProjectScreen,
    composition::{
        MAX_PREVIEW_VERTICES, checked_preview_vertices, composed_scene, expanded_vertices,
        read_placed_mesh,
    },
};
use crate::app::{play::PlaySession, scene::triples_bit_identical, viewport};
use engine_persist::hash::hash_object;
use engine_renderer::{
    DynamicLayers, FrameCamera, FrameSubmission, OutputTarget, SceneFrame, SceneProgram,
    scene::SceneVertex,
};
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
        let references = self.service.asset_references();
        if references.is_empty() {
            self.composition.placed_vertices = None;
            return Some(viewport::room_description().into_program());
        }
        // The M5 single-mesh placement addresses the document's
        // FIRST object (the composition's anchor — the D2
        // compatibility view's own target; the Phase-1 slice-(c)
        // per-object placement generalizes it): its CURRENT
        // translation, the working pose while the machine holds it.
        let translation = self.first_translation();
        match composed_scene(&self.service, references, translation, MAX_PREVIEW_VERTICES) {
            Ok(program) => {
                self.composition.placed_vertices = Some(program.mesh.vertices.len());
                self.composition.at = translation;
                Some(program)
            }
            Err(refusal) => {
                self.refusal = Some(refusal);
                self.composition.placed_vertices = None;
                Some(viewport::room_description().into_program())
            }
        }
    }

    /// M5: whether the crate's world-layer box renders this frame
    /// — the object's screen presence while NO placed composition
    /// holds (the un-replaced crate-mesh path, byte-identical to
    /// the pre-M5 form; or the FALLBACK while a compose refused —
    /// the object stays visible, pickable, and editable), and the
    /// live edit GIZMO while placed and the working translation
    /// moved past the composition (the box is the drag's visible,
    /// pickable target — the pick math tests the crate box
    /// regardless of the rendered mesh — and the mesh re-attaches
    /// at the commit, the same frame this condition closes).
    pub(super) fn crate_gizmo(&self) -> bool {
        match self.composition.placed_vertices {
            None => true,
            // (The bit-exact move law, the #226 seam) A sign-only
            // flip between the placed composition's translation and
            // the first object's current one is a REAL move — the
            // gizmo shows, an `f32 !=` that equated the zeros would
            // hide it.
            Some(_) => !triples_bit_identical(&self.composition.at, &self.first_translation()),
        }
    }

    pub(super) fn check_import_preview(
        &self,
        envelope: &[u8],
        candidate_vertices: usize,
        limit: usize,
    ) -> Result<(), String> {
        let references = self.service.asset_references();
        if references.is_empty() {
            checked_preview_vertices(viewport::ROOM_VERTICES, candidate_vertices, limit)?;
            return Ok(());
        }
        let candidate = hash_object(envelope);
        // Restoring existing content changes no scene references. Validate
        // the individual mesh here and the complete preview at composition.
        if references
            .binary_search_by_key(&candidate, |r| r.hash)
            .is_ok()
        {
            checked_preview_vertices(viewport::ROOM_VERTICES, candidate_vertices, limit)?;
            return Ok(());
        }
        if !self.composition.stale
            && let Some(current) = self.composition.placed_vertices
        {
            checked_preview_vertices(current, candidate_vertices, limit)?;
            return Ok(());
        }
        let mut total =
            checked_preview_vertices(viewport::ROOM_VERTICES, candidate_vertices, limit)?;
        for reference in references {
            let mesh = read_placed_mesh(&self.service, reference)?;
            total = checked_preview_vertices(total, expanded_vertices(&mesh), limit)?;
        }
        Ok(())
    }
}

/// The playing frame's world-layer crate — the run loop's own
/// composition, factored for the headless battery. While no placed
/// composition holds (the M5 fallback condition, the same
/// [`ProjectScreen::crate_gizmo`] law the editing frame uses), the
/// crate's box renders at the SESSION BODY's current translation,
/// not the frozen edit translation: the pushed crate is drawn where
/// the solver put it, exactly the box the player's mirror collides.
/// The retained buffer's own warm-rebuild form (the editing frame's
/// [`viewport::rebuild_crate_world_vertices`] emitter, cleared when
/// the gizmo hides); the caller appends the player proxy after —
/// one warm-capacity world layer per frame.
pub(super) fn push_play_crate(
    world: &mut Vec<SceneVertex>,
    state: &ProjectScreen,
    play: &PlaySession,
) {
    if state.crate_gizmo() {
        viewport::rebuild_crate_world_vertices(world, play.crate_translation());
    } else {
        world.clear();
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
