//! SQLite connection and transaction implementations matching the pinned
//! `rusqlite` behavior used by the persistence provider.

use super::error::{error_from_handle, error_from_sqlite_code, error_with_offset};
use super::ffi;
use super::value_types::ToSql;
use super::{Error, Result, Statement};
use std::ffi::{CStr, CString, c_int};
use std::ops::{BitOr, BitOrAssign};
use std::path::Path;
use std::time::Duration;

/// SQLite open flags. The default matches `rusqlite` 0.40.2.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(C)]
pub struct OpenFlags(c_int);

impl OpenFlags {
    const ALL_BITS: c_int = Self::SQLITE_OPEN_READ_ONLY.0
        | Self::SQLITE_OPEN_READ_WRITE.0
        | Self::SQLITE_OPEN_CREATE.0
        | Self::SQLITE_OPEN_URI.0
        | Self::SQLITE_OPEN_MEMORY.0
        | Self::SQLITE_OPEN_NO_MUTEX.0
        | Self::SQLITE_OPEN_FULL_MUTEX.0
        | Self::SQLITE_OPEN_SHARED_CACHE.0
        | Self::SQLITE_OPEN_PRIVATE_CACHE.0
        | Self::SQLITE_OPEN_NOFOLLOW.0
        | Self::SQLITE_OPEN_EXRESCODE.0;

    pub const SQLITE_OPEN_READ_ONLY: Self = Self(ffi::SQLITE_OPEN_READONLY);
    pub const SQLITE_OPEN_READ_WRITE: Self = Self(ffi::SQLITE_OPEN_READWRITE);
    pub const SQLITE_OPEN_CREATE: Self = Self(ffi::SQLITE_OPEN_CREATE);
    pub const SQLITE_OPEN_URI: Self = Self(ffi::SQLITE_OPEN_URI);
    pub const SQLITE_OPEN_MEMORY: Self = Self(ffi::SQLITE_OPEN_MEMORY);
    pub const SQLITE_OPEN_NO_MUTEX: Self = Self(ffi::SQLITE_OPEN_NOMUTEX);
    pub const SQLITE_OPEN_FULL_MUTEX: Self = Self(ffi::SQLITE_OPEN_FULLMUTEX);
    pub const SQLITE_OPEN_SHARED_CACHE: Self = Self(ffi::SQLITE_OPEN_SHAREDCACHE);
    pub const SQLITE_OPEN_PRIVATE_CACHE: Self = Self(ffi::SQLITE_OPEN_PRIVATECACHE);
    pub const SQLITE_OPEN_NOFOLLOW: Self = Self(ffi::SQLITE_OPEN_NOFOLLOW);
    pub const SQLITE_OPEN_EXRESCODE: Self = Self(ffi::SQLITE_OPEN_EXRESCODE);

    #[must_use]
    pub const fn bits(self) -> c_int {
        self.0
    }

    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    #[must_use]
    pub const fn from_bits_truncate(bits: c_int) -> Self {
        Self(bits & Self::ALL_BITS)
    }
}

impl BitOr for OpenFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for OpenFlags {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl Default for OpenFlags {
    fn default() -> Self {
        Self::SQLITE_OPEN_READ_WRITE
            | Self::SQLITE_OPEN_CREATE
            | Self::SQLITE_OPEN_NO_MUTEX
            | Self::SQLITE_OPEN_URI
    }
}

/// Options for transaction behavior.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TransactionBehavior {
    /// Do not start a write until the first database access.
    Deferred,
    /// Start a write transaction immediately.
    Immediate,
    /// Prevent other connections from reading during the transaction.
    Exclusive,
}

/// Options for how a transaction behaves when dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DropBehavior {
    Rollback,
    Commit,
    Ignore,
    Panic,
}

/// A connection to a SQLite database.
pub struct Connection {
    pub(super) db: *mut ffi::sqlite3,
    transaction_behavior: TransactionBehavior,
}

impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Connection")
            .field("path", &self.path())
            .finish_non_exhaustive()
    }
}

impl Connection {
    /// Open a database with the default read/write/create/URI flags.
    #[inline]
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        Self::open_with_flags(path, OpenFlags::default())
    }

    /// Open a private in-memory database.
    #[inline]
    pub fn open_in_memory() -> Result<Self> {
        Self::open_with_flags(":memory:", OpenFlags::default())
    }

    /// Open a database with caller-selected flags.
    #[inline]
    pub fn open_with_flags<P: AsRef<Path>>(path: P, flags: OpenFlags) -> Result<Self> {
        let path = path.as_ref();
        let c_path = path_to_cstring(path)?;
        if !ffi::thread_safe() {
            return Err(Error::SqliteSingleThreadedMode);
        }

        // The pinned rusqlite adds EXRESCODE at open for SQLite >= 3.37,
        // then installs the default 5000 ms busy timeout.
        let flags = (flags | OpenFlags::SQLITE_OPEN_EXRESCODE).bits();
        let (rc, db) = ffi::open(&c_path, flags);
        if rc != ffi::SQLITE_OK {
            let error = if db.is_null() {
                error_from_sqlite_code(rc, Some(c_path.to_string_lossy().into_owned()))
            } else {
                let mut error = error_from_handle(db, rc);
                if let Error::SqliteFailure(
                    ffi::Error {
                        code: ffi::ErrorCode::CannotOpen,
                        ..
                    },
                    Some(message),
                ) = error
                {
                    error = Error::SqliteFailure(
                        ffi::Error::new(rc),
                        Some(format!("{message}: {}", c_path.to_string_lossy())),
                    );
                }
                ffi::close(db);
                error
            };
            return Err(error);
        }

        // The pinned rusqlite only re-issues sqlite3_extended_result_codes
        // when EXRESCODE was not accepted at open; the vendored SQLite is
        // 3.54.1, so the open flag always applies.
        let rc = ffi::busy_timeout(db, 5000);
        if rc != ffi::SQLITE_OK {
            let error = error_from_handle(db, rc);
            ffi::close(db);
            return Err(error);
        }

        Ok(Self {
            db,
            transaction_behavior: TransactionBehavior::Deferred,
        })
    }

    #[inline]
    pub(super) fn handle(&self) -> *mut ffi::sqlite3 {
        self.db
    }

    /// The connection's database filename for `main`, if known.
    #[must_use]
    pub fn path(&self) -> Option<&str> {
        let name = c"main";
        ffi::db_filename_text(self.db, name, self)
    }

    /// Execute a batch of SQL statements, ignoring any returned rows.
    pub fn execute_batch(&self, sql: &str) -> Result<()> {
        let mut sql = sql;
        while !sql.is_empty() {
            let (stmt, tail) = self.prepare_one(sql)?;
            if !stmt.is_null() {
                stmt.step()?;
            }
            if tail == 0 || tail >= sql.len() {
                break;
            }
            sql = &sql[tail..];
        }
        Ok(())
    }

    /// Prepare and execute one statement, returning changed rows.
    #[inline]
    pub fn execute<P: super::Params>(&self, sql: &str, params: P) -> Result<usize> {
        self.prepare(sql)?.execute(params)
    }

    /// Prepare and execute a query expected to return at least one row.
    #[inline]
    pub fn query_row<T, P, F>(&self, sql: &str, params: P, f: F) -> Result<T>
    where
        P: super::Params,
        F: FnOnce(&super::Row<'_>) -> Result<T>,
    {
        self.prepare(sql)?.query_row(params, f)
    }

    /// Prepare and execute a query expected to return exactly one row.
    #[inline]
    pub fn query_one<T, P, F>(&self, sql: &str, params: P, f: F) -> Result<T>
    where
        P: super::Params,
        F: FnOnce(&super::Row<'_>) -> Result<T>,
    {
        self.prepare(sql)?.query_one(params, f)
    }

    /// Prepare and execute a query with a unifying error type.
    #[inline]
    pub fn query_row_and_then<T, E, P, F>(&self, sql: &str, params: P, f: F) -> Result<T, E>
    where
        P: super::Params,
        F: FnOnce(&super::Row<'_>) -> Result<T, E>,
        E: From<Error>,
    {
        let mut stmt = self.prepare(sql)?;
        let mut rows = stmt.query(params)?;
        rows.get_expected_row().map_err(E::from).and_then(f)
    }

    /// Prepare one SQL statement, rejecting additional non-empty statements.
    pub fn prepare(&self, sql: &str) -> Result<Statement<'_>> {
        let (stmt, tail) = self.prepare_one(sql)?;
        if tail != 0 {
            let tail_stmt = self.prepare(&sql[tail..])?;
            if !tail_stmt.is_null() {
                return Err(Error::MultipleStatement);
            }
        }
        Ok(stmt)
    }

    fn prepare_one(&self, sql: &str) -> Result<(Statement<'_>, usize)> {
        // rusqlite rejects oversized SQL before calling SQLite; clamping the
        // C length would silently prepare a different (truncated) statement.
        if c_int::try_from(sql.len()).is_err() {
            return Err(error_from_sqlite_code(ffi::SQLITE_TOOBIG, None));
        }
        let (rc, raw, tail) = ffi::prepare(self.db, sql.as_bytes());
        if rc != ffi::SQLITE_OK {
            ffi::finalize(raw);
            return Err(error_with_offset(self.db, rc, sql));
        }
        Ok((
            Statement {
                conn: self,
                stmt: raw,
            },
            tail,
        ))
    }

    // SQLite takes a signed C int in whole milliseconds. Use the same
    // truncation for preflight and for the native call.
    pub(in crate::sqlite) fn timeout_millis(timeout: Duration) -> Result<c_int> {
        timeout.as_millis().try_into().map_err(|_| {
            error_from_sqlite_code(
                ffi::SQLITE_RANGE,
                Some("busy timeout exceeds the signed millisecond range".to_owned()),
            )
        })
    }

    /// Set the busy timeout. Sub-millisecond values disable the handler.
    /// Out-of-range values leave the existing handler unchanged.
    pub fn busy_timeout(&self, timeout: Duration) -> Result<()> {
        let ms = Self::timeout_millis(timeout)?;
        // SAFETY: `self.db` is live.
        self.decode_result(ffi::busy_timeout(self.db, ms))
    }

    /// Query a SQLite runtime limit.
    pub fn limit(&self, limit: super::limits::Limit) -> Result<i32> {
        // SAFETY: `self.db` is live.
        let rc = ffi::limit(self.db, limit as c_int, -1);
        if rc < 0 {
            return Err(error_from_sqlite_code(
                ffi::SQLITE_RANGE,
                Some(format!("{limit:?} is invalid")),
            ));
        }
        Ok(rc)
    }

    /// Set a SQLite runtime limit, returning the prior value.
    pub fn set_limit(&self, limit: super::limits::Limit, new_value: i32) -> Result<i32> {
        if new_value < 0 {
            return Err(error_from_sqlite_code(
                ffi::SQLITE_RANGE,
                Some(format!("{new_value} is invalid")),
            ));
        }
        // SAFETY: `self.db` is live.
        let rc = ffi::limit(self.db, limit as c_int, new_value);
        if rc < 0 {
            return Err(error_from_sqlite_code(
                ffi::SQLITE_RANGE,
                Some(format!("{limit:?} is invalid")),
            ));
        }
        Ok(rc)
    }

    /// The rowid of the most recent successful insert.
    #[inline]
    pub fn last_insert_rowid(&self) -> i64 {
        ffi::last_insert_rowid(self.db)
    }

    /// The number of rows changed by the most recent statement.
    #[inline]
    pub fn changes(&self) -> u64 {
        ffi::changes(self.db)
    }

    /// Whether SQLite currently has no open transaction.
    #[inline]
    pub fn is_autocommit(&self) -> bool {
        ffi::get_autocommit(self.db)
    }

    /// Close the connection, returning it on failure.
    pub fn close(mut self) -> std::result::Result<(), (Self, Error)> {
        if self.db.is_null() {
            return Ok(());
        }
        // SAFETY: ownership of this handle is consumed here.
        let rc = ffi::close(self.db);
        match self.decode_result(rc) {
            Ok(()) => {
                self.db = std::ptr::null_mut();
                Ok(())
            }
            Err(error) => Err((self, error)),
        }
    }

    /// Begin a transaction using the connection's configured behavior.
    #[inline]
    pub fn transaction(&mut self) -> Result<Transaction<'_>> {
        Transaction::new(self, self.transaction_behavior)
    }

    /// Begin a transaction with an explicit behavior.
    #[inline]
    pub fn transaction_with_behavior(
        &mut self,
        behavior: TransactionBehavior,
    ) -> Result<Transaction<'_>> {
        Transaction::new(self, behavior)
    }

    /// Begin a transaction without the `&mut` compile-time nesting guard.
    #[inline]
    pub fn unchecked_transaction(&self) -> Result<Transaction<'_>> {
        Transaction::new_unchecked(self, self.transaction_behavior)
    }

    /// Set the default behavior for [`Connection::transaction`].
    #[inline]
    pub fn set_transaction_behavior(&mut self, behavior: TransactionBehavior) {
        self.transaction_behavior = behavior;
    }

    pub(super) fn decode_result(&self, code: c_int) -> Result<()> {
        if code == ffi::SQLITE_OK {
            Ok(())
        } else {
            Err(error_from_handle(self.db, code))
        }
    }

    /// Back up `name` into `dst_path` using SQLite's native page-copy API.
    pub fn backup<N: super::backup::Name, P: AsRef<Path>>(
        &self,
        name: N,
        dst_path: P,
        progress: Option<fn(super::backup::Progress)>,
    ) -> Result<()> {
        use super::backup::StepResult::{Busy, Done, Locked, More};

        let mut dst = Self::open(dst_path)?;
        let backup = super::backup::Backup::new_with_names(self, name, &mut dst, "main")?;
        let mut state = More;
        while state == More {
            state = backup.step(100)?;
            if let Some(progress) = progress {
                progress(backup.progress());
            }
        }
        match state {
            Done => Ok(()),
            // rusqlite uses the null-handle error probe here, preserving
            // SQLite's busy/locked message ("database is locked", ...).
            Busy => Err(error_from_handle(std::ptr::null_mut(), ffi::SQLITE_BUSY)),
            Locked => Err(error_from_handle(std::ptr::null_mut(), ffi::SQLITE_LOCKED)),
            More => unreachable!(),
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        ffi::close(self.db);
    }
}

fn path_to_cstring(path: &Path) -> Result<CString> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Ok(CString::new(path.as_os_str().as_bytes())?)
    }
    #[cfg(not(unix))]
    {
        let value = path
            .to_str()
            .ok_or_else(|| Error::InvalidPath(path.to_owned()))?;
        Ok(CString::new(value)?)
    }
}

/// A transaction on a database connection.
#[derive(Debug)]
pub struct Transaction<'conn> {
    conn: &'conn Connection,
    drop_behavior: DropBehavior,
}

impl<'conn> Transaction<'conn> {
    /// Begin a transaction. Cannot be nested.
    #[inline]
    pub fn new(
        conn: &'conn mut Connection,
        behavior: TransactionBehavior,
    ) -> Result<Transaction<'conn>> {
        Self::new_unchecked(conn, behavior)
    }

    /// Begin a transaction without the `&mut` nesting guard.
    pub fn new_unchecked(
        conn: &'conn Connection,
        behavior: TransactionBehavior,
    ) -> Result<Transaction<'conn>> {
        let sql = match behavior {
            TransactionBehavior::Deferred => "BEGIN DEFERRED",
            TransactionBehavior::Immediate => "BEGIN IMMEDIATE",
            TransactionBehavior::Exclusive => "BEGIN EXCLUSIVE",
        };
        conn.execute_batch(sql).map(|()| Transaction {
            conn,
            drop_behavior: DropBehavior::Rollback,
        })
    }

    /// The current drop behavior.
    #[inline]
    #[must_use]
    pub fn drop_behavior(&self) -> DropBehavior {
        self.drop_behavior
    }

    /// Configure what happens when the transaction is dropped.
    #[inline]
    pub fn set_drop_behavior(&mut self, drop_behavior: DropBehavior) {
        self.drop_behavior = drop_behavior;
    }

    /// Consume and commit the transaction.
    #[inline]
    pub fn commit(mut self) -> Result<()> {
        self.commit_()
    }

    fn commit_(&mut self) -> Result<()> {
        self.conn.execute_batch("COMMIT")
    }

    /// Consume and roll back the transaction.
    #[inline]
    pub fn rollback(mut self) -> Result<()> {
        self.rollback_()
    }

    fn rollback_(&mut self) -> Result<()> {
        self.conn.execute_batch("ROLLBACK")
    }

    /// Consume and run the configured drop behavior. With
    /// [`DropBehavior::Commit`], a successful rollback after a failed
    /// commit also returns success. Use [`Self::commit`] to observe
    /// commit failures in durable write paths.
    #[inline]
    pub fn finish(mut self) -> Result<()> {
        self.finish_()
    }

    fn finish_(&mut self) -> Result<()> {
        if self.conn.is_autocommit() {
            return Ok(());
        }
        match self.drop_behavior {
            DropBehavior::Commit => self.commit_().or_else(|_| self.rollback_()),
            DropBehavior::Rollback => self.rollback_(),
            DropBehavior::Ignore => Ok(()),
            DropBehavior::Panic => panic!("Transaction dropped unexpectedly."),
        }
    }
}

impl std::ops::Deref for Transaction<'_> {
    type Target = Connection;

    #[inline]
    fn deref(&self) -> &Connection {
        self.conn
    }
}

impl Drop for Transaction<'_> {
    #[expect(unused_must_use)]
    fn drop(&mut self) {
        self.finish_();
    }
}

/// The `main` database name.
pub const MAIN_DB: &CStr = c"main";
/// The `temp` database name.
pub const TEMP_DB: &CStr = c"temp";

// Keep the `ToSql` import exercised in this module's public signature
// documentation path; this also mirrors rusqlite's re-export surface.
#[allow(unused_imports)]
use ToSql as _;
