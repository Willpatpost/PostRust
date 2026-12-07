//! Error values matching the pinned `rusqlite` public surface.

use super::ffi;
use super::value_types::{FromSqlError, Type};
use std::error;
use std::ffi::{NulError, c_int};
use std::fmt;
use std::path::PathBuf;
use std::str;

/// Enum listing possible errors from rusqlite.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// An error from an underlying SQLite call.
    SqliteFailure(ffi::Error, Option<String>),
    /// SQLite was configured for single-threaded use only.
    SqliteSingleThreadedMode,
    /// A column value could not be converted to the requested Rust type.
    FromSqlConversionFailure(usize, Type, Box<dyn error::Error + Send + Sync + 'static>),
    /// An integral value was outside the requested type's range.
    IntegralValueOutOfRange(usize, i64),
    /// A string was not valid UTF-8.
    Utf8Error(usize, str::Utf8Error),
    /// A C-compatible string contained an embedded NUL.
    NulError(NulError),
    /// A named parameter was absent from the SQL.
    InvalidParameterName(String),
    /// A path could not be represented in the platform's C path encoding.
    InvalidPath(PathBuf),
    /// `execute` was called on a statement that returned rows.
    ExecuteReturnedResults,
    /// A query expected at least one row but returned none.
    QueryReturnedNoRows,
    /// A query expected exactly one row but returned more.
    QueryReturnedMoreThanOneRow,
    /// A requested column index was out of range.
    InvalidColumnIndex(usize),
    /// A requested column name was absent.
    InvalidColumnName(String),
    /// A column's SQLite type could not be converted to the requested type.
    InvalidColumnType(usize, String, Type),
    /// An insert helper observed a number of changed rows other than one.
    StatementChangedRows(usize),
    /// A `ToSql` conversion failed.
    ToSqlConversionFailure(Box<dyn error::Error + Send + Sync + 'static>),
    /// The query was not read-only.
    InvalidQuery,
    /// An unwinding panic occurred in user code.
    UnwindingPanic,
    /// The SQL contained multiple statements.
    MultipleStatement,
    /// The bound parameter count did not match the SQL.
    InvalidParameterCount(usize, usize),
    /// SQLite supplied a byte offset for a SQL input error.
    SqlInputError {
        error: ffi::Error,
        msg: String,
        sql: String,
        offset: c_int,
    },
}

const UNKNOWN_COLUMN: usize = usize::MAX;

impl PartialEq for Error {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::SqliteFailure(a, am), Self::SqliteFailure(b, bm)) => a == b && am == bm,
            (Self::SqliteSingleThreadedMode, Self::SqliteSingleThreadedMode) => true,
            (Self::IntegralValueOutOfRange(a, av), Self::IntegralValueOutOfRange(b, bv)) => {
                a == b && av == bv
            }
            (Self::Utf8Error(a, ae), Self::Utf8Error(b, be)) => a == b && ae == be,
            (Self::NulError(a), Self::NulError(b)) => a == b,
            (Self::InvalidParameterName(a), Self::InvalidParameterName(b)) => a == b,
            (Self::InvalidPath(a), Self::InvalidPath(b)) => a == b,
            (Self::ExecuteReturnedResults, Self::ExecuteReturnedResults) => true,
            (Self::QueryReturnedNoRows, Self::QueryReturnedNoRows) => true,
            (Self::QueryReturnedMoreThanOneRow, Self::QueryReturnedMoreThanOneRow) => true,
            (Self::InvalidColumnIndex(a), Self::InvalidColumnIndex(b)) => a == b,
            (Self::InvalidColumnName(a), Self::InvalidColumnName(b)) => a == b,
            (Self::InvalidColumnType(a, an, at), Self::InvalidColumnType(b, bn, bt)) => {
                a == b && an == bn && at == bt
            }
            (Self::StatementChangedRows(a), Self::StatementChangedRows(b)) => a == b,
            (Self::InvalidQuery, Self::InvalidQuery) => true,
            (Self::UnwindingPanic, Self::UnwindingPanic) => true,
            (Self::MultipleStatement, Self::MultipleStatement) => true,
            (Self::InvalidParameterCount(a, an), Self::InvalidParameterCount(b, bn)) => {
                a == b && an == bn
            }
            (
                Self::SqlInputError {
                    error: ae,
                    msg: am,
                    sql: asql,
                    offset: ao,
                },
                Self::SqlInputError {
                    error: be,
                    msg: bm,
                    sql: bsql,
                    offset: bo,
                },
            ) => ae == be && am == bm && asql == bsql && ao == bo,
            _ => false,
        }
    }
}

impl From<str::Utf8Error> for Error {
    fn from(error: str::Utf8Error) -> Self {
        Self::Utf8Error(UNKNOWN_COLUMN, error)
    }
}

impl From<NulError> for Error {
    fn from(error: NulError) -> Self {
        Self::NulError(error)
    }
}

impl From<FromSqlError> for Error {
    fn from(error: FromSqlError) -> Self {
        match error {
            FromSqlError::OutOfRange(value) => Self::IntegralValueOutOfRange(UNKNOWN_COLUMN, value),
            FromSqlError::InvalidBlobSize { .. } => {
                Self::FromSqlConversionFailure(UNKNOWN_COLUMN, Type::Blob, Box::new(error))
            }
            FromSqlError::Other(source) => {
                Self::FromSqlConversionFailure(UNKNOWN_COLUMN, Type::Null, source)
            }
            _ => Self::FromSqlConversionFailure(UNKNOWN_COLUMN, Type::Null, Box::new(error)),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SqliteFailure(error, None) => error.fmt(f),
            Self::SqliteFailure(_, Some(message)) => f.write_str(message),
            Self::SqliteSingleThreadedMode => {
                f.write_str("SQLite was compiled or configured for single-threaded use only")
            }
            Self::FromSqlConversionFailure(index, ty, error) => {
                if *index != UNKNOWN_COLUMN {
                    write!(
                        f,
                        "Conversion error from type {ty} at index: {index}, {error}"
                    )
                } else {
                    error.fmt(f)
                }
            }
            Self::IntegralValueOutOfRange(column, value) => {
                if *column != UNKNOWN_COLUMN {
                    write!(f, "Integer {value} out of range at index {column}")
                } else {
                    write!(f, "Integer {value} out of range")
                }
            }
            Self::Utf8Error(column, error) => {
                if *column != UNKNOWN_COLUMN {
                    write!(f, "{error} at index {column}")
                } else {
                    error.fmt(f)
                }
            }
            Self::NulError(error) => error.fmt(f),
            Self::InvalidParameterName(name) => write!(f, "Invalid parameter name: {name}"),
            Self::InvalidPath(path) => write!(f, "Invalid path: {}", path.to_string_lossy()),
            Self::ExecuteReturnedResults => {
                f.write_str("Execute returned results - did you mean to call query?")
            }
            Self::QueryReturnedNoRows => f.write_str("Query returned no rows"),
            Self::QueryReturnedMoreThanOneRow => f.write_str("Query returned more than one row"),
            Self::InvalidColumnIndex(index) => write!(f, "Invalid column index: {index}"),
            Self::InvalidColumnName(name) => write!(f, "Invalid column name: {name}"),
            Self::InvalidColumnType(index, name, ty) => {
                write!(
                    f,
                    "Invalid column type {ty} at index: {index}, name: {name}"
                )
            }
            Self::StatementChangedRows(count) => write!(f, "Query changed {count} rows"),
            Self::ToSqlConversionFailure(error) => error.fmt(f),
            Self::InvalidQuery => f.write_str("Query is not read-only"),
            Self::UnwindingPanic => f.write_str("unwinding panic"),
            Self::MultipleStatement => f.write_str("Multiple statements provided"),
            Self::InvalidParameterCount(got, needed) => write!(
                f,
                "Wrong number of parameters passed to query. Got {got}, needed {needed}"
            ),
            Self::SqlInputError {
                msg, sql, offset, ..
            } => {
                write!(f, "{msg} in {sql} at offset {offset}")
            }
        }
    }
}

impl error::Error for Error {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        match self {
            Self::SqliteFailure(error, _) => Some(error),
            Self::Utf8Error(_, error) => Some(error),
            Self::NulError(error) => Some(error),
            Self::FromSqlConversionFailure(_, _, error) | Self::ToSqlConversionFailure(error) => {
                Some(&**error)
            }
            Self::SqlInputError { error, .. } => Some(error),
            _ => None,
        }
    }
}

impl Error {
    #[must_use]
    pub fn sqlite_error(&self) -> Option<&ffi::Error> {
        match self {
            Self::SqliteFailure(error, _) => Some(error),
            _ => None,
        }
    }

    #[must_use]
    pub fn sqlite_error_code(&self) -> Option<ffi::ErrorCode> {
        self.sqlite_error().map(|error| error.code)
    }

    #[must_use]
    pub fn sqlite_extended_error_code(&self) -> Option<c_int> {
        self.sqlite_error().map(|error| error.extended_code)
    }
}

pub(super) fn error_from_sqlite_code(code: c_int, message: Option<String>) -> Error {
    Error::SqliteFailure(ffi::Error::new(code), message)
}

pub(super) unsafe fn error_from_handle(db: *mut ffi::sqlite3, code: c_int) -> Error {
    // SAFETY: the caller owns `db`, which may be null; the message routine
    // performs the same null check before reading the handle.
    unsafe { error_from_sqlite_code(code, error_msg(db, code)) }
}

unsafe fn error_msg(db: *mut ffi::sqlite3, code: c_int) -> Option<String> {
    if db.is_null() || ffi::errcode(db) != code {
        let message = ffi::errstr(code);
        if message.is_null() {
            None
        } else {
            // SAFETY: SQLite returns a static NUL-terminated ASCII string.
            Some(
                unsafe { std::ffi::CStr::from_ptr(message) }
                    .to_string_lossy()
                    .into_owned(),
            )
        }
    } else {
        // SAFETY: SQLite returns a NUL-terminated message owned by the handle.
        Some(
            unsafe { std::ffi::CStr::from_ptr(ffi::errmsg(db)) }
                .to_string_lossy()
                .into_owned(),
        )
    }
}

pub(super) unsafe fn error_with_offset(db: *mut ffi::sqlite3, code: c_int, sql: &str) -> Error {
    if db.is_null() {
        return error_from_sqlite_code(code, None);
    }
    let error = ffi::Error::new(code);
    // SAFETY: the handle is live; `sqlite3_error_offset` follows SQLite's
    // sentinel contract (negative means no offset is available).
    let offset = ffi::error_offset(db);
    if error.code == ffi::ErrorCode::Unknown && offset >= 0 {
        // SAFETY: the message follows the same handle discipline as above.
        let msg = unsafe { error_msg(db, code) }.unwrap_or_else(|| "error".to_owned());
        return Error::SqlInputError {
            error,
            msg,
            sql: sql.to_owned(),
            offset,
        };
    }
    // SAFETY: the handle is live.
    unsafe { error_from_handle(db, code) }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
