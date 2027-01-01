//! Project selection, opening, saving, and recent directory preferences.
use super::{
    Composition, FocusTarget, Hub, PathField, ProjectChoice, ProjectScreen, RECENT_PAGE_SIZE,
    Screen,
};
use crate::app::{
    ProjectService,
    edit::EditMachine,
    inspector::Inspector,
    outliner::Outliner,
    preferences::{Preferences, PreferencesStore},
};
use std::{
    io,
    path::{Path, PathBuf},
};
impl Hub {
    pub(super) fn browse_dialog(
        &self,
    ) -> Option<(engine_shell::dialog::PathDialog, Option<&Path>)> {
        use engine_shell::dialog::PathDialog;
        match &self.screen {
            Screen::Project(state) if state.import.is_some() => Some((
                PathDialog::File {
                    label: c"glTF meshes",
                    extensions: c"glb;gltf",
                },
                Some(state.service.root()),
            )),
            Screen::Path { .. } | Screen::Settings(_) => {
                Some((PathDialog::Folder, self.preferences.project_directory()))
            }
            _ => None,
        }
    }

    pub(super) fn finish_browse(&mut self, selection: engine_shell::dialog::PathSelection) {
        let mut path = match selection {
            Ok(Some(path)) => path,
            // A cancelled picker leaves the form live — the field
            // retakes keyboard focus so typing continues (the
            // Browse press left it on the button).
            Ok(None) => {
                self.refocus_path_field();
                return;
            }
            Err(error) => {
                self.error = Some(format!("Open file browser. {error}"));
                self.refocus_path_field();
                return;
            }
        };
        let field = match &mut self.screen {
            Screen::Path {
                choice: ProjectChoice::New,
                field,
            } => {
                // New projects require a fresh directory. The picker supplies
                // the parent and the field keeps any name already entered.
                let leaf = if field.value.ends_with(std::path::is_separator) {
                    None
                } else {
                    Path::new(&field.value).file_name()
                };
                path.push(leaf.unwrap_or_default());
                field
            }
            Screen::Path { field, .. } | Screen::Settings(field) => field,
            Screen::Project(state) => {
                let Some(field) = state.import.as_mut() else {
                    return;
                };
                field
            }
            _ => return,
        };
        let mut replacement = PathField::default();
        match path
            .to_str()
            .ok_or("The path cannot be displayed as UTF-8.")
            .and_then(|value| replacement.insert(value))
        {
            Ok(()) => {
                *field = replacement;
                self.keyboard_focus = Some(FocusTarget::Path);
                self.error = None;
            }
            Err(error) => {
                self.error = Some(error.to_owned());
                self.refocus_path_field();
            }
        }
    }

    pub(super) fn confirm_path(&mut self) {
        let Screen::Path { choice, field } = &self.screen else {
            return;
        };
        if field.value.is_empty() {
            self.error = Some("Enter a project folder path.".to_owned());
            // The refused confirm leaves the form live — the field
            // retakes keyboard focus so typing continues.
            self.refocus_path_field();
            return;
        }
        let path = Path::new(&field.value);
        let result = match choice {
            ProjectChoice::New => match self.preferences.project_directory() {
                Some(directory) if !path.is_absolute() => {
                    ProjectService::create(&directory.join(path))
                }
                _ => ProjectService::create(path),
            },
            ProjectChoice::Open => ProjectService::open(path),
        };
        self.opened_project(result);
    }

    pub(super) fn opened_project(&mut self, result: crate::app::ServiceResult<ProjectService>) {
        match result {
            Ok(project) => {
                self.error = None;
                self.update_preferences(|store| store.record_opened_project(project.root()));
                // The edit machine is born from the durable state of
                // the document's FIRST object (the D2 compatibility
                // view's target): clean, nothing selected (a
                // reopened project starts clean — the M2 contract),
                // and the machine retargets from there as the
                // author selects (the Phase-1 stable-ID
                // unification). The M3 state starts equally clean:
                // the op history EMPTY (the in-session minting
                // surface dies at close), while the M4
                // journal-as-undo adapter recovers the
                // restart-SURVIVING history from the journal's
                // scene-family chain into its tail beside it (the
                // m4 witnesses pin the survival; the m3e exit
                // demonstration pins the stack's own death). The
                // outliner selects nothing, no numeric entry in
                // flight. The M5 placed-mesh composition starts
                // STALE: the first hub frame composes the scene
                // the references name (a referenced project's mesh
                // attaches; an assetless project's compose produces
                // the room form the loop deduplicates against its
                // live attach).
                let born = project.object();
                let edit = EditMachine::new(born.id, born.translation, born.rotation, born.scale);
                self.screen = Screen::Project(Box::new(ProjectScreen {
                    service: project,
                    edit,
                    refusal: None,
                    outliner: Outliner::new(),
                    inspector: Inspector::new(),
                    play: None,
                    preview_shadows: false,
                    import: None,
                    importing_pusher: false,
                    bind: None,
                    bind_presets: None,
                    composition: Composition {
                        player: None,
                        placed_vertices: None,
                        placed: Vec::new(),
                        stale: true,
                    },
                }));
                // GIZMO-2: the machine's effective snap configuration
                // loads from the persisted preferences at open (the
                // machine is born with the OFF defaults).
                self.sync_gizmo_snap();
            }
            Err(error) => {
                self.error = Some(error.to_string());
                // A create/open refusal leaves the form live — the
                // field retakes keyboard focus so typing continues.
                self.refocus_path_field();
            }
        }
    }

    /// The hub-internal save path: the working translation writes
    /// through `ProjectService::apply_edit` — the same path the
    /// `--app move` terminal scaffold drives — and a successful
    /// write clears the dirty flag. Errors surface in the hub's
    /// error line (a stale parent asks for a reopen; a non-finite
    /// translation can never reach here — the machine's finiteness
    /// guard holds it).
    ///
    /// P0-EDITOR-2 (the owner's A law — Save accounts for ALL
    /// pending edits): the flush set is EVERY stashed pending entry
    /// plus the HELD object's working transform (when it differs
    /// from its own baseline), stable-id order — one whole-transform
    /// revision per object, exactly the held object's own save
    /// gesture. A failure stops the flush and retains every
    /// un-flushed entry (the dirty indicator stays honest; the
    /// stale/uncertain write protections close the channel through
    /// `ensure_writable` exactly as every append's do); only the
    /// objects whose flush was accepted leave the pending state.
    pub(super) fn save_project(&mut self) {
        let Screen::Project(state) = &mut self.screen else {
            return;
        };
        if state.edit.drag_in_flight() {
            self.error = Some("Release or cancel the drag before saving.".to_owned());
            return;
        }
        // The pr283 review's MEDIUM-2: the emptied document names
        // the empty scene itself (the P2-2 explicit-at-the-door
        // law — never an error naming a removed object).
        if state.edit.grounded() {
            self.error =
                Some("the empty scene holds no object to save — create an object first".to_owned());
            return;
        }
        // The flush set: the held object's working transform (when
        // dirty) plus every stashed pending entry, stable-id order
        // (deterministic; the held object's own triple is the same
        // whole-transform shape every entry is).
        let held = state.edit.held();
        let mut flush: Vec<crate::app::edit::PendingEntry> = state.edit.pending_entries();
        if state.edit.held_transform_dirty() {
            flush.push((
                held,
                state.edit.translation(),
                state.edit.rotation(),
                state.edit.scale(),
            ));
        }
        flush.sort_by_key(|entry| entry.0);
        let mut failure = None;
        for (id, translation, rotation, scale) in flush {
            match state
                .service
                .save_working_transform(id, translation, rotation, scale)
            {
                Ok(_) => {
                    if id == held {
                        state.edit.mark_saved();
                    } else {
                        state.edit.forget_pending(id);
                    }
                }
                Err(error) => {
                    failure = Some(error.to_string());
                    break;
                }
            }
        }
        match failure {
            None => self.error = None,
            Some(error) => self.error = Some(error),
        }
    }
    pub(super) fn visible_recents(&self) -> &[PathBuf] {
        let Screen::Recent { page } = self.screen else {
            return &[];
        };
        self.preferences
            .recent_projects()
            .chunks(RECENT_PAGE_SIZE)
            .nth(page)
            .unwrap_or_default()
    }

    pub(super) fn recent_last_page(&self) -> usize {
        self.preferences
            .recent_projects()
            .len()
            .div_ceil(RECENT_PAGE_SIZE)
            .saturating_sub(1)
    }

    pub(super) fn recent_page(&mut self, next: bool) {
        let last = self.recent_last_page();
        if let Screen::Recent { page } = &mut self.screen {
            *page = if next {
                (*page + 1).min(last)
            } else {
                page.saturating_sub(1)
            };
            self.error = None;
        }
    }

    pub(super) fn remove_recent(&mut self, slot: usize) {
        let Some(path) = self.visible_recents().get(slot).cloned() else {
            return;
        };
        self.error = None;
        if !self.update_preferences(|store| store.forget_recent_project(&path)) {
            return;
        }
        let last = self.recent_last_page();
        if let Screen::Recent { page } = &mut self.screen {
            *page = (*page).min(last);
        }
    }

    pub(super) fn save_project_directory(&mut self) {
        let Screen::Settings(field) = &self.screen else {
            return;
        };
        if field.value.is_empty() {
            self.error = Some("Enter an existing folder or select Reset.".to_owned());
            self.refocus_path_field();
            return;
        }
        self.set_project_directory(Some(PathBuf::from(&field.value)));
    }

    pub(super) fn set_project_directory(&mut self, directory: Option<PathBuf>) {
        self.error = None;
        if self.update_preferences(|store| store.set_project_directory(directory.as_deref()))
            && let Screen::Settings(field) = &mut self.screen
        {
            *field = PathField::default();
        }
    }

    pub(super) fn update_preferences(
        &mut self,
        operation: impl FnOnce(&PreferencesStore) -> io::Result<Preferences>,
    ) -> bool {
        let result = self
            .store
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|store| operation(store).map_err(|error| error.to_string()));
        match result {
            Ok(preferences) => {
                self.preferences = preferences;
                self.preferences_error = None;
                true
            }
            Err(error) => {
                self.preferences_error = Some(format!("Local preferences. {error}"));
                false
            }
        }
    }

    /// Even a failed presentation can hold the project's writer lock.
    pub(super) fn finish_window(&mut self, result: Result<(), String>) -> Result<(), String> {
        window_outcome(result, self.close_project())
    }

    pub(super) fn close_project(&mut self) -> Result<(), String> {
        if let Screen::Project(state) = std::mem::replace(&mut self.screen, Screen::Home) {
            state
                .service
                .close()
                .map_err(|error| format!("Close project failed. {error}"))?;
        }
        Ok(())
    }
}

pub(super) fn window_outcome(
    result: Result<(), String>,
    close: Result<(), String>,
) -> Result<(), String> {
    match (result, close) {
        (Err(primary), Err(cleanup)) => Err(format!("{primary}\n{cleanup}")),
        (Ok(()), close) => close,
        (result, Ok(())) => result,
    }
}
