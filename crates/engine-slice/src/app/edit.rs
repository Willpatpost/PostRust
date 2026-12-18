//! The M2/M3/Phase-2 interactive durable edit: the selection /
//! drag / cancellation / dirty state machine (EDITOR-ROADMAP M2
//! stage C, extended at §8 Phase 2).
//!
//! WHAT THIS MODULE OWNS: the edit machine that turns
//! [`InputSnapshot`] values — the m2b shell input extensions — into
//! scene-edit decisions for the editor's authored objects (the
//! HELD object's WORKING TRANSFORM — the translation, rotation, and
//! scale triples, the Phase-2 working-triple unification; see the
//! machine's own doc for the Phase-1 stable-ID retargeting). Pure
//! CPU: no window, no renderer, no wall clock; the same frame step
//! runs inside the hub's loop and inside the battery below. The
//! camera math it consumes (pointer→ray, ground-plane intersection,
//! the multi-object pick) lives in [`super::viewport`], and the
//! gizmo handle geometry, pick, drag math, and snapping live in
//! [`super::gizmo`] — this module is the DECISION layer.
//!
//! THE GIZMO FORMS (Phase 2, the owner's §8 directive — superseding
//! the M2-era recorded choice of "no speculative 3-axis handle",
//! which held while no transform gesture existed beyond the ground
//! drag): the machine carries ONE gizmo mode (translate, rotate,
//! scale — the W/E/R keys) and ONE frame (world, local — the L key).
//! A press that hits a gizmo HANDLE (see [`super::gizmo`] for the
//! geometry and the pick) begins a CONSTRAINED gesture owned by
//! that handle: an axis shaft drags the translation along its frame
//! axis, a plane slab drags it in its plane, a ring adds the
//! pointer's in-plane angle to the Euler component it names, a
//! scale shaft multiplies the axis's factor by the distance ratio.
//! Every constrained drag derives from the press's ANCHOR each frame
//! (never accumulated — the same pointer path yields bit-identical
//! results) and the configured snap quantizes it
//! ([`super::gizmo::snap_to_step`] — libm-free). The GROUND-PLANE
//! drag remains as the FREE form: pressing the object's own box
//! maps pointer motion to a world XZ delta exactly as M2 authored
//! it (unconstrained and unsnapped by design — the free form).
//! THE MAPPING IS NOT BOUNDED to the room footprint — the save path
//! ([`super::ProjectService`]) validates finiteness and nothing
//! else; the one guard the machine keeps is that the authored
//! transform stays FINITE (an unclamped pointer can overflow the
//! pinhole arithmetic; a non-finite drag result holds the last
//! finite transform rather than authoring state no store could
//! hold). A drag whose ray degenerates (parallel to its constraint,
//! past the horizon, at the pivot) HOLDS the working transform —
//! the gesture stays live and resumes when the pointer recovers.
//! A scale gesture never crosses zero: the ratio refuses non-positive
//! factors (the inspector's numeric fields remain the negative-scale
//! door; the deferred negative-scale SEMANTICS are the standing TRS
//! escalation's subject, never silently implemented here).
//!
//! THE M2B CONSUMPTION (the never-fight contract): the machine
//! mints the viewport's [`FocusOwner`] identity and emits
//! [`InteractionDrive::Begin`]/[`InteractionDrive::End`] for the
//! hub to drive through `ShellApp`'s passthroughs — the shell
//! arbitrates the ONE pending interaction, so a gizmo drag and a
//! text field never fight. The DRAG begins only when the viewport
//! owns focus (a fresh project screen re-asserts ownership each
//! frame, so the latency is one frame); the CANCEL edge
//! (`InputSnapshot::cancelled` — a fresh Esc press, focus loss,
//! minimization, or a displacing ownership transfer) returns the
//! held object to the EXACT pre-gesture transform bits (all three
//! triples) and leaves NO dirty flag, and a fresh drag can begin
//! immediately after (m2b's clean-cancel contract).
//!
//! THE M3 EXTENSIONS (EDITOR-ROADMAP M3): the dirty flag now
//! DERIVES from the working transform against the last-saved one
//! (all three triples — the Phase-2 unification; undo/redo can
//! restore the saved state, and the flag must never lie about
//! unsaved changes); a committed gesture reports its (before,
//! after) pair through [`EditOutcome::commits`] so the hub mints
//! the ONE undo entry per completed gesture — the pair's KIND rides
//! the gesture (a translation gesture mints a Move pair, a rotation
//! gesture a Rotate pair, a scale gesture a Scale pair — the
//! Reparent record's own shape, exact bits both directions), and
//! the pair NAMES ITS OBJECT (the held id the gesture began on); a
//! cancelled gesture reports none (the op-stack rides the commit,
//! never the cancel); the outliner's row click retargets the
//! machine to the row's object ([`EditMachine::select_object`],
//! the sync ruling — selecting in either place selects in both, and
//! the selected object becomes the working-transform surface); and
//! undo/redo/numeric commits write the working triples through
//! [`EditMachine::restore`]/[`EditMachine::restore_rotation`]/[`EditMachine::restore_scale`],
//! refusing while a drag is in flight ([`EditMachine::drag_in_flight`])
//! — the interaction in progress owns the working state. The
//! pointer half of the never-fight contract lives in the hub's
//! loop: a press over an interactive HUD surface (button, outliner
//! row, inspector field or panel) is consumed by the HUD and
//! dropped from the machine's view of the frame's snapshot; the
//! summary band stays non-interactive so the crate behind it
//! remains directly draggable (the m2c form); releases are never
//! suppressed — a drag's button-up commits wherever the pointer is.
//! The ordered [`InputEdge`] stream carries the press/motion/release
//! sequence (and its cancellation position) exactly as SDL delivered
//! it, so a gesture's outcome does not depend on how polls
//! partition it.
//!
//! THE DIRTY FLAG is authored state, never time: it compares the
//! working transform against the transform at the last save
//! ([`EditMachine::mark_saved`]). A committed gesture or numeric
//! edit that lands off the saved value sets it; the hub's save
//! clears it; a cancelled gesture never leaves the saved value (the
//! cancel restores the exact pre-gesture bits); and an undo or redo
//! that returns the working transform to the saved one clears it —
//! a reopened project starts clean. Every one of these "did the
//! value change" decisions — the dirty flag, the frame's
//! `transform_moved`, and the commit condition that gates the undo
//! entry — is BIT-EXACT ([`triples_bit_identical`], the save paths'
//! own law): `f32 ==` equates −0.0 and +0.0, but the wire writes
//! `to_bits()`, so a signed-zero flip is a real edit (the save
//! bytes differ) and must read as moved/dirty — never an equality a
//! stale save or a missing undo entry could hide behind.
//!
//! THE PENDING STASH (P0-EDITOR-2 — the owner's protect-authored-
//! work-first directive, cases A/B): the machine preserves pending
//! working transforms BY STABLE ID across selection changes — every
//! retarget away from a dirty held object stashes its three
//! triples, and a selection returning to a stashed object reloads
//! them over the durable baseline (the dirty flag stays honest:
//! held-dirty OR any stashed entry). SELECTION ALONE NEVER WRITES
//! TO DISK: the stash lives in the machine alone, and the hub's
//! save gesture accounts for ALL pending edits (every stashed entry
//! plus the held object's working transform, one whole-transform
//! revision per object in stable-id order). A removed object's
//! entry dies with it ([`EditMachine::forget_object`]); a history
//! step that names a stashed object reverts exactly the field its
//! op recorded in the stash (the hub's absorb drives the field
//! update, and an entry that no longer differs from the durable
//! document retires). The reparent recomputes against the VISIBLE
//! state (the stashed locals compose into the world-preservation
//! arithmetic), so an Enter-accepted edit survives a reparenting
//! selection change with its world pose intact.

#[cfg(test)]
use engine_shell::InputSnapshot;
use engine_shell::{FocusOwner, InputEdge, MouseButton};

use super::gizmo::{self, GizmoFrame, GizmoMode, HandleId, SnapConfig};
use super::scene::{SceneObject, triples_bit_identical};
use super::viewport;

/// The viewport's focus-ownership identity — the m2b witness pair's
/// viewport constant, minted here for production (the shell never
/// reads the id back; no other consumer mints 1).
pub(super) const VIEWPORT: FocusOwner = FocusOwner::new(1);

/// The GROUNDED machine's held sentinel (no object): above every
/// id the watermark can mint (the checked-add overflow refusal
/// bounds the watermark below `u64::MAX`), so it names no target
/// any document can hold.
const HELD_NONE: u64 = u64::MAX;

/// The shell's pending-interaction transition for an editor edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum InteractionDrive {
    /// A drag began: the viewport claims the pending interaction
    /// (`ShellApp::begin_interaction`).
    Begin,
    /// The drag committed at button-up: the pending interaction
    /// ends with no cancel edge (`ShellApp::end_interaction`).
    End,
}

/// One frame's decisions: the ordered interaction drives, whether
/// the working transform moved (the hub rebuilds the world layer
/// and the view when it did — any of the three triples), and — M3
/// — the ops the COMMITTED gestures mint: each completed gesture's
/// typed (before, after) pair, in event order. A cancelled gesture
/// creates NO undo entry (the owner's M3 ruling — the op-stack
/// rides the commit, never the cancel).
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct EditOutcome {
    /// The shell interaction transitions this frame, in order. A
    /// frame can contain several (press/release/press), so the hub
    /// replays them in order rather than collapsing to one.
    pub drives: Vec<InteractionDrive>,
    pub transform_moved: bool,
    /// Every completed gesture's typed (before, after) pair, in
    /// order — one undo entry per completed gesture that MOVED,
    /// even when several complete inside one poll. A press/release
    /// with no motion records none (a click is not an edit).
    pub commits: Vec<EditCommit>,
}

/// One completed gesture's reversible pair — the op the hub mints
/// through the service's record seams (the Reparent record's own
/// shape: exact bits both directions, never recomputed). The KIND
/// rides the gesture: a translation gesture (the free ground drag,
/// an axis shaft, a plane slab) mints a Move pair; a ring gesture
/// mints a Rotate pair; a scale shaft mints a Scale pair. The pair
/// carries its OBJECT — the id the gesture's drag began on (a
/// retarget cannot change the held id mid-drag, so the id at the
/// release is the id at the press): the hub records against it, so
/// a same-poll release-then-retarget frames the record against the
/// object that gestured, never the newly selected one (P0-EDITOR-2,
/// the data-loss audit's own class).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum EditCommit {
    Move {
        object: u64,
        before: [f32; 3],
        after: [f32; 3],
    },
    Rotate {
        object: u64,
        before: [f32; 3],
        after: [f32; 3],
    },
    Scale {
        object: u64,
        before: [f32; 3],
        after: [f32; 3],
    },
}

/// One object's PENDING working transform (P0-EDITOR-2, the owner's
/// A/B law): the working triples a selection change STASHED by
/// stable id — an entry exists only while it differs from the
/// durable baseline the selection loaded, dies at the save gesture
/// that flushes it (or the history step that reverts it), and never
/// reaches the disk by selection alone. The entry is the machine's
/// whole-triple form: the save flush writes translation, rotation,
/// and scale together as ONE revision, exactly the held object's
/// own save gesture.
/// One stashed pending entry's whole-triple shape: the save
/// gesture's flush set's element AND the pose-substitution unit the
/// viewport's draw/pick seams consume (P0-EDITOR-2 stage 2 — the
/// one-pose-source law: every visible-pose reader addresses the
/// same (id, translation) halves).
pub(super) type PendingEntry = (u64, [f32; 3], [f32; 3], [f32; 3]);

/// One drag in flight — the FREE ground-plane form or one of the
/// gizmo's CONSTRAINED forms. Everything the gesture needs derives
/// from values FROZEN at the press (the pre-gesture transform bits,
/// the frame basis, the pivot, the anchor): the motion re-derives
/// the working transform from the anchor every frame (never
/// accumulated), so the same pointer path yields bit-identical
/// results and a cancel restores the exact pre-gesture bits on
/// every triple.
#[derive(Clone)]
struct Drag {
    /// The transform a cancel must restore bit-exactly (all three
    /// triples — the exact-cancellation law's per-gesture form).
    pre_translation: [f32; 3],
    pre_rotation: [f32; 3],
    pre_scale: [f32; 3],
    /// The gesture's form (the handle named at the press, or the
    /// free ground drag the object's own box began).
    kind: DragKind,
    /// The gizmo frame basis frozen at the press (a rotation
    /// gesture rotates the working transform — the frame it drags
    /// in must not move under it mid-gesture).
    basis: [[f32; 3]; 3],
    /// The gizmo pivot frozen at the press (the composed world
    /// pose's box-form center at the gesture's start).
    pivot: [f32; 3],
    /// The press-derived anchor (the ground point, the axis
    /// coordinate, the plane point, the ring angle, or the scale
    /// ratio's denominator).
    anchor: Anchor,
}

/// A drag's form.
#[derive(Clone, Copy, PartialEq)]
enum DragKind {
    /// The M2 free form: the ground-plane drag the object's own box
    /// begins (unconstrained, unsnapped by design).
    Free,
    /// A translation shaft along the frame axis.
    Axis(usize),
    /// A translation plane slab normal to the frame axis (it drags
    /// the other two).
    Plane(usize),
    /// A rotation ring around the frame axis (it drags that Euler
    /// component).
    Ring(usize),
    /// A scale shaft along the frame axis.
    ScaleAxis(usize),
}

/// A drag's press-derived anchor.
#[derive(Clone, Copy)]
enum Anchor {
    /// The walking-surface point under the press (the free form).
    Ground([f32; 3]),
    /// The pointer ray's coordinate along the constraint axis at
    /// the press.
    AxisT(f32),
    /// The pointer ray's meeting with the constraint plane at the
    /// press.
    PlanePoint([f32; 3]),
    /// The pointer ray's in-plane angle at the press.
    Angle(f32),
    /// The pointer ray's coordinate along the scale axis at the
    /// press (the ratio's denominator).
    ScaleT(f32),
}

/// The selection / drag / cancellation / dirty state machine for
/// the editor's authored objects. Created at project open from the
/// document's first object (the D2 compatibility view's own
/// target); consumed once per frame with the polled
/// [`InputSnapshot`], the window's pixel/logical extents, and the
/// document's object collection (the pick surface — read-only
/// authored data, the decision layer's own law).
///
/// HELD (Phase 1, slice a — the stable-ID unification): the
/// machine holds the WORKING translation of ONE object at a time,
/// its `held` id. Every selection writer — the outliner's row
/// press, the viewport's pick — RETARGETS the machine to the
/// selected object (the working translation loads from the
/// object's durable value, clean: nothing is selected-and-dirty
/// the author did not just edit). The machine's press picks
/// through [`viewport::pick_object`] over the whole collection
/// (the nearest box wins), so the drag — the M3 gizmo — lifts to
/// ANY authored object, exactly as the M3 flow always served the
/// first one: one working-translation surface, one dirty law, one
/// save gesture, whichever object is selected. A drag in flight
/// owns the working translation (the never-fight contract): a
/// selection edge that names a DIFFERENT object mid-drag writes
/// the outliner slot alone and the retarget waits for the next
/// edge (the documented divergence — the gesture completes on the
/// object it started).
/// THE WORKING TRIPLE (Phase 2 — the M3 working-edit flow unified
/// over all three inspector groups): the machine holds the held
/// object's rotation and scale beside its translation, loaded from
/// the durable value at every retarget; the gizmo's rotation and
/// scale gestures and the inspector's numeric rotation/scale
/// commits on the HELD object write them as working state (the
/// gesture's op mints at completion; the SAVE gesture persists all
/// three triples as one revision — exactly the flow translation
/// always had). Numeric commits on a selection the machine does
/// not hold route through the service's durable value ops (there
/// is no working state to hold for that object) — the hub's own
/// documented split.
#[derive(Clone)]
pub(super) struct EditMachine {
    held: u64,
    translation: [f32; 3],
    rotation: [f32; 3],
    scale: [f32; 3],
    /// The transform at the last save (M3): the dirty flag derives
    /// from working-vs-saved across ALL THREE triples — an undo or
    /// redo that returns the working transform to the saved one
    /// honestly clears it, and a committed edit that lands back on
    /// the saved value honestly never sets it (see the module doc's
    /// M3 paragraph).
    saved_translation: [f32; 3],
    saved_rotation: [f32; 3],
    saved_scale: [f32; 3],
    selected: bool,
    /// The gizmo mode and frame (the W/E/R and L keys' state — the
    /// hub writes them through the setters; a drag freezes its own
    /// basis at the press, so a mid-gesture mode or frame change
    /// cannot corrupt the in-flight gesture's math).
    gizmo_mode: GizmoMode,
    gizmo_frame: GizmoFrame,
    /// The snap configuration in effect (the hub syncs it from the
    /// persisted preferences and the momentary Shift toggle).
    snap: SnapConfig,
    drag: Option<Drag>,
    /// The PENDING working transforms of the objects the machine
    /// does NOT hold (P0-EDITOR-2, the owner's A/B law): stashed by
    /// stable id at every retarget away from a dirty held object,
    /// reloaded when the selection returns, flushed by the save
    /// gesture (every entry, stable-id order — the save accounts for
    /// ALL pending edits), reverted field-by-field by the history
    /// steps that name them, and never written by selection alone.
    /// An entry exists only while it differs from the durable
    /// baseline its selection loaded; the held object's own working
    /// state lives in the machine's fields (an invariant: the stash
    /// never holds the held id — `retarget` consumes the incoming
    /// entry into the fields and stashes the outgoing fields).
    pending: Vec<PendingEntry>,
    /// Whether a FocusLost marker has been replayed in the current
    /// frame/probe. Presses after it use the hub's post-poll owner
    /// (the partition-independent answer for a press after a reset).
    focus_reset_seen: bool,
    /// The VIEW camera the pick casts through (NAV-3): the run
    /// loop's router pushes the navigation camera here AT EACH
    /// EVENT'S POSITION, so the pick follows the navigated pose
    /// exactly as rendering does — event-ordered, exactly the
    /// camera the frame the author saw at that gesture. Born at the
    /// layout camera (bit-identical to the fixed camera this
    /// machine always picked through), so an un-navigated press
    /// behaves exactly as before.
    camera: crate::app::nav::NavCamera,
    /// Whether a pointer NAVIGATION gesture owns the pointer (NAV-3):
    /// while an orbit/pan is live, a left press refuses exactly as a
    /// press during a drag does — the gesture in progress owns the
    /// pointer until its release or a focus-loss cancel (the
    /// never-fight contract's navigation half, pushed by the router
    /// beside the camera).
    nav_pointer: bool,
}

impl EditMachine {
    /// The editor state for a freshly opened project: the working
    /// transform IS the durable one — clean, nothing selected, no
    /// drag in flight. `id` is the document's first object (the D2
    /// compatibility view's target; the machine retargets from
    /// there as the author selects), carrying its durable rotation
    /// and scale beside its translation.
    pub(super) fn new(id: u64, translation: [f32; 3], rotation: [f32; 3], scale: [f32; 3]) -> Self {
        Self {
            held: id,
            translation,
            rotation,
            scale,
            saved_translation: translation,
            saved_rotation: rotation,
            saved_scale: scale,
            selected: false,
            gizmo_mode: GizmoMode::Translate,
            gizmo_frame: GizmoFrame::World,
            snap: SnapConfig {
                translation: 0.0,
                rotation_degrees: 0.0,
                scale: 0.0,
                invert: false,
            },
            drag: None,
            pending: Vec::new(),
            focus_reset_seen: false,
            camera: crate::app::nav::NavCamera::default(),
            nav_pointer: false,
        }
    }

    /// The VIEW camera the pick casts through (NAV-3): the router
    /// pushes the navigation camera — and whether a pointer
    /// navigation gesture owns the pointer — at each event's
    /// position, before the event routes into the machine. The born
    /// default is the layout camera, so a machine the router never
    /// reaches (the battery's direct frames) picks exactly as it
    /// always did.
    pub(super) fn set_view_camera(
        &mut self,
        camera: crate::app::nav::NavCamera,
        nav_pointer: bool,
    ) {
        self.camera = camera;
        self.nav_pointer = nav_pointer;
    }

    /// The object whose working transform the machine holds —
    /// the gestures' target and the save gesture's id (the stable-ID
    /// unification's machine half).
    pub(super) fn held(&self) -> u64 {
        self.held
    }

    /// GROUNDS the machine (the delete-to-empty honesty, the pr283
    /// review's MEDIUM-2): no object is held — the sentinel names
    /// no removable target (the watermark law keeps every real id
    /// below `u64::MAX`; the mint's checked add refuses there), so
    /// the grounded machine picks nothing, renders nothing, drags
    /// nothing, and the save/play gestures take the
    /// empty-scene-explicit refusals. The next selection edge (a
    /// create, a row press, a pick) re-arms it. The emptied
    /// document holds no object any stash entry could name, so the
    /// pending stash clears with it (the delete gesture's own
    /// forget retired the removed object's entry first).
    pub(super) fn ground(&mut self) {
        self.held = HELD_NONE;
        self.translation = [0.0; 3];
        self.rotation = [0.0; 3];
        self.scale = [1.0; 3];
        self.saved_translation = [0.0; 3];
        self.saved_rotation = [0.0; 3];
        self.saved_scale = [1.0; 3];
        self.selected = false;
        self.drag = None;
        self.pending.clear();
    }

    /// Whether the machine is GROUNDED (no object held — the
    /// emptied document's honest state).
    pub(super) fn grounded(&self) -> bool {
        self.held == HELD_NONE
    }

    /// Retargets the machine to `id` at its durable translation,
    /// clean and unselected — the shared body of every selection
    /// edge that names an object the machine does not hold (the
    /// row press and the viewport pick select through it; the
    /// delete gesture retargets the machine off a removed object
    /// through it). A drag in flight owns the working translation,
    /// so the retarget refuses mid-drag (the never-fight contract:
    /// the caller's slot-only selection survives and the next edge
    /// retargets).
    ///
    /// P0-EDITOR-2 (the owner's A law — pending transforms are
    /// preserved BY STABLE ID across selection changes): the
    /// outgoing held object's working triples STASH when they
    /// differ from its saved baseline (the selection change loses
    /// nothing), and the incoming target LOADS its stashed entry
    /// when one exists — the working values the stash holds over
    /// the durable baseline the caller passes (the dirty flag
    /// derives honestly: working versus the durable baseline).
    /// Selection alone never writes to disk: the stash lives in
    /// the machine, and only the save gesture flushes it.
    pub(super) fn retarget(
        &mut self,
        id: u64,
        translation: [f32; 3],
        rotation: [f32; 3],
        scale: [f32; 3],
    ) {
        if id == self.held || self.drag.is_some() {
            return;
        }
        if self.held != HELD_NONE && self.held_transform_dirty() {
            self.upsert_pending(self.held, self.translation, self.rotation, self.scale);
        }
        self.held = id;
        // The incoming target's stashed pending edit (if any) loads
        // as the working state; the caller's durable triples are
        // the SAVED baseline either way (the stash never holds the
        // held id — the load consumes the entry).
        if let Some(at) = self.pending.iter().position(|entry| entry.0 == id) {
            let entry = self.pending.remove(at);
            self.translation = entry.1;
            self.rotation = entry.2;
            self.scale = entry.3;
        } else {
            self.translation = translation;
            self.rotation = rotation;
            self.scale = scale;
        }
        self.saved_translation = translation;
        self.saved_rotation = rotation;
        self.saved_scale = scale;
        self.selected = false;
    }

    /// The outliner's selection write (the sync ruling's panel
    /// half): a row click selects the object in the viewport too —
    /// and RETARGETS the machine to it (the stable-ID unification:
    /// the row's object becomes the working-translation surface,
    /// loaded from its durable value, clean). Selecting the held
    /// object arms authoring exactly as the M3 row press did.
    pub(super) fn select_object(
        &mut self,
        id: u64,
        translation: [f32; 3],
        rotation: [f32; 3],
        scale: [f32; 3],
    ) {
        self.retarget(id, translation, rotation, scale);
        self.selected = true;
    }

    /// The raw selection arm the machine's own battery drives (the
    /// M3 seam shape): arms or displaces the CURRENT held object
    /// without retargeting.
    #[cfg(test)]
    pub(super) fn select(&mut self, selected: bool) {
        self.selected = selected;
    }

    /// Starts a new input batch before its ordered edges are applied.
    pub(super) fn begin_input_frame(&mut self) {
        self.focus_reset_seen = false;
    }

    /// The WORKING authored translation — what the crate renders at
    /// on the world layer and what the hub's save writes through
    /// the service's transform save.
    pub(super) fn translation(&self) -> [f32; 3] {
        self.translation
    }

    /// The WORKING authored rotation (the Euler radians triple) —
    /// the rotation gizmo's and the inspector's numeric rotation
    /// commits' working surface for the held object.
    pub(super) fn rotation(&self) -> [f32; 3] {
        self.rotation
    }

    /// The WORKING authored scale — the scale gizmo's and the
    /// inspector's numeric scale commits' working surface for the
    /// held object.
    pub(super) fn scale(&self) -> [f32; 3] {
        self.scale
    }

    /// The gizmo mode (the W/E/R keys' state — see [`GizmoMode`]).
    pub(super) fn gizmo_mode(&self) -> GizmoMode {
        self.gizmo_mode
    }

    /// Sets the gizmo mode. The hub refuses the change while a
    /// gesture is in flight (the gesture owns the working
    /// transform); the in-flight drag's own frozen kind is immune
    /// either way (the defense in depth the never-fight law
    /// expects).
    pub(super) fn set_gizmo_mode(&mut self, mode: GizmoMode) {
        if self.drag.is_none() {
            self.gizmo_mode = mode;
        }
    }

    /// The gizmo frame (the L key's state — see [`GizmoFrame`]).
    pub(super) fn gizmo_frame(&self) -> GizmoFrame {
        self.gizmo_frame
    }

    /// Sets the gizmo frame (the hub's ancestor check gates the
    /// LOCAL frame — the standing TRS escalation's fail-closed
    /// boundary; this seam trusts the hub's ruling).
    pub(super) fn set_gizmo_frame(&mut self, frame: GizmoFrame) {
        self.gizmo_frame = frame;
    }

    /// The emission basis the run loop's gizmo render consumes (the
    /// working rotation's frame basis — live through a rotation
    /// gesture, exactly the local frame's visible feedback).
    pub(super) fn gizmo_basis(&self) -> [[f32; 3]; 3] {
        gizmo::frame_basis(self.rotation, self.gizmo_frame)
    }

    /// The drag in flight's handle, if a gizmo gesture is live (the
    /// emission's active-handle highlight; `None` for the free form
    /// and no gesture).
    pub(super) fn drag_handle(&self) -> Option<HandleId> {
        let drag = self.drag.as_ref()?;
        match drag.kind {
            DragKind::Free => None,
            DragKind::Axis(axis) => Some(HandleId::Axis(axis)),
            DragKind::Plane(normal) => Some(HandleId::Plane(normal)),
            DragKind::Ring(axis) => Some(HandleId::Ring(axis)),
            DragKind::ScaleAxis(axis) => Some(HandleId::ScaleAxis(axis)),
        }
    }

    /// Sets the snap configuration in effect (the hub syncs it from
    /// the persisted preferences and the momentary Shift toggle —
    /// the machine never reads the store itself).
    pub(super) fn set_snap(&mut self, snap: SnapConfig) {
        self.snap = snap;
    }

    /// The dirty flag: a committed edit the save has not written.
    /// M3 derives it from the working transform against the
    /// last-saved one (authored state, never time), across ALL
    /// THREE triples: a committed gesture or numeric edit that
    /// moves off the saved value sets it, the save clears it, a
    /// cancelled gesture never leaves the saved value, and an
    /// undo/redo that RESTORES the saved transform clears it — the
    /// flag can never lie about unsaved changes. P0-EDITOR-2: the
    /// flag also answers for the STASHED pending edits — the held
    /// object's own dirty state OR any stashed entry keeps it set,
    /// so an un-flushed edit of a non-held object is never
    /// silently presented as clean (the indicator is the close's
    /// only warning).
    pub(super) fn dirty(&self) -> bool {
        self.held_transform_dirty() || !self.pending.is_empty()
    }

    /// The HELD object's own working-vs-saved dirty state (the
    /// stash's baseline — the retarget's stash condition and the
    /// save gesture's held flush condition).
    pub(super) fn held_transform_dirty(&self) -> bool {
        !triples_bit_identical(&self.translation, &self.saved_translation)
            || !triples_bit_identical(&self.rotation, &self.saved_rotation)
            || !triples_bit_identical(&self.scale, &self.saved_scale)
    }

    /// The hub's save succeeded: the working transform became
    /// durable, so the dirty flag clears.
    pub(super) fn mark_saved(&mut self) {
        self.saved_translation = self.translation;
        self.saved_rotation = self.rotation;
        self.saved_scale = self.scale;
    }

    /// The REPARENT's translation refresh (P0-EDITOR-2, the owner's
    /// B law): the op made the recomputed local durable, so the
    /// TRANSLATION baseline alone clears — the rotation and scale
    /// keep their own working-vs-saved state (a whole `mark_saved`
    /// here would lie clean over a still-pending rotation or scale,
    /// the same-parent no-op's own defect shape).
    ///
    /// N1 (the baseline-reconciliation repair, handoff-21814363):
    /// the HISTORY absorb calls this same field-scoped seam when an
    /// accepted undo/redo step restored the held object's
    /// translation — the service made the restored value durable,
    /// so the translation baseline follows it (see
    /// [`Self::mark_rotation_saved`] for the law's own record).
    pub(super) fn mark_translation_saved(&mut self) {
        self.saved_translation = self.translation;
    }

    /// The HISTORY reconcile for the ROTATION field (N1, the
    /// baseline-reconciliation repair): an accepted undo/redo step
    /// that restored the held object's rotation made that value
    /// durable through the service's append, so the rotation
    /// BASELINE follows the working value — exactly the affected
    /// field, nothing else. Without this, a repeated edit can
    /// disappear after Save: Undo updates the working value while
    /// the saved baseline keeps the pre-undo value, so re-entering
    /// the edited value compares bit-identical against the STALE
    /// baseline, the save gesture's clean-skip flushes nothing, and
    /// the durable object keeps the UNDO's write (the release
    /// blocker's own shape — the baseline must always name the
    /// value the journal head stores for the field).
    ///
    /// The OTHER fields keep their own working-vs-saved state (a
    /// whole `mark_saved` here would lie clean over a
    /// still-pending translation or scale draft — the owner's
    /// affected-fields-only law: an undo of one field's history
    /// never erases another field's pending edit).
    pub(super) fn mark_rotation_saved(&mut self) {
        self.saved_rotation = self.rotation;
    }

    /// The HISTORY reconcile for the SCALE field (N1 —
    /// [`Self::mark_rotation_saved`]'s own law on the scale triple:
    /// an accepted history step that restored the held object's
    /// scale made it durable, so the scale baseline follows and the
    /// other fields' drafts survive untouched). This is the seam
    /// the legacy repair's repeat shape rides: the repair's undo
    /// restores the recorded zero preimage durably, and without the
    /// reconcile the following repair re-entry compares clean
    /// against the stale pre-undo baseline — the durable object
    /// keeps the restored zero.
    pub(super) fn mark_scale_saved(&mut self) {
        self.saved_scale = self.scale;
    }

    /// Inserts or replaces the pending entry for `id` (the stash's
    /// one-writer shape — the retarget's stash arm, the history
    /// absorb's field revert, and the reparent's local refresh all
    /// route through here).
    pub(super) fn upsert_pending(
        &mut self,
        id: u64,
        translation: [f32; 3],
        rotation: [f32; 3],
        scale: [f32; 3],
    ) {
        let entry = (id, translation, rotation, scale);
        match self.pending.iter_mut().find(|held| held.0 == id) {
            Some(at) => *at = entry,
            None => {
                self.pending.push(entry);
                self.pending.sort_by_key(|held| held.0);
            }
        }
    }

    /// The stashed pending triples for `id`, if an entry exists (the
    /// history absorb's revert condition and the reparent's
    /// local-refresh condition read through here).
    pub(super) fn pending_entry(&self, id: u64) -> Option<([f32; 3], [f32; 3], [f32; 3])> {
        self.pending
            .iter()
            .find(|entry| entry.0 == id)
            .map(|entry| (entry.1, entry.2, entry.3))
    }

    /// An object's stashed pending LOCAL translation, if one exists
    /// (the visible-pose reads: the composition's local-lookup and
    /// the reparent's substitution set consult the stash; `None`
    /// when the durable local is the visible one).
    pub(super) fn pending_translation_of(&self, id: u64) -> Option<[f32; 3]> {
        self.pending
            .iter()
            .find(|entry| entry.0 == id)
            .map(|entry| entry.1)
    }

    /// The whole stash, stable-id order (the save gesture's flush
    /// set — every pending edit, one revision per object; the
    /// reparent's visible-locals set reads the translation halves).
    /// The whole stash as a BORROWED slice, stable-id order (the
    /// pose-substitution unit the viewport's draw/pick seams and
    /// the save gesture's flush set consume — zero allocation, the
    /// stash kept sorted by stable id at every write).
    pub(super) fn pending_poses(&self) -> &[PendingEntry] {
        &self.pending
    }

    /// The whole stash, stable-id order, owned (the save gesture's
    /// flush set when it must outlive the borrow).
    pub(super) fn pending_entries(&self) -> Vec<PendingEntry> {
        let mut entries: Vec<PendingEntry> = self.pending.clone();
        entries.sort_by_key(|entry| entry.0);
        entries
    }

    /// Retires the pending entry for `id` (the save gesture's
    /// flushed-object arm; the delete gesture's removed-object arm;
    /// the history absorb's reverted-to-durable arm).
    pub(super) fn forget_pending(&mut self, id: u64) {
        self.pending.retain(|entry| entry.0 != id);
    }

    /// FORGETS an object entirely (the delete gesture and the
    /// undo-of-a-create): the stash entry dies with the object, and
    /// a held machine on the removed id resets its working triples
    /// to the saved baseline so the following retarget stashes
    /// nothing for an object that is no longer there (the delete's
    /// own honesty — the pending edit dies with the object, never
    /// resurrected by the displacement retarget).
    pub(super) fn forget_object(&mut self, id: u64) {
        self.forget_pending(id);
        if self.held == id && self.held != HELD_NONE {
            self.translation = self.saved_translation;
            self.rotation = self.saved_rotation;
            self.scale = self.saved_scale;
        }
    }

    /// Whether the crate is selected (the viewport's pick state —
    /// the camera-ray press sets it, a press elsewhere displaces
    /// it, and M3's outliner row click selects it too: selecting in
    /// either place selects in both, the sync ruling).
    pub(super) fn selected(&self) -> bool {
        self.selected
    }

    /// Whether a drag is in flight — the working transform's
    /// current owner. Undo, redo, the gizmo mode/frame keys, and
    /// the inspector's numeric commits refuse while a drag holds it
    /// (the never-fight contract's state half: the interaction in
    /// progress owns the working transform until it commits or
    /// cancels).
    pub(super) fn drag_in_flight(&self) -> bool {
        self.drag.is_some()
    }

    /// Restores the working translation — the undo/redo application
    /// and the inspector's numeric commit both write through here,
    /// so every committed mutation of the working state routes
    /// through ONE seam per triple (the m2c finiteness discipline:
    /// the callers author only finite values a store could hold).
    /// Callers must first refuse while a drag is in flight
    /// ([`Self::drag_in_flight`]).
    pub(super) fn restore(&mut self, translation: [f32; 3]) {
        self.translation = translation;
    }

    /// Restores the working rotation — the Rotate op's undo/redo
    /// application and the inspector's numeric rotation commit (the
    /// translation seam's own law, per triple).
    pub(super) fn restore_rotation(&mut self, rotation: [f32; 3]) {
        self.rotation = rotation;
    }

    /// Restores the working scale — the Scale op's undo/redo
    /// application and the inspector's numeric scale commit.
    pub(super) fn restore_scale(&mut self, scale: [f32; 3]) {
        self.scale = scale;
    }

    /// Steps the machine one frame. The ordered [`InputEdge`]
    /// stream replays in SDL event order: a press selects and, under
    /// the focus owner recorded AT THAT EDGE, begins the drag;
    /// motion re-derives the translation from the anchor; a release
    /// commits it (one undo entry iff it moved); a Cancel marker
    /// restores the exact pre-drag bits at its event position (a
    /// release before it stays a commit, a release after it is a
    /// no-op). With no ordered stream (the legacy synthetic shape),
    /// the frame keeps its old whole-frame cancel-first precedence,
    /// then press, then release. `objects` is the document's
    /// collection — the pick surface the press consults.
    #[cfg(test)]
    pub(super) fn frame(
        &mut self,
        snapshot: &InputSnapshot,
        extent: (u32, u32),
        logical: (u32, u32),
        objects: &[SceneObject],
    ) -> EditOutcome {
        let mut outcome = EditOutcome {
            drives: Vec::new(),
            transform_moved: false,
            commits: Vec::new(),
        };
        if snapshot.input_edges.is_empty() {
            // The pre-FA-18 synthetic shape (and every caller that
            // still builds a snapshot from the button vectors): one
            // press, then one release, at the carried position. The
            // cancel edge keeps its old whole-frame precedence here —
            // there is no ordered stream to place it in.
            if snapshot.cancelled {
                self.cancel_frame(&mut outcome);
                return outcome;
            }
            let pressed = snapshot.mouse_pressed.contains(&MouseButton::Left);
            let released = snapshot.mouse_released.contains(&MouseButton::Left);
            if pressed && let Some(position) = snapshot.pointer_position {
                self.press(
                    position,
                    snapshot.focus_owner,
                    extent,
                    logical,
                    objects,
                    &mut outcome,
                );
            }
            if released {
                self.release(&mut outcome);
            }
            if !pressed
                && !released
                && self.drag.is_some()
                && let Some(position) = snapshot.pointer_position
            {
                self.drag_motion(position, extent, logical, &mut outcome);
            }
            return outcome;
        }
        // The production shape: replay the ordered SDL edges exactly
        // as they arrived (FA-18). The final pointer/button fields
        // are NOT consulted here — they are the same events' lossy
        // projection; the ordered stream is the truth.
        self.begin_input_frame();
        let mut saw_cancel = false;
        for edge in &snapshot.input_edges {
            if matches!(edge, InputEdge::Cancel) {
                saw_cancel = true;
            }
            self.apply_edge(
                edge,
                snapshot.focus_owner_after_poll.or(snapshot.focus_owner),
                extent,
                logical,
                objects,
                &mut outcome,
            );
        }
        // A caller that set `cancelled` without an ordered marker
        // gets the cancel at the END of the poll (the natural
        // position for a frame-level cancellation); production always
        // carries the marker at its true position.
        if snapshot.cancelled && !saw_cancel {
            self.cancel_frame(&mut outcome);
        }
        outcome
    }

    /// Applies an edge using the geometry, focus, and pick surface
    /// at its event position.
    pub(super) fn apply_edge(
        &mut self,
        edge: &InputEdge,
        focus_after_reset: Option<FocusOwner>,
        extent: (u32, u32),
        logical: (u32, u32),
        objects: &[SceneObject],
        outcome: &mut EditOutcome,
    ) {
        match *edge {
            InputEdge::Motion { position, .. } => {
                self.drag_motion(position, extent, logical, outcome);
            }
            InputEdge::Press {
                button: MouseButton::Left,
                position,
                focus_owner,
            } => {
                // Before a focus reset the press ran under the owner
                // recorded at its event position. After a reset, the
                // hub re-establishes the project screen's owner for
                // the next poll, so the post-poll owner is the
                // partition-independent answer (a press after the
                // reset must behave like the same press in a later
                // poll).
                let effective = if self.focus_reset_seen {
                    focus_after_reset
                } else {
                    focus_owner
                };
                self.press(position, effective, extent, logical, objects, outcome);
            }
            InputEdge::Release {
                button: MouseButton::Left,
                ..
            } => self.release(outcome),
            InputEdge::FocusLost => {
                self.focus_reset_seen = true;
            }
            InputEdge::Cancel => {
                self.cancel_frame(outcome);
            }
            _ => {}
        }
    }

    /// One positioned press: the GIZMO pick first (a handle hit
    /// begins that handle's constrained gesture — the machine holds
    /// and selects an object, the viewport owns focus, and the
    /// handle geometry for the current mode and frame is pickable),
    /// then the camera-ray pick over the document (the NEAREST
    /// object's box wins — the multi-object pick), retargeting the
    /// machine to the picked object's durable transform when it
    /// names a new one, and under the supplied focus owner begins
    /// the FREE ground drag. The owner is the one recorded at the
    /// press's event position, or the hub's post-poll owner when the
    /// press follows a same-poll focus reset (the partition-independent
    /// answer — a later poll would carry that re-established owner).
    /// A press while a drag is already in flight is ignored — the
    /// in-flight gesture owns the pointer until release or cancel
    /// (the pre-FA-18 frame's `else if`).
    fn press(
        &mut self,
        position: (f32, f32),
        focus_owner: Option<FocusOwner>,
        extent: (u32, u32),
        logical: (u32, u32),
        objects: &[SceneObject],
        outcome: &mut EditOutcome,
    ) {
        if self.drag.is_some() {
            return;
        }
        // NAV-3: a live pointer navigation gesture owns the pointer —
        // the press refuses exactly as a press during a drag does
        // (the never-fight contract's navigation half).
        if self.nav_pointer {
            return;
        }
        let Some(pixel) = pointer_pixels(position, extent, logical) else {
            return;
        };
        let (origin, direction) = viewport::pointer_ray_for(&self.camera, pixel, extent);
        // The gizmo pick: the handles render for the SELECTED held
        // object, so a press that meets one begins that handle's
        // gesture INSTEAD of the object pick (the handle named at
        // the press owns the gesture — the constrained forms'
        // never-fight shape; the press never re-picks the object
        // under the gizmo).
        if self.selected
            && !self.grounded()
            && focus_owner == Some(VIEWPORT)
            && let Some(pivot_world) = crate::app::scene::composed_world_pose(
                objects,
                self.held,
                self.held,
                self.translation,
                &self.pending,
            )
        {
            let pivot = gizmo::gizmo_pivot(pivot_world);
            if let Some(handle) = gizmo::pick_handle(
                origin,
                direction,
                self.gizmo_mode,
                &gizmo::frame_basis(self.rotation, self.gizmo_frame),
                pivot,
            ) {
                self.begin_handle_drag(handle, origin, direction, pivot, outcome);
                return;
            }
        }
        if let Some(id) = viewport::pick_object(
            objects,
            self.held,
            self.translation,
            &self.pending,
            origin,
            direction,
        ) {
            // The pick retargets the machine to the picked object
            // (its durable transform, clean) before the drag
            // arms — the working transform the drag mutates is
            // the picked object's own.
            if let Some(durable) = objects
                .iter()
                .find(|object| object.id == id)
                .map(|object| (object.translation, object.rotation, object.scale))
            {
                self.retarget(id, durable.0, durable.1, durable.2);
            }
            self.selected = true;
            if focus_owner == Some(VIEWPORT)
                && let Some(anchor) = viewport::ground_point(origin, direction)
            {
                self.drag = Some(Drag {
                    pre_translation: self.translation,
                    pre_rotation: self.rotation,
                    pre_scale: self.scale,
                    kind: DragKind::Free,
                    basis: gizmo::frame_basis(self.rotation, GizmoFrame::World),
                    pivot: [0.0; 3],
                    anchor: Anchor::Ground(anchor),
                });
                outcome.drives.push(InteractionDrive::Begin);
            }
        } else {
            self.selected = false;
        }
    }

    /// Begins a gizmo handle's constrained gesture: the drag freezes
    /// the pre-gesture transform bits, the frame basis, the pivot
    /// (the composed world pose's box-form center), and the
    /// press-derived anchor. A press whose anchor derivation
    /// degenerates (a ray parallel to its constraint, a ring met too
    /// close to its pivot, a scale axis anchored at its pivot)
    /// begins nothing — the press is consumed, the working state
    /// untouched, exactly the hold semantics a motion would take.
    fn begin_handle_drag(
        &mut self,
        handle: HandleId,
        origin: [f32; 3],
        direction: [f32; 3],
        pivot: [f32; 3],
        outcome: &mut EditOutcome,
    ) {
        let basis = gizmo::frame_basis(self.rotation, self.gizmo_frame);
        let (kind, anchor) = match handle {
            HandleId::Axis(axis) => {
                let Some(coordinate) =
                    gizmo::axis_coordinate(origin, direction, pivot, basis[axis])
                else {
                    return;
                };
                (DragKind::Axis(axis), Anchor::AxisT(coordinate))
            }
            HandleId::Plane(normal) => {
                let Some(point) = gizmo::plane_point(origin, direction, pivot, basis[normal])
                else {
                    return;
                };
                (DragKind::Plane(normal), Anchor::PlanePoint(point))
            }
            HandleId::Ring(axis) => {
                let (e1, e2) = gizmo::other_axes(axis);
                let Some(angle) = gizmo::ring_angle(origin, direction, pivot, basis[e1], basis[e2])
                else {
                    return;
                };
                (DragKind::Ring(axis), Anchor::Angle(angle))
            }
            HandleId::ScaleAxis(axis) => {
                let Some(coordinate) =
                    gizmo::axis_coordinate(origin, direction, pivot, basis[axis])
                else {
                    return;
                };
                // The ratio's denominator must be a real forward
                // coordinate (a pivot-anchored press has no ratio).
                if coordinate <= 1e-6 {
                    return;
                }
                (DragKind::ScaleAxis(axis), Anchor::ScaleT(coordinate))
            }
        };
        self.drag = Some(Drag {
            pre_translation: self.translation,
            pre_rotation: self.rotation,
            pre_scale: self.scale,
            kind,
            basis,
            pivot,
            anchor,
        });
        outcome.drives.push(InteractionDrive::Begin);
    }

    /// One positioned motion: re-derives the working transform from
    /// the drag's frozen anchor (never accumulated), holding the
    /// last finite transform when the ray's derivation degenerates
    /// (past the horizon, parallel to the constraint, at the pivot)
    /// or the result overflows.
    fn drag_motion(
        &mut self,
        position: (f32, f32),
        extent: (u32, u32),
        logical: (u32, u32),
        outcome: &mut EditOutcome,
    ) {
        let Some(drag) = self.drag.as_ref() else {
            return;
        };
        let pre_translation = drag.pre_translation;
        let pre_rotation = drag.pre_rotation;
        let pre_scale = drag.pre_scale;
        let basis = drag.basis;
        let pivot = drag.pivot;
        let Some(pixel) = pointer_pixels(position, extent, logical) else {
            return;
        };
        let (origin, direction) = viewport::pointer_ray_for(&self.camera, pixel, extent);
        match drag.kind {
            DragKind::Free => {
                let Anchor::Ground(anchor) = drag.anchor else {
                    return;
                };
                if let Some(point) = viewport::ground_point(origin, direction) {
                    let candidate = [
                        pre_translation[0] + (point[0] - anchor[0]),
                        pre_translation[1],
                        pre_translation[2] + (point[2] - anchor[2]),
                    ];
                    self.apply_translation_candidate(candidate, outcome);
                }
            }
            DragKind::Axis(axis) => {
                let Anchor::AxisT(anchor_t) = drag.anchor else {
                    return;
                };
                let Some(now) = gizmo::axis_coordinate(origin, direction, pivot, basis[axis])
                else {
                    return;
                };
                // The along-handle coordinate of the pre-gesture pose
                // (the projection the grid measures multiples of —
                // the world-frame form is the pre-gesture axis
                // component itself, the frame's own generalization).
                let along = dot3(pre_translation, basis[axis]);
                let snapped =
                    gizmo::snap_to_step(along + (now - anchor_t), self.snap.translation_step());
                let distance = snapped - along;
                // The motion follows the HANDLE's direction (the
                // parent-space delta is the basis column scaled by
                // the along-handle distance — a local-frame drag
                // moves the object along its own rotated axis, never
                // along the parent axis the handle's INDEX names).
                // The zero-coefficient skip keeps the untouched
                // components' bits EXACT in the world frame (the
                // identity basis carries exact 0.0/1.0 entries; a
                // multiply-add through a 0.0 could flip a −0.0).
                let mut candidate = pre_translation;
                for component in 0..3 {
                    let coefficient = basis[axis][component];
                    if coefficient != 0.0 {
                        candidate[component] = pre_translation[component] + coefficient * distance;
                    }
                }
                self.apply_translation_candidate(candidate, outcome);
            }
            DragKind::Plane(normal) => {
                let Anchor::PlanePoint(anchor_point) = drag.anchor else {
                    return;
                };
                let Some(point) = gizmo::plane_point(origin, direction, pivot, basis[normal])
                else {
                    return;
                };
                let delta = [
                    point[0] - anchor_point[0],
                    point[1] - anchor_point[1],
                    point[2] - anchor_point[2],
                ];
                let (a, b) = gizmo::other_axes(normal);
                // The two in-plane coordinates of the pre-gesture
                // pose, each carrying its own grid snap (the world
                // frame's two moved components; the local frame's
                // coordinates along the plane's own basis).
                let mut movements = [[0.0f32; 3]; 2];
                for (slot, in_plane) in [a, b].into_iter().enumerate() {
                    let coordinate = dot3(pre_translation, basis[in_plane]);
                    let snapped = gizmo::snap_to_step(
                        coordinate + dot3(delta, basis[in_plane]),
                        self.snap.translation_step(),
                    );
                    let distance = snapped - coordinate;
                    for component in 0..3 {
                        let coefficient = basis[in_plane][component];
                        if coefficient != 0.0 {
                            movements[slot][component] = coefficient * distance;
                        }
                    }
                }
                // The reconstruction: the two in-plane movements
                // compose onto the pose (the zero-coefficient skips
                // keep the world frame's normal axis bit-exact).
                let mut candidate = pre_translation;
                for component in 0..3 {
                    let movement = movements[0][component] + movements[1][component];
                    if movement != 0.0 {
                        candidate[component] = pre_translation[component] + movement;
                    }
                }
                self.apply_translation_candidate(candidate, outcome);
            }
            DragKind::Ring(axis) => {
                let Anchor::Angle(anchor_angle) = drag.anchor else {
                    return;
                };
                let (e1, e2) = gizmo::other_axes(axis);
                let Some(angle) = gizmo::ring_angle(origin, direction, pivot, basis[e1], basis[e2])
                else {
                    return;
                };
                let delta = gizmo::snap_to_step(
                    gizmo::wrap_angle(angle - anchor_angle),
                    self.snap.rotation_step(),
                );
                let mut candidate = pre_rotation;
                candidate[axis] = pre_rotation[axis] + delta;
                self.apply_rotation_candidate(candidate, outcome);
            }
            DragKind::ScaleAxis(axis) => {
                let Anchor::ScaleT(anchor_t) = drag.anchor else {
                    return;
                };
                let Some(now) = gizmo::axis_coordinate(origin, direction, pivot, basis[axis])
                else {
                    return;
                };
                // The ratio never crosses zero (a non-positive factor
                // holds the working scale — the inspector's numeric
                // fields remain the negative-scale door; the deferred
                // negative-scale SEMANTICS are the standing TRS
                // escalation's subject).
                let factor = now / anchor_t;
                if !factor.is_finite() || factor <= 0.0 {
                    return;
                }
                let snapped = gizmo::snap_to_step(pre_scale[axis] * factor, self.snap.scale_step());
                // P0-EDITOR-2 (the owner's F law — the FINAL SNAPPED
                // RESULT is the checked value): a snap can round onto
                // the ZERO rung of its ladder (the ratio guard above
                // cannot see it — the factor stays positive while the
                // landed scale does not), and a zero or sign-flipped
                // axis is a scale no edit path may author through a
                // gesture. The gesture HOLDS the last valid scale —
                // the working triple stays untouched, the release
                // commits nothing, and the drag resumes when the
                // pointer recovers.
                if !snapped.is_finite() || snapped == 0.0 || pre_scale[axis] * snapped < 0.0 {
                    return;
                }
                let mut candidate = pre_scale;
                candidate[axis] = snapped;
                self.apply_scale_candidate(candidate, outcome);
            }
        }
    }

    /// Applies a translation candidate (the m2c finiteness law: a
    /// non-finite result holds the last finite transform; a
    /// bit-identical result moves nothing — no spurious moved flag).
    fn apply_translation_candidate(&mut self, candidate: [f32; 3], outcome: &mut EditOutcome) {
        if candidate.iter().all(|coordinate| coordinate.is_finite())
            && !triples_bit_identical(&self.translation, &candidate)
        {
            self.translation = candidate;
            outcome.transform_moved = true;
        }
    }

    /// Applies a rotation candidate (the translation seam's own
    /// law, per triple).
    fn apply_rotation_candidate(&mut self, candidate: [f32; 3], outcome: &mut EditOutcome) {
        if candidate.iter().all(|coordinate| coordinate.is_finite())
            && !triples_bit_identical(&self.rotation, &candidate)
        {
            self.rotation = candidate;
            outcome.transform_moved = true;
        }
    }

    /// Applies a scale candidate (the translation seam's own law,
    /// per triple).
    fn apply_scale_candidate(&mut self, candidate: [f32; 3], outcome: &mut EditOutcome) {
        if candidate.iter().all(|coordinate| coordinate.is_finite())
            && !triples_bit_identical(&self.scale, &candidate)
        {
            self.scale = candidate;
            outcome.transform_moved = true;
        }
    }

    /// One positioned release: commits the drag at the CURRENT
    /// working transform (the release position is never applied —
    /// the pre-FA-18 release arm's exact semantics) and records one
    /// typed (before, after) edit for the gesture's KIND iff the
    /// gesture moved that triple. A release with no drag is a no-op
    /// (a click after a cancel, a foreign button). The commit names
    /// its OBJECT — the held id the gesture began on (a retarget
    /// refuses mid-drag, so the id at the release is the id at the
    /// press).
    fn release(&mut self, outcome: &mut EditOutcome) {
        if let Some(drag) = self.drag.take() {
            let object = self.held;
            match drag.kind {
                DragKind::Free | DragKind::Axis(_) | DragKind::Plane(_) => {
                    if !triples_bit_identical(&self.translation, &drag.pre_translation) {
                        outcome.commits.push(EditCommit::Move {
                            object,
                            before: drag.pre_translation,
                            after: self.translation,
                        });
                    }
                }
                DragKind::Ring(_) => {
                    if !triples_bit_identical(&self.rotation, &drag.pre_rotation) {
                        outcome.commits.push(EditCommit::Rotate {
                            object,
                            before: drag.pre_rotation,
                            after: self.rotation,
                        });
                    }
                }
                DragKind::ScaleAxis(_) => {
                    if !triples_bit_identical(&self.scale, &drag.pre_scale) {
                        outcome.commits.push(EditCommit::Scale {
                            object,
                            before: drag.pre_scale,
                            after: self.scale,
                        });
                    }
                }
            }
            outcome.drives.push(InteractionDrive::End);
        }
    }

    /// The cancel edge: restore the exact pre-gesture bits (all
    /// three triples) and clear the frame's pending drives (the
    /// shell's pending interaction was already cleared at the event
    /// that raised the edge — a begin replayed after this point
    /// would be a phantom). Completed commits earlier in the same
    /// ordered stream stay committed: they are edits the user
    /// finished before the cancel.
    fn cancel_frame(&mut self, outcome: &mut EditOutcome) {
        if let Some(drag) = self.drag.take() {
            if !triples_bit_identical(&self.translation, &drag.pre_translation) {
                self.translation = drag.pre_translation;
                outcome.transform_moved = true;
            }
            if !triples_bit_identical(&self.rotation, &drag.pre_rotation) {
                self.rotation = drag.pre_rotation;
                outcome.transform_moved = true;
            }
            if !triples_bit_identical(&self.scale, &drag.pre_scale) {
                self.scale = drag.pre_scale;
                outcome.transform_moved = true;
            }
        }
        outcome.drives.clear();
    }
}

/// The pointer's renderer-PIXEL position from SDL's window POINTS —
/// the extent/logical ratio the hub's `button_at` precedent
/// established (the shell reports points; the consumer converts).
/// `None` on a zero-sized frame, where no conversion exists.
fn pointer_pixels(
    position: (f32, f32),
    extent: (u32, u32),
    logical: (u32, u32),
) -> Option<[f32; 2]> {
    if extent.0 == 0 || extent.1 == 0 || logical.0 == 0 || logical.1 == 0 {
        return None;
    }
    Some([
        position.0 * extent.0 as f32 / logical.0 as f32,
        position.1 * extent.1 as f32 / logical.1 as f32,
    ])
}

/// The dot product (the drag math's own projection helper — the
/// gizmo module's private twin, restated here so the machine's
/// gesture arithmetic never reaches across the module boundary for
/// a three-term sum).
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[cfg(test)]
mod tests {
    use super::VIEWPORT;
    use crate::app::scene::SceneObject;
    use crate::app::viewport;
    use engine_shell::{FocusOwner, InputEdge, InputSnapshot, MouseButton};

    /// The window the battery drives: the hub's menu size, renderer
    /// pixels == SDL points (logical == extent), aspect 780/460.
    const EXTENT: (u32, u32) = (780, 460);
    /// A foreign focus consumer — the m2b witness pair's path-field
    /// identity, minted here to prove the machine refuses to drag
    /// while another consumer owns keyboard/text focus.
    const PATH_FIELD: FocusOwner = FocusOwner::new(2);

    /// The single-object pick surface the machine's own battery
    /// drives: the born crate (id 1 at the origin), the machine's
    /// born target — the same document shape the hub battery's
    /// freshly created project holds.
    fn crate_scene() -> [SceneObject; 1] {
        [SceneObject {
            id: 1,
            ..SceneObject::default()
        }]
    }

    /// The renderer-PIXEL position a world point projects to through
    /// the landed editor camera (the m2a camera battery's own
    /// column-major clip product, inverted to pixels — the aim
    /// helper for synthetic pointers).
    fn pixel_of(point: [f32; 3]) -> [f32; 2] {
        let aspect = EXTENT.0 as f32 / EXTENT.1 as f32;
        let view_proj = viewport::editor_view_projection(aspect);
        let mut clip = [0.0f32; 4];
        for row in 0..4 {
            clip[row] = view_proj[0][row] * point[0]
                + view_proj[1][row] * point[1]
                + view_proj[2][row] * point[2]
                + view_proj[3][row];
        }
        [
            (clip[0] / clip[3] + 1.0) * 0.5 * EXTENT.0 as f32,
            (1.0 - clip[1] / clip[3]) * 0.5 * EXTENT.1 as f32,
        ]
    }

    /// A pointer position in SDL POINTS. The battery keeps logical ==
    /// extent, so points == pixels.
    fn pointer(pixel: [f32; 2]) -> (f32, f32) {
        (pixel[0], pixel[1])
    }

    /// An idle frame: the pointer carries its position, the viewport
    /// owns focus, nothing is pressed.
    fn motion(position: (f32, f32)) -> InputSnapshot {
        InputSnapshot {
            pointer_position: Some(position),
            focus_owner: Some(VIEWPORT),
            ..Default::default()
        }
    }

    /// A left-button press at a pointer position.
    fn press(position: (f32, f32)) -> InputSnapshot {
        InputSnapshot {
            pointer_position: Some(position),
            focus_owner: Some(VIEWPORT),
            mouse_pressed: vec![MouseButton::Left],
            ..Default::default()
        }
    }

    /// A left-button release at a pointer position.
    fn release(position: (f32, f32)) -> InputSnapshot {
        InputSnapshot {
            pointer_position: Some(position),
            focus_owner: Some(VIEWPORT),
            mouse_released: vec![MouseButton::Left],
            ..Default::default()
        }
    }

    /// The m2b Esc cancel edge: one fresh Esc press aborted the
    /// pending drag (the raw press still lands in `keys_pressed`
    /// beside the edge — the machine consumes only the edge).
    fn esc_cancel() -> InputSnapshot {
        InputSnapshot {
            cancelled: true,
            keys_pressed: vec![engine_shell::Keycode::Escape],
            ..Default::default()
        }
    }

    /// The m2b focus-loss cancel edge: focus lost mid-drag aborted
    /// the pending interaction and returned ownership to nobody.
    fn focus_loss_cancel() -> InputSnapshot {
        InputSnapshot {
            cancelled: true,
            focus_lost: true,
            focus_owner: None,
            ..Default::default()
        }
    }

    /// The expected ground-plane drag arithmetic — recomputed
    /// through the same viewport helpers the machine consumes, so
    /// the oracle and the machine share one tested conversion
    /// (never re-derived differently in two places).
    fn expected_translation(pre: [f32; 3], from: [f32; 2], to: [f32; 2]) -> [f32; 3] {
        let (origin, direction) = viewport::pointer_ray(from, EXTENT);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let (origin, direction) = viewport::pointer_ray(to, EXTENT);
        let now =
            viewport::ground_point(origin, direction).expect("the drag aims below the horizon");
        [
            pre[0] + (now[0] - anchor[0]),
            pre[1],
            pre[2] + (now[2] - anchor[2]),
        ]
    }

    /// WITNESS 1 (selection): a pointer press through the camera ray
    /// that hits the crate's world bounds selects it; a press
    /// elsewhere selects nothing; selection survives frames until a
    /// later press displaces it.
    #[test]
    fn a_press_selects_the_crate_and_survives_frames_until_displaced() {
        let mut machine = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        // A press on the wall top (the m2a pick battery's own miss
        // point): selects nothing.
        machine.frame(
            &press(pointer(pixel_of([0.0, 2.8, -4.1]))),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        assert!(!machine.selected, "a press elsewhere selects nothing");
        assert!(machine.drag.is_none());
        // The press through the crate's center selects — and with the
        // viewport owning focus, begins the drag (the gizmo form).
        let press_pixel = pixel_of([0.0, 0.5, 0.0]);
        let outcome = machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT, &crate_scene());
        assert!(machine.selected, "the ray through the crate selects it");
        assert!(machine.drag.is_some());
        assert_eq!(outcome.drives, vec![super::InteractionDrive::Begin]);
        // A click (release without motion) commits with no move.
        machine.frame(
            &release(pointer(press_pixel)),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        assert!(machine.selected, "selection survives the release");
        assert!(machine.drag.is_none());
        assert!(!machine.dirty(), "a click is not an edit");
        // Empty frames — no positioned events at all — keep it.
        machine.frame(&InputSnapshot::default(), EXTENT, EXTENT, &crate_scene());
        machine.frame(
            &motion(pointer(press_pixel)),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        assert!(machine.selected, "selection survives frames");
        // A later press elsewhere displaces it.
        machine.frame(
            &press(pointer(pixel_of([0.0, 2.8, -4.1]))),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        assert!(
            !machine.selected,
            "a press elsewhere displaces the selection"
        );
    }

    /// WITNESS 2 (drag): selected + button-held + pointer motion
    /// moves the crate on the ground plane — the translation follows
    /// the anchor arithmetic exactly, the world-layer crate
    /// re-emits at the new translation, and the mapping derives
    /// from the anchor (A→B→C ≡ A→C: no accumulated drift).
    #[test]
    fn a_drag_moves_the_crate_on_the_ground_plane_without_drift() {
        let mut machine = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        let press_pixel = pixel_of([0.0, 0.5, 0.0]);
        machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT, &crate_scene());
        // The layout's framed walkthrough edit as the drag target:
        // the ground point 1.25 m +X, 1.5 m −Z from the press.
        let (origin, direction) = viewport::pointer_ray(press_pixel, EXTENT);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let target = pixel_of([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        let moved = machine.frame(&motion(pointer(target)), EXTENT, EXTENT, &crate_scene());
        assert!(moved.transform_moved, "pointer motion moves the crate");
        let expected = expected_translation([0.0; 3], press_pixel, target);
        assert_eq!(machine.translation(), expected);
        for (axis, walk) in machine.translation().iter().zip([1.25, 0.0, -1.5]) {
            assert!(
                (axis - walk).abs() < 0.05,
                "the drag performs the walkthrough edit: {:?}",
                machine.translation()
            );
        }
        // The world-layer crate re-emits at the new translation (the
        // m2a per-frame authoring rule — the hub rebuilds the crate
        // from exactly this translation).
        let vertices = viewport::crate_world_vertices(machine.translation());
        let starter = viewport::crate_world_vertices([0.0; 3]);
        assert_eq!(vertices.len(), starter.len());
        assert_ne!(vertices, starter, "the crate rides the world layer moved");
        // No drift: A→B→C lands on the same bits as A→C.
        let mut staged = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        staged.frame(&press(pointer(press_pixel)), EXTENT, EXTENT, &crate_scene());
        let middle = pixel_of([anchor[0] + 0.6, 0.0, anchor[2] - 0.7]);
        staged.frame(&motion(pointer(middle)), EXTENT, EXTENT, &crate_scene());
        staged.frame(&motion(pointer(target)), EXTENT, EXTENT, &crate_scene());
        assert_eq!(
            staged.translation().map(f32::to_bits),
            machine.translation().map(f32::to_bits),
            "the drag derives from the anchor, never accumulated motion"
        );
        // The release commits the move: dirty, no drive left pending.
        let outcome = machine.frame(&release(pointer(target)), EXTENT, EXTENT, &crate_scene());
        assert_eq!(outcome.drives, vec![super::InteractionDrive::End]);
        assert!(machine.drag.is_none());
        assert!(machine.dirty(), "a completed drag sets the dirty flag");
        assert!(!outcome.transform_moved);
    }

    /// GIZMO-2 WITNESS (g1 the forms + g2 the constraint, the
    /// Phase-2 design's handle geometry): with the crate SELECTED, a
    /// press on the translation gizmo's +X SHAFT — the deterministic
    /// handle geometry the design authors (a shaft along the world
    /// +X axis from the box-form pivot [0, 0.5, 0], spanning x ∈
    /// [0.45, 1.95] with a 0.045 half-thickness) — begins an
    /// AXIS-CONSTRAINED drag: the gesture moves the working
    /// translation ONLY on X (Y and Z hold their exact pre-gesture
    /// bits — the constraint law), and the release commits exactly
    /// ONE op. At the pre-Phase-2 base the press ray meets no object
    /// box (the shaft floats where no geometry picks), so the
    /// selection DISPLACES instead: RED there.
    #[test]
    fn a_press_on_the_translate_x_shaft_drags_along_x_alone() {
        let mut machine = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        // Select the crate first (a click on its center — a click is
        // not an edit).
        let center = pixel_of([0.0, 0.5, 0.0]);
        machine.frame(&press(pointer(center)), EXTENT, EXTENT, &crate_scene());
        machine.frame(&release(pointer(center)), EXTENT, EXTENT, &crate_scene());
        assert!(machine.selected(), "the click selected the crate");
        assert!(!machine.dirty());
        // The press on the shaft's mid-span (the deterministic
        // handle point, clear of the crate's own box).
        let shaft = pixel_of([1.2, 0.5, 0.0]);
        let outcome = machine.frame(&press(pointer(shaft)), EXTENT, EXTENT, &crate_scene());
        assert!(machine.selected(), "the shaft press keeps the selection");
        assert!(
            machine.drag.is_some(),
            "the shaft press begins the constrained drag"
        );
        assert_eq!(outcome.drives, vec![super::InteractionDrive::Begin]);
        // Motion further along +X (in world): the translation follows
        // on X alone — Y and Z hold their exact bits (the constraint
        // law: the handle named at the press owns the gesture).
        let target = pixel_of([1.7, 0.5, 0.0]);
        machine.frame(&motion(pointer(target)), EXTENT, EXTENT, &crate_scene());
        let translation = machine.translation();
        assert_eq!(
            translation[1].to_bits(),
            0.0f32.to_bits(),
            "the constrained axis Y holds its exact bits"
        );
        assert_eq!(
            translation[2].to_bits(),
            0.0f32.to_bits(),
            "the constrained axis Z holds its exact bits"
        );
        assert!(
            (translation[0] - 0.5).abs() < 0.05,
            "X moved by the drag's span along the shaft: {translation:?}"
        );
        // The release commits exactly ONE op (the one-op-per-
        // completed-gesture law).
        let outcome = machine.frame(&release(pointer(target)), EXTENT, EXTENT, &crate_scene());
        assert_eq!(outcome.drives, vec![super::InteractionDrive::End]);
        assert_eq!(outcome.commits.len(), 1, "one op per completed gesture");
        assert!(machine.dirty(), "the committed gesture set the dirty flag");
        // The exact-cancellation law, per-handle: Esc mid-gesture
        // restores the exact pre-gesture bits on every axis.
        let mut cancelled = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        cancelled.frame(&press(pointer(center)), EXTENT, EXTENT, &crate_scene());
        cancelled.frame(&release(pointer(center)), EXTENT, EXTENT, &crate_scene());
        cancelled.frame(&press(pointer(shaft)), EXTENT, EXTENT, &crate_scene());
        cancelled.frame(&motion(pointer(target)), EXTENT, EXTENT, &crate_scene());
        let outcome = cancelled.frame(&esc_cancel(), EXTENT, EXTENT, &crate_scene());
        assert!(
            outcome.drives.is_empty(),
            "the cancel clears the frame's drives"
        );
        assert!(cancelled.drag.is_none(), "the cancel ends the gesture");
        assert_eq!(
            cancelled.translation().map(f32::to_bits),
            [0.0f32; 3].map(f32::to_bits),
            "the cancel restores the exact pre-gesture bits"
        );
        assert!(!cancelled.dirty(), "a cancelled gesture is never dirty");
    }

    /// GIZMO-2 WITNESS (the rotation form, machine half): with the
    /// crate selected and the ROTATE mode armed, a press on the Y
    /// RING begins a rotation gesture — the pointer's motion along
    /// the ring adds its wrapped in-plane angle delta to the Euler
    /// Y component (X and Z hold their exact bits), the release
    /// commits exactly ONE Rotate op, and the exact-cancellation
    /// law restores the pre-gesture bits on every triple.
    #[test]
    fn a_press_on_the_y_ring_rotates_the_euler_component() {
        let mut machine = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        let center = pixel_of([0.0, 0.5, 0.0]);
        machine.frame(&press(pointer(center)), EXTENT, EXTENT, &crate_scene());
        machine.frame(&release(pointer(center)), EXTENT, EXTENT, &crate_scene());
        machine.set_gizmo_mode(super::gizmo::GizmoMode::Rotate);
        // The press at the ring's camera-side mid-segment point
        // (52.5°) and the motion a quarter-turn along it (7.5°).
        let ring_press = pixel_of([0.8828, 0.5, 1.1504]);
        let ring_target = pixel_of([1.4377, 0.5, 0.1894]);
        let outcome = machine.frame(&press(pointer(ring_press)), EXTENT, EXTENT, &crate_scene());
        assert!(machine.selected(), "the ring press keeps the selection");
        assert!(
            machine.drag.is_some(),
            "the ring press begins the rotation gesture"
        );
        assert_eq!(outcome.drives, vec![super::InteractionDrive::Begin]);
        machine.frame(
            &motion(pointer(ring_target)),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        let rotation = machine.rotation();
        assert_eq!(
            rotation[0].to_bits(),
            0.0f32.to_bits(),
            "the ring gesture never touches the X component"
        );
        assert_eq!(
            rotation[2].to_bits(),
            0.0f32.to_bits(),
            "the ring gesture never touches the Z component"
        );
        assert!(
            (rotation[1] + std::f32::consts::FRAC_PI_4).abs() < 0.05,
            "the Y component turned by the dragged quarter-turn: {rotation:?}"
        );
        let outcome = machine.frame(
            &release(pointer(ring_target)),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        assert_eq!(outcome.drives, vec![super::InteractionDrive::End]);
        assert_eq!(outcome.commits.len(), 1, "one op per completed gesture");
        assert!(matches!(
            outcome.commits[0],
            super::EditCommit::Rotate {
                before: [0.0, 0.0, 0.0],
                ..
            }
        ));
        assert!(machine.dirty(), "the committed gesture set the dirty flag");
        // The exact-cancellation law on the rotation gesture.
        let mut cancelled = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        cancelled.frame(&press(pointer(center)), EXTENT, EXTENT, &crate_scene());
        cancelled.frame(&release(pointer(center)), EXTENT, EXTENT, &crate_scene());
        cancelled.set_gizmo_mode(super::gizmo::GizmoMode::Rotate);
        cancelled.frame(&press(pointer(ring_press)), EXTENT, EXTENT, &crate_scene());
        cancelled.frame(
            &motion(pointer(ring_target)),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        let outcome = cancelled.frame(&esc_cancel(), EXTENT, EXTENT, &crate_scene());
        assert!(
            outcome.commits.is_empty(),
            "a cancelled gesture mints no op"
        );
        assert_eq!(
            cancelled.rotation().map(f32::to_bits),
            [0.0f32; 3].map(f32::to_bits),
            "the cancel restores the exact pre-gesture rotation bits"
        );
        assert!(!cancelled.dirty(), "a cancelled gesture is never dirty");
    }

    /// GIZMO-2 WITNESS (the scale form + the ratio law): with the
    /// crate selected and the SCALE mode armed, a press on the X
    /// SHAFT begins a scale gesture — the pointer's motion along
    /// the shaft multiplies the axis's factor by the distance ratio
    /// (the other two components hold their exact bits), the
    /// release commits exactly ONE Scale op, and a ratio that would
    /// cross zero HOLDS (the gesture never authors a negative scale
    /// — the inspector's numeric fields remain that door).
    #[test]
    fn a_scale_shaft_gesture_multiplies_the_axis_factor_alone() {
        let mut machine = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        let center = pixel_of([0.0, 0.5, 0.0]);
        machine.frame(&press(pointer(center)), EXTENT, EXTENT, &crate_scene());
        machine.frame(&release(pointer(center)), EXTENT, EXTENT, &crate_scene());
        machine.set_gizmo_mode(super::gizmo::GizmoMode::Scale);
        let shaft = pixel_of([1.2, 0.5, 0.0]);
        let target = pixel_of([1.7, 0.5, 0.0]);
        machine.frame(&press(pointer(shaft)), EXTENT, EXTENT, &crate_scene());
        assert!(
            machine.drag.is_some(),
            "the scale shaft press begins the gesture"
        );
        machine.frame(&motion(pointer(target)), EXTENT, EXTENT, &crate_scene());
        let scale = machine.scale();
        assert_eq!(
            scale[1].to_bits(),
            1.0f32.to_bits(),
            "the scale gesture never touches the Y factor"
        );
        assert_eq!(
            scale[2].to_bits(),
            1.0f32.to_bits(),
            "the scale gesture never touches the Z factor"
        );
        assert!(
            (scale[0] - 1.7 / 1.2).abs() < 0.05,
            "the X factor multiplied by the distance ratio: {scale:?}"
        );
        let outcome = machine.frame(&release(pointer(target)), EXTENT, EXTENT, &crate_scene());
        assert_eq!(outcome.commits.len(), 1, "one op per completed gesture");
        assert!(matches!(
            outcome.commits[0],
            super::EditCommit::Scale {
                before: [1.0, 1.0, 1.0],
                ..
            }
        ));
        // A motion that would carry the ratio past the pivot HOLDS
        // the working scale (never a negative factor from a drag).
        let mut held = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        held.frame(&press(pointer(center)), EXTENT, EXTENT, &crate_scene());
        held.frame(&release(pointer(center)), EXTENT, EXTENT, &crate_scene());
        held.set_gizmo_mode(super::gizmo::GizmoMode::Scale);
        held.frame(&press(pointer(shaft)), EXTENT, EXTENT, &crate_scene());
        // The pointer swings past the pivot to the shaft's mirror
        // side (a negative along-axis coordinate — a negative
        // ratio).
        held.frame(
            &motion(pointer(pixel_of([-1.2, 0.5, 0.0]))),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        assert_eq!(
            held.scale().map(f32::to_bits),
            [1.0f32; 3].map(f32::to_bits),
            "a non-positive ratio holds the working scale"
        );
    }

    /// GIZMO-2 WITNESS (the plane form): with the crate selected,
    /// a press on the XY PLANE SLAB (the slab normal to Z, spanning
    /// the corner between the X and Y shafts) begins a TWO-AXIS
    /// gesture — the pointer's motion in the plane moves the
    /// translation on X and Y alone (Z holds its exact bits), and
    /// the release commits exactly ONE Move op.
    #[test]
    fn a_plane_slab_gesture_moves_two_axes_alone() {
        let mut machine = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        let center = pixel_of([0.0, 0.5, 0.0]);
        machine.frame(&press(pointer(center)), EXTENT, EXTENT, &crate_scene());
        machine.frame(&release(pointer(center)), EXTENT, EXTENT, &crate_scene());
        let slab = pixel_of([0.8, 1.3, 0.0]);
        let target = pixel_of([1.3, 1.8, 0.0]);
        machine.frame(&press(pointer(slab)), EXTENT, EXTENT, &crate_scene());
        assert!(
            machine.drag.is_some(),
            "the plane slab press begins the gesture"
        );
        machine.frame(&motion(pointer(target)), EXTENT, EXTENT, &crate_scene());
        let translation = machine.translation();
        assert_eq!(
            translation[2].to_bits(),
            0.0f32.to_bits(),
            "the plane's normal axis Z holds its exact bits"
        );
        assert!(
            (translation[0] - 0.5).abs() < 0.05 && (translation[1] - 0.5).abs() < 0.05,
            "X and Y moved by the in-plane drag: {translation:?}"
        );
        let outcome = machine.frame(&release(pointer(target)), EXTENT, EXTENT, &crate_scene());
        assert_eq!(outcome.commits.len(), 1, "one op per completed gesture");
        assert!(matches!(outcome.commits[0], super::EditCommit::Move { .. }));
    }

    /// GIZMO-2 WITNESS (the snap battery, machine half): the
    /// configured step quantizes the constrained drag EXACTLY onto
    /// the ladder — the translation grid lands the axis drag on
    /// exact multiples of the step, the rotation step quantizes the
    /// ring's delta onto exact degree multiples, the scale step
    /// lands the factor on its ladder — while the DEFAULT
    /// configuration (the ladder's OFF rungs) keeps the raw mapping
    /// (the pre-Phase-2 drags' own behavior, byte-for-byte).
    #[test]
    fn the_configured_snap_lands_the_constrained_drags_on_the_ladder() {
        // The translation grid: 0.5 m. The same shaft drag that
        // lands off-multiple raw (the pixel round trip's own
        // residue) lands EXACTLY on a multiple snapped.
        let shaft = pixel_of([1.2, 0.5, 0.0]);
        let target = pixel_of([1.7, 0.5, 0.0]);
        let mut raw = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        let mut snapped = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        snapped.set_snap(super::gizmo::SnapConfig {
            translation: 0.5,
            rotation_degrees: 0.0,
            scale: 0.0,
            invert: false,
        });
        for machine in [&mut raw, &mut snapped] {
            let center = pixel_of([0.0, 0.5, 0.0]);
            machine.frame(&press(pointer(center)), EXTENT, EXTENT, &crate_scene());
            machine.frame(&release(pointer(center)), EXTENT, EXTENT, &crate_scene());
            machine.frame(&press(pointer(shaft)), EXTENT, EXTENT, &crate_scene());
            machine.frame(&motion(pointer(target)), EXTENT, EXTENT, &crate_scene());
        }
        let raw_x = raw.translation()[0];
        let snapped_x = snapped.translation()[0];
        assert!(
            raw_x != snapped_x,
            "the raw drag carries the round trip's own residue ({raw_x}); the snapped one does not"
        );
        assert_eq!(
            snapped_x / 0.5,
            (snapped_x / 0.5).round(),
            "the snapped drag lands on an exact grid multiple: {snapped_x}"
        );
        // The momentary invert (Shift held): the configured snap
        // turns OFF for the drag — the raw mapping returns.
        let mut inverted = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        inverted.set_snap(super::gizmo::SnapConfig {
            translation: 0.5,
            rotation_degrees: 0.0,
            scale: 0.0,
            invert: true,
        });
        let center = pixel_of([0.0, 0.5, 0.0]);
        inverted.frame(&press(pointer(center)), EXTENT, EXTENT, &crate_scene());
        inverted.frame(&release(pointer(center)), EXTENT, EXTENT, &crate_scene());
        inverted.frame(&press(pointer(shaft)), EXTENT, EXTENT, &crate_scene());
        inverted.frame(&motion(pointer(target)), EXTENT, EXTENT, &crate_scene());
        assert_eq!(
            inverted.translation()[0].to_bits(),
            raw_x.to_bits(),
            "the inverted snap reproduces the raw mapping's exact bits"
        );
        // The rotation step (15°): the ring's quarter-turn delta
        // quantizes onto exact degree multiples.
        let ring_press = pixel_of([0.8828, 0.5, 1.1504]);
        let ring_target = pixel_of([1.4377, 0.5, 0.1894]);
        let mut rotated = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        rotated.set_snap(super::gizmo::SnapConfig {
            translation: 0.0,
            rotation_degrees: 15.0,
            scale: 0.0,
            invert: false,
        });
        rotated.frame(&press(pointer(center)), EXTENT, EXTENT, &crate_scene());
        rotated.frame(&release(pointer(center)), EXTENT, EXTENT, &crate_scene());
        rotated.set_gizmo_mode(super::gizmo::GizmoMode::Rotate);
        rotated.frame(&press(pointer(ring_press)), EXTENT, EXTENT, &crate_scene());
        rotated.frame(
            &motion(pointer(ring_target)),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        let step = 15.0f32.to_radians();
        assert_eq!(
            rotated.rotation()[1] / step,
            (rotated.rotation()[1] / step).round(),
            "the ring delta quantized onto an exact 15° multiple: {:?}",
            rotated.rotation()
        );
        assert!(
            (rotated.rotation()[1] + std::f32::consts::FRAC_PI_4).abs() < 1e-3,
            "the quarter turn landed on the −45° multiple"
        );
        // The scale ladder (0.25): the factor lands on its rung.
        let mut scaled = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        scaled.set_snap(super::gizmo::SnapConfig {
            translation: 0.0,
            rotation_degrees: 0.0,
            scale: 0.25,
            invert: false,
        });
        scaled.frame(&press(pointer(center)), EXTENT, EXTENT, &crate_scene());
        scaled.frame(&release(pointer(center)), EXTENT, EXTENT, &crate_scene());
        scaled.set_gizmo_mode(super::gizmo::GizmoMode::Scale);
        scaled.frame(&press(pointer(shaft)), EXTENT, EXTENT, &crate_scene());
        scaled.frame(&motion(pointer(target)), EXTENT, EXTENT, &crate_scene());
        assert_eq!(
            scaled.scale()[0] / 0.25,
            (scaled.scale()[0] / 0.25).round(),
            "the scale factor landed on an exact ladder rung: {:?}",
            scaled.scale()
        );
    }

    /// GIZMO-2 WITNESS (the LOCAL frame, machine half): a yawed
    /// object's local X shaft points along world −Z, and the drag
    /// MOVES the object along the HANDLE's direction (the rotated
    /// axis — the parent-space delta is the basis column scaled by
    /// the along-handle distance), never along the parent axis the
    /// handle's index names; the other components hold their bits.
    #[test]
    fn a_local_frame_drag_moves_the_object_along_its_rotated_axis() {
        let mut machine = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        // A quarter yaw: the local X basis column is world −Z.
        machine.restore_rotation([0.0, std::f32::consts::FRAC_PI_2, 0.0]);
        machine.set_gizmo_frame(super::gizmo::GizmoFrame::Local);
        let center = pixel_of([0.0, 0.5, 0.0]);
        machine.frame(&press(pointer(center)), EXTENT, EXTENT, &crate_scene());
        machine.frame(&release(pointer(center)), EXTENT, EXTENT, &crate_scene());
        // The local X shaft occupies pivot + (world −Z)·[0.45, 1.95]:
        // the press 1.2 m along it, the motion 0.5 m further.
        let shaft = pixel_of([0.0, 0.5, -1.2]);
        let target = pixel_of([0.0, 0.5, -1.7]);
        machine.frame(&press(pointer(shaft)), EXTENT, EXTENT, &crate_scene());
        assert!(
            machine.drag.is_some(),
            "the local shaft press begins the gesture"
        );
        machine.frame(&motion(pointer(target)), EXTENT, EXTENT, &crate_scene());
        let translation = machine.translation();
        // The perpendicular components carry the basis computation's
        // own ulp noise (a yawed basis column's X entry is f32
        // cos(π/2) ≈ −4e-8, never an authored zero): the motion is
        // exact along the handle to f32 precision — the world
        // frame's bit-exact skips are the identity basis's own
        // property, not the local frame's.
        assert!(
            translation[0].abs() < 1e-5,
            "the local X drag writes only ulp noise to the parent X component: {translation:?}"
        );
        assert_eq!(
            translation[1].to_bits(),
            0.0f32.to_bits(),
            "Y (the yaw column's authored zero) holds its exact bits"
        );
        assert!(
            (translation[2] + 0.5).abs() < 0.05,
            "the object moved along the handle's world direction (−Z): {translation:?}"
        );
        let outcome = machine.frame(&release(pointer(target)), EXTENT, EXTENT, &crate_scene());
        assert_eq!(outcome.commits.len(), 1, "one op per completed gesture");
    }

    /// WITNESS 3 (cancellation): Esc mid-drag and focus loss mid-drag
    /// both return the crate to the EXACT pre-drag transform (bit
    /// for bit), leave NO dirty flag, and a fresh drag can begin
    /// after a cancellation (m2b's clean-cancel contract).
    #[test]
    fn esc_and_focus_loss_mid_drag_cancel_to_the_exact_pre_drag_transform() {
        for cancel in [esc_cancel(), focus_loss_cancel()] {
            // A drag that starts from a MOVED pre-drag transform (the
            // crate already carries an authored translation — the
            // restart-check shape): the cancel must restore THOSE
            // exact bits, not the layout's starter pose.
            let pre = [1.25, 0.0, -1.5];
            let mut machine = super::EditMachine::new(1, pre, [0.0; 3], [1.0; 3]);
            // The press aims at the MOVED crate's center (local
            // center + the authored translation) — the pick follows
            // the object, not the layout's starter pose.
            let press_pixel = pixel_of([pre[0], 0.5, pre[2]]);
            machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT, &crate_scene());
            let (origin, direction) = viewport::pointer_ray(press_pixel, EXTENT);
            let anchor = viewport::ground_point(origin, direction)
                .expect("the press aims below the horizon");
            let target = pixel_of([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
            machine.frame(&motion(pointer(target)), EXTENT, EXTENT, &crate_scene());
            assert_ne!(
                machine.translation().map(f32::to_bits),
                pre.map(f32::to_bits),
                "the drag moved the crate before the cancel"
            );
            let outcome = machine.frame(&cancel, EXTENT, EXTENT, &crate_scene());
            assert!(outcome.drives.is_empty());
            assert!(machine.drag.is_none(), "the cancel ends the drag");
            assert_eq!(
                machine.translation().map(f32::to_bits),
                pre.map(f32::to_bits),
                "the cancel returns the EXACT pre-drag transform"
            );
            assert!(!machine.dirty(), "a cancelled drag leaves no dirty flag");
            assert!(machine.selected, "the selection survives for the next drag");
            // A fresh drag begins after the cancellation.
            let outcome =
                machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT, &crate_scene());
            assert_eq!(outcome.drives, vec![super::InteractionDrive::Begin]);
            assert!(machine.drag.is_some());
        }
    }

    /// WITNESS 4 (beyond the viewport): out-of-window pointer
    /// coordinates — unclamped, per m2b — do not corrupt the drag:
    /// a below-the-horizon position outside the window keeps
    /// mapping (the crate follows), an above-the-horizon ray holds
    /// the crate in place, an absurd coordinate that overflows the
    /// pinhole arithmetic holds the last finite translation, and
    /// the cancellation path still restores the exact pre-drag
    /// transform from any of those states.
    #[test]
    fn beyond_viewport_pointer_coordinates_keep_the_drag_total() {
        let mut machine = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        let press_pixel = pixel_of([0.0, 0.5, 0.0]);
        machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT, &crate_scene());
        // Out of the window, below the horizon: the honest mapping
        // continues (the drag rides the pointer outside the window).
        let outside = machine.frame(&motion((-40.0, 1000.0)), EXTENT, EXTENT, &crate_scene());
        assert!(
            outside.transform_moved,
            "the drag continues beyond the viewport"
        );
        assert!(machine.translation().iter().all(|value| value.is_finite()));
        let followed = machine.translation().map(f32::to_bits);
        // Above the horizon (the ray never meets the ground ahead):
        // the crate holds — no jump, no corruption.
        let held = machine.frame(&motion((390.0, -50.0)), EXTENT, EXTENT, &crate_scene());
        assert!(
            !held.transform_moved,
            "an above-horizon ray holds the crate"
        );
        assert_eq!(
            machine.translation().map(f32::to_bits),
            followed,
            "the hold is exact"
        );
        // An absurd horizontal coordinate: the pinhole arithmetic
        // overflows to a non-finite ground point; the machine holds
        // the last finite translation rather than authoring state
        // no store could hold.
        let guarded = machine.frame(&motion((3.0e38, 300.0)), EXTENT, EXTENT, &crate_scene());
        assert!(
            !guarded.transform_moved,
            "a non-finite drag result is held, not authored"
        );
        assert!(machine.translation().iter().all(|value| value.is_finite()));
        // The cancellation path still holds from these states.
        machine.frame(&esc_cancel(), EXTENT, EXTENT, &crate_scene());
        assert_eq!(
            machine.translation().map(f32::to_bits),
            [0.0f32; 3].map(f32::to_bits),
            "cancel restores the exact pre-drag transform from beyond the viewport"
        );
        assert!(!machine.dirty());
    }

    /// WITNESS 5 (dirty indicator, machine half): a completed drag
    /// sets dirty; the save clears it; a cancelled drag never sets
    /// it; a click without motion never sets it.
    #[test]
    fn a_completed_drag_sets_dirty_and_only_the_save_clears_it() {
        let press_pixel = pixel_of([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press_pixel, EXTENT);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let target = pixel_of([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        // A cancelled drag never sets it.
        let mut machine = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT, &crate_scene());
        machine.frame(&motion(pointer(target)), EXTENT, EXTENT, &crate_scene());
        machine.frame(&esc_cancel(), EXTENT, EXTENT, &crate_scene());
        machine.frame(
            &release(pointer(press_pixel)),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        assert!(
            !machine.dirty(),
            "a cancelled drag never sets the dirty flag"
        );
        // A completed drag sets it; the save clears it.
        machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT, &crate_scene());
        machine.frame(&motion(pointer(target)), EXTENT, EXTENT, &crate_scene());
        machine.frame(&release(pointer(target)), EXTENT, EXTENT, &crate_scene());
        assert!(machine.dirty());
        machine.mark_saved();
        assert!(!machine.dirty(), "the save clears the dirty flag");
        // A click without motion never sets it.
        machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT, &crate_scene());
        machine.frame(
            &release(pointer(press_pixel)),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        assert!(!machine.dirty());
    }

    /// DETERMINISM (the house pillar): identical pointer sequences
    /// produce identical state — the same bits in the translation,
    /// the same selection, the same dirty flag, the same drives.
    /// No wall clock, no accumulated arithmetic: the frame step is
    /// fixed-order and anchor-derived.
    /// M3 WITNESS (the op-report): a completed drag reports its
    /// pre-drag translation through the outcome — the undo op's
    /// before-value; the op's after is the machine's translation
    /// after the frame — while a cancelled drag, a click without
    /// motion, and motion-only frames report NONE: one entry per
    /// COMPLETED drag, none for a cancelled one (the owner's M3
    /// ruling — the op-stack rides the commit, never the cancel).
    #[test]
    fn a_completed_drag_reports_the_op_and_every_other_frame_reports_none() {
        let press_pixel = pixel_of([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press_pixel, EXTENT);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let target = pixel_of([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        let mut machine = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        // Motion-only frames (the press, the drag in flight) report
        // none.
        machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT, &crate_scene());
        let moved = machine.frame(&motion(pointer(target)), EXTENT, EXTENT, &crate_scene());
        assert!(moved.transform_moved);
        assert!(moved.commits.is_empty(), "a motion frame mints no op");
        // The release commits: the op's before is the pre-drag
        // translation, and the machine now sits at the after.
        let committed = machine.frame(&release(pointer(target)), EXTENT, EXTENT, &crate_scene());
        assert_eq!(committed.drives, vec![super::InteractionDrive::End]);
        let super::EditCommit::Move { before, after, .. } = committed
            .commits
            .first()
            .copied()
            .expect("a completed drag reports its pre-drag translation")
        else {
            panic!("a translation drag's op is a Move pair");
        };
        assert_eq!(
            before, [0.0; 3],
            "the op's before-value is the pre-drag pose"
        );
        assert_eq!(
            after,
            machine.translation(),
            "the op's after-value is the machine's committed pose"
        );
        assert_ne!(
            machine.translation(),
            before,
            "the machine sits at the op's after-value"
        );
        assert!(
            machine.dirty(),
            "the committed edit moved off the saved value"
        );
        // A click without motion reports none — from a SAVED state,
        // so the click's no-edit reads honestly clean (the press
        // aims at the crate's MOVED center: the pick follows the
        // object, not the layout's starter pose).
        machine.mark_saved();
        let moved_center = pixel_of([machine.translation()[0], 0.5, machine.translation()[2]]);
        machine.frame(
            &press(pointer(moved_center)),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        let click = machine.frame(
            &release(pointer(moved_center)),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        assert!(click.commits.is_empty(), "a click is not an edit");
        assert!(
            !machine.dirty(),
            "the working translation never left the saved one"
        );
        // A cancelled drag reports none — pressed at the moved
        // crate's center, dragged toward the walkthrough target,
        // then cancelled: the cancel restores the exact pre-drag
        // bits, so no op and no dirty remain.
        let (origin, direction) = viewport::pointer_ray(moved_center, EXTENT);
        let moved_anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let moved_target = pixel_of([moved_anchor[0] + 1.25, 0.0, moved_anchor[2] - 1.5]);
        machine.frame(
            &press(pointer(moved_center)),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        machine.frame(
            &motion(pointer(moved_target)),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        let cancelled = machine.frame(&esc_cancel(), EXTENT, EXTENT, &crate_scene());
        assert!(cancelled.commits.is_empty(), "a cancelled drag mints no op");
        assert!(!machine.dirty());
    }

    /// M3 WITNESS (the derived dirty flag): the flag compares the
    /// working translation against the last-saved one — a restore
    /// that returns the saved value clears it (the flag can never
    /// lie about unsaved changes), and a committed edit that lands
    /// back ON the saved value never sets it.
    #[test]
    fn the_dirty_flag_compares_working_against_saved() {
        let press_pixel = pixel_of([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press_pixel, EXTENT);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let target = pixel_of([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        let mut machine = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        // A committed edit that returns to the saved translation
        // (drag away, save, drag home) leaves the flag clean: the
        // working state IS the durable state.
        machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT, &crate_scene());
        machine.frame(&motion(pointer(target)), EXTENT, EXTENT, &crate_scene());
        machine.frame(&release(pointer(target)), EXTENT, EXTENT, &crate_scene());
        assert!(machine.dirty());
        machine.mark_saved();
        assert!(!machine.dirty(), "the save cleared the flag");
        let saved_pose = machine.translation();
        // A drag back toward the saved pose lands within the pixel
        // round-trip's own rounding of it — never bit-exact (the
        // press→pixel→ray→ground round trip accumulates f32
        // rounding), and the flag HONESTLY stays set: the residue
        // is a real unsaved difference the save would write. (The
        // bit-exact return is the restore seam's own — undo restores
        // the op's RECORDED before-value, exact by construction.)
        let moved = machine.translation();
        let moved_center = pixel_of([moved[0], 0.5, moved[2]]);
        let (origin, direction) = viewport::pointer_ray(moved_center, EXTENT);
        let home_anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let home = pixel_of([home_anchor[0] - moved[0], 0.0, home_anchor[2] - moved[2]]);
        machine.frame(
            &press(pointer(moved_center)),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        machine.frame(&motion(pointer(home)), EXTENT, EXTENT, &crate_scene());
        let returned = machine.frame(&release(pointer(home)), EXTENT, EXTENT, &crate_scene());
        assert!(
            !returned.commits.is_empty(),
            "the drag home committed an op"
        );
        for axis in 0..3 {
            assert!(
                machine.translation()[axis].abs() < 1e-5,
                "the drag home lands within the round-trip's rounding of the saved pose: {:?}",
                machine.translation()
            );
        }
        // The restore seam (undo/redo and the numeric commit's
        // application) is bit-exact: restoring the saved
        // translation clears the flag, restoring off it sets it.
        machine.restore([9.0, 0.0, -9.0]);
        assert!(machine.dirty(), "an off-saved working translation is dirty");
        machine.restore(saved_pose);
        assert!(
            !machine.dirty(),
            "restoring the saved translation exactly clears the flag"
        );
        // The selection sync seam: the outliner's row click selects;
        // the viewport's displacement clears it.
        machine.select(true);
        assert!(
            machine.selected(),
            "the outliner's row click selects in the viewport"
        );
        machine.select(false);
        assert!(!machine.selected());
    }

    #[test]
    fn identical_pointer_sequences_produce_bit_identical_edits() {
        let drive_all = |machine: &mut super::EditMachine| {
            let press_pixel = pixel_of([0.0, 0.5, 0.0]);
            let (origin, direction) = viewport::pointer_ray(press_pixel, EXTENT);
            let anchor = viewport::ground_point(origin, direction)
                .expect("the press aims below the horizon");
            machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT, &crate_scene());
            for step in 1..4 {
                let point = [
                    anchor[0] + 0.4 * step as f32,
                    0.0,
                    anchor[2] - 0.5 * step as f32,
                ];
                machine.frame(
                    &motion(pointer(pixel_of(point))),
                    EXTENT,
                    EXTENT,
                    &crate_scene(),
                );
            }
            machine.frame(&esc_cancel(), EXTENT, EXTENT, &crate_scene());
            machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT, &crate_scene());
            machine.frame(
                &motion(pointer(pixel_of([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]))),
                EXTENT,
                EXTENT,
                &crate_scene(),
            );
            machine.frame(
                &release(pointer(pixel_of([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]))),
                EXTENT,
                EXTENT,
                &crate_scene(),
            );
        };
        let mut first = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        let mut second = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        drive_all(&mut first);
        drive_all(&mut second);
        assert_eq!(
            first.translation().map(f32::to_bits),
            second.translation().map(f32::to_bits)
        );
        assert_eq!(
            (first.selected, first.dirty(), first.drag.is_none()),
            (true, true, true)
        );
        assert_eq!(
            (second.selected, second.dirty(), second.drag.is_none()),
            (true, true, true)
        );
    }

    /// The m2b never-fight contract (machine half): the drag begins
    /// only when the viewport OWNS keyboard/text focus — a press on
    /// the crate while another consumer owns focus (or nobody does)
    /// still selects, but no pending interaction begins.
    #[test]
    fn the_drag_begins_only_when_the_viewport_owns_focus() {
        for owner in [None, Some(PATH_FIELD)] {
            let mut machine = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
            let snapshot = InputSnapshot {
                pointer_position: Some(pointer(pixel_of([0.0, 0.5, 0.0]))),
                focus_owner: owner,
                mouse_pressed: vec![MouseButton::Left],
                ..Default::default()
            };
            let outcome = machine.frame(&snapshot, EXTENT, EXTENT, &crate_scene());
            assert!(
                outcome.drives.is_empty(),
                "a non-owner cannot begin the pending interaction"
            );
            assert!(machine.selected, "selection is the viewport's own state");
            assert!(machine.drag.is_none());
        }
    }

    /// The pointer is SDL window POINTS: a HiDPI frame (extent twice
    /// the logical size) drives the same world ray from the SAME
    /// point coordinates — points are resolution-independent, so a
    /// world position's point is its LOGICAL-size pixel, and the
    /// machine's extent/logical conversion doubles it against the
    /// 2× framebuffer (the ratio the hub's `button_at`
    /// established).
    #[test]
    fn hidpi_points_drive_the_same_world_ray() {
        let press_pixel = pixel_of([0.0, 0.5, 0.0]);
        let target_pixel = pixel_of([1.25, 0.0, -1.5]);
        let mut hidpi = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        // The same POINTS (the logical-size pixels), against the
        // doubled renderer extent: the machine converts through
        // the extent/logical ratio before building the ray.
        hidpi.frame(
            &press(pointer(press_pixel)),
            (1560, 920),
            EXTENT,
            &crate_scene(),
        );
        hidpi.frame(
            &motion(pointer(target_pixel)),
            (1560, 920),
            EXTENT,
            &crate_scene(),
        );
        hidpi.frame(
            &release(pointer(target_pixel)),
            (1560, 920),
            EXTENT,
            &crate_scene(),
        );
        let mut uniform = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        uniform.frame(&press(pointer(press_pixel)), EXTENT, EXTENT, &crate_scene());
        uniform.frame(
            &motion(pointer(target_pixel)),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        uniform.frame(
            &release(pointer(target_pixel)),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        assert_eq!(
            hidpi.translation().map(f32::to_bits),
            uniform.translation().map(f32::to_bits),
            "points convert through the extent/logical ratio to the same world ray"
        );
    }

    // ═══════════════ FA-18: poll-partition-independent gestures ═══════════════

    fn edge_press(pixel: [f32; 2]) -> InputEdge {
        edge_press_focus(pixel, Some(VIEWPORT))
    }

    fn edge_press_focus(pixel: [f32; 2], focus_owner: Option<FocusOwner>) -> InputEdge {
        InputEdge::Press {
            button: MouseButton::Left,
            position: pointer(pixel),
            focus_owner,
        }
    }

    fn edge_motion(pixel: [f32; 2]) -> InputEdge {
        InputEdge::Motion {
            position: pointer(pixel),
            focus_owner: Some(VIEWPORT),
        }
    }

    fn edge_release(pixel: [f32; 2]) -> InputEdge {
        InputEdge::Release {
            button: MouseButton::Left,
            position: pointer(pixel),
            focus_owner: Some(VIEWPORT),
        }
    }

    /// One ordered-edge snapshot (the production shape): the final
    /// `pointer_position` is the last positioned edge, exactly as the
    /// shell's projection carries it.
    fn edges_frame(
        edges: Vec<InputEdge>,
        focus_owner: Option<FocusOwner>,
        cancelled: bool,
    ) -> InputSnapshot {
        let pointer_position = edges.iter().rev().find_map(|edge| match *edge {
            InputEdge::Motion { position, .. }
            | InputEdge::Press { position, .. }
            | InputEdge::Release { position, .. } => Some(position),
            InputEdge::FocusLost | InputEdge::Cancel => None,
        });
        InputSnapshot {
            input_edges: edges,
            pointer_position,
            focus_owner,
            cancelled,
            ..Default::default()
        }
    }

    /// The FA-18 fixture: press at the crate center, two ordered
    /// motions, and a release at a DIFFERENT position (the release
    /// must never be applied to the translation).
    fn gesture_edges() -> (Vec<InputEdge>, [f32; 2], [f32; 2]) {
        let press_pixel = pixel_of([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press_pixel, EXTENT);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let first = pixel_of([anchor[0] + 0.5, 0.0, anchor[2] - 0.25]);
        let second = pixel_of([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        let release = pixel_of([anchor[0] - 0.5, 0.0, anchor[2] + 0.5]);
        (
            vec![
                edge_press(press_pixel),
                edge_motion(first),
                edge_motion(second),
                edge_release(release),
            ],
            first,
            second,
        )
    }

    /// Runs one partition and returns (translation bits, selected,
    /// drag-in-flight, dirty, commits, flattened drives).
    #[allow(clippy::type_complexity)]
    fn run_partition(
        groups: &[Vec<InputEdge>],
    ) -> (
        [u32; 3],
        bool,
        bool,
        bool,
        Vec<super::EditCommit>,
        Vec<super::InteractionDrive>,
    ) {
        let mut machine = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        let mut commits = Vec::<super::EditCommit>::new();
        let mut drives = Vec::new();
        for edges in groups {
            let outcome = machine.frame(
                &edges_frame(edges.clone(), Some(VIEWPORT), false),
                EXTENT,
                EXTENT,
                &crate_scene(),
            );
            commits.extend(outcome.commits);
            drives.extend(outcome.drives);
        }
        (
            machine.translation().map(f32::to_bits),
            machine.selected,
            machine.drag.is_some(),
            machine.dirty(),
            commits,
            drives,
        )
    }

    /// FA-18 WITNESS (the audit's replay): one ordered press/move/
    /// release sequence produces the SAME final edit whether it
    /// arrives in one poll, many polls, or split across polls — the
    /// selected state, translation bits, drag-in-flight, dirty flag,
    /// commits and interaction drives all agree, and the release
    /// position is never applied.
    #[test]
    fn fa18_the_same_ordered_gesture_is_identical_across_poll_partitions() {
        let (edges, first, second) = gesture_edges();
        let one = run_partition(std::slice::from_ref(&edges));
        let many = run_partition(&[
            vec![edges[0]],
            vec![edges[1]],
            vec![edges[2]],
            vec![edges[3]],
        ]);
        let split = run_partition(&[vec![edges[0], edges[1]], vec![edges[2], edges[3]]]);
        assert_eq!(one, many, "one poll vs many polls");
        assert_eq!(one, split, "one poll vs split polls");
        // The one completed gesture is one edit (the release
        // position never entered the translation).
        assert_eq!(one.4.len(), 1, "one completed gesture, one edit");
        assert!(
            matches!(
                one.4[0],
                super::EditCommit::Move {
                    before: [0.0, 0.0, 0.0],
                    ..
                }
            ),
            "the op's before is the pre-drag pose"
        );
        let expected = expected_translation([0.0; 3], pixel_of([0.0, 0.5, 0.0]), second);
        assert_eq!(one.0, expected.map(f32::to_bits));
        assert_ne!(
            one.0,
            expected_translation([0.0; 3], pixel_of([0.0, 0.5, 0.0]), first).map(f32::to_bits)
        );
        assert!(one.1, "the crate is selected");
        assert!(!one.2, "the drag is not in flight after the release");
        assert!(one.3, "the committed edit is dirty");
        assert_eq!(
            one.5,
            vec![super::InteractionDrive::Begin, super::InteractionDrive::End],
            "the interaction began and ended exactly once"
        );
    }

    /// FA-18 WITNESS (the audit's exact defect): a press and release
    /// in the SAME first snapshot clears the drag. The old frame
    /// started a drag on the press and never saw the release until
    /// the next poll, leaving `drag_in_flight=true`.
    #[test]
    fn fa18_a_press_and_release_in_one_snapshot_clears_the_drag() {
        let press_pixel = pixel_of([0.0, 0.5, 0.0]);
        let mut machine = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        let outcome = machine.frame(
            &edges_frame(
                vec![edge_press(press_pixel), edge_release(press_pixel)],
                Some(VIEWPORT),
                false,
            ),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        assert!(machine.selected, "the press selected the crate");
        assert!(
            !machine.drag.is_some(),
            "the immediate release cleared the drag"
        );
        assert!(outcome.commits.is_empty(), "a click is not an edit");
        assert!(
            !machine.dirty(),
            "a click leaves the saved state clean
        "
        );
        assert_eq!(
            outcome.drives,
            vec![super::InteractionDrive::Begin, super::InteractionDrive::End],
            "the interaction began and ended within the one snapshot"
        );
    }

    /// FA-18 WITNESS (cancel ordering and focus loss): a release
    /// BEFORE the cancel is a completed edit; a release AFTER the
    /// cancel is a cancelled drag — in one poll and across polls the
    /// final selected/translation/dirty/drag state agrees, and a
    /// focus-loss cancel restores the exact pre-drag bits.
    #[test]
    fn fa18_cancel_and_focus_loss_keep_their_ordered_semantics() {
        let (edges, _first, second) = gesture_edges();
        let release = edges[3];
        let cancel = InputEdge::Cancel;
        // The release precedes the cancel: the gesture commits.
        let release_first = run_partition(&[vec![edges[0], edges[1], edges[2], release, cancel]]);
        // The cancel precedes the release: no commit, exact restore.
        let cancel_first = run_partition(&[vec![edges[0], edges[1], edges[2], cancel, release]]);
        assert_eq!(release_first.4.len(), 1, "release-before-cancel commits");
        assert!(cancel_first.4.is_empty(), "cancel-before-release does not");
        assert_eq!(
            cancel_first.0,
            [0.0f32; 3].map(f32::to_bits),
            "the cancel restored the exact pre-drag bits"
        );
        assert!(!cancel_first.3, "the cancelled drag leaves no dirty flag");
        assert!(!cancel_first.2, "the cancelled drag is not in flight");
        assert!(release_first.3, "the completed edit is dirty");
        // The same ordered events split across polls: identical final
        // state (the drives' per-poll grouping is the only difference,
        // and the shell ends with no pending interaction either way).
        let release_split =
            run_partition(&[vec![edges[0], edges[1], edges[2], release], vec![cancel]]);
        let cancel_split =
            run_partition(&[vec![edges[0], edges[1], edges[2], cancel], vec![release]]);
        assert_eq!(release_first.0, release_split.0);
        assert_eq!(release_first.4, release_split.4);
        assert_eq!(release_first.3, release_split.3);
        assert_eq!(cancel_first.0, cancel_split.0);
        assert_eq!(cancel_first.4, cancel_split.4);
        assert_eq!(cancel_first.3, cancel_split.3);
        // The release position never entered the translation.
        let expected = expected_translation([0.0; 3], pixel_of([0.0, 0.5, 0.0]), second);
        assert_eq!(release_first.0, expected.map(f32::to_bits));
    }

    /// FA-18 WITNESS (motion outside the viewport): an out-of-window
    /// position during the gesture maps exactly as it does in its own
    /// poll — finite, unclamped, and identical across partitions.
    #[test]
    fn fa18_motion_outside_the_viewport_is_partition_independent() {
        let press_pixel = pixel_of([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press_pixel, EXTENT);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let outside = [-40.0, 1000.0];
        let _ = anchor;
        let one = run_partition(&[vec![
            edge_press(press_pixel),
            edge_motion(outside),
            edge_release(outside),
        ]]);
        let split = run_partition(&[
            vec![edge_press(press_pixel)],
            vec![edge_motion(outside)],
            vec![edge_release(outside)],
        ]);
        assert_eq!(one, split);
        assert!(one.0.iter().all(|bits| f32::from_bits(*bits).is_finite()));
        assert_eq!(one.4.len(), 1, "the completed drag is one edit");
    }

    /// FA-18 WITNESS (inspector focus): a press while another
    /// consumer owns focus still selects, but no drag begins and no
    /// edit commits — in one poll or many (the never-fight contract
    /// is a function of the ordered events, not the partition).
    #[test]
    fn fa18_inspector_focus_never_begins_a_drag() {
        let press_pixel = pixel_of([0.0, 0.5, 0.0]);
        let press = edge_press_focus(press_pixel, Some(PATH_FIELD));
        let release = InputEdge::Release {
            button: MouseButton::Left,
            position: pointer(press_pixel),
            focus_owner: Some(PATH_FIELD),
        };
        let edges = vec![press, release];
        let mut one = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        let one_outcome = one.frame(
            &edges_frame(edges.clone(), Some(PATH_FIELD), false),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        let mut split = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        split.frame(
            &edges_frame(vec![edges[0]], Some(PATH_FIELD), false),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        let split_outcome = split.frame(
            &edges_frame(vec![edges[1]], Some(PATH_FIELD), false),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        assert!(
            one.selected && split.selected,
            "selection is the viewport's own"
        );
        assert!(one.drag.is_none() && split.drag.is_none());
        assert!(one_outcome.commits.is_empty() && split_outcome.commits.is_empty());
        assert!(one_outcome.drives.is_empty() && split_outcome.drives.is_empty());
        assert!(!one.dirty() && !split.dirty());
    }

    /// WITNESS (the signed-zero flip, #226's residual in these
    /// surfaces): `f32 ==` equates −0.0 and +0.0, but the wire
    /// writes `to_bits()`, so a flip between the zeros is a REAL
    /// edit — the save bytes differ — and every "did the value
    /// change" decision must read it as moved/dirty. The dirty
    /// flag, the commit gate, and the cancel arm all compare the
    /// bit patterns (the machine's own seams drive the flip).
    #[test]
    fn a_signed_zero_flip_reads_as_moved_and_dirty() {
        let minus_zero = [-0.0f32, 0.0, 0.0];
        let plus_zero = [0.0f32, 0.0, 0.0];
        assert_eq!(
            minus_zero[0].to_bits(),
            plus_zero[0].to_bits() ^ 0x8000_0000,
            "the fixture is a genuine sign-only flip"
        );
        assert_eq!(&minus_zero[1..], &plus_zero[1..]);
        assert!(
            minus_zero == plus_zero,
            "the premise: f32 == equates the signed zeros (the defect's own arithmetic)"
        );
        let mut machine = super::EditMachine::new(1, plus_zero, [0.0; 3], [1.0; 3]);
        assert!(!machine.dirty(), "the fresh machine is clean");
        machine.restore(minus_zero);
        assert!(
            machine.dirty(),
            "a signed-zero flip off the saved pose is a real unsaved edit"
        );
        machine.mark_saved();
        assert!(!machine.dirty(), "the save cleared the flag");
        machine.restore(plus_zero);
        assert!(
            machine.dirty(),
            "the flip back is just as real — the bits differ again"
        );
        machine.restore(minus_zero);
        assert!(!machine.dirty(), "restoring the saved BITS clears it");
        // The commit gate: a drag whose result differs from its
        // pre-drag pose only in a zero's sign COMMITS.
        machine.translation = plus_zero;
        machine.mark_saved();
        machine.drag = Some(super::Drag {
            pre_translation: plus_zero,
            pre_rotation: [0.0; 3],
            pre_scale: [1.0; 3],
            kind: super::DragKind::Free,
            basis: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            pivot: [0.0; 3],
            anchor: super::Anchor::Ground([0.0; 3]),
        });
        machine.translation = minus_zero;
        let committed = machine.frame(
            &release(pointer(pixel_of([0.0, 0.5, 0.0]))),
            EXTENT,
            EXTENT,
            &crate_scene(),
        );
        assert_eq!(committed.drives, vec![super::InteractionDrive::End]);
        assert!(
            !committed.commits.is_empty(),
            "a sign-only flip commits the undo entry — the save bytes differ"
        );
        assert!(
            machine.dirty(),
            "and the flag agrees: the working bits are off the saved ones"
        );
        // The cancel arm's transform_moved: cancelling a drag
        // whose working pose differs from the pre-drag pose only in
        // a zero's sign reports the frame MOVED.
        machine.drag = Some(super::Drag {
            pre_translation: minus_zero,
            pre_rotation: [0.0; 3],
            pre_scale: [1.0; 3],
            kind: super::DragKind::Free,
            basis: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            pivot: [0.0; 3],
            anchor: super::Anchor::Ground([0.0; 3]),
        });
        machine.translation = plus_zero;
        let cancelled = machine.frame(&esc_cancel(), EXTENT, EXTENT, &crate_scene());
        assert!(
            cancelled.transform_moved,
            "the cancel restored flipped bits — the frame moved"
        );
        assert_eq!(
            machine.translation().map(f32::to_bits),
            minus_zero.map(f32::to_bits),
            "the cancel restored the pre-drag bits exactly"
        );
    }

    /// WITNESS (F — the owner's sixth probe, the codex probe
    /// `local_review_snap_zero`): a snapped scale gesture never
    /// zeroes an axis or flips its sign — the FINAL SNAPPED RESULT
    /// is the checked value (the ratio guard alone misses the snap
    /// rounding onto the zero rung), and a gesture that would
    /// produce one HOLDS the last valid scale (the working triple
    /// unchanged, no commit, no dirty flag — the gesture stays live
    /// and resumes when the pointer recovers). At the base tree the
    /// scale-1.0 drag from the shaft coordinate 1.2 to 0.35 landed
    /// the working scale at `[0, 1, 1]` — a zero scale authored
    /// through a gesture.
    #[test]
    fn p0e2_f_a_snapped_scale_gesture_holds_the_last_valid_scale_at_zero() {
        let mut machine = super::EditMachine::new(1, [0.0; 3], [0.0; 3], [1.0; 3]);
        machine.set_snap(super::gizmo::SnapConfig {
            translation: 0.0,
            rotation_degrees: 0.0,
            scale: 1.0,
            invert: false,
        });
        machine.set_gizmo_mode(super::gizmo::GizmoMode::Scale);
        let center = pixel_of([0.0, 0.5, 0.0]);
        machine.frame(&press(pointer(center)), EXTENT, EXTENT, &crate_scene());
        machine.frame(&release(pointer(center)), EXTENT, EXTENT, &crate_scene());
        // The shaft press at the coordinate 1.2, the drag to 0.35:
        // the factor 0.2916… snaps onto the zero rung of the 1.0
        // ladder — the gesture must HOLD the last valid scale.
        let shaft = pixel_of([1.2, 0.5, 0.0]);
        let target = pixel_of([0.35, 0.5, 0.0]);
        machine.frame(&press(pointer(shaft)), EXTENT, EXTENT, &crate_scene());
        assert!(
            machine.drag.is_some(),
            "the shaft press began the scale gesture"
        );
        machine.frame(&motion(pointer(target)), EXTENT, EXTENT, &crate_scene());
        assert!(
            machine.scale()[0] > 0.0,
            "the snapped gesture held the last valid scale (never zero): {:?}",
            machine.scale()
        );
        assert_eq!(
            machine.scale()[0].to_bits(),
            1.0f32.to_bits(),
            "the held scale is the pre-gesture value (the motion applied nothing)"
        );
        // The release commits NOTHING (the gesture produced no
        // change — a held gesture is not an edit), and the working
        // triple stays clean.
        let outcome = machine.frame(&release(pointer(target)), EXTENT, EXTENT, &crate_scene());
        assert!(
            outcome.commits.is_empty(),
            "the held gesture committed no scale op"
        );
        assert!(!machine.dirty(), "the held gesture left no dirty flag");
        // The positive control: a drag whose snapped result lands on
        // a REAL rung still applies (the guard refuses exactly the
        // zero and sign-flip shapes, never the ladder itself).
        let doubled = pixel_of([2.4, 0.5, 0.0]);
        machine.frame(&press(pointer(shaft)), EXTENT, EXTENT, &crate_scene());
        assert!(machine.drag.is_some());
        machine.frame(&motion(pointer(doubled)), EXTENT, EXTENT, &crate_scene());
        assert_eq!(
            machine.scale()[0].to_bits(),
            2.0f32.to_bits(),
            "the doubled drag landed on the 2.0 rung of the ladder"
        );
    }
}
