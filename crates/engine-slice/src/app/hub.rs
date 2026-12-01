//! Desktop front door for one bound campaign at a time.

mod view;

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use engine_renderer::scene::SceneVertex;
use engine_renderer::{
    DemoScenePreference, DynamicLayers, FrameCamera, FrameSubmission, OutputTarget, RenderConfig,
    Renderer,
};
use engine_shell::{
    DriverPreference, Event, InputSnapshot, KeyModifiers, Keycode, MouseButton, ShellApp,
    ShellConfig, WindowEvent, pace_until,
};

use super::Project;
use super::edit::{self, EditMachine, EditOutcome};
use super::inspector::{self, AXIS_NAMES, Inspector};
use super::ops::{OpStack, SceneField, SceneOp};
use super::outliner::Outliner;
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
/// interactive edit machine, the M3 undo op-stack, the outliner's
/// shared selection, and the inspector's numeric entry — created
/// together at open (the machine's working translation starts at
/// the durable one and the op history starts EMPTY, so a reopened
/// project starts clean with NO undo history: it does not survive
/// restart at M3, the owner's ruling).
struct ProjectScreen {
    project: Project,
    edit: EditMachine,
    ops: OpStack,
    outliner: Outliner,
    inspector: Inspector,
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

    /// One undo step: pops the newest op and restores its
    /// before-value through the machine's restore seam. Refused —
    /// the op retained — while a drag is in flight (the interaction
    /// in progress owns the working translation) or when the
    /// history is empty.
    fn undo(&mut self) -> bool {
        if self.edit.drag_in_flight() || !self.ops.can_undo() {
            return false;
        }
        let Some(op) = self.ops.undo() else {
            return false;
        };
        match op.field {
            SceneField::Translation => self.edit.restore(op.before),
        }
        true
    }

    /// One redo step: pops the newest redo op and re-applies its
    /// after-value. Refused while a drag is in flight or when the
    /// branch is empty (a new edit cleared it).
    fn redo(&mut self) -> bool {
        if self.edit.drag_in_flight() || !self.ops.can_redo() {
            return false;
        }
        let Some(op) = self.ops.redo() else {
            return false;
        };
        match op.field {
            SceneField::Translation => self.edit.restore(op.after),
        }
        true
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
                // (undo does not survive restart — the owner's
                // ruling; the journal form is M4's), the outliner
                // selecting nothing, no numeric entry in flight.
                let edit = EditMachine::new(project.object().translation);
                self.screen = Screen::Project(Box::new(ProjectScreen {
                    project,
                    edit,
                    ops: OpStack::new(),
                    outliner: Outliner::new(),
                    inspector: Inspector::new(),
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
        // keyless gesture.
        if shortcut && matches!(self.screen, Screen::Project(_)) {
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
                if let Screen::Project(state) = &mut self.screen {
                    state.undo();
                }
            }
            KeyRoute::Redo => {
                if let Screen::Project(state) = &mut self.screen {
                    state.redo();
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
    let mut crate_vertices = Vec::<SceneVertex>::new();
    let text_input = app.window().subsystem().text_input();
    let window = app.window_id();
    let frame_interval = Duration::from_secs_f64(1.0 / f64::from(FRAME_RATE));
    while !hub.quit {
        let target = Instant::now() + frame_interval;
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
                    if let Screen::Project(state) = &mut hub.screen {
                        state.inspector.end();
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
        if project_screen && let Screen::Project(state) = &mut hub.screen {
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
        if redraw || translation_moved {
            view.build(layout, hub);
            // The crate re-emits at the edit machine's WORKING
            // translation (m2a's per-frame authoring rule): a drag
            // moves it live, a cancel restores it, a save keeps it.
            // Rebuilds ride redraw OR a moved translation — a drag
            // frame can carry no hub-mapped event at all (motion
            // is pointer-position state, not a HubInput).
            crate_vertices = if let Screen::Project(state) = &hub.screen {
                viewport::crate_world_vertices(state.edit.translation())
            } else {
                Vec::new()
            };
        }
        let submission = if project_screen {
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

#[cfg(test)]
mod tests {
    use super::*;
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
    /// reopen recovers the exact translation with NO undo history
    /// (it does not survive restart — the owner's M3 ruling); and
    /// the save bytes the undo/redo-mediated session writes are
    /// byte-identical to the `--app move` scaffold's at the same
    /// final translation (the op-stack leaves no trace in the
    /// bytes).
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
        // undo history does NOT survive the restart (born empty;
        // project-level undo is not advertised at M3).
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
}
