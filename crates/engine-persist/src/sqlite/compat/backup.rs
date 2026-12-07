//! SQLite's native online-backup API (the pinned `rusqlite` surface).

use super::error::error_from_handle;
use super::ffi;
use super::{Connection, Result};
use std::borrow::Cow;
use std::ffi::{CStr, CString, c_int};
use std::marker::PhantomData;
use std::path::Path;
use std::thread;
use std::time::Duration;

/// A database name accepted by the backup APIs (`"main"`, `"temp"`, ...).
pub trait Name: std::fmt::Debug {
    #[doc(hidden)]
    fn as_cstr(&self) -> Result<Cow<'_, CStr>>;
}

impl Name for &str {
    fn as_cstr(&self) -> Result<Cow<'_, CStr>> {
        Ok(Cow::Owned(CString::new(*self)?))
    }
}

impl Name for &CStr {
    fn as_cstr(&self) -> Result<Cow<'_, CStr>> {
        Ok(Cow::Borrowed(self))
    }
}

/// Possible successful results of a backup step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum StepResult {
    Done,
    More,
    Busy,
    Locked,
}

/// Progress of a backup as of its latest step.
#[derive(Clone, Copy, Debug)]
pub struct Progress {
    pub remaining: c_int,
    pub pagecount: c_int,
}

/// A handle to an online SQLite backup.
pub struct Backup<'from, 'to> {
    phantom_from: PhantomData<&'from Connection>,
    to: &'to Connection,
    raw: *mut ffi::sqlite3_backup,
}

impl<'from, 'to> Backup<'from, 'to> {
    /// Create a backup from `from` into `to` using `main` on both sides.
    pub fn new(from: &'from Connection, to: &'to mut Connection) -> Result<Self> {
        Self::new_with_names(from, "main", to, "main")
    }

    /// Create a backup using explicit source and destination database names.
    pub fn new_with_names<F: Name, T: Name>(
        from: &'from Connection,
        from_name: F,
        to: &'to mut Connection,
        to_name: T,
    ) -> Result<Self> {
        let from_name = from_name.as_cstr()?;
        let to_name = to_name.as_cstr()?;
        // SAFETY: both connections are live; the resulting handle is owned by
        // the Backup and finished exactly once in Drop.
        let raw = ffi::backup_init(to.handle(), &to_name, from.handle(), &from_name);
        if raw.is_null() {
            // SAFETY: the destination handle carries SQLite's error detail.
            return Err(unsafe { error_from_handle(to.handle(), ffi::errcode(to.handle())) });
        }
        Ok(Self {
            phantom_from: PhantomData,
            to,
            raw,
        })
    }

    /// Get progress as of the most recent step.
    #[must_use]
    pub fn progress(&self) -> Progress {
        Progress {
            remaining: ffi::backup_remaining(self.raw),
            pagecount: ffi::backup_pagecount(self.raw),
        }
    }

    /// Attempt to copy `num_pages` pages (`< 0` means all remaining pages).
    pub fn step(&self, num_pages: c_int) -> Result<StepResult> {
        match ffi::backup_step(self.raw, num_pages) {
            ffi::SQLITE_DONE => Ok(StepResult::Done),
            ffi::SQLITE_OK => Ok(StepResult::More),
            ffi::SQLITE_BUSY => Ok(StepResult::Busy),
            ffi::SQLITE_LOCKED => Ok(StepResult::Locked),
            code => self.to.decode_result(code).map(|()| StepResult::More),
        }
    }

    /// Run the entire backup, optionally sleeping between page batches.
    pub fn run_to_completion(
        &self,
        pages_per_step: c_int,
        pause_between_pages: Duration,
        progress: Option<fn(Progress)>,
    ) -> Result<()> {
        assert!(pages_per_step > 0, "pages_per_step must be positive");
        loop {
            match self.step(pages_per_step)? {
                StepResult::Done => return Ok(()),
                StepResult::More => {}
                StepResult::Busy | StepResult::Locked => {
                    thread::sleep(pause_between_pages);
                }
            }
            if let Some(progress) = progress {
                progress(self.progress());
            }
        }
    }
}

impl Drop for Backup<'_, '_> {
    fn drop(&mut self) {
        ffi::backup_finish(self.raw);
    }
}

impl Connection {
    /// Restore `src_path` into the named database with optional progress.
    pub fn restore<N: Name, P: AsRef<Path>, F: Fn(Progress)>(
        &mut self,
        name: N,
        src_path: P,
        progress: Option<F>,
    ) -> Result<()> {
        use StepResult::{Busy, Done, Locked, More};

        let src = Self::open(src_path)?;
        let restore = Backup::new_with_names(&src, "main", self, name)?;
        let mut state = More;
        let mut busy_count = 0;
        while state == More || state == Busy {
            state = restore.step(100)?;
            if let Some(ref progress) = progress {
                progress(restore.progress());
            }
            if state == Busy {
                busy_count += 1;
                if busy_count >= 3 {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
        match state {
            Done => Ok(()),
            Busy => {
                // SAFETY: null is the rusqlite backup error-probe convention.
                Err(unsafe { error_from_handle(std::ptr::null_mut(), ffi::SQLITE_BUSY) })
            }
            Locked => {
                // SAFETY: null is the rusqlite backup error-probe convention.
                Err(unsafe { error_from_handle(std::ptr::null_mut(), ffi::SQLITE_LOCKED) })
            }
            More => unreachable!(),
        }
    }
}
