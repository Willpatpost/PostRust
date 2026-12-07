//! Prepared statements and execution behavior matching the pinned
//! `rusqlite` surface used by the persistence provider.

use super::ffi;
use super::value_types::{ToSql, ToSqlOutput, ValueRef};
use super::{Connection, Error, Params, Result, Row, Rows, bind::BindIndex};
use std::ffi::c_int;

/// A prepared SQL statement.
pub struct Statement<'conn> {
    pub(super) conn: &'conn Connection,
    pub(super) stmt: *mut ffi::sqlite3_stmt,
}

impl Statement<'_> {
    #[inline]
    pub(super) fn is_null(&self) -> bool {
        self.stmt.is_null()
    }

    /// Execute the prepared statement.
    ///
    /// On success, returns the number of rows that were changed or inserted
    /// or deleted (via `sqlite3_changes`).
    #[inline]
    pub fn execute<P: Params>(&mut self, params: P) -> Result<usize> {
        params.__bind_in(self)?;
        self.execute_with_bound_parameters()
    }

    /// Execute an INSERT and return the new rowid.
    #[inline]
    pub fn insert<P: Params>(&mut self, params: P) -> Result<i64> {
        let changes = self.execute(params)?;
        match changes {
            1 => Ok(self.conn.last_insert_rowid()),
            _ => Err(Error::StatementChangedRows(changes)),
        }
    }

    /// Execute the prepared statement, returning a lazy row handle.
    #[inline]
    pub fn query<P: Params>(&mut self, params: P) -> Result<Rows<'_>> {
        params.__bind_in(self)?;
        Ok(Rows::new(self))
    }

    /// Execute the prepared statement and map over the resulting rows.
    #[inline]
    pub fn query_map<T, P, F>(&mut self, params: P, f: F) -> Result<super::MappedRows<'_, F>>
    where
        P: Params,
        F: FnMut(&Row<'_>) -> Result<T>,
    {
        self.query(params).map(|rows| rows.mapped(f))
    }

    /// Execute the prepared statement and map with a unifying error type.
    #[inline]
    pub fn query_and_then<T, E, P, F>(
        &mut self,
        params: P,
        f: F,
    ) -> Result<super::AndThenRows<'_, F>>
    where
        P: Params,
        E: From<Error>,
        F: FnMut(&Row<'_>) -> Result<T, E>,
    {
        self.query(params).map(|rows| rows.and_then(f))
    }

    /// Execute a query expected to return at least one row and map the first.
    pub fn query_row<T, P, F>(&mut self, params: P, f: F) -> Result<T>
    where
        P: Params,
        F: FnOnce(&Row<'_>) -> Result<T>,
    {
        let mut rows = self.query(params)?;
        rows.get_expected_row().and_then(f)
    }

    /// Execute a query expected to return exactly one row.
    pub fn query_one<T, P, F>(&mut self, params: P, f: F) -> Result<T>
    where
        P: Params,
        F: FnOnce(&Row<'_>) -> Result<T>,
    {
        let mut rows = self.query(params)?;
        let row = rows.get_expected_row().and_then(f)?;
        if rows.next()?.is_some() {
            return Err(Error::QueryReturnedMoreThanOneRow);
        }
        Ok(row)
    }

    /// Return whether the query produces at least one row.
    pub fn exists<P: Params>(&mut self, params: P) -> Result<bool> {
        let mut rows = self.query(params)?;
        Ok(rows.next()?.is_some())
    }

    /// Bind all parameters from a positional iterator.
    pub(crate) fn bind_parameters<P>(&mut self, params: P) -> Result<()>
    where
        P: IntoIterator,
        P::Item: ToSql,
    {
        let expected = self.parameter_count();
        let mut index = 0;
        for param in params {
            index += 1;
            if index > expected {
                break;
            }
            self.bind_parameter(&param, index)?;
        }
        if index != expected {
            Err(Error::InvalidParameterCount(index, expected))
        } else {
            Ok(())
        }
    }

    /// Bind all parameters from a named `(index, value)` slice.
    pub(crate) fn bind_parameters_named<S: BindIndex, T: ToSql>(
        &mut self,
        params: &[(S, T)],
    ) -> Result<()> {
        for (index, param) in params {
            let index = index.idx(self)?;
            self.bind_parameter(param, index)?;
        }
        Ok(())
    }

    pub(crate) fn ensure_parameter_count(&self, n: usize) -> Result<()> {
        let count = self.parameter_count();
        if count != n {
            Err(Error::InvalidParameterCount(n, count))
        } else {
            Ok(())
        }
    }

    /// Low-level parameter binding by one-based index or name.
    pub fn raw_bind_parameter<I: BindIndex, T: ToSql>(
        &mut self,
        one_based_index: I,
        param: T,
    ) -> Result<()> {
        let index = one_based_index.idx(self)?;
        self.bind_parameter(&param, index)
    }

    fn bind_parameter<T: ?Sized + ToSql>(&self, param: &T, index: usize) -> Result<()> {
        let value = param.to_sql()?;
        let value = match value {
            ToSqlOutput::Borrowed(value) => value,
            ToSqlOutput::Owned(ref value) => value.as_ref(),
        };
        let index = super::params::bind_index(index);
        let rc = match value {
            ValueRef::Null => ffi::bind_null(self.stmt, index),
            ValueRef::Integer(value) => ffi::bind_int64(self.stmt, index, value),
            ValueRef::Real(value) => ffi::bind_double(self.stmt, index, value),
            ValueRef::Text(value) => ffi::bind_text(self.stmt, index, value),
            ValueRef::Blob(value) => ffi::bind_blob(self.stmt, index, value),
        };
        self.conn.decode_result(rc)
    }

    fn execute_with_bound_parameters(&mut self) -> Result<usize> {
        let r = self.step_raw();
        let reset = self.reset_raw();
        match r {
            ffi::SQLITE_DONE => match reset {
                ffi::SQLITE_OK => Ok(self.conn.changes() as usize),
                code => Err(self.conn.decode_result(code).unwrap_err()),
            },
            ffi::SQLITE_ROW => Err(Error::ExecuteReturnedResults),
            code => Err(self.conn.decode_result(code).unwrap_err()),
        }
    }

    /// Low-level execution after raw binding.
    #[inline]
    pub fn raw_execute(&mut self) -> Result<usize> {
        self.execute_with_bound_parameters()
    }

    /// Low-level query after raw binding.
    #[inline]
    pub fn raw_query(&mut self) -> Rows<'_> {
        Rows::new(self)
    }

    pub(super) fn step_raw(&self) -> std::ffi::c_int {
        ffi::step(self.stmt)
    }

    pub(super) fn reset_raw(&self) -> std::ffi::c_int {
        ffi::reset(self.stmt)
    }

    pub(super) fn step(&self) -> Result<bool> {
        let code = self.step_raw();
        match code {
            ffi::SQLITE_ROW => Ok(true),
            ffi::SQLITE_DONE => Ok(false),
            _ => Err(self.conn.decode_result(code).unwrap_err()),
        }
    }

    pub(super) fn reset(&self) -> Result<()> {
        match self.reset_raw() {
            ffi::SQLITE_OK => Ok(()),
            code => Err(self.conn.decode_result(code).unwrap_err()),
        }
    }

    pub(super) fn value_ref(&self, column: usize) -> ValueRef<'_> {
        let column = column as std::ffi::c_int;
        match ffi::column_type(self.stmt, column) {
            ffi::SQLITE_NULL => ValueRef::Null,
            ffi::SQLITE_INTEGER => ValueRef::Integer(ffi::column_int64(self.stmt, column)),
            ffi::SQLITE_FLOAT => ValueRef::Real(ffi::column_double(self.stmt, column)),
            ffi::SQLITE_TEXT => ValueRef::Text(ffi::column_text_bytes(self.stmt, column)),
            ffi::SQLITE_BLOB => ValueRef::Blob(ffi::column_blob_bytes(self.stmt, column)),
            _ => unreachable!("sqlite3_column_type returned invalid value"),
        }
    }

    /// The number of columns in the result set.
    #[inline]
    pub fn column_count(&self) -> usize {
        ffi::column_count(self.stmt).max(0) as usize
    }

    /// The name of result column `index`.
    pub fn column_name(&self, index: usize) -> Result<&str> {
        let name = ffi::column_name(self.stmt, index as std::ffi::c_int);
        if name.is_null() {
            return Err(Error::InvalidColumnIndex(index));
        }
        // SAFETY: SQLite owns the name; this borrow is bounded by `&self`.
        Ok(unsafe { std::ffi::CStr::from_ptr(name) }
            .to_str()
            .expect("Invalid UTF-8 sequence in column name"))
    }

    #[inline]
    pub(super) fn column_name_unwrap(&self, index: usize) -> &str {
        self.column_name(index).expect("Column out of bounds")
    }

    /// The index of the first result column with the given name.
    pub fn column_index(&self, name: &str) -> Result<usize> {
        for index in 0..self.column_count() {
            if self.column_name(index)? == name {
                return Ok(index);
            }
        }
        Err(Error::InvalidColumnName(name.to_owned()))
    }

    /// The number of SQL parameters.
    #[inline]
    pub fn parameter_count(&self) -> usize {
        ffi::bind_parameter_count(self.stmt).max(0) as usize
    }

    /// Return the one-based index for a named SQL parameter.
    pub fn parameter_index(&self, name: &str) -> Result<Option<usize>> {
        let name = std::ffi::CString::new(name)?;
        let index = ffi::bind_parameter_index(self.stmt, &name);
        Ok(if index == 0 {
            None
        } else {
            Some(index as usize)
        })
    }

    pub(super) fn parameter_index_cstr(&self, name: &std::ffi::CStr) -> usize {
        ffi::bind_parameter_index(self.stmt, name).max(0) as usize
    }

    /// Return the SQL name of parameter `index`, if it has one.
    pub fn parameter_name(&self, index: usize) -> Option<&str> {
        let name = ffi::bind_parameter_name(self.stmt, index as std::ffi::c_int);
        if name.is_null() {
            None
        } else {
            // SAFETY: SQLite owns the parameter-name string.
            Some(
                unsafe { std::ffi::CStr::from_ptr(name) }
                    .to_str()
                    .expect("Invalid UTF-8 sequence in parameter name"),
            )
        }
    }

    /// Clear all bindings on this statement.
    pub fn clear_bindings(&mut self) {
        ffi::clear_bindings(self.stmt);
    }

    /// Whether SQLite reports the statement as read-only.
    #[inline]
    pub fn readonly(&self) -> bool {
        ffi::stmt_readonly(self.stmt)
    }

    /// Consume and finalize the statement, surfacing finalization errors.
    #[inline]
    pub fn finalize(mut self) -> Result<()> {
        let stmt = std::mem::replace(&mut self.stmt, std::ptr::null_mut());
        match ffi::finalize(stmt) {
            ffi::SQLITE_OK => Ok(()),
            code => Err(self.conn.decode_result(code).unwrap_err()),
        }
    }
}

impl Drop for Statement<'_> {
    fn drop(&mut self) {
        ffi::finalize(self.stmt);
    }
}

/// Prepared statement status counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum StatementStatus {
    FullscanStep = 1,
    Sort = 2,
    AutoIndex = 3,
    VmStep = 4,
    RePrepare = 5,
    Run = 6,
    FilterMiss = 7,
    FilterHit = 8,
    MemUsed = 99,
}

impl Statement<'_> {
    /// Get the value for one of the status counters for this statement.
    pub fn get_status(&self, status: StatementStatus) -> i32 {
        ffi::stmt_status(self.stmt, status as c_int, false)
    }

    /// Reset one of the status counters, returning its prior value.
    pub fn reset_status(&self, status: StatementStatus) -> i32 {
        ffi::stmt_status(self.stmt, status as c_int, true)
    }

    /// 1 for EXPLAIN, 2 for EXPLAIN QUERY PLAN, 0 for an ordinary statement.
    pub fn is_explain(&self) -> i32 {
        ffi::stmt_isexplain(self.stmt)
    }
}
