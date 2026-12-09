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
//! a committed drag reports its pre-drag translation through
//! [`EditOutcome::committed`] so the hub mints the ONE undo entry
//! per completed drag (a cancelled drag reports none — the
//! op-stack rides the commit, never the cancel); the outliner's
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
//! drag's button-up commits wherever the pointer is.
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

use engine_shell::{FocusOwner, InputSnapshot, MouseButton};

use super::viewport;

/// The viewport's focus-ownership identity — the m2b witness pair's
/// viewport constant, minted here for production (the shell never
/// reads the id back; no other consumer mints 1).
pub(super) const VIEWPORT: FocusOwner = FocusOwner::new(1);

/// Bit-exact translation equality — the edit machine's "did the
/// value change" law, the save paths' own form (the #224 hotfix's
/// `translations_bit_identical` in `service.rs`, mirrored here
/// while that PR rides an open branch: MIRRORED, not forked — the
/// law is ONE law, and the step-2 composition unifies the two
/// spellings into one app-visible seam when the hotfix lands).
/// `f32 ==` equates −0.0 and +0.0, but the wire writes `to_bits()`:
/// a signed-zero flip is a REAL edit (the save bytes differ, the
/// undo history must record it) — never an honest "not moved". The
/// dirty flag, the frame's `translation_moved`, and the commit
/// condition (the undo entry's own gate) all compare the bit
/// patterns — the same identity the encoder writes.
fn translations_bit_identical(before: &[f32; 3], after: &[f32; 3]) -> bool {
    before[0].to_bits() == after[0].to_bits()
        && before[1].to_bits() == after[1].to_bits()
        && before[2].to_bits() == after[2].to_bits()
}

/// What the hub must drive through `ShellApp`'s passthroughs after a
/// frame — the shell owns the ONE pending interaction, the machine
/// only decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum InteractionDrive {
    /// Nothing to arbitrate this frame.
    None,
    /// A drag began: the viewport claims the pending interaction
    /// (`ShellApp::begin_interaction`).
    Begin,
    /// The drag committed at button-up: the pending interaction
    /// ends with no cancel edge (`ShellApp::end_interaction`).
    End,
}

/// One frame's decisions: the interaction drive, whether the
/// working translation moved (the hub rebuilds the world-layer
/// crate and the view when it did), and — M3 — the op a COMMITTED
/// drag mints: the pre-drag translation (the op's before-value;
/// the after is the machine's translation after the frame). `None`
/// on cancel, click, and motion-only frames: a cancelled drag
/// creates NO undo entry (the owner's M3 ruling — the op-stack
/// rides the commit, never the cancel).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct EditOutcome {
    pub drive: InteractionDrive,
    pub translation_moved: bool,
    pub committed: Option<[f32; 3]>,
}

/// One ground-plane drag in flight.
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
    /// The comparison is BIT-EXACT (see [`translations_bit_identical`]):
    /// a signed-zero flip changes the save bytes, so it is dirty —
    /// never an `f32 ==` that would read it clean.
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

    /// Steps the machine one frame, fixed-order: the cancel edge
    /// first (a cancelled frame restores any in-flight drag to its
    /// exact pre-drag bits and never begins a new interaction),
    /// then the drag in flight (a release commits it — one undo
    /// entry iff it moved, the M3 ruling; pointer motion re-derives
    /// the translation from the anchor), then a fresh press (the
    /// camera-ray pick selects, and under the viewport's ownership
    /// begins the drag; a press elsewhere displaces the selection).
    pub(super) fn frame(
        &mut self,
        snapshot: &InputSnapshot,
        extent: (u32, u32),
        logical: (u32, u32),
    ) -> EditOutcome {
        let before = self.translation;
        let mut drive = InteractionDrive::None;
        // The cancel edge: the m2b contract delivered exactly one
        // edge for the aborted interaction — restore and stop. A
        // cancelled frame never begins a new interaction (the
        // aborting cause already passed the shell's arbitration;
        // nothing in flight survives it).
        if snapshot.cancelled {
            if let Some(drag) = self.drag.take() {
                self.translation = drag.pre_drag;
            }
            return EditOutcome {
                drive,
                translation_moved: !translations_bit_identical(&self.translation, &before),
                // A cancelled drag creates NO undo entry (the
                // owner's M3 ruling) — the cancel already restored
                // the exact pre-drag bits.
                committed: None,
            };
        }
        // The pointer's renderer pixels; None until a positioned
        // event or on a zero-sized frame (the machine stays total).
        let pixel = snapshot
            .pointer_position
            .and_then(|position| pointer_pixels(position, extent, logical));
        if let Some(drag) = self.drag.take() {
            if snapshot.mouse_released.contains(&MouseButton::Left) {
                // Commit at button-up: the drag ends with no cancel
                // edge; it is an edit only if the crate moved — the
                // SAME bit-exact condition that sets the dirty flag
                // and now mints the ONE undo entry per completed
                // drag (the owner's M3 ruling). BIT-EXACT (see
                // [`translations_bit_identical`]): a signed-zero
                // flip between the drag result and the pre-drag
                // pose is a REAL edit — the save bytes differ — so
                // it commits an undo entry, never an `f32 ==` that
                // would strand the edit outside the history. The
                // dirty flag itself derives from working-vs-saved.
                let committed = (!translations_bit_identical(&self.translation, &drag.pre_drag))
                    .then_some(drag.pre_drag);
                drive = InteractionDrive::End;
                return EditOutcome {
                    drive,
                    translation_moved: !translations_bit_identical(&self.translation, &before),
                    committed,
                };
            } else {
                if let Some(pixel) = pixel {
                    let (origin, direction) = viewport::pointer_ray(pixel, extent);
                    if let Some(point) = viewport::ground_point(origin, direction) {
                        let candidate = [
                            drag.pre_drag[0] + (point[0] - drag.anchor[0]),
                            drag.pre_drag[1],
                            drag.pre_drag[2] + (point[2] - drag.anchor[2]),
                        ];
                        // The one finiteness guard: an unclamped
                        // pointer can overflow the pinhole
                        // arithmetic to a non-finite ground point —
                        // hold the last finite translation rather
                        // than authoring state no store could hold.
                        if candidate.iter().all(|coordinate| coordinate.is_finite()) {
                            self.translation = candidate;
                        }
                    }
                }
                self.drag = Some(drag);
            }
        } else if snapshot.mouse_pressed.contains(&MouseButton::Left)
            && let Some(pixel) = pixel
        {
            let (origin, direction) = viewport::pointer_ray(pixel, extent);
            if viewport::ray_hits_crate(origin, direction, self.translation) {
                self.selected = true;
                // The drag is the shell's ONE pending interaction:
                // it begins only under the viewport's ownership
                // (m2b's never-fight contract — the hub re-asserts
                // ownership each frame on the project screen).
                // Selection itself is the viewport's own state and
                // needs no arbitration.
                if snapshot.focus_owner == Some(VIEWPORT)
                    && let Some(anchor) = viewport::ground_point(origin, direction)
                {
                    self.drag = Some(Drag {
                        pre_drag: self.translation,
                        anchor,
                    });
                    drive = InteractionDrive::Begin;
                }
            } else {
                self.selected = false;
            }
        }
        EditOutcome {
            drive,
            translation_moved: !translations_bit_identical(&self.translation, &before),
            // Only a committed drag mints an op (the release arm
            // above); every other frame — motion, click, press,
            // idle — carries none.
            committed: None,
        }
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
    use engine_shell::{FocusOwner, InputSnapshot, MouseButton};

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
        assert_eq!(outcome.drive, super::InteractionDrive::Begin);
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
        assert_eq!(outcome.drive, super::InteractionDrive::End);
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
            assert_eq!(outcome.drive, super::InteractionDrive::None);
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
            assert_eq!(outcome.drive, super::InteractionDrive::Begin);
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
        assert!(moved.committed.is_none(), "a motion frame mints no op");
        // The release commits: the op's before is the pre-drag
        // translation, and the machine now sits at the after.
        let committed = machine.frame(&release(pointer(target)), EXTENT, EXTENT);
        assert_eq!(committed.drive, super::InteractionDrive::End);
        let before = committed
            .committed
            .expect("a completed drag reports its pre-drag translation");
        assert_eq!(
            before, [0.0; 3],
            "the op's before-value is the pre-drag pose"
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
        assert!(click.committed.is_none(), "a click is not an edit");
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
        assert!(
            cancelled.committed.is_none(),
            "a cancelled drag mints no op"
        );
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
            returned.committed.is_some(),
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
            assert_eq!(
                outcome.drive,
                super::InteractionDrive::None,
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

    /// WITNESS (the signed-zero flip, the #224 hotfix's residual in
    /// these surfaces — RED at base): `f32 ==` equates −0.0 and
    /// +0.0, but the wire writes `to_bits()`, so a flip between the
    /// zeros is a REAL edit — the save bytes differ — and every
    /// "did the value change" decision must read it as moved/dirty.
    /// At the base tree the dirty flag read CLEAN on a flipped
    /// working translation, and a drag whose result differed from
    /// its pre-drag pose only in a zero's sign committed NO undo
    /// entry — a real revision stranded outside the history (the
    /// flag itself never gated `save_project`, so no data loss; the
    /// indicator and the undo entry were the lies). All three sites
    /// now compare the bit patterns (the machine's own seams drive
    /// the flip deterministically: `restore` writes the working
    /// translation, and the battery can construct the in-flight
    /// drag directly).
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
        // The dirty flag: a restored flip off the saved pose is
        // dirty (RED at base: == read it clean), the save clears
        // it, and restoring the flipped value back clears it too —
        // the flag tracks the BITS, never an approximation of them.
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
        // The commit condition (the undo entry's gate): a drag in
        // flight whose result differs from its pre-drag pose only
        // in a zero's sign COMMITS — the undo history must hold the
        // real edit (RED at base: == stranded it with no entry).
        // The working translation is written directly (the drag
        // arithmetic's own placement of the frame's result — the
        // battery places the machine in the state the rounding can
        // produce; the witness pins the DECISION law, not the
        // arithmetic).
        machine.translation = plus_zero;
        machine.mark_saved();
        machine.drag = Some(super::Drag {
            pre_drag: plus_zero,
            anchor: [0.0; 3],
        });
        machine.translation = minus_zero;
        let committed = machine.frame(&release(pointer(pixel_of([0.0, 0.5, 0.0]))), EXTENT, EXTENT);
        assert_eq!(committed.drive, super::InteractionDrive::End);
        assert!(
            committed.committed.is_some(),
            "a sign-only flip commits the undo entry — the save bytes differ"
        );
        assert!(
            machine.dirty(),
            "and the flag agrees: the working bits are off the saved ones"
        );
        // The cancel arm's translation_moved: cancelling a drag
        // whose working pose differs from the pre-drag pose only in
        // a zero's sign reports the frame MOVED (RED at base: ==
        // reported nothing moved).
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
