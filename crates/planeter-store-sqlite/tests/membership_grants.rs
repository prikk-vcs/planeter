//! Direct and team grants of a repository role, and that a grant only raises (they were unit tests of `planeter-store`'s `membership.rs`, over
//! the in-memory membership store; that store is gone, RFC 016 stage 1 step D1, and they run here over the SQLite one).

use planeter_store::{MembershipStore, OrgId, RepoId, Role, Subject, TeamId, UserId};
use planeter_store_sqlite::{SqliteDb, SqliteMembershipStore};

fn store() -> SqliteMembershipStore {
    SqliteMembershipStore::new(SqliteDb::open_in_memory().unwrap())
}

#[test]
fn direct_and_team_grants_are_recorded() {
    let s = store();
    let user = UserId::new("alice");
    let repo = RepoId::new("r1");
    let org = OrgId::new("acme");

    s.grant_repo_role(Subject::User(user.clone()), repo.clone(), Role::Write)
        .unwrap();
    assert_eq!(
        s.direct_repo_grants(&user, &repo).unwrap(),
        vec![Role::Write]
    );

    let team = TeamId::new("dev");
    s.create_team(team.clone(), org.clone()).unwrap();
    s.add_team_member(user.clone(), team.clone()).unwrap();
    s.grant_repo_role(Subject::Team(team.clone()), repo.clone(), Role::Maintain)
        .unwrap();
    assert_eq!(
        s.team_repo_grants(&user, &org, &repo).unwrap(),
        vec![Role::Maintain]
    );

    // A team in a different org confers nothing.
    let other = OrgId::new("other");
    assert!(s.team_repo_grants(&user, &other, &repo).unwrap().is_empty());
}

#[test]
fn grant_only_raises_never_lowers() {
    let s = store();
    let user = UserId::new("alice");
    let repo = RepoId::new("r1");
    s.grant_repo_role(Subject::User(user.clone()), repo.clone(), Role::Maintain)
        .unwrap();
    s.grant_repo_role(Subject::User(user.clone()), repo.clone(), Role::Read)
        .unwrap();
    assert_eq!(
        s.direct_repo_grants(&user, &repo).unwrap(),
        vec![Role::Maintain]
    );
}
