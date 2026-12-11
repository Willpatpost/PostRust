use engine_shell::Keycode;

use super::view::Layout;
use super::{Action, Hub, KeyRoute, PlayPhase, Screen};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FocusTarget {
    Path,
    Outliner,
    Axis(usize),
    Button(Action),
}

impl Hub {
    pub(super) fn path_focused(&self) -> bool {
        self.has_path_field() && matches!(self.keyboard_focus, None | Some(FocusTarget::Path))
    }

    /// The form's field retakes keyboard focus when the form
    /// survives its action — a picker cancel or error, or a refused
    /// confirm, all leave the field editable. The press that opened
    /// the picker or pressed the button left keyboard focus on the
    /// BUTTON, and `path_focused` is false while it stays there, so
    /// text input would stop until the field is clicked again.
    pub(super) fn refocus_path_field(&mut self) {
        if self.has_path_field() {
            self.keyboard_focus = Some(FocusTarget::Path);
        }
    }

    fn has_path_field(&self) -> bool {
        matches!(self.screen, Screen::Path { .. } | Screen::Settings(_))
            || matches!(&self.screen, Screen::Project(state) if state.import.is_some())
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
            && state.play.is_none()
        {
            if layout.has_outliner() {
                targets.push(FocusTarget::Outliner);
            }
            if layout.has_inspector() && state.outliner.selected().is_some() {
                targets.extend((0..3).map(FocusTarget::Axis));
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
                Some(FocusTarget::Outliner) if layout.has_outliner() => {
                    return KeyRoute::ActivateOutliner;
                }
                Some(FocusTarget::Axis(axis)) if layout.has_inspector() => {
                    return KeyRoute::ActivateAxis(axis);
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
