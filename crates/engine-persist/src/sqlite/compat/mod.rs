//! A bounded, zero-dependency compatibility surface for the pinned
//! `rusqlite` 0.40.2 behavior the persistence provider uses.
//!
//! This is not a general SQLite wrapper: it implements exactly the
//! observable contracts the provider and its oracle rely on, over the
//! public-domain vendored SQLite amalgamation. The raw FFI boundary —
//! and the provider's sole scoped `unsafe_code` exception — is `ffi`;
//! every module above it stays safe code.

pub mod backup;
mod connection;
mod error;
pub mod ffi;
pub mod limits;
mod params;
mod row;
mod statement;
mod value_types;

pub use connection::{
    Connection, DropBehavior, MAIN_DB, OpenFlags, TEMP_DB, Transaction, TransactionBehavior,
};
pub use error::{Error, Result};
pub use params::{Params, ParamsFromIter, params_from_iter};
pub use row::{AndThenRows, MappedRows, Row, RowIndex, Rows};
pub use statement::{Statement, StatementStatus};
pub use value_types::{
    FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, Type, Value, ValueRef,
};

/// The `types` module path from rusqlite's public surface.
pub mod types {
    pub use super::value_types::*;
}

/// Bind-index support from rusqlite's public surface.
pub mod bind {
    pub use super::params::BindIndex;
}

/// Re-export the crate-local `rusqlite` name used by the provider.
pub use crate::params;

// Ensure this module's trait-object parameter surface has the same Send+Sync
// shape as the pinned crate.
#[allow(unused_imports)]
use std::ffi::CStr as _;
