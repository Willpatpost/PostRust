//! Editor chrome geometry in logical units with one drawable/point transform.

use super::{Action, Hub, Screen, TRANSFORM_GROUPS, TransformGroup};

const MIN_WIDTH: f32 = 460.0;
const MIN_HEIGHT: f32 = 320.0;
const MARGIN: f32 = 20.0;
const GAP: f32 = 8.0;

/// The outliner's visible row cap (the ladder's step 3): the
/// non-compact panel reserves a row per slot (the compact panel
/// keeps its single row — its own shape). The derivation emits at
/// most this many rows — the honest UI bound beside the data
/// bound (the forest law and the 2^16 count ceiling bound the
/// document; the PANEL bounds what renders).
pub(super) const OUTLINER_ROWS: usize = 6;

/// The outliner's indent cap: the visual indent a row's depth buys
/// (one step per parent-chain link) stops here — an honest UI
/// bound beside the data bound (a legal chain may be 65,535 deep;
/// the row identity stays the object's stable id either way).
const OUTLINER_INDENT_CAP: u32 = 8;

#[derive(Clone, Copy, Debug)]
pub(in crate::app::hub) struct Rect {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
}

impl Rect {
    pub(super) const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub(super) fn right(self) -> f32 {
        self.x + self.w
    }

    pub(super) fn bottom(self) -> f32 {
        self.y + self.h
    }

    #[cfg(test)]
    pub(in crate::app::hub) fn center(self) -> [f32; 2] {
        [self.x + self.w * 0.5, self.y + self.h * 0.5]
    }

    pub(super) fn contains(self, [x, y]: [f32; 2]) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub(super) fn inset(self, amount: f32) -> Self {
        Self::new(
            self.x + amount,
            self.y + amount,
            (self.w - 2.0 * amount).max(0.0),
            (self.h - 2.0 * amount).max(0.0),
        )
    }
}

#[derive(Clone, Copy)]
pub(in super::super) struct Layout {
    pub(super) extent: (u32, u32),
    canvas: Rect,
    pixels: [f32; 2],
}

impl Layout {
    #[cfg(test)]
    pub(in super::super) fn new(extent: (u32, u32)) -> Self {
        Self::for_window(extent, extent, 1.0)
    }

    pub(in super::super) fn for_window(
        extent: (u32, u32),
        logical: (u32, u32),
        content_scale: f32,
    ) -> Self {
        if extent.0 == 0 || extent.1 == 0 || logical.0 == 0 || logical.1 == 0 {
            return Self {
                extent,
                canvas: Rect::new(0.0, 0.0, 0.0, 0.0),
                pixels: [0.0, 0.0],
            };
        }
        let width = logical.0 as f32;
        let height = logical.1 as f32;
        let scale = (width / MIN_WIDTH)
            .min(height / MIN_HEIGHT)
            .min(content_scale);
        let canvas = Rect::new(0.0, 0.0, width / scale, height / scale);
        Self {
            extent,
            canvas,
            pixels: [extent.0 as f32 / canvas.w, extent.1 as f32 / canvas.h],
        }
    }

    pub(super) fn canvas(self) -> Rect {
        self.canvas
    }

    pub(super) fn valid(self) -> bool {
        self.canvas.w > 0.0
    }

    pub(super) fn pixel(self, [x, y]: [f32; 2]) -> [f32; 2] {
        [x * self.pixels[0], y * self.pixels[1]]
    }

    pub(super) fn pixel_rect(self, rect: Rect) -> [f32; 4] {
        let [x, y] = self.pixel([rect.x, rect.y]).map(f32::round);
        let [right, bottom] = self.pixel([rect.right(), rect.bottom()]).map(f32::round);
        [x, y, right - x, bottom - y]
    }

    /// Use whole drawable pixels for bitmap glyphs at readable sizes. A
    /// sub-pixel fallback keeps the last-resort miniature layout accessible.
    /// Returns the drawable scale and its conservative size in layout units.
    pub(super) fn text_scale(self, scale: f32) -> (f32, f32) {
        let density = self.pixels[0].min(self.pixels[1]);
        let physical = scale * density;
        let snapped = if physical >= 1.0 {
            physical.round()
        } else {
            physical
        };
        (snapped, snapped / density)
    }

    fn point(self, logical: (u32, u32), [x, y]: [f32; 2]) -> Option<[f32; 2]> {
        if !self.valid() || logical.0 == 0 || logical.1 == 0 {
            return None;
        }
        let point = [
            (x * self.extent.0 as f32 / logical.0 as f32).floor(),
            (y * self.extent.1 as f32 / logical.1 as f32).floor(),
        ];
        Some(point)
    }

    fn hit(self, rect: Rect, point: [f32; 2]) -> bool {
        let [x, y, w, h] = self.pixel_rect(rect);
        Rect::new(x, y, w, h).contains(point)
    }

    pub(super) fn hub_card(self) -> Rect {
        let width = (self.canvas.w - 40.0).min(744.0);
        Rect::new(
            (self.canvas.w - width) * 0.5,
            (self.canvas.h - 308.0) * 0.5,
            width,
            308.0,
        )
    }

    pub(super) fn editor_header(self) -> Rect {
        Rect::new(0.0, 0.0, self.canvas.w, 104.0)
    }

    pub(super) fn editor_status(self) -> Rect {
        Rect::new(0.0, self.canvas.h - 38.0, self.canvas.w, 38.0)
    }

    pub(super) fn compact_editor(self) -> bool {
        self.canvas.w < 640.0 || self.canvas.h < 400.0
    }

    /// NAV-3 (the pr288 MEDIUM's witness): the outliner panel's rect
    /// — module-tree visibility for the run loop's battery (the
    /// chrome-over-wheel fixture point).
    pub(in crate::app::hub) fn outliner(self) -> Rect {
        if self.compact_editor() {
            let inspector = self.inspector();
            Rect::new(inspector.x, 110.0, inspector.w, 42.0)
        } else {
            let width = (self.canvas.w * 0.225).clamp(128.0, 240.0);
            // The panel reserves a slot per visible row (the
            // ladder's step 3): the heading plus the row window.
            Rect::new(MARGIN, 112.0, width, 40.0 + OUTLINER_ROWS as f32 * 28.0)
        }
    }

    /// One outliner row's band (the ladder's step 3): the full
    /// panel-width slot at `index` — the hit target stays the whole
    /// band regardless of the row's indentation (the CONTENT
    /// indents, never the target). Row 0 keeps the M3 geometry.
    pub(super) fn outliner_row(self, index: usize) -> Rect {
        let panel = self.outliner();
        let (top, height) = if self.compact_editor() {
            (22.0, 16.0)
        } else {
            (40.0, 28.0)
        };
        Rect::new(
            panel.x + 8.0,
            panel.y + top + index as f32 * height,
            panel.w - 16.0,
            height,
        )
    }

    /// The outliner's visible row count (the panel's own shape):
    /// the reserved window non-compact, the single row compact.
    pub(in super::super) fn outliner_row_count(self) -> usize {
        if self.compact_editor() {
            1
        } else {
            OUTLINER_ROWS
        }
    }

    /// The content indent one row's depth buys (the ladder's step
    /// 3): `depth × step`, the depth CAPPED — an honest UI bound
    /// (a legal chain may be 65,535 deep; the indent stops at 8).
    pub(super) fn outliner_indent(self, depth: u32) -> f32 {
        depth.min(OUTLINER_INDENT_CAP) as f32 * 12.0
    }

    pub(super) fn inspector(self) -> Rect {
        let width = (self.canvas.w * 0.275).clamp(156.0, 272.0);
        let (top, height) = if self.compact_editor() {
            (156.0, 122.0)
        } else {
            (112.0, 172.0)
        };
        Rect::new(self.canvas.w - width - MARGIN, top, width, height)
    }

    /// NAV-3: module-tree visibility — the run loop's battery
    /// presses this field to begin an inspector entry (the F-key
    /// ownership witness).
    pub(in crate::app::hub) fn inspector_field(self, axis: usize) -> Rect {
        let panel = self.inspector();
        let (top, step, height) = if self.compact_editor() {
            (46.0, 18.0, 16.0)
        } else {
            (60.0, 28.0, 24.0)
        };
        Rect::new(
            panel.x + 30.0,
            panel.y + top + axis as f32 * step,
            panel.w - 42.0,
            height,
        )
    }

    /// The parent id-entry's field (the ladder's step 3): the
    /// panel's FIRST non-f32 row — its own slot BELOW the three
    /// numeric fields, with its label space beside it (the full
    /// "Parent" name in the label column, so the field sits
    /// narrower and visually distinct from the axis rows: never a
    /// fourth transform group).
    pub(super) fn inspector_parent_field(self) -> Rect {
        let panel = self.inspector();
        let (top, height) = if self.compact_editor() {
            (100.0, 16.0)
        } else {
            (144.0, 24.0)
        };
        Rect::new(panel.x + 62.0, panel.y + top, panel.w - 74.0, height)
    }

    /// The parent field's LABEL region (the full word, unlike the
    /// single-character axis labels).
    pub(super) fn inspector_parent_label(self) -> Rect {
        let field = self.inspector_parent_field();
        Rect::new(self.inspector().x + 12.0, field.y, 48.0, field.h)
    }

    pub(super) fn inspector_group(self, index: usize) -> Rect {
        let panel = self.inspector();
        let (top, height) = if self.compact_editor() {
            (23.0, 19.0)
        } else {
            (28.0, 24.0)
        };
        split(
            Rect::new(panel.x + 8.0, panel.y + top, panel.w - 16.0, height),
            TRANSFORM_GROUPS.len(),
            index,
        )
    }

    pub(super) fn path(self) -> Rect {
        let card = self.hub_card();
        Rect::new(card.x + 16.0, card.y + 106.0, card.w - 32.0, 40.0)
    }

    pub(super) fn play_status(self) -> Rect {
        Rect::new(
            MARGIN,
            16.0,
            (self.canvas.w - 2.0 * MARGIN).min(760.0),
            101.0,
        )
    }

    fn toolbar(self, slots: usize, slot: usize, y: f32, limit: f32) -> Rect {
        split(
            Rect::new(MARGIN, y, (self.canvas.w - 2.0 * MARGIN).min(limit), 34.0),
            slots,
            slot,
        )
    }

    pub(in crate::app::hub) fn button_rect(self, screen: &Screen, action: Action) -> Rect {
        let card = self.hub_card();
        let left = card.x + 16.0;
        let width = card.w - 32.0;
        let form_slot =
            |slots, slot| split(Rect::new(left, card.y + 157.0, width, 36.0), slots, slot);
        match screen {
            Screen::Home => {
                let slot = match action {
                    Action::Choose(super::ProjectChoice::New) => 0,
                    Action::Choose(super::ProjectChoice::Open) => 1,
                    Action::ShowRecent => 2,
                    Action::ShowSettings => 3,
                    Action::ShowGuides => 4,
                    _ => 5,
                };
                let row = Rect::new(left, card.y + 94.0 + 54.0 * (slot / 2) as f32, width, 44.0);
                split(row, 2, slot % 2)
            }
            Screen::Path { .. } => form_slot(3, form_index(action)),
            Screen::Settings(_) => form_slot(
                4,
                match action {
                    Action::Confirm => 0,
                    Action::Browse => 1,
                    Action::ResetProjectDirectory => 2,
                    _ => 3,
                },
            ),
            Screen::Guides => Rect::new(left, card.y + 258.0, 106.0, 34.0),
            Screen::Recent { .. } => match action {
                Action::OpenRecent(slot) | Action::RemoveRecent(slot) => {
                    let y = card.y + 74.0 + slot as f32 * 41.0;
                    let remove_width = 114.0;
                    if matches!(action, Action::OpenRecent(_)) {
                        Rect::new(left, y, width - remove_width - GAP, 34.0)
                    } else {
                        Rect::new(left + width - remove_width, y, remove_width, 34.0)
                    }
                }
                _ => split(
                    Rect::new(left, card.y + 246.0, width, 34.0),
                    3,
                    match action {
                        Action::Back => 0,
                        Action::PreviousRecentPage => 1,
                        _ => 2,
                    },
                ),
            },
            Screen::Project(state) if state.import.is_some() => form_slot(3, form_index(action)),
            Screen::Project(state) if state.bind.is_some() => form_slot(
                2,
                match action {
                    Action::ConfirmBind => 0,
                    _ => 1,
                },
            ),
            Screen::Project(state) if state.play.is_some() => self.toolbar(
                4,
                match action {
                    Action::Pause => 0,
                    Action::Step => 1,
                    Action::Stop => 2,
                    _ => 3,
                },
                self.canvas.h - 52.0,
                self.canvas.w,
            ),
            Screen::Project(_) => {
                let slot = match action {
                    Action::Save => 0,
                    Action::CreateObject => 1,
                    Action::DuplicateObject => 2,
                    Action::DeleteObject => 3,
                    Action::Import => 4,
                    Action::Play => 5,
                    Action::Close => 6,
                    _ => 7,
                };
                let weights = [64.0, 74.0, 102.0, 76.0, 82.0, 64.0, 98.0, 64.0];
                let factor = ((self.canvas.w - 2.0 * MARGIN).min(740.0) - 7.0 * GAP)
                    / weights.iter().sum::<f32>();
                let x = MARGIN + weights[..slot].iter().sum::<f32>() * factor + slot as f32 * GAP;
                Rect::new(x, 60.0, weights[slot] * factor, 34.0)
            }
        }
    }

    pub(in super::super) fn button_at(
        self,
        hub: &Hub,
        logical: (u32, u32),
        position: [f32; 2],
    ) -> Option<Action> {
        let point = self.point(logical, position)?;
        hub.buttons()
            .find(|button| {
                hub.button_enabled(button.action)
                    && self.hit(self.button_rect(&hub.screen, button.action), point)
            })
            .map(|button| button.action)
    }

    pub(in super::super) fn path_at(
        self,
        hub: &Hub,
        logical: (u32, u32),
        position: [f32; 2],
    ) -> bool {
        let visible = matches!(hub.screen, Screen::Path { .. } | Screen::Settings(_))
            || matches!(&hub.screen, Screen::Project(state) if state.import.is_some() || state.bind.is_some());
        visible
            && self
                .point(logical, position)
                .is_some_and(|point| self.hit(self.path(), point))
    }

    pub(in super::super) fn outliner_row_at(
        self,
        logical: (u32, u32),
        position: [f32; 2],
    ) -> Option<usize> {
        let point = self.point(logical, position)?;
        (0..self.outliner_row_count()).find(|&index| self.hit(self.outliner_row(index), point))
    }

    pub(in super::super) fn inspector_field_at(
        self,
        logical: (u32, u32),
        position: [f32; 2],
    ) -> Option<usize> {
        let point = self.point(logical, position)?;
        (0..3).find(|&axis| self.hit(self.inspector_field(axis), point))
    }

    /// Whether the press lands in the parent id-entry's field (the
    /// ladder's step 3 — the press begins the parent entry; the
    /// label region is not a target, the field alone is).
    pub(in super::super) fn inspector_parent_field_at(
        self,
        logical: (u32, u32),
        position: [f32; 2],
    ) -> bool {
        self.point(logical, position)
            .is_some_and(|point| self.hit(self.inspector_parent_field(), point))
    }

    pub(in super::super) fn has_outliner(self) -> bool {
        self.valid()
    }

    pub(in super::super) fn inspector_group_at(
        self,
        logical: (u32, u32),
        position: [f32; 2],
    ) -> Option<TransformGroup> {
        let point = self.point(logical, position)?;
        TRANSFORM_GROUPS
            .into_iter()
            .enumerate()
            .find_map(|(index, group)| {
                self.hit(self.inspector_group(index), point)
                    .then_some(group)
            })
    }

    pub(in super::super) fn has_inspector(self) -> bool {
        self.valid()
    }

    pub(in super::super) fn chrome_at(
        self,
        hub: &Hub,
        logical: (u32, u32),
        position: [f32; 2],
    ) -> bool {
        let Some(point) = self.point(logical, position) else {
            return false;
        };
        match &hub.screen {
            Screen::Project(state)
                if state.import.is_some() || state.bind.is_some() || state.play.is_some() =>
            {
                true
            }
            Screen::Project(_) => [
                self.editor_header(),
                self.editor_status(),
                self.outliner(),
                self.inspector(),
            ]
            .into_iter()
            .any(|rect| self.hit(rect, point)),
            _ => self.button_at(hub, logical, position).is_some(),
        }
    }
}

fn form_index(action: Action) -> usize {
    match action {
        Action::Confirm | Action::ConfirmImport => 0,
        Action::Browse => 1,
        _ => 2,
    }
}

fn split(row: Rect, count: usize, slot: usize) -> Rect {
    let width = (row.w - (count - 1) as f32 * GAP) / count as f32;
    Rect::new(row.x + slot as f32 * (width + GAP), row.y, width, row.h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::hub::ProjectChoice;

    #[test]
    fn home_controls_and_panels_stay_inside_at_compact_wide_and_scaled_sizes() {
        for (extent, logical, content_scale) in [
            ((780, 460), (780, 460), 1.0),
            ((1440, 900), (1440, 900), 1.0),
            ((560, 320), (560, 320), 1.0),
            ((390, 230), (390, 230), 1.0),
            ((900, 400), (560, 320), 1.0),
            ((780, 460), (780, 460), 1.25),
            ((780, 460), (780, 460), 1.5),
            ((1920, 1008), (1920, 1008), 2.0),
        ] {
            let layout = Layout::for_window(extent, logical, content_scale);
            let screen = Screen::Home;
            for action in [
                Action::Choose(ProjectChoice::New),
                Action::Choose(ProjectChoice::Open),
                Action::ShowRecent,
                Action::ShowSettings,
                Action::ShowGuides,
                Action::Quit,
            ] {
                let rect = layout.button_rect(&screen, action);
                let px = layout.pixel_rect(rect);
                assert!(px[0] >= 0.0 && px[0] + px[2] <= extent.0 as f32);
                assert!(px[1] >= 0.0 && px[1] + px[3] <= extent.1 as f32);
            }
            assert!(
                layout.outliner().right() < layout.inspector().x
                    || layout.outliner().bottom() < layout.inspector().y
            );
            assert!(layout.inspector().bottom() < layout.editor_status().y);
            assert!(layout.inspector_field(2).bottom() <= layout.inspector().bottom());
            // The ladder's step 3: the parent id-entry sits BELOW the
            // three numeric fields, inside the panel, with its label
            // beside it (never a fourth transform group's slot).
            let parent = layout.inspector_parent_field();
            assert!(layout.inspector_field(2).bottom() <= parent.y);
            assert!(parent.bottom() <= layout.inspector().bottom());
            assert!(layout.inspector_parent_label().right() <= parent.x);
            // The outliner's row window: every visible row's band sits
            // inside the panel, and the panel stays above the status
            // bar (the reserved slots are panel background when the
            // forest is shorter than the window).
            let outliner = layout.outliner();
            for index in 0..layout.outliner_row_count() {
                let row = layout.outliner_row(index);
                assert!(outliner.y < row.y && row.bottom() <= outliner.bottom());
            }
            assert!(outliner.bottom() < layout.editor_status().y);
            let inspector = layout.inspector();
            let mut previous_right = inspector.x;
            for index in 0..TRANSFORM_GROUPS.len() {
                let group = layout.inspector_group(index);
                assert!(previous_right < group.x && group.right() < inspector.right());
                assert!(inspector.y < group.y && group.bottom() < layout.inspector_field(0).y);
                previous_right = group.right();
            }
        }
    }

    #[test]
    fn logical_pointer_keeps_the_same_target_with_asymmetric_pixel_density() {
        let layout = Layout::for_window((1560, 575), (780, 460), 1.0);
        assert_eq!(layout.outliner_row_at((780, 460), [100.0, 165.0]), Some(0));
        assert_eq!(
            layout.inspector_field_at((780, 460), [650.0, 208.0]),
            Some(1)
        );
        assert_eq!(layout.inspector_field_at((780, 460), [550.0, 208.0]), None);
        assert_eq!(
            Layout::new((0, 320)).outliner_row_at((780, 460), [100.0, 165.0]),
            None
        );
        // The ladder's step 3: the row bands hit by INDEX (the
        // second visible row is its own target), and the parent
        // field's press target is the field alone.
        assert_eq!(layout.outliner_row_at((780, 460), [100.0, 193.0]), Some(1));
        assert_eq!(
            layout.outliner_row_at((780, 460), [100.0, 330.0]),
            None,
            "below the reserved window no row hits"
        );
        assert!(layout.inspector_parent_field_at((780, 460), [640.0, 266.0]));
        assert!(!layout.inspector_parent_field_at((780, 460), [550.0, 266.0]));
        // Windows can report physical pixels as points while asking the app
        // to scale content. At 125% this size stacks the project panels.
        let windows = Layout::for_window((780, 460), (780, 460), 1.25);
        assert_eq!(windows.pixel([20.0, 104.0]), [25.0, 130.0]);
        assert_eq!(windows.outliner_row_at((780, 460), [600.0, 175.0]), Some(0));
        assert_eq!(windows.outliner_row_at((780, 460), [100.0, 165.0]), None);
        assert_eq!(
            windows.inspector_field_at((780, 460), [650.0, 286.0]),
            Some(1)
        );
    }
}
