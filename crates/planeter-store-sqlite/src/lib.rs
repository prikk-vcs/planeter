//! planeter's SQLite storage engine (RFC 016, Amendment 1 and its Correction 1).
//!
//! **This is the one crate of the workspace that names the SQLite driver**, and it holds every SQL statement, schema step and pragma.
//! It implements the interfaces of `planeter-store` (records, traits, in-memory implementations) and of `planeter-auth` (the account,
//! session, credential and event stores, and the account operations). `tools/boundary-check` keeps it so: the driver is named nowhere else,
//! and only the `planeter` binary lists this crate under `[dependencies]`.
#![forbid(unsafe_code)]
