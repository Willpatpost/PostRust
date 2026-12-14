//! Hub screens and ordered input dispatch for a single bound campaign.
#[cfg(test)]
mod battery;
mod composition;
mod focus;
mod import;
mod path_field;
mod preview;
mod project;
mod run;
mod view;
pub use run::run_hub;

use super::scene::triples_bit_identical;
use composition::MAX_PREVIEW_VERTICES;
use engine_shell::{InputState, Keycode};
use focus::FocusTarget;
use import::admitted_mesh_source;
use path_field::{PathField, clipboard_path};
use preview::{play_submission, push_play_crate};
use std::io;

use super::ProjectService;
use super::edit::{self, EditMachine, EditOutcome};
use super::gltf;
use super::inspector::{self, AXIS_NAMES, Inspector, TransformGroup};
use super::outliner::{Outliner, row_id};
use super::play::{PlayPhase, PlaySession};
use super::preferences::{Preferences, PreferencesStore};
use super::viewport;

const RECENT_PAGE_SIZE: usize = 4;

fn inspector_commit_result(save: super::SaveOutcome) -> super::ServiceResult<()> {
    match save.durability {
        None | Some(engine_persist::AppendOutcome::Accepted { .. }) => Ok(()),
        Some(refusal) => Err(super::ServiceError::Durability(refusal)),
    }
}

// ═══════════════ the M5 admitted-mesh envelope (the m5c lane) ═══════════════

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
    /// gesture's decision half. The TARGET is the SELECTED object
    /// (the outliner's stable id — the same target the parent field
    /// commits on; the D2 single-object view `service.object()` is
    /// the MACHINE's object alone). For the machine's own object the
    /// translation group keeps the M3 working-edit flow (the owner's
    /// ruling: the SAME operation a completed drag commits — one
    /// axis changes, the other two hold the working translation's
    /// values, and a value equal to the axis's current one is a
    /// no-op — no op, like a click). Every OTHER selection — and the
    /// ladder's step-2 groups on any selection — commits through the
    /// service's value ops directly (the journaled seam: there is no
    /// drag for that object/group, so there is no working state to
    /// hold: the value is durable the moment it commits, and the
    /// service's own bit-exact no-op law makes an equal-value commit
    /// append nothing). A typed refusal surfaces in the panel's
    /// error line through the screen's refusal slot.
    fn commit_numeric(&mut self, group: TransformGroup, axis: usize, value: f32) {
        // The inspector edits the SELECTED object; nothing selected
        // names the correction path exactly as the press does (the
        // entry cannot begin without a selection — the defensive
        // arm mirrors the parent field's own).
        let Some(id) = self.outliner.selected() else {
            self.refusal = Some("Select an object to edit its transform.".to_owned());
            return;
        };
        match group {
            TransformGroup::Translation if id == self.service.object().id => {
                let before = self.edit.translation();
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
                if let Err(error) = self.service.record_completed_edit(id, before, after) {
                    self.refusal = Some(error.to_string());
                }
                // M5: the committed numeric edit moves the working
                // translation past the placed composition (the same
                // staleness a committed drag sets).
                self.composition.stale = true;
            }
            TransformGroup::Translation => {
                // A selected object the MACHINE does not hold (its
                // crate-ray picks the first object alone): no drag
                // exists for this object, so there is no working
                // state to hold — the numeric commit routes through
                // the service's value op, durable the moment it
                // commits (the step-2 groups' own law; the service's
                // no-op law owns the equal-value commit, and the
                // composition needs no staleness: it embeds only the
                // machine object's translation).
                let Some(object) = self.service.object_with(id).cloned() else {
                    self.refusal = Some(format!("the scene has no object with ID {id}"));
                    return;
                };
                let mut after = object.translation;
                after[axis] = value;
                if let Err(error) = self.service.move_object(id, after) {
                    self.refusal = Some(error.to_string());
                }
            }
            TransformGroup::Rotation | TransformGroup::Scale => {
                // The step-2 groups: the SELECTED object's durable
                // triple with the one axis replaced, committed
                // through the service's value op (the service's
                // no-op law handles the equal-value commit — nothing
                // appends; the composition needs no staleness: it
                // embeds only the translation today).
                let Some(mut object) = self.service.object_with(id).cloned() else {
                    self.refusal = Some(format!("the scene has no object with ID {id}"));
                    return;
                };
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
    /// MACHINE object keeps the M3 WORKING translation while
    /// selected (live through a drag); every other selection — and
    /// every rotation/scale read, which holds no working state —
    /// addresses the SELECTED object's DURABLE triple (the value a
    /// commit writes is the value the field shows; the machine's
    /// object is the fallback when nothing is selected, the panel's
    /// hidden dead value).
    fn transform_values(&self, group: TransformGroup) -> [f32; 3] {
        let id = self.outliner.selected().unwrap_or(self.service.object().id);
        let object = self.service.object_with(id);
        match group {
            TransformGroup::Translation if id == self.service.object().id => {
                self.edit.translation()
            }
            TransformGroup::Translation => {
                object.map(|object| object.translation).unwrap_or([0.0; 3])
            }
            TransformGroup::Rotation => object.map(|object| object.rotation).unwrap_or([0.0; 3]),
            TransformGroup::Scale => object.map(|object| object.scale).unwrap_or([1.0; 3]),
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
            // The refused-append mapping (P0 D2): the value op carries
            // a refused or uncertain append as `Ok(SaveOutcome)` with
            // NON-ACCEPTED durability — checking only the `Err`
            // channel left the FIRST stale-parent rejection silent
            // (the field looked accepted while the transaction
            // refused). The shared inspector mapping refuses both
            // outcomes with their own messages, exactly as the
            // numeric fields' commits do.
            let outcome = state.service.set_object_parent(id, parent);
            if let Err(error) = outcome.and_then(inspector_commit_result) {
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
