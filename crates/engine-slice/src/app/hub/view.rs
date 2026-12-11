//! Hub layout and its matching pointer hit areas.

use std::path::Path;

use engine_renderer::overlay::{AtlasText, OverlayVertex, push_rect_px};
use engine_shell::Keycode;

use crate::app::inspector::{AXIS_NAMES, TransformGroup, format_axis};
use crate::app::play::{PlayPhase, PlaySession};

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
/// The M3 panels' translucent backing — the summary band's own
/// color, so the panels read as the same HUD surface family over
/// the live scene (the crate still renders behind them).
const PANEL: [f32; 4] = [0.04, 0.055, 0.09, 0.78];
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
const BROWSE: Button = Button {
    action: Action::Browse,
    key: Keycode::F3,
    label: "Browse",
    shortcut: "F3",
    rect: [548.0, 282.0, 194.0, 44.0],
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
    BROWSE,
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
    BROWSE,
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
    BROWSE,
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

/// The M3 project-screen panels, in MENU-SPACE units (the layout
/// scales them). Both sit BELOW the summary band (which stays
/// non-interactive — the crate's screen presence behind it remains
/// directly draggable, the m2c form) and BESIDE the crate's screen
/// area, so neither panel covers the authored object the viewport
/// must keep picking. The buttons moved down one row to make room
/// (y 282 -> 336; the error lines at 382 stay clear). The
/// inspector panel grew one selector row at the ladder's step 2
/// (the transform groups): its top moved up 8 px (into the summary
/// band's translucent tail, clear of every line the band renders)
/// so the three fields keep their pitch and the battery-pinned
/// field coordinates below.
const OUTLINER_PANEL: [f32; 4] = [38.0, 232.0, 176.0, 100.0];
const INSPECTOR_PANEL: [f32; 4] = [560.0, 224.0, 182.0, 108.0];
/// The outliner's row geometry: one row per authored object, 24 px
/// apart under the panel header. The hit-test slots and the
/// rendering share this table (never re-derived in two places).
const OUTLINER_ROW_COUNT: usize = 1;
const OUTLINER_ROW_TOP: f32 = 256.0;
const OUTLINER_ROW_HEIGHT: f32 = 22.0;
/// The inspector's group-selector geometry (the ladder's step 2):
/// three slots under the panel header naming the transform groups
/// the fields address — the selected slot is the panel's accent
/// surface. The hit test and the rendering share this table.
const INSPECTOR_GROUP_TOP: f32 = 246.0;
const INSPECTOR_GROUP_HEIGHT: f32 = 16.0;
const INSPECTOR_GROUP_WIDTH: f32 = 45.0;
/// The inspector's field geometry: one field per axis of the
/// selected transform group, 22 px apart, label left of the field.
/// The step-2 selector row above them moved the fields down from
/// the M3 pitch (24 px at y 256) while keeping the battery-pinned
/// press coordinates inside the same fields' rects.
const INSPECTOR_FIELD_TOP: f32 = 264.0;
const INSPECTOR_FIELD_WIDTH: f32 = 132.0;
const INSPECTOR_FIELD_HEIGHT: f32 = 18.0;

/// One outliner row's hit rect (menu space).
fn outliner_row_rect(slot: usize) -> [f32; 4] {
    [
        46.0,
        OUTLINER_ROW_TOP + slot as f32 * 24.0,
        160.0,
        OUTLINER_ROW_HEIGHT,
    ]
}

/// One inspector group slot's rect (menu space), by group — the
/// selector row the fields' meaning rides on (the ladder's step 2).
fn inspector_group_rect(group: TransformGroup) -> [f32; 4] {
    let slot = match group {
        TransformGroup::Translation => 0,
        TransformGroup::Rotation => 1,
        TransformGroup::Scale => 2,
    };
    [
        590.0 + slot as f32 * 47.0,
        INSPECTOR_GROUP_TOP,
        INSPECTOR_GROUP_WIDTH,
        INSPECTOR_GROUP_HEIGHT,
    ]
}

/// One inspector field's rect (menu space), by axis (0 = X,
/// 1 = Y, 2 = Z).
fn inspector_field_rect(axis: usize) -> [f32; 4] {
    [
        590.0,
        INSPECTOR_FIELD_TOP + axis as f32 * 22.0,
        INSPECTOR_FIELD_WIDTH,
        INSPECTOR_FIELD_HEIGHT,
    ]
}

const PROJECT_BUTTONS: &[Button] = &[
    Button {
        action: Action::Save,
        key: Keycode::S,
        label: "Save",
        shortcut: "S",
        rect: [38.0, 336.0, 90.0, 44.0],
    },
    Button {
        action: Action::Close,
        key: Keycode::C,
        label: "Close Project",
        shortcut: "C",
        rect: [136.0, 336.0, 200.0, 44.0],
    },
    Button {
        action: Action::Play,
        key: Keycode::P,
        label: "Play",
        shortcut: "P",
        rect: [344.0, 336.0, 90.0, 44.0],
    },
    Button {
        action: Action::Import,
        key: Keycode::I,
        label: "Import",
        shortcut: "I",
        rect: [442.0, 336.0, 130.0, 44.0],
    },
    Button {
        action: Action::Quit,
        key: Keycode::Q,
        label: "Quit",
        shortcut: "Q",
        rect: [580.0, 336.0, 96.0, 44.0],
    },
];
/// M5: the import form's own button row — the modal's visible
/// affordances (the project row's shortcuts are SUSPENDED while
/// the form owns the keyboard; Enter and Esc route to these two
/// through the form's own key arms).
const IMPORT_BUTTONS: &[Button] = &[
    Button {
        action: Action::ConfirmImport,
        key: Keycode::Return,
        label: "Import",
        shortcut: "Enter",
        rect: [38.0, 336.0, 182.0, 44.0],
    },
    Button {
        action: Action::CancelImport,
        key: Keycode::Escape,
        label: "Cancel",
        shortcut: "Esc",
        rect: [234.0, 336.0, 160.0, 44.0],
    },
    Button {
        rect: [548.0, 336.0, 194.0, 44.0],
        ..BROWSE
    },
];
/// M4: the playing surface's buttons — the editor shortcuts (Save,
/// Close) SUSPEND while a session is live (the play surface owns
/// the keyboard, the never-fight contract's play half); Quit stays
/// (the player is never trapped). The running and paused tables
/// share their rects and differ only in the pause toggle's label.
const PLAY_RUNNING_BUTTONS: &[Button] = &[
    Button {
        action: Action::Pause,
        key: Keycode::P,
        label: "Pause",
        shortcut: "P",
        rect: [38.0, 336.0, 182.0, 44.0],
    },
    Button {
        action: Action::Step,
        key: Keycode::T,
        label: "Step One Tick",
        shortcut: "T",
        rect: [234.0, 336.0, 182.0, 44.0],
    },
    Button {
        action: Action::Stop,
        key: Keycode::Escape,
        label: "Stop",
        shortcut: "Esc",
        rect: [410.0, 336.0, 160.0, 44.0],
    },
    Button {
        action: Action::Quit,
        key: Keycode::Q,
        label: "Quit",
        shortcut: "Q",
        rect: [576.0, 336.0, 134.0, 44.0],
    },
];
const PLAY_PAUSED_BUTTONS: &[Button] = &[
    Button {
        action: Action::Pause,
        key: Keycode::P,
        label: "Resume",
        shortcut: "P",
        rect: [38.0, 336.0, 182.0, 44.0],
    },
    Button {
        action: Action::Step,
        key: Keycode::T,
        label: "Step One Tick",
        shortcut: "T",
        rect: [234.0, 336.0, 182.0, 44.0],
    },
    Button {
        action: Action::Stop,
        key: Keycode::Escape,
        label: "Stop",
        shortcut: "Esc",
        rect: [410.0, 336.0, 160.0, 44.0],
    },
    Button {
        action: Action::Quit,
        key: Keycode::Q,
        label: "Quit",
        shortcut: "Q",
        rect: [576.0, 336.0, 134.0, 44.0],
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
            // M4: the playing surface owns the button row while a
            // session is live (the phase picks the table — the pause
            // toggle's label reads the current phase). M5: the live
            // import form owns it likewise (the modal's own row;
            // the form and a session are mutually exclusive — the
            // form opens only through the project row).
            Self::Project(state) => {
                match (&state.import, state.play.as_ref().map(PlaySession::phase)) {
                    (Some(_), _) => IMPORT_BUTTONS,
                    (None, Some(PlayPhase::Running)) => PLAY_RUNNING_BUTTONS,
                    (None, Some(PlayPhase::Paused)) => PLAY_PAUSED_BUTTONS,
                    (None, None) => PROJECT_BUTTONS,
                }
            }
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

    /// A pointer position in SDL POINTS converted to MENU-SPACE
    /// units — the single conversion every hit test shares (the
    /// `button_at` precedent, factored once for M3's panels).
    /// `None` on a zero-sized frame, where no conversion exists.
    fn menu_point(&self, logical: (u32, u32), [x, y]: [f32; 2]) -> Option<[f32; 2]> {
        if self.scale == 0.0 || logical.0 == 0 || logical.1 == 0 {
            return None;
        }
        Some([
            (x * self.extent.0 as f32 / logical.0 as f32 - self.origin[0]) / self.scale,
            (y * self.extent.1 as f32 / logical.1 as f32 - self.origin[1]) / self.scale,
        ])
    }

    pub(super) fn button_at(
        &self,
        hub: &Hub,
        logical: (u32, u32),
        position: [f32; 2],
    ) -> Option<Action> {
        let [x, y] = self.menu_point(logical, position)?;
        hub.buttons().find_map(|button| {
            let [left, top, width, height] = button.rect;
            (x >= left && x < left + width && y >= top && y < top + height).then_some(button.action)
        })
    }

    /// The outliner ROW a pointer press hits (menu space), by slot —
    /// `None` off the rows or beyond the authored object count.
    pub(super) fn outliner_row_at(&self, logical: (u32, u32), position: [f32; 2]) -> Option<usize> {
        let [x, y] = self.menu_point(logical, position)?;
        (0..OUTLINER_ROW_COUNT).find(|&slot| {
            let [left, top, width, height] = outliner_row_rect(slot);
            x >= left && x < left + width && y >= top && y < top + height
        })
    }

    /// The inspector FIELD a pointer press hits (menu space), by
    /// axis — `None` off the fields.
    pub(super) fn inspector_field_at(
        &self,
        logical: (u32, u32),
        position: [f32; 2],
    ) -> Option<usize> {
        let [x, y] = self.menu_point(logical, position)?;
        (0..3).find(|&axis| {
            let [left, top, width, height] = inspector_field_rect(axis);
            x >= left && x < left + width && y >= top && y < top + height
        })
    }

    /// The inspector GROUP-SELECTOR slot a pointer press hits (menu
    /// space) — `None` off the selector row (the ladder's step 2:
    /// the slots name the transform group the fields address).
    pub(super) fn inspector_group_at(
        &self,
        logical: (u32, u32),
        position: [f32; 2],
    ) -> Option<TransformGroup> {
        let [x, y] = self.menu_point(logical, position)?;
        [
            TransformGroup::Translation,
            TransformGroup::Rotation,
            TransformGroup::Scale,
        ]
        .into_iter()
        .find(|&group| {
            let [left, top, width, height] = inspector_group_rect(group);
            x >= left && x < left + width && y >= top && y < top + height
        })
    }

    /// Whether a pointer position (SDL points) is over one of the
    /// project screen's PANEL surfaces — the outliner or inspector
    /// background, rows and fields included (their rects sit inside
    /// the panels). The summary band is deliberately NOT a panel:
    /// it never consumed a press in m2c and the crate behind its
    /// lower half stays directly draggable. This is the pointer
    /// half of the never-fight contract: the hub drops a
    /// panel-consumed press from the edit machine's snapshot view.
    pub(super) fn over_project_panels(&self, logical: (u32, u32), position: [f32; 2]) -> bool {
        let Some([x, y]) = self.menu_point(logical, position) else {
            return false;
        };
        [OUTLINER_PANEL, INSPECTOR_PANEL]
            .iter()
            .any(|&[left, top, width, height]| {
                x >= left && x < left + width && y >= top && y < top + height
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
                        "Browse for a parent folder, then name your project.",
                    ),
                    ProjectChoice::Open => (
                        "Open Project",
                        "Choose the folder containing the PostRust project.",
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
                    "Browse (F3), type a path, or paste it here.",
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
                    "Browse (F3) or enter an existing folder.",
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
                if let Some(play) = state.play.as_ref() {
                    // M4: the play readout owns the project screen's
                    // HUD while a session is live (the editor panels
                    // suspend — the play surface owns the screen).
                    self.play_readout(layout, play);
                } else if let Some(field) = state.import.as_ref() {
                    // M5: the live import form owns it likewise (the
                    // modal sub-state — the same replacement
                    // pattern).
                    self.import_form(layout, field);
                } else {
                    self.project_panels(layout, state);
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

    /// The M4 play readout — the roadmap's own surface ("a readout
    /// of tick and player state"): the phase, the executed tick,
    /// the outstanding obligation, and the player's AUTHORITATIVE
    /// state over the same translucent band the editor summary
    /// uses. The editor panels (outliner, inspector) do not render
    /// while playing — the play surface owns the screen; the
    /// control hints name the never-fight routing.
    fn play_readout(&mut self, layout: Layout, play: &PlaySession) {
        let readout = play.readout();
        self.text(layout, [38.0, 79.0], 2.5, "Playing", PAPER);
        let phase = match readout.phase {
            PlayPhase::Running => "running",
            PlayPhase::Paused => "PAUSED",
        };
        let tick_line = format!(
            "{phase} · tick {} · out {}",
            readout.tick, readout.outstanding
        );
        self.text(
            layout,
            [38.0, 127.0],
            1.5,
            &clipped(&tick_line, 51),
            if readout.phase == PlayPhase::Paused {
                ERROR
            } else {
                ACCENT
            },
        );
        let player = readout.player;
        let player_line = format!(
            "player ({:.2}, {:.2}, {:.2}) vel ({:.2}, {:.2}, {:.2}) ground {}",
            player.position[0],
            player.position[1],
            player.position[2],
            player.velocity[0],
            player.velocity[1],
            player.velocity[2],
            if player.on_ground { "on" } else { "air" },
        );
        self.text(
            layout,
            [38.0, 167.0],
            1.25,
            &clipped(&player_line, 61),
            PAPER,
        );
        let camera = if play.third_person() {
            "third"
        } else {
            "first"
        };
        let hints = format!(
            "cam {camera} (C) · WASD move · Space jump · Shift sprint · \
             P pause · T step one tick (paused) · Esc stop"
        );
        self.text(layout, [38.0, 195.0], 1.0, &clipped(&hints, 77), MUTED);
        // The paused state explains its own gesture (the step is the
        // paused debugging advance — the surface names it).
        if readout.phase == PlayPhase::Paused {
            self.text(
                layout,
                [38.0, 214.0],
                1.0,
                "paused - T advances exactly one tick, P resumes, Esc stops",
                ERROR,
            );
        }
    }

    /// M5: the import form — the modal path entry over the summary
    /// band's area (the play readout's own replacement pattern; the
    /// panels suspend while the form owns the screen).
    fn import_form(&mut self, layout: Layout, field: &PathField) {
        self.text(layout, [38.0, 79.0], 2.5, "Import Mesh", PAPER);
        self.text(
            layout,
            [38.0, 127.0],
            1.25,
            "Choose a glTF or GLB file containing one static mesh.",
            MUTED,
        );
        self.text(layout, [38.0, 170.0], 1.0, "Asset file", PAPER);
        self.path_field(layout, field);
        self.text(
            layout,
            [38.0, 249.0],
            1.0,
            "Browse (F3), type a path, or paste it here.",
            MUTED,
        );
    }

    /// The editor's project-screen panels — the M3 outliner and
    /// inspector over the summary band (rendered while NOT playing;
    /// the play surface replaces them while a session is live).
    fn project_panels(&mut self, layout: Layout, state: &super::ProjectScreen) {
        self.text(layout, [38.0, 79.0], 2.5, "Project open", PAPER);
        // M5: the imported-asset state rides beside the title (the
        // m4a readout pattern — the summary names what the viewport
        // renders): the placed mesh's identity whenever the scene
        // references static meshes (the fixed-width identity keeps
        // the line translation-independent, a constant surface).
        let references = state.service.asset_references();
        if !references.is_empty() {
            let line = if references.len() == 1 {
                format!("Imported mesh  {}", &references[0].hash.hex()[..16])
            } else {
                format!("Imported meshes  {}", references.len())
            };
            self.text(layout, [316.0, 84.0], 1.0, &line, ACCENT);
        }
        let name = display_text(state.service.name());
        self.text(layout, [38.0, 127.0], 1.5, &clipped(&name, 51), PAPER);
        let path = display_text(&state.service.root().to_string_lossy());
        self.text(layout, [38.0, 167.0], 1.0, &clipped(&path, 77), MUTED);
        // The summary carries the WORKING translation (the
        // current authored state — live through a drag,
        // kept by a save, restored by an undo) and the
        // dirty flag's own color; the dirty line names
        // itself inside the band (M3 tightened the band's
        // content to make room for the panels below).
        let object = state.service.object();
        let summary = format!(
            "Object {}  {}  {:?}",
            object.id,
            display_text(&object.name),
            state.edit.translation()
        );
        self.text(
            layout,
            [38.0, 195.0],
            1.25,
            &clipped(&summary, 61),
            if state.edit.dirty() { ERROR } else { ACCENT },
        );
        // The dirty indicator: an unsaved committed edit
        // names itself until the save clears it (a
        // cancelled drag never shows; an undo returning to
        // the saved translation clears it honestly).
        if state.edit.dirty() {
            self.text(
                layout,
                [38.0, 214.0],
                1.0,
                "Unsaved changes - save with S",
                ERROR,
            );
        }
        // The M3 outliner panel: the project's authored
        // objects with their stable IDs, the selected row
        // highlighted (the viewport's pick and a row click
        // write the same slot).
        self.rect(layout, OUTLINER_PANEL, PANEL);
        self.text(layout, [50.0, 240.0], 1.0, "Outliner", PAPER);
        let selected = state.outliner.selected();
        for slot in 0..OUTLINER_ROW_COUNT {
            let row = outliner_row_rect(slot);
            let row_selected = selected == Some(object.id);
            if row_selected {
                // The selected row's marker bar.
                self.rect(layout, [row[0] - 4.0, row[1], 3.0, row[3]], ACCENT);
            }
            self.text(
                layout,
                [row[0] + 8.0, row[1] + 6.0],
                1.0,
                &clipped(
                    &format!("{}  {}", object.id, display_text(&object.name)),
                    17,
                ),
                if row_selected { ACCENT } else { PAPER },
            );
        }
        // The M3 inspector panel: the selected object's numeric
        // transform fields (X/Y/Z of the selected group — the
        // ladder's step 2 grew the panel from translation-only).
        // Player configuration is deliberately NOT exposed at M3
        // (the roadmap's line — the pitch-limit fix landed first
        // in engine-core).
        self.rect(layout, INSPECTOR_PANEL, PANEL);
        self.text(layout, [572.0, 232.0], 1.0, "Inspector", PAPER);
        // The transform-group selector (the ladder's step 2): three
        // slots naming the triple the fields below address — Move
        // (the translation, the M3 working-edit flow), Turn (the
        // rotation), Size (the scale). The selected slot is the
        // accent surface; a press on a slot is the panel's own
        // HUD press (the layout's hit test), never a viewport
        // pick.
        for group in [
            TransformGroup::Translation,
            TransformGroup::Rotation,
            TransformGroup::Scale,
        ] {
            let slot = inspector_group_rect(group);
            let selected = state.inspector.group() == group;
            self.rect(layout, slot, if selected { PRESSED } else { FIELD });
            let label = match group {
                TransformGroup::Translation => "Move",
                TransformGroup::Rotation => "Turn",
                TransformGroup::Scale => "Size",
            };
            self.text(
                layout,
                [slot[0] + 5.0, slot[1] + 3.0],
                1.0,
                label,
                if selected { ACCENT } else { MUTED },
            );
        }
        // The undo hint carries the live offerable depth — the
        // in-session minted ops PLUS the journal-recovered tail
        // the M4 adapter holds (the m3e stack alone reads empty
        // after a reopen; the surviving history is the journal's,
        // and the hint must never lie about what Ctrl+Z offers).
        let hint = format!("Ctrl+Z/Y {}", state.undo_depth());
        self.text(
            layout,
            [
                INSPECTOR_PANEL[0] + INSPECTOR_PANEL[2] - 12.0 - GLYPH_ADVANCE * hint.len() as f32,
                232.0,
            ],
            1.0,
            &hint,
            MUTED,
        );
        if selected.is_some() {
            // The selected group's current triple seeds the fields'
            // display (the WORKING translation for the M3 group —
            // live through a drag; the DURABLE rotation/scale for
            // the step-2 groups, which hold no working state).
            let values = state.transform_values(state.inspector.group());
            for (axis, name) in AXIS_NAMES.iter().enumerate() {
                let field = inspector_field_rect(axis);
                let active = state.inspector.is_active() && state.inspector.axis() == axis;
                self.rect(
                    layout,
                    field,
                    if active && state.inspector.select_all() {
                        PRESSED
                    } else {
                        FIELD
                    },
                );
                self.text(layout, [field[0] - 16.0, field[1] + 3.0], 1.0, name, MUTED);
                if active {
                    let draft = display_text(state.inspector.draft());
                    self.text(
                        layout,
                        [field[0] + 6.0, field[1] + 3.0],
                        1.0,
                        &clipped(&draft, 14),
                        PAPER,
                    );
                    if !state.inspector.select_all() {
                        // The caret after the characters that
                        // precede it, clamped to the field's
                        // clip and right edge.
                        let x = (field[0]
                            + 6.0
                            + GLYPH_ADVANCE * state.inspector.caret_chars().min(14) as f32)
                            .min(field[0] + field[2] - 4.0);
                        self.rect(layout, [x, field[1] + 1.0, 1.0, 16.0], ACCENT);
                    }
                } else {
                    self.text(
                        layout,
                        [field[0] + 6.0, field[1] + 3.0],
                        1.0,
                        &clipped(&format_axis(values[axis]), 14),
                        PAPER,
                    );
                }
            }
        } else {
            self.text(
                layout,
                [572.0, 262.0],
                1.0,
                "Select an object to edit.",
                MUTED,
            );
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
