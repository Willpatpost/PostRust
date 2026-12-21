//! The human half of the SHARED sign-bind command.
//!
//! The bind form is the project screen's modal sub-state in exactly the
//! import flow's shape (see [`super::import`]): while it is live the form
//! owns the keyboard, Enter commits, Esc discards, and every other
//! gesture waits. What it commits is the ONE shared command the scripted
//! client also drives — `ProjectService::bind_sign` — binding an
//! EXISTING registered sign identity (a cooked-texture content hash, the
//! product's own observable identity for a sign) to an object through the
//! assignment door.
//!
//! The target object is the outliner's stable selection, falling back to
//! the document's first object (the import flow's P0-EDITOR-2
//! address-the-selection law), so the human and the scripted client bind
//! the SAME object by the SAME rule; the sign identity is the SAME
//! `AssetRef` the `--app bind-sign` arm carries. The command's typed
//! refusals (a malformed identity, a missing object, an unregistered
//! sign) surface in the error line and the form stays live — the
//! last working composition and the last active binding are exactly what
//! they were (the append either commits whole or not at all).
use super::{BindPresetState, Hub, PathField, ProjectScreen, Screen};
use crate::app::scene::{AssetKind, AssetRef};
use engine_persist::hash::Hash;

impl Hub {
    /// Opens the bind form — the modal sign-identity entry. Gated to the
    /// editor exactly as the import form is: a live play session, an
    /// in-flight drag, a live inspector entry, or the import form all own
    /// the screen, and the gesture REFUSES naming the correction path.
    pub(super) fn open_bind_form(&mut self) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        if state.play.is_some() {
            return;
        }
        if state.edit.drag_in_flight() {
            self.error = Some("Release the drag before binding a sign.".to_owned());
            return;
        }
        if state.import.is_some() {
            self.error = Some("Finish or cancel the import before binding a sign.".to_owned());
            return;
        }
        if state.inspector.is_active() {
            self.error = Some("Commit or cancel the entry before binding a sign.".to_owned());
            return;
        }
        self.error = None;
        state.bind = Some(PathField::default());
        state.bind_presets = Some(BindPresetState::new(state.service.document()));
    }

    /// Cancels the live bind form — the draft discards (never a surprise
    /// bind) and the editor routing returns.
    pub(super) fn cancel_bind(&mut self) {
        if let Screen::Project(state) = &mut self.screen {
            state.bind = None;
            state.bind_presets = None;
            self.error = None;
        }
    }

    /// Confirms the live bind form — the shared command's human door. The
    /// order is the fail-early contract the import flow established: the
    /// identity parses FIRST (a malformed hex refuses typed and the form
    /// stays live), the target resolves next (the outliner selection or
    /// the first object — the empty scene refuses by name), then the ONE
    /// command runs. The binding is one revision. A typed refusal leaves
    /// the form open with its original draft for correction.
    pub(super) fn confirm_bind(&mut self) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        let preset = state
            .bind_presets
            .as_ref()
            .and_then(BindPresetState::selected_reference);
        let Some(field) = state.bind.as_ref() else {
            return;
        };
        let draft = field.value.trim().to_owned();
        let sign = if draft.is_empty() {
            if let Some(sign) = preset {
                sign
            } else {
                self.error = Some("Enter the sign's 64-hex identity to bind.".to_owned());
                self.refocus_path_field();
                return;
            }
        } else {
            let Some(hash) = Hash::from_hex(&draft) else {
                self.error = Some(format!(
                    "The sign identity must be exactly 64 hex digits (got {} characters).",
                    draft.chars().count()
                ));
                self.refocus_path_field();
                return;
            };
            AssetRef {
                kind: AssetKind::CookedTexture,
                hash,
            }
        };
        let target = state
            .outliner
            .selected()
            .or_else(|| state.service.objects().first().map(|object| object.id));
        let Some(target) = target else {
            self.error = Some(
                "the empty scene holds no object to bind a sign on — create an object first"
                    .to_owned(),
            );
            self.refocus_path_field();
            return;
        };
        match state.service.bind_sign(target, sign) {
            Ok(_definition) => {
                // The placed mesh is unchanged by a sign assignment.
                state.bind = None;
                state.bind_presets = None;
                self.error = None;
            }
            Err(error) => {
                self.error = Some(format!("Bind the sign. {error}"));
                self.refocus_path_field();
            }
        }
    }
}

impl ProjectScreen {
    /// Move the readable preset selection and mirror its stable hash into
    /// the existing draft. Select-all makes the next typed character replace
    /// that draft rather than append to it.
    pub(super) fn navigate_bind_presets(&mut self, forward: bool) {
        let Some(presets) = self.bind_presets.as_mut() else {
            return;
        };
        presets.move_selection(forward);
        let Some(reference) = presets.selected_reference() else {
            return;
        };
        if let Some(field) = self.bind.as_mut() {
            field.value = reference.hash.hex();
            field.caret = field.value.len();
            field.select_all = true;
        }
    }
}
