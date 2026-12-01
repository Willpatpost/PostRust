//! Desktop front door for one bound campaign at a time.

mod view;

use std::f32::consts::FRAC_PI_3;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use engine_renderer::scene::SceneVertex;
use engine_renderer::{
    DemoScenePreference, DynamicLayers, FrameCamera, FrameSubmission, OutputTarget, RenderConfig,
    Renderer, SceneFrame,
};
use engine_shell::{
    DriverPreference, Event, InputSnapshot, KeyModifiers, Keycode, MouseButton, ShellApp,
    ShellConfig, WindowEvent, pace_until,
};

use super::Project;
use super::edit::{self, EditMachine, EditOutcome};
use super::inspector::{self, AXIS_NAMES, Inspector};
use super::journal::JournalUndo;
use super::ops::{OpStack, SceneField, SceneOp};
use super::outliner::Outliner;
use super::play::PlaySession;
use super::preferences::{Preferences, PreferencesStore};
use super::viewport;
use view::{HubView, Layout, MENU_SIZE};

const FRAME_RATE: u32 = 60;
const RECENT_PAGE_SIZE: usize = 4;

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
/// stopping returns the authored room exactly as it was.
struct ProjectScreen {
    project: Project,
    edit: EditMachine,
    ops: OpStack,
    /// The M4 journal-as-undo adapter's recovered tail — the
    /// restart-surviving history (see [`super::journal`]'s module
    /// doc): the undo walk consults the op-stack first, then this.
    history: JournalUndo,
    /// The journaled undo/redo's typed refusal, if the last
    /// gesture's transaction refused (the append path's error —
    /// the op retained, the history unchanged). The hub surfaces
    /// it in the error line; practically unreachable while the
    /// project holds the crossing lock (the store cannot move
    /// under the session).
    refusal: Option<String>,
    outliner: Outliner,
    inspector: Inspector,
    /// The M4 play session — the runtime instance derived at
    /// play-start from the authored scene. Structurally isolated:
    /// the session owns its derived world and player and holds no
    /// reference to any field above, so no runtime change can reach
    /// the authored data.
    play: Option<PlaySession>,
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
    fn step_edit(
        &mut self,
        snapshot: &engine_shell::InputSnapshot,
        extent: (u32, u32),
        logical: (u32, u32),
    ) -> EditOutcome {
        let outcome = self.edit.frame(snapshot, extent, logical);
        if let Some(before) = outcome.committed {
            self.ops.commit(SceneOp {
                object: self.project.object().id,
                field: SceneField::Translation,
                before,
                after: self.edit.translation(),
            });
        }
        let picked = self.edit.selected().then_some(self.project.object().id);
        self.outliner.sync_from_viewport(picked);
        outcome
    }

    /// The offerable undo depth — the op-stack's minted history
    /// plus the journal-recovered tail below it (the view's undo
    /// hint reads this; both surfaces are depth-capped, so the
    /// offer stays bounded).
    fn undo_depth(&self) -> usize {
        self.ops.depth() + self.history.depth()
    }

    /// One undo step — the JOURNALED INVERSE (M4, the M4M5 chain
    /// directive §1b): the op's before-value commits as a new
    /// authored-scene revision through [`Project::move_object`],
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
        if self.edit.drag_in_flight() || (!self.ops.can_undo() && !self.history.has_tail()) {
            return false;
        }
        let op = if let Some(op) = self.ops.next_undo() {
            op
        } else {
            self.history.next_tail().expect("the tail offered a pair")
        };
        match self.project.move_object(op.object, op.before) {
            Ok(()) => {
                if self.ops.can_undo() {
                    // The pop is the peek's promise: the same op
                    // moves onto the redo branch.
                    let _ = self.ops.undo();
                } else {
                    let pair = self.history.take_tail();
                    self.ops.offer_redo(pair);
                }
                self.edit.restore(op.before);
                true
            }
            Err(error) => {
                self.refusal = Some(error);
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
        if self.edit.drag_in_flight() || !self.ops.can_redo() {
            return false;
        }
        let Some(op) = self.ops.next_redo() else {
            return false;
        };
        match self.project.move_object(op.object, op.after) {
            Ok(()) => {
                let _ = self.ops.redo();
                self.edit.restore(op.after);
                true
            }
            Err(error) => {
                self.refusal = Some(error);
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
    /// gesture's decision half: the SAME operation a completed drag
    /// commits (the owner's M3 ruling). One axis changes; the other
    /// two hold the working translation's values. A value equal to
    /// the axis's current one is a no-op (no op, like a click — no
    /// redundant history).
    fn commit_numeric(&mut self, axis: usize, value: f32) {
        let before = self.edit.translation();
        let mut after = before;
        after[axis] = value;
        if after == before {
            return;
        }
        self.edit.restore(after);
        self.ops.commit(SceneOp {
            object: self.project.object().id,
            field: SceneField::Translation,
            before,
            after,
        });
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
            quit: false,
        };
        hub.update_preferences(PreferencesStore::load);
        hub
    }

    fn apply(&mut self, action: Action) {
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
            (Screen::Path { .. }, Action::Confirm) => self.confirm_path(),
            (Screen::Recent { .. }, Action::OpenRecent(slot)) => {
                if let Some(path) = self.visible_recents().get(slot) {
                    let result = Project::open(path);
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
            (Screen::Home | Screen::Project(_), Action::Quit) => self.quit = true,
            _ => {}
        }
    }

    fn confirm_path(&mut self) {
        let Screen::Path { choice, field } = &self.screen else {
            return;
        };
        if field.value.is_empty() {
            self.error = Some("Enter a project folder path.".to_owned());
            return;
        }
        let path = Path::new(&field.value);
        let result = match choice {
            ProjectChoice::New => match self.preferences.project_directory() {
                Some(directory) if !path.is_absolute() => Project::create(&directory.join(path)),
                _ => Project::create(path),
            },
            ProjectChoice::Open => Project::open(path),
        };
        self.opened_project(result);
    }

    fn opened_project(&mut self, result: Result<Project, String>) {
        match result {
            Ok(project) => {
                self.error = None;
                self.update_preferences(|store| store.record_opened_project(&project.root));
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
                // flight.
                let edit = EditMachine::new(project.object().translation);
                let history = JournalUndo::recover(&project);
                self.screen = Screen::Project(Box::new(ProjectScreen {
                    project,
                    edit,
                    ops: OpStack::new(),
                    history,
                    refusal: None,
                    outliner: Outliner::new(),
                    inspector: Inspector::new(),
                    play: None,
                }));
            }
            Err(error) => self.error = Some(error),
        }
    }

    /// The hub-internal save path: the working translation writes
    /// through `Project::move_object` — the same path the
    /// `--app move` terminal scaffold drives — and a successful
    /// write clears the dirty flag. Errors surface in the hub's
    /// error line (a stale parent asks for a reopen; a non-finite
    /// translation can never reach here — the machine's finiteness
    /// guard holds it).
    fn save_project(&mut self) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        let id = state.project.object().id;
        let translation = state.edit.translation();
        match state.project.move_object(id, translation) {
            Ok(()) => {
                state.edit.mark_saved();
                self.error = None;
            }
            Err(error) => self.error = Some(error),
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
        state.play = Some(PlaySession::start(state.edit.translation()));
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
                .project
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
        // `Project::move_object` — see `ProjectScreen::undo`), and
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

    /// The raw key's shell-drive wrapper: the m2c/m3 drives around
    /// the decision [`Self::key_route`] made (the batteries drive
    /// the decision directly; this half needs the real `ShellApp`).
    fn key(&mut self, key: Keycode, shortcut: bool, repeat: bool, app: &mut ShellApp) {
        match self.key_route(key, shortcut, repeat) {
            KeyRoute::Action(action) => self.apply(action),
            KeyRoute::CommitEntry => {
                self.commit_inspector_entry();
                // The commit-shaped end (no cancel edge), then the
                // keyboard returns to the viewport.
                app.end_interaction(inspector::INSPECTOR);
                app.set_focus_owner(Some(edit::VIEWPORT));
            }
            KeyRoute::CancelEntry => {
                self.cancel_inspector_entry();
                // The Esc press already cancelled the pending entry
                // with the m2b edge; the ownership transfer finds
                // nothing pending, so no second edge fires.
                app.set_focus_owner(Some(edit::VIEWPORT));
            }
            KeyRoute::PastePath => {
                let clipboard = app.window().subsystem().clipboard();
                match clipboard.clipboard_text() {
                    Ok(text) => self.text(clipboard_path(&text)),
                    Err(error) => self.error = Some(format!("Clipboard unavailable. {error}")),
                }
            }
            KeyRoute::PasteEntry => {
                let clipboard = app.window().subsystem().clipboard();
                match clipboard.clipboard_text() {
                    Ok(text) => self.text(&text),
                    Err(error) => self.error = Some(format!("Clipboard unavailable. {error}")),
                }
            }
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
            KeyRoute::Entry | KeyRoute::None => {}
        }
    }

    /// Commits the active inspector entry — the Enter gesture's
    /// decision half (hub.key performs the shell drives around it;
    /// the batteries drive this directly). An invalid draft refuses
    /// — the correction path: the entry stays live and the last
    /// valid value holds — with the error line naming the field.
    fn commit_inspector_entry(&mut self) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        let Some(value) = state.inspector.commit_value() else {
            self.error = Some(format!(
                "Enter one finite number for {}.",
                AXIS_NAMES[state.inspector.axis()]
            ));
            return;
        };
        let axis = state.inspector.axis();
        state.inspector.end();
        state.commit_numeric(axis, value);
        self.error = None;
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
    /// perform around it. `field`/`row` are the layout's hit-test
    /// results at the press (the view owns the geometry; this is
    /// the decision). The press cases, in order: a press inside the
    /// ACTIVE field keeps the entry (consumed); a press anywhere
    /// else ends it first (the draft discards, then the press
    /// routes on); a field press begins an entry when an object is
    /// selected (nothing selected names the correction path
    /// instead); a row press selects the object in BOTH places (the
    /// sync ruling); anything else belongs to the viewport.
    fn project_press(&mut self, field: Option<usize>, row: Option<usize>) -> ProjectPress {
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
        // The active entry first: a press inside its own rect keeps
        // it (consumed); a press anywhere else ends it (the draft
        // discards — never a surprise commit) and the press routes
        // on to whatever it landed on.
        let mut ended = false;
        if state.inspector.is_active() {
            if field == Some(state.inspector.axis()) {
                return ProjectPress::Hud;
            }
            state.inspector.end();
            ended = true;
        }
        // A field press begins an entry — the inspector edits the
        // SELECTED object; nothing selected names the correction
        // path instead of a dead field.
        if let Some(axis) = field {
            if state.outliner.selected().is_none() {
                self.error = Some("Select an object to edit its transform.".to_owned());
                return ProjectPress::Hud;
            }
            state.inspector.begin(axis, state.edit.translation());
            self.error = None;
            return ProjectPress::BeginEntry;
        }
        // A row press selects the object in BOTH places (the sync
        // ruling's panel half).
        if row.is_some() {
            state.outliner.select(state.project.object().id);
            state.edit.select(true);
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
/// returns and [`Hub::key`] drives. The variants the batteries
/// assert directly; the shell drives live only in the wrapper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyRoute {
    /// Apply a button action (the button lookup's result).
    Action(Action),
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
    /// Nothing to do.
    None,
}

enum HubInput {
    Key {
        key: Keycode,
        shortcut: bool,
        repeat: bool,
    },
    Text(String),
    Pointer {
        down: bool,
        position: [f32; 2],
    },
    FocusLost,
}

impl HubInput {
    fn from_event(event: &Event, window: u32) -> Option<Self> {
        if event.get_window_id() != Some(window) {
            return None;
        }
        match event {
            Event::KeyDown {
                keycode: Some(key),
                keymod,
                repeat,
                ..
            } => {
                let shortcut = keymod.intersects(
                    KeyModifiers::LCTRLMOD
                        | KeyModifiers::RCTRLMOD
                        | KeyModifiers::LGUIMOD
                        | KeyModifiers::RGUIMOD,
                ) && !keymod
                    .intersects(KeyModifiers::LALTMOD | KeyModifiers::RALTMOD);
                Some(Self::Key {
                    key: *key,
                    shortcut,
                    repeat: *repeat,
                })
            }
            Event::TextInput { text, .. } => Some(Self::Text(text.clone())),
            Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x,
                y,
                ..
            }
            | Event::MouseButtonUp {
                mouse_btn: MouseButton::Left,
                x,
                y,
                ..
            } => Some(Self::Pointer {
                down: matches!(event, Event::MouseButtonDown { .. }),
                position: [*x, *y],
            }),
            Event::Window {
                win_event: WindowEvent::FocusLost | WindowEvent::Minimized,
                ..
            } => Some(Self::FocusLost),
            _ => None,
        }
    }
}

/// Opens the desktop hub and closes the active campaign before returning.
pub fn run_hub() -> Result<(), String> {
    let mut app = ShellApp::new(ShellConfig {
        title: "PostRust".to_owned(),
        width: MENU_SIZE.0,
        height: MENU_SIZE.1,
        target_fps: FRAME_RATE,
        driver: DriverPreference::Real,
    })?;
    let mut renderer = Renderer::new(
        app.window(),
        RenderConfig {
            demo_scene: DemoScenePreference::Omitted,
            ..Default::default()
        },
    )
    .map_err(|error| format!("Open project hub renderer. {error}"))?;
    let mut hub = Hub::new(PreferencesStore::local());
    let result = run_window(&mut app, &mut renderer, &mut hub);
    let close = hub.close_project();
    result.and(close)
}

fn run_window(app: &mut ShellApp, renderer: &mut Renderer, hub: &mut Hub) -> Result<(), String> {
    let mut snapshot = InputSnapshot::default();
    let mut events = Vec::new();
    let mut view = HubView::default();
    // The editor room, attached ONCE at the first project screen —
    // the same reference content for every project, so a later
    // project reuses the live attach (the crate's per-project
    // translation rides the frame's world layer instead). The m3r
    // lit-material integration (the owner's §3.1 decided ruling,
    // the 2026-12-01 directive §2a): the room attaches as its
    // [`engine_renderer::SceneDescription`] through
    // `attach_scene` — the ADMITTED LIT-TEXTURED `LitVertex` route
    // — and every project-screen frame declares the dry lit scene
    // half (the day-preset light; see `viewport::project_submission`).
    // The mesh and the concrete albedo upload ONCE at this attach,
    // retained through swapchain/pipeline replacement, and the
    // crate still rides the per-frame world layer — BOTH halves
    // draw on the one frame (the frame recorder's dynamic-region
    // draw on scene-backed frames, `engine_renderer`'s
    // `vulkan::frame`).
    let mut room: Option<engine_renderer::SceneHandle> = None;
    // The project screen's crate, rebuilt when the view redraws or
    // the edit machine's working translation moves — live through a
    // drag, restored by a cancel, kept by a save (the interactive
    // gizmo; the terminal scaffold remains the headless route).
    // During play the crate is CONSTANT (the session derives from
    // the working translation at play-start and the machine is
    // frozen — authored data is immutable during play), so the
    // playing frame's rebuilds below reuse these bytes untouched.
    let mut crate_vertices = Vec::<SceneVertex>::new();
    // The M4 playing frame's world layer — the constant crate plus
    // the per-frame third-person player proxy, composed into ONE
    // retained buffer (the F-02 capacity-reuse discipline; cleared
    // and refilled every playing frame, never grown warm).
    let mut play_world = Vec::<SceneVertex>::new();
    // The play session's frame timing: the fixed-step movement clock
    // advances on the full raw frame interval (the demos' discipline
    // — rendering never gates the tick; minimized periods accrue).
    let mut timing = crate::frame_timing::FrameTiming::new();
    // The relative-mouse capture follows the play session (mouse
    // look while playing; the editor's pointer when not).
    let mut playing_before = false;
    let text_input = app.window().subsystem().text_input();
    let window = app.window_id();
    let frame_interval = Duration::from_secs_f64(1.0 / f64::from(FRAME_RATE));
    while !hub.quit {
        let target = Instant::now() + frame_interval;
        let frame_start = Instant::now();
        app.frame_into_with_events(&mut snapshot, |event| {
            events.extend(HubInput::from_event(event, window));
        });
        if snapshot.quit_requested {
            break;
        }
        let extent = app.window().size_in_pixels();
        let logical = app.window_size();
        let layout = Layout::new(extent);
        let redraw = !events.is_empty() || view.extent != extent;
        // M3: whether a pointer press this frame was consumed by a
        // HUD surface (button, outliner row, inspector field or
        // panel) — the machine's view of the frame's snapshot drops
        // it (the never-fight contract's pointer half: the viewport
        // never picks through a panel; RELEASES are never dropped —
        // a drag's button-up commits wherever the pointer is, the
        // m2c beyond-viewport discipline).
        let mut hud_press = false;
        for event in events.drain(..) {
            match event {
                HubInput::Key {
                    key,
                    shortcut,
                    repeat,
                } => hub.key(key, shortcut, repeat, app),
                HubInput::Text(text) => hub.text(&text),
                HubInput::FocusLost => {
                    hub.pressed = None;
                    // M3: focus loss abandons an in-flight inspector
                    // entry with the m2b edge (the shell already
                    // cancelled the pending interaction and cleared
                    // ownership; the state entry dies with it —
                    // nothing in flight survives a focus change).
                    // M4: a live play session discards its
                    // unconsumed input with the same discipline (the
                    // driver's pending look/jump never bursts on
                    // refocus).
                    if let Screen::Project(state) = &mut hub.screen {
                        state.inspector.end();
                        if let Some(play) = state.play.as_mut() {
                            play.clear_pending_input();
                        }
                    }
                }
                HubInput::Pointer { down, position } => {
                    if down && matches!(hub.screen, Screen::Project(_)) {
                        // The layout's hit tests at the press (the
                        // view owns the geometry; the hub decides).
                        let field = layout.inspector_field_at(logical, position);
                        let row = layout.outliner_row_at(logical, position);
                        match hub.project_press(field, row) {
                            ProjectPress::BeginEntry => {
                                app.set_focus_owner(Some(inspector::INSPECTOR));
                                // The owner's own pending entry
                                // persists across a field switch
                                // (the token is per-consumer); a
                                // fresh begin succeeds, a switch
                                // keeps the existing one.
                                app.begin_interaction(inspector::INSPECTOR);
                            }
                            ProjectPress::EndEntry => {
                                app.set_focus_owner(Some(edit::VIEWPORT));
                            }
                            ProjectPress::Hud | ProjectPress::Viewport => {}
                        }
                    }
                    let button = layout.button_at(hub, logical, position);
                    if down {
                        hub.pressed = button;
                        // A press over a button or one of the
                        // project screen's panels is HUD-consumed
                        // (the summary band is NOT a panel — the
                        // crate behind it stays directly
                        // draggable, the m2c form).
                        hud_press = button.is_some()
                            || (matches!(hub.screen, Screen::Project(_))
                                && layout.over_project_panels(logical, position));
                    } else if let Some(pressed) = hub.pressed.take()
                        && Some(pressed) == button
                    {
                        hub.apply(pressed);
                    }
                }
            }
            if hub.quit {
                break;
            }
            let has_text_field = matches!(hub.screen, Screen::Path { .. } | Screen::Settings(_))
                || matches!(&hub.screen, Screen::Project(state) if state.inspector.is_active());
            match (has_text_field, text_input.is_active(app.window())) {
                (true, false) => text_input.start(app.window()),
                (false, true) => text_input.stop(app.window()),
                _ => {}
            }
        }
        if hub.quit {
            break;
        }
        // M2 stage C + M3: on the project screen the viewport owns
        // keyboard/text focus — but the re-assert now respects the
        // INSPECTOR's active ownership (an entry holds focus until
        // it commits or cancels) and reads the LIVE token, not the
        // polled snapshot (this frame's events may have transferred
        // ownership already — reading the stale snapshot would
        // displace a just-begun entry the same frame it began).
        // Only an EMPTY slot (focus loss or minimization cleared
        // it) re-asserts the viewport. Leaving the project screen
        // releases ownership — the viewport's or the inspector's —
        // abandoning any in-flight drag or entry with exactly one
        // cancel edge.
        let project_screen = matches!(hub.screen, Screen::Project(_));
        if project_screen {
            if app.focus_owner().is_none() {
                app.set_focus_owner(Some(edit::VIEWPORT));
            }
        } else if app.focus_owner().is_some() {
            app.set_focus_owner(None);
        }
        // The edit machine steps even on minimized frames: the
        // cancel edge is per-poll and must never be missed (a
        // minimized window cancels the drag through the same edge).
        // A HUD-consumed press is dropped from the machine's view
        // of the snapshot (the pointer arbitration above).
        // M4: while a play session is live the machine is FROZEN —
        // the play surface owns the frame (the loop's play branch
        // below), and the machine's whole state holds verbatim until
        // the session stops.
        let mut translation_moved = false;
        let owned_view;
        let machine_snapshot = if hud_press {
            owned_view = {
                let mut view = snapshot.clone();
                view.mouse_pressed.clear();
                view
            };
            &owned_view
        } else {
            &snapshot
        };
        let playing = hub.playing();
        let split = timing.begin_frame(frame_start, !snapshot.window_minimized);
        if project_screen && let Screen::Project(state) = &mut hub.screen {
            if let Some(play) = state.play.as_mut() {
                // M4 — one playing frame, the demos' own discipline:
                // the shell snapshot maps onto the movement intent
                // (focus loss and minimization neutralize it), the
                // camera toggle takes E9's snap rule, focus loss and
                // the persistent minimized state discard unconsumed
                // input, and the fixed-step clock advances on the
                // FULL raw interval — minimized playing frames keep
                // their tick obligation exactly like the demos'.
                let mapped =
                    crate::player_demo::map_intent(&snapshot, app.is_held(Keycode::LShift));
                if snapshot.focus_lost || snapshot.window_minimized {
                    play.clear_pending_input();
                }
                if mapped.toggle_camera {
                    play.toggle_camera();
                }
                play.frame(split.sim_advance, mapped.intent);
            } else {
                let outcome = state.step_edit(machine_snapshot, extent, logical);
                translation_moved = outcome.translation_moved;
                match outcome.drive {
                    edit::InteractionDrive::Begin => {
                        app.begin_interaction(edit::VIEWPORT);
                    }
                    edit::InteractionDrive::End => {
                        app.end_interaction(edit::VIEWPORT);
                    }
                    edit::InteractionDrive::None => {}
                }
            }
        }
        // The relative-mouse capture follows the play session's
        // transitions (mouse look while playing; the editor's
        // pointer when not — the shell's look deltas are collected
        // only while captured).
        if playing != playing_before {
            app.set_relative_mouse(playing);
            playing_before = playing;
        }
        if snapshot.window_minimized || extent.0 == 0 || extent.1 == 0 {
            // Preserve pending visual updates through any number of minimized polls.
            if redraw {
                view.extent = (0, 0);
            }
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        if project_screen && room.is_none() {
            room = Some(
                renderer
                    .attach_scene(viewport::room_description())
                    .map_err(|error| format!("Attach the editor room. {error}"))?,
            );
        }
        if redraw || translation_moved || playing {
            view.build(layout, hub);
            // M4: the readout is LIVE while playing — the tick
            // counter and the player state change every frame, so
            // playing frames always rebuild the HUD (the crate's
            // own layer is constant during play — see below).
        }
        if redraw || translation_moved {
            // The crate re-emits at the edit machine's WORKING
            // translation (m2a's per-frame authoring rule): a drag
            // moves it live, a cancel restores it, a save keeps it.
            // Rebuilds ride redraw OR a moved translation — a drag
            // frame can carry no hub-mapped event at all (motion
            // is pointer-position state, not a HubInput). During
            // play neither fires (the machine is frozen), so the
            // crate's layer keeps the bytes it had at play-start —
            // the derived translation, exactly what the session
            // collides.
            crate_vertices = if let Screen::Project(state) = &hub.screen {
                viewport::crate_world_vertices(state.edit.translation())
            } else {
                Vec::new()
            };
        }
        let submission = if playing {
            // M4 — one playing frame's submission: the world layer
            // composes the constant crate plus the per-frame
            // third-person player proxy (from the SAME presented
            // read as the camera, E9's body-proxy rule) into the
            // one retained buffer.
            let Screen::Project(state) = &hub.screen else {
                unreachable!("playing implies the project screen")
            };
            let play = state.play.as_ref().expect("playing implies the session");
            play_world.clear();
            play_world.extend_from_slice(&crate_vertices);
            if play.third_person() {
                let presented = play.presented();
                let config = play.config();
                engine_renderer::scene::push_box(
                    &mut play_world,
                    [
                        presented.position[0] - config.radius,
                        presented.position[1],
                        presented.position[2] - config.radius,
                    ],
                    config.radius * 2.0,
                    config.height,
                    PLAYER_PROXY_COLOR,
                );
            }
            let aspect = extent.0 as f32 / extent.1 as f32;
            play_submission(aspect, extent, &play_world, &view.vertices, play)
        } else if project_screen {
            let aspect = extent.0 as f32 / extent.1 as f32;
            viewport::project_submission(aspect, extent, &crate_vertices, &view.vertices)
        } else {
            FrameSubmission {
                camera: FrameCamera {
                    view_proj: [
                        [1.0, 0.0, 0.0, 0.0],
                        [0.0, 1.0, 0.0, 0.0],
                        [0.0, 0.0, 1.0, 0.0],
                        [0.0, 0.0, 0.0, 1.0],
                    ],
                    eye: [0.0; 3],
                },
                output: OutputTarget {
                    window_size: extent,
                },
                layers: DynamicLayers {
                    hud: &view.vertices,
                    ..Default::default()
                },
                scene: None,
            }
        };
        let frame = renderer
            .submit_frame(submission)
            .map_err(|error| format!("Render project hub. {error}"))?;
        if !frame.presented && !frame.deferred && !frame.present_out_of_date {
            return Err(format!("Project hub presentation failed. {frame:?}"));
        }
        pace_until(target);
    }
    Ok(())
}

/// The playing frame's player-proxy color — the demos' own
/// player-proxy convention (`player_demo`'s third-person body box).
const PLAYER_PROXY_COLOR: [f32; 3] = [0.20, 0.80, 0.35];

/// One playing frame's submission — the M4 play mode's presentation
/// shape: the PRESENTED player camera
/// ([`PlaySession::camera_pose`] — the E9 interpolated read, never
/// the raw tick pose), the projection through the shared Stage-2
/// numeric helpers at the demos' own constants (60° vertical FOV,
/// the 0.1/200 depth range), the world layer (the constant crate
/// plus the per-frame third-person proxy), the HUD, and the room's
/// DRY lit scene half — the SAME day-preset light and pass set the
/// editor frame declares, so the attached room renders under play
/// exactly as under editing (the authored room's own bytes; the
/// battery pins the scene halves equal).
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::play::PlayPhase;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    /// The monotonic per-process scratch counter. The lib battery's
    /// parallel test threads can draw the SAME nanosecond timestamp
    /// on clocks with coarse practical granularity (observed on the
    /// macOS ARM64 runner: PR #85's run 46359072636, job
    /// 141649851284 — `AlreadyExists` at this helper's create_dir),
    /// so the timestamp alone is not a nonce. The counter makes
    /// same-process collisions impossible; the pid separates
    /// processes.
    static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

    fn scratch_root() -> PathBuf {
        let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "postrust-hub-{}-{seq}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        root
    }

    fn test_hub(root: &Path) -> Hub {
        Hub::new(Ok(PreferencesStore::in_directory(root.join("preferences"))))
    }

    #[test]
    fn hub_keeps_a_refused_path_editable_and_reopens_after_close() {
        let root = scratch_root();
        let project = root.join("Café Project");
        let mut hub = test_hub(&root);

        hub.apply(Action::Choose(ProjectChoice::Open));
        hub.text(project.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(
            hub.error
                .as_deref()
                .unwrap()
                .contains("open project directory")
        );
        let Screen::Path { field, .. } = &mut hub.screen else {
            panic!("open refusal left the form");
        };
        assert_eq!(Path::new(&field.value), project);
        field.move_caret(Keycode::Home);
        field.insert("ñ").unwrap();
        field.delete(true);
        assert_eq!(Path::new(&field.value), project);
        hub.apply(Action::Back);
        assert!(!project.exists());

        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(project.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        let Screen::Project(active) = &hub.screen else {
            panic!("new did not open a project");
        };
        assert_eq!(active.project.name, "Café Project");
        let mut competing = test_hub(&root);
        competing.apply(Action::Choose(ProjectChoice::Open));
        competing.text(project.to_str().unwrap());
        competing.apply(Action::Confirm);
        assert!(matches!(competing.screen, Screen::Path { .. }));
        assert!(
            competing
                .error
                .as_deref()
                .unwrap()
                .contains("already open for writing")
        );
        hub.apply(Action::Quit);
        assert!(hub.quit);
        hub.close_project().unwrap();

        let mut relaunched = test_hub(&root);
        relaunched.apply(Action::Choose(ProjectChoice::Open));
        relaunched.text(project.to_str().unwrap());
        relaunched.apply(Action::Confirm);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        let Screen::Project(active) = &relaunched.screen else {
            panic!("open did not recover a project");
        };
        assert_eq!(active.project.object().id, 1);
        assert_eq!(active.project.object().translation, [0.0; 3]);
        relaunched.apply(Action::Close);
        assert!(matches!(relaunched.screen, Screen::Home) && relaunched.error.is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn hub_reopens_recents_and_can_remove_a_missing_project() {
        let root = scratch_root();
        let directory = root.join("Préfèrred");
        let project = directory.join("Café Project");
        fs::create_dir(&directory).unwrap();

        let mut hub = test_hub(&root);
        hub.apply(Action::ShowSettings);
        hub.text(directory.to_str().unwrap());
        hub.apply(Action::Confirm);
        let canonical_directory = directory.canonicalize().unwrap();
        assert_eq!(
            hub.preferences.project_directory(),
            Some(canonical_directory.as_path())
        );
        hub.apply(Action::Back);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text("Café Project");
        hub.apply(Action::Confirm);
        let canonical_project = project.canonicalize().unwrap();
        assert!(
            matches!(&hub.screen, Screen::Project(active) if active.project.root == canonical_project)
        );
        hub.apply(Action::Close);
        assert!(hub.error.is_none());

        let mut launched = test_hub(&root);
        launched.apply(Action::ShowRecent);
        assert_eq!(
            launched.visible_recents(),
            std::slice::from_ref(&canonical_project)
        );
        launched.apply(Action::OpenRecent(0));
        assert!(
            matches!(&launched.screen, Screen::Project(active) if active.project.root == canonical_project)
        );
        launched.apply(Action::Close);

        let mut without_settings = Hub::new(Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "settings unavailable",
        )));
        without_settings.apply(Action::Choose(ProjectChoice::Open));
        without_settings.text(project.to_str().unwrap());
        without_settings.apply(Action::Confirm);
        assert!(matches!(without_settings.screen, Screen::Project(_)));
        assert!(without_settings.preferences_error.is_some());
        without_settings.apply(Action::Close);

        fs::rename(project, directory.join("Moved campaign")).unwrap();
        launched.apply(Action::ShowRecent);
        launched.apply(Action::OpenRecent(0));
        assert!(matches!(launched.screen, Screen::Recent { page: 0 }));
        assert!(
            launched
                .error
                .as_deref()
                .unwrap()
                .contains("open project directory")
        );
        assert_eq!(launched.visible_recents(), &[canonical_project]);
        launched.apply(Action::RemoveRecent(0));
        assert!(launched.visible_recents().is_empty());
        assert!(launched.error.is_none());
        launched.apply(Action::Back);
        launched.apply(Action::ShowGuides);
        assert!(matches!(launched.screen, Screen::Guides));
        launched.apply(Action::Back);
        assert!(matches!(launched.screen, Screen::Home));
        let mut reopened = test_hub(&root);
        reopened.apply(Action::ShowRecent);
        assert!(reopened.visible_recents().is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    /// The pointer-PIXEL aim helper for the interactive-edit
    /// witnesses: a world point's renderer pixel through the landed
    /// editor camera (the m2a camera battery's column-major clip
    /// product, inverted to pixels). The hub window's renderer
    /// pixels equal SDL points (its logical size is the menu size).
    fn pointer_pixel(point: [f32; 3]) -> [f32; 2] {
        let extent = MENU_SIZE;
        let aspect = extent.0 as f32 / extent.1 as f32;
        let view_proj = viewport::editor_view_projection(aspect);
        let mut clip = [0.0f32; 4];
        for row in 0..4 {
            clip[row] = view_proj[0][row] * point[0]
                + view_proj[1][row] * point[1]
                + view_proj[2][row] * point[2]
                + view_proj[3][row];
        }
        [
            (clip[0] / clip[3] + 1.0) * 0.5 * extent.0 as f32,
            (1.0 - clip[1] / clip[3]) * 0.5 * extent.1 as f32,
        ]
    }

    /// One interactive-edit frame: the snapshot shape the hub's loop
    /// hands the edit machine on the project screen (the viewport
    /// owns focus; the pointer is SDL points).
    fn edit_frame(
        position: [f32; 2],
        pressed: bool,
        released: bool,
    ) -> engine_shell::InputSnapshot {
        engine_shell::InputSnapshot {
            pointer_position: Some((position[0], position[1])),
            focus_owner: Some(edit::VIEWPORT),
            mouse_pressed: if pressed {
                vec![engine_shell::MouseButton::Left]
            } else {
                Vec::new()
            },
            mouse_released: if released {
                vec![engine_shell::MouseButton::Left]
            } else {
                Vec::new()
            },
            ..Default::default()
        }
    }

    /// Drives one full interactive drag through the edit machine —
    /// the exact frames the hub loop steps (press on the crate,
    /// ground-plane motion, release) — and leaves the machine at
    /// the committed translation.
    fn drag_the_crate(state: &mut ProjectScreen) {
        let extent = MENU_SIZE;
        let press = pointer_pixel([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press, extent);
        let anchor = viewport::ground_point(origin, direction)
            .expect("the crate's center aims below the horizon");
        state
            .edit
            .frame(&edit_frame(press, true, false), extent, extent);
        // The layout's framed walkthrough edit as the drag target:
        // the ground point 1.25 m +X, 1.5 m −Z from the grab.
        let target = pointer_pixel([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        state
            .edit
            .frame(&edit_frame(target, false, false), extent, extent);
        state
            .edit
            .frame(&edit_frame(target, false, true), extent, extent);
    }

    /// The authored-scene revision's own bytes from a project's
    /// store — the save path's writes (the revision tick, the
    /// content hash, and the content object), read through the same
    /// read-only head→parent walk `scene::load` performs.
    fn scene_revision(root: &std::path::Path) -> (u64, [u8; 32], Vec<u8>) {
        use engine_persist::CanonicalMedium;
        let mut medium = engine_persist::SqliteMedium::open_read_only(root.join("store.db"))
            .map_err(|error| error.to_string())
            .unwrap();
        let mut next = medium.head().map_err(|error| error.to_string()).unwrap();
        while let Some(id) = next {
            let record = medium
                .read_record(&id)
                .map_err(|error| error.to_string())
                .unwrap();
            if record
                .idempotency_key
                .as_deref()
                .is_some_and(|key| key.starts_with(b"postrust/editor-scene/"))
            {
                let [hash] = record.content_refs.as_slice() else {
                    panic!("the authored scene revision references one object");
                };
                let content = medium
                    .read_object(hash)
                    .map_err(|error| error.to_string())
                    .unwrap();
                return (record.tick, *hash.as_bytes(), content);
            }
            next = record.parent;
        }
        panic!("no authored scene revision in {}", root.display());
    }

    /// WITNESS 6 (save + reopen, the M2 exit demonstration's CPU
    /// half): the interactive drag moves the crate, the hub's Save
    /// action writes through [`Project::move_object`] — and for the
    /// same final translation the bytes THE SAVE WRITES (the
    /// authored-scene revision: content object, content hash,
    /// revision tick) are BYTE-IDENTICAL to the `--app move`
    /// terminal scaffold's (main.rs's `Command::AppProject::Move`
    /// arm: `Project::open` → `move_object` → `close`, the exact
    /// sequence this witness twins; the store file beyond the scene
    /// chain carries the instance-specific initial snapshot, so the
    /// save path's own bytes are the honest bar — see the
    /// comparison below). After save + close + reopen the object ID
    /// and translation recover exactly, and the reopened editor
    /// starts clean (no dirty flag, the working translation reset
    /// to the durable one).
    #[test]
    fn the_interactive_edit_saves_reopens_and_matches_the_scaffold_store_bytes() {
        let root = scratch_root();
        // Both projects carry the SAME folder name — the campaign
        // name enters the store, so the byte comparison must hold
        // the name fixed and vary only the parent.
        fs::create_dir(root.join("interactive")).unwrap();
        fs::create_dir(root.join("scaffold")).unwrap();
        let interactive_dir = root.join("interactive/project");
        let scaffold_dir = root.join("scaffold/project");

        // The interactive path: the hub creates the project, the
        // edit machine drags the crate (the same frames the loop
        // steps), the Save action writes, Close ends the session.
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(interactive_dir.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        let translation = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            drag_the_crate(state);
            let translation = state.edit.translation();
            assert!(state.edit.dirty(), "the completed drag set the dirty flag");
            assert!(
                (translation[0] - 1.25).abs() < 0.05
                    && translation[1] == 0.0
                    && (translation[2] + 1.5).abs() < 0.05,
                "the drag performs the layout's walkthrough edit: {translation:?}"
            );
            translation
        };
        hub.apply(Action::Save);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("save left the project screen");
            };
            assert!(!state.edit.dirty(), "the save cleared the dirty flag");
            assert_eq!(
                state.project.object().translation,
                translation,
                "the hub save wrote the working translation through move_object"
            );
        }
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // The scaffold twin: main.rs's `--app move` call sequence,
        // verbatim — create, open is implicit in create's session,
        // move_object at the SAME final translation, close.
        let mut scaffold = Project::create(&scaffold_dir).unwrap();
        let id = scaffold.object().id;
        scaffold.move_object(id, translation).unwrap();
        scaffold.close().unwrap();

        // The determinism bar, on the bytes THE EDIT WRITES: the
        // authored-scene revision's content object (the encoded
        // `SceneObject` the save appends), its content hash, and
        // its revision tick — byte-identical across the two paths
        // for the same final translation. The store FILE beyond
        // the scene chain carries the campaign's initial snapshot,
        // whose bytes are instance-specific (two `--app new`
        // campaigns with identical names already differ at byte
        // ~8102 — measured; a pre-existing property outside this
        // lane's ownership, flagged in its report), so whole-file
        // comparison is not the honest bar — the save path's own
        // bytes are.
        let interactive = scene_revision(&interactive_dir);
        let scaffold = scene_revision(&scaffold_dir);
        assert_eq!(
            interactive.0, scaffold.0,
            "the save lands at the same campaign tick on both paths"
        );
        assert_eq!(interactive.1, scaffold.1, "the content hash is identical");
        assert_eq!(
            interactive.2, scaffold.2,
            "the interactive save and the --app move scaffold write byte-identical scene content"
        );

        // The restart check, interactive form: reopen recovers the
        // ID and translation exactly, and starts clean.
        let mut relaunched = test_hub(&root);
        relaunched.apply(Action::Choose(ProjectChoice::Open));
        relaunched.text(interactive_dir.to_str().unwrap());
        relaunched.apply(Action::Confirm);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        {
            let Screen::Project(state) = &relaunched.screen else {
                panic!("open did not recover a project");
            };
            assert_eq!(state.project.object().id, 1);
            assert_eq!(
                state.project.object().translation,
                translation,
                "the ID and translation recover exactly"
            );
            assert_eq!(state.edit.translation(), translation);
            assert!(!state.edit.dirty(), "reopen starts clean");
        }
        relaunched.apply(Action::Close);
        fs::remove_dir_all(root).unwrap();
    }

    /// Drives one full interactive drag through the project
    /// screen's OWN step — the exact per-frame drive the hub loop
    /// performs (`step_edit`: the machine frame, the op minting,
    /// the selection mirror). The m2c helper above drives the
    /// machine half alone; this drives the M3 loop path. The press
    /// aims at the crate's CURRENT center — the pick follows the
    /// object, so the helper works from any starting pose.
    fn drag_the_crate_stepwise(state: &mut ProjectScreen) -> [f32; 3] {
        let extent = MENU_SIZE;
        let current = state.edit.translation();
        let press = pointer_pixel([current[0], 0.5, current[2]]);
        let (origin, direction) = viewport::pointer_ray(press, extent);
        let anchor = viewport::ground_point(origin, direction)
            .expect("the crate's center aims below the horizon");
        state.step_edit(&edit_frame(press, true, false), extent, extent);
        // The layout's framed walkthrough edit as the drag target:
        // the ground point 1.25 m +X, 1.5 m −Z from the grab.
        let target = pointer_pixel([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        state.step_edit(&edit_frame(target, false, false), extent, extent);
        state.step_edit(&edit_frame(target, false, true), extent, extent);
        state.edit.translation()
    }

    /// M3 WITNESS (the exit demonstration, headless — EDITOR-ROADMAP
    /// M3's own line): drag the crate, change its transform
    /// numerically, undo twice, redo twice, save, and reopen. The
    /// numeric edit routes through the SAME operation the completed
    /// drag committed (two ops for two edits); each undo restores
    /// the prior op's before-value and the second undo returns the
    /// working translation to the SAVED one — the dirty flag
    /// honestly clears; redo re-applies both; the save writes; the
    /// reopen recovers the exact translation with the IN-MEMORY
    /// op-stack born empty (its own m3e contract — the journal's
    /// surviving history is the m4 witnesses' subject); and the
    /// save bytes the undo/redo-mediated session writes are
    /// byte-identical to the `--app move` scaffold's at the same
    /// final translation (the journaled inverse/forward
    /// transactions append revisions, but the HEAD scene content
    /// the save leaves is the same bytes the direct scaffold
    /// writes).
    #[test]
    fn the_m3_exit_demonstration_undo_redo_save_and_reopen() {
        let root = scratch_root();
        fs::create_dir(root.join("edited")).unwrap();
        fs::create_dir(root.join("scaffold")).unwrap();
        let edited_dir = root.join("edited/project");
        let scaffold_dir = root.join("scaffold/project");

        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(edited_dir.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // DRAG the crate — the loop's own per-frame drive.
        let dragged = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            let dragged = drag_the_crate_stepwise(state);
            assert_eq!(
                state.ops.depth(),
                1,
                "one undo entry per completed drag (the owner's ruling)"
            );
            assert_eq!(
                state.outliner.selected(),
                Some(1),
                "the drag's press selected the crate — the viewport pick mirrors into the outliner"
            );
            assert!(state.edit.dirty());
            dragged
        };

        // CHANGE THE TRANSFORM NUMERICALLY — the loop's own pointer
        // and commit decisions: the outliner row click (the sync
        // ruling's panel half), then the field entry and its
        // commit. The row click routes through the layout's real
        // hit test.
        let layout = Layout::new(MENU_SIZE);
        let row = layout.outliner_row_at(MENU_SIZE, [100.0, 266.0]);
        assert_eq!(row, Some(0), "the row's hit rect selects slot 0");
        match hub.project_press(None, row) {
            ProjectPress::Hud => {}
            other => panic!("a row click is a HUD press, not {other:?}"),
        }
        let field = layout.inspector_field_at(MENU_SIZE, [650.0, 265.0]);
        assert_eq!(field, Some(0), "the X field's hit rect selects axis 0");
        match hub.project_press(field, None) {
            ProjectPress::BeginEntry => {}
            other => panic!("a field press begins the entry, not {other:?}"),
        }
        hub.text("2.5");
        hub.commit_inspector_entry();
        let numeric = {
            let Screen::Project(state) = &hub.screen else {
                panic!("the commit left the project screen");
            };
            assert!(!state.inspector.is_active(), "the commit ended the entry");
            assert_eq!(
                state.ops.depth(),
                2,
                "the numeric edit committed the SAME op type"
            );
            assert_eq!(
                state.edit.translation(),
                [2.5, dragged[1], dragged[2]],
                "one axis changes; the other two hold"
            );
            assert!(state.edit.dirty());
            state.edit.translation()
        };

        // UNDO TWICE: the numeric edit first, then the drag — the
        // second undo returns the working translation to the SAVED
        // (born) one, so the dirty flag honestly clears.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("undo left the project screen");
            };
            assert!(state.undo());
            assert_eq!(
                state.edit.translation(),
                dragged,
                "undo restores the numeric edit's before"
            );
            assert!(state.undo());
            assert_eq!(
                state.edit.translation(),
                [0.0; 3],
                "the second undo restores the drag's before — the born pose"
            );
            assert!(
                !state.edit.dirty(),
                "undo returning to the saved translation clears the dirty flag honestly"
            );
            assert!(!state.undo(), "the history is empty");
            // REDO TWICE: both edits re-apply in order.
            assert!(state.redo());
            assert_eq!(state.edit.translation(), dragged);
            assert!(state.redo());
            assert_eq!(state.edit.translation(), numeric);
            assert!(!state.redo(), "the branch is empty");
            assert!(state.edit.dirty());
        }

        // SAVE: the working translation becomes durable.
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("save left the project screen");
            };
            assert!(!state.edit.dirty());
            assert_eq!(
                state.project.object().translation,
                numeric,
                "the hub save wrote the working translation through move_object"
            );
            assert_eq!(
                state.ops.depth(),
                2,
                "the save keeps the in-session history"
            );
        }
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // The scaffold twin at the SAME final translation — the
        // determinism bar: the undo/redo-mediated session's save
        // bytes are byte-identical to the direct scaffold's.
        let mut scaffold = Project::create(&scaffold_dir).unwrap();
        scaffold.move_object(1, numeric).unwrap();
        scaffold.close().unwrap();
        let edited = scene_revision(&edited_dir);
        let twin = scene_revision(&scaffold_dir);
        assert_eq!(edited.0, twin.0, "the save lands at the same campaign tick");
        assert_eq!(edited.1, twin.1, "the content hash is identical");
        assert_eq!(
            edited.2, twin.2,
            "the undo/redo-mediated save and the --app move scaffold write byte-identical scene content"
        );

        // REOPEN: the ID and translation recover exactly — and the
        // IN-MEMORY op-stack does not survive the restart (born
        // empty at open — its own m3e contract, the assertions
        // below). The M4 journal-as-undo adapter recovers the
        // journal's surviving history into its tail BESIDE the
        // stack (the m4 witnesses pin that survival); this
        // demonstration's session left the stack's contract
        // untouched.
        let mut relaunched = test_hub(&root);
        relaunched.apply(Action::Choose(ProjectChoice::Open));
        relaunched.text(edited_dir.to_str().unwrap());
        relaunched.apply(Action::Confirm);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        {
            let Screen::Project(state) = &relaunched.screen else {
                panic!("open did not recover a project");
            };
            assert_eq!(state.project.object().id, 1);
            assert_eq!(
                state.project.object().translation,
                numeric,
                "the ID and translation recover exactly"
            );
            assert_eq!(state.edit.translation(), numeric);
            assert!(!state.edit.dirty(), "reopen starts clean");
            assert_eq!(state.outliner.selected(), None, "reopen selects nothing");
            assert!(!state.inspector.is_active());
            assert_eq!(
                state.ops.depth(),
                0,
                "undo history does not survive restart at M3 (the owner's ruling)"
            );
            assert!(!state.ops.can_undo() && !state.ops.can_redo());
        }
        relaunched.apply(Action::Close);
        fs::remove_dir_all(root).unwrap();
    }

    /// M3 WITNESS (the correction path, the roadmap's exit line):
    /// INVALID numeric input refuses the commit, names the field in
    /// the error line, leaves the entry LIVE with the author's
    /// draft, and the last valid value holds — then the corrected
    /// draft commits, and the viewport stays usable throughout: a
    /// fresh drag after the entry closes commits through the
    /// machine exactly as before (the never-fight arbitration
    /// returns the keyboard and the pointer to the viewport).
    #[test]
    fn invalid_numeric_input_leaves_a_correction_path_and_the_viewport_usable() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("corrected").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        let held = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            let held = drag_the_crate_stepwise(state);
            assert!(state.edit.dirty());
            held
        };
        // Begin the X field's entry through the pointer decision.
        let layout = Layout::new(MENU_SIZE);
        let field = layout.inspector_field_at(MENU_SIZE, [650.0, 265.0]);
        match hub.project_press(field, None) {
            ProjectPress::BeginEntry => {}
            other => panic!("a field press begins the entry, not {other:?}"),
        }
        // Type garbage and commit: the refusal names the field, the
        // entry stays live, and the last valid value holds.
        hub.text("soon");
        hub.commit_inspector_entry();
        assert!(
            hub.error.as_deref().unwrap().contains("X"),
            "the refusal names the field: {:?}",
            hub.error
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the refusal left the project screen");
            };
            assert!(
                state.inspector.is_active(),
                "the entry stays live (the correction path)"
            );
            assert_eq!(
                state.edit.translation(),
                held,
                "the last valid value holds — never state a store could not hold"
            );
            assert_eq!(state.ops.depth(), 1, "the refused commit minted no op");
        }
        // The keyboard suspension while the entry is live: an S
        // routes into the entry, not Save (the never-fight key
        // half).
        assert_eq!(
            hub.key_route(Keycode::S, false, false),
            KeyRoute::Entry,
            "an S typed into the field must not Save"
        );
        // The correction: replace the draft and commit.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the correction left the project screen");
            };
            state.inspector.select_whole_draft();
        }
        hub.text("3.5");
        hub.commit_inspector_entry();
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the corrected commit left the project screen");
            };
            assert!(hub.error.is_none(), "{:?}", hub.error);
            assert!(!state.inspector.is_active());
            assert_eq!(state.edit.translation(), [3.5, held[1], held[2]]);
            assert_eq!(state.ops.depth(), 2, "the corrected draft committed one op");
        }
        // The cancel path: begin the Y field, type garbage, cancel —
        // the draft discards and the value holds.
        let field = layout.inspector_field_at(MENU_SIZE, [650.0, 289.0]);
        assert_eq!(field, Some(1), "the Y field's hit rect selects axis 1");
        match hub.project_press(field, None) {
            ProjectPress::BeginEntry => {}
            other => panic!("a field press begins the entry, not {other:?}"),
        }
        hub.text("nope");
        hub.cancel_inspector_entry();
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the cancel left the project screen");
            };
            assert!(!state.inspector.is_active(), "the cancel ended the entry");
            assert_eq!(
                state.edit.translation(),
                [3.5, held[1], held[2]],
                "the cancel discards the draft — the last valid value holds"
            );
        }
        // THE VIEWPORT STAYS USABLE: a fresh drag commits through
        // the machine exactly as before (the keyboard and pointer
        // returned to the viewport with the entry closed).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the drag left the project screen");
            };
            let again = drag_the_crate_stepwise(state);
            assert_ne!(
                again,
                [3.5, held[1], held[2]],
                "the fresh drag moved the crate"
            );
            assert_eq!(
                state.ops.depth(),
                3,
                "the drag committed through the same op type"
            );
            assert!(state.edit.dirty());
        }
        hub.apply(Action::Close);
        fs::remove_dir_all(root).unwrap();
    }

    /// M3 WITNESS (the keyboard routing): the project screen's keys
    /// route through the never-fight contract — with NO entry
    /// live, the m2c button shortcuts hold and Ctrl+Z/Ctrl+Y route
    /// undo/redo; with an entry LIVE, every key routes into the
    /// entry (button shortcuts, undo, and redo all suspend); and
    /// the m2c routing on the other screens is unchanged.
    #[test]
    fn the_keyboard_routes_through_the_never_fight_contract() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("routed").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // No entry live: the m2c shortcuts hold; undo/redo route.
        assert_eq!(
            hub.key_route(Keycode::S, false, false),
            KeyRoute::Action(Action::Save)
        );
        assert_eq!(hub.key_route(Keycode::Z, true, false), KeyRoute::Undo);
        assert_eq!(hub.key_route(Keycode::Y, true, false), KeyRoute::Redo);
        assert_eq!(hub.key_route(Keycode::Z, true, true), KeyRoute::None);
        // An entry live: everything routes into it.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            state.outliner.select(1);
            state.inspector.begin(2, state.edit.translation());
        }
        for key in [Keycode::S, Keycode::C, Keycode::Q] {
            assert_eq!(
                hub.key_route(key, false, false),
                KeyRoute::Entry,
                "{key:?} typed into the field must not fire its button"
            );
        }
        assert_eq!(
            hub.key_route(Keycode::Z, true, false),
            KeyRoute::Entry,
            "undo suspends while the entry owns the keyboard"
        );
        assert_eq!(
            hub.key_route(Keycode::Y, true, false),
            KeyRoute::Entry,
            "redo suspends while the entry owns the keyboard"
        );
        assert_eq!(
            hub.key_route(Keycode::Return, false, false),
            KeyRoute::CommitEntry
        );
        assert_eq!(
            hub.key_route(Keycode::KpEnter, false, false),
            KeyRoute::CommitEntry
        );
        assert_eq!(
            hub.key_route(Keycode::Escape, false, false),
            KeyRoute::CancelEntry
        );
        // A draft edit routes into the entry and edits the draft.
        assert_eq!(
            hub.key_route(Keycode::Backspace, false, false),
            KeyRoute::Entry
        );
        hub.cancel_inspector_entry();
        // The m2c routing on the other screens is unchanged: Home's
        // N opens the new-project path; the path screen's Enter
        // confirms.
        hub.apply(Action::Close);
        hub.apply(Action::Back);
        assert!(matches!(hub.screen, Screen::Home));
        assert_eq!(
            hub.key_route(Keycode::N, false, false),
            KeyRoute::Action(Action::Choose(ProjectChoice::New))
        );
        hub.apply(Action::Choose(ProjectChoice::New));
        assert_eq!(
            hub.key_route(Keycode::Return, false, false),
            KeyRoute::Action(Action::Confirm)
        );
        fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS 5 (dirty indicator, view half): the project screen's
    /// view carries the dirty indicator while the edit is unsaved —
    /// and the save's clearing changes the rendered surface back.
    /// The summary line shows the WORKING translation (the current
    /// authored state), not the durable one.
    #[test]
    fn the_project_view_shows_the_dirty_indicator_until_the_save() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("indicator").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        let extent = MENU_SIZE;
        let layout = Layout::new(extent);
        let mut view = HubView::default();
        // Before any edit: clean.
        view.build(layout, &hub);
        let clean = view.vertices.len();
        // A completed drag: dirty — the view gains the indicator.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            drag_the_crate(state);
            let translation = state.edit.translation();
            assert!(state.edit.dirty());
            assert_ne!(
                state.project.object().translation,
                translation,
                "the working translation is ahead of the durable one"
            );
        }
        view.build(layout, &hub);
        let dirty = view.vertices.len();
        assert!(
            dirty > clean,
            "the dirty indicator adds to the rendered surface ({dirty} vs {clean})"
        );
        // The save clears it: the indicator's quads leave the
        // surface (the summary keeps showing the now-durable
        // translation, so the exact count is the clean shape plus
        // the translation's own text — the invariant is the
        // indicator's presence and absence).
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        view.build(layout, &hub);
        let saved = view.vertices.len();
        assert!(
            saved < dirty,
            "the save's clearing removes the indicator's quads ({saved} vs {dirty})"
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("save left the project screen");
            };
            assert!(!state.edit.dirty());
            assert_eq!(state.project.object().translation, state.edit.translation());
        }
        hub.apply(Action::Close);
        fs::remove_dir_all(root).unwrap();
    }

    /// A walking intent for the play-frame drives (the same intent
    /// the loop's mapping produces for a held W).
    fn play_forward() -> engine_core::MoveIntent {
        engine_core::MoveIntent {
            forward: 1,
            ..engine_core::MoveIntent::default()
        }
    }

    /// M4 WITNESS (the exit demonstration's play legs, headless —
    /// EDITOR-ROADMAP M4's own line): edit the room, play, pause,
    /// advance exactly one tick, stop — the authored room returns
    /// with its original state. The isolation contract is proven at
    /// every leg: the store's authored-scene revision (tick, content
    /// hash, content bytes) and the editor's WHOLE state (working
    /// translation, dirty flag, op depth, selection) hold through
    /// the session — MID-SESSION, while the runtime player has
    /// demonstrably diverged from the spawn — and return identically
    /// after the stop. The keyboard routes name the never-fight
    /// contract at each transition.
    #[test]
    fn the_m4_play_legs_edit_play_pause_step_stop_and_the_authored_room_returns() {
        let root = scratch_root();
        fs::create_dir(root.join("edited")).unwrap();
        let project_dir = root.join("edited/project");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(project_dir.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // EDIT the room — the M3 exit demonstration's own drag (the
        // loop's own per-frame drive).
        let (working, dirty, ops, selected) = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            let working = drag_the_crate_stepwise(state);
            assert!(state.edit.dirty());
            (
                working,
                state.edit.dirty(),
                state.ops.depth(),
                state.outliner.selected(),
            )
        };
        assert_eq!(ops, 1, "the completed drag minted its one op");
        let revision_before = scene_revision(&project_dir);

        // PLAY: the P route (the keyboard contract) starts the
        // session — the runtime instance derives from the authored
        // scene at play-start.
        assert_eq!(
            hub.key_route(Keycode::P, false, false),
            KeyRoute::Action(Action::Play)
        );
        hub.apply(Action::Play);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // The §1a PLAYER scenario: the reference room's player spawn
        // (the layout's feet, facing into the room), and the runtime
        // DIVERGES while the authored room holds — frames with a
        // walking intent move the player (the loop's own frame
        // drive: the same `play.frame` call).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("play left the project screen");
            };
            let play = state.play.as_mut().expect("the play session");
            let readout = play.readout();
            assert_eq!(readout.player.position, [0.0, 0.0, 2.5], "the §1a spawn");
            assert_eq!(readout.player.yaw, 0.0);
            assert_eq!(readout.phase, PlayPhase::Running);
            for _ in 0..30 {
                play.frame(Duration::from_millis(16), play_forward());
            }
            let readout = play.readout();
            assert!(readout.tick >= 25, "the live clock executed its ticks");
            assert!(
                readout.player.position[2] < 2.4,
                "the player walked into the room (the runtime diverges): {:?}",
                readout.player.position
            );
        }
        // The isolation contract, MID-SESSION: no save happened and
        // the editor state held.
        assert_eq!(
            scene_revision(&project_dir),
            revision_before,
            "the authored-scene revision is untouched while playing"
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the mid-session check left the project screen");
            };
            assert_eq!(state.edit.translation(), working);
            assert_eq!(state.edit.dirty(), dirty);
            assert_eq!(state.ops.depth(), ops);
            assert_eq!(state.outliner.selected(), selected);
        }

        // A step request while RUNNING is the silent no-op (the live
        // clock owns advancement — the request never queues).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the step check left the project screen");
            };
            let play = state.play.as_mut().unwrap();
            let ticks = play.readout().tick;
            play.request_step();
            play.frame(Duration::ZERO, engine_core::MoveIntent::default());
            assert_eq!(play.readout().tick, ticks);
        }

        // PAUSE: the P route toggles the freeze; frozen frames with
        // a walking intent change NOTHING.
        assert_eq!(
            hub.key_route(Keycode::P, false, false),
            KeyRoute::Action(Action::Pause)
        );
        hub.apply(Action::Pause);
        let frozen = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("pause left the project screen");
            };
            let play = state.play.as_mut().unwrap();
            assert_eq!(play.phase(), PlayPhase::Paused);
            let frozen = play.readout();
            for _ in 0..10 {
                play.frame(Duration::from_millis(16), play_forward());
            }
            assert_eq!(play.readout(), frozen, "the freeze holds");
            frozen
        };

        // STEP: exactly one tick — the T route's request, consumed
        // by the frame's drive with the frame's intent.
        assert_eq!(
            hub.key_route(Keycode::T, false, false),
            KeyRoute::Action(Action::Step)
        );
        hub.apply(Action::Step);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the step left the project screen");
            };
            let play = state.play.as_mut().unwrap();
            play.frame(Duration::ZERO, play_forward());
            assert_eq!(
                play.readout().tick,
                frozen.tick + 1,
                "the step advanced EXACTLY one tick"
            );
            assert!(
                play.readout().player.position[2] < frozen.player.position[2],
                "the stepped tick walked the player one tick's walk"
            );
        }

        // STOP: the Esc route ends the session — the authored room
        // returns with its original state (the isolation contract's
        // own bar: the store's revision bytes AND the editor's whole
        // state).
        assert_eq!(
            hub.key_route(Keycode::Escape, false, false),
            KeyRoute::Action(Action::Stop)
        );
        hub.apply(Action::Stop);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("stop left the project screen");
            };
            assert!(state.play.is_none(), "the session ended");
            assert_eq!(
                state.edit.translation(),
                working,
                "the working translation returns"
            );
            assert_eq!(state.edit.dirty(), dirty, "the dirty flag returns");
            assert_eq!(state.ops.depth(), ops, "the op history returns");
            assert_eq!(state.outliner.selected(), selected, "the selection returns");
            assert!(!state.inspector.is_active());
        }
        assert_eq!(
            scene_revision(&project_dir),
            revision_before,
            "the authored-scene revision is byte-identical through the \
             whole play session"
        );
        // The editor routing returns: S saves again.
        assert_eq!(
            hub.key_route(Keycode::S, false, false),
            KeyRoute::Action(Action::Save)
        );

        // The session replays from the same authored state: a second
        // play derives again (and stops clean).
        hub.apply(Action::Play);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        assert!(hub.playing());
        hub.apply(Action::Stop);
        assert_eq!(
            scene_revision(&project_dir),
            revision_before,
            "the second session changed nothing either"
        );
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        fs::remove_dir_all(root).unwrap();
    }

    /// M4 WITNESS (the never-fight contract's play half): play
    /// REFUSES to start while a drag is in flight or an inspector
    /// entry is live (the interaction owns the working translation /
    /// the keyboard — the same refusal shape undo/redo take), and
    /// while playing the editor shortcuts SUSPEND (Save, Close,
    /// undo, redo — the play surface owns the keyboard; Quit stays,
    /// the player is never trapped), panel presses are consumed (no
    /// entry begins, no row selects), and text routes nowhere. After
    /// the stop the editor routing returns EXACTLY.
    #[test]
    fn play_suspends_the_editor_surface_and_refuses_to_start_mid_interaction() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("routing").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // Refused while a DRAG is in flight: the press aims at the
        // crate and holds (the m2c in-flight form).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            let current = state.edit.translation();
            let press = pointer_pixel([current[0], 0.5, current[2]]);
            state.step_edit(&edit_frame(press, true, false), MENU_SIZE, MENU_SIZE);
            assert!(state.edit.drag_in_flight(), "the drag is in flight");
        }
        hub.apply(Action::Play);
        assert!(
            hub.error.as_deref().unwrap().contains("drag"),
            "the refusal names the drag: {:?}",
            hub.error
        );
        assert!(!hub.playing(), "the refusal started no session");
        {
            // Release at the grab point: the drag ends (a click —
            // selection only, no op).
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the release left the project screen");
            };
            let current = state.edit.translation();
            let press = pointer_pixel([current[0], 0.5, current[2]]);
            state.step_edit(&edit_frame(press, false, true), MENU_SIZE, MENU_SIZE);
            assert!(!state.edit.drag_in_flight());
        }

        // Refused while an INSPECTOR ENTRY is live (the selection
        // from the click lets the field press begin one).
        let layout = Layout::new(MENU_SIZE);
        let field = layout.inspector_field_at(MENU_SIZE, [650.0, 265.0]);
        assert_eq!(field, Some(0), "the X field's hit rect selects axis 0");
        match hub.project_press(field, None) {
            ProjectPress::BeginEntry => {}
            other => panic!("a field press begins the entry, not {other:?}"),
        }
        hub.apply(Action::Play);
        assert!(
            hub.error.as_deref().unwrap().contains("entry"),
            "the refusal names the entry: {:?}",
            hub.error
        );
        assert!(!hub.playing());
        hub.cancel_inspector_entry();

        // Playing: the editor shortcuts suspend; the play actions
        // route; Quit stays.
        hub.apply(Action::Play);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        assert_eq!(
            hub.key_route(Keycode::S, false, false),
            KeyRoute::None,
            "Save suspends while playing"
        );
        assert_eq!(
            hub.key_route(Keycode::C, false, false),
            KeyRoute::None,
            "Close suspends while playing"
        );
        assert_eq!(
            hub.key_route(Keycode::Z, true, false),
            KeyRoute::None,
            "undo suspends while playing (the history is frozen)"
        );
        assert_eq!(
            hub.key_route(Keycode::Y, true, false),
            KeyRoute::None,
            "redo suspends while playing"
        );
        assert_eq!(
            hub.key_route(Keycode::P, false, false),
            KeyRoute::Action(Action::Pause)
        );
        assert_eq!(
            hub.key_route(Keycode::T, false, false),
            KeyRoute::Action(Action::Step)
        );
        assert_eq!(
            hub.key_route(Keycode::Escape, false, false),
            KeyRoute::Action(Action::Stop)
        );
        assert_eq!(
            hub.key_route(Keycode::Q, false, false),
            KeyRoute::Action(Action::Quit),
            "Quit stays while playing — the player is never trapped"
        );

        // The pointer: panel presses are consumed while playing (no
        // entry begins; the frozen editor state — including the
        // outliner's pre-play selection — holds unchanged).
        let selected_before = {
            let Screen::Project(state) = &hub.screen else {
                panic!("the pointer check left the project screen");
            };
            state.outliner.selected()
        };
        match hub.project_press(field, None) {
            ProjectPress::Hud => {}
            other => panic!("a field press while playing is consumed, not {other:?}"),
        }
        let row = layout.outliner_row_at(MENU_SIZE, [100.0, 266.0]);
        assert_eq!(row, Some(0), "the row's hit rect selects slot 0");
        match hub.project_press(None, row) {
            ProjectPress::Hud => {}
            other => panic!("a row press while playing is consumed, not {other:?}"),
        }
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the pointer check left the project screen");
            };
            assert!(!state.inspector.is_active(), "no entry began");
            assert_eq!(
                state.outliner.selected(),
                selected_before,
                "the frozen selection holds — a row press while playing \
                 selects nothing"
            );
        }
        // Text routes nowhere while playing.
        hub.text("garbage");
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // Stop: the editor routing returns EXACTLY.
        hub.apply(Action::Stop);
        assert_eq!(
            hub.key_route(Keycode::S, false, false),
            KeyRoute::Action(Action::Save)
        );
        assert_eq!(hub.key_route(Keycode::Z, true, false), KeyRoute::Undo);
        assert_eq!(hub.key_route(Keycode::Y, true, false), KeyRoute::Redo);
        hub.apply(Action::Close);
        fs::remove_dir_all(root).unwrap();
    }

    /// M4 WITNESS (the readout, view half): the playing surface
    /// renders the phase, the tick, and the player state (a distinct
    /// surface from the editor's project screen), the PAUSED phase
    /// redraws its own surface (the phase word and the pause
    /// toggle's label change), and the stop returns the editor's
    /// surface.
    #[test]
    fn the_play_readout_renders_the_phase_tick_and_player_state() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        // The project name is deliberately LONG AND FIXED: the editor
        // surface renders the project path (clipped to 77) and the
        // project name (clipped to 51), and a SHORT name lets the
        // scratch root's run-to-run length (pid digits, the
        // scheduling-dependent scratch seq) leak into the compared
        // vertex counts — on one CI run the shift landed the editor
        // surface exactly ON the playing surface's count and the
        // distinctness assert failed (run 46610261074: 1248 == 1248).
        // A name past BOTH clip windows pins both lines to their
        // fixed-length truncated forms — the surfaces are compared
        // as CONSTANTS, environment-independent (the determinism
        // pillar's own bar for a witness).
        hub.text(
            root.join("readout-surface-witness-name-fixed-long-past-both-clip-windows")
                .to_str()
                .unwrap(),
        );
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        let extent = MENU_SIZE;
        let layout = Layout::new(extent);
        let mut view = HubView::default();
        view.build(layout, &hub);
        let editor_surface = view.vertices.len();

        hub.apply(Action::Play);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // The playing frame advances (the readout is live).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("play left the project screen");
            };
            let play = state.play.as_mut().unwrap();
            for _ in 0..5 {
                play.frame(Duration::from_millis(16), play_forward());
            }
        }
        view.build(layout, &hub);
        let playing_surface = view.vertices.len();
        assert_ne!(
            playing_surface, editor_surface,
            "the play readout replaces the editor panels on the surface"
        );

        hub.apply(Action::Pause);
        view.build(layout, &hub);
        let paused_surface = view.vertices.len();
        assert_ne!(
            paused_surface, playing_surface,
            "the PAUSED phase and the Resume label change the surface"
        );

        hub.apply(Action::Stop);
        view.build(layout, &hub);
        assert_eq!(
            view.vertices.len(),
            editor_surface,
            "the stop returns the editor's surface exactly"
        );
        hub.apply(Action::Close);
        fs::remove_dir_all(root).unwrap();
    }

    /// M4 WITNESS (the playing frame's submission): the camera is
    /// the PRESENTED pose's own product (the E9 interpolated read —
    /// computed independently here through the same Stage-2 helpers,
    /// never re-derived differently in two places), the eye is the
    /// presented camera position, the layers carry the composed
    /// world and the HUD, and the scene half is EXACTLY the editor
    /// frame's dry lit room (the same attached scene renders under
    /// play as under editing — the authored room's own bytes).
    #[test]
    fn the_play_submission_presents_the_interpolated_camera_over_the_authored_room() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("submission").to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.apply(Action::Play);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // Settle the spawn and pre-walk one moving tick, then read
        // the submission MID-FRACTION (three quarters into the tick
        // window, no tick due — the interpolated pose differs from
        // the authoritative one).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("play left the project screen");
            };
            let play = state.play.as_mut().unwrap();
            let period = Duration::from_nanos(16_666_666);
            for _ in 0..10 {
                play.frame(period, engine_core::MoveIntent::default());
            }
            play.frame(period, play_forward());
            play.frame(
                Duration::from_nanos(3 * 16_666_666 / 4),
                engine_core::MoveIntent::default(),
            );
        }
        let world;
        let submission = {
            let Screen::Project(state) = &hub.screen else {
                panic!("play left the project screen");
            };
            let play = state.play.as_ref().unwrap();
            let aspect = MENU_SIZE.0 as f32 / MENU_SIZE.1 as f32;
            world = viewport::crate_world_vertices(state.edit.translation());
            play_submission(aspect, MENU_SIZE, &world, &[], play)
        };

        // The camera: the presented pose's own product.
        let Screen::Project(state) = &hub.screen else {
            panic!("the submission check left the project screen");
        };
        let play = state.play.as_ref().unwrap();
        let pose = play.camera_pose();
        let authoritative = play.readout().player;
        assert!(
            pose.position[2] > authoritative.position[2],
            "mid-fraction the presented camera lags the authoritative \
             pose by the interpolation window ({} vs {})",
            pose.position[2],
            authoritative.position[2]
        );
        let view = crate::math::camera_view(pose.position, pose.yaw, pose.pitch, pose.roll);
        let projection = crate::math::perspective(
            FRAC_PI_3,
            MENU_SIZE.0 as f32 / MENU_SIZE.1 as f32,
            0.1,
            200.0,
        );
        assert_eq!(
            submission.camera.view_proj,
            crate::math::mul(&projection, &view),
            "the camera is the presented pose's own product"
        );
        assert_eq!(submission.camera.eye, pose.position);
        assert_eq!(submission.output.window_size, MENU_SIZE);

        // The scene half: EXACTLY the editor frame's dry lit room
        // (field-for-field — the same day-preset light, the same
        // off passes; `SceneFrame` carries non-PartialEq layers).
        let editor = viewport::project_submission(
            MENU_SIZE.0 as f32 / MENU_SIZE.1 as f32,
            MENU_SIZE,
            &[],
            &[],
        );
        let scene = submission
            .scene
            .as_ref()
            .expect("the play frame declares the room");
        let editor_scene = editor
            .scene
            .as_ref()
            .expect("the editor frame declares the room");
        assert_eq!(scene.light, editor_scene.light, "the same day-preset light");
        assert!(scene.shadows.is_none() && editor_scene.shadows.is_none());
        assert!(scene.population.is_none() && editor_scene.population.is_none());
        assert!(scene.population_snapshot.is_none() && editor_scene.population_snapshot.is_none());
        assert!(scene.sky.is_none() && editor_scene.sky.is_none());
        assert!(!scene.post && !editor_scene.post);
        assert!(scene.wet.is_none() && editor_scene.wet.is_none());
        assert_eq!(scene.light, viewport::editor_light());
        assert!(
            !submission.layers.world.is_empty(),
            "the crate rides the world layer"
        );
        assert!(submission.layers.hud.is_empty(), "the passed HUD rides");
        hub.apply(Action::Stop);
        hub.apply(Action::Close);
        fs::remove_dir_all(root).unwrap();
    }

    /// M4 WITNESS (the exit demonstration's undo legs — the
    /// journal-as-undo adapter, the M4M5 chain directive §1b,
    /// OWNER-RATIFIED): the m3e authoring session, ONE undo, save,
    /// quit, and reopen. The undo is the JOURNALED INVERSE — the
    /// op's before-value commits as a new authored-scene revision
    /// through the same append path [`Project::move_object`]
    /// drives — so the journal holds the transition the restart
    /// recovers the history from: the in-memory op-stack still
    /// dies at the close (the m3e contract, asserted by the m3e
    /// exit demonstration), but the reopened project OFFERS the
    /// history again — a further undo restores the PRE-EDIT value
    /// (the born pose) through a second journaled inverse, redo
    /// re-applies it, and the recovered depth is exactly the
    /// journaled transitions (one pair here; the next undo
    /// refuses). The byte-identity bar: the undo-mediated session's
    /// head scene revision is byte-identical to the `--app move`
    /// scaffold's at the same final translation. RED at base:
    /// before the adapter, the history died with the close — the
    /// reopened undo refused (m3e's own module doc said so).
    #[test]
    fn the_m4_undo_history_survives_the_restart() {
        let root = scratch_root();
        fs::create_dir(root.join("edited")).unwrap();
        fs::create_dir(root.join("scaffold")).unwrap();
        let edited_dir = root.join("edited/project");
        let scaffold_dir = root.join("scaffold/project");

        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(edited_dir.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // The m3e authoring session: drag the crate (edit 1), then
        // change the transform numerically (edit 2) through the
        // loop's own pointer and commit decisions.
        let dragged = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            let dragged = drag_the_crate_stepwise(state);
            assert_eq!(state.ops.depth(), 1, "the drag minted its one op");
            dragged
        };
        {
            let layout = Layout::new(MENU_SIZE);
            let row = layout.outliner_row_at(MENU_SIZE, [100.0, 266.0]);
            assert_eq!(row, Some(0), "the row's hit rect selects slot 0");
            match hub.project_press(None, row) {
                ProjectPress::Hud => {}
                other => panic!("a row click is a HUD press, not {other:?}"),
            }
            let field = layout.inspector_field_at(MENU_SIZE, [650.0, 265.0]);
            assert_eq!(field, Some(0), "the X field's hit rect selects axis 0");
            match hub.project_press(field, None) {
                ProjectPress::BeginEntry => {}
                other => panic!("a field press begins the entry, not {other:?}"),
            }
            hub.text("2.5");
            hub.commit_inspector_entry();
            let Screen::Project(state) = &hub.screen else {
                panic!("the commit left the project screen");
            };
            assert_eq!(state.ops.depth(), 2, "the numeric edit committed an op");
        }

        // UNDO — the journaled inverse: the op's before-value (the
        // drag's result) commits as a new authored-scene revision,
        // so the durable scene holds it BEFORE any save gesture.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("undo left the project screen");
            };
            assert!(state.undo());
            assert_eq!(
                state.edit.translation(),
                dragged,
                "undo restores the numeric edit's before"
            );
            assert_eq!(
                state.project.object().translation,
                dragged,
                "the inverse transaction committed the before-value durably"
            );
            assert!(
                state.edit.dirty(),
                "the dirty flag tracks the SAVE gesture — the journaled \
                 inverse made the state durable, the gesture has not happened"
            );
        }

        // SAVE: the working translation is already durable (the
        // inverse committed it); the gesture writes nothing new and
        // clears the flag.
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("save left the project screen");
            };
            assert!(!state.edit.dirty());
            assert_eq!(state.project.object().translation, dragged);
            assert_eq!(
                state.ops.depth(),
                1,
                "the in-session stack keeps the surviving edit (the undo \
                 popped the numeric one onto its redo branch)"
            );
        }
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // The scaffold twin at the SAME final translation — the
        // byte-identity bar: the undo-mediated session's head scene
        // revision (the inverse's append) is byte-identical to the
        // direct scaffold's save.
        let mut scaffold = Project::create(&scaffold_dir).unwrap();
        scaffold.move_object(1, dragged).unwrap();
        scaffold.close().unwrap();
        let edited = scene_revision(&edited_dir);
        let twin = scene_revision(&scaffold_dir);
        assert_eq!(edited.0, twin.0, "the save lands at the same campaign tick");
        assert_eq!(edited.1, twin.1, "the content hash is identical");
        assert_eq!(
            edited.2, twin.2,
            "the undo-mediated session and the --app move scaffold write \
             byte-identical scene content"
        );

        // REOPEN: the translation recovers exactly; the in-memory
        // stack is born empty (the m3e contract); the history is
        // OFFERABLE again — recovered from the journal's chain
        // [born, dragged]: one before/after pair.
        let mut relaunched = test_hub(&root);
        relaunched.apply(Action::Choose(ProjectChoice::Open));
        relaunched.text(edited_dir.to_str().unwrap());
        relaunched.apply(Action::Confirm);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        {
            let Screen::Project(state) = &mut relaunched.screen else {
                panic!("open did not recover a project");
            };
            assert_eq!(state.project.object().translation, dragged);
            assert_eq!(state.edit.translation(), dragged);
            assert!(!state.edit.dirty(), "reopen starts clean");
            assert_eq!(
                state.ops.depth(),
                0,
                "the in-memory op-stack dies at the close (the m3e contract)"
            );
            // The further undo — the survival: it restores the
            // PRE-EDIT (born) value through a second journaled
            // inverse.
            assert!(
                state.undo(),
                "the undo history survived the restart — the journal's \
                 transition is offerable again"
            );
            assert_eq!(
                state.edit.translation(),
                [0.0; 3],
                "the further undo restores the pre-edit value"
            );
            assert_eq!(state.project.object().translation, [0.0; 3]);
            assert!(
                state.edit.dirty(),
                "the second inverse made the born pose durable; the save \
                 gesture has not happened"
            );
            // The recovered depth was exactly the journaled
            // transitions — one pair: the next undo refuses.
            assert!(
                !state.undo(),
                "nothing beyond the journaled transition is offerable"
            );
            // REDO re-applies it — the forward transaction.
            assert!(state.redo());
            assert_eq!(state.edit.translation(), dragged);
            assert_eq!(state.project.object().translation, dragged);
        }
        relaunched.apply(Action::Close);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        fs::remove_dir_all(root).unwrap();
    }

    /// M4 WITNESS (the exit demonstration's own undo legs,
    /// EDITOR-ROADMAP M4's line): undo twice, redo twice, save,
    /// quit, reopen — the undo history SURVIVES the restart. The
    /// in-session legs are the m3e exit demonstration's own (its
    /// witness asserts them — the second undo returns the working
    /// translation to the saved one so the dirty flag honestly
    /// clears, the redos re-apply, the save's bytes byte-identical
    /// to the scaffold twin); each undo/redo is a journaled
    /// inverse/forward transaction, so the restart's chain holds
    /// every transition — the two edits plus the four undo/redo
    /// appends — and the reopened project walks the recovered
    /// history: two undos restore the PRE-EDIT (born) pose, two
    /// redos re-apply the authored one. RED at base: the reopened
    /// undo refused.
    #[test]
    fn the_m4_exit_demonstration_undo_redo_save_quit_and_reopen() {
        let root = scratch_root();
        fs::create_dir(root.join("edited")).unwrap();
        let edited_dir = root.join("edited/project");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(edited_dir.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // The m3e authoring session: drag, then the numeric edit.
        let (dragged, numeric) = {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            let dragged = drag_the_crate_stepwise(state);
            (dragged, [2.5, dragged[1], dragged[2]])
        };
        let layout = Layout::new(MENU_SIZE);
        let row = layout.outliner_row_at(MENU_SIZE, [100.0, 266.0]);
        match hub.project_press(None, row) {
            ProjectPress::Hud => {}
            other => panic!("a row click is a HUD press, not {other:?}"),
        }
        let field = layout.inspector_field_at(MENU_SIZE, [650.0, 265.0]);
        match hub.project_press(field, None) {
            ProjectPress::BeginEntry => {}
            other => panic!("a field press begins the entry, not {other:?}"),
        }
        hub.text("2.5");
        hub.commit_inspector_entry();
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the commit left the project screen");
            };
            assert_eq!(state.edit.translation(), numeric);
        }

        // UNDO TWICE, REDO TWICE — each a journaled transaction.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("undo left the project screen");
            };
            assert!(state.undo());
            assert_eq!(state.edit.translation(), dragged);
            assert!(state.undo());
            assert_eq!(
                state.edit.translation(),
                [0.0; 3],
                "the second undo returns the working translation to the \
                 saved one — the dirty flag honestly clears"
            );
            assert!(!state.edit.dirty());
            assert!(state.redo());
            assert_eq!(state.edit.translation(), dragged);
            assert!(state.redo());
            assert_eq!(state.edit.translation(), numeric);
        }

        // SAVE, QUIT.
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // REOPEN — the history survived: the recovered walk restores
        // the pre-edit pose in two undos and re-applies the authored
        // one in two redos.
        let mut relaunched = test_hub(&root);
        relaunched.apply(Action::Choose(ProjectChoice::Open));
        relaunched.text(edited_dir.to_str().unwrap());
        relaunched.apply(Action::Confirm);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        {
            let Screen::Project(state) = &mut relaunched.screen else {
                panic!("open did not recover a project");
            };
            assert_eq!(state.project.object().translation, numeric);
            assert_eq!(
                state.ops.depth(),
                0,
                "the in-memory stack died at the close"
            );
            assert!(state.undo(), "the undo history survived the restart");
            assert_eq!(state.edit.translation(), dragged);
            assert!(state.undo(), "the recovered walk reaches the pre-edit pose");
            assert_eq!(
                state.edit.translation(),
                [0.0; 3],
                "two undos restore the born pose — the pre-edit value"
            );
            assert!(state.redo());
            assert_eq!(state.edit.translation(), dragged);
            assert!(state.redo());
            assert_eq!(
                state.edit.translation(),
                numeric,
                "two redos re-apply the authored pose"
            );
        }
        relaunched.apply(Action::Close);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        fs::remove_dir_all(root).unwrap();
    }

    /// M4 WITNESS (the survival's honest boundary — NO second
    /// journal, the owner's §1b constraint): the history survives
    /// ONLY through transitions the journal actually stored. An
    /// edit whose undo never journaled — the working translation
    /// returned to the durable one, so the inverse commits nothing
    /// — leaves the chain at the born revision: the reopened
    /// project offers NO history. GREEN at base too (the boundary's
    /// other side, recorded as such, never faked red): it pins that
    /// the adapter recovers the JOURNAL's transitions, never a
    /// persisted op-stack.
    #[test]
    fn an_unjournaled_undo_leaves_no_history_to_survive() {
        let root = scratch_root();
        fs::create_dir(root.join("edited")).unwrap();
        fs::create_dir(root.join("scaffold")).unwrap();
        let edited_dir = root.join("edited/project");
        let scaffold_dir = root.join("scaffold/project");

        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(edited_dir.to_str().unwrap());
        hub.apply(Action::Confirm);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // One edit, never saved: the journal holds only the born
        // revision.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("new did not open a project");
            };
            drag_the_crate_stepwise(state);
            assert!(state.edit.dirty());
            // The undo returns the working translation to the
            // durable one — the inverse commits NOTHING (the append
            // path refuses the no-op transition).
            assert!(state.undo());
            assert_eq!(state.edit.translation(), [0.0; 3]);
            assert!(!state.edit.dirty());
        }
        hub.apply(Action::Save);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.apply(Action::Close);
        assert!(hub.error.is_none(), "{:?}", hub.error);

        // The chain never grew: the edited project's head scene
        // revision is byte-identical to a fresh scaffold's born one.
        let scaffold = Project::create(&scaffold_dir).unwrap();
        scaffold.close().unwrap();
        assert_eq!(
            scene_revision(&edited_dir),
            scene_revision(&scaffold_dir),
            "the unjournaled undo appended nothing — the born revision \
             is still the head"
        );

        // REOPEN: no transition was ever journaled, so no history
        // is offerable.
        let mut relaunched = test_hub(&root);
        relaunched.apply(Action::Choose(ProjectChoice::Open));
        relaunched.text(edited_dir.to_str().unwrap());
        relaunched.apply(Action::Confirm);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        {
            let Screen::Project(state) = &mut relaunched.screen else {
                panic!("open did not recover a project");
            };
            assert_eq!(state.project.object().translation, [0.0; 3]);
            assert_eq!(state.ops.depth(), 0);
            assert!(
                !state.undo(),
                "an edit whose inverse never journaled leaves no history \
                 to survive"
            );
            assert_eq!(state.edit.translation(), [0.0; 3]);
        }
        relaunched.apply(Action::Close);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        fs::remove_dir_all(root).unwrap();
    }
}
