//! Roles and membership records — the *inputs* to an authorization decision (RFC 002 D-4). These are
//! pure data plus their persistence; the **decision** that reads them is `planeter-core`'s
//! `authorize()`, and the resolution algorithm (membership → effective role) is core's too. Kept in the
//! lower store layer because grant records must be persisted and because `authorize()` (core) may read
//! them, never the reverse (RFC 001 layering).

use crate::model::{Owner, RepoId};
use crate::store::Result;

/// A user handle (the `<owner>` of a user-owned repo, and the identity a principal carries).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UserId(pub String);

impl UserId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// An organization handle.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OrgId(pub String);

impl OrgId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A team within an organization.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TeamId(pub String);

impl TeamId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A per-repository role, **totally ordered** by privilege (RFC 002 D-4): `Read ⊂ Write ⊂ Maintain ⊂
/// Admin`. The `Ord` derive follows declaration order, so `Read < Write < Maintain < Admin` — the
/// resolution algorithm takes the `max` across a principal's grants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// Browse/clone/pull.
    Read,
    /// `Read` + push (contribute author-signed patches).
    Write,
    /// `Write` + merge-seal and ref protection.
    Maintain,
    /// `Maintain` + repository administration (settings, rename/transfer, delete, grants).
    Admin,
}

/// An organization role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OrgRole {
    /// A member of the org (may be granted repos; may create repos if the org allows).
    Member,
    /// An org administrator (implicitly `Admin` on the org's repositories).
    Admin,
}

/// The subject of a per-repo role grant: a user directly, or a team (all its members inherit it).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Subject {
    User(UserId),
    Team(TeamId),
}

/// The raw membership/grant records for one deployment. Read by core's resolution algorithm; never
/// interpreted here. A trait so the backend is swappable (the SQLite store in `planeter-store-sqlite` is the one there is —
/// as with [`crate::RepositoryStore`]).
pub trait MembershipStore: Send + Sync {
    /// Direct per-repo role grants to this user (not via a team). At most one (a grant is one role): no order.
    fn direct_repo_grants(&self, user: &UserId, repo_id: &RepoId) -> Result<Vec<Role>>;

    /// Per-repo role grants to teams that `user` belongs to *and* that live in `org` (the repo's owning
    /// org). Returns the roles those team grants confer: **a set, in no order a caller may rely on** (resolution takes the greatest).
    fn team_repo_grants(&self, user: &UserId, org: &OrgId, repo_id: &RepoId) -> Result<Vec<Role>>;

    /// This user's org role in `org`, if any.
    fn org_role(&self, user: &UserId, org: &OrgId) -> Result<Option<OrgRole>>;

    /// Grant `user` at least `role` on `repo_id`: the stored role afterwards is **the greater of the one stored and `role`** (by the order of
    /// [`Role`]; never lower than before), and a user with no grant gets `role`. What a creation does for its creator (RFC 004 part 7).
    ///
    /// **One operation** (RFC 016 Amendment 1 R-2): the read of the stored role and the write of the greater are one step, so of several
    /// callers granting different roles to one user on one repository the stored role is the greatest of them whatever order they run in, on
    /// any handle; no caller's grant is lost to another's. The stores' own `grant_repo_role` does the same for any subject.
    fn grant_at_least(&self, user: UserId, repo_id: RepoId, role: Role) -> Result<()>;

    /// Forget every grant on `repo_id`: a creation that did not finish removes the repository whole, grants included.
    fn forget_repo(&self, repo_id: &RepoId) -> Result<()>;
}

/// Helper: the owner's org id, if the owner is an organization.
pub fn owner_org(owner: &Owner) -> Option<OrgId> {
    match owner {
        Owner::Org(h) => Some(OrgId::new(h.clone())),
        Owner::User(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_are_ordered_by_privilege() {
        assert!(Role::Read < Role::Write);
        assert!(Role::Write < Role::Maintain);
        assert!(Role::Maintain < Role::Admin);
        assert_eq!(
            [Role::Read, Role::Admin, Role::Write].iter().max(),
            Some(&Role::Admin)
        );
    }
}
