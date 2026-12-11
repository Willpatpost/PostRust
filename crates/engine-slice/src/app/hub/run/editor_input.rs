use engine_shell::{Event, InputState, KeyModifiers, MouseButton, WindowEvent};

use super::super::{Action, FocusTarget, Hub, Screen, edit};
use super::Layout;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Geometry {
    pub extent: (u32, u32),
    pub logical: (u32, u32),
    pub content_scale: f32,
}

impl Geometry {
    fn observe(&mut self, event: &Event) -> bool {
        let Event::Window { win_event, .. } = event else {
            return false;
        };
        let previous = *self;
        match *win_event {
            WindowEvent::Resized(width, height) => {
                let logical = (width.max(0) as u32, height.max(0) as u32);
                if self.extent == self.logical {
                    self.extent = logical;
                }
                self.logical = logical;
            }
            WindowEvent::PixelSizeChanged(width, height) => {
                self.extent = (width.max(0) as u32, height.max(0) as u32);
            }
            _ => {}
        }
        previous != *self
    }

    pub(super) fn layout(self) -> Layout {
        Layout::for_window(self.extent, self.logical, self.content_scale)
    }
}

#[derive(Default)]
pub(super) struct EditorInput {
    seen: usize,
    outcome: edit::EditOutcome,
    pub redraw: bool,
    pub moved: bool,
}

impl EditorInput {
    pub(super) fn begin(&mut self, hub: &mut Hub) {
        self.seen = 0;
        self.redraw = false;
        self.moved = false;
        if let Screen::Project(state) = &mut hub.screen {
            state.edit.begin_input_frame();
        }
    }

    fn target(hub: &Hub, geometry: Geometry, point: [f32; 2]) -> Option<FocusTarget> {
        let layout = geometry.layout();
        if let Some(action) = layout.button_at(hub, geometry.logical, point) {
            return Some(FocusTarget::Button(action));
        }
        if layout.path_at(hub, geometry.logical, point) {
            return Some(FocusTarget::Path);
        }
        if let Screen::Project(state) = &hub.screen
            && state.play.is_none()
            && state.import.is_none()
        {
            if state.outliner.selected().is_some() {
                if let Some(group) = layout.inspector_group_at(geometry.logical, point) {
                    return Some(FocusTarget::Group(group));
                }
                if let Some(axis) = layout.inspector_field_at(geometry.logical, point) {
                    return Some(FocusTarget::Axis(axis));
                }
            }
            if layout.outliner_row_at(geometry.logical, point).is_some() {
                return Some(FocusTarget::Outliner);
            }
        }
        None
    }

    /// UI routing and world edges share the event's geometry and live screen.
    /// Only a chrome press is filtered. A world drag still receives its release
    /// over a panel, and a subsequent action observes the completed edit.
    pub(super) fn observe(
        &mut self,
        event: &Event,
        input: &mut InputState,
        mut geometry: Geometry,
        hub: &mut Hub,
        clipboard_text: &impl Fn() -> Result<String, String>,
    ) -> Geometry {
        self.redraw |= geometry.observe(event);
        let mut consumed_press = None;
        if let Event::MouseButtonDown {
            mouse_btn: MouseButton::Left,
            x,
            y,
            ..
        } = event
        {
            let point = [*x, *y];
            let target = Self::target(hub, geometry, point);
            if geometry.layout().chrome_at(hub, geometry.logical, point) {
                consumed_press = input.input_edges().len().checked_sub(1);
            }
            hub.keyboard_focus = target;
            hub.hovered = target;
            if matches!(hub.screen, Screen::Project(_)) {
                let field = match target {
                    Some(FocusTarget::Axis(axis)) => Some(axis),
                    _ => None,
                };
                let row = (target == Some(FocusTarget::Outliner)).then_some(0);
                let group = match target {
                    Some(FocusTarget::Group(group)) => Some(group),
                    _ => None,
                };
                hub.drive_project_press(field, row, group, input);
            }
            hub.pressed = match target {
                Some(FocusTarget::Button(action)) => Some(action),
                _ => None,
            };
            self.redraw = true;
        }

        self.apply_world_edges(input, geometry, hub, consumed_press);

        match event {
            Event::MouseButtonDown {
                mouse_btn: MouseButton::Right,
                ..
            } if hub.play_running() => {
                hub.apply(Action::Pause);
                self.redraw = true;
            }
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
                let shifted = keymod.intersects(KeyModifiers::LSHIFTMOD | KeyModifiers::RSHIFTMOD);
                let route = hub.keyboard_route(geometry.layout(), *key, shortcut, shifted, *repeat);
                hub.drive_key(route, input, clipboard_text);
                self.redraw = true;
            }
            Event::TextInput { text, .. } => {
                hub.text(text);
                self.redraw = true;
            }
            Event::MouseButtonUp {
                mouse_btn: MouseButton::Left,
                x,
                y,
                ..
            } => {
                let target = Self::target(hub, geometry, [*x, *y]);
                hub.hovered = target;
                if let Some(action) = hub.pressed.take()
                    && target == Some(FocusTarget::Button(action))
                {
                    hub.apply(action);
                }
                self.redraw = true;
            }
            Event::MouseMotion { x, y, .. } => {
                let target = Self::target(hub, geometry, [*x, *y]);
                self.redraw |= target != hub.hovered;
                hub.hovered = target;
            }
            Event::Window {
                win_event: WindowEvent::FocusLost | WindowEvent::Minimized,
                ..
            } => {
                hub.pressed = None;
                hub.hovered = None;
                if let Screen::Project(state) = &mut hub.screen {
                    state.inspector.end();
                    if let Some(play) = state.play.as_mut() {
                        play.clear_pending_input();
                    }
                }
                self.redraw = true;
            }
            _ => {}
        }

        if matches!(hub.screen, Screen::Project(_)) {
            if input.focus_owner().is_none() {
                input.set_focus_owner(Some(edit::VIEWPORT));
            }
        } else {
            input.set_focus_owner(None);
        }
        self.apply_world_edges(input, geometry, hub, None);
        geometry
    }

    fn apply_world_edges(
        &mut self,
        input: &mut InputState,
        geometry: Geometry,
        hub: &mut Hub,
        consumed_press: Option<usize>,
    ) {
        while self.seen < input.input_edges().len() {
            let edge = input.input_edges()[self.seen];
            let index = self.seen;
            self.seen += 1;
            if consumed_press == Some(index) {
                continue;
            }
            if let Screen::Project(state) = &mut hub.screen
                && state.play.is_none()
            {
                let focus = input.focus_owner().or(Some(edit::VIEWPORT));
                let before = state.edit.selected();
                state.edit.apply_edge(
                    &edge,
                    focus,
                    geometry.extent,
                    geometry.logical,
                    &mut self.outcome,
                );
                if before != state.edit.selected() || !self.outcome.commits.is_empty() {
                    state.accept_edit_outcome(&self.outcome);
                    self.redraw = true;
                    self.outcome.commits.clear();
                }
                self.moved |= std::mem::take(&mut self.outcome.translation_moved);
                for drive in self.outcome.drives.drain(..) {
                    match drive {
                        edit::InteractionDrive::Begin => {
                            input.begin_interaction(edit::VIEWPORT);
                        }
                        edit::InteractionDrive::End => {
                            input.end_interaction(edit::VIEWPORT);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::hub::ProjectChoice;
    use crate::app::hub::battery::tests::{pointer_pixel, scratch_root, test_hub};
    use engine_shell::{Keycode, MouseState};

    const LAUNCH: Geometry = Geometry {
        content_scale: 1.0,
        extent: (780, 460),
        logical: (780, 460),
    };

    fn dispatch(
        batch: &mut EditorInput,
        input: &mut InputState,
        geometry: &mut Geometry,
        hub: &mut Hub,
        event: Event,
    ) {
        input.process(&event);
        *geometry = batch.observe(&event, input, *geometry, hub, &|| Ok(String::new()));
    }

    fn button(down: bool, [x, y]: [f32; 2]) -> Event {
        if down {
            Event::MouseButtonDown {
                timestamp: 0,
                window_id: 1,
                which: 0,
                mouse_btn: MouseButton::Left,
                clicks: 1,
                x,
                y,
            }
        } else {
            Event::MouseButtonUp {
                timestamp: 0,
                window_id: 1,
                which: 0,
                mouse_btn: MouseButton::Left,
                clicks: 1,
                x,
                y,
            }
        }
    }

    fn key(key: Keycode, keymod: KeyModifiers) -> Event {
        Event::KeyDown {
            timestamp: 0,
            window_id: 1,
            keycode: Some(key),
            scancode: None,
            keymod,
            repeat: false,
            which: 0,
            raw: 0,
        }
    }

    #[test]
    fn window_geometry_changes_at_the_resize_event() {
        let mut geometry = LAUNCH;
        let resize = |win_event| Event::Window {
            timestamp: 0,
            window_id: 1,
            win_event,
        };
        assert!(geometry.observe(&resize(WindowEvent::Resized(650, 480))));
        assert_eq!(geometry.logical, (650, 480));
        assert_eq!(geometry.extent, (650, 480));
        assert!(geometry.observe(&resize(WindowEvent::PixelSizeChanged(1300, 960))));
        assert_eq!(geometry.logical, (650, 480));
        assert_eq!(geometry.extent, (1300, 960));
        assert!(geometry.observe(&resize(WindowEvent::Resized(560, 320))));
        assert_eq!(geometry.logical, (560, 320));
        assert_eq!(geometry.extent, (1300, 960));
    }

    #[test]
    fn compact_button_after_resize_is_the_same_in_one_or_two_polls() {
        let root = scratch_root();
        for split in [false, true] {
            let mut input = InputState::new();
            let mut batch = EditorInput::default();
            let mut geometry = LAUNCH;
            let mut hub = test_hub(&root);
            let point = [90.0, 120.0];
            assert_eq!(
                geometry.layout().button_at(&hub, geometry.logical, point),
                None
            );
            batch.begin(&mut hub);
            let resize = Event::Window {
                timestamp: 0,
                window_id: 1,
                win_event: WindowEvent::Resized(560, 320),
            };
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, resize);
            if split {
                input.poll();
                batch.begin(&mut hub);
            }
            for event in [button(true, point), button(false, point)] {
                dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
            }
            assert!(matches!(
                &hub.screen,
                Screen::Path {
                    choice: ProjectChoice::New,
                    ..
                }
            ));
            assert!(hub.path_focused());
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn keyboard_focus_moves_in_both_directions_and_keeps_the_path_draft() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        batch.begin(&mut hub);
        for event in [
            key(Keycode::Tab, KeyModifiers::empty()),
            key(Keycode::Return, KeyModifiers::empty()),
        ] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        assert!(matches!(
            &hub.screen,
            Screen::Path {
                choice: ProjectChoice::New,
                ..
            }
        ));
        hub.text("Workshop");
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Tab, KeyModifiers::empty()),
        );
        assert!(matches!(hub.keyboard_focus, Some(FocusTarget::Button(_))));
        hub.text("ignored");
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Tab, KeyModifiers::LSHIFTMOD),
        );
        assert_eq!(hub.keyboard_focus, Some(FocusTarget::Path));
        assert!(matches!(&hub.screen, Screen::Path {field, ..} if field.value == "Workshop"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn step_and_stop_have_distinct_targets_and_step_enables_on_pause() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Workshop").to_str().unwrap());
        hub.apply(Action::Confirm);
        hub.apply(Action::Play);
        assert!(hub.play_running());
        let layout = LAUNCH.layout();
        let hit = |hub: &Hub| layout.button_at(hub, LAUNCH.logical, [385.0, 425.0]);
        assert_eq!(hit(&hub), None);
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            Event::MouseButtonDown {
                timestamp: 0,
                window_id: 1,
                which: 0,
                mouse_btn: MouseButton::Right,
                clicks: 1,
                x: 390.0,
                y: 230.0,
            },
        );
        assert!(
            !hub.play_running(),
            "right-click pauses through the live router"
        );
        assert_eq!(hit(&hub), Some(Action::Step));
        assert_eq!(layout.button_at(&hub, LAUNCH.logical, [390.0, 425.0]), None);
        assert_eq!(
            layout.button_at(&hub, LAUNCH.logical, [395.0, 425.0]),
            Some(Action::Stop)
        );
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn release_over_chrome_commits_and_the_next_press_sees_the_import_modal() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Workshop").to_str().unwrap());
        hub.apply(Action::Confirm);
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        let initial = [0.0, 0.0, 0.0];
        let crate_point = pointer_pixel([0.0, 0.5, 0.0]);
        batch.begin(&mut hub);
        input.set_focus_owner(Some(edit::VIEWPORT));
        for event in [
            button(true, crate_point),
            Event::MouseMotion {
                timestamp: 0,
                window_id: 1,
                which: 0,
                mousestate: MouseState::from_sdl_state(0),
                x: crate_point[0] + 60.0,
                y: crate_point[1],
                xrel: 60.0,
                yrel: 0.0,
            },
            button(false, [90.0, 78.0]),
            key(Keycode::I, KeyModifiers::empty()),
            button(true, [650.0, 165.0]),
            button(false, [650.0, 165.0]),
        ] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        let Screen::Project(state) = &hub.screen else {
            panic!("the project must remain open");
        };
        assert!(state.import.is_some());
        assert!(!state.inspector.is_active());
        assert!(!state.edit.drag_in_flight());
        assert_ne!(state.edit.translation(), initial);
        assert_eq!(state.undo_depth(), 1);
        assert_eq!(input.poll().pending_interaction, None);
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }
}
