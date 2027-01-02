//! Editor screen composition, action labels, and overlay painting.

mod layout;
mod text;

use std::fmt::{Arguments, Write};

use engine_renderer::overlay::{AtlasText, OverlayVertex, push_rect_px};
use engine_shell::Keycode;

use crate::app::gizmo;

use crate::app::inspector::{AXIS_NAMES, TransformGroup};
use crate::app::outliner::{OutlinerRow, forest_rows};
use crate::app::play::{PlayPhase, PlaySession};

use super::{
    Action, FocusTarget, Hub, PathField, ProjectChoice, ProjectScreen, RECENT_PAGE_SIZE, Screen,
};
pub(super) use layout::Layout;
use layout::Rect;
#[cfg(test)]
use text::fit;
use text::{field_window, measure, path_label, wrap_rows};

pub(super) const MENU_SIZE: (u32, u32) = (780, 460);
pub(super) const TRANSFORM_GROUPS: [TransformGroup; 3] = [
    TransformGroup::Translation,
    TransformGroup::Rotation,
    TransformGroup::Scale,
];

const CANVAS: [f32; 4] = [0.071, 0.086, 0.114, 1.0];
const PANEL: [f32; 4] = [0.106, 0.129, 0.165, 1.0];
const FIELD: [f32; 4] = [0.068, 0.086, 0.111, 1.0];
const BUTTON: [f32; 4] = [0.151, 0.182, 0.226, 1.0];
const HOVERED: [f32; 4] = [0.215, 0.265, 0.315, 1.0];
const PRESSED: [f32; 4] = [0.257, 0.352, 0.371, 1.0];
const PRIMARY: [f32; 4] = [0.13, 0.26, 0.26, 1.0];
const SELECTED: [f32; 4] = [0.136, 0.224, 0.242, 1.0];
const EDGE: [f32; 4] = [0.263, 0.310, 0.374, 1.0];
const DIM: [f32; 4] = [0.045, 0.059, 0.08, 0.7];
const PAPER: [f32; 4] = [0.91, 0.93, 0.95, 1.0];
const MUTED: [f32; 4] = [0.68, 0.73, 0.79, 1.0];
const DISABLED: [f32; 4] = [0.53, 0.58, 0.64, 1.0];
const ACCENT: [f32; 4] = [0.46, 0.90, 0.81, 1.0];
const ERROR: [f32; 4] = [1.0, 0.71, 0.66, 1.0];

pub(super) struct Button {
    pub(super) action: Action,
    pub(super) key: Keycode,
    label: &'static str,
    shortcut: &'static str,
}

const fn button(
    action: Action,
    key: Keycode,
    label: &'static str,
    shortcut: &'static str,
) -> Button {
    Button {
        action,
        key,
        label,
        shortcut,
    }
}

const HOME_BUTTONS: &[Button] = &[
    button(
        Action::Choose(ProjectChoice::New),
        Keycode::N,
        "New Project",
        "N",
    ),
    button(
        Action::Choose(ProjectChoice::Open),
        Keycode::O,
        "Open Project",
        "O",
    ),
    button(Action::ShowRecent, Keycode::R, "Recent Projects", "R"),
    button(Action::ShowSettings, Keycode::S, "Settings", "S"),
    button(Action::ShowGuides, Keycode::G, "Guides", "G"),
    button(Action::Quit, Keycode::Q, "Quit", "Q"),
];
const BACK: Button = button(Action::Back, Keycode::Escape, "Back", "Esc");
const BROWSE: Button = button(Action::Browse, Keycode::F3, "Browse", "F3");
const QUIT: Button = button(Action::Quit, Keycode::Q, "Quit", "Q");
const NEW_BUTTONS: &[Button] = &[
    button(Action::Confirm, Keycode::Return, "Create", "Enter"),
    BROWSE,
    BACK,
];
const OPEN_BUTTONS: &[Button] = &[
    button(Action::Confirm, Keycode::Return, "Open", "Enter"),
    BROWSE,
    BACK,
];
const SETTINGS_BUTTONS: &[Button] = &[
    button(Action::Confirm, Keycode::Return, "Save", "Enter"),
    BROWSE,
    button(Action::ResetProjectDirectory, Keycode::F2, "Reset", "F2"),
    BACK,
];
const GUIDE_BUTTONS: &[Button] = &[BACK];
const RECENT_BUTTONS: &[Button] = &[
    BACK,
    button(Action::PreviousRecentPage, Keycode::PageUp, "Prev", "PgUp"),
    button(Action::NextRecentPage, Keycode::PageDown, "Next", "PgDn"),
];
static RECENT_ROWS: [[Button; 2]; RECENT_PAGE_SIZE] = [
    recent_row(0, (Keycode::_1, "1"), (Keycode::F1, "F1")),
    recent_row(1, (Keycode::_2, "2"), (Keycode::F2, "F2")),
    recent_row(2, (Keycode::_3, "3"), (Keycode::F3, "F3")),
    recent_row(3, (Keycode::_4, "4"), (Keycode::F4, "F4")),
];

const fn recent_row(
    slot: usize,
    (open, open_shortcut): (Keycode, &'static str),
    (remove, remove_shortcut): (Keycode, &'static str),
) -> [Button; 2] {
    [
        button(Action::OpenRecent(slot), open, "Open", open_shortcut),
        button(
            Action::RemoveRecent(slot),
            remove,
            "Remove",
            remove_shortcut,
        ),
    ]
}

const PROJECT_BUTTONS: &[Button] = &[
    button(Action::Save, Keycode::S, "Save", "S"),
    button(Action::CreateObject, Keycode::N, "New", "N"),
    button(Action::DuplicateObject, Keycode::D, "Duplicate", "D"),
    button(Action::DeleteObject, Keycode::Delete, "Delete", "Del"),
    button(Action::Import, Keycode::I, "Import", "I"),
    button(Action::BindSign, Keycode::B, "Bind Sign", "B"),
    button(Action::Play, Keycode::P, "Play", "P"),
    button(Action::Close, Keycode::C, "Close Project", "C"),
    QUIT,
];
const IMPORT_BUTTONS: &[Button] = &[
    button(Action::ConfirmImport, Keycode::Return, "Import", "Enter"),
    BROWSE,
    button(Action::CancelImport, Keycode::Escape, "Cancel", "Esc"),
];
const BIND_BUTTONS: &[Button] = &[
    button(Action::ConfirmBind, Keycode::Return, "Bind", "Enter"),
    button(Action::CancelBind, Keycode::Escape, "Cancel", "Esc"),
];
const PLAY_STEP: Button = button(Action::Step, Keycode::T, "Step Tick", "T");
const PLAY_STOP: Button = button(Action::Stop, Keycode::Escape, "Stop", "Esc");
const PLAY_RUNNING_BUTTONS: &[Button] = &[
    button(Action::Pause, Keycode::P, "Pause", "P"),
    PLAY_STEP,
    PLAY_STOP,
    QUIT,
];
const PLAY_PAUSED_BUTTONS: &[Button] = &[
    button(Action::Pause, Keycode::P, "Resume", "P"),
    PLAY_STEP,
    PLAY_STOP,
    QUIT,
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
            Self::Project(state) => match (
                &state.import,
                &state.bind,
                state.play.as_ref().map(PlaySession::phase),
            ) {
                (Some(_), _, _) => IMPORT_BUTTONS,
                (_, Some(_), _) => BIND_BUTTONS,
                (None, None, Some(PlayPhase::Running)) => PLAY_RUNNING_BUTTONS,
                (None, None, Some(PlayPhase::Paused)) => PLAY_PAUSED_BUTTONS,
                (None, None, None) => PROJECT_BUTTONS,
            },
        }
    }
}

impl Hub {
    pub(super) fn button_enabled(&self, action: Action) -> bool {
        action != Action::Step
            || matches!(&self.screen, Screen::Project(state)
                if state.play.as_ref().is_some_and(|play| play.phase() == PlayPhase::Paused))
    }

    pub(super) fn buttons(&self) -> impl Iterator<Item = &'static Button> {
        RECENT_ROWS[..self.visible_recents().len()]
            .iter()
            .flatten()
            .chain(self.screen.buttons())
            .filter(|button| match (button.action, &self.screen) {
                (Action::PreviousRecentPage, Screen::Recent { page }) => *page > 0,
                (Action::NextRecentPage, Screen::Recent { page }) => {
                    *page < self.recent_last_page()
                }
                _ => true,
            })
    }
}

#[derive(Default)]
pub(super) struct HubView {
    atlas: AtlasText,
    readout: String,
    fitted: String,
    project_path: Option<(std::path::PathBuf, f32, f32, String)>,
    /// The outliner's derived rows and the derivation walk's
    /// ancestor stack (the ladder's step 3) — WARMED buffers the
    /// `forest_rows` derivation clears and refills every build
    /// (the overlay battery's zero-allocation law; capacity grows
    /// once for the largest forest a build has served, bounded by
    /// the visible row cap).
    outliner_rows: Vec<OutlinerRow>,
    outliner_stack: Vec<u64>,
    pub(super) vertices: Vec<OverlayVertex>,
    pub(super) extent: (u32, u32),
}

impl HubView {
    pub(super) fn build(&mut self, layout: Layout, hub: &Hub) {
        self.extent = layout.extent;
        self.vertices.clear();
        if !layout.valid() {
            return;
        }

        let card = layout.hub_card();
        let inset = card.inset(16.0);
        if !matches!(hub.screen, Screen::Project(_)) {
            self.rect(layout, layout.canvas(), CANVAS);
            self.surface(layout, card, EDGE, PANEL);
        }
        let error = hub.error.as_deref().or(hub.preferences_error.as_deref());
        match &hub.screen {
            Screen::Home => {
                self.title(layout, inset, "Projects");
                self.line(
                    layout,
                    Rect::new(inset.x, card.y + 65.0, inset.w, 16.0),
                    1.0,
                    "Create or reopen a PostRust project.",
                    MUTED,
                );
                self.error(
                    layout,
                    Rect::new(inset.x, card.y + 248.0, inset.w, 44.0),
                    error,
                );
            }
            Screen::Path { choice, field } => {
                let (title, prompt) = match choice {
                    ProjectChoice::New => (
                        "New Project",
                        "Name a new folder or choose a parent folder.",
                    ),
                    ProjectChoice::Open => (
                        "Open Project",
                        "Select the folder that contains the project.",
                    ),
                };
                self.form(
                    layout,
                    hub,
                    Form {
                        title,
                        prompt,
                        label: "Project folder",
                        error_title: "Check the project folder",
                        hint: "Type a path, or browse.",
                        field,
                    },
                    error,
                );
                if *choice == ProjectChoice::New
                    && let Some(directory) = hub.preferences.project_directory()
                {
                    self.path_detail(
                        layout,
                        Rect::new(inset.x, card.y + 70.0, inset.w, 12.0),
                        "Parent",
                        directory,
                    );
                }
            }
            Screen::Settings(field) => {
                self.form(
                    layout,
                    hub,
                    Form {
                        title: "Settings",
                        prompt: "Choose where new projects are created.",
                        label: "New project folder",
                        error_title: "Check the folder setting",
                        hint: "Type a path, or browse.",
                        field,
                    },
                    error,
                );
                let region = Rect::new(inset.x, card.y + 70.0, inset.w, 12.0);
                if let Some(directory) = hub.preferences.project_directory() {
                    self.path_detail(layout, region, "Current", directory);
                } else {
                    self.line(layout, region, 1.0, "Current: Working folder", MUTED);
                }
            }
            Screen::Recent { page } => {
                self.title(layout, inset, "Recent Projects");
                if hub.recent_last_page() > 0 {
                    let label = format!("Page {} of {}", page + 1, hub.recent_last_page() + 1);
                    self.line(
                        layout,
                        Rect::new(inset.x, card.y + 52.0, inset.w, 16.0),
                        1.0,
                        &label,
                        MUTED,
                    );
                } else if hub.visible_recents().is_empty() {
                    self.line(
                        layout,
                        Rect::new(inset.x, card.y + 82.0, inset.w, 16.0),
                        1.0,
                        "No recent projects.",
                        MUTED,
                    );
                }
                self.error(
                    layout,
                    Rect::new(inset.x, card.y + 282.0, inset.w, 18.0),
                    error,
                );
            }
            Screen::Guides => {
                self.title(layout, inset, "Guides");
                for (index, (heading, instruction)) in [
                    ("Create", "Choose New Project and name a new folder."),
                    ("Reopen", "Use the original folder or Recent Projects."),
                    (
                        "Navigate",
                        // NAV-3: the Phase-3 gesture map — the same
                        // bindings the router's decisions own.
                        "Middle-drag orbits, Shift+middle pans, the wheel zooms, F frames the selection.",
                    ),
                    ("Finish", "Close Project returns to the hub."),
                ]
                .into_iter()
                .enumerate()
                {
                    let top = card.y + 62.0 + index as f32 * 59.0;
                    self.line(
                        layout,
                        Rect::new(inset.x, top, inset.w, 13.0),
                        1.0,
                        heading,
                        ACCENT,
                    );
                    self.lines(
                        layout,
                        Rect::new(inset.x, top + 20.0, inset.w, 35.0),
                        instruction,
                        MUTED,
                        2,
                    );
                }
                self.error(
                    layout,
                    Rect::new(inset.x, card.y + 294.0, inset.w, 12.0),
                    error,
                );
            }
            Screen::Project(state) => {
                if let Some(play) = state.play.as_ref() {
                    self.play(layout, play, state.preview_shadows, error);
                } else if let Some(field) = state.import.as_ref() {
                    self.rect(layout, layout.canvas(), DIM);
                    self.surface(layout, card, EDGE, PANEL);
                    self.form(
                        layout,
                        hub,
                        Form {
                            title: if state.importing_pusher {"Import Pusher"}else{"Import Mesh"},
                            prompt: if state.importing_pusher {"Choose an 11-joint Pusher GLB. Press G after import to assign the player."}else{"Choose a glTF or GLB file containing one static mesh."},
                            label: "Asset file",
                            error_title: "Could not import the mesh",
                            hint: "Browse, type a path, or paste it here.",
                            field,
                        },
                        error,
                    );
                } else if let Some(field) = state.bind.as_ref() {
                    self.rect(layout, layout.canvas(), DIM);
                    self.surface(layout, card, EDGE, PANEL);
                    self.form(
                        layout,
                        hub,
                        Form {
                            title: "Bind Sign",
                            prompt: "Choose a preset with Up/Down, or enter a registered 64-hex sign identity.",
                            label: "Sign identity / preset hash",
                            error_title: "Could not bind the sign",
                            hint: "Up/Down selects a preset; type or paste a hash instead.",
                            field,
                        },
                        error,
                    );
                    if let Some(presets) = state.bind_presets.as_ref() {
                        let card = layout.hub_card();
                        if presets.entries.is_empty() {
                            self.line(
                                layout,
                                Rect::new(card.x + 20.0, card.y + 154.0, card.w - 40.0, 13.0),
                                1.0,
                                "No single-texture presets; enter a hash.",
                                MUTED,
                            );
                        } else {
                            let start = presets
                                .selected
                                .map(|index| index.saturating_sub(1))
                                .unwrap_or(0);
                            for (offset, entry) in
                                presets.entries.iter().skip(start).take(3).enumerate()
                            {
                                let index = start + offset;
                                let selected = presets.selected == Some(index);
                                let rect = Rect::new(
                                    card.x + 16.0,
                                    card.y + 154.0 + offset as f32 * 14.0,
                                    card.w - 32.0,
                                    13.0,
                                );
                                self.surface(
                                    layout,
                                    rect,
                                    if selected { ACCENT } else { EDGE },
                                    if selected { PRESSED } else { FIELD },
                                );
                                self.line(
                                    layout,
                                    Rect::new(rect.x + 4.0, rect.y, rect.w - 8.0, 1.0),
                                    1.0,
                                    &entry.name,
                                    if selected { PAPER } else { MUTED },
                                );
                            }
                        }
                    }
                } else {
                    self.project(layout, hub, state, error);
                }
            }
        }
        for button in hub.buttons() {
            self.button(layout, hub, button);
        }
    }

    fn title(&mut self, layout: Layout, card: Rect, title: &str) {
        self.line(
            layout,
            Rect::new(card.x, card.y, card.w, 26.0),
            2.0,
            title,
            PAPER,
        );
    }

    fn project(&mut self, layout: Layout, hub: &Hub, state: &ProjectScreen, error: Option<&str>) {
        let header = layout.editor_header();
        let inner_width = header.w - 40.0;
        let dirty = state.edit.dirty();
        let title_width = if dirty {
            inner_width - 96.0
        } else {
            inner_width
        };
        self.rect(layout, header, PANEL);
        self.rect(
            layout,
            Rect::new(0.0, header.bottom() - 1.0, header.w, 1.0),
            EDGE,
        );
        self.line(
            layout,
            Rect::new(20.0, 14.0, title_width, 24.0),
            2.0,
            state.service.name(),
            PAPER,
        );
        if dirty {
            self.line(
                layout,
                Rect::new(header.right() - 106.0, 14.0, 86.0, 24.0),
                1.0,
                "Unsaved",
                ERROR,
            );
        }

        let references = state.service.asset_references();
        // Keep the path steady when an import adds its identity to the header.
        let (_, detail_scale) = layout.text_scale(1.0);
        let identity_width = (measure("Mesh 0000000000000000", detail_scale)[0] + 2.0).max(204.0);
        let path_width = inner_width - identity_width - 16.0;
        let path = state.service.root();
        let mut cached = self.project_path.take().filter(|(old, width, scale, _)| {
            old.as_os_str() == path.as_os_str() && *width == path_width && *scale == detail_scale
        });
        let (_, _, _, label) = cached.get_or_insert_with(|| {
            (
                path.to_owned(),
                path_width,
                detail_scale,
                path_label(path, path_width, detail_scale),
            )
        });
        self.draw_text(
            layout,
            Rect::new(20.0, 41.0, path_width, 13.0),
            1.0,
            label,
            MUTED,
        );
        self.project_path = cached;
        let mut scratch = std::mem::take(&mut self.readout);
        if let Some(first) = references.first() {
            scratch.clear();
            if references.len() == 1 {
                scratch.push_str("Mesh ");
                for byte in &first.hash.as_bytes()[..8] {
                    write!(scratch, "{byte:02x}").unwrap();
                }
            } else {
                write!(scratch, "Meshes {}", references.len()).unwrap();
            }
            self.line(
                layout,
                Rect::new(
                    header.right() - 20.0 - identity_width,
                    41.0,
                    identity_width,
                    13.0,
                ),
                1.0,
                &scratch,
                ACCENT,
            );
        }

        // The outliner (the ladder's step 3): the parent forest as
        // rows — a deterministic depth-first order (roots in id
        // order, children under their parent in id order) derived
        // on access into the view's warmed buffers, indented by
        // the capped parent-chain depth. The row identity is the
        // object's stable id; the visible window is the layout's
        // own bound.
        let selected = state.outliner.selected();
        let panel = layout.outliner();
        self.surface(layout, panel, EDGE, PANEL);
        self.line(
            layout,
            Rect::new(panel.x + 12.0, panel.y + 10.0, panel.w - 24.0, 18.0),
            1.0,
            "Outliner",
            PAPER,
        );
        let objects = state.service.objects();
        let mut rows = std::mem::take(&mut self.outliner_rows);
        forest_rows(
            objects,
            &mut self.outliner_stack,
            &mut rows,
            layout.outliner_row_count(),
        );
        for (index, row) in rows.iter().enumerate() {
            let row_band = layout.outliner_row(index);
            let focused =
                matches!(hub.keyboard_focus, Some(FocusTarget::Outliner(focus)) if focus == index);
            let hovered =
                matches!(hub.hovered, Some(FocusTarget::Outliner(hover)) if hover == index);
            let fill = if hovered {
                HOVERED
            } else if selected == Some(row.id) {
                SELECTED
            } else {
                FIELD
            };
            self.surface(layout, row_band, if focused { ACCENT } else { EDGE }, fill);
            if selected == Some(row.id) {
                self.rect(
                    layout,
                    Rect::new(row_band.x, row_band.y, 3.0, row_band.h),
                    ACCENT,
                );
            }
            let Some(object) = state.service.object_with(row.id) else {
                continue;
            };
            scratch.clear();
            write!(scratch, "{}", object.id).unwrap();
            // The content indents by the capped depth; the hit
            // target stays the whole row band (the layout's own
            // law — the target never shrinks with the indent).
            let indent = layout.outliner_indent(row.depth);
            let id_region = Rect::new(row_band.x + 8.0 + indent, row_band.y, 36.0, row_band.h);
            self.line(layout, id_region, 1.0, &scratch, MUTED);
            self.line(
                layout,
                Rect::new(
                    id_region.right() + 6.0,
                    id_region.y,
                    row_band.right() - id_region.right() - 14.0,
                    id_region.h,
                ),
                1.0,
                &object.name,
                PAPER,
            );
        }
        self.outliner_rows = rows;

        let panel = layout.inspector();
        self.surface(layout, panel, EDGE, PANEL);
        self.line(
            layout,
            Rect::new(panel.x + 12.0, panel.y + 10.0, panel.w - 24.0, 18.0),
            1.0,
            "Inspector",
            PAPER,
        );
        if selected.is_some() {
            for (index, (group, label)) in TRANSFORM_GROUPS
                .into_iter()
                .zip(["Move", "Turn", "Size"])
                .enumerate()
            {
                let slot = layout.inspector_group(index);
                let target = Some(FocusTarget::Group(group));
                let active = state.inspector.group() == group;
                let outline = if hub.keyboard_focus == target {
                    ACCENT
                } else {
                    EDGE
                };
                let fill = if hub.hovered == target {
                    HOVERED
                } else if active {
                    SELECTED
                } else {
                    FIELD
                };
                self.surface(layout, slot, outline, fill);
                self.line(
                    layout,
                    slot.inset(3.0),
                    1.0,
                    label,
                    if active { ACCENT } else { PAPER },
                );
            }
            let values = state.transform_values(state.inspector.group());
            for (axis, name) in AXIS_NAMES.iter().enumerate() {
                let rect = layout.inspector_field(axis);
                // Kind-aware (the review's blocker): the parent
                // entry highlights its own row below and names no
                // axis — this test never reads it.
                let active = state.inspector.is_axis_active(axis);
                let focused = hub.keyboard_focus == Some(FocusTarget::Axis(axis));
                let hovered = hub.hovered == Some(FocusTarget::Axis(axis));
                self.line(
                    layout,
                    Rect::new(panel.x + 12.0, rect.y, 15.0, rect.h),
                    1.0,
                    name,
                    MUTED,
                );
                if active {
                    let draft = state.inspector.draft();
                    let caret = draft
                        .char_indices()
                        .nth(state.inspector.caret_chars())
                        .map_or(draft.len(), |(byte, _)| byte);
                    self.edit_field(
                        layout,
                        rect,
                        draft,
                        caret,
                        true,
                        state.inspector.select_all(),
                    );
                } else {
                    self.surface(
                        layout,
                        rect,
                        if focused { ACCENT } else { EDGE },
                        if hovered { HOVERED } else { FIELD },
                    );
                    scratch.clear();
                    write!(scratch, "{}", values[axis]).unwrap();
                    self.line(layout, field_text_area(rect), 1.0, &scratch, PAPER);
                }
            }
            // The parent id-entry (the ladder's step 3): the
            // panel's first non-f32 row — the full-word label in
            // the label column, the field below the numeric rows.
            // Inactive it shows the SELECTED object's durable
            // parent (the empty form is the root's display form);
            // active it edits the draft exactly as a numeric field
            // does (the same caret and select-all machinery).
            let parent_rect = layout.inspector_parent_field();
            let parent_active = state.inspector.is_active() && state.inspector.parent_active();
            let parent_focused = hub.keyboard_focus == Some(FocusTarget::ParentField);
            let parent_hovered = hub.hovered == Some(FocusTarget::ParentField);
            self.line(
                layout,
                layout.inspector_parent_label(),
                1.0,
                "Parent",
                MUTED,
            );
            if parent_active {
                let draft = state.inspector.draft();
                let caret = draft
                    .char_indices()
                    .nth(state.inspector.caret_chars())
                    .map_or(draft.len(), |(byte, _)| byte);
                self.edit_field(
                    layout,
                    parent_rect,
                    draft,
                    caret,
                    true,
                    state.inspector.select_all(),
                );
            } else {
                self.surface(
                    layout,
                    parent_rect,
                    if parent_focused { ACCENT } else { EDGE },
                    if parent_hovered { HOVERED } else { FIELD },
                );
                scratch.clear();
                if let Some(parent) = selected
                    && let Some(object) = state.service.object_with(parent)
                    && let Some(parent_id) = object.parent
                {
                    write!(scratch, "{parent_id}").unwrap();
                }
                self.line(layout, field_text_area(parent_rect), 1.0, &scratch, PAPER);
            }
        } else {
            self.lines(
                layout,
                Rect::new(panel.x + 12.0, panel.y + 44.0, panel.w - 24.0, 42.0),
                "Select an object to edit its transform.",
                MUTED,
                2,
            );
        }
        scratch.clear();
        write!(scratch, "Ctrl+Z/Y {}", state.undo_depth()).unwrap();
        self.line(
            layout,
            Rect::new(panel.x + 12.0, panel.bottom() - 15.0, panel.w - 24.0, 13.0),
            1.0,
            &scratch,
            MUTED,
        );

        let status = layout.editor_status();
        self.rect(layout, status, PANEL);
        self.rect(layout, Rect::new(0.0, status.y, status.w, 1.0), EDGE);
        let content = Rect::new(20.0, status.y + 6.0, status.w - 40.0, status.h - 12.0);
        if error.is_some() {
            self.error(layout, content, error);
        } else if state.edit.grounded() {
            // The pr283 round-2 LOW: the emptied document's status
            // line names the empty state — never the grounded
            // machine's raw sentinel id.
            self.line(
                layout,
                content,
                1.0,
                "The scene is empty — create an object to begin.",
                MUTED,
            );
        } else {
            // The status line names the machine's HELD object, its
            // working pose (the stable-ID unification's readout),
            // and the GIZMO-2 transform-tool state: the mode, the
            // frame, and the current mode's snap step (the keys'
            // own documentation — W/E/R, L, Comma/Period). The whole
            // line composes into the warmed `scratch` buffer (the
            // overlay build's zero-allocation law — no `format!`
            // intermediates).
            let [x, y, z] = state.edit.translation();
            let mode = match state.edit.gizmo_mode() {
                gizmo::GizmoMode::Translate => "Translate",
                gizmo::GizmoMode::Rotate => "Rotate",
                gizmo::GizmoMode::Scale => "Scale",
            };
            let frame = match state.edit.gizmo_frame() {
                gizmo::GizmoFrame::World => "World",
                gizmo::GizmoFrame::Local => "Local",
            };
            let snap = match state.edit.gizmo_mode() {
                gizmo::GizmoMode::Translate => hub.preferences.snap_translation(),
                gizmo::GizmoMode::Rotate => hub.preferences.snap_rotation(),
                gizmo::GizmoMode::Scale => hub.preferences.snap_scale(),
            };
            // The overlay font is ASCII-only — the degree sign
            // would render as "?" (the review's presentation LOW):
            // spell the rotation step's unit.
            let unit = if state.edit.gizmo_mode() == gizmo::GizmoMode::Rotate {
                " deg"
            } else {
                ""
            };
            scratch.clear();
            if snap > 0.0 {
                write!(
                    scratch,
                    "Object {}  X {x:.2}  Y {y:.2}  Z {z:.2}  |  {mode} · {frame}  |  Snap {snap}{unit}",
                    state.edit.held()
                )
                .unwrap();
            } else {
                write!(
                    scratch,
                    "Object {}  X {x:.2}  Y {y:.2}  Z {z:.2}  |  {mode} · {frame}  |  Snap off",
                    state.edit.held()
                )
                .unwrap();
            }
            if let Some(object) = state.service.object_with(state.edit.held()) {
                use crate::app::{AssetKind, PlayGeometry};
                let assigned = object.assets.iter().any(|r| r.kind == AssetKind::Collider);
                scratch.push_str(
                    match (object.play_geometry(state.service.document()), assigned) {
                        (PlayGeometry::SkinnedMesh, true) => "  |  Player collider",
                        (PlayGeometry::SkinnedMesh, false) => "  |  G Assign player",
                        (PlayGeometry::StaticMesh, true) => "  |  Static box",
                        (PlayGeometry::StaticMesh, false) => "  |  G Assign box",
                        _ => "  |  K Import Pusher",
                    },
                );
            }
            scratch.push_str(if state.preview_shadows {
                "  |  F8 Shadows on"
            } else {
                "  |  F8 Shadows off"
            });
            self.line(layout, content, 1.0, &scratch, MUTED);
        }
        self.readout = scratch;
    }

    fn play(&mut self, layout: Layout, play: &PlaySession, shadows: bool, error: Option<&str>) {
        let status = layout.play_status();
        self.surface(layout, status, EDGE, PANEL);
        let content = status.inset(12.0);
        let readout = play.readout();
        let paused = readout.phase == PlayPhase::Paused;
        let phase = if paused { "Paused" } else { "Running" };
        let player = readout.player;
        let camera = if play.third_person() {
            "third person"
        } else {
            "first person"
        };
        let [x, y, z] = player.position;
        let [vx, vy, vz] = player.velocity;
        let ground = if player.on_ground {
            "Grounded"
        } else {
            "Airborne"
        };
        let mut line = std::mem::take(&mut self.readout);
        let row = |index: f32| Rect::new(content.x, content.y + index * 16.0, content.w, 12.0);
        let mut draw = |index, text: Arguments<'_>, color| {
            line.clear();
            line.write_fmt(text)
                .expect("formatting into a String is infallible");
            self.line(layout, row(index), 1.0, &line, color);
        };
        draw(
            0.0,
            format_args!(
                "{phase} | Tick {} | Pending {}",
                readout.tick, readout.outstanding
            ),
            if paused { PAPER } else { ACCENT },
        );
        draw(
            1.0,
            format_args!("Pos {x:.2} {y:.2} {z:.2} | {ground}"),
            PAPER,
        );
        draw(
            2.0,
            format_args!("Vel {vx:.2} {vy:.2} {vz:.2} | {camera} (C)"),
            MUTED,
        );
        self.readout = line;
        self.line(
            layout,
            row(3.0),
            1.0,
            "WASD move | Space jump | Shift sprint",
            MUTED,
        );
        let hint = match (paused, shadows) {
            (true, true) => "T steps | F8 Shadows on",
            (true, false) => "T steps | F8 Shadows off",
            (false, true) => "Right-click pauses | F8 Shadows on",
            (false, false) => "Right-click pauses | F8 Shadows off",
        };
        self.line(layout, row(4.0), 1.0, hint, ACCENT);
        if error.is_some() {
            let card = Rect::new(status.x, status.bottom() + 8.0, status.w, 48.0);
            self.surface(layout, card, EDGE, PANEL);
            self.error(layout, card.inset(8.0), error);
        }
    }

    fn form(&mut self, layout: Layout, hub: &Hub, form: Form<'_>, error: Option<&str>) {
        let card = layout.hub_card();
        let content = card.inset(16.0);
        self.title(layout, content, form.title);
        self.lines(
            layout,
            Rect::new(content.x, card.y + 50.0, content.w, 17.0),
            form.prompt,
            MUTED,
            1,
        );
        self.line(
            layout,
            Rect::new(content.x, card.y + 86.0, content.w, 16.0),
            1.0,
            form.label,
            PAPER,
        );
        let focused = matches!(hub.keyboard_focus, None | Some(FocusTarget::Path));
        self.edit_field(
            layout,
            layout.path(),
            &form.field.value,
            form.field.caret,
            focused,
            form.field.select_all,
        );
        if let Some(error) = error {
            self.line(
                layout,
                Rect::new(content.x, card.y + 207.0, content.w, 15.0),
                1.0,
                form.error_title,
                ERROR,
            );
            self.lines(
                layout,
                Rect::new(content.x, card.y + 227.0, content.w, 65.0),
                error,
                PAPER,
                4,
            );
        } else {
            self.line(
                layout,
                Rect::new(content.x, card.y + 208.0, content.w, 16.0),
                1.0,
                form.hint,
                MUTED,
            );
        }
    }

    fn edit_field(
        &mut self,
        layout: Layout,
        rect: Rect,
        raw: &str,
        caret: usize,
        focused: bool,
        selected: bool,
    ) {
        self.surface(
            layout,
            rect,
            if focused { ACCENT } else { EDGE },
            if focused && selected { PRESSED } else { FIELD },
        );
        let area = field_text_area(rect);
        let (_, scale) = layout.text_scale(1.0);
        let (visible, caret_x) = field_window(raw, caret, area.w, scale);
        self.draw_text(layout, area, 1.0, &visible, PAPER);
        if focused && !selected {
            let height = (8.0 * scale + 2.0).min(area.h);
            let y = area.y + (area.h - height) * 0.5;
            self.rect(
                layout,
                Rect::new(area.x + caret_x, y, scale, height),
                ACCENT,
            );
        }
    }

    fn path_detail(&mut self, layout: Layout, mut area: Rect, label: &str, path: &std::path::Path) {
        let (_, scale) = layout.text_scale(1.0);
        if !label.is_empty() {
            let label = format!("{label}: ");
            self.line(layout, area, 1.0, &label, MUTED);
            let shift = measure(&label, scale)[0] + scale;
            area.x += shift;
            area.w -= shift;
        }
        let path = path_label(path, area.w, scale);
        self.draw_text(layout, area, 1.0, &path, MUTED);
    }

    fn button(&mut self, layout: Layout, hub: &Hub, button: &Button) {
        let rect = layout.button_rect(&hub.screen, button.action);
        let action = Some(FocusTarget::Button(button.action));
        let focused = hub.keyboard_focus == action;
        let pressed = hub.pressed == Some(button.action);
        let hovered = hub.hovered == action;
        let disabled = !hub.button_enabled(button.action);
        let primary = matches!(
            button.action,
            Action::Choose(ProjectChoice::New)
                | Action::Confirm
                | Action::ConfirmImport
                | Action::Save
        );
        let fill = if disabled {
            PANEL
        } else if pressed {
            PRESSED
        } else if hovered {
            HOVERED
        } else if primary {
            PRIMARY
        } else {
            BUTTON
        };
        self.surface(layout, rect, if focused { ACCENT } else { EDGE }, fill);

        let (_, detail_scale) = layout.text_scale(1.0);
        let (label_slot, shortcut_slot) = button_text_slots(rect, button.shortcut, detail_scale);
        let key_color = if disabled {
            DISABLED
        } else if focused || primary {
            ACCENT
        } else if pressed {
            PAPER
        } else {
            MUTED
        };
        self.line(layout, shortcut_slot, 1.0, button.shortcut, key_color);
        if let Action::OpenRecent(slot) = button.action {
            let path = path_label(&hub.visible_recents()[slot], label_slot.w, detail_scale);
            self.draw_text(layout, label_slot, 1.0, &path, PAPER);
        } else {
            let label = if measure(button.label, detail_scale)[0] > label_slot.w {
                match button.action {
                    Action::Close => "Close",
                    Action::Step => "Step",
                    _ => button.label,
                }
            } else {
                button.label
            };
            let scale = button_label_scale(layout, label_slot, label);
            self.line(
                layout,
                label_slot,
                scale,
                label,
                if disabled { DISABLED } else { PAPER },
            );
        }
    }

    fn error(&mut self, layout: Layout, area: Rect, error: Option<&str>) {
        if let Some(error) = error {
            self.lines(layout, area, error, ERROR, 4);
        }
    }

    fn lines(&mut self, layout: Layout, area: Rect, text: &str, color: [f32; 4], limit: usize) {
        let (_, scale) = layout.text_scale(1.0);
        let step = 12.0 * scale;
        let max_lines = ((area.h + 4.0 * scale) / step).floor() as usize;
        let mut buffer = std::mem::take(&mut self.fitted);
        wrap_rows(
            text,
            area.w,
            scale,
            max_lines.min(limit),
            &mut buffer,
            |index, line| {
                let row = Rect::new(area.x, area.y + step * index as f32, area.w, step);
                self.draw_text(layout, row, 1.0, line, color);
            },
        );
        self.fitted = buffer;
    }

    fn line(&mut self, layout: Layout, area: Rect, scale: f32, text: &str, color: [f32; 4]) {
        let (_, measured_scale) = layout.text_scale(scale);
        let mut buffer = std::mem::take(&mut self.fitted);
        let shown = text::fit_into(text, area.w, measured_scale, &mut buffer);
        self.draw_text(layout, area, scale, shown, color);
        self.fitted = buffer;
    }

    fn draw_text(&mut self, layout: Layout, area: Rect, scale: f32, text: &str, color: [f32; 4]) {
        let (pixels, measured_scale) = layout.text_scale(scale);
        let line_top = area.y + ((area.h - 8.0 * measured_scale) * 0.5).max(0.0);
        self.atlas.push_text_px(
            &mut self.vertices,
            self.extent,
            layout.pixel([area.x, line_top]).map(f32::round),
            pixels,
            text,
            color,
        );
    }

    fn surface(&mut self, layout: Layout, rect: Rect, edge: [f32; 4], fill: [f32; 4]) {
        self.rect(layout, rect, edge);
        self.rect(layout, rect.inset(1.0), fill);
    }

    fn rect(&mut self, layout: Layout, rect: Rect, color: [f32; 4]) {
        push_rect_px(
            &mut self.vertices,
            self.extent,
            layout.pixel_rect(rect),
            color,
        );
    }
}

struct Form<'a> {
    title: &'static str,
    prompt: &'static str,
    label: &'static str,
    error_title: &'static str,
    hint: &'static str,
    field: &'a PathField,
}

fn field_text_area(rect: Rect) -> Rect {
    Rect::new(rect.x + 6.0, rect.y + 2.0, rect.w - 12.0, rect.h - 4.0)
}

fn button_text_slots(rect: Rect, shortcut: &str, scale: f32) -> (Rect, Rect) {
    let inset = rect.inset(8.0);
    let shortcut_width = measure(shortcut, scale)[0];
    let shortcut_slot = Rect::new(
        inset.right() - shortcut_width,
        inset.y,
        shortcut_width,
        inset.h,
    );
    let label_slot = Rect::new(
        inset.x,
        inset.y,
        (shortcut_slot.x - inset.x - 8.0).max(0.0),
        inset.h,
    );
    (label_slot, shortcut_slot)
}

fn button_label_scale(layout: Layout, slot: Rect, label: &str) -> f32 {
    let (small, _) = layout.text_scale(1.0);
    let (large, large_units) = layout.text_scale(2.0);
    let [width, height] = measure(label, 1.0);
    let pixels_per_unit = large / large_units;
    let available = (slot.w / width).min(slot.h / height) * pixels_per_unit;
    // A fractional display scale can leave room for a whole-pixel size
    // between the large and small roles.
    available.floor().clamp(small, large) / pixels_per_unit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_project_and_its_shortcut_have_distinct_fitted_slots() {
        let button = PROJECT_BUTTONS
            .iter()
            .find(|item| item.action == Action::Close)
            .unwrap();
        for width in [76.0, 145.0, 172.0] {
            let rect = Rect::new(100.0, 60.0, width, 34.0);
            let (label, shortcut) = button_text_slots(rect, button.shortcut, 1.0);
            let shown = fit(button.label, label.w, 1.0);
            assert!(label.x + measure(&shown, 1.0)[0] + 8.0 <= shortcut.x);
            assert!(shortcut.right() < rect.right());
        }
        let layout = Layout::for_window((780, 460), (780, 460), 1.25);
        let rect = layout.button_rect(&Screen::Home, Action::ShowRecent);
        let (_, detail) = layout.text_scale(1.0);
        let (slot, _) = button_text_slots(rect, "R", detail);
        let size = button_label_scale(layout, slot, "Recent Projects");
        assert_eq!(layout.text_scale(size).0, 2.0);
    }

    #[test]
    fn the_opaque_surface_palette_preserves_text_and_focus_contrast() {
        let luminance = |color: [f32; 4]| {
            color[..3]
                .iter()
                .zip([0.2126, 0.7152, 0.0722])
                .map(|(&channel, weight)| {
                    let linear = if channel <= 0.04045 {
                        channel / 12.92
                    } else {
                        ((channel + 0.055) / 1.055).powf(2.4)
                    };
                    weight * linear
                })
                .sum::<f32>()
        };
        for (ink, surface) in [
            (PAPER, PANEL),
            (MUTED, PANEL),
            (PAPER, PRESSED),
            (MUTED, HOVERED),
            (ACCENT, PRESSED),
            (DISABLED, PANEL),
            (ERROR, PANEL),
        ] {
            assert!((luminance(ink) + 0.05) / (luminance(surface) + 0.05) >= 4.5);
        }
    }
}
