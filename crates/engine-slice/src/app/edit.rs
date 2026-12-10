//! The M2 interactive durable edit: the selection / ground-plane
//! drag / cancellation / dirty state machine (EDITOR-ROADMAP M2
//! stage C).
//!
//! WHAT THIS MODULE OWNS: the edit machine that turns
//! [`InputSnapshot`] values — the m2b shell input extensions — into
//! scene-edit decisions for the editor room's one authored object.
//! Pure CPU: no window, no renderer, no wall clock; the same frame
//! step runs inside the hub's loop and inside the battery below.
//! The camera math it consumes (pointer→ray, ground-plane
//! intersection, crate pick) lives in [`super::viewport`] beside
//! the camera that authors it; this module is the DECISION layer.
//!
//! THE GIZMO FORM (the recorded M2 choice, flagged for the owner's
//! morning review): a GROUND-PLANE TRANSLATION drag. With the crate
//! selected, button-held + pointer motion maps to a world XZ delta
//! through the camera — the screen-space pointer ray intersects the
//! floor's walking surface (y = 0, the crate's base plane; its
//! bottom-centre pivot makes the base the translation), and the
//! crate's translation follows `pre-drag + (ground now − ground at
//! press)` so the grabbed point stays under the cursor. The drag
//! derives from the ANCHOR every frame (never accumulated), so the
//! same pointer path yields bit-identical translations and
//! cancellation restores the EXACT pre-drag bits. The mapping is
//! NOT bounded to the room footprint — the save path
//! ([`super::ProjectService::move_object`]) validates finiteness and
//! nothing else, and this stage adds no silent validation; the one
//! guard the machine keeps is that the authored translation stays
//! FINITE (an unclamped pointer can overflow the pinhole
//! arithmetic; a non-finite drag result holds the last finite
//! translation rather than authoring state no store could hold).
//! A pointer ray that never meets the ground (above the horizon —
//! looking level or up) holds the crate in place: the drag stays
//! live and resumes when the pointer dips below the horizon again.
//! M3's inspector extends this form exactly as planned (numeric
//! transform fields beside the gizmo); no speculative 3-axis
//! handle widget (the engineering-priorities law, priority 8).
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
//! crate to the exact pre-drag transform and leaves NO dirty flag,
//! and a fresh drag can begin immediately after (m2b's
//! clean-cancel contract).
//!
//! THE M3 EXTENSIONS (EDITOR-ROADMAP M3): the dirty flag now
//! DERIVES from the working translation against the last-saved one
//! (undo/redo can restore the saved state, and the flag must never
//! lie about unsaved changes — a stale dirty after an undo that
//! returned to the saved translation would be exactly that lie);
//! a committed drag reports its (before, after) pair through
//! [`EditOutcome::commits`] so the hub mints the ONE undo entry per
//! completed drag (a cancelled drag reports none — the op-stack
//! rides the commit, never the cancel); the outliner's
//! row click writes the machine's selection ([`EditMachine::select`],
//! the sync ruling — selecting in either place selects in both);
//! and undo/redo/numeric commits write the working translation
//! through [`EditMachine::restore`], refusing while a drag is in
//! flight ([`EditMachine::drag_in_flight`]) — the interaction in
//! progress owns the working state. The pointer half of the
//! never-fight contract lives in the hub's loop: a press over an
//! interactive HUD surface (button, outliner row, inspector field
//! or panel) is consumed by the HUD and dropped from the machine's
//! view of the frame's snapshot; the summary band stays
//! non-interactive so the crate behind it remains directly
//! draggable (the m2c form); releases are never suppressed — a
//! drag's button-up commits wherever the pointer is. The ordered
//! [`InputEdge`] stream carries the press/motion/release sequence
//! (and its cancellation position) exactly as SDL delivered it, so
//! a gesture's outcome does not depend on how polls partition it.
//!
//! THE DIRTY FLAG is authored state, never time: it compares the
//! working translation against the translation at the last save
//! ([`EditMachine::mark_saved`]). A committed drag or numeric edit
//! that lands off the saved value sets it; the hub's save clears
//! it; a cancelled drag never leaves the saved value (the cancel
//! restores the exact pre-drag bits); and an undo or redo that
//! returns the working translation to the saved value clears it —
//! a reopened project starts clean. Every one of these
//! "did the value change" decisions — the dirty flag, the frame's
//! `translation_moved`, and the commit condition that gates the
//! undo entry — is BIT-EXACT ([`translations_bit_identical`], the
//! save paths' own law): `f32 ==` equates −0.0 and +0.0, but the
//! wire writes `to_bits()`, so a signed-zero flip is a real edit
//! (the save bytes differ) and must read as moved/dirty — never an
//! equality a stale save or a missing undo entry could hide
//! behind.

use engine_shell::{FocusOwner, InputEdge, InputSnapshot, MouseButton};

use super::scene::translations_bit_identical;
use super::viewport;

/// The viewport's focus-ownership identity — the m2b witness pair's
/// viewport constant, minted here for production (the shell never
/// reads the id back; no other consumer mints 1).
pub(super) const VIEWPORT: FocusOwner = FocusOwner::new(1);

/// What the hub must drive through `ShellApp`'s passthroughs after a
/// frame — the shell owns the ONE pending interaction, the machine
/// only decides.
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
/// the working translation moved (the hub rebuilds the world-layer
/// crate and the view when it did), and — M3 — the ops the
/// COMMITTED drags mint: each completed gesture's (before, after)
/// pair, in event order. A cancelled drag creates NO undo entry
/// (the owner's M3 ruling — the op-stack rides the commit, never
/// the cancel).
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct EditOutcome {
    /// The shell interaction transitions this frame, in order. A
    /// frame can contain several (press/release/press), so the hub
    /// replays them in order rather than collapsing to one.
    pub drives: Vec<InteractionDrive>,
    pub translation_moved: bool,
    /// Every completed drag's (before, after) pair, in order — one
    /// undo entry per completed gesture that MOVED, even when
    /// several complete inside one poll. A press/release with no
    /// motion records none (a click is not an edit).
    pub commits: Vec<([f32; 3], [f32; 3])>,
}

/// One ground-plane drag in flight.
#[derive(Clone)]
struct Drag {
    /// The transform a cancel must restore bit-exactly.
    pre_drag: [f32; 3],
    /// The walking-surface point under the press — the anchor every
    /// frame's translation derives from (never accumulated).
    anchor: [f32; 3],
}

/// The selection / drag / cancellation / dirty state machine for
/// the editor room's one authored object. Created at project open
/// from the durable translation; consumed once per frame with the
/// polled [`InputSnapshot`] and the window's pixel/logical extents.
#[derive(Clone)]
pub(super) struct EditMachine {
    translation: [f32; 3],
    /// The translation at the last save (M3): the dirty flag derives
    /// from working-vs-saved — an undo or redo that returns the
    /// working translation to the saved one honestly clears it, and
    /// a committed edit that lands back on the saved value honestly
    /// never sets it (see the module doc's M3 paragraph).
    saved: [f32; 3],
    selected: bool,
    drag: Option<Drag>,
    /// Whether a FocusLost marker has been replayed in the current
    /// frame/probe. Presses after it use the hub's post-poll owner
    /// (the partition-independent answer for a press after a reset).
    focus_reset_seen: bool,
}

impl EditMachine {
    /// The editor state for a freshly opened project: the working
    /// translation IS the durable one — clean, nothing selected, no
    /// drag in flight.
    pub(super) fn new(translation: [f32; 3]) -> Self {
        Self {
            translation,
            saved: translation,
            selected: false,
            drag: None,
            focus_reset_seen: false,
        }
    }

    /// Starts a per-event PROBE frame (the run loop's draggability
    /// shadow): the probe mirrors the next replay's per-frame reset
    /// without touching the durable/working state.
    pub(super) fn begin_probe_frame(&mut self) {
        self.focus_reset_seen = false;
    }

    /// Replays `edges` into this probe machine exactly as `frame`
    /// would (same per-edge focus rule, same cancel/motion/release
    /// transitions), so the run loop can arm the shell's
    /// prospective-drag state from what the real replay will do.
    pub(super) fn probe_edges(
        &mut self,
        edges: &[InputEdge],
        focus_after_poll: Option<FocusOwner>,
        extent: (u32, u32),
        logical: (u32, u32),
    ) {
        let snapshot = InputSnapshot {
            focus_owner_after_poll: focus_after_poll,
            ..Default::default()
        };
        let mut sink = EditOutcome::default();
        for edge in edges {
            self.apply_edge(edge, &snapshot, extent, logical, &mut sink);
        }
    }

    /// The WORKING authored translation — what the crate renders at
    /// on the world layer and what the hub's save writes through
    /// `ProjectService::move_object`.
    pub(super) fn translation(&self) -> [f32; 3] {
        self.translation
    }

    /// The dirty flag: a committed edit the save has not written.
    /// M3 derives it from the working translation against the
    /// last-saved one (authored state, never time): a committed
    /// drag or numeric edit that moves off the saved value sets it,
    /// the save clears it, a cancelled drag never leaves the saved
    /// value, and an undo/redo that RESTORES the saved translation
    /// clears it — the flag can never lie about unsaved changes.
    pub(super) fn dirty(&self) -> bool {
        !translations_bit_identical(&self.translation, &self.saved)
    }

    /// The hub's save succeeded: the working translation became
    /// durable, so the dirty flag clears.
    pub(super) fn mark_saved(&mut self) {
        self.saved = self.translation;
    }

    /// Whether the crate is selected (the viewport's pick state —
    /// the camera-ray press sets it, a press elsewhere displaces
    /// it, and M3's outliner row click selects it too: selecting in
    /// either place selects in both, the sync ruling).
    pub(super) fn selected(&self) -> bool {
        self.selected
    }

    /// The outliner's selection write (the sync ruling's panel
    /// half): a row click selects the object in the viewport too.
    /// Selection only ARMS authoring here — a drag still begins on
    /// a press through the crate's world bounds, exactly as m2c.
    pub(super) fn select(&mut self, selected: bool) {
        self.selected = selected;
    }

    /// Whether a drag is in flight — the working translation's
    /// current owner. Undo, redo, and the inspector's numeric
    /// commit refuse while a drag holds it (the never-fight
    /// contract's state half: the interaction in progress owns the
    /// working translation until it commits or cancels).
    pub(super) fn drag_in_flight(&self) -> bool {
        self.drag.is_some()
    }

    /// Restores the working translation — the undo/redo application
    /// and the inspector's numeric commit both write through here,
    /// so every committed mutation of the working state routes
    /// through ONE seam (the m2c finiteness discipline: the callers
    /// author only finite values a store could hold). Callers must
    /// first refuse while a drag is in flight ([`Self::drag_in_flight`]).
    pub(super) fn restore(&mut self, translation: [f32; 3]) {
        self.translation = translation;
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
    /// then press, then release.
    pub(super) fn frame(
        &mut self,
        snapshot: &InputSnapshot,
        extent: (u32, u32),
        logical: (u32, u32),
    ) -> EditOutcome {
        let mut outcome = EditOutcome {
            drives: Vec::new(),
            translation_moved: false,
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
        self.focus_reset_seen = false;
        let mut saw_cancel = false;
        for edge in &snapshot.input_edges {
            if matches!(edge, InputEdge::Cancel) {
                saw_cancel = true;
            }
            self.apply_edge(edge, snapshot, extent, logical, &mut outcome);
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

    /// Applies one ordered edge to the machine (the shared step of
    /// the real frame replay and the run loop's per-event
    /// draggability probe). The probe reuses the same transition, so
    /// its `drag_in_flight` is exactly what the replay will do.
    fn apply_edge(
        &mut self,
        edge: &InputEdge,
        snapshot: &InputSnapshot,
        extent: (u32, u32),
        logical: (u32, u32),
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
                    snapshot.focus_owner_after_poll.or(snapshot.focus_owner)
                } else {
                    focus_owner
                };
                self.press(position, effective, extent, logical, outcome);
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

    /// One positioned press: the camera-ray pick selects, and under
    /// the supplied focus owner begins the drag (the never-fight
    /// contract's state half). The owner is the one recorded at the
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
        outcome: &mut EditOutcome,
    ) {
        if self.drag.is_some() {
            return;
        }
        let Some(pixel) = pointer_pixels(position, extent, logical) else {
            return;
        };
        let (origin, direction) = viewport::pointer_ray(pixel, extent);
        if viewport::ray_hits_crate(origin, direction, self.translation) {
            self.selected = true;
            if focus_owner == Some(VIEWPORT)
                && let Some(anchor) = viewport::ground_point(origin, direction)
            {
                self.drag = Some(Drag {
                    pre_drag: self.translation,
                    anchor,
                });
                outcome.drives.push(InteractionDrive::Begin);
            }
        } else {
            self.selected = false;
        }
    }

    /// One positioned motion: re-derives the translation from the
    /// drag's anchor (never accumulated), holding the last finite
    /// translation when the ray misses the ground or overflows.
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
        let pre_drag = drag.pre_drag;
        let anchor = drag.anchor;
        let Some(pixel) = pointer_pixels(position, extent, logical) else {
            return;
        };
        let (origin, direction) = viewport::pointer_ray(pixel, extent);
        if let Some(point) = viewport::ground_point(origin, direction) {
            let candidate = [
                pre_drag[0] + (point[0] - anchor[0]),
                pre_drag[1],
                pre_drag[2] + (point[2] - anchor[2]),
            ];
            if candidate.iter().all(|coordinate| coordinate.is_finite())
                && !translations_bit_identical(&self.translation, &candidate)
            {
                self.translation = candidate;
                outcome.translation_moved = true;
            }
        }
    }

    /// One positioned release: commits the drag at the CURRENT
    /// translation (the release position is never applied — the
    /// pre-FA-18 release arm's exact semantics) and records one
    /// (before, after) edit iff the gesture moved. A release with no
    /// drag is a no-op (a click after a cancel, a foreign button).
    fn release(&mut self, outcome: &mut EditOutcome) {
        if let Some(drag) = self.drag.take() {
            let after = self.translation;
            if !translations_bit_identical(&after, &drag.pre_drag) {
                outcome.commits.push((drag.pre_drag, after));
            }
            outcome.drives.push(InteractionDrive::End);
        }
    }

    /// The cancel edge: restore the exact pre-drag bits and clear
    /// the frame's pending drives (the shell's pending interaction
    /// was already cleared at the event that raised the edge — a
    /// begin replayed after this point would be a phantom). Completed
    /// commits earlier in the same ordered stream stay committed:
    /// they are edits the user finished before the cancel.
    fn cancel_frame(&mut self, outcome: &mut EditOutcome) {
        if let Some(drag) = self.drag.take()
            && !translations_bit_identical(&self.translation, &drag.pre_drag)
        {
            self.translation = drag.pre_drag;
            outcome.translation_moved = true;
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

#[cfg(test)]
mod tests {
    use super::VIEWPORT;
    use crate::app::viewport;
    use engine_shell::{
        Event, FocusOwner, InputEdge, InputSnapshot, InputState, KeyModifiers, Keycode,
        MouseButton, MouseState, WindowEvent,
    };

    /// The window the battery drives: the hub's menu size, renderer
    /// pixels == SDL points (logical == extent), aspect 780/460.
    const EXTENT: (u32, u32) = (780, 460);
    /// A foreign focus consumer — the m2b witness pair's path-field
    /// identity, minted here to prove the machine refuses to drag
    /// while another consumer owns keyboard/text focus.
    const PATH_FIELD: FocusOwner = FocusOwner::new(2);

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
        let mut machine = super::EditMachine::new([0.0; 3]);
        // A press on the wall top (the m2a pick battery's own miss
        // point): selects nothing.
        machine.frame(&press(pointer(pixel_of([0.0, 2.8, -4.1]))), EXTENT, EXTENT);
        assert!(!machine.selected, "a press elsewhere selects nothing");
        assert!(machine.drag.is_none());
        // The press through the crate's center selects — and with the
        // viewport owning focus, begins the drag (the gizmo form).
        let press_pixel = pixel_of([0.0, 0.5, 0.0]);
        let outcome = machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT);
        assert!(machine.selected, "the ray through the crate selects it");
        assert!(machine.drag.is_some());
        assert_eq!(outcome.drives, vec![super::InteractionDrive::Begin]);
        // A click (release without motion) commits with no move.
        machine.frame(&release(pointer(press_pixel)), EXTENT, EXTENT);
        assert!(machine.selected, "selection survives the release");
        assert!(machine.drag.is_none());
        assert!(!machine.dirty(), "a click is not an edit");
        // Empty frames — no positioned events at all — keep it.
        machine.frame(&InputSnapshot::default(), EXTENT, EXTENT);
        machine.frame(&motion(pointer(press_pixel)), EXTENT, EXTENT);
        assert!(machine.selected, "selection survives frames");
        // A later press elsewhere displaces it.
        machine.frame(&press(pointer(pixel_of([0.0, 2.8, -4.1]))), EXTENT, EXTENT);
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
        let mut machine = super::EditMachine::new([0.0; 3]);
        let press_pixel = pixel_of([0.0, 0.5, 0.0]);
        machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT);
        // The layout's framed walkthrough edit as the drag target:
        // the ground point 1.25 m +X, 1.5 m −Z from the press.
        let (origin, direction) = viewport::pointer_ray(press_pixel, EXTENT);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let target = pixel_of([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        let moved = machine.frame(&motion(pointer(target)), EXTENT, EXTENT);
        assert!(moved.translation_moved, "pointer motion moves the crate");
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
        let mut staged = super::EditMachine::new([0.0; 3]);
        staged.frame(&press(pointer(press_pixel)), EXTENT, EXTENT);
        let middle = pixel_of([anchor[0] + 0.6, 0.0, anchor[2] - 0.7]);
        staged.frame(&motion(pointer(middle)), EXTENT, EXTENT);
        staged.frame(&motion(pointer(target)), EXTENT, EXTENT);
        assert_eq!(
            staged.translation().map(f32::to_bits),
            machine.translation().map(f32::to_bits),
            "the drag derives from the anchor, never accumulated motion"
        );
        // The release commits the move: dirty, no drive left pending.
        let outcome = machine.frame(&release(pointer(target)), EXTENT, EXTENT);
        assert_eq!(outcome.drives, vec![super::InteractionDrive::End]);
        assert!(machine.drag.is_none());
        assert!(machine.dirty(), "a completed drag sets the dirty flag");
        assert!(!outcome.translation_moved);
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
            let mut machine = super::EditMachine::new(pre);
            // The press aims at the MOVED crate's center (local
            // center + the authored translation) — the pick follows
            // the object, not the layout's starter pose.
            let press_pixel = pixel_of([pre[0], 0.5, pre[2]]);
            machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT);
            let (origin, direction) = viewport::pointer_ray(press_pixel, EXTENT);
            let anchor = viewport::ground_point(origin, direction)
                .expect("the press aims below the horizon");
            let target = pixel_of([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
            machine.frame(&motion(pointer(target)), EXTENT, EXTENT);
            assert_ne!(
                machine.translation().map(f32::to_bits),
                pre.map(f32::to_bits),
                "the drag moved the crate before the cancel"
            );
            let outcome = machine.frame(&cancel, EXTENT, EXTENT);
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
            let outcome = machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT);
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
        let mut machine = super::EditMachine::new([0.0; 3]);
        let press_pixel = pixel_of([0.0, 0.5, 0.0]);
        machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT);
        // Out of the window, below the horizon: the honest mapping
        // continues (the drag rides the pointer outside the window).
        let outside = machine.frame(&motion((-40.0, 1000.0)), EXTENT, EXTENT);
        assert!(
            outside.translation_moved,
            "the drag continues beyond the viewport"
        );
        assert!(machine.translation().iter().all(|value| value.is_finite()));
        let followed = machine.translation().map(f32::to_bits);
        // Above the horizon (the ray never meets the ground ahead):
        // the crate holds — no jump, no corruption.
        let held = machine.frame(&motion((390.0, -50.0)), EXTENT, EXTENT);
        assert!(
            !held.translation_moved,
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
        let guarded = machine.frame(&motion((3.0e38, 300.0)), EXTENT, EXTENT);
        assert!(
            !guarded.translation_moved,
            "a non-finite drag result is held, not authored"
        );
        assert!(machine.translation().iter().all(|value| value.is_finite()));
        // The cancellation path still holds from these states.
        machine.frame(&esc_cancel(), EXTENT, EXTENT);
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
        let mut machine = super::EditMachine::new([0.0; 3]);
        machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT);
        machine.frame(&motion(pointer(target)), EXTENT, EXTENT);
        machine.frame(&esc_cancel(), EXTENT, EXTENT);
        machine.frame(&release(pointer(press_pixel)), EXTENT, EXTENT);
        assert!(
            !machine.dirty(),
            "a cancelled drag never sets the dirty flag"
        );
        // A completed drag sets it; the save clears it.
        machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT);
        machine.frame(&motion(pointer(target)), EXTENT, EXTENT);
        machine.frame(&release(pointer(target)), EXTENT, EXTENT);
        assert!(machine.dirty());
        machine.mark_saved();
        assert!(!machine.dirty(), "the save clears the dirty flag");
        // A click without motion never sets it.
        machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT);
        machine.frame(&release(pointer(press_pixel)), EXTENT, EXTENT);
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
        let mut machine = super::EditMachine::new([0.0; 3]);
        // Motion-only frames (the press, the drag in flight) report
        // none.
        machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT);
        let moved = machine.frame(&motion(pointer(target)), EXTENT, EXTENT);
        assert!(moved.translation_moved);
        assert!(moved.commits.is_empty(), "a motion frame mints no op");
        // The release commits: the op's before is the pre-drag
        // translation, and the machine now sits at the after.
        let committed = machine.frame(&release(pointer(target)), EXTENT, EXTENT);
        assert_eq!(committed.drives, vec![super::InteractionDrive::End]);
        let (before, after) = committed
            .commits
            .first()
            .copied()
            .expect("a completed drag reports its pre-drag translation");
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
        machine.frame(&press(pointer(moved_center)), EXTENT, EXTENT);
        let click = machine.frame(&release(pointer(moved_center)), EXTENT, EXTENT);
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
        machine.frame(&press(pointer(moved_center)), EXTENT, EXTENT);
        machine.frame(&motion(pointer(moved_target)), EXTENT, EXTENT);
        let cancelled = machine.frame(&esc_cancel(), EXTENT, EXTENT);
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
        let mut machine = super::EditMachine::new([0.0; 3]);
        // A committed edit that returns to the saved translation
        // (drag away, save, drag home) leaves the flag clean: the
        // working state IS the durable state.
        machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT);
        machine.frame(&motion(pointer(target)), EXTENT, EXTENT);
        machine.frame(&release(pointer(target)), EXTENT, EXTENT);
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
        machine.frame(&press(pointer(moved_center)), EXTENT, EXTENT);
        machine.frame(&motion(pointer(home)), EXTENT, EXTENT);
        let returned = machine.frame(&release(pointer(home)), EXTENT, EXTENT);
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
            machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT);
            for step in 1..4 {
                let point = [
                    anchor[0] + 0.4 * step as f32,
                    0.0,
                    anchor[2] - 0.5 * step as f32,
                ];
                machine.frame(&motion(pointer(pixel_of(point))), EXTENT, EXTENT);
            }
            machine.frame(&esc_cancel(), EXTENT, EXTENT);
            machine.frame(&press(pointer(press_pixel)), EXTENT, EXTENT);
            machine.frame(
                &motion(pointer(pixel_of([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]))),
                EXTENT,
                EXTENT,
            );
            machine.frame(
                &release(pointer(pixel_of([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]))),
                EXTENT,
                EXTENT,
            );
        };
        let mut first = super::EditMachine::new([0.0; 3]);
        let mut second = super::EditMachine::new([0.0; 3]);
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
            let mut machine = super::EditMachine::new([0.0; 3]);
            let snapshot = InputSnapshot {
                pointer_position: Some(pointer(pixel_of([0.0, 0.5, 0.0]))),
                focus_owner: owner,
                mouse_pressed: vec![MouseButton::Left],
                ..Default::default()
            };
            let outcome = machine.frame(&snapshot, EXTENT, EXTENT);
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
        let mut hidpi = super::EditMachine::new([0.0; 3]);
        // The same POINTS (the logical-size pixels), against the
        // doubled renderer extent: the machine converts through
        // the extent/logical ratio before building the ray.
        hidpi.frame(&press(pointer(press_pixel)), (1560, 920), EXTENT);
        hidpi.frame(&motion(pointer(target_pixel)), (1560, 920), EXTENT);
        hidpi.frame(&release(pointer(target_pixel)), (1560, 920), EXTENT);
        let mut uniform = super::EditMachine::new([0.0; 3]);
        uniform.frame(&press(pointer(press_pixel)), EXTENT, EXTENT);
        uniform.frame(&motion(pointer(target_pixel)), EXTENT, EXTENT);
        uniform.frame(&release(pointer(target_pixel)), EXTENT, EXTENT);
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
        Vec<([f32; 3], [f32; 3])>,
        Vec<super::InteractionDrive>,
    ) {
        let mut machine = super::EditMachine::new([0.0; 3]);
        let mut commits = Vec::new();
        let mut drives = Vec::new();
        for edges in groups {
            let outcome = machine.frame(
                &edges_frame(edges.clone(), Some(VIEWPORT), false),
                EXTENT,
                EXTENT,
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
        assert_eq!(one.4[0].0, [0.0; 3], "the op's before is the pre-drag pose");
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
        let mut machine = super::EditMachine::new([0.0; 3]);
        let outcome = machine.frame(
            &edges_frame(
                vec![edge_press(press_pixel), edge_release(press_pixel)],
                Some(VIEWPORT),
                false,
            ),
            EXTENT,
            EXTENT,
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
        let mut one = super::EditMachine::new([0.0; 3]);
        let one_outcome = one.frame(
            &edges_frame(edges.clone(), Some(PATH_FIELD), false),
            EXTENT,
            EXTENT,
        );
        let mut split = super::EditMachine::new([0.0; 3]);
        split.frame(
            &edges_frame(vec![edges[0]], Some(PATH_FIELD), false),
            EXTENT,
            EXTENT,
        );
        let split_outcome = split.frame(
            &edges_frame(vec![edges[1]], Some(PATH_FIELD), false),
            EXTENT,
            EXTENT,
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

    // ═══════════════ FA-18: the integrated shell→editor battery ═══════════════

    fn sdl_motion(x: f32, y: f32) -> Event {
        Event::MouseMotion {
            timestamp: 0,
            window_id: 0,
            which: 0,
            mousestate: MouseState::from_sdl_state(0),
            x,
            y,
            xrel: 0.0,
            yrel: 0.0,
        }
    }

    fn sdl_down(x: f32, y: f32) -> Event {
        Event::MouseButtonDown {
            timestamp: 0,
            window_id: 0,
            which: 0,
            mouse_btn: MouseButton::Left,
            clicks: 1,
            x,
            y,
        }
    }

    fn sdl_up(x: f32, y: f32) -> Event {
        Event::MouseButtonUp {
            timestamp: 0,
            window_id: 0,
            which: 0,
            mouse_btn: MouseButton::Left,
            clicks: 1,
            x,
            y,
        }
    }

    fn sdl_escape() -> Event {
        Event::KeyDown {
            timestamp: 0,
            window_id: 0,
            keycode: Some(Keycode::Escape),
            scancode: None,
            keymod: KeyModifiers::empty(),
            repeat: false,
            which: 0,
            raw: 0,
        }
    }

    fn sdl_focus_lost() -> Event {
        Event::Window {
            timestamp: 0,
            window_id: 0,
            win_event: WindowEvent::FocusLost,
        }
    }

    /// The integrated path: the REAL shell edge stream (InputState)
    /// feeds the REAL edit machine, and the machine's drives are
    /// applied back to the shell's pending-interaction slot exactly
    /// where `hub::run` applies them (after the poll). The hub's
    /// focus re-assert is mirrored too.
    fn run_integrated(groups: &[Vec<Event>]) -> IntegratedResult {
        run_integrated_with_focus(groups, Some(VIEWPORT))
    }

    /// The integrated path with a chosen initial focus owner (the
    /// non-draggable-focus counterexample uses a non-viewport one).
    fn run_integrated_with_focus(
        groups: &[Vec<Event>],
        initial_focus: Option<FocusOwner>,
    ) -> IntegratedResult {
        let mut input = InputState::new();
        input.set_focus_restore_owner(Some(VIEWPORT));
        input.set_focus_owner(initial_focus);
        let mut machine = super::EditMachine::new([0.0; 3]);
        // The run loop's draggability shadow: the same edges, the
        // same transitions, armed per event so a same-poll cancel
        // cause sees exactly what the replay will do.
        let mut probe = machine.clone();
        let mut commits = Vec::new();
        let mut edges = Vec::new();
        let mut cancelled_any = false;
        for events in groups {
            probe.begin_probe_frame();
            let mut seen = 0usize;
            for event in events {
                input.process(event);
                let post_poll_owner = Some(input.focus_owner().unwrap_or(VIEWPORT));
                let new_len = {
                    let all = input.input_edges();
                    probe.probe_edges(&all[seen..], post_poll_owner, EXTENT, EXTENT);
                    all.len()
                };
                input.set_prospective_drag(probe.drag_in_flight());
                seen = new_len;
            }
            let mut snapshot = input.poll();
            cancelled_any |= snapshot.cancelled;
            edges.extend(snapshot.input_edges.iter().copied());
            // The hub's project-screen re-assert (run.rs): an empty
            // focus slot returns to the viewport before the edit
            // replay, and the replay is told that post-poll owner.
            if input.focus_owner().is_none() {
                input.set_focus_owner(Some(VIEWPORT));
            }
            snapshot.focus_owner_after_poll = input.focus_owner();
            let outcome = machine.frame(&snapshot, EXTENT, EXTENT);
            for drive in &outcome.drives {
                match drive {
                    super::InteractionDrive::Begin => {
                        input.begin_interaction(VIEWPORT);
                    }
                    super::InteractionDrive::End => {
                        input.end_interaction(VIEWPORT);
                    }
                }
            }
            commits.extend(outcome.commits);
            // The shadow and the real replay must agree (the
            // prospective arm is only as good as this equality).
            assert_eq!(
                (probe.translation(), probe.drag_in_flight(), probe.selected),
                (
                    machine.translation(),
                    machine.drag_in_flight(),
                    machine.selected
                ),
                "the draggability shadow tracks the real replay"
            );
        }
        let tail = input.poll();
        IntegratedResult {
            selected: machine.selected,
            translation: machine.translation().map(f32::to_bits),
            drag: machine.drag.is_some(),
            dirty: machine.dirty(),
            commits,
            edges,
            cancelled_any,
            pending: tail.pending_interaction,
        }
    }

    #[derive(Debug, PartialEq)]
    struct IntegratedResult {
        selected: bool,
        translation: [u32; 3],
        drag: bool,
        dirty: bool,
        commits: Vec<([f32; 3], [f32; 3])>,
        /// The concatenated ordered edge stream across all polls —
        /// the partition-independence witness (one poll's stream
        /// must equal many polls' concatenation).
        edges: Vec<InputEdge>,
        cancelled_any: bool,
        pending: Option<FocusOwner>,
    }

    /// FA-18 BLOCKER (a), integrated: Press+Motion+Esc in ONE poll
    /// must cancel exactly like Press+Motion | Esc in two. Before
    /// the fix the shell dropped the Esc (its pending slot was not
    /// armed until after the poll), so the one-poll drag survived.
    #[test]
    fn fa18_integrated_press_motion_escape_in_one_poll_cancels_like_split_polls() {
        let press = pixel_of([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press, EXTENT);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let target = pixel_of([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        let one = run_integrated(&[vec![
            sdl_down(press[0], press[1]),
            sdl_motion(target[0], target[1]),
            sdl_escape(),
        ]]);
        let split = run_integrated(&[
            vec![
                sdl_down(press[0], press[1]),
                sdl_motion(target[0], target[1]),
            ],
            vec![sdl_escape()],
        ]);
        assert_eq!(one, split, "one poll vs split polls");
        assert!(one.selected, "the press selected the crate");
        assert!(!one.drag, "the same-poll Esc cancelled the drag");
        assert!(!one.dirty, "the cancel restored the pre-drag bits");
        assert!(one.commits.is_empty(), "a cancelled drag mints no op");
        assert!(one.cancelled_any, "the cancel edge was delivered");
        assert_eq!(one.pending, None, "no pending interaction survives");
    }

    /// FA-18 BLOCKER (b), integrated: Press+Motion+Release+FocusLost
    /// in ONE poll commits exactly like the split polls — the press
    /// ran under the focus owner that was live AT ITS EVENT
    /// POSITION, and the release happened before the cancel.
    #[test]
    fn fa18_integrated_release_before_focus_loss_commits_like_split_polls() {
        let press = pixel_of([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press, EXTENT);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let target = pixel_of([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        let one = run_integrated(&[vec![
            sdl_down(press[0], press[1]),
            sdl_motion(target[0], target[1]),
            sdl_up(target[0], target[1]),
            sdl_focus_lost(),
        ]]);
        let split = run_integrated(&[
            vec![
                sdl_down(press[0], press[1]),
                sdl_motion(target[0], target[1]),
                sdl_up(target[0], target[1]),
            ],
            vec![sdl_focus_lost()],
        ]);
        assert_eq!(one, split, "one poll vs split polls");
        assert_eq!(one.commits.len(), 1, "the release committed the drag");
        assert!(one.dirty, "the committed edit is dirty");
        assert!(!one.drag, "the drag completed");
        assert!(!one.cancelled_any, "the release ended it before focus loss");
        assert_eq!(one.pending, None);
    }

    /// FA-18 BLOCKER (b) counterpart, integrated: focus loss BEFORE
    /// the release cancels — in one poll and across polls — while
    /// the release-before-loss case above stays a commit.
    #[test]
    fn fa18_integrated_focus_loss_before_release_cancels_like_split_polls() {
        let press = pixel_of([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press, EXTENT);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let target = pixel_of([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        let one = run_integrated(&[vec![
            sdl_down(press[0], press[1]),
            sdl_motion(target[0], target[1]),
            sdl_focus_lost(),
            sdl_up(target[0], target[1]),
        ]]);
        let split = run_integrated(&[
            vec![
                sdl_down(press[0], press[1]),
                sdl_motion(target[0], target[1]),
            ],
            vec![sdl_focus_lost(), sdl_up(target[0], target[1])],
        ]);
        assert_eq!(one, split, "one poll vs split polls");
        assert!(one.commits.is_empty(), "the cancel preceded the release");
        assert!(!one.dirty, "the cancel restored the pre-drag bits");
        assert!(!one.drag);
        assert!(one.cancelled_any);
        assert_eq!(one.pending, None);
    }

    /// FA-18 ordering control, integrated: an Esc BEFORE the press
    /// cancels nothing — the prospective marker is position-scoped,
    /// not a poll-wide poison. One poll and split polls agree.
    #[test]
    fn fa18_integrated_escape_before_the_press_leaves_the_gesture_intact() {
        let press = pixel_of([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press, EXTENT);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let target = pixel_of([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        let one = run_integrated(&[vec![
            sdl_escape(),
            sdl_down(press[0], press[1]),
            sdl_motion(target[0], target[1]),
            sdl_up(target[0], target[1]),
        ]]);
        let split = run_integrated(&[
            vec![sdl_escape()],
            vec![
                sdl_down(press[0], press[1]),
                sdl_motion(target[0], target[1]),
                sdl_up(target[0], target[1]),
            ],
        ]);
        assert_eq!(one, split, "one poll vs split polls");
        assert_eq!(one.commits.len(), 1, "the later gesture committed");
        assert!(!one.cancelled_any, "an idle Esc is not a cancel edge");
        assert!(one.dirty);
        assert_eq!(one.pending, None);
    }

    /// FA-18 focus re-acquisition, integrated: a press AFTER a
    /// same-poll focus reset runs under the owner the hub
    /// re-establishes after the poll — exactly as if it had arrived
    /// in a later poll. The per-edge focus owner alone would miss
    /// this (the slot is empty at the event); the FocusLost marker
    /// plus the post-poll owner closes the partition gap.
    #[test]
    fn fa18_integrated_press_after_focus_loss_uses_the_reasserted_owner() {
        let press = pixel_of([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press, EXTENT);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let target = pixel_of([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        let one = run_integrated(&[vec![
            sdl_down(press[0], press[1]),
            sdl_motion(target[0], target[1]),
            sdl_focus_lost(),
            sdl_up(target[0], target[1]),
            sdl_down(press[0], press[1]),
            sdl_motion(target[0], target[1]),
            sdl_up(target[0], target[1]),
        ]]);
        let split = run_integrated(&[
            vec![
                sdl_down(press[0], press[1]),
                sdl_motion(target[0], target[1]),
                sdl_focus_lost(),
                sdl_up(target[0], target[1]),
            ],
            vec![
                sdl_down(press[0], press[1]),
                sdl_motion(target[0], target[1]),
                sdl_up(target[0], target[1]),
            ],
        ]);
        assert_eq!(one, split, "one poll vs split polls");
        assert_eq!(
            one.commits.len(),
            1,
            "the post-reset press committed under the re-asserted owner"
        );
        assert!(one.dirty);
        assert!(!one.drag);
        assert_eq!(one.pending, None);
    }

    /// FA-18 round-2 counterexample, integrated: a press that CANNOT
    /// become a drag (a ray miss) plus Esc must produce NO Cancel
    /// marker and no `cancelled` flag — in one poll and split polls.
    /// The draggability shadow arms the prospective state only when
    /// the real replay would begin a drag, so the ignored press
    /// leaves no phantom cancellation behind.
    #[test]
    fn fa18_integrated_a_ray_miss_press_does_not_arm_a_cancel() {
        let miss = pixel_of([0.0, 2.8, -4.1]);
        let (origin, direction) = viewport::pointer_ray(miss, EXTENT);
        assert!(
            viewport::ground_point(origin, direction).is_some(),
            "the miss fixture is a valid ground-plane ray"
        );
        let one = run_integrated(&[vec![
            sdl_down(miss[0], miss[1]),
            sdl_motion(miss[0], miss[1]),
            sdl_escape(),
        ]]);
        let split = run_integrated(&[
            vec![sdl_down(miss[0], miss[1]), sdl_motion(miss[0], miss[1])],
            vec![sdl_escape()],
        ]);
        assert_eq!(one, split, "one poll vs split polls");
        assert!(
            !one.edges
                .iter()
                .any(|edge| matches!(edge, InputEdge::Cancel)),
            "an ignored press emits no Cancel marker"
        );
        assert!(!one.cancelled_any, "an ignored press cancels nothing");
        assert!(!one.selected, "the ray missed the crate");
        assert!(!one.drag);
        assert!(!one.dirty);
        assert_eq!(one.pending, None);
    }

    /// FA-18 round-2 counterexample, focus half: a press while a
    /// non-viewport consumer owns focus cannot begin a drag, so its
    /// same-poll Esc is equally inert — in one poll and split polls.
    #[test]
    fn fa18_integrated_a_non_viewport_focus_press_does_not_arm_a_cancel() {
        let press = pixel_of([0.0, 0.5, 0.0]);
        let one = run_integrated_with_focus(
            &[vec![sdl_down(press[0], press[1]), sdl_escape()]],
            Some(PATH_FIELD),
        );
        let split = run_integrated_with_focus(
            &[vec![sdl_down(press[0], press[1])], vec![sdl_escape()]],
            Some(PATH_FIELD),
        );
        assert_eq!(one, split, "one poll vs split polls");
        assert!(
            !one.edges
                .iter()
                .any(|edge| matches!(edge, InputEdge::Cancel)),
            "a non-owner press emits no Cancel marker"
        );
        assert!(!one.cancelled_any, "a non-owner press cancels nothing");
        assert!(one.selected, "selection is the viewport's own state");
        assert!(!one.drag);
        assert_eq!(one.pending, None);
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
        let mut machine = super::EditMachine::new(plus_zero);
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
            pre_drag: plus_zero,
            anchor: [0.0; 3],
        });
        machine.translation = minus_zero;
        let committed = machine.frame(&release(pointer(pixel_of([0.0, 0.5, 0.0]))), EXTENT, EXTENT);
        assert_eq!(committed.drives, vec![super::InteractionDrive::End]);
        assert!(
            !committed.commits.is_empty(),
            "a sign-only flip commits the undo entry — the save bytes differ"
        );
        assert!(
            machine.dirty(),
            "and the flag agrees: the working bits are off the saved ones"
        );
        // The cancel arm's translation_moved: cancelling a drag
        // whose working pose differs from the pre-drag pose only in
        // a zero's sign reports the frame MOVED.
        machine.drag = Some(super::Drag {
            pre_drag: minus_zero,
            anchor: [0.0; 3],
        });
        machine.translation = plus_zero;
        let cancelled = machine.frame(&esc_cancel(), EXTENT, EXTENT);
        assert!(
            cancelled.translation_moved,
            "the cancel restored flipped bits — the frame moved"
        );
        assert_eq!(
            machine.translation().map(f32::to_bits),
            minus_zero.map(f32::to_bits),
            "the cancel restored the pre-drag bits exactly"
        );
    }
}
