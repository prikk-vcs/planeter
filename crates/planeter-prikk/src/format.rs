//! A repository's **format** (prikk 0.61.0 and 0.62.0; ledger PK-98, PK-99): the number prikk keeps for how a repository is laid out, which only
//! `prikk format upgrade` changes and which prikk 0.60.0 cannot read above 8.
//!
//! planeter **names** the format of what it makes and never takes prikk's default (the default moves with prikk), reads the format of a repository
//! with `prikk format show`, and never upgrades one (that is the operator's explicit act, on a stopped server).

/// A repository format planeter makes a repository in and hosts: 8 (prikk 0.57.0 to 0.60.0's default) and 9 (the default since prikk 0.61.0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RepositoryFormat {
    V8,
    V9,
}

impl RepositoryFormat {
    /// The number `init --repository-format` takes and `format show` prints.
    pub const fn number(self) -> u64 {
        match self {
            RepositoryFormat::V8 => 8,
            RepositoryFormat::V9 => 9,
        }
    }

    /// The format a number names, or `None` for a format planeter does not know how to make a stage for (a plan of prikk's, such as 10, is not
    /// guessed at).
    pub const fn from_number(n: u64) -> Option<RepositoryFormat> {
        match n {
            8 => Some(RepositoryFormat::V8),
            9 => Some(RepositoryFormat::V9),
            _ => None,
        }
    }
}

/// The format of **every new repository** planeter makes (a creation, and a creation from a maintainer's archive), passed to
/// `init --repository-format`.
///
/// It is a number planeter names and never prikk's default: prikk's default moves with prikk (0.61.0 made it 9; 0.63.0 plans a format 10), and
/// what a forge creates must move only when a planeter release says so. A **delivery** does not use it: a delivery's stage is made at the live
/// repository's own format (`docs/deliveries.md`).
pub const NEW_REPOSITORY_FORMAT: RepositoryFormat = RepositoryFormat::V9;

/// The schema of `prikk format show --format json`.
pub(crate) const FORMAT_SHOW_SCHEMA: &str = "format-show-v1";

/// `format-show-v1`: `{"schema_version", "format", "current"}`. Strict on what is read (a missing or mistyped field is a failure); unknown
/// fields are tolerated, as in every reader of this crate.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub(crate) struct FormatShow {
    pub format: u64,
    /// The newest format this prikk makes. Read to be sure the document is the one expected; not used.
    #[allow(dead_code)]
    pub current: u64,
}
