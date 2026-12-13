//! Membership resolution (RFC 002 D-4): a principal's *user* + a repository → the **effective role**,
//! computed from direct grants, team grants, org role, and personal ownership. This is the only place
//! that reads the [`MembershipStore`]; `authorize()` itself is pure over the resolved role this yields
//! (RFC 002 "the decision reads state passed in"). Least privilege is the default — an unmatched
//! principal resolves to `None`, which `authorize()` treats as deny.

use planeter_store::membership::owner_org;
use planeter_store::{MembershipStore, OrgRole, Owner, RepoId, Role, StoreError, UserId};

/// The effective role a user holds on a repository, or `None` if they hold none.
///
/// Resolution takes the **maximum** privilege across every source (D-4, least-privilege by default):
/// - personal ownership: the user who *is* the repo's owner is `Admin`;
/// - org admin: an `Admin` of the owning org is `Admin` on its repos;
/// - direct per-repo grants to the user;
/// - grants to teams (in the owning org) the user belongs to.
pub fn resolve_repo_role(
    store: &dyn MembershipStore,
    user: &UserId,
    repo_id: &RepoId,
    owner: &Owner,
) -> Result<Option<Role>, StoreError> {
    let mut best: Option<Role> = None;
    let raise = |r: Role, best: &mut Option<Role>| {
        if best.is_none_or(|b| r > b) {
            *best = Some(r);
        }
    };

    // Personal repo: the owning user is admin of their own repo.
    if let Owner::User(handle) = owner
        && handle == user.as_str()
    {
        raise(Role::Admin, &mut best);
    }

    for r in store.direct_repo_grants(user, repo_id)? {
        raise(r, &mut best);
    }

    if let Some(org) = owner_org(owner) {
        // Org admins are admins on the org's repositories.
        if store.org_role(user, &org)? == Some(OrgRole::Admin) {
            raise(Role::Admin, &mut best);
        }
        for r in store.team_repo_grants(user, &org, repo_id)? {
            raise(r, &mut best);
        }
    }

    Ok(best)
}
