//! **The one place an integer crosses between the store's types and SQLite's** (RFC 016 Amendment 1 R-4).
//!
//! SQLite keeps a signed 64-bit integer; the store's records carry `u64` and `u32`. A value that does not fit is never wrapped
//! (`as i64`), never saturated (`unwrap_or(i64::MAX)`) and never zeroed (`unwrap_or(0)`): **a `u64` above `i64::MAX` handed to a write is
//! [`StoreError::Invalid`]** (the caller's value is refused, nothing is written), and **a negative stored value read as unsigned is
//! [`StoreError::Backend`]** (the database holds what no write of this engine can have put there: a fault, not a zero).

use planeter_store::StoreError;
use planeter_store::store::Result;

/// A `u64` as the database's integer; `Invalid` when it does not fit.
pub(crate) fn to_db(v: u64) -> Result<i64> {
    i64::try_from(v)
        .map_err(|_| StoreError::Invalid(format!("{v} does not fit a database integer")))
}

/// A stored integer as a `u64`; `Backend` when it is negative.
pub(crate) fn from_db(v: i64) -> Result<u64> {
    u64::try_from(v)
        .map_err(|_| StoreError::Backend(format!("a negative stored value ({v}) read as unsigned")))
}

/// A stored integer as a `u32`; `Backend` when it is negative or above `u32::MAX`.
pub(crate) fn from_db_u32(v: i64) -> Result<u32> {
    u32::try_from(v).map_err(|_| {
        StoreError::Backend(format!(
            "a stored value ({v}) does not fit an unsigned 32-bit number"
        ))
    })
}

/// The same reads, inside a row closure (which answers `rusqlite::Result`): the failure is a conversion failure of the column, which the
/// statement's own `backend` mapping turns into [`StoreError::Backend`].
pub(crate) fn col_u64(r: &rusqlite::Row<'_>, idx: usize) -> rusqlite::Result<u64> {
    let v: i64 = r.get(idx)?;
    u64::try_from(v).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(idx, rusqlite::types::Type::Integer, Box::new(e))
    })
}

/// [`col_u64`] for a nullable column.
pub(crate) fn col_opt_u64(r: &rusqlite::Row<'_>, idx: usize) -> rusqlite::Result<Option<u64>> {
    let v: Option<i64> = r.get(idx)?;
    v.map(|v| {
        u64::try_from(v).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(
                idx,
                rusqlite::types::Type::Integer,
                Box::new(e),
            )
        })
    })
    .transpose()
}

/// [`col_opt_u64`] for a `u32`.
pub(crate) fn col_opt_u32(r: &rusqlite::Row<'_>, idx: usize) -> rusqlite::Result<Option<u32>> {
    let v: Option<i64> = r.get(idx)?;
    v.map(|v| {
        u32::try_from(v).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(
                idx,
                rusqlite::types::Type::Integer,
                Box::new(e),
            )
        })
    })
    .transpose()
}

/// [`col_u64`] for a `u32`.
pub(crate) fn col_u32(r: &rusqlite::Row<'_>, idx: usize) -> rusqlite::Result<u32> {
    let v: i64 = r.get(idx)?;
    u32::try_from(v).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(idx, rusqlite::types::Type::Integer, Box::new(e))
    })
}
