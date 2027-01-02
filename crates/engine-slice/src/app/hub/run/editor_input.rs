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
            && state.bind.is_none()
        {
            if state.outliner.selected().is_some() {
                if let Some(group) = layout.inspector_group_at(geometry.logical, point) {
                    return Some(FocusTarget::Group(group));
                }
                if let Some(axis) = layout.inspector_field_at(geometry.logical, point) {
                    return Some(FocusTarget::Axis(axis));
                }
                if layout.inspector_parent_field_at(geometry.logical, point) {
                    return Some(FocusTarget::ParentField);
                }
            }
            if let Some(index) = layout.outliner_row_at(geometry.logical, point) {
                return Some(FocusTarget::Outliner(index));
            }
        }
        None
    }

    /// One event at the run loop's closure position: the shell has
    /// already processed the event into `input`. The focus-owner
    /// re-assert rides EVERY event here, regardless of picker state
    /// — a `FocusLost` or `Minimized` that arrives while the native
    /// picker owns input (or on the browse-requested frame) must
    /// still re-establish the project screen's owner, or the next
    /// press's edge records owner `None` and selects without
    /// dragging (the drag the pre-picker editor committed). The
    /// router itself stays gated: picker input belongs to the
    /// native dialog until its reply.
    pub(super) fn route_event(
        &mut self,
        event: &Event,
        input: &mut InputState,
        geometry: Geometry,
        hub: &mut Hub,
        clipboard_text: &impl Fn() -> Result<String, String>,
        picker_open: bool,
    ) -> Geometry {
        // The project screen owns keyboard/text focus through the
        // viewport (M2 stage C): only an EMPTY slot re-asserts — an
        // inspector entry holds its ownership until it commits or
        // cancels — and leaving the project screen releases it.
        if matches!(hub.screen, Screen::Project(_)) {
            if input.focus_owner().is_none() {
                input.set_focus_owner(Some(edit::VIEWPORT));
            }
        } else {
            input.set_focus_owner(None);
        }
        if picker_open || hub.browse_requested {
            return geometry;
        }
        self.observe(event, input, geometry, hub, clipboard_text)
    }

    /// UI routing and world edges share the event's geometry and live screen.
    /// Only a chrome press is filtered. A world drag still receives its release
    /// over a panel, and a subsequent action observes the completed edit.
    fn observe(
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
                // The ladder's step 3: the outliner row press names
                // its row (the press decision resolves the derived
                // row's stable id); the parent id-entry's press is
                // its own gesture (routed by the hub's press
                // decision through the parent entry seam).
                let row = match target {
                    Some(FocusTarget::Outliner(index)) => Some(index),
                    _ => None,
                };
                let group = match target {
                    Some(FocusTarget::Group(group)) => Some(group),
                    _ => None,
                };
                let parent = target == Some(FocusTarget::ParentField);
                hub.drive_project_press(field, row, group, parent, input);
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
            // The observer also receives raw presses the shell rejected
            // while inactive. They must not pause, resume or step Play.
            Event::KeyDown {
                keycode: Some(key),
                keymod,
                repeat,
                ..
            } if !hub.playing() || input.is_held(*key) => {
                let shortcut = keymod.intersects(
                    KeyModifiers::LCTRLMOD
                        | KeyModifiers::RCTRLMOD
                        | KeyModifiers::LGUIMOD
                        | KeyModifiers::RGUIMOD,
                ) && !keymod
                    .intersects(KeyModifiers::LALTMOD | KeyModifiers::RALTMOD);
                let shifted = keymod.intersects(KeyModifiers::LSHIFTMOD | KeyModifiers::RSHIFTMOD);
                // GIZMO-2: the momentary Shift state feeds the snap
                // toggle (Shift held during a drag inverts the
                // configured snap, live); the hub re-syncs the
                // machine only on a change.
                hub.set_shift_held(shifted);
                let route = hub.keyboard_route(geometry.layout(), *key, shortcut, shifted, *repeat);
                hub.drive_key(route, input, clipboard_text);
                self.redraw = true;
            }
            Event::KeyUp {
                keycode: Some(key), ..
            } => {
                // GIZMO-2: a Shift release drops the momentary
                // toggle (every other release is inert here — the
                // shell's own key state is the run loop's business).
                if matches!(
                    key,
                    engine_shell::Keycode::LShift | engine_shell::Keycode::RShift
                ) {
                    hub.set_shift_held(false);
                    self.redraw = true;
                }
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
                // GIZMO-2: focus loss releases the keys (the
                // momentary Shift toggle included — a stale toggle
                // must never outlive the window's ownership).
                hub.set_shift_held(false);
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
                    state.service.objects(),
                    &mut self.outcome,
                );
                if before != state.edit.selected() || !self.outcome.commits.is_empty() {
                    state.accept_edit_outcome(&self.outcome);
                    self.redraw = true;
                    self.outcome.commits.clear();
                }
                self.moved |= std::mem::take(&mut self.outcome.transform_moved);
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
    use super::super::viewport;
    use super::*;
    use crate::app::gizmo;
    use crate::app::hub::KeyRoute;
    use crate::app::hub::ProjectChoice;
    use crate::app::hub::battery::tests::{pointer_pixel, scratch_root, test_hub};
    use crate::app::inspector;
    use engine_shell::{FocusOwner, InputEdge, Keycode, MouseState};

    /// The battery's clip-space extent — the launch window's.
    const EXTENT: (u32, u32) = LAUNCH.extent;

    const LAUNCH: Geometry = Geometry {
        extent: (780, 460),
        logical: (780, 460),
        content_scale: 1.0,
    };

    /// The run loop's closure shape: the shell has already processed
    /// the event; the router takes it with the picker state the loop
    /// carries (`picker_open` — run.rs gates only the router half;
    /// the focus-owner re-assert rides every event regardless).
    fn pump(
        batch: &mut EditorInput,
        input: &mut InputState,
        geometry: &mut Geometry,
        hub: &mut Hub,
        event: Event,
        picker_open: bool,
    ) {
        input.process(&event);
        *geometry = batch.route_event(
            &event,
            input,
            *geometry,
            hub,
            &|| Ok(String::new()),
            picker_open,
        );
    }

    fn dispatch(
        batch: &mut EditorInput,
        input: &mut InputState,
        geometry: &mut Geometry,
        hub: &mut Hub,
        event: Event,
    ) {
        pump(batch, input, geometry, hub, event, false);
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

    /// A FocusLost that arrives while the native picker owns input
    /// (or on the browse-requested frame) is recorded by the shell
    /// with the router gated — the run loop's `!browse_open`
    /// closure gate. The focus-owner re-assert must still run on
    /// those frames: the next press otherwise records owner `None`
    /// and selects without dragging, where the pre-picker editor
    /// committed the drag (undo 1).
    #[test]
    fn focus_lost_while_the_picker_is_open_still_owns_the_next_drag() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Workshop").to_str().unwrap());
        hub.apply(Action::Confirm);
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        // The picker frame: the native dialog takes the window's
        // focus while it owns input. The shell records the reset;
        // the router is gated by the picker state exactly as run.rs
        // gates it, and the poll ends the frame.
        batch.begin(&mut hub);
        pump(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            Event::Window {
                timestamp: 0,
                window_id: 1,
                win_event: WindowEvent::FocusLost,
            },
            true,
        );
        let gated = input.poll();
        assert!(gated.focus_lost, "the shell recorded the focus reset");
        // The picker replies with a cancel; frames resume.
        hub.finish_browse(Ok(None));
        // The next press on the crate must run under the
        // re-asserted viewport owner: the drag begins and its
        // release commits exactly one undo entry.
        batch.begin(&mut hub);
        let before = match &hub.screen {
            Screen::Project(state) => state.edit.translation(),
            _ => panic!("the project must remain open"),
        };
        let crate_point = pointer_pixel([0.0, 0.5, 0.0]);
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
            button(false, crate_point),
        ] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        let Screen::Project(state) = &hub.screen else {
            panic!("the project must remain open");
        };
        assert!(state.edit.selected(), "the press still selects the crate");
        assert!(
            !state.edit.drag_in_flight(),
            "the release ended the gesture"
        );
        assert_ne!(state.edit.translation(), before, "the drag moved the crate");
        assert_eq!(
            state.undo_depth(),
            1,
            "the post-picker press committed under the re-asserted owner"
        );
        assert_eq!(input.poll().pending_interaction, None);
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The browse-requested frame's half of the same gate: the
    /// FocusLost that arrives on the frame the hub requested the
    /// picker (run.rs reads `hub.browse_requested` live in the
    /// closure) is routed with no picker open yet — the re-assert
    /// still runs, so the next press drags. The field is set
    /// directly here (the realistic composite — a form's Browse
    /// click — is `a_cancelled_browse_keeps_the_import_field_editable`
    /// above; a form on screen would suppress the crate press).
    #[test]
    fn focus_lost_on_the_browse_requested_frame_still_owns_the_next_drag() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Workshop").to_str().unwrap());
        hub.apply(Action::Confirm);
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        // The frame the hub requested the browse: the shell records
        // the focus reset while the router is gated on the request
        // flag alone (no picker is open yet).
        batch.begin(&mut hub);
        hub.browse_requested = true;
        pump(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            Event::Window {
                timestamp: 0,
                window_id: 1,
                win_event: WindowEvent::FocusLost,
            },
            false,
        );
        assert!(
            input.poll().focus_lost,
            "the shell recorded the focus reset"
        );
        assert_eq!(
            input.focus_owner(),
            Some(edit::VIEWPORT),
            "the re-assert ran on the gated frame"
        );
        // run.rs takes the request (the project screen offers no
        // dialog here); frames resume and the next press drags.
        assert!(std::mem::take(&mut hub.browse_requested));
        batch.begin(&mut hub);
        let before = match &hub.screen {
            Screen::Project(state) => state.edit.translation(),
            _ => panic!("the project must remain open"),
        };
        let crate_point = pointer_pixel([0.0, 0.5, 0.0]);
        for event in [
            router_down(crate_point[0], crate_point[1]),
            router_motion(crate_point[0] + 60.0, crate_point[1]),
            router_up(crate_point[0] + 60.0, crate_point[1]),
        ] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        let Screen::Project(state) = &hub.screen else {
            panic!("the project must remain open");
        };
        assert_ne!(state.edit.translation(), before, "the drag moved the crate");
        assert_eq!(state.undo_depth(), 1, "the release committed one op");
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The import form's field must stay editable after the native
    /// picker cancels (the plan's restore-focus-after-Browse rule):
    /// the Browse press leaves keyboard focus on the BUTTON, and a
    /// cancelled picker leaves the form live — the field retakes
    /// focus so typing continues instead of stopping until clicked.
    #[test]
    fn a_cancelled_browse_keeps_the_import_field_editable() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Workshop").to_str().unwrap());
        hub.apply(Action::Confirm);
        hub.apply(Action::Import);
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        let typed = |text: &str| Event::TextInput {
            timestamp: 0,
            window_id: 1,
            text: text.to_owned(),
        };
        let field = |hub: &Hub| match &hub.screen {
            Screen::Project(state) => state
                .import
                .as_ref()
                .expect("the import form stays open")
                .value
                .clone(),
            _ => panic!("the project must remain open"),
        };
        batch.begin(&mut hub);
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            typed("Café "),
        );
        assert_eq!(field(&hub), "Café ", "typing reached the import field");
        // The Browse click puts keyboard focus on the button and
        // requests the native picker (run.rs opens it on the next
        // frame; the router is gated while it owns input).
        let browse = {
            let rect = geometry.layout().button_rect(&hub.screen, Action::Browse);
            rect.center()
        };
        assert_eq!(
            geometry.layout().button_at(&hub, geometry.logical, browse),
            Some(Action::Browse),
            "the fixture presses the Browse button"
        );
        for event in [button(true, browse), button(false, browse)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        assert!(hub.browse_requested, "the click requested the picker");
        assert!(matches!(
            hub.keyboard_focus,
            Some(FocusTarget::Button(Action::Browse))
        ));
        // run.rs takes the request and resolves the native dialog
        // here (the picker owns input until its reply).
        assert!(std::mem::take(&mut hub.browse_requested));
        assert!(
            hub.browse_dialog().is_some(),
            "the import form offers the dialog"
        );
        // The picker replies with a cancel; the form must remain
        // editable — typing still reaches the field.
        hub.finish_browse(Ok(None));
        assert!(hub.path_focused(), "the field retakes keyboard focus");
        batch.begin(&mut hub);
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            typed("absent.glb"),
        );
        assert_eq!(field(&hub), "Café absent.glb");
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A refused import confirm leaves the same form editable: the
    /// confirm press may leave keyboard focus on the button, and
    /// the refusal keeps the form live for correction.
    #[test]
    fn a_refused_import_confirm_keeps_the_field_editable() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Workshop").to_str().unwrap());
        hub.apply(Action::Confirm);
        hub.apply(Action::Import);
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        let typed = |text: &str| Event::TextInput {
            timestamp: 0,
            window_id: 1,
            text: text.to_owned(),
        };
        batch.begin(&mut hub);
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            typed("missing asset.glb"),
        );
        // The confirm click on a path that does not exist refuses;
        // the form stays live and the field editable.
        let confirm = {
            let rect = geometry
                .layout()
                .button_rect(&hub.screen, Action::ConfirmImport);
            rect.center()
        };
        assert_eq!(
            geometry.layout().button_at(&hub, geometry.logical, confirm),
            Some(Action::ConfirmImport),
            "the fixture presses the confirm button"
        );
        for event in [button(true, confirm), button(false, confirm)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        assert!(hub.error.is_some(), "the missing path refused the import");
        assert!(hub.path_focused(), "the field retakes keyboard focus");
        batch.begin(&mut hub);
        dispatch(&mut batch, &mut input, &mut geometry, &mut hub, typed("!"));
        let Screen::Project(state) = &hub.screen else {
            panic!("the project must remain open");
        };
        assert_eq!(
            state.import.as_ref().expect("the form stays open").value,
            "missing asset.glb!"
        );
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    // ═══════ FA-18: the integrated battery, re-pointed at the LIVE ROUTER ═══════
    // (the shell + the run loop's closure + the hub's edit machine —
    // the path production drives; the batched probe/frame fixture
    // this battery grew from retired with the router extraction)

    fn router_motion(x: f32, y: f32) -> Event {
        Event::MouseMotion {
            timestamp: 0,
            window_id: 1,
            which: 0,
            mousestate: MouseState::from_sdl_state(0),
            x,
            y,
            xrel: 0.0,
            yrel: 0.0,
        }
    }

    fn router_down(x: f32, y: f32) -> Event {
        Event::MouseButtonDown {
            timestamp: 0,
            window_id: 1,
            which: 0,
            mouse_btn: MouseButton::Left,
            clicks: 1,
            x,
            y,
        }
    }

    fn router_up(x: f32, y: f32) -> Event {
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

    fn router_escape() -> Event {
        key(Keycode::Escape, KeyModifiers::empty())
    }

    fn router_focus_lost() -> Event {
        Event::Window {
            timestamp: 0,
            window_id: 1,
            win_event: WindowEvent::FocusLost,
        }
    }

    /// The FA-18 integrated result, read through the hub the router
    /// drives: selection, the working translation's bits, the
    /// in-flight drag, the dirty flag, the journal depth, the
    /// concatenated ordered edge stream, the cancel flag, and the
    /// shell's final pending slot.
    #[derive(Debug, PartialEq)]
    struct RouterResult {
        selected: bool,
        translation: [u32; 3],
        drag: bool,
        dirty: bool,
        undo_depth: usize,
        /// The concatenated ordered edge stream across all polls —
        /// the partition-independence witness (one poll's stream
        /// must equal many polls' concatenation).
        edges: Vec<InputEdge>,
        cancelled_any: bool,
        pending: Option<FocusOwner>,
    }

    /// The integrated battery through the LIVE router: each group is
    /// one run-loop frame (begin, one route_event per event, poll),
    /// over a real hub with a project open — the shell records the
    /// edges, the router routes them at their event positions, and
    /// the hub's machine + journal decide the outcome.
    fn run_router(groups: &[Vec<Event>]) -> RouterResult {
        run_router_with_owner(groups, Some(edit::VIEWPORT))
    }

    /// The router battery with a chosen initial focus owner (the
    /// non-draggable-focus counterexample uses a non-viewport one).
    fn run_router_with_owner(groups: &[Vec<Event>], initial: Option<FocusOwner>) -> RouterResult {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Workshop").to_str().unwrap());
        hub.apply(Action::Confirm);
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        input.set_focus_owner(initial);
        let mut edges = Vec::new();
        let mut cancelled_any = false;
        for events in groups {
            batch.begin(&mut hub);
            for event in events {
                dispatch(
                    &mut batch,
                    &mut input,
                    &mut geometry,
                    &mut hub,
                    event.clone(),
                );
            }
            let snapshot = input.poll();
            cancelled_any |= snapshot.cancelled;
            edges.extend(snapshot.input_edges.iter().copied());
        }
        let tail = input.poll();
        let Screen::Project(state) = &hub.screen else {
            panic!("the project must remain open");
        };
        let result = RouterResult {
            selected: state.edit.selected(),
            translation: state.edit.translation().map(f32::to_bits),
            drag: state.edit.drag_in_flight(),
            dirty: state.edit.dirty(),
            undo_depth: state.undo_depth(),
            edges,
            cancelled_any,
            pending: tail.pending_interaction,
        };
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
        result
    }

    /// FA-18 BLOCKER (a), through the live router: Press+Motion+Esc in ONE poll
    /// must cancel exactly like Press+Motion | Esc in two. Before
    /// the fix the shell dropped the Esc (its pending slot was not
    /// armed until after the poll), so the one-poll drag survived.
    #[test]
    fn fa18_integrated_press_motion_escape_in_one_poll_cancels_like_split_polls() {
        let press = pointer_pixel([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press, EXTENT);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let target = pointer_pixel([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        let one = run_router(&[vec![
            router_down(press[0], press[1]),
            router_motion(target[0], target[1]),
            router_escape(),
        ]]);
        let split = run_router(&[
            vec![
                router_down(press[0], press[1]),
                router_motion(target[0], target[1]),
            ],
            vec![router_escape()],
        ]);
        assert_eq!(one, split, "one poll vs split polls");
        assert!(one.selected, "the press selected the crate");
        assert!(!one.drag, "the same-poll Esc cancelled the drag");
        assert!(!one.dirty, "the cancel restored the pre-drag bits");
        assert!(one.undo_depth == 0, "a cancelled drag mints no op");
        assert!(one.cancelled_any, "the cancel edge was delivered");
        assert_eq!(one.pending, None, "no pending interaction survives");
    }

    /// FA-18 BLOCKER (b), through the live router: Press+Motion+Release+FocusLost
    /// in ONE poll commits exactly like the split polls — the press
    /// ran under the focus owner that was live AT ITS EVENT
    /// POSITION, and the release happened before the cancel.
    #[test]
    fn fa18_integrated_release_before_focus_loss_commits_like_split_polls() {
        let press = pointer_pixel([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press, EXTENT);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let target = pointer_pixel([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        let one = run_router(&[vec![
            router_down(press[0], press[1]),
            router_motion(target[0], target[1]),
            router_up(target[0], target[1]),
            router_focus_lost(),
        ]]);
        let split = run_router(&[
            vec![
                router_down(press[0], press[1]),
                router_motion(target[0], target[1]),
                router_up(target[0], target[1]),
            ],
            vec![router_focus_lost()],
        ]);
        assert_eq!(one, split, "one poll vs split polls");
        assert_eq!(one.undo_depth, 1, "the release committed the drag");
        assert!(one.dirty, "the committed edit is dirty");
        assert!(!one.drag, "the drag completed");
        assert!(!one.cancelled_any, "the release ended it before focus loss");
        assert_eq!(one.pending, None);
    }

    /// FA-18 BLOCKER (b) counterpart, through the live router: focus loss BEFORE
    /// the release cancels — in one poll and across polls — while
    /// the release-before-loss case above stays a commit.
    #[test]
    fn fa18_integrated_focus_loss_before_release_cancels_like_split_polls() {
        let press = pointer_pixel([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press, EXTENT);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let target = pointer_pixel([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        let one = run_router(&[vec![
            router_down(press[0], press[1]),
            router_motion(target[0], target[1]),
            router_focus_lost(),
            router_up(target[0], target[1]),
        ]]);
        let split = run_router(&[
            vec![
                router_down(press[0], press[1]),
                router_motion(target[0], target[1]),
            ],
            vec![router_focus_lost(), router_up(target[0], target[1])],
        ]);
        assert_eq!(one, split, "one poll vs split polls");
        assert!(one.undo_depth == 0, "the cancel preceded the release");
        assert!(!one.dirty, "the cancel restored the pre-drag bits");
        assert!(!one.drag);
        assert!(one.cancelled_any);
        assert_eq!(one.pending, None);
    }

    /// FA-18 ordering control, through the live router: an Esc BEFORE the press
    /// cancels nothing — the prospective marker is position-scoped,
    /// not a poll-wide poison. One poll and split polls agree.
    #[test]
    fn fa18_integrated_escape_before_the_press_leaves_the_gesture_intact() {
        let press = pointer_pixel([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press, EXTENT);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let target = pointer_pixel([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        let one = run_router(&[vec![
            router_escape(),
            router_down(press[0], press[1]),
            router_motion(target[0], target[1]),
            router_up(target[0], target[1]),
        ]]);
        let split = run_router(&[
            vec![router_escape()],
            vec![
                router_down(press[0], press[1]),
                router_motion(target[0], target[1]),
                router_up(target[0], target[1]),
            ],
        ]);
        assert_eq!(one, split, "one poll vs split polls");
        assert_eq!(one.undo_depth, 1, "the later gesture committed");
        assert!(!one.cancelled_any, "an idle Esc is not a cancel edge");
        assert!(one.dirty);
        assert_eq!(one.pending, None);
    }

    /// FA-18 focus re-acquisition, through the live router: a press AFTER a
    /// same-poll focus reset runs under the owner the router
    /// re-establishes at the reset's own event position — exactly as
    /// if it had arrived in a later poll. The per-edge focus owner
    /// alone would miss this (the slot is empty at the event); the
    /// FocusLost marker plus the re-assert closes the partition gap.
    #[test]
    fn fa18_integrated_press_after_focus_loss_uses_the_reasserted_owner() {
        let press = pointer_pixel([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press, EXTENT);
        let anchor =
            viewport::ground_point(origin, direction).expect("the press aims below the horizon");
        let target = pointer_pixel([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        let one = run_router(&[vec![
            router_down(press[0], press[1]),
            router_motion(target[0], target[1]),
            router_focus_lost(),
            router_up(target[0], target[1]),
            router_down(press[0], press[1]),
            router_motion(target[0], target[1]),
            router_up(target[0], target[1]),
        ]]);
        let split = run_router(&[
            vec![
                router_down(press[0], press[1]),
                router_motion(target[0], target[1]),
                router_focus_lost(),
                router_up(target[0], target[1]),
            ],
            vec![
                router_down(press[0], press[1]),
                router_motion(target[0], target[1]),
                router_up(target[0], target[1]),
            ],
        ]);
        assert_eq!(one, split, "one poll vs split polls");
        assert_eq!(
            one.undo_depth, 1,
            "the post-reset press committed under the re-asserted owner"
        );
        assert!(one.dirty);
        assert!(!one.drag);
        assert_eq!(one.pending, None);
    }

    /// FA-18 round-2 counterexample, through the live router: a press that CANNOT
    /// become a drag (a ray miss) plus Esc must produce NO Cancel
    /// marker and no `cancelled` flag — in one poll and split polls.
    /// The router arms the REAL pending slot only when the replay
    /// begins a drag (per event, before the next event's cancel
    /// cause), so the ignored press leaves no phantom cancellation
    /// behind.
    #[test]
    fn fa18_integrated_a_ray_miss_press_does_not_arm_a_cancel() {
        let miss = pointer_pixel([0.0, 2.8, -4.1]);
        let (origin, direction) = viewport::pointer_ray(miss, EXTENT);
        assert!(
            viewport::ground_point(origin, direction).is_some(),
            "the miss fixture is a valid ground-plane ray"
        );
        let one = run_router(&[vec![
            router_down(miss[0], miss[1]),
            router_motion(miss[0], miss[1]),
            router_escape(),
        ]]);
        let split = run_router(&[
            vec![
                router_down(miss[0], miss[1]),
                router_motion(miss[0], miss[1]),
            ],
            vec![router_escape()],
        ]);
        assert_eq!(one, split, "one poll vs split polls");
        assert!(
            !one.edges
                .iter()
                .any(|edge| matches!(edge, InputEdge::Cancel)),
            "an ignored press emits no Cancel marker"
        );
        assert!(!one.cancelled_any, "an ignored press cancels nothing");
        assert!(!one.selected, "the ray missed the crate");
        assert!(!one.drag);
        assert!(!one.dirty);
        assert_eq!(one.pending, None);
    }

    /// FA-18 round-2 counterexample, focus half, a press while a
    /// non-viewport consumer owns focus cannot begin a drag, so its
    /// same-poll Esc is equally inert — in one poll and split polls.
    #[test]
    fn fa18_integrated_a_non_viewport_focus_press_does_not_arm_a_cancel() {
        let press = pointer_pixel([0.0, 0.5, 0.0]);
        let one = run_router_with_owner(
            &[vec![router_down(press[0], press[1]), router_escape()]],
            Some(inspector::INSPECTOR),
        );
        let split = run_router_with_owner(
            &[vec![router_down(press[0], press[1])], vec![router_escape()]],
            Some(inspector::INSPECTOR),
        );
        assert_eq!(one, split, "one poll vs split polls");
        assert!(
            !one.edges
                .iter()
                .any(|edge| matches!(edge, InputEdge::Cancel)),
            "a non-owner press emits no Cancel marker"
        );
        assert!(!one.cancelled_any, "a non-owner press cancels nothing");
        assert!(one.selected, "selection is the viewport's own state");
        assert!(!one.drag);
        assert_eq!(one.pending, None);
    }
    /// GIZMO-2 WITNESS (g1 the rotation form, through the live
    /// router): the E key arms the ROTATE gizmo, and a press on the
    /// Y RING — the deterministic ring geometry the design authors
    /// (the circle of radius 1.45 in the XZ plane through the
    /// box-form pivot [0, 0.5, 0]) — drags a rotation gesture: the
    /// pointer's motion along the ring turns the object's Euler Y
    /// component (X and Z hold their exact bits), the release
    /// commits exactly ONE undo op, and the journal's document value
    /// carries the gesture's result. At the pre-Phase-2 base the E
    /// key routes nowhere and the ring press meets no pickable
    /// geometry: RED there.
    #[test]
    fn the_rotate_ring_gesture_turns_the_euler_component_through_the_router() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Workshop").to_str().unwrap());
        hub.apply(Action::Confirm);
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        input.set_focus_owner(Some(edit::VIEWPORT));
        // Select the born crate (a click on its center).
        let center = pointer_pixel([0.0, 0.5, 0.0]);
        batch.begin(&mut hub);
        for event in [button(true, center), button(false, center)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        // Arm the rotate gizmo.
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::E, KeyModifiers::empty()),
        );
        // The press on the Y ring's camera-side mid-segment point
        // (52.5° — the middle of a beam, clear of the segment
        // boundaries the pixel round trip could straddle) and the
        // motion a quarter-turn along it to the 7.5° mid-segment
        // point.
        let ring_press = pointer_pixel([0.8828, 0.5, 1.1504]);
        let ring_target = pointer_pixel([1.4377, 0.5, 0.1894]);
        batch.begin(&mut hub);
        for event in [
            router_down(ring_press[0], ring_press[1]),
            router_motion(ring_target[0], ring_target[1]),
            router_up(ring_target[0], ring_target[1]),
        ] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        let Screen::Project(state) = &hub.screen else {
            panic!("the project must remain open");
        };
        // The GIZMO-2 unified flow: the completed gesture is WORKING
        // state (the machine's rotation triple — the value the save
        // gesture persists), exactly as a translation drag always
        // was; the journal's durable object still holds the born
        // rotation until that save.
        let rotation = state.edit.rotation();
        assert_eq!(
            state
                .service
                .object_with(1)
                .expect("the born crate")
                .rotation,
            [0.0, 0.0, 0.0],
            "nothing is durable before the save gesture"
        );
        assert_eq!(
            rotation[0].to_bits(),
            0.0f32.to_bits(),
            "the ring gesture never touches the X component"
        );
        assert_eq!(
            rotation[2].to_bits(),
            0.0f32.to_bits(),
            "the ring gesture never touches the Z component"
        );
        assert!(
            (rotation[1] + std::f32::consts::FRAC_PI_4).abs() < 0.05,
            "the Y component turned by the dragged quarter-turn: {rotation:?}"
        );
        assert_eq!(state.undo_depth(), 1, "one op per completed gesture");
        assert!(
            !state.edit.drag_in_flight(),
            "the release ended the gesture"
        );
        assert!(
            state.edit.dirty(),
            "the committed gesture set the dirty flag"
        );
        let working_rotation = state.edit.rotation();
        let undo_depth = state.undo_depth();
        // The save persists the working rotation as ONE durable
        // revision (the working-triple unification's save half).
        hub.apply(Action::Save);
        let Screen::Project(state) = &hub.screen else {
            panic!("the project must remain open");
        };
        assert_eq!(
            state
                .service
                .object_with(1)
                .expect("the born crate")
                .rotation[1],
            working_rotation[1],
            "the save persisted the gesture's rotation"
        );
        assert!(!state.edit.dirty(), "the save cleared the dirty flag");
        assert_eq!(
            state.undo_depth(),
            undo_depth,
            "the save minted no second op"
        );
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// GIZMO-2 WITNESS (the tool keys + the never-fight refusals,
    /// through the live router): W/E/R arm the gizmo modes, L
    /// toggles the frame (the born crate's clean ancestor chain
    /// allows Local and back), Comma/Period cycle the current
    /// mode's snap step through its ladder — persisting the choice
    /// through the preferences store (a reloaded hub carries it) —
    /// and the tool keys REFUSE while a gesture is in flight (the
    /// error line names the correction path; the armed state
    /// holds), with the Esc cancel returning the working transform.
    #[test]
    fn the_transform_tool_keys_arm_refuse_and_persist_through_the_router() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Tools").to_str().unwrap());
        hub.apply(Action::Confirm);
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        input.set_focus_owner(Some(edit::VIEWPORT));
        // Select the born crate.
        let center = pointer_pixel([0.0, 0.5, 0.0]);
        batch.begin(&mut hub);
        for event in [button(true, center), button(false, center)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        let mode = |hub: &Hub| match &hub.screen {
            Screen::Project(state) => state.edit.gizmo_mode(),
            _ => panic!("the project stays open"),
        };
        let frame = |hub: &Hub| match &hub.screen {
            Screen::Project(state) => state.edit.gizmo_frame(),
            _ => panic!("the project stays open"),
        };
        // The mode keys.
        for (keycode, expected) in [
            (Keycode::E, gizmo::GizmoMode::Rotate),
            (Keycode::R, gizmo::GizmoMode::Scale),
            (Keycode::W, gizmo::GizmoMode::Translate),
        ] {
            dispatch(
                &mut batch,
                &mut input,
                &mut geometry,
                &mut hub,
                key(keycode, KeyModifiers::empty()),
            );
            assert_eq!(mode(&hub), expected, "the tool key armed its mode");
            assert!(hub.error.is_none(), "{:?}", hub.error);
        }
        // The frame toggle: the born crate's chain is translation
        // only, so Local arms and returns.
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::L, KeyModifiers::empty()),
        );
        assert_eq!(frame(&hub), gizmo::GizmoFrame::Local);
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::L, KeyModifiers::empty()),
        );
        assert_eq!(frame(&hub), gizmo::GizmoFrame::World);
        // The snap ladder: Period climbs from OFF through the rungs,
        // Comma steps back down, and the choice PERSISTS.
        for expected in [0.125, 0.25, 0.5] {
            dispatch(
                &mut batch,
                &mut input,
                &mut geometry,
                &mut hub,
                key(Keycode::Period, KeyModifiers::empty()),
            );
            assert_eq!(hub.preferences.snap_translation(), expected);
        }
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Comma, KeyModifiers::empty()),
        );
        assert_eq!(hub.preferences.snap_translation(), 0.25);
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // The mid-gesture refusal: a shaft press holds the working
        // transform, and every tool key refuses while it flies.
        let shaft = pointer_pixel([1.2, 0.5, 0.0]);
        batch.begin(&mut hub);
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            router_down(shaft[0], shaft[1]),
        );
        assert!(
            match &hub.screen {
                Screen::Project(state) => state.edit.drag_in_flight(),
                _ => false,
            },
            "the shaft press began the gesture"
        );
        for keycode in [Keycode::E, Keycode::L, Keycode::Comma] {
            dispatch(
                &mut batch,
                &mut input,
                &mut geometry,
                &mut hub,
                key(keycode, KeyModifiers::empty()),
            );
            assert!(
                hub.error.is_some(),
                "the tool key refused while the gesture flies"
            );
        }
        assert_eq!(mode(&hub), gizmo::GizmoMode::Translate, "the mode held");
        // The Esc cancel ends the gesture cleanly (the exact-bits
        // law) and the tool keys work again.
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            router_escape(),
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::E, KeyModifiers::empty()),
        );
        assert_eq!(
            mode(&hub),
            gizmo::GizmoMode::Rotate,
            "the post-cancel key armed"
        );
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // The persisted snap survives a fresh hub over the same
        // preferences directory (the per-user configuration surface).
        hub.close_project().unwrap();
        let reloaded = test_hub(&root);
        assert_eq!(
            reloaded.preferences.snap_translation(),
            0.25,
            "the cycled step persisted"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// GIZMO-2 WITNESS (the standing TRS escalation's fail-closed
    /// boundary, through the live router): the LOCAL frame REFUSES
    /// while any ancestor of the held object contributes rotation
    /// or non-uniform/negative scale — the error line names the
    /// escalation, the world frame holds — and the clean chain
    /// (the ancestor's rotation returned to zero) arms it again.
    #[test]
    fn the_local_frame_refuses_under_a_rotated_ancestor() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Framed").to_str().unwrap());
        hub.apply(Action::Confirm);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the confirm opened the project");
            };
            let pallet = state
                .service
                .create_object("Pallet".to_owned(), [2.0, 0.0, 1.0])
                .unwrap();
            state.service.set_object_parent(pallet, Some(1)).unwrap();
            state
                .service
                .set_object_rotation(1, [90.0, 0.0, 0.0])
                .unwrap();
        }
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        // Select the CHILD through its row (the held object whose
        // ancestor carries the rotation).
        batch.begin(&mut hub);
        for event in [button(true, ROW_1_POINT), button(false, ROW_1_POINT)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::L, KeyModifiers::empty()),
        );
        assert!(
            hub.error
                .as_deref()
                .is_some_and(|error| error.contains("deferred TRS semantics")),
            "the refusal names the escalation: {:?}",
            hub.error
        );
        assert_eq!(
            match &hub.screen {
                Screen::Project(state) => state.edit.gizmo_frame(),
                _ => panic!("the project stays open"),
            },
            gizmo::GizmoFrame::World,
            "the world frame holds (fail-closed, never a wrong frame)"
        );
        // The ancestor's rotation returns to zero: the local frame
        // arms (the boundary is honest, not sticky).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            state
                .service
                .set_object_rotation(1, [0.0, 0.0, 0.0])
                .unwrap();
        }
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::L, KeyModifiers::empty()),
        );
        assert!(hub.error.is_none(), "{:?}", hub.error);
        assert_eq!(
            match &hub.screen {
                Screen::Project(state) => state.edit.gizmo_frame(),
                _ => panic!("the project stays open"),
            },
            gizmo::GizmoFrame::Local,
            "the clean chain arms the local frame"
        );
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// GIZMO-2 WITNESS (the g5 FocusLost contract on a GIZMO
    /// gesture, through the live router): focus loss mid-gesture —
    /// before the release — cancels the constrained drag cleanly
    /// (the shell's Cancel marker at its ordered position), the
    /// working translation returns to the EXACT pre-gesture bits,
    /// no undo entry mints, and the next press begins a fresh
    /// gesture — the same clean-cancel contract the free drag
    /// always held, extended per-handle.
    #[test]
    fn focus_loss_before_release_cancels_the_gizmo_gesture_cleanly() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Focus").to_str().unwrap());
        hub.apply(Action::Confirm);
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        input.set_focus_owner(Some(edit::VIEWPORT));
        // Select the born crate, then begin the shaft gesture.
        let center = pointer_pixel([0.0, 0.5, 0.0]);
        batch.begin(&mut hub);
        for event in [button(true, center), button(false, center)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        let shaft = pointer_pixel([1.2, 0.5, 0.0]);
        let target = pointer_pixel([1.7, 0.5, 0.0]);
        batch.begin(&mut hub);
        for event in [
            router_down(shaft[0], shaft[1]),
            router_motion(target[0], target[1]),
            router_focus_lost(),
            router_up(target[0], target[1]),
        ] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project must remain open");
            };
            assert!(
                !state.edit.drag_in_flight(),
                "the focus loss ended the gesture"
            );
            assert_eq!(
                state.edit.translation().map(f32::to_bits),
                [0.0f32; 3].map(f32::to_bits),
                "the cancel restored the exact pre-gesture bits"
            );
            assert_eq!(state.undo_depth(), 0, "a cancelled gesture mints no op");
            assert!(!state.edit.dirty(), "a cancelled gesture is never dirty");
        }
        assert_eq!(input.poll().pending_interaction, None);
        // The next press begins a fresh gesture (the clean-cancel
        // contract's re-arm half).
        batch.begin(&mut hub);
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            router_down(shaft[0], shaft[1]),
        );
        assert!(
            match &hub.screen {
                Screen::Project(state) => state.edit.drag_in_flight(),
                _ => false,
            },
            "a fresh gesture begins after the cancellation"
        );
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn structural_history_recovers_and_serves_in_revision_order_at_the_hub() {
        use crate::app::ProjectService;
        let root = scratch_root();
        let dir = root.join("Project");
        let mut service = ProjectService::create(&dir).unwrap();
        let first = service.object().clone();
        let second = service
            .create_object("Second".into(), [10., 0., 0.])
            .unwrap();
        service.remove_object(first.id).unwrap();
        service.move_object(second, [20., 0., 0.]).unwrap();
        service.restore_object(first.clone()).unwrap();
        service.close().unwrap();
        let mut hub = test_hub(&root);
        hub.opened_project(ProjectService::open(&dir));
        // P0-EDITOR-2 (the owner's C law — the whole-document walk):
        // the chain [create, remove, move, restore] recovers EVERY
        // transition as its own op in revision order — the base
        // tree's first-object projection offered only the move
        // (across the structural edits it could not see, the
        // directive's forbidden shape) while dropping the rest.
        {
            let Screen::Project(state) = &hub.screen else {
                panic!()
            };
            assert_eq!(
                state.undo_depth(),
                4,
                "the create, the removal, the move, and the restore each recovered"
            );
        }
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        // The newest step is the RESTORE (a structural op): its undo
        // removes the restored object again — the machine retargets
        // honestly (the displace arm).
        batch.begin(&mut hub);
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Z, KeyModifiers::LCTRLMOD),
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!()
            };
            assert!(
                state.service.object_with(first.id).is_none(),
                "the restore's undo removed the restored object (the structural op's inverse)"
            );
            assert_eq!(
                state.edit.held(),
                second,
                "the machine retargeted to the first remaining object"
            );
            assert_eq!(
                state.service.object_with(second).unwrap().translation,
                [20., 0., 0.],
                "the move below the restore is untouched by its undo"
            );
        }
        // The next step is the MOVE (the value edit below the
        // structural edits — reachable, never skipped across them).
        batch.begin(&mut hub);
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Z, KeyModifiers::LCTRLMOD),
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!()
            };
            assert_eq!(
                state.service.object_with(second).unwrap().translation,
                [10., 0., 0.],
                "the move's undo restored the pre-move translation (across the \
                 structural boundary — nothing skipped)"
            );
        }
        // The redo branch re-applies both: the move, then the
        // restore (the object returns verbatim, selected in both
        // places — the D3 restore semantics).
        for keycode in [Keycode::Y, Keycode::Y] {
            batch.begin(&mut hub);
            dispatch(
                &mut batch,
                &mut input,
                &mut geometry,
                &mut hub,
                key(keycode, KeyModifiers::LCTRLMOD),
            );
        }
        {
            let Screen::Project(state) = &hub.screen else {
                panic!()
            };
            assert_eq!(
                state.service.object_with(second).unwrap().translation,
                [20., 0., 0.],
                "the redo re-applied the move"
            );
            let restored = state
                .service
                .object_with(first.id)
                .expect("the redo re-applied the restore");
            assert_eq!(restored.translation, first.translation);
        }
        // The save is the honest no-op it always was: nothing
        // changed since the redos re-applied the recovered state.
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::S, KeyModifiers::empty()),
        );
        hub.close_project().unwrap();
        let service = ProjectService::open(&dir).unwrap();
        assert_eq!(
            service.object_with(second).unwrap().translation,
            [20., 0., 0.]
        );
        assert_eq!(service.object().translation, first.translation);
        service.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn save_during_drag_never_persists_a_cancelled_preview() {
        use crate::app::ProjectService;
        let root = scratch_root();
        let dir = root.join("Project");
        let mut hub = test_hub(&root);
        hub.opened_project(ProjectService::create(&dir));
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        input.set_focus_owner(Some(edit::VIEWPORT));
        let mut geometry = LAUNCH;
        let press = pointer_pixel([0.0, 0.5, 0.0]);
        let (origin, direction) = viewport::pointer_ray(press, EXTENT);
        let anchor = viewport::ground_point(origin, direction).unwrap();
        let target = pointer_pixel([anchor[0] + 1.25, 0.0, anchor[2] - 1.5]);
        batch.begin(&mut hub);
        for event in [
            router_down(press[0], press[1]),
            router_motion(target[0], target[1]),
            key(Keycode::S, KeyModifiers::empty()),
            router_escape(),
        ] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        let Screen::Project(state) = &hub.screen else {
            panic!()
        };
        assert_eq!(state.edit.translation(), [0.; 3]);
        assert!(!state.edit.dirty());
        assert_eq!(state.undo_depth(), 0);
        hub.close_project().unwrap();
        let service = ProjectService::open(&dir).unwrap();
        assert_eq!(service.object().translation, [0.0; 3]);
        service.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn removed_targets_leave_no_in_session_undo_and_recover_their_removal_across_reopen() {
        use crate::app::ProjectService;
        let root = scratch_root();
        let dir = root.join("Project");
        let mut service = ProjectService::create(&dir).unwrap();
        service.move_object(1, [42., 0., 0.]).unwrap();
        service.remove_object(1).unwrap();
        // The IN-SESSION law (the removal's own forgetting): the
        // live op stack and the recovered tail both drop the
        // removed object's steps — an undo for an object that is
        // not there can only refuse.
        assert!(!service.can_undo());
        service.close().unwrap();
        // P0-EDITOR-2 (the whole-document walk): the REOPEN recovers
        // the removal itself as its own structural op (the base
        // tree's first-object projection recovered nothing — the
        // removal was invisible to it), so the delete is undoable
        // across the restart: the removal's inverse restores the
        // object verbatim, and the move below it follows in
        // revision order.
        let mut service = ProjectService::open(&dir).unwrap();
        assert_eq!(
            service.undo_depth(),
            2,
            "the removal and the move recovered"
        );
        let step = service.undo().unwrap();
        assert!(step.applied);
        assert_eq!(
            step.object,
            Some(1),
            "the newest recovered step is the removal"
        );
        assert_eq!(
            service.object_with(1).unwrap().translation,
            [42., 0., 0.],
            "the removal's inverse restored the recorded value verbatim"
        );
        let step = service.undo().unwrap();
        assert!(step.applied);
        assert_eq!(step.object, Some(1), "the move below the removal follows");
        assert_eq!(
            service.object_with(1).unwrap().translation,
            [0.0, 0.0, 0.0],
            "the move's inverse restored the born translation"
        );
        assert!(!service.can_undo(), "the recovered history drained exactly");
        service.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the ladder's step 3 — the inspector's parent field
    /// through the LIVE router): selecting an object, opening the
    /// parent field, typing a held id, and committing through Enter
    /// re-parents the SELECTED object durably (the reopen carries
    /// it); a missing id refuses typed with the rule named in the
    /// error line (the step-2 refusal precedent); the empty draft
    /// commits the detach (the section DROPS); an equal-value
    /// commit appends nothing (the service's own no-op law — the
    /// field never pre-suppresses); a click-away mid-entry discards
    /// the draft, never a surprise commit. Every gesture rides the
    /// router's real event path (the pr246 finding-3 class).
    #[test]
    fn the_parent_field_edits_the_selected_object_through_the_live_router() {
        use crate::app::ProjectService;
        use crate::app::hub::view::HubView;
        let root = scratch_root();
        let project = root.join("Parent Field Workshop");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(project.to_str().unwrap());
        hub.apply(Action::Confirm);
        // Two more authored objects through the D3 creation op —
        // the held ids the field can name.
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the confirm opened the project");
            };
            state
                .service
                .create_object("Pallet".to_owned(), [2.0, 0.0, 1.0])
                .unwrap();
            state
                .service
                .create_object("Box".to_owned(), [3.0, 0.0, 2.0])
                .unwrap();
        }
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        let typed = |text: &str| Event::TextInput {
            timestamp: 0,
            window_id: 1,
            text: text.to_owned(),
        };
        let parent_of = |hub: &Hub, id: u64| match &hub.screen {
            Screen::Project(state) => state.service.object_with(id).expect("a held object").parent,
            _ => panic!("the project stays open"),
        };
        // Select the crate (row 0) and open the parent field: the
        // entry seeds from the durable parent — the root's empty
        // form, fully selected.
        batch.begin(&mut hub);
        for event in [button(true, ROW_POINT), button(false, ROW_POINT)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        assert_eq!(
            match &hub.screen {
                Screen::Project(state) => state.outliner.selected(),
                _ => panic!(),
            },
            Some(1),
            "the row press selected the crate"
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, PARENT_POINT),
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!();
            };
            assert!(state.inspector.is_active() && state.inspector.parent_active());
            assert_eq!(state.inspector.draft(), "", "the root seeds the empty form");
        }
        // THE FRAME RENDERS while the parent entry is live (the
        // review's blocker: the numeric loop's active-field test
        // once read the parent entry's axis and panicked on every
        // build — the dispatch-never-builds battery gap class;
        // this build with the LIVE entry is the witness, at
        // entry-open and mid-draft).
        HubView::default().build(geometry.layout(), &hub);
        // Type a held id and commit: durable on the commit.
        dispatch(&mut batch, &mut input, &mut geometry, &mut hub, typed("2"));
        HubView::default().build(geometry.layout(), &hub);
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Return, KeyModifiers::empty()),
        );
        assert_eq!(
            parent_of(&hub, 1),
            Some(2),
            "the commit re-parented object 1"
        );
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // The reopen carries the authored edge.
        hub.close_project().unwrap();
        let reopened = ProjectService::open(&project).unwrap();
        assert_eq!(
            reopened.object_with(1).unwrap().parent,
            Some(2),
            "the reopen carries the parent"
        );
        reopened.close().unwrap();
        hub.apply(Action::Choose(ProjectChoice::Open));
        hub.text(project.to_str().unwrap());
        hub.apply(Action::Confirm);
        batch.begin(&mut hub);
        // The reopen's forest: 1 now renders UNDER 2 (its authored
        // parent) — the row press resolves the REORDERED row 1.
        for event in [button(true, ROW_1_POINT), button(false, ROW_1_POINT)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        assert_eq!(
            match &hub.screen {
                Screen::Project(state) => state.outliner.selected(),
                _ => panic!(),
            },
            Some(1),
            "the reordered forest's row 1 is the re-parented crate"
        );
        // A missing id refuses typed with the rule named (the
        // step-2 refusal precedent: the error line names it).
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, PARENT_POINT),
        );
        dispatch(&mut batch, &mut input, &mut geometry, &mut hub, typed("99"));
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Return, KeyModifiers::empty()),
        );
        assert!(
            hub.error
                .as_deref()
                .unwrap_or_default()
                .contains("editor-scene/dangling-parent"),
            "the refusal names the rule: {:?}",
            hub.error
        );
        assert_eq!(parent_of(&hub, 1), Some(2), "the refusal appended nothing");
        // The empty draft commits the detach (the section DROPS).
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, PARENT_POINT),
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Backspace, KeyModifiers::empty()),
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Return, KeyModifiers::empty()),
        );
        assert_eq!(
            parent_of(&hub, 1),
            None,
            "the empty draft detached to the root"
        );
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // A REAL re-parent (the head advances), then the
        // equal-value repeat appends nothing (the service's no-op
        // law — the field never pre-suppresses; the journal head
        // does not move).
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, PARENT_POINT),
        );
        dispatch(&mut batch, &mut input, &mut geometry, &mut hub, typed("2"));
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Return, KeyModifiers::empty()),
        );
        assert_eq!(parent_of(&hub, 1), Some(2));
        let head_before = journal_head(&project);
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, PARENT_POINT),
        );
        dispatch(&mut batch, &mut input, &mut geometry, &mut hub, typed("2"));
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Return, KeyModifiers::empty()),
        );
        assert_eq!(parent_of(&hub, 1), Some(2));
        assert_eq!(
            journal_head(&project),
            head_before,
            "the equal-value set appended nothing"
        );
        // A click-away mid-entry discards the draft — never a
        // surprise commit.
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, PARENT_POINT),
        );
        dispatch(&mut batch, &mut input, &mut geometry, &mut hub, typed("3"));
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, TURN_POINT),
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!();
            };
            assert!(
                !state.inspector.is_active(),
                "the click-away ended the entry"
            );
        }
        assert_eq!(
            parent_of(&hub, 1),
            Some(2),
            "the discarded draft committed nothing"
        );
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The outliner row bands at the launch size (the router's own
    /// geometry): row 0/1/2 and the parent field's press point.
    const ROW_POINT: [f32; 2] = [100.0, 165.0];
    const ROW_1_POINT: [f32; 2] = [100.0, 193.0];
    const ROW_2_POINT: [f32; 2] = [100.0, 221.0];
    const PARENT_POINT: [f32; 2] = [650.0, 268.0];
    const TURN_POINT: [f32; 2] = [640.0, 152.0];
    /// The selector row's Size slot (the third group) and the X
    /// numeric field's band at the launch size.
    const SIZE_POINT: [f32; 2] = [720.0, 152.0];
    const FIELD_X_POINT: [f32; 2] = [650.0, 180.0];
    const FIELD_Y_POINT: [f32; 2] = [650.0, 208.0];
    const FIELD_Z_POINT: [f32; 2] = [650.0, 236.0];

    /// WITNESS (P0 D1 — the owner's reproduction, through the LIVE
    /// router): two objects, select the SECOND, edit its scale —
    /// the edit modifies THE SELECTED OBJECT and leaves the first
    /// object byte-unchanged, through save/reopen. At the defect
    /// the scale field addressed the FIRST object (the D2
    /// single-object view, `service.object()`), so the typed value
    /// landed on object 1's scale, the field seeded from object 1's
    /// value, and the WRONG mutation was durable — it survived the
    /// reopen.
    #[test]
    fn the_scale_field_edits_the_selected_object_not_the_first() {
        use crate::app::ProjectService;
        let root = scratch_root();
        let project = root.join("Scale Workshop");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(project.to_str().unwrap());
        hub.apply(Action::Confirm);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the confirm opened the project");
            };
            let pallet = state
                .service
                .create_object("Pallet".to_owned(), [2.0, 0.0, 1.0])
                .unwrap();
            // A distinct current scale, so the SEED names the object
            // the field addresses (not only the commit).
            state
                .service
                .set_object_scale(pallet, [3.0, 4.0, 5.0])
                .unwrap();
        }
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        let typed = |text: &str| Event::TextInput {
            timestamp: 0,
            window_id: 1,
            text: text.to_owned(),
        };
        let scale_of = |hub: &Hub, id: u64| match &hub.screen {
            Screen::Project(state) => state.service.object_with(id).expect("a held object").scale,
            _ => panic!("the project stays open"),
        };
        let selected = |hub: &Hub| match &hub.screen {
            Screen::Project(state) => state.outliner.selected(),
            _ => panic!("the project stays open"),
        };
        // Select the SECOND object through the outliner row press.
        batch.begin(&mut hub);
        for event in [button(true, ROW_1_POINT), button(false, ROW_1_POINT)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        assert_eq!(selected(&hub), Some(2), "the row press selected object 2");
        // The Size group (the selector row's third slot) — verified
        // through the layout's own hit test.
        assert_eq!(
            geometry
                .layout()
                .inspector_group_at(geometry.logical, SIZE_POINT),
            Some(crate::app::inspector::TransformGroup::Scale),
            "the fixture presses the Size slot"
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, SIZE_POINT),
        );
        // The X field: the entry seeds from the SELECTED object's
        // current scale ("3"), not the first object's ("1").
        assert_eq!(
            geometry
                .layout()
                .inspector_field_at(geometry.logical, FIELD_X_POINT),
            Some(0),
            "the fixture presses the X field"
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, FIELD_X_POINT),
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert!(state.inspector.is_active());
            assert_eq!(
                state.inspector.draft(),
                "3",
                "the seed is the SELECTED object's current scale"
            );
        }
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            typed("2.5"),
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Return, KeyModifiers::empty()),
        );
        // THE OWNER'S ASSERTS (GIZMO-2's unified flow: the row press
        // made object 2 the machine's HELD selection, so the numeric
        // commit rides the working-edit flow): object 2's WORKING
        // scale changed; the journal's durable value holds until the
        // save; object 1 byte-unchanged everywhere.
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.edit.scale().map(f32::to_bits),
                [2.5, 4.0, 5.0].map(f32::to_bits),
                "the selected object's working scale changed"
            );
            assert_eq!(
                scale_of(&hub, 2).map(f32::to_bits),
                [3.0, 4.0, 5.0].map(f32::to_bits),
                "nothing is durable before the save gesture"
            );
            assert!(
                state.edit.dirty(),
                "the committed scale honestly reads unsaved"
            );
        }
        assert_eq!(
            scale_of(&hub, 1).map(f32::to_bits),
            [1.0, 1.0, 1.0].map(f32::to_bits),
            "the first object's scale is byte-unchanged"
        );
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // Save, close, reopen: the CORRECT mutation is durable — at
        // the defect the WRONG one was (the first object's scale
        // survived the reopen instead).
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::S, KeyModifiers::empty()),
        );
        hub.close_project().unwrap();
        let service = ProjectService::open(&project).unwrap();
        assert_eq!(
            service.object_with(2).unwrap().scale.map(f32::to_bits),
            [2.5, 4.0, 5.0].map(f32::to_bits),
            "the selected object's scale survived the reopen"
        );
        assert_eq!(
            service.object_with(1).unwrap().scale.map(f32::to_bits),
            [1.0, 1.0, 1.0].map(f32::to_bits),
            "the first object stayed byte-unchanged through the reopen"
        );
        service.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (Phase 1, slice b — the audited transform-commit
    /// matrix's missing cell, through the LIVE router; GIZMO-2
    /// truthed to the unified flow): the rotation and scale groups
    /// on the MACHINE-HELD object — the FIRST object, selected
    /// through its own row. Each edit bites the held object's
    /// WORKING triple ALONE (the M3 working-edit flow the
    /// translation group always had — one record per commit,
    /// nothing durable until the save): the second object
    /// byte-unchanged, the target's OTHER transform groups
    /// byte-unchanged (the isolation matrix the D1 lesson demands),
    /// and the SAVED value survives the reopen.
    #[test]
    fn the_rotation_and_scale_groups_edit_the_held_object_in_isolation() {
        use crate::app::ProjectService;
        let root = scratch_root();
        let project = root.join("Held Workshop");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(project.to_str().unwrap());
        hub.apply(Action::Confirm);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the confirm opened the project");
            };
            state
                .service
                .create_object("Pallet".to_owned(), [4.0, 0.0, 2.0])
                .unwrap();
        }
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        let typed = |text: &str| Event::TextInput {
            timestamp: 0,
            window_id: 1,
            text: text.to_owned(),
        };
        let object = |hub: &Hub, id: u64| match &hub.screen {
            Screen::Project(state) => state
                .service
                .object_with(id)
                .expect("a held object")
                .clone(),
            _ => panic!("the project stays open"),
        };
        // Select the FIRST object through its row: the machine
        // holds it (the born target), selected in both places.
        batch.begin(&mut hub);
        for event in [button(true, ROW_POINT), button(false, ROW_POINT)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(state.outliner.selected(), Some(1));
            assert!(
                state.edit.selected(),
                "the first object's row press arms the machine on it"
            );
        }
        // The rotation group: the Y field seeds from the held
        // object's durable rotation ("0"), the commit writes the
        // held object's durable rotation alone.
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, TURN_POINT),
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, FIELD_Y_POINT),
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.inspector.draft(),
                "0",
                "the rotation seed is the held object's durable rotation"
            );
        }
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            typed("1.5"),
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Return, KeyModifiers::empty()),
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.edit.rotation().map(f32::to_bits),
                [0.0, 1.5, 0.0].map(f32::to_bits),
                "the held object's working rotation changed"
            );
            assert_eq!(
                state.edit.translation().map(f32::to_bits),
                [0.0; 3].map(f32::to_bits),
                "the isolation matrix: the working translation is byte-unchanged"
            );
            assert_eq!(
                state.edit.scale().map(f32::to_bits),
                [1.0, 1.0, 1.0].map(f32::to_bits),
                "the isolation matrix: the working scale is byte-unchanged"
            );
            assert_eq!(
                object(&hub, 1).rotation.map(f32::to_bits),
                [0.0; 3].map(f32::to_bits),
                "nothing is durable before the save gesture"
            );
            assert_eq!(
                object(&hub, 2).rotation.map(f32::to_bits),
                [0.0; 3].map(f32::to_bits),
                "the second object is byte-unchanged"
            );
            assert!(
                state.edit.dirty(),
                "the committed rotation honestly reads unsaved"
            );
            assert_eq!(
                state.service.in_session_undo_depth(),
                1,
                "the numeric rotation commit mints ONE record"
            );
        }
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // The scale group: the Z field seeds from the held object's
        // durable scale ("1"), the commit writes it alone.
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, SIZE_POINT),
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, FIELD_Z_POINT),
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.inspector.draft(),
                "1",
                "the scale seed is the held object's durable scale"
            );
        }
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            typed("2.5"),
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Return, KeyModifiers::empty()),
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.edit.scale().map(f32::to_bits),
                [1.0, 1.0, 2.5].map(f32::to_bits),
                "the held object's working scale changed"
            );
            assert_eq!(
                state.edit.rotation().map(f32::to_bits),
                [0.0, 1.5, 0.0].map(f32::to_bits),
                "the isolation matrix: the working rotation survived byte-identically"
            );
            assert_eq!(
                object(&hub, 2).scale.map(f32::to_bits),
                [1.0, 1.0, 1.0].map(f32::to_bits),
                "the second object is byte-unchanged"
            );
            assert_eq!(
                state.service.in_session_undo_depth(),
                2,
                "the numeric scale commit mints its own record"
            );
        }
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // The save persists the whole working transform, and the
        // reopen holds both edits exactly.
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::S, KeyModifiers::empty()),
        );
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.close_project().unwrap();
        let service = ProjectService::open(&project).unwrap();
        let held = service.object_with(1).unwrap();
        assert_eq!(
            held.rotation.map(f32::to_bits),
            [0.0, 1.5, 0.0].map(f32::to_bits),
            "the rotation survived the reopen"
        );
        assert_eq!(
            held.scale.map(f32::to_bits),
            [1.0, 1.0, 2.5].map(f32::to_bits),
            "the scale survived the reopen"
        );
        assert_eq!(
            service.object_with(2).unwrap().rotation.map(f32::to_bits),
            [0.0; 3].map(f32::to_bits),
            "the second object stayed byte-unchanged through the reopen"
        );
        service.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (P0 D1, the rotation group — the same wrong-object
    /// class through the LIVE router): the rotation field seeds from
    /// the SELECTED object's current rotation and commits on the
    /// SELECTED object, the first object byte-unchanged — durable
    /// through the reopen.
    #[test]
    fn the_rotation_field_seeds_from_and_edits_the_selected_object() {
        use crate::app::ProjectService;
        let root = scratch_root();
        let project = root.join("Rotation Workshop");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(project.to_str().unwrap());
        hub.apply(Action::Confirm);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the confirm opened the project");
            };
            let crate_id = state.service.object().id;
            let pallet = state
                .service
                .create_object("Pallet".to_owned(), [2.0, 0.0, 1.0])
                .unwrap();
            // Distinct current rotations, so both the SEED and the
            // COMMIT name the object the field addresses.
            state
                .service
                .set_object_rotation(crate_id, [45.0, 0.0, 0.0])
                .unwrap();
            state
                .service
                .set_object_rotation(pallet, [90.0, 0.0, 0.0])
                .unwrap();
        }
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        let typed = |text: &str| Event::TextInput {
            timestamp: 0,
            window_id: 1,
            text: text.to_owned(),
        };
        let rotation_of = |hub: &Hub, id: u64| match &hub.screen {
            Screen::Project(state) => {
                state
                    .service
                    .object_with(id)
                    .expect("a held object")
                    .rotation
            }
            _ => panic!("the project stays open"),
        };
        batch.begin(&mut hub);
        for event in [button(true, ROW_1_POINT), button(false, ROW_1_POINT)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        assert_eq!(
            geometry
                .layout()
                .inspector_group_at(geometry.logical, TURN_POINT),
            Some(crate::app::inspector::TransformGroup::Rotation),
            "the fixture presses the Turn slot"
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, TURN_POINT),
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, FIELD_X_POINT),
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.inspector.draft(),
                "90",
                "the seed is the SELECTED object's current rotation"
            );
        }
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            typed("0.75"),
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Return, KeyModifiers::empty()),
        );
        // (GIZMO-2's unified flow: the row press made object 2 the
        // HELD selection, so the numeric commit rides the
        // working-edit flow — the working rotation changes, the
        // journal's durable value holds until the save below.)
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.edit.rotation().map(f32::to_bits),
                [0.75, 0.0, 0.0].map(f32::to_bits),
                "the selected object's working rotation changed"
            );
            assert_eq!(
                rotation_of(&hub, 2).map(f32::to_bits),
                [90.0, 0.0, 0.0].map(f32::to_bits),
                "nothing is durable before the save gesture"
            );
            assert!(
                state.edit.dirty(),
                "the committed rotation honestly reads unsaved"
            );
        }
        assert_eq!(
            rotation_of(&hub, 1).map(f32::to_bits),
            [45.0, 0.0, 0.0].map(f32::to_bits),
            "the first object's rotation is byte-unchanged"
        );
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // The save persists the working rotation — the reopen
        // carries the CORRECT mutation.
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::S, KeyModifiers::empty()),
        );
        assert!(hub.error.is_none(), "{:?}", hub.error);
        hub.close_project().unwrap();
        let service = ProjectService::open(&project).unwrap();
        assert_eq!(
            service.object_with(2).unwrap().rotation.map(f32::to_bits),
            [0.75, 0.0, 0.0].map(f32::to_bits),
            "the selected object's rotation survived the reopen"
        );
        assert_eq!(
            service.object_with(1).unwrap().rotation.map(f32::to_bits),
            [45.0, 0.0, 0.0].map(f32::to_bits),
            "the first object stayed byte-unchanged through the reopen"
        );
        service.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (P0 D1's Phase-1 unification — the translation group
    /// through the LIVE router): a numeric translation edit on ANY
    /// selected object — the machine RETARGETS to the selection (the
    /// stable-ID unification superseding the D2 single-pickable
    /// workaround) — seeds from the selected object's current pose
    /// and commits through the ONE M3 working flow: the machine's
    /// working translation is the selected object's, the value is
    /// durable the moment the Save gesture runs, and the journaled
    /// inverse restores the selected object alone (the first object
    /// byte-unchanged throughout — the #277 audit's own core
    /// invariant, preserved under the unified route).
    #[test]
    fn the_translation_field_edits_the_selected_object_through_the_working_flow() {
        use crate::app::ProjectService;
        let root = scratch_root();
        let project = root.join("Translation Workshop");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(project.to_str().unwrap());
        hub.apply(Action::Confirm);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the confirm opened the project");
            };
            state
                .service
                .create_object("Pallet".to_owned(), [10.0, 0.0, 0.0])
                .unwrap();
        }
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        let typed = |text: &str| Event::TextInput {
            timestamp: 0,
            window_id: 1,
            text: text.to_owned(),
        };
        let translation_of = |hub: &Hub, id: u64| match &hub.screen {
            Screen::Project(state) => {
                state
                    .service
                    .object_with(id)
                    .expect("a held object")
                    .translation
            }
            _ => panic!("the project stays open"),
        };
        // Select the SECOND object: the Phase-1 stable-ID
        // unification RETARGETS the machine to it (selected in both
        // places, the working translation the selected object's
        // durable pose, clean) — where the D2 law left the machine
        // on the first object and routed the numeric commit through
        // the durable-immediate value op, the unified machine takes
        // the M3 working flow for EVERY selected object (one
        // semantics: the value is durable the moment the Save
        // gesture runs).
        batch.begin(&mut hub);
        for event in [button(true, ROW_1_POINT), button(false, ROW_1_POINT)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert!(
                state.edit.selected(),
                "the row press retargeted and armed the machine on the selected object"
            );
            assert_eq!(
                state.edit.translation(),
                [10.0, 0.0, 0.0],
                "the machine holds the selected object's durable pose, clean"
            );
        }
        // The Move group is the default; the X field seeds from the
        // SELECTED object's current (working == durable) pose
        // ("10"), not the first object's ("0").
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, FIELD_X_POINT),
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.inspector.draft(),
                "10",
                "the seed is the SELECTED object's current pose"
            );
        }
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            typed("12.5"),
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Return, KeyModifiers::empty()),
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                state.edit.translation(),
                [12.5, 0.0, 0.0],
                "the numeric commit wrote the machine's working pose (the selected object's)"
            );
            assert!(
                state.edit.dirty(),
                "the working pose is ahead of the durable one (the M3 flow)"
            );
            assert_eq!(
                translation_of(&hub, 2).map(f32::to_bits),
                [10.0, 0.0, 0.0].map(f32::to_bits),
                "the selected object's durable translation waits for the Save gesture"
            );
            assert_eq!(
                translation_of(&hub, 1).map(f32::to_bits),
                [0.0; 3].map(f32::to_bits),
                "the first object is byte-unchanged"
            );
        }
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // The Save gesture makes the selected object's working pose
        // durable.
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::S, KeyModifiers::empty()),
        );
        assert_eq!(
            translation_of(&hub, 2).map(f32::to_bits),
            [12.5, 0.0, 0.0].map(f32::to_bits),
            "the Save gesture made the selected object's pose durable"
        );
        // The journaled inverse restores the SELECTED object alone —
        // the machine's working pose follows (the held object IS the
        // selected one).
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Z, KeyModifiers::LCTRLMOD),
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                translation_of(&hub, 2),
                [10.0, 0.0, 0.0],
                "the undo restored the selected object's translation"
            );
            assert_eq!(
                state.edit.translation(),
                [10.0, 0.0, 0.0],
                "the undo restored the machine's working pose (the held object)"
            );
            // N1 (handoff-21814363) — the recorded residual LANDED:
            // the baseline now tracks the journal head (it
            // reconciles at every accepted history step), so an
            // undo whose restored value the inverse committed
            // durably leaves the machine HONESTLY CLEAN — the
            // working pose is the durable pose. (The pre-N1
            // save-gesture marker semantics was the stale baseline
            // the release blocker rode: a re-entry comparing clean
            // against it was silently dropped by the save gesture's
            // clean-skip.)
            assert!(
                !state.edit.dirty(),
                "the flag names the journal head's value (the N1 baseline law)"
            );
        }
        // The reopen carries the honest post-undo state: the
        // selected object's value, the first object byte-unchanged.
        hub.close_project().unwrap();
        let service = ProjectService::open(&project).unwrap();
        assert_eq!(
            service.object_with(2).unwrap().translation,
            [10.0, 0.0, 0.0],
            "the reopened project holds the restored value"
        );
        assert_eq!(
            service.object_with(1).unwrap().translation,
            [0.0; 3],
            "the first object's translation stayed byte-unchanged"
        );
        service.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (P0 D2 — the stale-parent rejection's IMMEDIATE
    /// inspector error, through the LIVE router): a foreign writer
    /// commits under the open session (the FA-07 in-session rogue
    /// precedent — the journal lock is advisory; the service's CAS
    /// append must refuse against its verified head), and the
    /// refused parent transaction must reach the inspector's error
    /// line ON THE COMMIT — not silently leave the field looking
    /// accepted. At the defect the parent commit checked only the
    /// `Err` channel while `set_object_parent` carries a refused
    /// append as `Ok(SaveOutcome)` with non-accepted durability, so
    /// the FIRST rejection surfaced nothing (only a follow-up
    /// gesture hit the closed channel's `Err`). The candidate never
    /// installs, and every door on the closed channel surfaces the
    /// same rule.
    #[test]
    fn a_stale_parent_rejection_surfaces_in_the_inspector_error_line() {
        let root = scratch_root();
        let project = root.join("Stale Parent Workshop");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(project.to_str().unwrap());
        hub.apply(Action::Confirm);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the confirm opened the project");
            };
            state
                .service
                .create_object("Pallet".to_owned(), [2.0, 0.0, 1.0])
                .unwrap();
            // The rogue write: a foreign revision lands under the
            // open session, moving the journal head past the
            // service's verified snapshot.
            let dir = state.service.root().to_owned();
            let mut rogue = engine_persist::SqliteMedium::open_existing(dir.join("store.db"))
                .map_err(|error| error.to_string())
                .unwrap();
            let foreign = crate::app::scene::SceneObject {
                translation: [7.0, 0.0, 0.0],
                ..crate::app::scene::SceneObject::default()
            };
            crate::app::scene::save(&mut rogue, &foreign, 42).unwrap();
        }
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        let typed = |text: &str| Event::TextInput {
            timestamp: 0,
            window_id: 1,
            text: text.to_owned(),
        };
        let parent_of = |hub: &Hub, id: u64| match &hub.screen {
            Screen::Project(state) => state.service.object_with(id).expect("a held object").parent,
            _ => panic!("the project stays open"),
        };
        // Select the first object, open the parent field, type a
        // HELD id, and commit: the transaction refuses against the
        // rogue head — the refusal must surface IMMEDIATELY.
        batch.begin(&mut hub);
        for event in [button(true, ROW_POINT), button(false, ROW_POINT)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, PARENT_POINT),
        );
        dispatch(&mut batch, &mut input, &mut geometry, &mut hub, typed("2"));
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Return, KeyModifiers::empty()),
        );
        assert!(
            hub.error
                .as_deref()
                .unwrap_or_default()
                .contains("the project changed during the edit. Reopen it before retrying"),
            "the stale-parent rejection reached the error line immediately: {:?}",
            hub.error
        );
        assert_eq!(
            parent_of(&hub, 1),
            None,
            "the refused candidate did not install"
        );
        // Every door on the now-closed channel surfaces the same
        // rule — the follow-up parent commit and the numeric door.
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, PARENT_POINT),
        );
        dispatch(&mut batch, &mut input, &mut geometry, &mut hub, typed("2"));
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Return, KeyModifiers::empty()),
        );
        assert!(
            hub.error
                .as_deref()
                .unwrap_or_default()
                .contains("the project changed during the edit. Reopen it before retrying"),
            "the closed channel refuses the follow-up parent commit: {:?}",
            hub.error
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, TURN_POINT),
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, FIELD_X_POINT),
        );
        dispatch(&mut batch, &mut input, &mut geometry, &mut hub, typed("1"));
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Return, KeyModifiers::empty()),
        );
        assert!(
            hub.error
                .as_deref()
                .unwrap_or_default()
                .contains("the project changed during the edit. Reopen it before retrying"),
            "the numeric door surfaces the same closed-channel rule: {:?}",
            hub.error
        );
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the ladder's step 3 — the outliner's forest through
    /// the LIVE router): the rows follow the depth-first forest
    /// order (a 3-object chain renders 2 under 1 and 3 under 2); a
    /// row press selects the ROW's stable id (an object the
    /// crate-ray cannot pick — the machine stays unselected); a
    /// detach flattens the row on the next derivation; a
    /// cross-branch re-parent moves the row; the selection id
    /// survives the reorder. The view renders the forest without
    /// incident (the build exercises every row's object lookup).
    #[test]
    fn the_outliner_forest_reorders_and_the_selection_survives_through_the_live_router() {
        use crate::app::hub::view::HubView;
        use crate::app::outliner::forest_rows;
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Forest Workshop").to_str().unwrap());
        hub.apply(Action::Confirm);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the confirm opened the project");
            };
            state
                .service
                .create_object("Pallet".to_owned(), [2.0, 0.0, 1.0])
                .unwrap();
            state
                .service
                .create_object("Box".to_owned(), [3.0, 0.0, 2.0])
                .unwrap();
        }
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        let typed = |text: &str| Event::TextInput {
            timestamp: 0,
            window_id: 1,
            text: text.to_owned(),
        };
        let rows = |hub: &Hub| match &hub.screen {
            Screen::Project(state) => {
                let (mut stack, mut rows) = (Vec::new(), Vec::new());
                forest_rows(state.service.objects(), &mut stack, &mut rows, usize::MAX);
                rows.iter()
                    .map(|row| (row.id, row.depth))
                    .collect::<Vec<_>>()
            }
            _ => panic!("the project stays open"),
        };
        let selected = |hub: &Hub| match &hub.screen {
            Screen::Project(state) => state.outliner.selected(),
            _ => panic!("the project stays open"),
        };
        // The chain the design names: 2 grows from 1, then 3 from
        // 2 — each re-parent through the live router (row press,
        // parent field, typed id, Enter). A row press on a
        // NON-first row selects that row's stable id AND retargets
        // the machine to it (the Phase-1 stable-ID unification —
        // the block below pins the retargeted pose).
        batch.begin(&mut hub);
        for (point, id, parent) in [(ROW_1_POINT, 2u64, 1u64), (ROW_2_POINT, 3, 2)] {
            for event in [button(true, point), button(false, point)] {
                dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
            }
            assert_eq!(
                selected(&hub),
                Some(id),
                "the row press selected the row's stable id"
            );
            dispatch(
                &mut batch,
                &mut input,
                &mut geometry,
                &mut hub,
                button(true, PARENT_POINT),
            );
            dispatch(
                &mut batch,
                &mut input,
                &mut geometry,
                &mut hub,
                typed(&parent.to_string()),
            );
            dispatch(
                &mut batch,
                &mut input,
                &mut geometry,
                &mut hub,
                key(Keycode::Return, KeyModifiers::empty()),
            );
        }
        assert_eq!(
            rows(&hub),
            vec![(1, 0), (2, 1), (3, 2)],
            "the chain renders 2 indented under 1, 3 under 2"
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!();
            };
            // The Phase-1 stable-ID unification SUPERSEDES the D2
            // pick law's row half: a non-first row press RETARGETS
            // the machine to the row's object (selected in both
            // places — the working-translation surface follows the
            // selection), where the D2 law left the slot alone.
            assert!(
                state.edit.selected(),
                "a non-first row press retargets and arms the machine on the row's object"
            );
            assert_eq!(
                state.edit.translation(),
                state
                    .service
                    .object_with(3)
                    .expect("the selected row's object")
                    .translation,
                "the machine holds the selected object's durable pose, clean"
            );
        }
        // The view renders the forest (every row's object lookup).
        HubView::default().build(geometry.layout(), &hub);
        // A detach flattens the row on the next derivation: 2 to a
        // root — its row leaves 1's subtree, 3 stays under 2.
        for event in [button(true, ROW_1_POINT), button(false, ROW_1_POINT)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        assert_eq!(selected(&hub), Some(2));
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, PARENT_POINT),
        );
        // The seeded draft ("1", fully selected) cleared to the
        // empty form — the root's display form, the detach.
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Backspace, KeyModifiers::empty()),
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Return, KeyModifiers::empty()),
        );
        assert_eq!(
            rows(&hub),
            vec![(1, 0), (2, 0), (3, 1)],
            "the detach flattened 2's row; 3 follows its parent"
        );
        // A cross-branch re-parent moves the row: 3 grows from 1 —
        // the row moves under 1's subtree, and the SELECTION id
        // survives the reorder (the stable row identity).
        for event in [button(true, ROW_2_POINT), button(false, ROW_2_POINT)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        assert_eq!(
            selected(&hub),
            Some(3),
            "the row press after the reorder selects 3"
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            button(true, PARENT_POINT),
        );
        dispatch(&mut batch, &mut input, &mut geometry, &mut hub, typed("1"));
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Return, KeyModifiers::empty()),
        );
        assert_eq!(
            rows(&hub),
            vec![(1, 0), (3, 1), (2, 0)],
            "the cross-branch re-parent moved 3's row under 1"
        );
        assert_eq!(
            selected(&hub),
            Some(3),
            "the selection id survived the reorder"
        );
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (the review's LOW — the stale row focus vs the
    /// visible window): a keyboard focus on a row the layout no
    /// longer shows (a press on row 1 at the launch size, then a
    /// resize to the COMPACT panel, whose window holds ONE row)
    /// activates NOTHING — the activation is bounded by the
    /// layout's visible row count, never by the focus slot alone;
    /// the still-visible row 0 keeps its activation (the positive
    /// control).
    #[test]
    fn a_row_focus_beyond_the_visible_window_activates_nothing_after_a_resize() {
        let root = scratch_root();
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(root.join("Compact Focus Workshop").to_str().unwrap());
        hub.apply(Action::Confirm);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the confirm opened the project");
            };
            state
                .service
                .create_object("Pallet".to_owned(), [2.0, 0.0, 1.0])
                .unwrap();
            state
                .service
                .create_object("Box".to_owned(), [3.0, 0.0, 2.0])
                .unwrap();
        }
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        let selected = |hub: &Hub| match &hub.screen {
            Screen::Project(state) => state.outliner.selected(),
            _ => panic!("the project stays open"),
        };
        // A press on row 1 at the launch size: the focus names the
        // row, the selection its stable id.
        batch.begin(&mut hub);
        for event in [button(true, ROW_1_POINT), button(false, ROW_1_POINT)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        assert_eq!(selected(&hub), Some(2));
        assert_eq!(hub.keyboard_focus, Some(FocusTarget::Outliner(1)));
        // The window resizes to the compact panel (its own single
        // row) — the focus slot survives the resize.
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            Event::Window {
                timestamp: 0,
                window_id: 1,
                win_event: WindowEvent::Resized(560, 320),
            },
        );
        assert_eq!(geometry.logical, (560, 320), "the resize took");
        assert_eq!(
            geometry.layout().outliner_row_count(),
            1,
            "the compact window holds one row"
        );
        // Enter on the stale focus: the route is NOT an outliner
        // activation (the row is invisible), and the dispatched
        // key leaves the selection untouched.
        let route = hub.keyboard_route(geometry.layout(), Keycode::Return, false, false, false);
        assert!(
            !matches!(route, KeyRoute::ActivateOutliner(_)),
            "the stale focus past the visible window activates nothing, not {route:?}"
        );
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Return, KeyModifiers::empty()),
        );
        assert_eq!(
            selected(&hub),
            Some(2),
            "the Enter on the stale focus changed nothing"
        );
        // The positive control: the still-visible row 0 keeps its
        // activation at the compact size.
        assert_eq!(hub.keyboard_focus, Some(FocusTarget::Outliner(1)));
        hub.keyboard_focus = Some(FocusTarget::Outliner(0));
        assert_eq!(
            hub.keyboard_route(geometry.layout(), Keycode::Return, false, false, false),
            KeyRoute::ActivateOutliner(0),
            "the visible row 0 still activates at the compact size"
        );
        hub.close_project().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The journal head's record identity (the equal-value no-op's
    /// witness: an append advances it, a no-op leaves it).
    fn journal_head(root: &std::path::Path) -> Option<engine_persist::Hash> {
        use engine_persist::CanonicalMedium;
        let mut medium = engine_persist::SqliteMedium::open_read_only(root.join("store.db"))
            .map_err(|error| error.to_string())
            .unwrap();
        medium.head().map_err(|error| error.to_string()).unwrap()
    }

    /// WITNESS (Phase 1, slice a — the structural gestures through
    /// the LIVE router): the New key mints a named object at its
    /// deterministic spawn point and SELECTS it in both places (the
    /// outliner slot and the machine's held retarget — the stable-ID
    /// unification); the Duplicate key copies the SELECTED object's
    /// whole value — the name kept VERBATIM (the owner's
    /// 2026-12-15 ruling: stable ids are the authoritative identity)
    /// — to a beside-the-source spawn; the Delete key removes the
    /// selected object, clears the selection, and retargets the
    /// machine to the first remaining object; and the whole arc is
    /// DURABLE — close and reopen hold the created state exactly.
    #[test]
    fn author1_a_structural_gestures_through_the_live_router() {
        use crate::app::ProjectService;
        let root = scratch_root();
        let project = root.join("Author Workshop");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(project.to_str().unwrap());
        hub.apply(Action::Confirm);
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        let drive = |hub: &mut Hub,
                     batch: &mut EditorInput,
                     input: &mut InputState,
                     geometry: &mut Geometry,
                     code: Keycode| {
            batch.begin(hub);
            dispatch(
                batch,
                input,
                geometry,
                hub,
                key(code, KeyModifiers::empty()),
            );
        };
        let objects = |hub: &Hub| match &hub.screen {
            Screen::Project(state) => state
                .service
                .objects()
                .iter()
                .map(|object| (object.id, object.name.clone(), object.translation))
                .collect::<Vec<_>>(),
            _ => panic!("the project stays open"),
        };
        let selected = |hub: &Hub| match &hub.screen {
            Screen::Project(state) => state.outliner.selected(),
            _ => panic!("the project stays open"),
        };
        let working = |hub: &Hub| match &hub.screen {
            Screen::Project(state) => state.edit.translation(),
            _ => panic!("the project stays open"),
        };
        // The born project: one crate (id 1, "Crate", at the origin).
        assert_eq!(objects(&hub), vec![(1, "Crate".to_owned(), [0.0; 3])]);
        // NEW: mints object 2 — named by its id, spawned at the
        // deterministic compass point id 2 names ([-2.5, 0, 0]),
        // selected in BOTH places (the machine's working
        // translation IS the spawn).
        drive(&mut hub, &mut batch, &mut input, &mut geometry, Keycode::N);
        assert_eq!(
            objects(&hub),
            vec![
                (1, "Crate".to_owned(), [0.0; 3]),
                (2, "Object 2".to_owned(), [-2.5, 0.0, 0.0]),
            ],
            "the New gesture minted the named object at its spawn point"
        );
        assert_eq!(selected(&hub), Some(2), "the new object is selected");
        assert_eq!(
            working(&hub),
            [-2.5, 0.0, 0.0],
            "the machine retargeted to the new object (the working pose is the spawn)"
        );
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // DUPLICATE: copies the SELECTED object — the name kept
        // verbatim, the transforms and references carried, the spawn
        // a fixed diagonal BESIDE the source (distinctly pickable),
        // one journaled revision.
        drive(&mut hub, &mut batch, &mut input, &mut geometry, Keycode::D);
        assert_eq!(
            objects(&hub),
            vec![
                (1, "Crate".to_owned(), [0.0; 3]),
                (2, "Object 2".to_owned(), [-2.5, 0.0, 0.0]),
                (3, "Object 2".to_owned(), [-1.75, 0.0, 0.75]),
            ],
            "the Duplicate gesture copied the selected object's value beside it"
        );
        assert_eq!(selected(&hub), Some(3), "the copy is selected");
        // DELETE: removes the selected copy, clears the selection,
        // and retargets the machine to the first remaining object.
        drive(
            &mut hub,
            &mut batch,
            &mut input,
            &mut geometry,
            Keycode::Delete,
        );
        assert_eq!(
            objects(&hub),
            vec![
                (1, "Crate".to_owned(), [0.0; 3]),
                (2, "Object 2".to_owned(), [-2.5, 0.0, 0.0]),
            ],
            "the Delete gesture removed the selected object"
        );
        assert_eq!(selected(&hub), None, "the removal cleared the selection");
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // The arc is DURABLE: close and reopen hold the created
        // state exactly (the structural permanence witness — the
        // charter's save/reopen teeth).
        hub.close_project().unwrap();
        let service = ProjectService::open(&project).unwrap();
        assert_eq!(
            service
                .objects()
                .iter()
                .map(|object| (object.id, object.name.clone(), object.translation))
                .collect::<Vec<_>>(),
            vec![
                (1, "Crate".to_owned(), [0.0; 3]),
                (2, "Object 2".to_owned(), [-2.5, 0.0, 0.0]),
            ],
            "the structural arc survived the close and reopen"
        );
        service.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (Phase 1, slice a — the delete refusals and the
    /// delete-to-empty safety through the LIVE router): an object
    /// another object PARENTS TO refuses the delete with the
    /// detach-first correction path surfaced in the error line (the
    /// wire's own in-use law — nothing removed); after the detach
    /// the delete succeeds; and deleting the LAST object empties the
    /// document DURABLY with the editor honestly inert — a viewport
    /// press in the emptied room picks NOTHING (no phantom crate at
    /// the origin, the delete-to-empty safety).
    #[test]
    fn author1_a_delete_refusals_and_the_emptied_document_are_honest() {
        use crate::app::ProjectService;
        let root = scratch_root();
        let project = root.join("Detach Workshop");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(project.to_str().unwrap());
        hub.apply(Action::Confirm);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the confirm opened the project");
            };
            let child = state
                .service
                .create_object("Child".to_owned(), [1.0, 0.0, 1.0])
                .unwrap();
            state.service.set_object_parent(child, Some(1)).unwrap();
        }
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        // Select the PARENT (row 0) through the live router, then
        // drive Delete: the in-use refusal surfaces.
        batch.begin(&mut hub);
        for event in [button(true, ROW_POINT), button(false, ROW_POINT)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        batch.begin(&mut hub);
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Delete, KeyModifiers::empty()),
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(state.service.objects().len(), 2, "nothing was removed");
            assert!(
                hub.error
                    .as_deref()
                    .unwrap_or_default()
                    .contains("detach the children first"),
                "the in-use refusal names the correction path: {:?}",
                hub.error
            );
        }
        // Detach the child through the service, then the parent's
        // delete succeeds — and deleting down to EMPTY leaves the
        // editor honest: no object renders or picks. Each delete
        // clears the selection, so each next delete begins with a
        // fresh row-0 press (the forest re-derives: the remaining
        // roots in id order).
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            state.service.set_object_parent(2, None).unwrap();
        }
        for _ in 0..2 {
            batch.begin(&mut hub);
            for event in [button(true, ROW_POINT), button(false, ROW_POINT)] {
                dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
            }
            batch.begin(&mut hub);
            dispatch(
                &mut batch,
                &mut input,
                &mut geometry,
                &mut hub,
                key(Keycode::Delete, KeyModifiers::empty()),
            );
        }
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            assert!(
                state.service.objects().is_empty(),
                "the repeated deletes emptied the document"
            );
            assert!(hub.error.is_none(), "{:?}", hub.error);
        }
        // The delete-to-empty safety: a viewport press at the born
        // crate's old pixel picks NOTHING (the emptied document has
        // no phantom pick target).
        batch.begin(&mut hub);
        input.set_focus_owner(Some(edit::VIEWPORT));
        let phantom = pointer_pixel([0.0, 0.5, 0.0]);
        for event in [button(true, phantom), button(false, phantom)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            assert!(
                !state.edit.selected(),
                "the emptied room picks nothing — no phantom crate"
            );
            assert_eq!(state.outliner.selected(), None);
        }
        // The emptied state is DURABLE.
        hub.close_project().unwrap();
        let service = ProjectService::open(&project).unwrap();
        assert!(
            service.objects().is_empty(),
            "the emptied document survived the reopen"
        );
        service.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (Phase 1, slice d — the ruled hierarchy through the
    /// LIVE router, the owner's 2026-12-15 Option-A ruling): the
    /// parent/child composition is the translation chain-sum (a
    /// child's box renders and picks at its COMPOSED world pose); a
    /// reparent PRESERVES the object's world position (the local
    /// recomputed, exact at room scale) and leaves DESCENDANT locals
    /// untouched (their worlds carry through the preserved pose);
    /// the same-parent set is the identity no-op (nothing appended);
    /// the cycle-forming edge refuses typed with nothing installed;
    /// the machine's working pose FOLLOWS the recomputed local of
    /// the held object (clean — the reparent is durable at commit);
    /// UNDO restores the recorded parent ref and local triple
    /// BIT-FOR-BIT (never recomputed) and REDO re-applies them; and
    /// the whole hierarchy is durable through the reopen — with the
    /// recovery offering NO phantom translation undo for a reparent
    /// revision (the journal's parent-skip safety, requirement 3).
    #[test]
    fn author1_d_hierarchy_reparents_preserve_world_and_undo_restores_exactly() {
        use crate::app::ProjectService;
        let root = scratch_root();
        let project = root.join("Hierarchy Workshop");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(project.to_str().unwrap());
        hub.apply(Action::Confirm);
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the confirm opened the project");
            };
            state
                .service
                .create_object("Pallet".to_owned(), [2.0, 0.0, 1.0])
                .unwrap();
            state
                .service
                .create_object("Box".to_owned(), [3.0, 0.0, 2.0])
                .unwrap();
        }
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        let typed = |text: &str| Event::TextInput {
            timestamp: 0,
            window_id: 1,
            text: text.to_owned(),
        };
        let object = |hub: &Hub, id: u64| match &hub.screen {
            Screen::Project(state) => state
                .service
                .object_with(id)
                .expect("a held object")
                .clone(),
            _ => panic!("the project stays open"),
        };
        let reparent = |hub: &mut Hub,
                        batch: &mut EditorInput,
                        input: &mut InputState,
                        geometry: &mut Geometry,
                        row: [f32; 2],
                        parent: &str| {
            batch.begin(hub);
            for event in [button(true, row), button(false, row)] {
                dispatch(batch, input, geometry, hub, event);
            }
            batch.begin(hub);
            dispatch(batch, input, geometry, hub, button(true, PARENT_POINT));
            dispatch(batch, input, geometry, hub, typed(parent));
            dispatch(
                batch,
                input,
                geometry,
                hub,
                key(Keycode::Return, KeyModifiers::empty()),
            );
        };
        // ATTACH: object 3 (world [3, 0, 2]) parents to object 2
        // (world [2, 0, 1]) — the world is PRESERVED (the local
        // recomputes to the offset [1, 0, 1], exact at room scale),
        // and the machine (holding object 3 through the row press)
        // FOLLOWS the recomputed local, clean.
        reparent(
            &mut hub,
            &mut batch,
            &mut input,
            &mut geometry,
            ROW_2_POINT,
            "2",
        );
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(object(&hub, 3).parent, Some(2), "the parent edge installed");
            assert_eq!(
                object(&hub, 3).translation.map(f32::to_bits),
                [1.0, 0.0, 1.0].map(f32::to_bits),
                "the local recomputed to the world-preserving offset"
            );
            assert_eq!(
                state.edit.translation().map(f32::to_bits),
                [1.0, 0.0, 1.0].map(f32::to_bits),
                "the machine's working pose followed the recomputed local"
            );
            assert!(
                !state.edit.dirty(),
                "the reparent is durable at commit (clean)"
            );
            assert_eq!(
                state.undo_depth(),
                1,
                "the reparent minted its ONE atomic undo record"
            );
            // The composed world is preserved EXACTLY at room scale.
            let world =
                crate::app::scene::composed_world_translation(state.service.objects(), 3).unwrap();
            assert_eq!(
                world.map(f32::to_bits),
                [3.0, 0.0, 2.0].map(f32::to_bits),
                "the composed world position is preserved exactly"
            );
        }
        // NESTED: object 2 parents to object 1 (the origin) — the
        // local stays [2, 0, 1] (the parent chain above it is the
        // zero origin), object 3's local is UNTOUCHED (its world
        // carries through the preserved pose — requirement 5).
        reparent(
            &mut hub,
            &mut batch,
            &mut input,
            &mut geometry,
            ROW_1_POINT,
            "1",
        );
        assert!(hub.error.is_none(), "{:?}", hub.error);
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(object(&hub, 2).parent, Some(1));
            assert_eq!(
                object(&hub, 2).translation.map(f32::to_bits),
                [2.0, 0.0, 1.0].map(f32::to_bits),
                "the attach to the origin parent keeps the local (the world already held it)"
            );
            assert_eq!(
                object(&hub, 3).translation.map(f32::to_bits),
                [1.0, 0.0, 1.0].map(f32::to_bits),
                "the DESCENDANT local is untouched (its world carries through)"
            );
            assert_eq!(
                crate::app::scene::composed_world_translation(state.service.objects(), 3)
                    .unwrap()
                    .map(f32::to_bits),
                [3.0, 0.0, 2.0].map(f32::to_bits),
                "the descendant's composed world still holds"
            );
        }
        // THE SAME-PARENT NO-OP: setting object 3's parent to 2
        // again appends NOTHING (the identity law, requirement 4).
        let head_before = journal_head(&project);
        reparent(
            &mut hub,
            &mut batch,
            &mut input,
            &mut geometry,
            ROW_2_POINT,
            "2",
        );
        assert!(hub.error.is_none(), "{:?}", hub.error);
        assert_eq!(
            journal_head(&project),
            head_before,
            "the same-parent set appended nothing (the identity no-op)"
        );
        // THE CYCLE-FORMING EDGE: parenting object 1 to its own
        // descendant 3 would close the ring — refused typed, nothing
        // installed.
        reparent(
            &mut hub,
            &mut batch,
            &mut input,
            &mut geometry,
            ROW_POINT,
            "3",
        );
        {
            let Screen::Project(_) = &hub.screen else {
                panic!("the project stays open");
            };
            assert!(
                hub.error
                    .as_deref()
                    .unwrap_or_default()
                    .contains("parent-cycle"),
                "the cycle refusal names the rule: {:?}",
                hub.error
            );
            assert_eq!(
                object(&hub, 1).parent,
                None,
                "the refused op installed nothing"
            );
            assert_eq!(
                object(&hub, 1).translation.map(f32::to_bits),
                [0.0; 3].map(f32::to_bits),
                "the refused op installed NEITHER field"
            );
        }
        // UNDO (twice — the two real reparents, newest first):
        // object 2's attach restores the RECORDED parent ref and
        // local triple BIT-FOR-BIT (never recomputed); object 3's
        // attach likewise.
        batch.begin(&mut hub);
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Z, KeyModifiers::LCTRLMOD),
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                object(&hub, 2).parent,
                None,
                "the undo restored the parent ref"
            );
            assert_eq!(
                object(&hub, 2).translation.map(f32::to_bits),
                [2.0, 0.0, 1.0].map(f32::to_bits),
                "the undo restored the recorded local triple verbatim"
            );
            assert_eq!(
                state.edit.translation().map(f32::to_bits),
                [0.0; 3].map(f32::to_bits),
                "the machine kept the held object's (1's — the cycle edge's row press \
                 retargeted it) pose: the undone op named object 2"
            );
        }
        batch.begin(&mut hub);
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Z, KeyModifiers::LCTRLMOD),
        );
        {
            let Screen::Project(state) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(
                object(&hub, 3).parent,
                None,
                "the undo restored the parent ref"
            );
            assert_eq!(
                object(&hub, 3).translation.map(f32::to_bits),
                [3.0, 0.0, 2.0].map(f32::to_bits),
                "the undo restored object 3's ORIGINAL local (the pre-attach world) verbatim"
            );
            assert_eq!(
                state.edit.translation().map(f32::to_bits),
                [0.0; 3].map(f32::to_bits),
                "the machine's held pose (object 1's) is untouched by object 3's restore"
            );
        }
        // REDO: object 3's attach re-applies the recorded pair
        // verbatim.
        batch.begin(&mut hub);
        dispatch(
            &mut batch,
            &mut input,
            &mut geometry,
            &mut hub,
            key(Keycode::Y, KeyModifiers::LCTRLMOD),
        );
        {
            let Screen::Project(_) = &hub.screen else {
                panic!("the project stays open");
            };
            assert_eq!(object(&hub, 3).parent, Some(2));
            assert_eq!(
                object(&hub, 3).translation.map(f32::to_bits),
                [1.0, 0.0, 1.0].map(f32::to_bits),
                "the redo re-applied the recorded forward pair verbatim"
            );
        }
        // DURABILITY + THE RECOVERY SAFETY (requirement 3,
        // P0-EDITOR-2's whole-document walk): the hierarchy survives
        // the reopen, and the recovery serves the reparent chain's
        // history as COMBINED ops in revision order — every step
        // restores a parent EDGE with its local (never the phantom
        // translation-only undo the ruling's requirement 3 forbids;
        // the base tree's first-object projection hid the whole
        // chain, offering nothing where the combined ops belong).
        hub.close_project().unwrap();
        let mut reopened = ProjectService::open(&project).unwrap();
        assert_eq!(
            reopened.object_with(3).unwrap().parent,
            Some(2),
            "the hierarchy survived the reopen"
        );
        assert_eq!(
            reopened
                .object_with(3)
                .unwrap()
                .translation
                .map(f32::to_bits),
            [1.0, 0.0, 1.0].map(f32::to_bits),
            "the recomputed local survived the reopen"
        );
        let depth = reopened.undo_depth();
        assert!(
            depth == 7,
            "the whole-document walk serves the reparent chain's history (the two \
             creates below the attaches included): {depth}"
        );
        // The recovered walk restores the recorded state in LIFO
        // order — the five reparent transitions this witness drove
        // (the redo, the two undos, the two attaches), then the two
        // creates below them (each its own structural op: its undo
        // removes the minted object).
        let mut restored = Vec::new();
        for _ in 0..depth {
            let step = reopened.undo().unwrap();
            assert!(step.applied);
            let id = step.object.expect("a recovered step names its object");
            assert!(
                id == 2 || id == 3,
                "no first-object phantom step: the step named {id}"
            );
            assert_eq!(step.rotation, None, "no rotation step in a reparent chain");
            assert_eq!(step.scale, None, "no scale step in a reparent chain");
            restored.push((id, reopened.object_with(id).map(|object| object.parent)));
        }
        assert_eq!(
            restored,
            vec![
                (3, Some(None)),
                (3, Some(Some(2))),
                (2, Some(Some(1))),
                (2, Some(None)),
                (3, Some(None)),
                (3, None),
                (2, None),
            ],
            "the combined ops restored the recorded parent edges in revision order, \
             then the creates' undos removed the minted objects"
        );
        assert!(
            !reopened.can_undo(),
            "the recovered history drained exactly"
        );
        reopened.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    /// WITNESS (Phase 1, slice e — the structural undo/redo
    /// orchestration through the LIVE router): the create's undo
    /// REMOVES the minted object (the selection displaced, the
    /// machine retargeted to the first remaining) and the redo
    /// re-creates it VERBATIM at its original id; the duplicate's
    /// undo removes the copy; the delete's undo RESTORES the
    /// recorded value verbatim (the restored object returns
    /// SELECTED) and the redo removes it again; the whole
    /// structural chain is DURABLE (each inverse/forward appends a
    /// revision — save, close, reopen hold the walked state); and
    /// the journal recovery serves the FIRST-object reparent as the
    /// COMBINED op (the recorded parent ref and local triple
    /// restore TOGETHER — never the phantom translation-only undo
    /// the ruling's requirement 3 forbids).
    #[test]
    fn author1_e_structural_undo_redo_and_the_reparent_recovery() {
        use crate::app::ProjectService;
        let root = scratch_root();
        let project = root.join("History Workshop");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(project.to_str().unwrap());
        hub.apply(Action::Confirm);
        let mut batch = EditorInput::default();
        let mut input = InputState::new();
        let mut geometry = LAUNCH;
        let drive = |hub: &mut Hub,
                     batch: &mut EditorInput,
                     input: &mut InputState,
                     geometry: &mut Geometry,
                     code: Keycode,
                     modifiers: KeyModifiers| {
            batch.begin(hub);
            dispatch(batch, input, geometry, hub, key(code, modifiers));
        };
        let objects = |hub: &Hub| match &hub.screen {
            Screen::Project(state) => state
                .service
                .objects()
                .iter()
                .map(|object| (object.id, object.name.clone(), object.translation))
                .collect::<Vec<_>>(),
            _ => panic!("the project stays open"),
        };
        let selected = |hub: &Hub| match &hub.screen {
            Screen::Project(state) => state.outliner.selected(),
            _ => panic!("the project stays open"),
        };
        // CREATE → UNDO removes → REDO re-creates verbatim.
        drive(
            &mut hub,
            &mut batch,
            &mut input,
            &mut geometry,
            Keycode::N,
            KeyModifiers::empty(),
        );
        assert_eq!(objects(&hub).len(), 2, "the create minted object 2");
        drive(
            &mut hub,
            &mut batch,
            &mut input,
            &mut geometry,
            Keycode::Z,
            KeyModifiers::LCTRLMOD,
        );
        assert_eq!(
            objects(&hub).len(),
            1,
            "the create's undo removed the minted object"
        );
        assert_eq!(selected(&hub), None, "the removal displaced the selection");
        drive(
            &mut hub,
            &mut batch,
            &mut input,
            &mut geometry,
            Keycode::Y,
            KeyModifiers::LCTRLMOD,
        );
        assert_eq!(
            objects(&hub),
            vec![
                (1, "Crate".to_owned(), [0.0; 3]),
                (2, "Object 2".to_owned(), [-2.5, 0.0, 0.0]),
            ],
            "the redo re-created the object VERBATIM at its original id"
        );
        // DUPLICATE → UNDO removes the copy.
        drive(
            &mut hub,
            &mut batch,
            &mut input,
            &mut geometry,
            Keycode::D,
            KeyModifiers::empty(),
        );
        assert_eq!(objects(&hub).len(), 3, "the duplicate minted the copy");
        drive(
            &mut hub,
            &mut batch,
            &mut input,
            &mut geometry,
            Keycode::Z,
            KeyModifiers::LCTRLMOD,
        );
        assert_eq!(
            objects(&hub).len(),
            2,
            "the duplicate's undo removed the copy"
        );
        // DELETE → UNDO restores verbatim (selected) → REDO removes.
        // (The duplicate's undo displaced the selection — re-select
        // object 2 through its row first.)
        batch.begin(&mut hub);
        for event in [button(true, ROW_1_POINT), button(false, ROW_1_POINT)] {
            dispatch(&mut batch, &mut input, &mut geometry, &mut hub, event);
        }
        drive(
            &mut hub,
            &mut batch,
            &mut input,
            &mut geometry,
            Keycode::Delete,
            KeyModifiers::empty(),
        );
        assert_eq!(
            objects(&hub).len(),
            1,
            "the delete removed the selected object"
        );
        drive(
            &mut hub,
            &mut batch,
            &mut input,
            &mut geometry,
            Keycode::Z,
            KeyModifiers::LCTRLMOD,
        );
        assert_eq!(
            objects(&hub),
            vec![
                (1, "Crate".to_owned(), [0.0; 3]),
                (2, "Object 2".to_owned(), [-2.5, 0.0, 0.0]),
            ],
            "the delete's undo restored the recorded value verbatim"
        );
        assert_eq!(
            selected(&hub),
            Some(2),
            "the restored object returned selected"
        );
        drive(
            &mut hub,
            &mut batch,
            &mut input,
            &mut geometry,
            Keycode::Y,
            KeyModifiers::LCTRLMOD,
        );
        assert_eq!(objects(&hub).len(), 1, "the redo removed it again");
        assert!(hub.error.is_none(), "{:?}", hub.error);
        // The walked state is DURABLE: save, close, reopen.
        drive(
            &mut hub,
            &mut batch,
            &mut input,
            &mut geometry,
            Keycode::S,
            KeyModifiers::empty(),
        );
        hub.close_project().unwrap();
        let service = ProjectService::open(&project).unwrap();
        assert_eq!(
            service
                .objects()
                .iter()
                .map(|object| (object.id, object.name.clone()))
                .collect::<Vec<_>>(),
            vec![(1, "Crate".to_owned())],
            "the structural undo chain's final state survived the reopen"
        );
        service.close().unwrap();
        // THE FIRST-OBJECT REPARENT RECOVERY (requirement 3's full
        // form): a fresh project whose FIRST object reparented —
        // reopen, and the recovery serves the COMBINED op.
        let project2 = root.join("Recovery Workshop");
        let mut hub = test_hub(&root);
        hub.apply(Action::Choose(ProjectChoice::New));
        hub.text(project2.to_str().unwrap());
        hub.apply(Action::Confirm);
        drive(
            &mut hub,
            &mut batch,
            &mut input,
            &mut geometry,
            Keycode::N,
            KeyModifiers::empty(),
        );
        {
            let Screen::Project(state) = &mut hub.screen else {
                panic!("the project stays open");
            };
            let world = [0.0, 0.0, 0.0];
            let parent_world = state
                .service
                .object_with(2)
                .map(|object| object.translation)
                .unwrap();
            let local = [
                world[0] - parent_world[0],
                world[1] - parent_world[1],
                world[2] - parent_world[2],
            ];
            state.service.set_object_parent(1, Some(2)).unwrap();
            assert_eq!(
                state
                    .service
                    .object_with(1)
                    .unwrap()
                    .translation
                    .map(f32::to_bits),
                local.map(f32::to_bits),
                "the first object's attach recomputed its world-preserving local"
            );
        }
        hub.close_project().unwrap();
        let mut reopened = ProjectService::open(&project2).unwrap();
        assert!(
            reopened.undo_depth() >= 1,
            "the first-object reparent recovered as history"
        );
        let outcome = reopened.undo().unwrap();
        assert!(outcome.applied, "the recovered combined op served");
        assert_eq!(
            reopened.object_with(1).unwrap().parent,
            None,
            "the recovery restored the PARENT ref (never the phantom translation-only undo)"
        );
        assert_eq!(
            reopened
                .object_with(1)
                .unwrap()
                .translation
                .map(f32::to_bits),
            [0.0; 3].map(f32::to_bits),
            "the recovery restored the local triple TOGETHER with the parent"
        );
        reopened.close().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }
}
