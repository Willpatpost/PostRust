//! Single-selection native dialogs. SDL can invoke the callback on another
//! thread or before the show call returns. The callback owns its request and
//! sends an owned path back to the window thread.
//!
//! The pinned sdl3 0.20 dialog wrapper boxes its callback without reclaiming
//! it and drops the filter array on return. Use SDL's dialog ABI here so both
//! allocations have exactly the lifetime of the native request.
#![allow(unsafe_code)]

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::mpsc::{self, Receiver, Sender};

use sdl3::sys::dialog::{SDL_DialogFileFilter, SDL_ShowOpenFileDialog, SDL_ShowOpenFolderDialog};

use crate::ShellApp;

pub enum PathDialog {
    Folder,
    File {
        label: &'static CStr,
        extensions: &'static CStr,
    },
}

pub type PathSelection = Result<Option<PathBuf>, String>;

struct Request {
    result: Sender<PathSelection>,
    directory: Option<CString>,
    filter: Option<SDL_DialogFileFilter>,
}

unsafe extern "C" fn selected(data: *mut c_void, paths: *const *const c_char, _: c_int) {
    // SAFETY: show_path_dialog transfers this box to SDL for one callback.
    // The filter contains only pointers to immutable static C strings.
    let request = unsafe { Box::from_raw(data.cast::<Request>()) };
    let result = if paths.is_null() {
        Err(sdl3::get_error().to_string())
    } else {
        // SAFETY: SDL supplies a null-terminated list valid until we return.
        let path = unsafe { *paths };
        if path.is_null() {
            Ok(None)
        } else {
            // SAFETY: a non-null entry is a NUL-terminated SDL path.
            unsafe { CStr::from_ptr(path) }
                .to_str()
                .map(|value| Some(PathBuf::from(value)))
                .map_err(|_| "The selected path cannot be displayed as UTF-8.".to_owned())
        }
    };
    let _ = request.result.send(result);
}

impl ShellApp {
    /// Launch on the window thread and continue pumping SDL events while pending.
    pub fn show_path_dialog(
        &self,
        kind: PathDialog,
        directory: Option<&Path>,
    ) -> Receiver<PathSelection> {
        let (result, receiver) = mpsc::channel();
        let request = Box::new(Request {
            result,
            // SDL's Windows file dialog distinguishes a starting directory
            // from an initial filename by its trailing directory separator.
            directory: directory
                .filter(|path| !path.as_os_str().is_empty())
                .and_then(|path| {
                    let mut location = path.to_str()?.to_owned();
                    if !location.ends_with(std::path::is_separator) {
                        location.push(std::path::MAIN_SEPARATOR);
                    }
                    CString::new(location).ok()
                }),
            filter: match kind {
                PathDialog::Folder => None,
                PathDialog::File { label, extensions } => Some(SDL_DialogFileFilter {
                    name: label.as_ptr(),
                    pattern: extensions.as_ptr(),
                }),
            },
        });
        let directory = request
            .directory
            .as_ref()
            .map_or(ptr::null(), |s| s.as_ptr());
        let filter = request.filter.as_ref().map(ptr::from_ref);
        let data = Box::into_raw(request).cast();
        // SAFETY: the SDL window is live at launch. All request pointers are
        // backed by the callback-owned allocation or static strings. No caller
        // accesses the allocation after either show call, even on inline error.
        unsafe {
            if let Some(filter) = filter {
                SDL_ShowOpenFileDialog(
                    Some(selected),
                    data,
                    self.window().raw(),
                    filter,
                    1,
                    directory,
                    false,
                );
            } else {
                SDL_ShowOpenFolderDialog(
                    Some(selected),
                    data,
                    self.window().raw(),
                    directory,
                    false,
                );
            }
        }
        receiver
    }
}
