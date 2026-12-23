//! Import dialog, bounded source admission and durable mesh envelopes.
use super::{Hub, PathField, Screen, composition::expanded_vertices};
use crate::app::{gltf, scene::AssetKind};
#[cfg(test)]
pub(super) use gltf::{MAX_SOURCE_BYTES as MAX_MESH_BYTES, admitted_mesh_envelope};
use std::path::PathBuf;

impl Hub {
    /// M5: opens the import form — the modal path entry for the
    /// glTF file. The never-fight contract gates the open exactly
    /// as play is gated: an in-flight drag owns the working
    /// translation and a live inspector entry owns the keyboard,
    /// so the form REFUSES until the interaction ends (the refusal
    /// names the correction path in the error line). Unreachable
    /// while playing (the play surface's button row offers no
    /// Import), guarded anyway.
    pub(super) fn open_import_form(&mut self) {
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
        let target = state
            .outliner
            .selected()
            .or_else(|| state.service.objects().first().map(|object| object.id));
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
