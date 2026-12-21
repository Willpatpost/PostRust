use engine_shell::Keycode;

use super::view::{Layout, TRANSFORM_GROUPS};
use super::{Action, Hub, KeyRoute, PlayPhase, Screen, TransformGroup};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FocusTarget {
    Path,
    /// One outliner row (the ladder's step 3): the visible row's
    /// INDEX in the derived forest order — the row's identity is
    /// the object's stable id, which the press decision resolves.
    Outliner(usize),
    Group(TransformGroup),
    Axis(usize),
    /// The inspector's parent id-entry (the ladder's step 3) —
    /// the panel's first non-f32 field.
    ParentField,
    Button(Action),
}

impl Hub {
    pub(super) fn path_focused(&self) -> bool {
        self.has_path_field() && matches!(self.keyboard_focus, None | Some(FocusTarget::Path))
    }

    pub(super) fn refocus_path_field(&mut self) {
        if self.has_path_field() {
            self.keyboard_focus = Some(FocusTarget::Path);
        }
    }

    fn has_path_field(&self) -> bool {
        matches!(self.screen, Screen::Path { .. } | Screen::Settings(_))
            || matches!(&self.screen, Screen::Project(state) if state.import.is_some() || state.bind.is_some())
    }

    pub(super) fn inspector_active(&self) -> bool {
        matches!(&self.screen, Screen::Project(state) if state.inspector.is_active())
    }

    pub(super) fn play_running(&self) -> bool {
        matches!(
            &self.screen,
            Screen::Project(state) if state.play.as_ref().is_some_and(|play| play.phase() == PlayPhase::Running)
        )
    }

    fn tab_focus(&mut self, layout: Layout, backwards: bool) {
        let mut targets = Vec::new();
        if self.has_path_field() {
            targets.push(FocusTarget::Path);
        }
        let actions = self
            .buttons()
            .filter(|button| self.button_enabled(button.action))
            .map(|button| FocusTarget::Button(button.action));
        targets.extend(actions);
        if let Screen::Project(state) = &self.screen
            && state.import.is_none()
            && state.bind.is_none()
            && state.play.is_none()
        {
            if layout.has_outliner() {
                targets.push(FocusTarget::Outliner(0));
            }
            if layout.has_inspector() && state.outliner.selected().is_some() {
                targets.extend(TRANSFORM_GROUPS.map(FocusTarget::Group));
                targets.extend((0..3).map(FocusTarget::Axis));
                targets.push(FocusTarget::ParentField);
            }
        }
        if targets.is_empty() {
            self.keyboard_focus = None;
            return;
        }
        let current = self
            .keyboard_focus
            .or_else(|| self.path_focused().then_some(FocusTarget::Path));
        let position = targets.iter().position(|&target| Some(target) == current);
        let next = match (position, backwards) {
            (Some(index), false) => (index + 1) % targets.len(),
            (Some(index), true) => (index + targets.len() - 1) % targets.len(),
            (None, false) => 0,
            (None, true) => targets.len() - 1,
        };
        self.keyboard_focus = Some(targets[next]);
    }

    pub(super) fn keyboard_route(
        &mut self,
        layout: Layout,
        key: Keycode,
        shortcut: bool,
        backwards: bool,
        repeat: bool,
    ) -> KeyRoute {
        if self.inspector_active() {
            return self.key_route(key, shortcut, repeat);
        }
        let running = self.play_running();
        if !running && key == Keycode::Tab && !shortcut && !repeat {
            self.tab_focus(layout, backwards);
            return KeyRoute::None;
        }
        let activate = matches!(key, Keycode::Return | Keycode::KpEnter)
            || key == Keycode::Space && !self.playing();
        if !running && activate && !shortcut && !repeat {
            match self.keyboard_focus {
                Some(FocusTarget::Button(action))
                    if self.button_enabled(action)
                        && self.buttons().any(|button| button.action == action) =>
                {
                    return KeyRoute::Action(action);
                }
                // (the review's LOW) The activation is bounded by
                // the layout's VISIBLE row window, never by the
                // focus slot alone: a focus naming a row the
                // current layout no longer shows (a press at the
                // launch size, then a resize to the compact panel)
                // activates nothing — the row's id is not derived
                // for an invisible row.
                Some(FocusTarget::Outliner(index))
                    if layout.has_outliner() && index < layout.outliner_row_count() =>
                {
                    return KeyRoute::ActivateOutliner(index);
                }
                Some(FocusTarget::Group(group)) if layout.has_inspector() => {
                    return KeyRoute::ActivateGroup(group);
                }
                Some(FocusTarget::Axis(axis)) if layout.has_inspector() => {
                    return KeyRoute::ActivateAxis(axis);
                }
                Some(FocusTarget::ParentField) if layout.has_inspector() => {
                    return KeyRoute::ActivateParent;
                }
                _ => {}
            }
        }
        if self.has_path_field()
            && !self.path_focused()
            && !matches!(key, Keycode::Escape | Keycode::F3)
        {
            return KeyRoute::None;
        }
        self.key_route(key, shortcut, repeat)
    }
}
