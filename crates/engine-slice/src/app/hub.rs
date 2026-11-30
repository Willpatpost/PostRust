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
use super::edit::{self, EditMachine};
use super::preferences::{Preferences, PreferencesStore};
use super::viewport;
use view::{HubView, Layout, MENU_SIZE};

const FRAME_RATE: u32 = 60;
const RECENT_PAGE_SIZE: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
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

#[derive(Clone, Copy, PartialEq, Eq)]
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
/// interactive edit machine (created together at open — the
/// machine's working translation starts at the durable one, so a
/// reopened project starts clean).
struct ProjectScreen {
    project: Project,
    edit: EditMachine,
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
                // project starts clean — the M2 contract).
                let edit = EditMachine::new(project.object().translation);
                self.screen = Screen::Project(Box::new(ProjectScreen { project, edit }));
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
        if let Some(field) = self.screen.text_field() {
            self.error = field.insert(text).err().map(str::to_owned);
        }
    }

    fn key(&mut self, key: Keycode, shortcut: bool, repeat: bool, app: &ShellApp) {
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
            self.apply(action);
            return;
        }
        let Some(field) = self.screen.text_field() else {
            return;
        };
        match (key, shortcut) {
            (Keycode::A, true) => field.select_all = true,
            (Keycode::V, true) if !repeat => {
                let clipboard = app.window().subsystem().clipboard();
                match clipboard.clipboard_text() {
                    Ok(text) => self.text(clipboard_path(&text)),
                    Err(error) => self.error = Some(format!("Clipboard unavailable. {error}")),
                }
            }
            (Keycode::Backspace | Keycode::Delete, _) => {
                field.delete(key == Keycode::Backspace);
                self.error = None;
            }
            (Keycode::Left | Keycode::Right | Keycode::Home | Keycode::End, _) => {
                field.move_caret(key)
            }
            _ => {}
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
    // translation rides the frame's world layer instead). §3.1: the
    // resident unlit static range (upload-once, device-local,
    // retained through swapchain/pipeline replacement) — the frame
    // submits layers-only.
    let mut room: Option<engine_renderer::RegionStaticsHandle> = None;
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
        for event in events.drain(..) {
            match event {
                HubInput::Key {
                    key,
                    shortcut,
                    repeat,
                } => hub.key(key, shortcut, repeat, app),
                HubInput::Text(text) => hub.text(&text),
                HubInput::FocusLost => hub.pressed = None,
                HubInput::Pointer { down, position } => {
                    let button = layout.button_at(hub, logical, position);
                    if down {
                        hub.pressed = button;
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
            let has_text_field = matches!(hub.screen, Screen::Path { .. } | Screen::Settings(_));
            match (has_text_field, text_input.is_active(app.window())) {
                (true, false) => text_input.start(app.window()),
                (false, true) => text_input.stop(app.window()),
                _ => {}
            }
        }
        if hub.quit {
            break;
        }
        // M2 stage C: on the project screen the viewport owns
        // keyboard/text focus — re-asserted idempotently each frame
        // (a focus loss cleared it; the re-assert's one-frame
        // latency is the fresh-input rule's own cadence). Leaving
        // the project screen releases ownership, abandoning any
        // in-flight drag with exactly one cancel edge.
        let project_screen = matches!(hub.screen, Screen::Project(_));
        if project_screen {
            if snapshot.focus_owner != Some(edit::VIEWPORT) {
                app.set_focus_owner(Some(edit::VIEWPORT));
            }
        } else if snapshot.focus_owner == Some(edit::VIEWPORT) {
            app.set_focus_owner(None);
        }
        // The edit machine steps even on minimized frames: the
        // cancel edge is per-poll and must never be missed (a
        // minimized window cancels the drag through the same edge).
        let mut translation_moved = false;
        if project_screen && let Screen::Project(state) = &mut hub.screen {
            let outcome = state.edit.frame(&snapshot, extent, logical);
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
                    .attach_region_statics(viewport::room_statics())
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
