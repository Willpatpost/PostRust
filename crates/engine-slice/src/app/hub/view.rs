//! Hub layout and its matching pointer hit areas.

use std::path::Path;

use engine_renderer::overlay::{AtlasText, OverlayVertex, push_rect_px};
use engine_shell::Keycode;

use super::{Action, Hub, PathField, ProjectChoice, RECENT_PAGE_SIZE, Screen};

pub(super) const MENU_SIZE: (u32, u32) = (780, 460);
const PAPER: [f32; 4] = [0.94, 0.96, 0.99, 1.0];
const MUTED: [f32; 4] = [0.66, 0.73, 0.82, 1.0];
const ACCENT: [f32; 4] = [0.40, 0.90, 0.77, 1.0];
const ERROR: [f32; 4] = [1.0, 0.73, 0.70, 1.0];
const BACKGROUND: [f32; 4] = [0.06, 0.086, 0.14, 1.0];
const BUTTON: [f32; 4] = [0.13, 0.18, 0.26, 1.0];
const PRESSED: [f32; 4] = [0.24, 0.33, 0.43, 1.0];
const FIELD: [f32; 4] = [0.09, 0.13, 0.20, 1.0];
const GLYPH_ADVANCE: f32 = 9.0;
const PATH_RECT: [f32; 4] = [38.0, 191.0, 704.0, 46.0];

pub(super) struct Button {
    pub(super) action: Action,
    pub(super) key: Keycode,
    label: &'static str,
    shortcut: &'static str,
    rect: [f32; 4],
}

const HOME_BUTTONS: &[Button] = &[
    Button {
        action: Action::Choose(ProjectChoice::New),
        key: Keycode::N,
        label: "New Project",
        shortcut: "N",
        rect: [38.0, 168.0, 344.0, 54.0],
    },
    Button {
        action: Action::Choose(ProjectChoice::Open),
        key: Keycode::O,
        label: "Open Project",
        shortcut: "O",
        rect: [398.0, 168.0, 344.0, 54.0],
    },
    Button {
        action: Action::ShowRecent,
        key: Keycode::R,
        label: "Recent Projects",
        shortcut: "R",
        rect: [38.0, 238.0, 266.0, 46.0],
    },
    Button {
        action: Action::ShowSettings,
        key: Keycode::S,
        label: "Settings",
        shortcut: "S",
        rect: [320.0, 238.0, 203.0, 46.0],
    },
    Button {
        action: Action::ShowGuides,
        key: Keycode::G,
        label: "Guides",
        shortcut: "G",
        rect: [539.0, 238.0, 203.0, 46.0],
    },
    Button {
        action: Action::Quit,
        key: Keycode::Q,
        label: "Quit",
        shortcut: "Q",
        rect: [38.0, 320.0, 134.0, 44.0],
    },
];
const BACK: Button = Button {
    action: Action::Back,
    key: Keycode::Escape,
    label: "Back",
    shortcut: "Esc",
    rect: [234.0, 282.0, 140.0, 44.0],
};
const NEW_BUTTONS: &[Button] = &[
    Button {
        action: Action::Confirm,
        key: Keycode::Return,
        label: "Create",
        shortcut: "Enter",
        rect: [38.0, 282.0, 182.0, 44.0],
    },
    BACK,
];
const OPEN_BUTTONS: &[Button] = &[
    Button {
        action: Action::Confirm,
        key: Keycode::Return,
        label: "Open",
        shortcut: "Enter",
        rect: [38.0, 282.0, 182.0, 44.0],
    },
    BACK,
];
const SETTINGS_BUTTONS: &[Button] = &[
    Button {
        action: Action::Confirm,
        key: Keycode::Return,
        label: "Save",
        shortcut: "Enter",
        rect: [38.0, 282.0, 182.0, 44.0],
    },
    Button {
        action: Action::ResetProjectDirectory,
        key: Keycode::F2,
        label: "Reset",
        shortcut: "F2",
        rect: [234.0, 282.0, 140.0, 44.0],
    },
    Button {
        rect: [388.0, 282.0, 140.0, 44.0],
        ..BACK
    },
];
const GUIDE_BUTTONS: &[Button] = &[Button {
    rect: [38.0, 323.0, 140.0, 44.0],
    ..BACK
}];
const RECENT_BUTTONS: &[Button] = &[
    Button {
        rect: [38.0, 334.0, 140.0, 38.0],
        ..BACK
    },
    Button {
        action: Action::PreviousRecentPage,
        key: Keycode::PageUp,
        label: "Previous",
        shortcut: "PgUp",
        rect: [381.0, 334.0, 180.0, 38.0],
    },
    Button {
        action: Action::NextRecentPage,
        key: Keycode::PageDown,
        label: "Next",
        shortcut: "PgDn",
        rect: [577.0, 334.0, 165.0, 38.0],
    },
];
static RECENT_ROWS: [[Button; 2]; RECENT_PAGE_SIZE] = [
    recent_row(0, 133.0, (Keycode::_1, "1"), (Keycode::F1, "F1")),
    recent_row(1, 182.0, (Keycode::_2, "2"), (Keycode::F2, "F2")),
    recent_row(2, 231.0, (Keycode::_3, "3"), (Keycode::F3, "F3")),
    recent_row(3, 280.0, (Keycode::_4, "4"), (Keycode::F4, "F4")),
];

const fn recent_row(
    slot: usize,
    top: f32,
    (open, open_shortcut): (Keycode, &'static str),
    (remove, remove_shortcut): (Keycode, &'static str),
) -> [Button; 2] {
    [
        Button {
            action: Action::OpenRecent(slot),
            key: open,
            label: "Open",
            shortcut: open_shortcut,
            rect: [38.0, top, 552.0, 41.0],
        },
        Button {
            action: Action::RemoveRecent(slot),
            key: remove,
            label: "Remove",
            shortcut: remove_shortcut,
            rect: [604.0, top, 138.0, 41.0],
        },
    ]
}

const PROJECT_BUTTONS: &[Button] = &[
    Button {
        action: Action::Save,
        key: Keycode::S,
        label: "Save",
        shortcut: "S",
        rect: [38.0, 282.0, 182.0, 44.0],
    },
    Button {
        action: Action::Close,
        key: Keycode::C,
        label: "Close Project",
        shortcut: "C",
        rect: [234.0, 282.0, 234.0, 44.0],
    },
    Button {
        action: Action::Quit,
        key: Keycode::Q,
        label: "Quit",
        shortcut: "Q",
        rect: [486.0, 282.0, 134.0, 44.0],
    },
];

impl Screen {
    fn buttons(&self) -> &'static [Button] {
        match self {
            Self::Home => HOME_BUTTONS,
            Self::Path {
                choice: ProjectChoice::New,
                ..
            } => NEW_BUTTONS,
            Self::Path { .. } => OPEN_BUTTONS,
            Self::Recent { .. } => RECENT_BUTTONS,
            Self::Settings(_) => SETTINGS_BUTTONS,
            Self::Guides => GUIDE_BUTTONS,
            Self::Project(_) => PROJECT_BUTTONS,
        }
    }
}

impl Hub {
    pub(super) fn buttons(&self) -> impl Iterator<Item = &'static Button> {
        self.screen
            .buttons()
            .iter()
            .chain(RECENT_ROWS[..self.visible_recents().len()].iter().flatten())
            .filter(|button| match (button.action, &self.screen) {
                (Action::PreviousRecentPage, Screen::Recent { page }) => *page > 0,
                (Action::NextRecentPage, Screen::Recent { page }) => {
                    *page < self.recent_last_page()
                }
                _ => true,
            })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Layout {
    extent: (u32, u32),
    scale: f32,
    origin: [f32; 2],
}

impl Layout {
    pub(super) fn new(extent: (u32, u32)) -> Self {
        let scale =
            (extent.0 as f32 / MENU_SIZE.0 as f32).min(extent.1 as f32 / MENU_SIZE.1 as f32);
        Self {
            extent,
            scale,
            origin: [
                (extent.0 as f32 - MENU_SIZE.0 as f32 * scale) * 0.5,
                (extent.1 as f32 - MENU_SIZE.1 as f32 * scale) * 0.5,
            ],
        }
    }

    fn pixel(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [
            self.origin[0] + x * self.scale,
            self.origin[1] + y * self.scale,
        ]
    }

    pub(super) fn button_at(
        &self,
        hub: &Hub,
        logical: (u32, u32),
        [x, y]: [f32; 2],
    ) -> Option<Action> {
        if self.scale == 0.0 || logical.0 == 0 || logical.1 == 0 {
            return None;
        }
        let x = (x * self.extent.0 as f32 / logical.0 as f32 - self.origin[0]) / self.scale;
        let y = (y * self.extent.1 as f32 / logical.1 as f32 - self.origin[1]) / self.scale;
        hub.buttons().find_map(|button| {
            let [left, top, width, height] = button.rect;
            (x >= left && x < left + width && y >= top && y < top + height).then_some(button.action)
        })
    }
}

#[derive(Default)]
pub(super) struct HubView {
    atlas: AtlasText,
    pub(super) vertices: Vec<OverlayVertex>,
    pub(super) extent: (u32, u32),
}

impl HubView {
    pub(super) fn build(&mut self, layout: Layout, hub: &Hub) {
        self.extent = layout.extent;
        self.vertices.clear();
        let project = matches!(hub.screen, Screen::Project(_));
        if project {
            // The project screen renders the editor room behind the
            // HUD; a translucent band backs the project summary for
            // legibility (the overlay pipeline alpha-blends).
            self.rect(
                layout,
                [0.0, 20.0, MENU_SIZE.0 as f32, 210.0],
                [0.04, 0.055, 0.09, 0.78],
            );
        } else {
            self.rect(
                layout,
                [0.0, 0.0, MENU_SIZE.0 as f32, MENU_SIZE.1 as f32],
                BACKGROUND,
            );
        }
        self.rect(layout, [38.0, 28.0, 28.0, 3.0], ACCENT);
        self.text(layout, [38.0, 48.0], 1.5, "PostRust", ACCENT);
        match &hub.screen {
            Screen::Home => {
                self.text(layout, [38.0, 79.0], 3.0, "Projects", PAPER);
                self.text(
                    layout,
                    [38.0, 127.0],
                    1.25,
                    "Start a project or open a saved one.",
                    MUTED,
                );
            }
            Screen::Path { choice, field } => {
                let directory = hub.preferences.project_directory();
                let (title, prompt) = match choice {
                    ProjectChoice::New if directory.is_some() => {
                        ("New Project", "Enter a folder name or an absolute path.")
                    }
                    ProjectChoice::New => (
                        "New Project",
                        "Enter a new folder inside an existing parent folder.",
                    ),
                    ProjectChoice::Open => (
                        "Open Project",
                        "Enter the folder containing the PostRust project.",
                    ),
                };
                self.text(layout, [38.0, 79.0], 3.0, title, PAPER);
                self.text(layout, [38.0, 127.0], 1.25, prompt, MUTED);
                if *choice == ProjectChoice::New
                    && let Some(directory) = directory
                {
                    let label = format!("Starting folder  {}", path_label(directory, 60));
                    self.text(layout, [38.0, 151.0], 1.0, &label, MUTED);
                }
                self.text(layout, [38.0, 170.0], 1.0, "Project folder", PAPER);
                self.path_field(layout, field);
                self.text(
                    layout,
                    [38.0, 249.0],
                    1.0,
                    "Type a path or paste with Ctrl+V / Cmd+V.",
                    MUTED,
                );
            }
            Screen::Recent { page } => {
                self.text(layout, [38.0, 79.0], 3.0, "Recent Projects", PAPER);
                if hub.recent_last_page() > 0 {
                    let position = format!("Page {} of {}", page + 1, hub.recent_last_page() + 1);
                    self.text(layout, [643.0, 99.0], 1.0, &position, MUTED);
                }
                if hub.visible_recents().is_empty() {
                    self.text(layout, [38.0, 144.0], 1.25, "No recent projects.", MUTED);
                }
            }
            Screen::Settings(field) => {
                self.text(layout, [38.0, 79.0], 3.0, "Settings", PAPER);
                self.text(
                    layout,
                    [38.0, 127.0],
                    1.25,
                    "A relative New Project path starts in this folder.",
                    MUTED,
                );
                let directory = hub
                    .preferences
                    .project_directory()
                    .map_or_else(|| "Working folder".to_owned(), |path| path_label(path, 64));
                self.text(
                    layout,
                    [38.0, 170.0],
                    1.0,
                    &format!("Current  {directory}"),
                    PAPER,
                );
                self.path_field(layout, field);
                self.text(
                    layout,
                    [38.0, 249.0],
                    1.0,
                    "Type or paste an existing folder.",
                    MUTED,
                );
            }
            Screen::Guides => {
                self.text(layout, [38.0, 79.0], 3.0, "Guides", PAPER);
                let guides = [
                    (
                        "Create a project",
                        "Choose New Project and name a new folder.",
                    ),
                    (
                        "Reopen a project",
                        "Use its original folder or select it from Recent Projects.",
                    ),
                    (
                        "Finish a session",
                        "Close Project returns to the hub. Quit closes your project.",
                    ),
                ];
                for (index, (heading, instruction)) in guides.iter().enumerate() {
                    let top = 135.0 + index as f32 * 54.0;
                    self.text(layout, [38.0, top], 1.5, heading, PAPER);
                    self.text(layout, [38.0, top + 24.0], 1.0, instruction, MUTED);
                }
            }
            Screen::Project(state) => {
                self.text(layout, [38.0, 79.0], 2.5, "Project open", PAPER);
                let name = display_text(&state.project.name);
                self.text(layout, [38.0, 127.0], 1.5, &clipped(&name, 51), PAPER);
                let path = display_text(&state.project.root.to_string_lossy());
                self.text(layout, [38.0, 167.0], 1.0, &clipped(&path, 77), MUTED);
                // The summary carries the WORKING translation (the
                // current authored state — live through a drag,
                // kept by a save) and the dirty flag's own color.
                let object = state.project.object();
                let summary = format!(
                    "Object {}  {}  {:?}",
                    object.id,
                    display_text(&object.name),
                    state.edit.translation()
                );
                self.text(
                    layout,
                    [38.0, 209.0],
                    1.25,
                    &clipped(&summary, 61),
                    if state.edit.dirty() { ERROR } else { ACCENT },
                );
                // The dirty indicator: an unsaved committed edit
                // names itself below the band until the save clears
                // it (a cancelled drag never shows).
                if state.edit.dirty() {
                    self.text(
                        layout,
                        [38.0, 240.0],
                        1.0,
                        "Unsaved changes - save with S",
                        ERROR,
                    );
                }
            }
        }
        for button in hub.buttons() {
            self.button(layout, button, hub.pressed == Some(button.action));
        }
        for (slot, path) in hub.visible_recents().iter().enumerate() {
            let top = RECENT_ROWS[slot][0].rect[1];
            self.text(
                layout,
                [120.0, top + 17.0],
                1.0,
                &path_label(path, 48),
                MUTED,
            );
        }
        if let Some(error) = hub.error.as_ref().or(hub.preferences_error.as_ref()) {
            const LINE_LENGTH: usize = 77;
            let error = display_text(error);
            let error = clipped(&error, LINE_LENGTH * 4);
            for (index, line) in error.as_bytes().chunks(LINE_LENGTH).enumerate() {
                let line = std::str::from_utf8(line).expect("display text uses ASCII");
                self.text(
                    layout,
                    [38.0, 382.0 + index as f32 * 15.0],
                    1.0,
                    line,
                    ERROR,
                );
            }
        }
    }

    fn path_field(&mut self, layout: Layout, field: &PathField) {
        self.rect(
            layout,
            PATH_RECT,
            if field.select_all { PRESSED } else { FIELD },
        );
        self.rect(layout, [38.0, 235.0, 704.0, 2.0], ACCENT);
        let before = display_text(&field.value[..field.caret]);
        let after = display_text(&field.value[field.caret..]);
        let start = before.len().saturating_sub(58);
        let prefix = if start > 0 { "..." } else { "" };
        let window = format!("{prefix}{}{after}", &before[start..]);
        let visible = clipped(&window, 75);
        self.text(layout, [50.0, 210.0], 1.0, &visible, PAPER);
        if !field.select_all {
            let caret = 50.0 + GLYPH_ADVANCE * (prefix.len() + before.len() - start) as f32;
            self.rect(layout, [caret, 205.0, 1.0, 19.0], ACCENT);
        }
    }

    fn button(&mut self, layout: Layout, button: &Button, active: bool) {
        let [x, y, width, height] = button.rect;
        self.rect(layout, button.rect, if active { PRESSED } else { BUTTON });
        self.text(
            layout,
            [x + 12.0, y + (height - 12.0) * 0.5],
            1.5,
            button.label,
            PAPER,
        );
        let shortcut_x = x + width - 12.0 - GLYPH_ADVANCE * button.shortcut.len() as f32;
        self.text(
            layout,
            [shortcut_x, y + (height - 8.0) * 0.5],
            1.0,
            button.shortcut,
            ACCENT,
        );
    }

    fn rect(&mut self, layout: Layout, [x, y, width, height]: [f32; 4], color: [f32; 4]) {
        let [x, y] = layout.pixel([x, y]);
        push_rect_px(
            &mut self.vertices,
            self.extent,
            [x, y, width * layout.scale, height * layout.scale],
            color,
        );
    }

    fn text(&mut self, layout: Layout, point: [f32; 2], scale: f32, text: &str, color: [f32; 4]) {
        self.atlas.push_text_px(
            &mut self.vertices,
            self.extent,
            layout.pixel(point),
            scale * layout.scale,
            text,
            color,
        );
    }
}

/// The retained text atlas is ASCII. Show other code points explicitly
/// while the backing input retains the exact UTF-8 text.
fn display_text(text: &str) -> String {
    let mut display = String::with_capacity(text.len());
    for character in text.chars() {
        if character.is_ascii_graphic() || character == ' ' {
            display.push(character);
        } else {
            display.extend(character.escape_unicode());
        }
    }
    display
}

fn path_label(path: &Path, limit: usize) -> String {
    // This is presentation only. Opening and removing recents uses the
    // original PathBuf, including native units the atlas cannot show.
    let display = display_text(&path.to_string_lossy());
    if display.len() <= limit {
        display
    } else {
        format!("...{}", &display[display.len() - (limit - 3)..])
    }
}

fn clipped(ascii: &str, limit: usize) -> std::borrow::Cow<'_, str> {
    if ascii.len() <= limit {
        return ascii.into();
    }
    format!("{}...", &ascii[..limit - 3]).into()
}
