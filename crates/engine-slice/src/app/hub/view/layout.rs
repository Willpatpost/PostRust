//! Editor chrome geometry in logical units with one drawable/point transform.

use crate::app::inspector::TransformGroup;

use super::{Action, Hub, Screen};

const MIN_WIDTH: f32 = 460.0;
const MIN_HEIGHT: f32 = 320.0;
const MARGIN: f32 = 20.0;
const GAP: f32 = 8.0;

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

    /// The rect's center point — the pointer battery's press
    /// position for a button (the hit tests resolve the same rect).
    #[cfg(test)]
    pub(in crate::app::hub) fn center(self) -> [f32; 2] {
        [self.x + self.w / 2.0, self.y + self.h / 2.0]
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
        Self::for_window(extent, extent)
    }

    pub(in super::super) fn for_window(extent: (u32, u32), logical: (u32, u32)) -> Self {
        if extent.0 == 0 || extent.1 == 0 || logical.0 == 0 || logical.1 == 0 {
            return Self {
                extent,
                canvas: Rect::new(0.0, 0.0, 0.0, 0.0),
                pixels: [0.0, 0.0],
            };
        }
        let width = logical.0 as f32;
        let height = logical.1 as f32;
        let scale = (width / MIN_WIDTH).min(height / MIN_HEIGHT).min(1.0);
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

    pub(super) fn outliner(self) -> Rect {
        if self.compact_editor() {
            let inspector = self.inspector();
            Rect::new(inspector.x, 112.0, inspector.w, 50.0)
        } else {
            let width = (self.canvas.w * 0.225).clamp(128.0, 240.0);
            Rect::new(MARGIN, 112.0, width, 78.0)
        }
    }

    pub(super) fn outliner_row(self) -> Rect {
        let panel = self.outliner();
        let (top, height) = if self.compact_editor() {
            (26.0, 20.0)
        } else {
            (40.0, 28.0)
        };
        Rect::new(panel.x + 8.0, panel.y + top, panel.w - 16.0, height)
    }

    pub(super) fn inspector(self) -> Rect {
        let width = (self.canvas.w * 0.275).clamp(156.0, 272.0);
        let (top, height) = if self.compact_editor() {
            (168.0, 110.0)
        } else {
            (112.0, 148.0)
        };
        Rect::new(self.canvas.w - width - MARGIN, top, width, height)
    }

    pub(super) fn inspector_field(self, axis: usize) -> Rect {
        let panel = self.inspector();
        let (top, step, height) = if self.compact_editor() {
            (38.0, 21.0, 18.0)
        } else {
            (40.0, 28.0, 24.0)
        };
        Rect::new(
            panel.x + 30.0,
            panel.y + top + axis as f32 * step,
            panel.w - 42.0,
            height,
        )
    }

    /// The inspector's transform-group selector (the schema
    /// ladder's step 2, re-ported into the reflowed panel): one row
    /// of three slots under the panel heading, naming the triple
    /// the fields below address — Move (the translation, the M3
    /// working-edit flow), Turn (the rotation), Size (the scale).
    /// The hit test and the rendering share this geometry; the
    /// launch row sits between the heading's ink and the
    /// battery-pinned field rects (which keep their pitch).
    pub(super) fn inspector_group(self, group: TransformGroup) -> Rect {
        let panel = self.inspector();
        let (top, height) = if self.compact_editor() {
            (26.0, 12.0)
        } else {
            (24.0, 14.0)
        };
        let slot = match group {
            TransformGroup::Translation => 0.0,
            TransformGroup::Rotation => 1.0,
            TransformGroup::Scale => 2.0,
        };
        let width = (panel.w - 24.0) / 3.0;
        Rect::new(
            panel.x + 12.0 + slot * width,
            panel.y + top,
            width - 2.0,
            height,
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
                    Action::Import => 1,
                    Action::Play => 2,
                    Action::Close => 3,
                    _ => 4,
                };
                let weights = [70.0, 88.0, 70.0, 94.0, 70.0];
                let factor = ((self.canvas.w - 2.0 * MARGIN).min(740.0) - 4.0 * GAP)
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
            || matches!(&hub.screen, Screen::Project(state) if state.import.is_some());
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
        self.hit(self.outliner_row(), self.point(logical, position)?)
            .then_some(0)
    }

    pub(in super::super) fn inspector_field_at(
        self,
        logical: (u32, u32),
        position: [f32; 2],
    ) -> Option<usize> {
        let point = self.point(logical, position)?;
        (0..3).find(|&axis| self.hit(self.inspector_field(axis), point))
    }

    /// The inspector GROUP-SELECTOR slot a pointer press hits —
    /// `None` off the selector row (the schema ladder's step 2: the
    /// slots name the transform group the fields address).
    pub(in super::super) fn inspector_group_at(
        self,
        logical: (u32, u32),
        position: [f32; 2],
    ) -> Option<TransformGroup> {
        let point = self.point(logical, position)?;
        [
            TransformGroup::Translation,
            TransformGroup::Rotation,
            TransformGroup::Scale,
        ]
        .into_iter()
        .find(|&group| self.hit(self.inspector_group(group), point))
    }

    pub(in super::super) fn has_outliner(self) -> bool {
        self.valid()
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
            Screen::Project(state) if state.import.is_some() || state.play.is_some() => true,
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
        for (extent, logical) in [
            ((780, 460), (780, 460)),
            ((1440, 900), (1440, 900)),
            ((560, 320), (560, 320)),
            ((390, 230), (390, 230)),
            ((900, 400), (560, 320)),
        ] {
            let layout = Layout::for_window(extent, logical);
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
            // The group-selector row (the ladder's step 2): every
            // slot stays inside the panel, below the heading's ink
            // (the heading's 18-unit row centers 8-unit text, so its
            // ink ends 5 units in), and clear of the first field —
            // the battery-pinned field pitch is untouched.
            for group in [
                TransformGroup::Translation,
                TransformGroup::Rotation,
                TransformGroup::Scale,
            ] {
                let slot = layout.inspector_group(group);
                assert!(slot.x >= layout.inspector().x + 12.0);
                assert!(slot.right() <= layout.inspector().right() - 12.0);
                assert!(slot.y >= layout.inspector().y + 22.0);
                assert!(slot.bottom() <= layout.inspector_field(0).y);
            }
        }
    }

    #[test]
    fn logical_pointer_keeps_the_same_target_with_asymmetric_pixel_density() {
        let layout = Layout::for_window((1560, 575), (780, 460));
        assert_eq!(layout.outliner_row_at((780, 460), [100.0, 165.0]), Some(0));
        assert_eq!(
            layout.inspector_field_at((780, 460), [650.0, 193.0]),
            Some(1)
        );
        assert_eq!(layout.inspector_field_at((780, 460), [550.0, 193.0]), None);
        assert_eq!(
            Layout::new((0, 320)).outliner_row_at((780, 460), [100.0, 165.0]),
            None
        );
    }
}
