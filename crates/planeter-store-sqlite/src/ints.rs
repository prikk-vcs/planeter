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

// ------------------------------------------------------------------------------------------------ the account tables' side
//
// The account stores answer `AuthError` / `AccountRefusal`, not `StoreError`, and most of their statements run inside a closure that answers
// `rusqlite::Result` (which `immediate` maps to `Backend`). **`Invalid` is not an answer a person gets** from an account operation: a value
// that does not fit (only a clock above `i64::MAX`, or a hand-made record above it: **no value a person sends reaches these**, the token's
// expiry and name being bounded by `check_new_token` before the store) is the `Backend` answer, **and nothing is written**; a stored negative
// number read as unsigned is the same `Backend` answer, **never `0`**.

/// A `u64` as the database's integer, inside a statement's closure; the error says what did not fit, and nothing is written.
pub(crate) fn sql_i64(v: u64) -> rusqlite::Result<i64> {
    i64::try_from(v).map_err(|_| {
        rusqlite::Error::ToSqlConversionFailure(
            format!("{v} does not fit a database integer").into(),
        )
    })
}

/// [`sql_i64`] for an optional value.
pub(crate) fn sql_opt_i64(v: Option<u64>) -> rusqlite::Result<Option<i64>> {
    v.map(sql_i64).transpose()
}

/// A `usize` (a limit, a constant) as the database's integer.
pub(crate) fn sql_limit(v: usize) -> rusqlite::Result<i64> {
    i64::try_from(v).map_err(|_| {
        rusqlite::Error::ToSqlConversionFailure(
            format!("{v} does not fit a database integer").into(),
        )
    })
}

/// A stored integer as a `u64`; a negative one is an error (a fault of the file), never `0`.
pub(crate) fn sql_u64(v: i64) -> rusqlite::Result<u64> {
    u64::try_from(v).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(0, v))
}

/// [`sql_u64`] for a nullable column.
pub(crate) fn sql_opt_u64(v: Option<i64>) -> rusqlite::Result<Option<u64>> {
    v.map(sql_u64).transpose()
}

/// A stored count as a `usize`; a negative one is an error.
pub(crate) fn sql_usize(v: i64) -> rusqlite::Result<usize> {
    usize::try_from(v).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(0, v))
}

/// A count as the `u32` an event's detail carries; one that does not fit is an error, never `u32::MAX`.
pub(crate) fn sql_count_u32(v: usize) -> rusqlite::Result<u32> {
    u32::try_from(v).map_err(|_| {
        rusqlite::Error::ToSqlConversionFailure(
            format!("{v} does not fit an unsigned 32-bit number").into(),
        )
    })
}
