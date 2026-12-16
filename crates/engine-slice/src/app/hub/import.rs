//! Import dialog, bounded source admission and durable mesh envelopes.
use super::{Hub, PathField, Screen, composition::expanded_vertices};
use crate::app::{gltf, scene::AssetKind};
use engine_core::{Decoder, Encoder};
use std::path::PathBuf;
/// The admitted-mesh envelope's domain tag (M5 §1c + §1d): the
/// byte form the import flow registers for an imported static
/// mesh — the length-prefixed domain tag, then the glTF SOURCE
/// bytes verbatim under their own length prefix. RECORDED DESIGN
/// DECISION (the m5b report's flag 5 named this lane as the
/// owner of the real form its test-only tag stood in for): the
/// store is DOMAIN-AGNOSTIC (its admission is the well-formed
/// leading domain tag `StoredObject::new` enforces — integrity,
/// not interpretation), so the INTERPRETER
/// of the admitted-mesh domain is the import flow, here in the
/// hub. The identity the store mints therefore names the SOURCE
/// FILE — the envelope is a fixed tag over the source, so dedup
/// and reimport detection ARE source-file hash comparison, §1d's
/// ruling verbatim. Alternatives considered and rejected: storing
/// the RAW glTF bytes (refused at the store's own admission — a
/// glTF file carries no domain tag); storing the importer's
/// DECODED program (the identity would name a derived form — a
/// reimport of the same file through a newer importer could mint
/// a new identity, breaking §1d's source-hash reimport
/// detection, and the journal's flatness bar wants the asset
/// bytes to be the source, not a decomposition of it).
const ADMITTED_MESH_DOMAIN: &str = "postrust/admitted-mesh/1";

/// The admitted-mesh envelope's source-byte ceiling (the wire
/// discipline's checked maxima — every length a decoder trusts is
/// bounded and documented). Far above the M5 subset's honest
/// single-mesh art scale; the import action refuses a larger file
/// BEFORE any write (fail-early), so the strip below never meets
/// an oversized payload through the flow.
pub(super) const MAX_MESH_BYTES: u64 = gltf::MAX_SOURCE_BYTES;

/// Mints the admitted-mesh envelope: the domain tag + the glTF
/// source bytes. Deterministic — the fixed tag over the same
/// source yields the same envelope on every platform, so the
/// store's content hash (the asset's identity) is stable across
/// projects and runs.
pub(super) fn admitted_mesh_envelope(source: &[u8]) -> Vec<u8> {
    let mut encoder = Encoder::new();
    encoder.write_str(ADMITTED_MESH_DOMAIN);
    encoder.write_bytes(source);
    encoder.into_bytes()
}

/// Strips the admitted-mesh envelope back to the glTF source
/// bytes. Typed refusals, never repaired: a foreign domain tag
/// (the scene's reference names a static mesh but the stored bytes
/// are not the admitted-mesh form), a truncated or trailing form,
/// or an oversized payload.
pub(super) fn admitted_mesh_source(envelope: &[u8]) -> Result<&[u8], engine_core::SaveError> {
    let mut decoder = Decoder::new(envelope);
    decoder.read_domain(ADMITTED_MESH_DOMAIN)?;
    let source = decoder.read_bytes(MAX_MESH_BYTES, ADMITTED_MESH_DOMAIN)?;
    decoder.finish()?;
    Ok(source)
}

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
        let candidate = match gltf::import(&source) {
            Ok(program) => expanded_vertices(&program),
            Err(refusal) => {
                self.error = Some(format!("Import the mesh. {refusal}"));
                self.refocus_path_field();
                return;
            }
        };
        let envelope = admitted_mesh_envelope(&source);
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
