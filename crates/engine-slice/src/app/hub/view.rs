//! Hub layout and its matching pointer hit areas.

use engine_renderer::overlay::{AtlasText, OverlayVertex, push_rect_px};
use engine_shell::Keycode;

use super::{Action, Hub, PathField, ProjectChoice, Screen};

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
        rect: [38.0, 168.0, 704.0, 54.0],
    },
    Button {
        action: Action::Choose(ProjectChoice::Open),
        key: Keycode::O,
        label: "Open Project",
        shortcut: "O",
        rect: [38.0, 234.0, 704.0, 54.0],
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
const PROJECT_BUTTONS: &[Button] = &[
    Button {
        action: Action::Close,
        key: Keycode::C,
        label: "Close Project",
        shortcut: "C",
        rect: [38.0, 282.0, 234.0, 44.0],
    },
    Button {
        action: Action::Quit,
        key: Keycode::Q,
        label: "Quit",
        shortcut: "Q",
        rect: [286.0, 282.0, 134.0, 44.0],
    },
];

impl Screen {
    pub(super) fn buttons(&self) -> &'static [Button] {
        match self {
            Self::Home => HOME_BUTTONS,
            Self::Path {
                choice: ProjectChoice::New,
                ..
            } => NEW_BUTTONS,
            Self::Path { .. } => OPEN_BUTTONS,
            Self::Project(_) => PROJECT_BUTTONS,
        }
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
        screen: &Screen,
        logical: (u32, u32),
        [x, y]: [f32; 2],
    ) -> Option<Action> {
        if self.scale == 0.0 || logical.0 == 0 || logical.1 == 0 {
            return None;
        }
        let x = (x * self.extent.0 as f32 / logical.0 as f32 - self.origin[0]) / self.scale;
        let y = (y * self.extent.1 as f32 / logical.1 as f32 - self.origin[1]) / self.scale;
        screen.buttons().iter().find_map(|button| {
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
        self.rect(
            layout,
            [0.0, 0.0, MENU_SIZE.0 as f32, MENU_SIZE.1 as f32],
            BACKGROUND,
        );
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
                let (title, prompt) = if *choice == ProjectChoice::New {
                    (
                        "New Project",
                        "Enter a new folder inside an existing parent folder.",
                    )
                } else {
                    (
                        "Open Project",
                        "Enter the folder containing the PostRust project.",
                    )
                };
                self.text(layout, [38.0, 79.0], 3.0, title, PAPER);
                self.text(layout, [38.0, 127.0], 1.25, prompt, MUTED);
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
            Screen::Project(project) => {
                self.text(layout, [38.0, 79.0], 2.5, "Project open", PAPER);
                let name = display_text(&project.name);
                self.text(layout, [38.0, 127.0], 1.5, &clipped(&name, 51), PAPER);
                let path = display_text(&project.root.to_string_lossy());
                self.text(layout, [38.0, 167.0], 1.0, &clipped(&path, 77), MUTED);
                let object = project.object();
                let summary = format!(
                    "Object {}  {}  {:?}",
                    object.id,
                    display_text(&object.name),
                    object.translation
                );
                self.text(layout, [38.0, 209.0], 1.25, &clipped(&summary, 61), ACCENT);
            }
        }
        for button in hub.screen.buttons() {
            self.button(layout, button, hub.pressed == Some(button.action));
        }
        if let Some(error) = &hub.error {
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

fn clipped(ascii: &str, limit: usize) -> std::borrow::Cow<'_, str> {
    if ascii.len() <= limit {
        return ascii.into();
    }
    format!("{}...", &ascii[..limit - 3]).into()
}
