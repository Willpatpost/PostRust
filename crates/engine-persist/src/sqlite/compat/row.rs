//! Result-row handles and mapped row iterators.

use super::value_types::{FromSql, FromSqlError, Type, ValueRef};
use super::{Error, Result, Statement};

/// A handle for the resulting rows of a query.
#[must_use = "Rows is lazy and will do nothing unless consumed"]
pub struct Rows<'stmt> {
    pub(super) stmt: Option<&'stmt Statement<'stmt>>,
    row: Option<Row<'stmt>>,
}

impl<'stmt> Rows<'stmt> {
    #[inline]
    pub(super) fn new(stmt: &'stmt Statement<'stmt>) -> Self {
        Self {
            stmt: Some(stmt),
            row: None,
        }
    }

    fn reset(&mut self) -> Result<()> {
        if let Some(stmt) = self.stmt.take() {
            stmt.reset()
        } else {
            Ok(())
        }
    }

    /// Advance to the next row, returning `Ok(None)` at the end.
    #[expect(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Result<Option<&Row<'stmt>>> {
        self.advance()?;
        Ok(self.get())
    }

    fn advance(&mut self) -> Result<()> {
        if let Some(stmt) = self.stmt {
            match stmt.step() {
                Ok(true) => {
                    self.row = Some(Row { stmt });
                    Ok(())
                }
                Ok(false) => {
                    let result = self.reset();
                    self.row = None;
                    result
                }
                Err(error) => {
                    let _ = self.reset();
                    self.row = None;
                    Err(error)
                }
            }
        } else {
            self.row = None;
            Ok(())
        }
    }

    fn get(&self) -> Option<&Row<'stmt>> {
        self.row.as_ref()
    }

    /// Map over these rows, producing an iterator of mapped results.
    #[inline]
    pub fn mapped<F, B>(self, f: F) -> MappedRows<'stmt, F>
    where
        F: FnMut(&Row<'_>) -> Result<B>,
    {
        MappedRows { rows: self, map: f }
    }

    /// Map over these rows with an error type convertible from `Error`.
    #[inline]
    pub fn and_then<F, T, E>(self, f: F) -> AndThenRows<'stmt, F>
    where
        F: FnMut(&Row<'_>) -> Result<T, E>,
    {
        AndThenRows { rows: self, map: f }
    }

    /// Give access to the underlying statement.
    #[must_use]
    pub fn as_ref(&self) -> Option<&Statement<'stmt>> {
        self.stmt
    }

    #[inline]
    pub(super) fn get_expected_row(&mut self) -> Result<&Row<'stmt>> {
        match self.next()? {
            Some(row) => Ok(row),
            None => Err(Error::QueryReturnedNoRows),
        }
    }
}

impl Drop for Rows<'_> {
    #[expect(unused_must_use)]
    fn drop(&mut self) {
        self.reset();
    }
}

/// An iterator over the mapped resulting rows of a query.
#[must_use = "iterators are lazy and do nothing unless consumed"]
pub struct MappedRows<'stmt, F> {
    rows: Rows<'stmt>,
    map: F,
}

impl<T, F> Iterator for MappedRows<'_, F>
where
    F: FnMut(&Row<'_>) -> Result<T>,
{
    type Item = Result<T>;

    fn next(&mut self) -> Option<Self::Item> {
        let map = &mut self.map;
        self.rows
            .next()
            .transpose()
            .map(|row_result| row_result.and_then(map))
    }
}

/// An iterator over mapped rows with a unifying error type.
#[must_use = "iterators are lazy and do nothing unless consumed"]
pub struct AndThenRows<'stmt, F> {
    rows: Rows<'stmt>,
    map: F,
}

impl<T, E, F> Iterator for AndThenRows<'_, F>
where
    E: From<Error>,
    F: FnMut(&Row<'_>) -> Result<T, E>,
{
    type Item = Result<T, E>;

    fn next(&mut self) -> Option<Self::Item> {
        let map = &mut self.map;
        self.rows
            .next()
            .transpose()
            .map(|row_result| row_result.map_err(E::from).and_then(map))
    }
}

/// A single result row of a query.
pub struct Row<'stmt> {
    pub(super) stmt: &'stmt Statement<'stmt>,
}

impl Row<'_> {
    /// Get the value of a particular column of the result row.
    pub fn get<I: RowIndex, T: FromSql>(&self, index: I) -> Result<T> {
        let index = index.idx(self.stmt)?;
        let value = self.stmt.value_ref(index);
        FromSql::column_result(value).map_err(|error| match error {
            FromSqlError::InvalidType => Error::InvalidColumnType(
                index,
                self.stmt.column_name_unwrap(index).into(),
                value.data_type(),
            ),
            FromSqlError::OutOfRange(value) => Error::IntegralValueOutOfRange(index, value),
            FromSqlError::Utf8Error(error) => Error::Utf8Error(index, error),
            FromSqlError::Other(error) => {
                Error::FromSqlConversionFailure(index, value.data_type(), error)
            }
            FromSqlError::InvalidBlobSize { .. } => {
                Error::FromSqlConversionFailure(index, value.data_type(), Box::new(error))
            }
        })
    }

    /// Get the value of a particular column without copying it.
    pub fn get_ref<I: RowIndex>(&self, index: I) -> Result<ValueRef<'_>> {
        let index = index.idx(self.stmt)?;
        Ok(self.stmt.value_ref(index))
    }

    #[track_caller]
    pub fn get_unwrap<I: RowIndex, T: FromSql>(&self, index: I) -> T {
        self.get(index).unwrap()
    }

    #[track_caller]
    pub fn get_ref_unwrap<I: RowIndex>(&self, index: I) -> ValueRef<'_> {
        self.get_ref(index).unwrap()
    }
}

impl<'stmt> AsRef<Statement<'stmt>> for Row<'stmt> {
    fn as_ref(&self) -> &Statement<'stmt> {
        self.stmt
    }
}

impl std::fmt::Debug for Row<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut map = f.debug_map();
        for column in 0..self.stmt.column_count() {
            let name = self.stmt.column_name(column).expect("valid column index");
            map.key(&name);
            match self.get_ref(column) {
                Ok(ValueRef::Null) => map.value(&(Type::Null, ())),
                Ok(ValueRef::Integer(value)) => map.value(&(Type::Integer, value)),
                Ok(ValueRef::Real(value)) => map.value(&(Type::Real, value)),
                Ok(ValueRef::Text(value)) => {
                    map.value(&(Type::Text, String::from_utf8_lossy(value)))
                }
                Ok(ValueRef::Blob(value)) => map.value(&(Type::Blob, value.len())),
                Err(error) => map.value(&error),
            };
        }
        map.finish()
    }
}

mod sealed {
    pub trait Sealed {}
    impl Sealed for usize {}
    impl Sealed for &str {}
}

/// A type that can index into columns of a row.
pub trait RowIndex: sealed::Sealed {
    fn idx(&self, stmt: &Statement<'_>) -> Result<usize>;
}

impl RowIndex for usize {
    #[inline]
    fn idx(&self, stmt: &Statement<'_>) -> Result<usize> {
        if *self >= stmt.column_count() {
            Err(Error::InvalidColumnIndex(*self))
        } else {
            Ok(*self)
        }
    }
}

impl RowIndex for &'_ str {
    #[inline]
    fn idx(&self, stmt: &Statement<'_>) -> Result<usize> {
        stmt.column_index(self)
    }
}

macro_rules! tuple_try_from_row {
    ($($field:ident),*) => {
        impl<'a, $($field,)*> std::convert::TryFrom<&'a Row<'a>> for ($($field,)*)
        where
            $($field: FromSql,)*
        {
            type Error = Error;

            #[allow(unused_assignments, unused_variables, unused_mut)]
            fn try_from(row: &'a Row<'a>) -> Result<Self> {
                let mut index = 0;
                $(
                    #[expect(non_snake_case)]
                    let $field = row.get::<_, $field>(index)?;
                    index += 1;
                )*
                Ok(($($field,)*))
            }
        }
    };
}

macro_rules! tuples_try_from_row {
    () => {
        tuple_try_from_row!();
    };
    ($first:ident $(, $remaining:ident)*) => {
        tuple_try_from_row!($first $(, $remaining)*);
        tuples_try_from_row!($($remaining),*);
    };
}

tuples_try_from_row!(A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P);
