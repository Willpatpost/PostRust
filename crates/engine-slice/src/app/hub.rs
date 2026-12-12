//! Desktop front door for one bound campaign at a time.
//!
//! (The dec2 C4 hub split, on the #167 crossing template: the
//! state machine stays here — the screens/actions routing, the
//! project screen and its placed composition, the input-route
//! contracts, the M5 admitted-mesh envelope, the play-frame
//! submission — while the window run loop moved verbatim to `run`
//! (`run_hub` re-exported below, so every historical
//! `app::hub::run_hub` path is unchanged) and the 19-test battery
//! to `battery`.)

mod composition;
mod focus;
mod view;

mod run;

#[cfg(test)]
mod battery;

pub use run::run_hub;

use std::f32::consts::FRAC_PI_3;
use std::io;
use std::path::{Path, PathBuf};

use composition::{
    MAX_PREVIEW_VERTICES, checked_preview_vertices, composed_scene, expanded_vertices,
    read_placed_mesh,
};
use engine_core::{Decoder, Encoder};
use engine_persist::hash::hash_object;
use engine_renderer::scene::SceneVertex;
use engine_renderer::{
    DynamicLayers, FrameCamera, FrameSubmission, OutputTarget, SceneFrame, SceneProgram,
};
use engine_shell::{InputState, Keycode};
use focus::FocusTarget;

use super::ProjectService;
use super::edit::{self, EditMachine, EditOutcome};
use super::gltf;
use super::inspector::{self, AXIS_NAMES, Inspector, TransformGroup};
use super::outliner::{Outliner, row_id};
use super::play::{PlayPhase, PlaySession};
use super::preferences::{Preferences, PreferencesStore};
use super::scene::{AssetKind, triples_bit_identical};
use super::viewport;

const RECENT_PAGE_SIZE: usize = 4;

fn inspector_commit_result(save: super::SaveOutcome) -> super::ServiceResult<()> {
    match save.durability {
        None | Some(engine_persist::AppendOutcome::Accepted { .. }) => Ok(()),
        Some(refusal) => Err(super::ServiceError::Durability(refusal)),
    }
}

// ═══════════════ the M5 admitted-mesh envelope (the m5c lane) ═══════════════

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
const MAX_MESH_BYTES: u64 = gltf::MAX_SOURCE_BYTES;

/// Mints the admitted-mesh envelope: the domain tag + the glTF
/// source bytes. Deterministic — the fixed tag over the same
/// source yields the same envelope on every platform, so the
/// store's content hash (the asset's identity) is stable across
/// projects and runs.
fn admitted_mesh_envelope(source: &[u8]) -> Vec<u8> {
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
fn admitted_mesh_source(envelope: &[u8]) -> Result<&[u8], engine_core::SaveError> {
    let mut decoder = Decoder::new(envelope);
    decoder.read_domain(ADMITTED_MESH_DOMAIN)?;
    let source = decoder.read_bytes(MAX_MESH_BYTES, ADMITTED_MESH_DOMAIN)?;
    decoder.finish()?;
    Ok(source)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Choose(ProjectChoice),
    ShowRecent,
    ShowSettings,
    ShowGuides,
    OpenRecent(usize),
    RemoveRecent(usize),
    PreviousRecentPage,
    NextRecentPage,
    ResetProjectDirectory,
    Browse,
    Confirm,
    Back,
    Close,
    Save,
    /// M4: start the play session (the runtime instance derived from
    /// the authored scene — the PLAYER scenario).
    Play,
    /// M4: toggle the play pause (the movement clock's freeze).
    Pause,
    /// M4: request the single-tick step (the paused debugging
    /// gesture; consumed by the next paused frame).
    Step,
    /// M4: stop the play session — the authored room returns with
    /// its original state.
    Stop,
    /// M5: open the import form — the glTF file's path entry (the
    /// import/place flow; the form is the project screen's modal
    /// sub-state).
    Import,
    /// M5: confirm the live import form (Enter, or the form's own
    /// Import button).
    ConfirmImport,
    /// M5: cancel the live import form (Esc, or the form's own
    /// Cancel button).
    CancelImport,
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProjectChoice {
    New,
    Open,
}

enum Screen {
    Home,
    Path {
        choice: ProjectChoice,
        field: PathField,
    },
    Recent {
        page: usize,
    },
    Settings(PathField),
    Guides,
    Project(Box<ProjectScreen>),
}

/// Tracks the preview displayed for the project's authored scene.
struct Composition {
    /// Expanded vertex count of the last successful placed preview, including the room.
    /// Its absence enables the crate box for an empty or refused preview.
    placed_vertices: Option<usize>,
    /// Working translation at which the placed preview was built.
    at: [f32; 3],
    /// Whether the authored state moved past the composition —
    /// set at open, by the import action, and by every gesture
    /// that moves the working translation (a committed edit, an
    /// undo/redo restore); cleared by the compose attempt itself
    /// (success, refusal, or the un-placed form — one surface, so
    /// a refusal surfaces ONCE per staleness, never per frame).
    stale: bool,
}

/// The project screen's whole state: the open campaign beside its
/// interactive edit machine, the M3 undo op-stack, the M4
/// journal-as-undo adapter's recovered history tail, the
/// outliner's shared selection, and the inspector's numeric entry
/// — created together at open (the machine's working translation
/// starts at the durable one; the op history starts EMPTY — the
/// in-session minting surface is born empty at open and dies at
/// close, the m3e contract — while the journal-recovered tail
/// beside it holds the restart-surviving history the M4M5 chain
/// directive §1b lands: the scene-family chain's transitions
/// diffed into before/after pairs at open) — plus the M4 play
/// session (`None` while editing): while a session is live the
/// EDITOR surfaces freeze (the edit machine stops stepping, the
/// panels and their shortcuts suspend — the never-fight
/// contract's play half) and hold their whole state verbatim, so
/// stopping returns the authored room exactly as it was — plus
/// the M5 import/place state: the modal import form's path entry
/// while live, and the placed-mesh composition (see
/// [`Composition`]).
struct ProjectScreen {
    /// The one project/application boundary (R2-D2): the runtime,
    /// authored document, and undo history are the service's — the
    /// screen no longer composes journal/campaign details.
    service: ProjectService,
    edit: EditMachine,
    /// The journaled undo/redo's or the placed-scene compose's
    /// typed refusal, if the last gesture's transaction or
    /// composition refused (the append path's error, or the
    /// missing/corrupt/unparseable asset — the op retained, the
    /// history and the composition unchanged). The hub surfaces
    /// it in the error line; practically unreachable while the
    /// project holds the crossing lock (the store cannot move
    /// under the session), the asset refusals are the M5 exit
    /// demonstration's own legs.
    refusal: Option<String>,
    outliner: Outliner,
    inspector: Inspector,
    /// The M4 play session — the runtime instance derived at
    /// play-start from the authored scene. Structurally isolated:
    /// the session owns its derived world and player and holds no
    /// reference to any field above, so no runtime change can reach
    /// the authored data.
    play: Option<PlaySession>,
    /// M5: the import form's live path entry — the project
    /// screen's MODAL sub-state (the m4a play-surface pattern:
    /// while live the form owns the keyboard and consumes presses;
    /// Enter imports, Esc cancels, every other gesture waits).
    import: Option<PathField>,
    /// M5: the placed-mesh composition (the crate-mesh
    /// replacement) — see [`Composition`].
    composition: Composition,
}

impl ProjectScreen {
    /// One frame's edit step — the hub loop's drive and the
    /// battery's own: the m2c machine frame plus the M3 halves the
    /// loop adds around it. A drag that COMMITTED with movement
    /// mints its ONE undo entry here (the pre-drag translation the
    /// outcome reports; the op's after is the machine's translation
    /// after the frame — the same condition that set m2c's dirty
    /// flag, the owner's one-entry-per-completed-drag ruling), and
    /// the viewport's pick state mirrors into the outliner (the
    /// sync ruling: selecting in either place selects in both).
    #[cfg(test)]
    fn step_edit(
        &mut self,
        snapshot: &engine_shell::InputSnapshot,
        extent: (u32, u32),
        logical: (u32, u32),
    ) -> EditOutcome {
        let outcome = self.edit.frame(snapshot, extent, logical);
        self.accept_edit_outcome(&outcome);
        outcome
    }

    fn accept_edit_outcome(&mut self, outcome: &EditOutcome) {
        if !outcome.commits.is_empty() {
            let id = self.service.object().id;
            for (before, after) in &outcome.commits {
                if let Err(error) = self.service.record_completed_edit(id, *before, *after) {
                    self.refusal = Some(error.to_string());
                }
            }
            // M5: a committed edit moves the working translation
            // past the placed composition — the next hub frame
            // re-attaches the mesh at the commit (the crate-box
            // gizmo covered the drag's live motion; see
            // `crate_gizmo`).
            self.composition.stale = true;
        }
        let picked = self.edit.selected().then_some(self.service.object().id);
        self.outliner.sync_from_viewport(picked);
    }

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
    fn composed_program(&mut self) -> Option<SceneProgram> {
        if !self.composition.stale {
            return None;
        }
        self.composition.stale = false;
        let references = self.service.asset_references();
        if references.is_empty() {
            self.composition.placed_vertices = None;
            return Some(viewport::room_description().into_program());
        }
        let translation = self.edit.translation();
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
    fn crate_gizmo(&self) -> bool {
        match self.composition.placed_vertices {
            None => true,
            // (The bit-exact move law, the #226 seam) A sign-only
            // flip between the placed composition's translation and
            // the working one is a REAL move — the gizmo shows, an
            // `f32 !=` that equated the zeros would hide it.
            Some(_) => !triples_bit_identical(&self.composition.at, &self.edit.translation()),
        }
    }

    fn check_import_preview(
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

    /// The offerable undo depth — the op-stack's minted history
    /// plus the journal-recovered tail below it (the view's undo
    /// hint reads this; both surfaces are depth-capped, so the
    /// offer stays bounded).
    fn undo_depth(&self) -> usize {
        self.service.undo_depth()
    }

    /// One undo step — the JOURNALED INVERSE (M4, the M4M5 chain
    /// directive §1b): the op's before-value commits as a new
    /// authored-scene revision through [`ProjectService::apply_edit`],
    /// the same append path every save drives; the working
    /// translation restores through the machine's seam. The walk
    /// consults the in-session stack first (the newest history),
    /// then the journal-recovered tail; a served tail pair leaves
    /// for the op-stack's redo branch, so redo re-applies it under
    /// the ordinary pop. Refused — the op or pair retained — while
    /// a drag is in flight (the interaction in progress owns the
    /// working translation), when the history is empty, or when
    /// the journal refuses the transaction (the typed error waits
    /// in [`Self::take_refusal`]; the pipeline's own no-op rule
    /// makes the inverse of a never-journaled edit append nothing
    /// — the honest boundary, no second journal).
    fn undo(&mut self) -> bool {
        if self.edit.drag_in_flight() || !self.service.can_undo() {
            return false;
        }
        match self.service.undo() {
            Ok(outcome) if outcome.applied => {
                if outcome.object == Some(self.service.object().id) {
                    self.edit
                        .restore(outcome.translation.expect("an applied undo names the pose"));
                }
                // M5: the journaled inverse moved the working (and
                // durable) translation — the placed mesh re-attaches
                // at the restored pose.
                self.composition.stale = true;
                true
            }
            Ok(_) => false,
            Err(error) => {
                self.refusal = Some(error.to_string());
                false
            }
        }
    }

    /// One redo step — the JOURNALED FORWARD transaction (M4): the
    /// op's after-value re-commits through the same append path;
    /// the working translation re-applies through the machine's
    /// seam. The branch is the op-stack's ONE redo branch (a
    /// journal-recovered pair served onto it by undo redoes through
    /// the same pop). Refused while a drag is in flight, when the
    /// branch is empty (a new edit cleared it), or when the journal
    /// refuses (the typed error waits in [`Self::take_refusal`]).
    fn redo(&mut self) -> bool {
        if self.edit.drag_in_flight() || !self.service.can_redo() {
            return false;
        }
        match self.service.redo() {
            Ok(outcome) if outcome.applied => {
                if outcome.object == Some(self.service.object().id) {
                    self.edit
                        .restore(outcome.translation.expect("an applied redo names the pose"));
                }
                // M5: the journaled forward transaction moved the
                // working (and durable) translation — the placed
                // mesh re-attaches at the re-applied pose.
                self.composition.stale = true;
                true
            }
            Ok(_) => false,
            Err(error) => {
                self.refusal = Some(error.to_string());
                false
            }
        }
    }

    /// Takes the journaled undo/redo's typed refusal, if the last
    /// gesture's transaction refused — the hub surfaces it in the
    /// error line (the op retained, the history unchanged).
    fn take_refusal(&mut self) -> Option<String> {
        self.refusal.take()
    }

    /// Commits one numeric field value — the inspector's Enter
    /// gesture's decision half: for the TRANSLATION group, the SAME
    /// operation a completed drag commits (the owner's M3 ruling;
    /// one axis changes, the other two hold the working
    /// translation's values, and a value equal to the axis's
    /// current one is a no-op — no op, like a click). For the
    /// ladder's step-2 groups, the commit routes through the
    /// service's value ops directly (the journaled seam — there is
    /// no scale/rotation drag, so there is no working state to
    /// hold: the value is durable the moment it commits, and the
    /// service's own bit-exact no-op law makes an equal-value commit
    /// append nothing). A typed refusal surfaces in the panel's
    /// error line through the screen's refusal slot.
    fn commit_numeric(&mut self, group: TransformGroup, axis: usize, value: f32) {
        let before = self.edit.translation();
        match group {
            TransformGroup::Translation => {
                let mut after = before;
                after[axis] = value;
                // (The bit-exact move law, the #226 seam) A typed −0.0 over
                // a +0.0 axis is a REAL edit — the wire bits differ — so it
                // commits and records like any edit; an `f32 ==` that
                // equated the zeros would swallow it whole (no restore, no
                // history entry, no stale flag).
                if triples_bit_identical(&before, &after) {
                    return;
                }
                self.edit.restore(after);
                let id = self.service.object().id;
                if let Err(error) = self.service.record_completed_edit(id, before, after) {
                    self.refusal = Some(error.to_string());
                }
                // M5: the committed numeric edit moves the working
                // translation past the placed composition (the same
                // staleness a committed drag sets).
                self.composition.stale = true;
            }
            TransformGroup::Rotation | TransformGroup::Scale => {
                // The step-2 groups: the durable triple with the one
                // axis replaced, committed through the service's value
                // op (the service's no-op law handles the equal-value
                // commit — nothing appends; the composition needs no
                // staleness: it embeds only the translation today).
                let id = self.service.object().id;
                let mut object = self.service.object().clone();
                let outcome = if group == TransformGroup::Rotation {
                    object.rotation[axis] = value;
                    self.service.set_object_rotation(id, object.rotation)
                } else {
                    object.scale[axis] = value;
                    self.service.set_object_scale(id, object.scale)
                };
                if let Err(error) = outcome.and_then(inspector_commit_result) {
                    self.refusal = Some(error.to_string());
                }
            }
        }
    }

    /// The selected transform group's current triple — the value the
    /// inspector's fields display and seed an entry from: the
    /// WORKING translation for the M3 group (live through a drag),
    /// the DURABLE rotation/scale for the step-2 groups (which hold
    /// no working state).
    fn transform_values(&self, group: TransformGroup) -> [f32; 3] {
        match group {
            TransformGroup::Translation => self.edit.translation(),
            TransformGroup::Rotation => self.service.object().rotation,
            TransformGroup::Scale => self.service.object().scale,
        }
    }
}

impl Screen {
    fn text_field(&mut self) -> Option<&mut PathField> {
        match self {
            Self::Path { field, .. } | Self::Settings(field) => Some(field),
            _ => None,
        }
    }
}

struct Hub {
    screen: Screen,
    error: Option<String>,
    store: Result<PreferencesStore, String>,
    preferences: Preferences,
    preferences_error: Option<String>,
    pressed: Option<Action>,
    keyboard_focus: Option<FocusTarget>,
    hovered: Option<FocusTarget>,
    browse_requested: bool,
    quit: bool,
}

impl Hub {
    fn new(store: io::Result<PreferencesStore>) -> Self {
        let mut hub = Self {
            screen: Screen::Home,
            error: None,
            store: store.map_err(|error| error.to_string()),
            preferences: Preferences::default(),
            preferences_error: None,
            pressed: None,
            keyboard_focus: None,
            hovered: None,
            browse_requested: false,
            quit: false,
        };
        hub.update_preferences(PreferencesStore::load);
        hub
    }

    fn apply(&mut self, action: Action) {
        let focus_scope = self.focus_scope();
        self.pressed = None;
        match (&self.screen, action) {
            (Screen::Home, Action::Choose(choice)) => {
                self.error = None;
                if choice == ProjectChoice::New {
                    self.update_preferences(PreferencesStore::load);
                }
                self.screen = Screen::Path {
                    choice,
                    field: PathField::default(),
                };
            }
            (Screen::Home, Action::ShowRecent) => {
                self.error = None;
                self.update_preferences(PreferencesStore::load);
                self.screen = Screen::Recent { page: 0 };
            }
            (Screen::Home, Action::ShowSettings) => {
                self.error = None;
                self.update_preferences(PreferencesStore::load);
                self.screen = Screen::Settings(PathField::default());
            }
            (Screen::Home, Action::ShowGuides) => {
                self.error = None;
                self.screen = Screen::Guides;
            }
            (_, Action::Browse) => self.browse_requested = true,
            (Screen::Path { .. }, Action::Confirm) => self.confirm_path(),
            (Screen::Recent { .. }, Action::OpenRecent(slot)) => {
                if let Some(path) = self.visible_recents().get(slot) {
                    let result = ProjectService::open(path);
                    self.opened_project(result);
                }
            }
            (Screen::Recent { .. }, Action::RemoveRecent(slot)) => self.remove_recent(slot),
            (Screen::Recent { .. }, Action::PreviousRecentPage) => self.recent_page(false),
            (Screen::Recent { .. }, Action::NextRecentPage) => self.recent_page(true),
            (Screen::Settings(_), Action::Confirm) => self.save_project_directory(),
            (Screen::Settings(_), Action::ResetProjectDirectory) => {
                self.set_project_directory(None)
            }
            (
                Screen::Path { .. } | Screen::Recent { .. } | Screen::Settings(_) | Screen::Guides,
                Action::Back,
            ) => {
                self.error = None;
                self.screen = Screen::Home;
            }
            (Screen::Project(_), Action::Close) => self.error = self.close_project().err(),
            (Screen::Project(_), Action::Save) => self.save_project(),
            (Screen::Project(_), Action::Play) => self.start_play(),
            (Screen::Project(_), Action::Pause) => self.toggle_play_pause(),
            (Screen::Project(_), Action::Step) => self.request_play_step(),
            (Screen::Project(_), Action::Stop) => self.stop_play(),
            (Screen::Project(_), Action::Import) => self.open_import_form(),
            (Screen::Project(_), Action::ConfirmImport) => {
                self.confirm_import(MAX_PREVIEW_VERTICES)
            }
            (Screen::Project(_), Action::CancelImport) => self.cancel_import(),
            (Screen::Home | Screen::Project(_), Action::Quit) => self.quit = true,
            _ => {}
        }
        if self.focus_scope() != focus_scope {
            self.keyboard_focus = None;
            self.hovered = None;
        }
    }

    fn focus_scope(&self) -> (std::mem::Discriminant<Screen>, Option<PlayPhase>, bool) {
        let (phase, importing) = match &self.screen {
            Screen::Project(state) => (
                state.play.as_ref().map(PlaySession::phase),
                state.import.is_some(),
            ),
            _ => (None, false),
        };
        (std::mem::discriminant(&self.screen), phase, importing)
    }

    fn browse_dialog(&self) -> Option<(engine_shell::dialog::PathDialog, Option<&Path>)> {
        use engine_shell::dialog::PathDialog;
        match &self.screen {
            Screen::Project(state) if state.import.is_some() => Some((
                PathDialog::File {
                    label: c"glTF meshes",
                    extensions: c"glb;gltf",
                },
                Some(state.service.root()),
            )),
            Screen::Path { .. } | Screen::Settings(_) => {
                Some((PathDialog::Folder, self.preferences.project_directory()))
            }
            _ => None,
        }
    }

    fn finish_browse(&mut self, selection: engine_shell::dialog::PathSelection) {
        let mut path = match selection {
            Ok(Some(path)) => path,
            // A cancelled picker leaves the form live — the field
            // retakes keyboard focus so typing continues (the
            // Browse press left it on the button).
            Ok(None) => {
                self.refocus_path_field();
                return;
            }
            Err(error) => {
                self.error = Some(format!("Open file browser. {error}"));
                self.refocus_path_field();
                return;
            }
        };
        let field = match &mut self.screen {
            Screen::Path {
                choice: ProjectChoice::New,
                field,
            } => {
                // New projects require a fresh directory. The picker supplies
                // the parent and the field keeps any name already entered.
                let leaf = if field.value.ends_with(std::path::is_separator) {
                    None
                } else {
                    Path::new(&field.value).file_name()
                };
                path.push(leaf.unwrap_or_default());
                field
            }
            Screen::Path { field, .. } | Screen::Settings(field) => field,
            Screen::Project(state) => {
                let Some(field) = state.import.as_mut() else {
                    return;
                };
                field
            }
            _ => return,
        };
        let mut replacement = PathField::default();
        match path
            .to_str()
            .ok_or("The path cannot be displayed as UTF-8.")
            .and_then(|value| replacement.insert(value))
        {
            Ok(()) => {
                *field = replacement;
                self.keyboard_focus = Some(FocusTarget::Path);
                self.error = None;
            }
            Err(error) => {
                self.error = Some(error.to_owned());
                self.refocus_path_field();
            }
        }
    }

    fn confirm_path(&mut self) {
        let Screen::Path { choice, field } = &self.screen else {
            return;
        };
        if field.value.is_empty() {
            self.error = Some("Enter a project folder path.".to_owned());
            // The refused confirm leaves the form live — the field
            // retakes keyboard focus so typing continues.
            self.refocus_path_field();
            return;
        }
        let path = Path::new(&field.value);
        let result = match choice {
            ProjectChoice::New => match self.preferences.project_directory() {
                Some(directory) if !path.is_absolute() => {
                    ProjectService::create(&directory.join(path))
                }
                _ => ProjectService::create(path),
            },
            ProjectChoice::Open => ProjectService::open(path),
        };
        self.opened_project(result);
    }

    fn opened_project(&mut self, result: crate::app::ServiceResult<ProjectService>) {
        match result {
            Ok(project) => {
                self.error = None;
                self.update_preferences(|store| store.record_opened_project(project.root()));
                // The edit machine is born from the durable
                // translation: clean, nothing selected (a reopened
                // project starts clean — the M2 contract). The M3
                // state starts equally clean: the op history EMPTY
                // (the in-session minting surface dies at close),
                // while the M4 journal-as-undo adapter recovers the
                // restart-SURVIVING history from the journal's
                // scene-family chain into its tail beside it (the
                // m4 witnesses pin the survival; the m3e exit
                // demonstration pins the stack's own death). The
                // outliner selects nothing, no numeric entry in
                // flight. The M5 placed-mesh composition starts
                // STALE: the first hub frame composes the scene
                // the references name (a referenced project's mesh
                // attaches; an assetless project's compose produces
                // the room form the loop deduplicates against its
                // live attach).
                let edit = EditMachine::new(project.object().translation);
                self.screen = Screen::Project(Box::new(ProjectScreen {
                    service: project,
                    edit,
                    refusal: None,
                    outliner: Outliner::new(),
                    inspector: Inspector::new(),
                    play: None,
                    import: None,
                    composition: Composition {
                        placed_vertices: None,
                        at: [0.0; 3],
                        stale: true,
                    },
                }));
            }
            Err(error) => {
                self.error = Some(error.to_string());
                // A create/open refusal leaves the form live — the
                // field retakes keyboard focus so typing continues.
                self.refocus_path_field();
            }
        }
    }

    /// The hub-internal save path: the working translation writes
    /// through `ProjectService::apply_edit` — the same path the
    /// `--app move` terminal scaffold drives — and a successful
    /// write clears the dirty flag. Errors surface in the hub's
    /// error line (a stale parent asks for a reopen; a non-finite
    /// translation can never reach here — the machine's finiteness
    /// guard holds it).
    fn save_project(&mut self) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        if state.edit.drag_in_flight() {
            self.error = Some("Release or cancel the drag before saving.".to_owned());
            return;
        }
        let id = state.service.object().id;
        let translation = state.edit.translation();
        match state.service.save_working_translation(id, translation) {
            Ok(_) => {
                state.edit.mark_saved();
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    /// Whether a play session is live on the project screen.
    fn playing(&self) -> bool {
        matches!(&self.screen, Screen::Project(state) if state.play.is_some())
    }

    /// M4: starts the play session — the runtime instance derived at
    /// play-start from the authored scene (the PLAYER scenario, the
    /// reference room's player spawn). The never-fight contract
    /// gates the start exactly as undo/redo are gated: an in-flight
    /// drag owns the working translation and a live inspector entry
    /// owns the keyboard, so play REFUSES until the interaction ends
    /// (the refusal names the correction path in the error line).
    /// The session derives from the WORKING translation — the room
    /// the author sees is the room that plays.
    fn start_play(&mut self) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        if state.edit.drag_in_flight() {
            self.error = Some("Release the drag before playing.".to_owned());
            return;
        }
        if state.inspector.is_active() {
            self.error = Some("Commit or cancel the entry before playing.".to_owned());
            return;
        }
        self.error = None;
        state.play = Some(state.service.derive_play_instance(state.edit.translation()));
    }

    /// M4: toggles the play pause (the movement clock's freeze —
    /// paused frames advance nothing and discard their input; the
    /// freeze edge clears the driver's pending buffer).
    fn toggle_play_pause(&mut self) {
        if let Screen::Project(state) = &mut self.screen
            && let Some(play) = state.play.as_mut()
        {
            play.pause();
        }
    }

    /// M4: records the single-tick step request (the T key's
    /// decision half — the paused frame consumes it with the frame's
    /// intent; a running frame drops it, the live clock owns
    /// advancement).
    fn request_play_step(&mut self) {
        if let Screen::Project(state) = &mut self.screen
            && let Some(play) = state.play.as_mut()
        {
            play.request_step();
        }
    }

    /// M4: stops the play session. Dropping the instance IS the
    /// stop: the session held no authored state (the isolation is
    /// structural), so the authored room returns with its original
    /// state — the frozen editor surfaces resume exactly where they
    /// suspended.
    fn stop_play(&mut self) {
        if let Screen::Project(state) = &mut self.screen {
            state.play = None;
            self.error = None;
        }
    }

    /// M5: opens the import form — the modal path entry for the
    /// glTF file. The never-fight contract gates the open exactly
    /// as play is gated: an in-flight drag owns the working
    /// translation and a live inspector entry owns the keyboard,
    /// so the form REFUSES until the interaction ends (the refusal
    /// names the correction path in the error line). Unreachable
    /// while playing (the play surface's button row offers no
    /// Import), guarded anyway.
    fn open_import_form(&mut self) {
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
    fn cancel_import(&mut self) {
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
    fn confirm_import(&mut self, limit: usize) {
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
        if let Err(error) = state.service.attach_asset(reference) {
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

    fn visible_recents(&self) -> &[PathBuf] {
        let Screen::Recent { page } = self.screen else {
            return &[];
        };
        self.preferences
            .recent_projects()
            .chunks(RECENT_PAGE_SIZE)
            .nth(page)
            .unwrap_or_default()
    }

    fn recent_last_page(&self) -> usize {
        self.preferences
            .recent_projects()
            .len()
            .div_ceil(RECENT_PAGE_SIZE)
            .saturating_sub(1)
    }

    fn recent_page(&mut self, next: bool) {
        let last = self.recent_last_page();
        if let Screen::Recent { page } = &mut self.screen {
            *page = if next {
                (*page + 1).min(last)
            } else {
                page.saturating_sub(1)
            };
            self.error = None;
        }
    }

    fn remove_recent(&mut self, slot: usize) {
        let Some(path) = self.visible_recents().get(slot).cloned() else {
            return;
        };
        self.error = None;
        if !self.update_preferences(|store| store.forget_recent_project(&path)) {
            return;
        }
        let last = self.recent_last_page();
        if let Screen::Recent { page } = &mut self.screen {
            *page = (*page).min(last);
        }
    }

    fn save_project_directory(&mut self) {
        let Screen::Settings(field) = &self.screen else {
            return;
        };
        if field.value.is_empty() {
            self.error = Some("Enter an existing folder or select Reset.".to_owned());
            self.refocus_path_field();
            return;
        }
        self.set_project_directory(Some(PathBuf::from(&field.value)));
    }

    fn set_project_directory(&mut self, directory: Option<PathBuf>) {
        self.error = None;
        if self.update_preferences(|store| store.set_project_directory(directory.as_deref()))
            && let Screen::Settings(field) = &mut self.screen
        {
            *field = PathField::default();
        }
    }

    fn update_preferences(
        &mut self,
        operation: impl FnOnce(&PreferencesStore) -> io::Result<Preferences>,
    ) -> bool {
        let result = self
            .store
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|store| operation(store).map_err(|error| error.to_string()));
        match result {
            Ok(preferences) => {
                self.preferences = preferences;
                self.preferences_error = None;
                true
            }
            Err(error) => {
                self.preferences_error = Some(format!("Local preferences. {error}"));
                false
            }
        }
    }

    fn close_project(&mut self) -> Result<(), String> {
        if let Screen::Project(state) = std::mem::replace(&mut self.screen, Screen::Home) {
            state
                .service
                .close()
                .map_err(|error| format!("Close project failed. {error}"))?;
        }
        Ok(())
    }

    fn text(&mut self, text: &str) {
        // M3: an active inspector entry takes the project screen's
        // text (the raw-event path the hub's fields already use —
        // exact key/text interleaving; the refusal surfaces in the
        // error line).
        if let Screen::Project(state) = &mut self.screen
            && state.inspector.is_active()
        {
            self.error = state.inspector.type_text(text).err().map(str::to_owned);
            return;
        }
        if !self.path_focused() {
            return;
        }
        // M5: the live import form takes it next (the same
        // raw-event path).
        if let Screen::Project(state) = &mut self.screen
            && let Some(field) = state.import.as_mut()
        {
            self.error = field.insert(text).err().map(str::to_owned);
            return;
        }
        if let Some(field) = self.screen.text_field() {
            self.error = field.insert(text).err().map(str::to_owned);
        }
    }

    /// One raw key's ROUTE (M3 makes the whole key path a pure
    /// decision the batteries drive directly; [`Self::key`] performs
    /// only the shell drives it names). The order is the
    /// never-fight contract: an ACTIVE INSPECTOR ENTRY owns the
    /// keyboard — button shortcuts (an S typed into a field must
    /// not Save), undo/redo, and the path fields all suspend until
    /// it commits or cancels — then the button lookup, then the
    /// project screen's undo/redo shortcuts, then the path fields'
    /// own editing keys.
    fn key_route(&mut self, key: Keycode, shortcut: bool, repeat: bool) -> KeyRoute {
        if let Screen::Project(state) = &mut self.screen
            && state.inspector.is_active()
        {
            return match (key, shortcut) {
                (Keycode::Return | Keycode::KpEnter, _) if !repeat => KeyRoute::CommitEntry,
                (Keycode::Escape, _) => KeyRoute::CancelEntry,
                (Keycode::A, true) => {
                    state.inspector.select_whole_draft();
                    KeyRoute::Entry
                }
                (Keycode::V, true) if !repeat => KeyRoute::PasteEntry,
                (Keycode::Backspace | Keycode::Delete, _) => {
                    state.inspector.delete(key == Keycode::Backspace);
                    self.error = None;
                    KeyRoute::Entry
                }
                (Keycode::Left | Keycode::Right | Keycode::Home | Keycode::End, _) => {
                    state.inspector.move_caret(key);
                    KeyRoute::Entry
                }
                _ => KeyRoute::Entry,
            };
        }
        // M5: the live import form owns the keyboard — the modal
        // sub-state (the same never-fight shape a live inspector
        // entry takes): Enter confirms and Esc cancels through the
        // form's own button table, Ctrl+V pastes a path, the
        // editing keys work, and every other key routes into the
        // draft (button shortcuts, undo/redo, and play all
        // suspend — the form is the screen).
        if let Screen::Project(state) = &mut self.screen
            && let Some(field) = state.import.as_mut()
        {
            return match (key, shortcut) {
                (Keycode::Return | Keycode::KpEnter, _) if !repeat => {
                    KeyRoute::Action(Action::ConfirmImport)
                }
                (Keycode::F3, _) if !repeat => KeyRoute::Action(Action::Browse),
                (Keycode::Escape, _) => KeyRoute::Action(Action::CancelImport),
                (Keycode::A, true) => {
                    field.select_all = true;
                    KeyRoute::ImportEntry
                }
                (Keycode::V, true) if !repeat => KeyRoute::PastePath,
                (Keycode::Backspace | Keycode::Delete, _) => {
                    field.delete(key == Keycode::Backspace);
                    self.error = None;
                    KeyRoute::ImportEntry
                }
                (Keycode::Left | Keycode::Right | Keycode::Home | Keycode::End, _) => {
                    field.move_caret(key);
                    KeyRoute::ImportEntry
                }
                _ => KeyRoute::ImportEntry,
            };
        }
        let action = if repeat {
            None
        } else {
            self.buttons()
                .find(|button| {
                    button.key == key || button.key == Keycode::Return && key == Keycode::KpEnter
                })
                .map(|button| button.action)
        };
        if let Some(action) = action {
            return KeyRoute::Action(action);
        }
        // M3: the project screen's undo/redo — Ctrl+Z / Ctrl+Y, the
        // authoring convention. The screen's own methods refuse
        // while a drag is in flight (the interaction in progress
        // owns the working translation); an empty history or a
        // cleared branch is a silent no-op, like every other
        // keyless gesture. M4: each gesture is a JOURNALED
        // transaction (the inverse/forward re-commit through
        // `ProjectService::apply_edit` — see `ProjectScreen::undo`), and
        // the history is FROZEN while a play session is live (the
        // play surface owns the keyboard — undo through a frozen
        // edit machine would be a never-fight violation), so the
        // arm gates on the session too.
        if shortcut && matches!(self.screen, Screen::Project(_)) && !self.playing() {
            match key {
                Keycode::Z if !repeat => return KeyRoute::Undo,
                Keycode::Y if !repeat => return KeyRoute::Redo,
                _ => {}
            }
        }
        let Some(field) = self.screen.text_field() else {
            return KeyRoute::None;
        };
        match (key, shortcut) {
            (Keycode::A, true) => {
                field.select_all = true;
                KeyRoute::None
            }
            (Keycode::V, true) if !repeat => KeyRoute::PastePath,
            (Keycode::Backspace | Keycode::Delete, _) => {
                field.delete(key == Keycode::Backspace);
                self.error = None;
                KeyRoute::None
            }
            (Keycode::Left | Keycode::Right | Keycode::Home | Keycode::End, _) => {
                field.move_caret(key);
                KeyRoute::None
            }
            _ => KeyRoute::None,
        }
    }

    /// Complete a routed key while its position in the shell's event stream is known.
    fn drive_key(
        &mut self,
        route: KeyRoute,
        input: &mut InputState,
        clipboard_text: &impl Fn() -> Result<String, String>,
    ) {
        match route {
            KeyRoute::Action(action) => self.apply(action),
            KeyRoute::ActivateOutliner(index) => {
                self.drive_project_press(None, Some(index), None, false, input);
            }
            KeyRoute::ActivateGroup(group) => {
                self.drive_project_press(None, None, Some(group), false, input);
            }
            KeyRoute::ActivateAxis(axis) => {
                self.drive_project_press(Some(axis), None, None, false, input);
            }
            KeyRoute::ActivateParent => {
                self.drive_project_press(None, None, None, true, input);
            }
            KeyRoute::CommitEntry => {
                self.commit_inspector_entry();
                if !self.inspector_active() {
                    input.end_interaction(inspector::INSPECTOR);
                    input.set_focus_owner(Some(edit::VIEWPORT));
                }
            }
            KeyRoute::CancelEntry => {
                self.cancel_inspector_entry();
                input.set_focus_owner(Some(edit::VIEWPORT));
            }
            KeyRoute::PastePath => match clipboard_text() {
                Ok(text) => self.text(clipboard_path(&text)),
                Err(error) => self.error = Some(format!("Clipboard unavailable. {error}")),
            },
            KeyRoute::PasteEntry => match clipboard_text() {
                Ok(text) => self.text(&text),
                Err(error) => self.error = Some(format!("Clipboard unavailable. {error}")),
            },
            KeyRoute::Undo => {
                // The screen's journaled-inverse decision; the
                // (practically unreachable — the crossing lock
                // holds the store for the project's whole life)
                // typed refusal surfaces in the error line with the
                // op retained.
                if let Screen::Project(state) = &mut self.screen
                    && !state.undo()
                    && let Some(error) = state.take_refusal()
                {
                    self.error = Some(error);
                }
            }
            KeyRoute::Redo => {
                if let Screen::Project(state) = &mut self.screen
                    && !state.redo()
                    && let Some(error) = state.take_refusal()
                {
                    self.error = Some(error);
                }
            }
            KeyRoute::Entry | KeyRoute::ImportEntry | KeyRoute::None => {}
        }
    }

    fn drive_project_press(
        &mut self,
        field: Option<usize>,
        row: Option<usize>,
        group: Option<TransformGroup>,
        parent: bool,
        input: &mut InputState,
    ) {
        let had_entry = self.inspector_active();
        match self.project_press(field, row, group, parent) {
            ProjectPress::BeginEntry => {
                input.set_focus_owner(Some(inspector::INSPECTOR));
                input.begin_interaction(inspector::INSPECTOR);
            }
            ProjectPress::EndEntry => input.set_focus_owner(Some(edit::VIEWPORT)),
            ProjectPress::Hud if had_entry && !self.inspector_active() => {
                input.set_focus_owner(Some(edit::VIEWPORT));
            }
            ProjectPress::Hud | ProjectPress::Viewport => {}
        }
    }

    /// Commits the active inspector entry — the Enter gesture's
    /// decision half (drive_key performs the shell drives around it;
    /// the batteries drive this directly). An invalid draft refuses
    /// — the correction path: the entry stays live and the last
    /// valid value holds — with the error line naming the field.
    /// The commit routes by the entry's kind: the parent id-entry
    /// (the ladder's step 3) commits through the service's parent
    /// value op on the SELECTED object — the service's own no-op
    /// law owns the equal-value decision (never a local
    /// pre-suppression: a v1-head equal-value set is a REAL
    /// revision), and a typed refusal — dangling, self, cycle —
    /// surfaces in the error line exactly as a transform refusal
    /// does; the numeric entries route by the panel's selected
    /// transform group (the ladder's step 2): the translation group
    /// keeps the M3 working-edit flow, the rotation and scale
    /// groups commit through the service's value ops.
    fn commit_inspector_entry(&mut self) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        if state.inspector.parent_active() {
            let Some(parent) = state.inspector.commit_parent() else {
                self.error =
                    Some("Enter the parent's ID digits, or leave it empty for a root.".to_owned());
                return;
            };
            let Some(id) = state.outliner.selected() else {
                state.inspector.end();
                self.error = Some("Select an object to edit its transform.".to_owned());
                return;
            };
            state.inspector.end();
            if let Err(error) = state.service.set_object_parent(id, parent) {
                state.refusal = Some(error.to_string());
            }
            self.error = state.take_refusal();
            return;
        }
        let Some(value) = state.inspector.commit_value() else {
            self.error = Some(format!(
                "Enter one finite number for {}.",
                AXIS_NAMES[state.inspector.axis()]
            ));
            return;
        };
        let axis = state.inspector.axis();
        let group = state.inspector.group();
        state.inspector.end();
        state.commit_numeric(group, axis, value);
        self.error = state.take_refusal();
    }

    /// Cancels the active inspector entry — the Esc and click-away
    /// gesture's decision half: the draft discards (never a
    /// surprise commit) and the last valid value holds.
    fn cancel_inspector_entry(&mut self) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        state.inspector.end();
        self.error = None;
    }

    /// One project-screen pointer PRESS decision (M3): which panel
    /// state the press changes and which shell drive the loop must
    /// perform around it. `field`/`row`/`group`/`parent` are the
    /// layout's hit-test results at the press (the view owns the
    /// geometry; this is the decision). The press cases, in order:
    /// a press inside the ACTIVE field keeps the entry (consumed);
    /// a press anywhere else ends it first (the draft discards,
    /// then the press routes on — a GROUP-SELECTOR slot does
    /// exactly this and then switches the triple the fields
    /// address, the ladder's step 2); a field press begins an
    /// entry when an object is selected (nothing selected names
    /// the correction path instead), seeded from the selected
    /// group's current triple; a PARENT-field press begins the
    /// parent id-entry (the ladder's step 3), seeded from the
    /// selected object's durable parent; a row press selects the
    /// row's object (the sync ruling's panel half — the row's
    /// stable id through the derived forest order); anything else
    /// belongs to the viewport.
    fn project_press(
        &mut self,
        field: Option<usize>,
        row: Option<usize>,
        group: Option<TransformGroup>,
        parent: bool,
    ) -> ProjectPress {
        let Screen::Project(state) = &mut self.screen else {
            unreachable!("project_press runs only on the project screen");
        };
        // M4: the play surface owns the pointer while a session is
        // live — the editor panels are inert (no entry begins, no
        // row selects; the press is consumed exactly as a HUD press
        // is). The never-fight contract's play half.
        if state.play.is_some() {
            return ProjectPress::Hud;
        }
        // M5: the live import form owns the pointer too — the modal
        // sub-state (the play surface's own shape): no entry begins,
        // no row selects, the press is consumed. The form ends
        // through its keys (Enter imports, Esc cancels), never a
        // surprise.
        if state.import.is_some() {
            return ProjectPress::Hud;
        }
        // The active entry first: a press inside its own field keeps
        // it (consumed); a press anywhere else ends it (the draft
        // discards — never a surprise commit) and the press routes
        // on to whatever it landed on.
        let mut ended = false;
        if state.inspector.is_active() {
            let kept = if state.inspector.parent_active() {
                parent
            } else {
                field == Some(state.inspector.axis()) && !parent
            };
            if kept {
                return ProjectPress::Hud;
            }
            state.inspector.end();
            ended = true;
        }
        // A group-selector press switches the triple the fields
        // address (the ladder's step 2) — the inspector's own
        // click-away law already ended any live entry above.
        if let Some(group) = group {
            state.inspector.select_group(group);
            self.error = None;
            return ProjectPress::Hud;
        }
        // A field press begins an entry — the inspector edits the
        // SELECTED object; nothing selected names the correction
        // path instead of a dead field.
        if let Some(axis) = field {
            if state.outliner.selected().is_none() {
                self.error = Some("Select an object to edit its transform.".to_owned());
                return ProjectPress::Hud;
            }
            state
                .inspector
                .begin(axis, state.transform_values(state.inspector.group()));
            self.error = None;
            return ProjectPress::BeginEntry;
        }
        // The parent id-entry's press (the ladder's step 3): the
        // panel's first non-f32 field — begins the parent entry on
        // the SELECTED object, seeded from its durable parent (the
        // empty form for a root). Nothing selected names the
        // correction path exactly as a numeric field does.
        if parent {
            let Some(id) = state.outliner.selected() else {
                self.error = Some("Select an object to edit its transform.".to_owned());
                return ProjectPress::Hud;
            };
            let durable = state
                .service
                .object_with(id)
                .and_then(|object| object.parent);
            state.inspector.begin_parent(durable);
            self.error = None;
            return ProjectPress::BeginEntry;
        }
        // A row press selects the row's object in BOTH places (the
        // sync ruling's panel half, the ladder's step 3): the
        // row's STABLE ID through the derived forest order — the
        // selection survives any reorder because the identity is
        // the save format's own. The machine's arming follows the
        // D2 pick law: the crate-ray's single pickable is the
        // first object, so a press on THAT row arms the machine
        // exactly as the M3 row press did; any other row selects
        // the slot alone (the machine's pick stays the viewport's
        // own gesture — D3 lifts the drag to arbitrary objects).
        if let Some(index) = row {
            let Some(id) = row_id(state.service.objects(), index) else {
                return ProjectPress::Hud;
            };
            state.outliner.select(id);
            if id == state.service.object().id {
                state.edit.select(true);
            }
            self.error = None;
            return ProjectPress::Hud;
        }
        if ended {
            ProjectPress::EndEntry
        } else {
            ProjectPress::Viewport
        }
    }
}

fn clipboard_path(text: &str) -> &str {
    // Explorer's Copy as path wraps the path in quotes. Quotes are
    // forbidden in Windows filenames and remain literal on Unix.
    if cfg!(windows)
        && let Some(unquoted) = text
            .strip_prefix('"')
            .and_then(|text| text.strip_suffix('"'))
    {
        return unquoted;
    }
    text
}

#[derive(Default)]
struct PathField {
    value: String,
    caret: usize,
    select_all: bool,
}

impl PathField {
    fn insert(&mut self, text: &str) -> Result<(), &'static str> {
        let retained = if self.select_all { 0 } else { self.value.len() };
        if text.chars().any(char::is_control) {
            return Err("Enter one path on a single line.");
        }
        if retained.saturating_add(text.len()) > 128 * 1024 {
            return Err("The project path is too long.");
        }
        if self.select_all {
            self.value.clear();
            self.caret = 0;
            self.select_all = false;
        }
        self.value.insert_str(self.caret, text);
        self.caret += text.len();
        Ok(())
    }

    fn previous(&self) -> usize {
        self.value[..self.caret]
            .char_indices()
            .next_back()
            .map_or(0, |(start, _)| start)
    }

    fn next(&self) -> usize {
        self.caret
            + self.value[self.caret..]
                .chars()
                .next()
                .map_or(0, char::len_utf8)
    }

    fn delete(&mut self, backwards: bool) {
        if self.select_all {
            self.value.clear();
            self.caret = 0;
            self.select_all = false;
        } else if backwards {
            let start = self.previous();
            self.value.replace_range(start..self.caret, "");
            self.caret = start;
        } else {
            self.value.replace_range(self.caret..self.next(), "");
        }
    }

    fn move_caret(&mut self, key: Keycode) {
        self.caret = match key {
            Keycode::Left if !self.select_all => self.previous(),
            Keycode::Right if !self.select_all => self.next(),
            Keycode::Left | Keycode::Home => 0,
            _ => self.value.len(),
        };
        self.select_all = false;
    }
}

/// One project-screen pointer press's shell drive (M3): what the
/// loop must drive through `ShellApp` around the decision
/// [`Hub::project_press`] already made. The STATE changes are done;
/// these are the m2b focus-arbitration drives only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProjectPress {
    /// A field press began a numeric entry: the inspector takes
    /// focus ownership and the ONE pending interaction (a drag and
    /// a text field never fight).
    BeginEntry,
    /// A press outside the active field ended it: the ownership
    /// transfer back to the viewport displaces the pending entry —
    /// exactly one m2b cancel edge (the machine has no drag in
    /// flight to restore; the edge is a no-op there).
    EndEntry,
    /// The press belongs to a HUD surface (the active field's own
    /// rect, a row, an unselected-object field press): consumed, no
    /// drive.
    Hud,
    /// The press belongs to the viewport: the machine picks.
    Viewport,
}

/// One raw key's route (M3): the pure decision [`Hub::key_route`]
/// returns and [`Hub::drive_key`] drives. The variants the batteries
/// assert directly; the shell drives live only in the wrapper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyRoute {
    /// Apply a button action (the button lookup's result).
    Action(Action),
    ActivateOutliner(usize),
    ActivateGroup(TransformGroup),
    ActivateAxis(usize),
    /// Enter/Space on the parent id-entry's focus (the ladder's
    /// step 3): begin the parent entry.
    ActivateParent,
    /// Enter: commit the active inspector entry.
    CommitEntry,
    /// Esc: cancel the active inspector entry.
    CancelEntry,
    /// Ctrl+V into the path field (Explorer's quoted paths strip).
    PastePath,
    /// Ctrl+V into the active inspector entry (raw — the commit
    /// parse validates).
    PasteEntry,
    /// Ctrl+Z: one undo step on the project screen.
    Undo,
    /// Ctrl+Y: one redo step on the project screen.
    Redo,
    /// The active inspector entry consumed the key (a draft edit):
    /// button shortcuts and undo/redo are SUSPENDED — the
    /// never-fight contract's key half.
    Entry,
    /// M5: the live import form consumed the key (a draft edit):
    /// button shortcuts, undo/redo, and play all SUSPEND — the
    /// never-fight contract's import half (the form owns the
    /// keyboard exactly as a live inspector entry does).
    ImportEntry,
    /// Nothing to do.
    None,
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
fn push_play_crate(world: &mut Vec<SceneVertex>, state: &ProjectScreen, play: &PlaySession) {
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
fn play_submission<'a>(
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
