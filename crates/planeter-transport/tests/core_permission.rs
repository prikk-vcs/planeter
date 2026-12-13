//! The resolution of a repository role (`planeter_core::resolve_repo_role`): the owner, a stranger, the highest of the direct and the team grants,
//! an organization's admin. They were unit tests of `planeter-core`'s `permission.rs` over the in-memory membership store; that store is gone
//! (RFC 016 stage 1 step D1) and `planeter-core` cannot list the storage engine, so they run here, over the SQLite membership store.

use planeter_core::resolve_repo_role;
use planeter_store::{OrgId, OrgRole, Owner, RepoId, Role, Subject, TeamId, UserId};
use planeter_store_sqlite::Stores;

#[test]
fn owner_of_a_personal_repo_is_admin() {
    let stores = Stores::open_in_memory().unwrap();
    let store = stores.membership_setup();
    let role = resolve_repo_role(
        &store,
        &UserId::new("alice"),
        &RepoId::new("r1"),
        &Owner::User("alice".into()),
    )
    .unwrap();
    assert_eq!(role, Some(Role::Admin));
}

#[test]
fn a_stranger_resolves_to_no_role() {
    let stores = Stores::open_in_memory().unwrap();
    let store = stores.membership_setup();
    let role = resolve_repo_role(
        &store,
        &UserId::new("mallory"),
        &RepoId::new("r1"),
        &Owner::User("alice".into()),
    )
    .unwrap();
    assert_eq!(role, None);
}

#[test]
fn max_privilege_wins_across_sources() {
    let stores = Stores::open_in_memory().unwrap();
    let store = stores.membership_setup();
    let user = UserId::new("bob");
    let repo = RepoId::new("r1");
    let org = "acme";

    // Direct Write grant + a Maintain grant via a team → Maintain wins.
    store
        .grant_repo_role(Subject::User(user.clone()), repo.clone(), Role::Write)
        .unwrap();
    let team = TeamId::new("dev");
    store.create_team(team.clone(), OrgId::new(org)).unwrap();
    store.add_team_member(user.clone(), team.clone()).unwrap();
    store
        .grant_repo_role(Subject::Team(team), repo.clone(), Role::Maintain)
        .unwrap();

    let role = resolve_repo_role(&store, &user, &repo, &Owner::Org(org.into())).unwrap();
    assert_eq!(role, Some(Role::Maintain));
}

#[test]
fn org_admin_is_admin_on_org_repos() {
    let stores = Stores::open_in_memory().unwrap();
    let store = stores.membership_setup();
    let user = UserId::new("carol");
    let org = OrgId::new("acme");
    store
        .set_org_role(user.clone(), org.clone(), OrgRole::Admin)
        .unwrap();
    let role = resolve_repo_role(
        &store,
        &user,
        &RepoId::new("r1"),
        &Owner::Org("acme".into()),
    )
    .unwrap();
    assert_eq!(role, Some(Role::Admin));
}
