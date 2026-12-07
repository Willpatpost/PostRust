//! The narrow C-API boundary transcribed from the pinned SQLite 3.54.1
//! header. Raw declarations stay in this module; the wrapper in `super`
//! owns every call site. Nothing here is reachable without the `sqlite`
//! feature.

// The declarations transcribe SQLite's C header names verbatim; renaming them
// would break the fidelity of the transcription (rusqlite's raw `ffi` module
// is likewise exempt from the camel-case lint).
#![allow(non_camel_case_types)]
// THE SQLITE PROVIDER'S SCOPED FFI EXCEPTION: this module owns every raw C
// call and every `unsafe` block in the provider. The safe wrappers below are
// the boundary: the connection/statement/backup/error modules above it stay
// safe code. Each block carries its own SAFETY contract.
#![allow(unsafe_code)]

use std::ffi::{c_char, c_int, c_void};
use std::fmt;

pub const SQLITE_OK: c_int = 0;
pub const SQLITE_ERROR: c_int = 1;
pub const SQLITE_INTERNAL: c_int = 2;
pub const SQLITE_PERM: c_int = 3;
pub const SQLITE_ABORT: c_int = 4;
pub const SQLITE_BUSY: c_int = 5;
pub const SQLITE_LOCKED: c_int = 6;
pub const SQLITE_NOMEM: c_int = 7;
pub const SQLITE_READONLY: c_int = 8;
pub const SQLITE_INTERRUPT: c_int = 9;
pub const SQLITE_IOERR: c_int = 10;
pub const SQLITE_CORRUPT: c_int = 11;
pub const SQLITE_NOTFOUND: c_int = 12;
pub const SQLITE_FULL: c_int = 13;
pub const SQLITE_CANTOPEN: c_int = 14;
pub const SQLITE_PROTOCOL: c_int = 15;
pub const SQLITE_EMPTY: c_int = 16;
pub const SQLITE_SCHEMA: c_int = 17;
pub const SQLITE_TOOBIG: c_int = 18;
pub const SQLITE_CONSTRAINT: c_int = 19;
pub const SQLITE_MISMATCH: c_int = 20;
pub const SQLITE_MISUSE: c_int = 21;
pub const SQLITE_NOLFS: c_int = 22;
pub const SQLITE_AUTH: c_int = 23;
pub const SQLITE_FORMAT: c_int = 24;
pub const SQLITE_RANGE: c_int = 25;
pub const SQLITE_NOTADB: c_int = 26;
pub const SQLITE_NOTICE: c_int = 27;
pub const SQLITE_WARNING: c_int = 28;
pub const SQLITE_ROW: c_int = 100;
pub const SQLITE_DONE: c_int = 101;

pub const SQLITE_INTEGER: c_int = 1;
pub const SQLITE_FLOAT: c_int = 2;
pub const SQLITE_TEXT: c_int = 3;
pub const SQLITE_BLOB: c_int = 4;
pub const SQLITE_NULL: c_int = 5;

pub const SQLITE_OPEN_READONLY: c_int = 0x0000_0001;
pub const SQLITE_OPEN_READWRITE: c_int = 0x0000_0002;
pub const SQLITE_OPEN_CREATE: c_int = 0x0000_0004;
pub const SQLITE_OPEN_URI: c_int = 0x0000_0040;
pub const SQLITE_OPEN_MEMORY: c_int = 0x0000_0080;
pub const SQLITE_OPEN_NOMUTEX: c_int = 0x0000_8000;
pub const SQLITE_OPEN_FULLMUTEX: c_int = 0x0001_0000;
pub const SQLITE_OPEN_SHAREDCACHE: c_int = 0x0002_0000;
pub const SQLITE_OPEN_PRIVATECACHE: c_int = 0x0004_0000;
pub const SQLITE_OPEN_NOFOLLOW: c_int = 0x0100_0000;
pub const SQLITE_OPEN_EXRESCODE: c_int = 0x0200_0000;

pub const SQLITE_LIMIT_LENGTH: c_int = 0;
pub const SQLITE_LIMIT_SQL_LENGTH: c_int = 1;
pub const SQLITE_LIMIT_COLUMN: c_int = 2;
pub const SQLITE_LIMIT_EXPR_DEPTH: c_int = 3;
pub const SQLITE_LIMIT_COMPOUND_SELECT: c_int = 4;
pub const SQLITE_LIMIT_VDBE_OP: c_int = 5;
pub const SQLITE_LIMIT_FUNCTION_ARG: c_int = 6;
pub const SQLITE_LIMIT_ATTACHED: c_int = 7;
pub const SQLITE_LIMIT_LIKE_PATTERN_LENGTH: c_int = 8;
pub const SQLITE_LIMIT_VARIABLE_NUMBER: c_int = 9;
pub const SQLITE_LIMIT_TRIGGER_DEPTH: c_int = 10;
pub const SQLITE_LIMIT_WORKER_THREADS: c_int = 11;
pub const SQLITE_LIMIT_PARSER_DEPTH: c_int = 12;

/// SQLite's C result-code projection: extended codes preserve the low byte
/// primary category, exactly as `libsqlite3-sys`'s `Error::new` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorCode {
    Unknown,
    InternalMalfunction,
    PermissionDenied,
    OperationAborted,
    DatabaseBusy,
    DatabaseLocked,
    OutOfMemory,
    ReadOnly,
    OperationInterrupted,
    SystemIoFailure,
    DatabaseCorrupt,
    NotFound,
    DiskFull,
    CannotOpen,
    FileLockingProtocolFailed,
    SchemaChanged,
    TooBig,
    ConstraintViolation,
    TypeMismatch,
    ApiMisuse,
    NoLargeFileSupport,
    AuthorizationForStatementDenied,
    ParameterOutOfRange,
    NotADatabase,
}

impl ErrorCode {
    pub fn from_code(code: c_int) -> Self {
        match code & 0xff {
            SQLITE_INTERNAL => Self::InternalMalfunction,
            SQLITE_PERM => Self::PermissionDenied,
            SQLITE_ABORT => Self::OperationAborted,
            SQLITE_BUSY => Self::DatabaseBusy,
            SQLITE_LOCKED => Self::DatabaseLocked,
            SQLITE_NOMEM => Self::OutOfMemory,
            SQLITE_READONLY => Self::ReadOnly,
            SQLITE_INTERRUPT => Self::OperationInterrupted,
            SQLITE_IOERR => Self::SystemIoFailure,
            SQLITE_CORRUPT => Self::DatabaseCorrupt,
            SQLITE_NOTFOUND => Self::NotFound,
            SQLITE_FULL => Self::DiskFull,
            SQLITE_CANTOPEN => Self::CannotOpen,
            SQLITE_PROTOCOL => Self::FileLockingProtocolFailed,
            SQLITE_SCHEMA => Self::SchemaChanged,
            SQLITE_TOOBIG => Self::TooBig,
            SQLITE_CONSTRAINT => Self::ConstraintViolation,
            SQLITE_MISMATCH => Self::TypeMismatch,
            SQLITE_MISUSE => Self::ApiMisuse,
            SQLITE_NOLFS => Self::NoLargeFileSupport,
            SQLITE_AUTH => Self::AuthorizationForStatementDenied,
            SQLITE_RANGE => Self::ParameterOutOfRange,
            SQLITE_NOTADB => Self::NotADatabase,
            _ => Self::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error {
    pub code: ErrorCode,
    pub extended_code: c_int,
}

impl Error {
    #[must_use]
    pub fn new(result_code: c_int) -> Self {
        Self {
            code: ErrorCode::from_code(result_code),
            extended_code: result_code,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Error code {}: {}",
            self.extended_code,
            code_to_str(self.extended_code)
        )
    }
}

impl std::error::Error for Error {
    fn description(&self) -> &str {
        code_to_str(self.extended_code)
    }
}

#[must_use]
pub fn code_to_str(code: c_int) -> &'static str {
    // SAFETY: SQLite returns a process-lifetime static string or null.
    let err_str = unsafe { sqlite3_errstr(code) };
    if err_str.is_null() {
        "Unknown errod code"
    } else {
        // SAFETY: SQLite's error strings are plain ASCII.
        unsafe { std::ffi::CStr::from_ptr(err_str) }
            .to_str()
            .unwrap()
    }
}

#[repr(C)]
pub struct sqlite3 {
    _private: [u8; 0],
}
#[repr(C)]
pub struct sqlite3_stmt {
    _private: [u8; 0],
}
#[repr(C)]
pub struct sqlite3_backup {
    _private: [u8; 0],
}
#[repr(C)]
pub struct sqlite3_mutex {
    _private: [u8; 0],
}

pub type sqlite3_destructor_type = Option<unsafe extern "C" fn(*mut c_void)>;

unsafe extern "C" {
    pub fn sqlite3_open_v2(
        filename: *const c_char,
        pp_db: *mut *mut sqlite3,
        flags: c_int,
        z_vfs: *const c_char,
    ) -> c_int;
    pub fn sqlite3_close(db: *mut sqlite3) -> c_int;
    pub fn sqlite3_close_v2(db: *mut sqlite3) -> c_int;
    pub fn sqlite3_exec(
        db: *mut sqlite3,
        sql: *const c_char,
        callback: Option<
            unsafe extern "C" fn(*mut c_void, c_int, *mut *mut c_char, *mut *mut c_char) -> c_int,
        >,
        arg: *mut c_void,
        errmsg: *mut *mut c_char,
    ) -> c_int;
    pub fn sqlite3_extended_result_codes(db: *mut sqlite3, onoff: c_int) -> c_int;
    pub fn sqlite3_busy_timeout(db: *mut sqlite3, ms: c_int) -> c_int;
    pub fn sqlite3_get_autocommit(db: *mut sqlite3) -> c_int;
    pub fn sqlite3_errcode(db: *mut sqlite3) -> c_int;
    pub fn sqlite3_errmsg(db: *mut sqlite3) -> *const c_char;
    pub fn sqlite3_errstr(rc: c_int) -> *const c_char;
    pub fn sqlite3_error_offset(db: *mut sqlite3) -> c_int;
    pub fn sqlite3_limit(db: *mut sqlite3, id: c_int, new_val: c_int) -> c_int;
    pub fn sqlite3_changes(db: *mut sqlite3) -> c_int;
    pub fn sqlite3_changes64(db: *mut sqlite3) -> i64;
    pub fn sqlite3_last_insert_rowid(db: *mut sqlite3) -> i64;
    pub fn sqlite3_threadsafe() -> c_int;
    pub fn sqlite3_mutex_alloc(id: c_int) -> *mut sqlite3_mutex;
    pub fn sqlite3_mutex_free(mutex: *mut sqlite3_mutex);
    pub fn sqlite3_db_filename(db: *mut sqlite3, db_name: *const c_char) -> *const c_char;

    pub fn sqlite3_prepare_v2(
        db: *mut sqlite3,
        sql: *const c_char,
        n_byte: c_int,
        stmt: *mut *mut sqlite3_stmt,
        tail: *mut *const c_char,
    ) -> c_int;
    pub fn sqlite3_step(stmt: *mut sqlite3_stmt) -> c_int;
    pub fn sqlite3_reset(stmt: *mut sqlite3_stmt) -> c_int;
    pub fn sqlite3_finalize(stmt: *mut sqlite3_stmt) -> c_int;
    pub fn sqlite3_clear_bindings(stmt: *mut sqlite3_stmt) -> c_int;
    pub fn sqlite3_bind_parameter_count(stmt: *mut sqlite3_stmt) -> c_int;
    pub fn sqlite3_bind_parameter_index(stmt: *mut sqlite3_stmt, name: *const c_char) -> c_int;
    pub fn sqlite3_bind_parameter_name(stmt: *mut sqlite3_stmt, index: c_int) -> *const c_char;
    pub fn sqlite3_bind_null(stmt: *mut sqlite3_stmt, index: c_int) -> c_int;
    pub fn sqlite3_bind_int64(stmt: *mut sqlite3_stmt, index: c_int, value: i64) -> c_int;
    pub fn sqlite3_bind_double(stmt: *mut sqlite3_stmt, index: c_int, value: f64) -> c_int;
    pub fn sqlite3_bind_text(
        stmt: *mut sqlite3_stmt,
        index: c_int,
        value: *const c_char,
        n_byte: c_int,
        destructor: sqlite3_destructor_type,
    ) -> c_int;
    pub fn sqlite3_bind_blob(
        stmt: *mut sqlite3_stmt,
        index: c_int,
        value: *const c_void,
        n_byte: c_int,
        destructor: sqlite3_destructor_type,
    ) -> c_int;
    pub fn sqlite3_column_count(stmt: *mut sqlite3_stmt) -> c_int;
    pub fn sqlite3_column_type(stmt: *mut sqlite3_stmt, index: c_int) -> c_int;
    pub fn sqlite3_column_int64(stmt: *mut sqlite3_stmt, index: c_int) -> i64;
    pub fn sqlite3_column_double(stmt: *mut sqlite3_stmt, index: c_int) -> f64;
    pub fn sqlite3_column_text(stmt: *mut sqlite3_stmt, index: c_int) -> *const u8;
    pub fn sqlite3_column_blob(stmt: *mut sqlite3_stmt, index: c_int) -> *const c_void;
    pub fn sqlite3_column_bytes(stmt: *mut sqlite3_stmt, index: c_int) -> c_int;
    pub fn sqlite3_column_name(stmt: *mut sqlite3_stmt, index: c_int) -> *const c_char;
    pub fn sqlite3_stmt_readonly(stmt: *mut sqlite3_stmt) -> c_int;
    pub fn sqlite3_stmt_status(stmt: *mut sqlite3_stmt, op: c_int, reset: c_int) -> c_int;
    pub fn sqlite3_stmt_isexplain(stmt: *mut sqlite3_stmt) -> c_int;

    pub fn sqlite3_backup_init(
        dest: *mut sqlite3,
        dest_name: *const c_char,
        source: *mut sqlite3,
        source_name: *const c_char,
    ) -> *mut sqlite3_backup;
    pub fn sqlite3_backup_step(backup: *mut sqlite3_backup, pages: c_int) -> c_int;
    pub fn sqlite3_backup_finish(backup: *mut sqlite3_backup) -> c_int;
    pub fn sqlite3_backup_remaining(backup: *mut sqlite3_backup) -> c_int;
    pub fn sqlite3_backup_pagecount(backup: *mut sqlite3_backup) -> c_int;
}

/// SQLite's documented `SQLITE_TRANSIENT` destructor sentinel.
pub(super) fn transient_destructor() -> sqlite3_destructor_type {
    // SAFETY: SQLite specifies `(sqlite3_destructor_type)-1` as the
    // SQLITE_TRANSIENT sentinel; the transmuted function-pointer value is
    // never called as a Rust function and is interpreted by SQLite alone.
    unsafe { std::mem::transmute::<isize, sqlite3_destructor_type>(-1) }
}

// ---------------------------------------------------------------------------
// Safe wrappers around the raw declarations. The wrappers carry the C
// pointer/lifetime invariants so the API layer above has no raw FFI calls.

use std::ffi::CStr;

pub(super) fn open(path: &CStr, flags: c_int) -> (c_int, *mut sqlite3) {
    let mut db = std::ptr::null_mut();
    // SAFETY: `path` is NUL-terminated by CStr and `db` is a valid out-pointer.
    let rc = unsafe { sqlite3_open_v2(path.as_ptr(), &mut db, flags, std::ptr::null()) };
    (rc, db)
}

pub(super) fn close(db: *mut sqlite3) -> c_int {
    // SAFETY: callers transfer ownership of a live SQLite handle (or null).
    unsafe { sqlite3_close(db) }
}

pub(super) fn busy_timeout(db: *mut sqlite3, ms: c_int) -> c_int {
    // SAFETY: `db` is the owning connection's live handle.
    unsafe { sqlite3_busy_timeout(db, ms) }
}

pub(super) fn get_autocommit(db: *mut sqlite3) -> bool {
    // SAFETY: `db` is the owning connection's live handle.
    unsafe { sqlite3_get_autocommit(db) != 0 }
}

pub(super) fn errcode(db: *mut sqlite3) -> c_int {
    // SAFETY: `db` is the owning connection's live handle.
    unsafe { sqlite3_errcode(db) }
}

pub(super) fn errmsg_text(db: *mut sqlite3) -> Option<String> {
    // SAFETY: `db` is the owning connection's live handle; SQLite returns a
    // NUL-terminated message owned by that handle (or a static fallback).
    let message = unsafe { sqlite3_errmsg(db) };
    if message.is_null() {
        None
    } else {
        // SAFETY: the non-null message is NUL-terminated and owned by SQLite.
        Some(
            unsafe { CStr::from_ptr(message) }
                .to_string_lossy()
                .into_owned(),
        )
    }
}

pub(super) fn errstr_text(rc: c_int) -> Option<String> {
    // SAFETY: SQLite returns a process-lifetime static string or null.
    let message = unsafe { sqlite3_errstr(rc) };
    if message.is_null() {
        None
    } else {
        // SAFETY: the non-null string is NUL-terminated and process-lifetime.
        Some(
            unsafe { CStr::from_ptr(message) }
                .to_string_lossy()
                .into_owned(),
        )
    }
}

pub(super) fn error_offset(db: *mut sqlite3) -> c_int {
    // SAFETY: `db` is the owning connection's live handle.
    unsafe { sqlite3_error_offset(db) }
}

pub(super) fn limit(db: *mut sqlite3, id: c_int, new_val: c_int) -> c_int {
    // SAFETY: `db` is the owning connection's live handle.
    unsafe { sqlite3_limit(db, id, new_val) }
}

pub(super) fn changes(db: *mut sqlite3) -> u64 {
    // SAFETY: `db` is the owning connection's live handle.
    unsafe { sqlite3_changes64(db) as u64 }
}

pub(super) fn last_insert_rowid(db: *mut sqlite3) -> i64 {
    // SAFETY: `db` is the owning connection's live handle.
    unsafe { sqlite3_last_insert_rowid(db) }
}

pub(super) fn thread_safe() -> bool {
    // SAFETY: SQLite exports this process-global query.
    if unsafe { sqlite3_threadsafe() == 0 } {
        return false;
    }
    // Compile-time thread safety does not prove runtime multi-thread mode.
    // rusqlite probes SQLite's single-thread mutex magic value (8) for the
    // same reason; mirror it before promising `Connection: Send`.
    const SQLITE_SINGLETHREADED_MUTEX_MAGIC: usize = 8;
    // SAFETY: SQLite returns its single-thread sentinel or a real mutex; both
    // are valid to pass to `sqlite3_mutex_free`, matching rusqlite's probe.
    let mutex = unsafe { sqlite3_mutex_alloc(0) };
    let is_singlethreaded = mutex as usize == SQLITE_SINGLETHREADED_MUTEX_MAGIC;
    // SAFETY: the pointer came from `sqlite3_mutex_alloc(0)` above.
    unsafe { sqlite3_mutex_free(mutex) };
    !is_singlethreaded
}

pub(super) fn db_filename_text<'a>(
    db: *mut sqlite3,
    name: &CStr,
    _owner: &'a impl Sized,
) -> Option<&'a str> {
    // SAFETY: `db` is live and `name` is NUL-terminated.
    let filename = unsafe { sqlite3_db_filename(db, name.as_ptr()) };
    if filename.is_null() {
        return None;
    }
    // SAFETY: SQLite's filename is NUL-terminated and lives for the borrow of
    // the owning connection, which `_owner` pins for the returned lifetime.
    unsafe { CStr::from_ptr(filename) }.to_str().ok()
}

pub(super) fn prepare(db: *mut sqlite3, sql: &[u8]) -> (c_int, *mut sqlite3_stmt, usize) {
    let mut stmt = std::ptr::null_mut();
    let mut tail = std::ptr::null();
    let Ok(len) = c_int::try_from(sql.len()) else {
        // Match rusqlite's `InnerConnection::prepare`: reject oversized SQL
        // rather than silently truncating it to a different statement.
        return (SQLITE_TOOBIG, stmt, 0);
    };
    // SAFETY: the input buffer is valid for `len` bytes; both out-pointers are
    // valid. SQLite's tail points into the same input buffer.
    let rc =
        unsafe { sqlite3_prepare_v2(db, sql.as_ptr().cast::<c_char>(), len, &mut stmt, &mut tail) };
    let tail = if tail.is_null() {
        0
    } else {
        let offset = (tail as usize).saturating_sub(sql.as_ptr() as usize);
        if offset == 0 || offset >= sql.len() {
            0
        } else {
            offset
        }
    };
    (rc, stmt, tail)
}

pub(super) fn step(stmt: *mut sqlite3_stmt) -> c_int {
    if stmt.is_null() {
        return SQLITE_DONE;
    }
    // SAFETY: `stmt` is a live prepared statement owned by the caller.
    unsafe { sqlite3_step(stmt) }
}

pub(super) fn reset(stmt: *mut sqlite3_stmt) -> c_int {
    if stmt.is_null() {
        return SQLITE_OK;
    }
    // SAFETY: `stmt` is a live prepared statement owned by the caller.
    unsafe { sqlite3_reset(stmt) }
}

pub(super) fn finalize(stmt: *mut sqlite3_stmt) -> c_int {
    if stmt.is_null() {
        return SQLITE_OK;
    }
    // SAFETY: ownership of this statement is consumed exactly once.
    unsafe { sqlite3_finalize(stmt) }
}

pub(super) fn clear_bindings(stmt: *mut sqlite3_stmt) -> c_int {
    if stmt.is_null() {
        return SQLITE_OK;
    }
    // SAFETY: `stmt` is a live prepared statement owned by the caller.
    unsafe { sqlite3_clear_bindings(stmt) }
}

pub(super) fn bind_parameter_count(stmt: *mut sqlite3_stmt) -> c_int {
    if stmt.is_null() {
        return 0;
    }
    // SAFETY: `stmt` is a live prepared statement owned by the caller.
    unsafe { sqlite3_bind_parameter_count(stmt) }
}

pub(super) fn bind_parameter_index(stmt: *mut sqlite3_stmt, name: &CStr) -> c_int {
    if stmt.is_null() {
        return 0;
    }
    // SAFETY: the statement is live and the name is NUL-terminated.
    unsafe { sqlite3_bind_parameter_index(stmt, name.as_ptr()) }
}

pub(super) fn parameter_name_text(
    stmt: *mut sqlite3_stmt,
    index: c_int,
    _owner: &impl Sized,
) -> Option<&str> {
    if stmt.is_null() {
        return None;
    }
    // SAFETY: the statement is live.
    let name = unsafe { sqlite3_bind_parameter_name(stmt, index) };
    if name.is_null() {
        return None;
    }
    // SAFETY: SQLite owns the NUL-terminated name; `_owner` pins the borrow of
    // the statement for the returned lifetime.
    Some(
        unsafe { CStr::from_ptr(name) }
            .to_str()
            .expect("Invalid UTF-8 sequence in parameter name"),
    )
}

pub(super) fn bind_null(stmt: *mut sqlite3_stmt, index: c_int) -> c_int {
    // SAFETY: `stmt` is live and index is checked by the caller.
    unsafe { sqlite3_bind_null(stmt, index) }
}

pub(super) fn bind_int64(stmt: *mut sqlite3_stmt, index: c_int, value: i64) -> c_int {
    // SAFETY: `stmt` is live and index is checked by the caller.
    unsafe { sqlite3_bind_int64(stmt, index, value) }
}

pub(super) fn bind_double(stmt: *mut sqlite3_stmt, index: c_int, value: f64) -> c_int {
    // SAFETY: `stmt` is live and index is checked by the caller.
    unsafe { sqlite3_bind_double(stmt, index, value) }
}

pub(super) fn bind_text(stmt: *mut sqlite3_stmt, index: c_int, value: &[u8]) -> c_int {
    let Ok(len) = c_int::try_from(value.len()) else {
        return SQLITE_TOOBIG;
    };
    // SAFETY: the byte buffer is valid for `len` bytes and SQLITE_TRANSIENT
    // makes SQLite copy it before this call returns.
    unsafe {
        sqlite3_bind_text(
            stmt,
            index,
            value.as_ptr().cast::<c_char>(),
            len,
            transient_destructor(),
        )
    }
}

pub(super) fn bind_blob(stmt: *mut sqlite3_stmt, index: c_int, value: &[u8]) -> c_int {
    let Ok(len) = c_int::try_from(value.len()) else {
        return SQLITE_TOOBIG;
    };
    // SAFETY: the byte buffer is valid for `len` bytes and SQLITE_TRANSIENT
    // makes SQLite copy it before this call returns.
    unsafe {
        sqlite3_bind_blob(
            stmt,
            index,
            value.as_ptr().cast::<c_void>(),
            len,
            transient_destructor(),
        )
    }
}

pub(super) fn column_count(stmt: *mut sqlite3_stmt) -> c_int {
    // SAFETY: `stmt` is a live prepared statement.
    unsafe { sqlite3_column_count(stmt) }
}

pub(super) fn column_type(stmt: *mut sqlite3_stmt, index: c_int) -> c_int {
    // SAFETY: `stmt` is a live statement positioned on a row by the caller.
    unsafe { sqlite3_column_type(stmt, index) }
}

pub(super) fn column_int64(stmt: *mut sqlite3_stmt, index: c_int) -> i64 {
    // SAFETY: `stmt` is a live statement positioned on a row by the caller.
    unsafe { sqlite3_column_int64(stmt, index) }
}

pub(super) fn column_double(stmt: *mut sqlite3_stmt, index: c_int) -> f64 {
    // SAFETY: `stmt` is a live statement positioned on a row by the caller.
    unsafe { sqlite3_column_double(stmt, index) }
}

pub(super) fn column_text_bytes<'a>(stmt: *mut sqlite3_stmt, index: c_int) -> &'a [u8] {
    // SAFETY: SQLite owns the returned buffer until the next step/reset/finalize
    // of this statement; the Row borrow keeps it in that window.
    unsafe {
        let ptr = sqlite3_column_text(stmt, index);
        let len = sqlite3_column_bytes(stmt, index).max(0) as usize;
        if ptr.is_null() {
            &[]
        } else {
            std::slice::from_raw_parts(ptr, len)
        }
    }
}

pub(super) fn column_blob_bytes<'a>(stmt: *mut sqlite3_stmt, index: c_int) -> &'a [u8] {
    // SAFETY: SQLite owns the returned buffer until the next step/reset/finalize
    // of this statement; the Row borrow keeps it in that window.
    unsafe {
        let ptr = sqlite3_column_blob(stmt, index);
        let len = sqlite3_column_bytes(stmt, index).max(0) as usize;
        if ptr.is_null() {
            &[]
        } else {
            std::slice::from_raw_parts(ptr.cast::<u8>(), len)
        }
    }
}

pub(super) fn column_name_text(
    stmt: *mut sqlite3_stmt,
    index: c_int,
    _owner: &impl Sized,
) -> Option<&str> {
    // SAFETY: `stmt` is a live prepared statement.
    let name = unsafe { sqlite3_column_name(stmt, index) };
    if name.is_null() {
        return None;
    }
    // SAFETY: SQLite owns the NUL-terminated name; `_owner` pins the borrow of
    // the statement for the returned lifetime.
    Some(
        unsafe { CStr::from_ptr(name) }
            .to_str()
            .expect("Invalid UTF-8 sequence in column name"),
    )
}

pub(super) fn stmt_readonly(stmt: *mut sqlite3_stmt) -> bool {
    // SAFETY: `stmt` is a live prepared statement.
    unsafe { sqlite3_stmt_readonly(stmt) != 0 }
}

pub(super) fn stmt_status(stmt: *mut sqlite3_stmt, status: c_int, reset: bool) -> c_int {
    // SAFETY: `stmt` is a live prepared statement.
    unsafe { sqlite3_stmt_status(stmt, status, c_int::from(reset)) }
}

pub(super) fn stmt_isexplain(stmt: *mut sqlite3_stmt) -> c_int {
    // SAFETY: `stmt` is a live prepared statement.
    unsafe { sqlite3_stmt_isexplain(stmt) }
}

pub(super) fn backup_init(
    dest: *mut sqlite3,
    dest_name: &CStr,
    source: *mut sqlite3,
    source_name: &CStr,
) -> *mut sqlite3_backup {
    // SAFETY: both handles are live and the names are NUL-terminated C strings.
    unsafe { sqlite3_backup_init(dest, dest_name.as_ptr(), source, source_name.as_ptr()) }
}

pub(super) fn backup_step(backup: *mut sqlite3_backup, pages: c_int) -> c_int {
    // SAFETY: `backup` is a live handle owned by the caller.
    unsafe { sqlite3_backup_step(backup, pages) }
}

pub(super) fn backup_finish(backup: *mut sqlite3_backup) -> c_int {
    // SAFETY: ownership of `backup` is consumed exactly once.
    unsafe { sqlite3_backup_finish(backup) }
}

pub(super) fn backup_remaining(backup: *mut sqlite3_backup) -> c_int {
    // SAFETY: `backup` is a live handle owned by the caller.
    unsafe { sqlite3_backup_remaining(backup) }
}

pub(super) fn backup_pagecount(backup: *mut sqlite3_backup) -> c_int {
    // SAFETY: `backup` is a live handle owned by the caller.
    unsafe { sqlite3_backup_pagecount(backup) }
}

// SAFETY: `Connection` owns one SQLite handle and never exposes it by shared
// reference. SQLite is opened `SQLITE_OPEN_NO_MUTEX` (multi-thread mode) and
// `thread_safe()` rejects both compile-time and runtime single-thread mode,
// so moving ownership across threads is sound; `Connection` remains `!Sync`.
unsafe impl Send for super::Connection {}
