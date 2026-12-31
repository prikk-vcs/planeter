//! **The account half of the conformance suite** (RFC 016 D-4; Amendment 1 §6; D2c): what the account operations must do **when callers race**,
//! written once over the traits and run by an engine's own tests. It names no engine: an engine supplies an [`AccountWorld`], a closure that
//! returns the stores of a fresh database, and runs the functions of this module over it. Behind the `conformance` feature, so that no
//! production build carries it.
//!
//! The harness (the barrier, the rounds, the two ways, the voice of a failure) is `planeter_store::conformance`'s and is used as it is:
//! [`Race`], [`Way`], [`race_with`], [`at`], [`rounds_over`], [`fail`]. A round is on **fresh data**; a round passes only if the contract's
//! postcondition holds; the first that fails fails the run with a message naming the operation, the way, the round and the postcondition.
//!
//! **What a racer may do and what it may not:** it calls the operations through the traits, **never an engine type**. Where a race needs a world
//! set up (an account, a repository, a sign-in) it is set up with the operations themselves (`create_account`, `grant_role`, `create_for`).
//!
//! **The races** (numbers are the handoff's): 1 `create_account`, 2 `revoke_role`, 3 `grant_role`, 4 `link_oidc`, 5 `create_token`, 5b a token from
//! a sign-in against the sign-in's end, 6 `disable` against what begins, 7 `write_password` with a proof, 8 `set_password_hash`, 9 `create_for`
//! against a password change, 10 `touch_token`, 11 the reads as snapshots, 12 the event an operation answers is the one it wrote.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use planeter_core::creation::handle_key;
use planeter_store::conformance::{Race, Stores, Way, at, fail, race_with, rounds_over};
use planeter_store::{
    Owner, ProposalPolicy, RepoId, RepositoryRecord, Reservation, UserId, Visibility,
};

use crate::accounts::{RepoRole, SessionCheck, TokenSpec};
use crate::credential::{CredentialStore, TOKENS_MAX, TokenError};
use crate::events::{AccountEvent, AccountEventKind, AccountEventStore, EventBy, EventDetail};
use crate::hashing::{PasswordHash, TokenHash};
use crate::identity::AccountStore;
use crate::ops::{AccountOps, AccountRefusal};
use crate::proof::{PasswordProof, ProviderProof, SignInProof};
use crate::session::{Session, SessionStore};

use planeter_core::ScopeAccess;

/// The stores of the account suite, over one database: the repository-side stores of the base suite (a role is on a repository) and the account
/// ones. One value is one handle on the file.
#[derive(Clone)]
pub struct AccountStores {
    pub base: Stores,
    pub ops: Arc<dyn AccountOps>,
    pub accounts: Arc<dyn AccountStore>,
    pub sessions: Arc<dyn SessionStore>,
    pub credentials: Arc<dyn CredentialStore>,
    pub events: Arc<dyn AccountEventStore>,
}

/// What an engine supplies: a **fresh database** (nothing in it) and `connections` handles on it. Called once per round.
pub trait AccountWorld: Sync {
    fn fresh(&self, connections: usize) -> Vec<AccountStores>;
}

const NOW: u64 = 1_000_000;

fn rounds(world: &dyn AccountWorld, race: &Race, body: impl FnMut(usize, &[AccountStores])) {
    rounds_over(&|n| world.fresh(n), race, body);
}

// ------------------------------------------------------------------------------------------------ a world's set-up, by the operations

fn account(s: &AccountStores, handle: &str) {
    s.ops
        .create_account(
            handle,
            handle,
            &handle_key(handle),
            None,
            i64::try_from(NOW).unwrap(),
            EventBy::Operator,
            NOW,
        )
        .unwrap_or_else(|e| panic!("set-up: account {handle}: {e:?}"));
}

fn account_with_password(s: &AccountStores, handle: &str, hash: &str) {
    s.ops
        .create_account(
            handle,
            handle,
            &handle_key(handle),
            Some(hash.to_owned()),
            i64::try_from(NOW).unwrap(),
            EventBy::Operator,
            NOW,
        )
        .unwrap_or_else(|e| panic!("set-up: account {handle}: {e:?}"));
}

/// A ready repository of an **organization** `owner` (so that nobody is an administrator by owning it: administrators are the grants).
fn org_repository(s: &AccountStores, id: &str, owner: &str, name: &str) {
    s.base
        .repositories
        .create(RepositoryRecord {
            repo_id: RepoId::new(id),
            owner: Owner::Org(owner.to_owned()),
            name: name.to_owned(),
            visibility: Visibility::Private,
            created_at: 10,
            prikk_format_version: None,
            proposals: ProposalPolicy::default(),
            path: std::path::PathBuf::from(format!("/repos/{id}/.prikk")),
        })
        .unwrap_or_else(|e| panic!("set-up: repository {owner}/{name}: {e:?}"));
}

fn grant(s: &AccountStores, handle: &str, owner: &str, name: &str, role: RepoRole) {
    s.ops
        .grant_role(handle, owner, name, role, EventBy::Operator, NOW)
        .unwrap_or_else(|e| panic!("set-up: grant {handle} on {owner}/{name}: {e:?}"));
}

fn sign_in(s: &AccountStores, handle: &str, at: u64) -> Session {
    s.sessions
        .create_for(
            &SignInProof::Provider(ProviderProof::new(UserId::new(handle))),
            at,
            at + 100_000,
        )
        .unwrap_or_else(|e| panic!("set-up: sign-in of {handle}: {e:?}"))
        .unwrap_or_else(|| panic!("set-up: sign-in of {handle} was refused"))
}

fn spec<'a>(handle: &'a str, name: &'a str, hash: &str) -> TokenSpec<'a> {
    TokenSpec {
        handle,
        hash: TokenHash(hash.to_owned()),
        name,
        access: ScopeAccess::ReadOnly,
        repos: &[],
        expires_at: NOW + 90 * 86_400,
        from_session: None,
    }
}

fn events_of(s: &AccountStores, handle: &str, kind: AccountEventKind) -> Vec<AccountEvent> {
    s.events
        .recent(handle, 1000)
        .expect("read events")
        .into_iter()
        .filter(|e| e.kind == kind)
        .collect()
}

fn pw(h: &str) -> PasswordHash {
    PasswordHash(h.to_owned())
}

fn live_sessions(s: &AccountStores, handle: &str, now: u64) -> usize {
    s.sessions
        .list(&UserId::new(handle), now)
        .expect("list sessions")
        .len()
}

// ------------------------------------------------------------------------------------------------ 1. create_account (I-3)

/// **`create_account`** (I-3). N racers make an account with the handle `Bob`, `bob` or `BOB`: **exactly one is made**, the others are
/// [`AccountRefusal::HandleTaken`] (never a backend failure), one `created` event, one handle in the table and no collision.
pub fn racing_creations_of_one_handle_have_one_winner(world: &dyn AccountWorld, race: Race) {
    const OP: &str = "create_account (racing creations of one handle, any case)";
    rounds(world, &race, |round, h| {
        let names = ["Bob", "bob", "BOB"];
        let out = race_with(&race, |i| {
            let handle = names[i % names.len()];
            at(h, i).ops.create_account(
                handle,
                handle,
                &handle_key(handle),
                None,
                1,
                EventBy::Operator,
                NOW,
            )
        });
        let made = out.iter().filter(|r| r.is_ok()).count();
        let taken = out
            .iter()
            .filter(|r| matches!(r, Err(AccountRefusal::HandleTaken)))
            .count();
        let handles = h[0].ops.all_handles().unwrap();
        let created: usize = names
            .iter()
            .map(|n| events_of(&h[0], n, AccountEventKind::Created).len())
            .sum();
        let collisions = h[0].ops.collisions().unwrap();
        if made != 1
            || taken != race.threads - 1
            || handles.len() != 1
            || created != 1
            || !collisions.is_empty()
        {
            fail(
                OP,
                &race,
                round,
                "exactly one Ok, all others HandleTaken (none Backend), one handle stored, one `created` event, no collision",
                (&out, &handles, created, &collisions),
            );
        }
        // The stored key is the Rust key: the same handle in another case is taken whatever it was written as.
        let again = h[0].ops.create_account(
            "bOb",
            "bOb",
            &handle_key("bOb"),
            None,
            1,
            EventBy::Operator,
            NOW,
        );
        if !matches!(again, Err(AccountRefusal::HandleTaken)) {
            fail(OP, &race, round, "the stored key is the Rust key", again);
        }
    });
}

// ------------------------------------------------------------------------------------------------ 2. revoke_role (I-5)

/// **`revoke_role`** (I-5): at least one administrator remains. Two administrators and N callers revoking both: **at most one** is revoked and the
/// other is [`AccountRefusal::LastAdministrator`]; one administrator and N callers: **all** are `LastAdministrator`; with `allow_no_admin` both go.
pub fn racing_revocations_leave_an_administrator(world: &dyn AccountWorld, race: Race) {
    const OP: &str = "revoke_role (racing revocations of administrators)";
    rounds(world, &race, |round, h| {
        for who in ["alice", "bob", "carol", "dave", "erin"] {
            account(&h[0], who);
        }
        org_repository(&h[0], "r1", "acme", "two");
        org_repository(&h[0], "r2", "acme", "one");
        org_repository(&h[0], "r3", "acme", "free");
        for (repo, who) in [
            ("two", "alice"),
            ("two", "bob"),
            ("one", "carol"),
            ("free", "dave"),
            ("free", "erin"),
        ] {
            grant(&h[0], who, "acme", repo, RepoRole::Admin);
        }
        // Two administrators, every racer revoking one of them.
        let two = race_with(&race, |i| {
            let who = if i % 2 == 0 { "alice" } else { "bob" };
            at(h, i)
                .ops
                .revoke_role(who, "acme", "two", false, EventBy::Operator, NOW)
        });
        let revoked = two.iter().filter(|r| r.is_ok()).count();
        // A second call for the grant that went is `NoGrant`; one for the other administrator is `LastAdministrator`.
        let others_ok = two.iter().all(|r| {
            matches!(
                r,
                Ok(_) | Err(AccountRefusal::LastAdministrator | AccountRefusal::NoGrant)
            )
        });
        let left = h[0].ops.repo_has_administrator("acme", "two").unwrap();
        if revoked > 1 || !others_ok || left != Some(true) {
            fail(
                OP,
                &race,
                round,
                "two administrators: at most one revoked, the others LastAdministrator, and one administrator remains",
                (&two, left),
            );
        }
        // One administrator, every racer revoking it.
        let one = race_with(&race, |i| {
            at(h, i)
                .ops
                .revoke_role("carol", "acme", "one", false, EventBy::Operator, NOW)
        });
        if !one
            .iter()
            .all(|r| matches!(r, Err(AccountRefusal::LastAdministrator)))
            || h[0].ops.repo_has_administrator("acme", "one").unwrap() != Some(true)
        {
            fail(
                OP,
                &race,
                round,
                "one administrator: every call LastAdministrator and the grant stays",
                &one,
            );
        }
        // With `allow_no_admin` (the operator said so) both go.
        let free = race_with(&race, |i| {
            let who = if i % 2 == 0 { "dave" } else { "erin" };
            at(h, i)
                .ops
                .revoke_role(who, "acme", "free", true, EventBy::Operator, NOW)
        });
        let gone = free.iter().filter(|r| r.is_ok()).count();
        if gone != 2
            || h[0].ops.repo_has_administrator("acme", "free").unwrap() != Some(false)
            || !free
                .iter()
                .all(|r| matches!(r, Ok(_) | Err(AccountRefusal::NoGrant)))
        {
            fail(
                OP,
                &race,
                round,
                "allow_no_admin: both administrators go, once each (a second revoke of the same grant is NoGrant)",
                &free,
            );
        }
        // One event per revocation done.
        let events: usize = ["alice", "bob", "carol", "dave", "erin"]
            .iter()
            .map(|w| events_of(&h[0], w, AccountEventKind::RoleRevoked).len())
            .sum();
        if events != revoked + gone {
            fail(
                OP,
                &race,
                round,
                "one `role_revoked` event per revocation done",
                (events, revoked, gone),
            );
        }
    });
}

// ------------------------------------------------------------------------------------------------ 3. grant_role

/// **`grant_role`**. N racers grant roles on one repository to one account: every call is Ok; **one event per change** (a grant of the role it
/// has already writes none: no two neighbouring events say the same role); the events the calls answer are exactly the events stored; the stored
/// role is the last written.
pub fn racing_grants_write_one_event_per_change(world: &dyn AccountWorld, race: Race) {
    const OP: &str = "grant_role (racing grants of roles)";
    rounds(world, &race, |round, h| {
        account(&h[0], "bob");
        org_repository(&h[0], "r1", "acme", "r");
        let asked = |i: usize| RepoRole::ALL[(i / 2) % RepoRole::ALL.len()];
        let out = race_with(&race, |i| {
            at(h, i)
                .ops
                .grant_role("bob", "acme", "r", asked(i), EventBy::Operator, NOW)
        });
        let events = events_of(&h[0], "bob", AccountEventKind::RoleGranted);
        let answered: Vec<&AccountEvent> = out
            .iter()
            .filter_map(|r| r.as_ref().ok().and_then(|g| g.event.as_ref()))
            .collect();
        let mut stored_sorted = events.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>();
        let mut answered_sorted = answered
            .iter()
            .map(|e| format!("{e:?}"))
            .collect::<Vec<_>>();
        stored_sorted.sort();
        answered_sorted.sort();
        // Newest first as stored; neighbouring events must differ in the role they say.
        let neighbours_differ = events.windows(2).all(|w| w[0].detail != w[1].detail);
        let stored_role = h[0]
            .ops
            .show_account("bob", 10)
            .unwrap()
            .map(|d| d.roles)
            .unwrap_or_default();
        let newest_says = events.first().map(|e| e.detail.clone());
        let stored_says = stored_role.first().map(|(repo, role)| {
            AccountEvent::typed(
                "bob",
                AccountEventKind::RoleGranted,
                EventBy::Operator,
                &EventDetail::Role {
                    repository: repo.clone(),
                    role: RepoRole::parse(role).expect("a stored role"),
                },
                NOW,
            )
            .detail
        });
        if out.iter().any(|r| r.is_err())
            || stored_sorted != answered_sorted
            || !neighbours_differ
            || newest_says != stored_says
            || stored_role.len() != 1
        {
            fail(
                OP,
                &race,
                round,
                "every call Ok; the events answered are the events stored; none for a repeat (neighbours differ); the stored role is the one the newest event says",
                (&out, &events, &stored_role),
            );
        }
    });
}

// ------------------------------------------------------------------------------------------------ 4. link_oidc

/// **`link_oidc`**. Two accounts and N racers linking **one identity** (alternately to either): **exactly one** is made (`Some(event)`); the
/// racers of the winner's account that lose are `None`, those of the other are [`AccountRefusal::IdentityTaken`]; one event; the identity is the
/// winner's. And N racers linking one identity to **one** account: one `Some`, the rest `None`, one event. `Sub` and `sub` are two identities.
pub fn racing_links_of_one_identity_have_one_winner(world: &dyn AccountWorld, race: Race) {
    const OP: &str = "link_oidc (racing links of one identity)";
    const ISS: &str = "https://idp.example";
    rounds(world, &race, |round, h| {
        account(&h[0], "alice");
        account(&h[0], "bob");
        let who = |i: usize| if i.is_multiple_of(2) { "alice" } else { "bob" };
        let out = race_with(&race, |i| {
            at(h, i)
                .ops
                .link_oidc(who(i), ISS, "shared", EventBy::Operator, NOW)
        });
        let winners: Vec<usize> = out
            .iter()
            .enumerate()
            .filter(|(_, r)| matches!(r, Ok(Some(_))))
            .map(|(i, _)| i)
            .collect();
        let owner = h[0].accounts.lookup_oidc(ISS, "shared").unwrap();
        let linked: usize = ["alice", "bob"]
            .iter()
            .map(|w| events_of(&h[0], w, AccountEventKind::IdentityLinked).len())
            .sum();
        let shape_ok = winners.len() == 1
            && out.iter().enumerate().all(|(i, r)| match r {
                Ok(Some(_)) => i == winners[0],
                Ok(None) => who(i) == who(winners[0]),
                Err(AccountRefusal::IdentityTaken) => who(i) != who(winners[0]),
                Err(_) => false,
            });
        if !shape_ok
            || linked != 1
            || owner.as_ref().map(UserId::as_str) != winners.first().map(|w| who(*w))
        {
            fail(
                OP,
                &race,
                round,
                "exactly one Some; the winner's other racers None, the other account's IdentityTaken; one event; the identity is the winner's",
                (&out, &owner, linked),
            );
        }
        // One account, one identity, N racers.
        let same = race_with(&race, |i| {
            at(h, i)
                .ops
                .link_oidc("alice", ISS, "mine", EventBy::Operator, NOW)
        });
        let some = same.iter().filter(|r| matches!(r, Ok(Some(_)))).count();
        let none = same.iter().filter(|r| matches!(r, Ok(None))).count();
        let events = events_of(&h[0], "alice", AccountEventKind::IdentityLinked).len();
        let expected_events = 1 + usize::from(
            h[0].accounts
                .lookup_oidc(ISS, "shared")
                .unwrap()
                .as_ref()
                .map(UserId::as_str)
                == Some("alice"),
        );
        if some != 1 || some + none != race.threads || events != expected_events {
            fail(
                OP,
                &race,
                round,
                "one account twice: one Some, the rest None, one event",
                (&same, events),
            );
        }
        // Compared exactly: `Sub` is not `sub`.
        let upper = h[0]
            .ops
            .link_oidc("alice", ISS, "Sub", EventBy::Operator, NOW);
        let lower = h[0]
            .ops
            .link_oidc("bob", ISS, "sub", EventBy::Operator, NOW);
        if !matches!(upper, Ok(Some(_))) || !matches!(lower, Ok(Some(_))) {
            fail(
                OP,
                &race,
                round,
                "`Sub` and `sub` are two identities (compared exactly)",
                (&upper, &lower),
            );
        }
    });
}

// ------------------------------------------------------------------------------------------------ 5. create_token (the bound, the name)

/// **`create_token`**. N racers for the **last place** under the bound of [`TOKENS_MAX`]: exactly one is made, the others
/// `Token(TooMany)`; N racers for **one name**: exactly one is made, the others `Token(NameTaken)`; one event per token made.
pub fn racing_token_creations_have_one_winner(world: &dyn AccountWorld, race: Race) {
    const OP: &str = "create_token (racing creations for the last place and for one name)";
    // The bound's seed is 199 operations: a round of it costs more than a round of any other race, so fewer rounds (said in the package).
    let seeded = race.with_rounds(race.rounds.min(10));
    rounds(world, &seeded, |round, h| {
        account(&h[0], "alice");
        for n in 0..TOKENS_MAX - 1 {
            let name = format!("seed-{n}");
            h[0].ops
                .create_token(
                    spec("alice", &name, &format!("seed-hash-{n}")),
                    EventBy::Operator,
                    NOW,
                )
                .unwrap_or_else(|e| panic!("set-up: token {n}: {e:?}"));
        }
        let out = race_with(&seeded, |i| {
            let name = format!("last-{i}");
            at(h, i).ops.create_token(
                spec("alice", &name, &format!("last-hash-{i}")),
                EventBy::Operator,
                NOW,
            )
        });
        let made = out.iter().filter(|r| r.is_ok()).count();
        let too_many = out
            .iter()
            .filter(|r| matches!(r, Err(AccountRefusal::Token(TokenError::TooMany))))
            .count();
        let live = h[0]
            .credentials
            .list_live_tokens(&UserId::new("alice"), NOW)
            .unwrap()
            .len();
        if made != 1 || too_many != seeded.threads - 1 || live != TOKENS_MAX {
            fail(
                OP,
                &seeded,
                round,
                "the last place: exactly one Created, the others Token(TooMany), and the account holds exactly the bound",
                (&out, live),
            );
        }
    });
    rounds(world, &race, |round, h| {
        account(&h[0], "alice");
        let out = race_with(&race, |i| {
            at(h, i).ops.create_token(
                spec("alice", "laptop", &format!("same-hash-{i}")),
                EventBy::Operator,
                NOW,
            )
        });
        let made = out.iter().filter(|r| r.is_ok()).count();
        let taken = out
            .iter()
            .filter(|r| matches!(r, Err(AccountRefusal::Token(TokenError::NameTaken))))
            .count();
        let events = events_of(&h[0], "alice", AccountEventKind::TokenCreated).len();
        let listed = h[0]
            .credentials
            .list_tokens(&UserId::new("alice"))
            .unwrap()
            .len();
        if made != 1 || taken != race.threads - 1 || events != 1 || listed != 1 {
            fail(
                OP,
                &race,
                round,
                "one name: exactly one Created, the others NameTaken, one event, one token",
                (&out, events, listed),
            );
        }
        // Different names do not collide: every racer is made, one event each.
        let many = race_with(&race, |i| {
            let name = format!("n-{i}");
            at(h, i).ops.create_token(
                spec("alice", &name, &format!("many-hash-{i}")),
                EventBy::Operator,
                NOW,
            )
        });
        let events = events_of(&h[0], "alice", AccountEventKind::TokenCreated).len();
        if many.iter().any(|r| r.is_err()) || events != 1 + race.threads {
            fail(
                OP,
                &race,
                round,
                "different names: every call Created, one event each",
                (&many, events),
            );
        }
    });
}

// ------------------------------------------------------------------------------------------------ 5b. a token from a sign-in (T3)

/// **A token made from a sign-in, against the sign-in's end** (T3; §2.5). Makers ask for a token from a sign-in (`from_session`); enders end it
/// (`end_other_sessions`, `end_session`, `disable`). **No token is made after a call that ended the sign-in returned**, whichever way it was
/// ended; every [`AccountRefusal::SessionEnded`] left **no token and no event**; every token made has its event.
pub fn a_token_is_not_made_from_a_sign_in_that_has_ended(world: &dyn AccountWorld, race: Race) {
    const OP: &str = "create_token from a sign-in (against the end of the sign-in)";
    for how in ["end_other_sessions", "end_session", "disable"] {
        rounds(world, &race, |round, h| {
            account(&h[0], "alice");
            let from = sign_in(&h[0], "alice", NOW);
            let keep = sign_in(&h[0], "alice", NOW + 1);
            let (from_hash, keep_hash) = (from.id.hash(), keep.id.hash());
            let ended = AtomicBool::new(false);
            let late_made = AtomicUsize::new(0);
            let out = race_with(&race, |i| {
                let s = at(h, i);
                if i % 2 == 0 {
                    let after_end = ended.load(Ordering::SeqCst);
                    let name = format!("t-{i}");
                    let mut spec = spec("alice", &name, &format!("hash-{i}"));
                    spec.from_session = Some(SessionCheck {
                        id_hash: &from_hash,
                        not_before: 0,
                    });
                    let r = s.ops.create_token(spec, EventBy::SelfService, NOW + 5);
                    if after_end && r.is_ok() {
                        late_made.fetch_add(1, Ordering::SeqCst);
                    }
                    Some(r)
                } else {
                    let did = match how {
                        "end_other_sessions" => s
                            .ops
                            .end_other_sessions("alice", &keep_hash, EventBy::SelfService, NOW + 5)
                            .map(|o| o.count > 0),
                        "end_session" => s
                            .ops
                            .end_session(
                                "alice",
                                &from.handle,
                                &keep_hash,
                                EventBy::SelfService,
                                NOW + 5,
                            )
                            .map(|e| e.is_some()),
                        _ => s
                            .ops
                            .disable(
                                "alice",
                                "gone".to_owned(),
                                i64::try_from(NOW).unwrap(),
                                EventBy::Operator,
                                NOW + 5,
                            )
                            .map(|e| e.is_some()),
                    };
                    // The flag is set when a call that ended it has **returned**; a call that began after that must not make a token.
                    if matches!(did, Ok(true)) || (how == "disable" && did.is_ok()) {
                        ended.store(true, Ordering::SeqCst);
                    }
                    None
                }
            });
            let made = out.iter().flatten().filter(|r| r.is_ok()).count();
            let refused = out
                .iter()
                .flatten()
                .filter(|r| matches!(r, Err(AccountRefusal::SessionEnded)))
                .count();
            let others = out
                .iter()
                .flatten()
                .filter(|r| !matches!(r, Ok(_) | Err(AccountRefusal::SessionEnded)))
                .count();
            let tokens = h[0]
                .credentials
                .list_tokens(&UserId::new("alice"))
                .unwrap()
                .len();
            let events = events_of(&h[0], "alice", AccountEventKind::TokenCreated).len();
            // And the literal reading: after the ending returned, a token from it is refused, nothing written.
            let tail = {
                let mut late = spec("alice", "late", "late-hash");
                late.from_session = Some(SessionCheck {
                    id_hash: &from_hash,
                    not_before: 0,
                });
                h[0].ops.create_token(late, EventBy::SelfService, NOW + 6)
            };
            let tokens_after = h[0]
                .credentials
                .list_tokens(&UserId::new("alice"))
                .unwrap()
                .len();
            if late_made.load(Ordering::SeqCst) != 0
                || others != 0
                || tokens != made
                || events != made
                || !matches!(tail, Err(AccountRefusal::SessionEnded))
                || tokens_after != tokens
            {
                fail(
                    OP,
                    &race,
                    round,
                    "no token made after the ending returned; every SessionEnded left no token and no event; one event per token",
                    (how, made, refused, others, tokens, events, tail),
                );
            }
        });
    }
}

// ------------------------------------------------------------------------------------------------ 6. disable against what begins

/// **`disable`** against what begins on the account: a token (`create_token`), a password write over a verified hash (`write_password` with
/// `only_over`), a sign-in (`create_for`). **Nothing begun after `disable` returned succeeds**; no sign-in is left; and of N callers disabling,
/// **one** is `Some` and the rest `None`, with one `disabled` event.
pub fn nothing_begins_on_an_account_after_it_is_disabled(world: &dyn AccountWorld, race: Race) {
    const OP: &str = "disable (against the creation of tokens, sign-ins and password writes)";
    rounds(world, &race, |round, h| {
        account_with_password(&h[0], "alice", "H0");
        sign_in(&h[0], "alice", NOW);
        let disabled = AtomicBool::new(false);
        let late = AtomicUsize::new(0);
        let out = race_with(&race, |i| {
            let s = at(h, i);
            match i % 4 {
                0 => {
                    let r = s.ops.disable(
                        "alice",
                        "gone".to_owned(),
                        i64::try_from(NOW).unwrap(),
                        EventBy::Operator,
                        NOW + 1,
                    );
                    if r.is_ok() {
                        disabled.store(true, Ordering::SeqCst);
                    }
                    format!("{r:?}")
                }
                1 => {
                    let after = disabled.load(Ordering::SeqCst);
                    let name = format!("t-{i}");
                    let r = s.ops.create_token(
                        spec("alice", &name, &format!("hash-{i}")),
                        EventBy::Operator,
                        NOW + 2,
                    );
                    if after && r.is_ok() {
                        late.fetch_add(1, Ordering::SeqCst);
                    }
                    format!("token {:?}", r.map(|_| ()))
                }
                2 => {
                    let after = disabled.load(Ordering::SeqCst);
                    let r = s.ops.write_password(
                        "alice",
                        &format!("new-{i}"),
                        1,
                        AccountEventKind::PasswordChanged,
                        EventBy::SelfService,
                        NOW + 2,
                        None,
                        Some(&pw("H0")),
                    );
                    if after && matches!(r, Ok(Some(_))) {
                        late.fetch_add(1, Ordering::SeqCst);
                    }
                    format!("password {:?}", r.map(|w| w.map(|w| w.ended)))
                }
                _ => {
                    let after = disabled.load(Ordering::SeqCst);
                    let r = s.sessions.create_for(
                        &SignInProof::Provider(ProviderProof::new(UserId::new("alice"))),
                        NOW + 2,
                        NOW + 100_000,
                    );
                    if after && matches!(r, Ok(Some(_))) {
                        late.fetch_add(1, Ordering::SeqCst);
                    }
                    format!("sign-in {:?}", r.map(|s| s.is_some()))
                }
            }
        });
        // The racers that disable: two of eight. Exactly one of them changed the account.
        let did: usize = out.iter().filter(|r| r.starts_with("Ok(Some(")).count();
        let events = events_of(&h[0], "alice", AccountEventKind::Disabled).len();
        // A sign-in made *before* the disable committed is ended by it; one after it is refused: nothing is left.
        let left = live_sessions(&h[0], "alice", NOW + 3);
        if late.load(Ordering::SeqCst) != 0 || did != 1 || events != 1 || left != 0 {
            fail(
                OP,
                &race,
                round,
                "nothing begun after disable returned; one disabler is Some and one `disabled` event; no sign-in left",
                (&out, did, events, left),
            );
        }
    });
}

// ------------------------------------------------------------------------------------------------ 7. write_password

/// **`write_password`**. N racers change a password over **the same verified hash**: exactly one is `Some(n)` (`n` the sign-ins it ended, all but the
/// one kept), the others `None`; the stored hash is the winner's; one event, the one answered. A **reset** (over nothing) racing a **change**: the reset
/// completes whatever happens, the stored hash is the reset's, and no sign-in is left.
pub fn racing_password_writes_have_one_winner(world: &dyn AccountWorld, race: Race) {
    const OP: &str =
        "write_password (racing writes over one verified hash; a reset against a change)";
    rounds(world, &race, |round, h| {
        account_with_password(&h[0], "alice", "H0");
        let keep = sign_in(&h[0], "alice", NOW);
        for n in 1..=3 {
            sign_in(&h[0], "alice", NOW + n);
        }
        let keep_hash = keep.id.hash();
        let out = race_with(&race, |i| {
            at(h, i).ops.write_password(
                "alice",
                &format!("new-{i}"),
                1,
                AccountEventKind::PasswordChanged,
                EventBy::SelfService,
                NOW + 10,
                Some(&keep_hash),
                Some(&pw("H0")),
            )
        });
        let winners: Vec<usize> = out
            .iter()
            .enumerate()
            .filter(|(_, r)| matches!(r, Ok(Some(_))))
            .map(|(i, _)| i)
            .collect();
        let stored = h[0]
            .accounts
            .get(&UserId::new("alice"))
            .unwrap()
            .and_then(|a| a.password);
        let events = events_of(&h[0], "alice", AccountEventKind::PasswordChanged);
        let left = live_sessions(&h[0], "alice", NOW + 11);
        let ok = winners.len() == 1
            && out.iter().all(|r| r.is_ok())
            && matches!(&out[winners[0]], Ok(Some(w)) if w.ended == 3 && events.len() == 1 && events[0] == w.event)
            && stored == Some(pw(&format!("new-{}", winners[0])))
            && left == 1;
        if !ok {
            fail(
                OP,
                &race,
                round,
                "over one verified hash: exactly one Some(3 ended), the others None; the stored hash is the winner's; one event, the one answered; only the kept sign-in is left",
                (&out, &stored, &events, left),
            );
        }
    });
    rounds(world, &race, |round, h| {
        account_with_password(&h[0], "alice", "H0");
        let keep = sign_in(&h[0], "alice", NOW);
        sign_in(&h[0], "alice", NOW + 1);
        let keep_hash = keep.id.hash();
        let out = race_with(&race, |i| {
            if i % 2 == 0 {
                // The reset: over nothing, ends every sign-in.
                (
                    "reset",
                    at(h, i).ops.write_password(
                        "alice",
                        "reset-hash",
                        1,
                        AccountEventKind::PasswordSet,
                        EventBy::Operator,
                        NOW + 10,
                        None,
                        None,
                    ),
                )
            } else {
                (
                    "change",
                    at(h, i).ops.write_password(
                        "alice",
                        &format!("change-{i}"),
                        1,
                        AccountEventKind::PasswordChanged,
                        EventBy::SelfService,
                        NOW + 10,
                        Some(&keep_hash),
                        Some(&pw("H0")),
                    ),
                )
            }
        });
        let stored = h[0]
            .accounts
            .get(&UserId::new("alice"))
            .unwrap()
            .and_then(|a| a.password);
        let resets_ok = out
            .iter()
            .filter(|(k, _)| *k == "reset")
            .all(|(_, r)| matches!(r, Ok(Some(_))));
        let changes_ok = out
            .iter()
            .filter(|(k, _)| *k == "change")
            .all(|(_, r)| r.is_ok());
        let left = live_sessions(&h[0], "alice", NOW + 11);
        let written = events_of(&h[0], "alice", AccountEventKind::PasswordChanged).len()
            + events_of(&h[0], "alice", AccountEventKind::PasswordSet).len()
            // the account was made with a password: its own `password_set`
            - 1;
        let some = out.iter().filter(|(_, r)| matches!(r, Ok(Some(_)))).count();
        if !resets_ok
            || !changes_ok
            || stored != Some(pw("reset-hash"))
            || left != 0
            || written != some
        {
            fail(
                OP,
                &race,
                round,
                "a reset against changes: every reset completes, the stored hash is the reset's, no sign-in is left, one event per write done",
                (&out, &stored, left, written),
            );
        }
    });
}

// ------------------------------------------------------------------------------------------------ 8. set_password_hash (the rehash)

/// **`set_password_hash`** (the rehash). N racers over the same old hash: **exactly one `true`**, the stored hash is the winner's. A rehash racing a
/// password **reset**: the stored hash is the reset's, whichever came first (a rehash never overwrites a write that came after it was read). A rehash
/// racing a **change over the same verified hash**: one of them wins, not both.
pub fn racing_rehashes_have_one_winner(world: &dyn AccountWorld, race: Race) {
    const OP: &str = "set_password_hash (racing rehashes; a rehash against a password write)";
    rounds(world, &race, |round, h| {
        account_with_password(&h[0], "alice", "H0");
        let out = race_with(&race, |i| {
            at(h, i).accounts.set_password_hash(
                &UserId::new("alice"),
                &pw("H0"),
                pw(&format!("re-{i}")),
            )
        });
        let winners: Vec<usize> = out
            .iter()
            .enumerate()
            .filter(|(_, r)| matches!(r, Ok(true)))
            .map(|(i, _)| i)
            .collect();
        let stored = h[0]
            .accounts
            .get(&UserId::new("alice"))
            .unwrap()
            .and_then(|a| a.password);
        if winners.len() != 1
            || out.iter().any(|r| r.is_err())
            || stored != Some(pw(&format!("re-{}", winners[0])))
        {
            fail(
                OP,
                &race,
                round,
                "exactly one rehash is true, none fails, and the stored hash is the winner's",
                (&out, &stored),
            );
        }
    });
    rounds(world, &race, |round, h| {
        account_with_password(&h[0], "alice", "H0");
        let out = race_with(&race, |i| {
            if i % 2 == 0 {
                (
                    "reset",
                    at(h, i)
                        .ops
                        .write_password(
                            "alice",
                            "reset-hash",
                            1,
                            AccountEventKind::PasswordSet,
                            EventBy::Operator,
                            NOW + 1,
                            None,
                            None,
                        )
                        .map(|w| w.is_some())
                        .unwrap_or(false),
                )
            } else {
                (
                    "rehash",
                    at(h, i)
                        .accounts
                        .set_password_hash(&UserId::new("alice"), &pw("H0"), pw("rehashed"))
                        .unwrap_or(false),
                )
            }
        });
        let stored = h[0]
            .accounts
            .get(&UserId::new("alice"))
            .unwrap()
            .and_then(|a| a.password);
        if stored != Some(pw("reset-hash"))
            || out.iter().filter(|(k, ok)| *k == "reset" && !*ok).count() != 0
        {
            fail(
                OP,
                &race,
                round,
                "a rehash against a reset: the reset completes and its hash is the stored one",
                (&out, &stored),
            );
        }
    });
    rounds(world, &race, |round, h| {
        account_with_password(&h[0], "alice", "H0");
        let out = race_with(&race, |i| {
            if i % 2 == 0 {
                (
                    "change",
                    at(h, i)
                        .ops
                        .write_password(
                            "alice",
                            &format!("change-{i}"),
                            1,
                            AccountEventKind::PasswordChanged,
                            EventBy::SelfService,
                            NOW + 1,
                            None,
                            Some(&pw("H0")),
                        )
                        .map(|w| w.is_some())
                        .unwrap_or(false),
                )
            } else {
                (
                    "rehash",
                    at(h, i)
                        .accounts
                        .set_password_hash(&UserId::new("alice"), &pw("H0"), pw(&format!("re-{i}")))
                        .unwrap_or(false),
                )
            }
        });
        let won = out.iter().filter(|(_, ok)| *ok).count();
        if won != 1 {
            fail(
                OP,
                &race,
                round,
                "a rehash against a change over the same hash: exactly one of all the calls wins",
                &out,
            );
        }
    });
}

// ------------------------------------------------------------------------------------------------ 9. create_for

/// **`create_for`** against a password write. A sign-in is opened from a proof of the old password; **after a write of the password returned, no
/// sign-in is opened from the old proof**; and none is left from before it.
pub fn no_sign_in_is_opened_from_a_password_that_was_written_over(
    world: &dyn AccountWorld,
    race: Race,
) {
    const OP: &str = "create_for (against a password write)";
    rounds(world, &race, |round, h| {
        account_with_password(&h[0], "alice", "H0");
        sign_in(&h[0], "alice", NOW);
        let written = AtomicBool::new(false);
        let late = AtomicUsize::new(0);
        let out = race_with(&race, |i| {
            let s = at(h, i);
            if i == 0 {
                let r = s.ops.write_password(
                    "alice",
                    "H1",
                    1,
                    AccountEventKind::PasswordSet,
                    EventBy::Operator,
                    NOW + 1,
                    None,
                    None,
                );
                if matches!(r, Ok(Some(_))) {
                    written.store(true, Ordering::SeqCst);
                }
                None
            } else {
                let after = written.load(Ordering::SeqCst);
                let proof =
                    SignInProof::Password(PasswordProof::new(UserId::new("alice"), pw("H0")));
                let r = s.sessions.create_for(&proof, NOW + 2, NOW + 100_000);
                if after && matches!(r, Ok(Some(_))) {
                    late.fetch_add(1, Ordering::SeqCst);
                }
                Some(r.map(|s| s.is_some()))
            }
        });
        // The literal reading, after the write returned.
        let tail = h[0].sessions.create_for(
            &SignInProof::Password(PasswordProof::new(UserId::new("alice"), pw("H0"))),
            NOW + 3,
            NOW + 100_000,
        );
        let left = live_sessions(&h[0], "alice", NOW + 4);
        if late.load(Ordering::SeqCst) != 0
            || !matches!(tail, Ok(None))
            || left != 0
            || out.iter().flatten().any(|r| r.is_err())
        {
            fail(
                OP,
                &race,
                round,
                "no sign-in from the old proof after the write returned; none left from before it or from during it",
                (&out, &tail, left),
            );
        }
    });
}

// ------------------------------------------------------------------------------------------------ 10. touch_token

/// **`touch_token`** (T4.1): one conditional statement. N racers touch one token **at different times that are all due** (the token was never
/// used): **exactly one writes**, the others answer `false`, and the stored time is the one the winner's call was given. Once more an hour later
/// from the stored time; and a call that is not due writes nothing.
pub fn racing_touches_have_one_winner(world: &dyn AccountWorld, race: Race) {
    const OP: &str = "touch_token (racing touches of one token)";
    rounds(world, &race, |round, h| {
        account(&h[0], "alice");
        h[0].ops
            .create_token(spec("alice", "t", "touch-hash"), EventBy::Operator, NOW)
            .unwrap();
        let hash = TokenHash("touch-hash".to_owned());
        for (base, label) in [(NOW + 10, "never used"), (NOW + 3710, "an hour later")] {
            let out = race_with(&race, |i| {
                let now = base + u64::try_from(i).unwrap();
                (now, at(h, i).credentials.touch_token(&hash, now))
            });
            let winners: Vec<u64> = out
                .iter()
                .filter(|(_, r)| matches!(r, Ok(true)))
                .map(|(t, _)| *t)
                .collect();
            let stored = h[0]
                .credentials
                .find_token(&hash)
                .unwrap()
                .and_then(|t| t.last_used_at);
            if winners.len() != 1
                || out.iter().any(|(_, r)| r.is_err())
                || stored != winners.first().copied()
            {
                fail(
                    OP,
                    &race,
                    round,
                    &format!(
                        "{label}: exactly one call writes, the stored time is the time of the call that wrote"
                    ),
                    (&out, &stored),
                );
            }
        }
        // Not due: nothing is written.
        let stored = h[0]
            .credentials
            .find_token(&hash)
            .unwrap()
            .and_then(|t| t.last_used_at);
        let again = h[0]
            .credentials
            .touch_token(&hash, stored.unwrap_or(NOW) + 10);
        let after = h[0]
            .credentials
            .find_token(&hash)
            .unwrap()
            .and_then(|t| t.last_used_at);
        if !matches!(again, Ok(false)) || after != stored {
            fail(
                OP,
                &race,
                round,
                "a call that is not due answers false and writes nothing",
                (again, stored, after),
            );
        }
    });
}

// ------------------------------------------------------------------------------------------------ 11. the reads are snapshots

/// **The reads are snapshots** (R-2). A reader of `list_accounts` racing writers that make accounts sees `total` equal to the rows it was given
/// (the limit is above the count): the count and the rows are one moment. The other reads of the trait (`sole_administrator_of`,
/// `repo_has_administrator`, `show_account`, `collisions`, `all_handles`, `recent_events`) are read in one read transaction by the engine; no single
/// writer operation changes two things one of them reads in two statements, so what they answer is asserted here as consistent with itself.
/// Always on two handles: on one handle the reader waits behind the writer and proves nothing.
pub fn the_reads_are_snapshots(world: &dyn AccountWorld, race: Race) {
    const OP: &str = "list_accounts and the reads of the account trait (as snapshots)";
    let race = Race {
        way: Way::TwoHandles,
        ..race
    };
    rounds(world, &race, |round, h| {
        account(&h[0], "seed");
        org_repository(&h[0], "r1", "acme", "r");
        grant(&h[0], "seed", "acme", "r", RepoRole::Admin);
        let torn = AtomicUsize::new(0);
        let seen = std::sync::Mutex::new(Vec::new());
        race_with(&race, |i| {
            let s = at(h, i);
            if i % 2 == 0 {
                // The writers (on the first handle): accounts, each with its events.
                for n in 0..8 {
                    let handle = format!("w{i}x{n}");
                    let _ = s.ops.create_account(
                        &handle,
                        &handle,
                        &handle_key(&handle),
                        None,
                        1,
                        EventBy::Operator,
                        NOW,
                    );
                }
            } else {
                // The readers (on the second): the list, many times.
                for _ in 0..40 {
                    match s.ops.list_accounts(10_000) {
                        Ok(list) if list.total != list.rows.len() => {
                            torn.fetch_add(1, Ordering::SeqCst);
                            seen.lock().unwrap().push((list.total, list.rows.len()));
                        }
                        Ok(_) => {}
                        Err(e) => panic!("list_accounts failed: {e:?}"),
                    }
                    let one = s.ops.show_account("seed", 100).unwrap().unwrap();
                    if one.roles_total != one.roles.len() {
                        torn.fetch_add(1, Ordering::SeqCst);
                    }
                    let sole = s.ops.sole_administrator_of("seed", 100).unwrap();
                    if sole.total != sole.repos.len() {
                        torn.fetch_add(1, Ordering::SeqCst);
                    }
                }
            }
        });
        if torn.load(Ordering::SeqCst) != 0 {
            fail(
                OP,
                &race,
                round,
                "the count and the rows of a read are one moment (total equals the rows given, below the limit)",
                seen.lock().unwrap().clone(),
            );
        }
    });
}

/// **The orders of the account reads** are written in the traits and asserted: `list_accounts` by handle, `all_handles` by handle, `recent_events`
/// newest first with a tie (events of one second) broken by the greater event id, `sessions.list` newest first, `list_tokens` newest first.
pub fn the_account_listings_come_in_their_documented_order(world: &dyn AccountWorld) {
    const OP: &str = "the account listings (their documented order)";
    let race = Race::new(Way::Threads);
    let h = &world.fresh(1);
    let s = &h[0];
    for who in ["carol", "Alice", "bob", "alice2"] {
        account(s, who);
    }
    let list = s.ops.list_accounts(100).unwrap();
    let handles: Vec<String> = list.rows.iter().map(|r| r.handle.clone()).collect();
    let mut sorted = handles.clone();
    sorted.sort();
    if handles != sorted || s.ops.all_handles().unwrap() != sorted {
        fail(
            OP,
            &race,
            0,
            "list_accounts and all_handles by handle",
            (&handles, &sorted),
        );
    }
    // Several events in one second: the newest first, a tie by the greater id (the one written later).
    s.ops
        .link_oidc(
            "bob",
            "https://idp.example",
            "s",
            EventBy::Operator,
            NOW + 5,
        )
        .unwrap();
    s.ops
        .disable("bob", "r".to_owned(), 1, EventBy::Operator, NOW + 5)
        .unwrap();
    s.ops.enable("bob", EventBy::Operator, NOW + 5).unwrap();
    let kinds: Vec<AccountEventKind> = s
        .ops
        .recent_events("bob")
        .unwrap()
        .iter()
        .map(|e| e.kind)
        .collect();
    let expected = [
        AccountEventKind::Enabled,
        AccountEventKind::Disabled,
        AccountEventKind::IdentityLinked,
        AccountEventKind::Created,
    ];
    if kinds != expected {
        fail(
            OP,
            &race,
            0,
            "recent_events newest first, a tie by the greater event id",
            &kinds,
        );
    }
    // Sessions and tokens: newest first.
    for n in 0..3 {
        sign_in(s, "bob", NOW + 10 + n);
    }
    let sessions = s.sessions.list(&UserId::new("bob"), NOW + 20).unwrap();
    // `disable` ended the sessions made before; `enable` brought none back: these are the three new ones.
    let times: Vec<u64> = sessions.iter().map(|x| x.created_at).collect();
    if times != vec![NOW + 12, NOW + 11, NOW + 10] {
        fail(OP, &race, 0, "sessions newest first", &times);
    }
    for n in 0..3 {
        s.ops
            .create_token(
                spec("bob", &format!("t{n}"), &format!("order-hash-{n}")),
                EventBy::Operator,
                NOW + 30 + n,
            )
            .unwrap();
    }
    let names: Vec<String> = s
        .credentials
        .list_tokens(&UserId::new("bob"))
        .unwrap()
        .into_iter()
        .map(|t| t.name)
        .collect();
    if names != ["t2", "t1", "t0"] {
        fail(OP, &race, 0, "tokens newest first", &names);
    }
}

// ------------------------------------------------------------------------------------------------ 12. the event an operation answers

/// **The event an operation answers is the one it wrote** (T4.5): N racers each write one event for one account (a link of an identity of their own
/// at a time of their own; a token of a name of their own); the events they are answered are **exactly the events stored**, each once, and none is
/// another racer's. (The operator prints what it was answered; "the newest event of the account" is whoever wrote last.)
pub fn the_event_an_operation_answers_is_the_one_it_wrote(world: &dyn AccountWorld, race: Race) {
    const OP: &str = "the event an operation answers (link_oidc, create_token, revoke_token)";
    rounds(world, &race, |round, h| {
        account(&h[0], "alice");
        let out = race_with(&race, |i| {
            let now = NOW + u64::try_from(i).unwrap();
            let subject = format!("subject-{i}");
            let linked = at(h, i).ops.link_oidc(
                "alice",
                "https://idp.example",
                &subject,
                EventBy::Operator,
                now,
            );
            let name = format!("token-{i}");
            let made = at(h, i).ops.create_token(
                spec("alice", &name, &format!("answer-hash-{i}")),
                EventBy::Operator,
                now,
            );
            let revoked = made.as_ref().ok().map(|m| {
                at(h, i)
                    .ops
                    .revoke_token("alice", &m.id, EventBy::Operator, now)
            });
            (linked, made, revoked)
        });
        let mut answered: Vec<String> = Vec::new();
        for (linked, made, revoked) in &out {
            if let Ok(Some(e)) = linked {
                answered.push(format!("{e:?}"));
            }
            if let Ok(m) = made {
                answered.push(format!("{:?}", m.event));
            }
            if let Some(Ok(r)) = revoked {
                answered.push(format!("{:?}", r.event));
            }
        }
        let mut stored: Vec<String> = h[0]
            .events
            .recent("alice", 1000)
            .unwrap()
            .into_iter()
            .filter(|e| e.kind != AccountEventKind::Created)
            .map(|e| format!("{e:?}"))
            .collect();
        answered.sort();
        stored.sort();
        if answered != stored {
            fail(
                OP,
                &race,
                round,
                "the events answered are exactly the events stored, each once",
                (&answered, &stored),
            );
        }
    });
}

// ------------------------------------------------------------------------------------------------ the handle rule across the tables (I-3 widened)

fn record_of(id: &str, owner: Owner, name: &str) -> RepositoryRecord {
    RepositoryRecord {
        repo_id: RepoId::new(id),
        owner,
        name: name.to_owned(),
        visibility: Visibility::Private,
        created_at: 10,
        prikk_format_version: None,
        proposals: ProposalPolicy::default(),
        path: std::path::PathBuf::from(format!("/repos/{id}/.prikk")),
    }
}

/// **The rule (RFC 016 Amendment 3, I-3 widened): no two of the four tables hold the same key for different principals; a principal is `(kind,
/// spelling)`** (an account is `('user', its handle)`; a repository's owner is `(its kind, its spelling)`). Both directions, on whatever engine the
/// world is:
///
/// * an **organization's** name (here an owner of a repository: the one write of that table the traits reach) takes the handle: an account of the
///   same key, in any case, is [`AccountRefusal::HandleTaken`];
/// * an **account's** handle takes the name: an owner of another kind or of another spelling, with the same key, is
///   [`Reservation::NameTaken`] (the answer a taken name already has);
/// * **the same principal under the same spelling is not a collision**: the owner `carol` of two repositories beside the account `carol`; the
///   organization `Acme` of two.
/// * **a repository owner `('user', X)` is the account `X`** (with a legacy case-sibling the account keeps its own repositories: that case needs a file
///   made before this rule, so it is held by the SQLite engine's own tests); beside only the account `alice`, the owner `User(Alice)` is another principal.
pub fn a_handle_is_held_by_one_principal_across_the_tables(world: &dyn AccountWorld) {
    let h = world.fresh(1);
    let s = &h[0];
    let reserve = |id: &str, owner: Owner, name: &str| {
        s.base
            .repositories
            .reserve(record_of(id, owner, name), None)
            .unwrap_or_else(|e| panic!("reserve {id}: {e:?}"))
    };
    // an organization holds `acme`: the account is refused, in any case
    assert!(matches!(
        reserve("r1", Owner::Org("Acme".to_owned()), "one"),
        Reservation::Reserved
    ));
    for handle in ["acme", "Acme", "ACME"] {
        let made = s.ops.create_account(
            handle,
            handle,
            &handle_key(handle),
            None,
            1,
            EventBy::Operator,
            NOW,
        );
        assert!(
            matches!(made, Err(AccountRefusal::HandleTaken)),
            "an account `{handle}` beside the organization `Acme`: {made:?}"
        );
    }
    // the same organization under the same spelling is one principal: a second repository is placed
    assert!(matches!(
        reserve("r2", Owner::Org("Acme".to_owned()), "two"),
        Reservation::Reserved
    ));
    // another spelling of it is another principal with the same key
    assert!(matches!(
        reserve("r3", Owner::Org("ACME".to_owned()), "three"),
        Reservation::NameTaken
    ));
    // an account holds `alice`: an organization of that key, in any case, and a user-owner of another spelling are refused
    account(s, "alice");
    for (id, owner) in [
        ("r4", Owner::Org("alice".to_owned())),
        ("r5", Owner::Org("Alice".to_owned())),
        ("r6", Owner::User("Alice".to_owned())),
    ] {
        assert!(
            matches!(reserve(id, owner.clone(), "x"), Reservation::NameTaken),
            "{owner:?} beside the account `alice`"
        );
    }
    // the account itself is the same principal as the owner of its own repositories (same kind, same spelling): not a collision
    for (id, name) in [("r7", "one"), ("r8", "two")] {
        assert!(matches!(
            reserve(id, Owner::User("alice".to_owned()), name),
            Reservation::Reserved
        ));
    }
    // and an account whose handle is a user-owner's with the same spelling can still be refused only as a handle taken by an account
    let again = s.ops.create_account(
        "Alice",
        "Alice",
        &handle_key("Alice"),
        None,
        1,
        EventBy::Operator,
        NOW,
    );
    assert!(
        matches!(again, Err(AccountRefusal::HandleTaken)),
        "{again:?}"
    );
    // nothing was left half done
    assert_eq!(s.ops.all_handles().unwrap(), vec!["alice".to_owned()]);
}

// ------------------------------------------------------------------------------------------------ the suite

/// The whole account half, one way. (The engine's tests run each race on its own, as the base suite is run; this is for an engine that wants it
/// in one call.) The races that make hundreds of operations a round have fewer rounds, as each says.
pub fn run_all(world: &dyn AccountWorld, way: Way) {
    let race = Race::new(way);
    racing_creations_of_one_handle_have_one_winner(world, race);
    racing_revocations_leave_an_administrator(world, race);
    racing_grants_write_one_event_per_change(world, race);
    racing_links_of_one_identity_have_one_winner(world, race);
    racing_token_creations_have_one_winner(world, race);
    a_token_is_not_made_from_a_sign_in_that_has_ended(world, race);
    nothing_begins_on_an_account_after_it_is_disabled(world, race);
    racing_password_writes_have_one_winner(world, race);
    racing_rehashes_have_one_winner(world, race);
    no_sign_in_is_opened_from_a_password_that_was_written_over(world, race);
    racing_touches_have_one_winner(world, race);
    the_reads_are_snapshots(world, race);
    the_event_an_operation_answers_is_the_one_it_wrote(world, race);
    the_account_listings_come_in_their_documented_order(world);
    a_handle_is_held_by_one_principal_across_the_tables(world);
}
