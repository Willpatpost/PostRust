//! Desktop front door for one bound campaign at a time.

mod view;

use std::path::Path;
use std::time::{Duration, Instant};

use engine_renderer::{
    DemoScenePreference, DynamicLayers, FrameCamera, FrameSubmission, OutputTarget, RenderConfig,
    Renderer,
};
use engine_shell::{
    DriverPreference, Event, InputSnapshot, KeyModifiers, Keycode, MouseButton, ShellApp,
    ShellConfig, WindowEvent, pace_until,
};

use super::Project;
use view::{HubView, Layout, MENU_SIZE};

const FRAME_RATE: u32 = 60;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Choose(ProjectChoice),
    Confirm,
    Back,
    Close,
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
    Project(Box<Project>),
}

struct Hub {
    screen: Screen,
    error: Option<String>,
    pressed: Option<Action>,
    quit: bool,
}

impl Hub {
    fn new() -> Self {
        Self {
            screen: Screen::Home,
            error: None,
            pressed: None,
            quit: false,
        }
    }

    fn apply(&mut self, action: Action) {
        self.pressed = None;
        match (&self.screen, action) {
            (Screen::Home, Action::Choose(choice)) => {
                self.error = None;
                self.screen = Screen::Path {
                    choice,
                    field: PathField::default(),
                };
            }
            (Screen::Path { .. }, Action::Confirm) => self.confirm_path(),
            (Screen::Path { .. }, Action::Back) => {
                self.error = None;
                self.screen = Screen::Home;
            }
            (Screen::Project(_), Action::Close) => self.error = self.close_project().err(),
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
            ProjectChoice::New => Project::create(path),
            ProjectChoice::Open => Project::open(path),
        };
        match result {
            Ok(project) => {
                self.error = None;
                self.screen = Screen::Project(Box::new(project));
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn close_project(&mut self) -> Result<(), String> {
        if let Screen::Project(project) = std::mem::replace(&mut self.screen, Screen::Home) {
            project
                .close()
                .map_err(|error| format!("Close project failed. {error}"))?;
        }
        Ok(())
    }

    fn text(&mut self, text: &str) {
        if let Screen::Path { field, .. } = &mut self.screen {
            self.error = field.insert(text).err().map(str::to_owned);
        }
    }

    fn key(&mut self, key: Keycode, shortcut: bool, repeat: bool, app: &ShellApp) {
        if !repeat
            && let Some(action) = self
                .screen
                .buttons()
                .iter()
                .find(|button| {
                    button.key == key || button.key == Keycode::Return && key == Keycode::KpEnter
                })
                .map(|button| button.action)
        {
            self.apply(action);
            return;
        }
        let Screen::Path { field, .. } = &mut self.screen else {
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
    let mut hub = Hub::new();
    let result = run_window(&mut app, &mut renderer, &mut hub);
    let close = hub.close_project();
    result.and(close)
}

fn run_window(app: &mut ShellApp, renderer: &mut Renderer, hub: &mut Hub) -> Result<(), String> {
    let mut snapshot = InputSnapshot::default();
    let mut events = Vec::new();
    let mut view = HubView::default();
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
                    let button = layout.button_at(&hub.screen, logical, position);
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
            match (&hub.screen, text_input.is_active(app.window())) {
                (Screen::Path { .. }, false) => text_input.start(app.window()),
                (Screen::Home | Screen::Project(_), true) => text_input.stop(app.window()),
                _ => {}
            }
        }
        if hub.quit {
            break;
        }
        if snapshot.window_minimized || extent.0 == 0 || extent.1 == 0 {
            // Preserve pending visual updates through any number of minimized polls.
            if redraw {
                view.extent = (0, 0);
            }
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        if redraw {
            view.build(layout, hub);
        }
        let frame = renderer
            .submit_frame(FrameSubmission {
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
            })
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
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn hub_keeps_a_refused_path_editable_and_reopens_after_close() {
        let root = std::env::temp_dir().join(format!(
            "postrust-hub-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let project = root.join("Café Project");
        let mut hub = Hub::new();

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
        assert_eq!(active.name, "Café Project");
        let mut competing = Hub::new();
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

        let mut relaunched = Hub::new();
        relaunched.apply(Action::Choose(ProjectChoice::Open));
        relaunched.text(project.to_str().unwrap());
        relaunched.apply(Action::Confirm);
        assert!(relaunched.error.is_none(), "{:?}", relaunched.error);
        let Screen::Project(active) = &relaunched.screen else {
            panic!("open did not recover a project");
        };
        assert_eq!(active.object().id, 1);
        assert_eq!(active.object().translation, [0.0; 3]);
        relaunched.apply(Action::Close);
        assert!(matches!(relaunched.screen, Screen::Home) && relaunched.error.is_none());
        fs::remove_dir_all(root).unwrap();
    }
}
