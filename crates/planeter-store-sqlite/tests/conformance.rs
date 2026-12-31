//! **The conformance suite over the SQLite engine** (RFC 016 D-4; Amendment 1 §6; D2a): what the stores must do when callers race, run two ways:
//! **threads on one handle** (what the server does) and **two handles on one file** (what an operator command beside the server does, and what a
//! second connection will do). The suite itself is `planeter_store::conformance` (it names no engine); this file is the engine's world: a fresh
//! database file, and one or two handles on it.
//!
//! **The proof that the suite can fail**: `a_planted_race_turns_the_suite_red` runs it on a decorator that makes `leave_open` two calls with a
//! yield between them, and asserts that it fails and names the postcondition; `a_second_planted_race_over_reserve_turns_the_suite_red` does the
//! same for `reserve` made of a count, a yield and an insert (D2b).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use planeter_auth::conformance::{self as account_suite, AccountStores, AccountWorld};
use planeter_store::conformance::{self, Race, Stores as SuiteStores, Way, World};
use planeter_store::store::Result;
use planeter_store::{
    ChangeRecord, ChangeState, ChangeStore, FailPoint, IntentRecord, KeyEvent, LeaveOutcome,
    NewRevision, Owner, RecordOutcome, RepoFlags, RepoId, RepositoryRecord, RepositoryStore,
    Reservation, RevisionRecord, RevisionTarget, Usage,
};
use planeter_store_sqlite::Stores;

/// The engine's world: each `fresh` is a new database file under the test directory, and `connections` handles on it. Directories older than the
/// last two are removed as it goes (the suite makes hundreds).
struct Engine {
    base: PathBuf,
    made: AtomicUsize,
    live: Mutex<Vec<PathBuf>>,
    template: Mutex<bool>,
}

impl Engine {
    fn new(name: &str) -> Engine {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("conformance-{name}"));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        Engine {
            base,
            made: AtomicUsize::new(0),
            live: Mutex::new(Vec::new()),
            template: Mutex::new(false),
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

impl Engine {
    /// A fresh database file (a copy of the template) and `connections` handles on it: the engine's own stores, which the suites take what they
    /// need of (the base suite its repository-side stores, the account suite those and the account ones).
    fn fresh_handles(&self, connections: usize) -> Vec<Stores> {
        let n = self.made.fetch_add(1, Ordering::SeqCst);
        let dir = self.base.join(format!("w{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        {
            let mut live = self.live.lock().unwrap();
            live.push(dir.clone());
            if live.len() > 2 {
                let old = live.remove(0);
                let _ = std::fs::remove_dir_all(old);
            }
        }
        let path = dir.join("planeter.db");
        // The schema is made once per world and copied: opening a database from nothing costs more than a round of racing.
        let template = self.base.join("template.db");
        {
            let mut once = self.template.lock().unwrap();
            if !*once {
                drop(Stores::open(&template).expect("make the template database"));
                *once = true;
            }
        }
        std::fs::copy(&template, &path).expect("copy the template database");
        (0..connections)
            .map(|_| Stores::open(&path).expect("open a handle on the fresh database"))
            .collect()
    }
}

fn suite_stores(s: &Stores) -> SuiteStores {
    SuiteStores {
        changes: s.changes.clone(),
        reviews: s.reviews.clone(),
        deliveries: s.deliveries.clone(),
        repositories: s.repositories.clone(),
        memberships: s.memberships.clone(),
        revisions: s.revisions.clone(),
        key_events: s.key_events.clone(),
        stages: s.stages.clone(),
        recoveries: s.recoveries.clone(),
    }
}

impl World for Engine {
    fn fresh(&self, connections: usize) -> Vec<SuiteStores> {
        self.fresh_handles(connections)
            .iter()
            .map(suite_stores)
            .collect()
    }
}

/// The account half's world: the same database copies, with the account stores of each handle.
impl AccountWorld for Engine {
    fn fresh(&self, connections: usize) -> Vec<AccountStores> {
        self.fresh_handles(connections)
            .iter()
            .map(|s| AccountStores {
                base: suite_stores(s),
                ops: s.account_ops.clone(),
                accounts: s.accounts.clone(),
                sessions: s.sessions.clone(),
                credentials: s.credentials.clone(),
                events: s.account_events.clone(),
            })
            .collect()
    }
}

macro_rules! races {
    ($($name:ident),* $(,)?) => {
        mod threads_on_one_handle {
            use super::*;
            $( #[test] fn $name() { conformance::$name(&Engine::new(concat!("t-", stringify!($name))), Race::new(Way::Threads)); } )*
        }
        mod two_handles_on_one_file {
            use super::*;
            $( #[test] fn $name() { conformance::$name(&Engine::new(concat!("h-", stringify!($name))), Race::new(Way::TwoHandles)); } )*
        }
    };
}

races!(
    i1_one_delivery_in_flight_per_repository,
    i2_one_open_intent_per_artifact,
    one_artifact_is_one_revision,
    i4_revisions_are_numbered_once_each,
    leave_open_is_won_by_exactly_one,
    a_push_and_a_close_that_expects_no_revision_have_one_winner,
    racers_for_one_artifact_share_one_intent,
    pushes_to_one_proposal_are_all_recorded_and_numbered_once,
    an_intent_is_abandoned_once_and_a_record_races_it_safely,
    a_decision_is_never_recorded_after_the_close,
    racing_moderators_make_one_log_entry,
    creations_of_one_name_have_one_winner,
    creations_for_the_owners_last_place_have_one_winner,
    mark_ready_is_once_and_brings_one_set_of_key_events,
    a_repository_seen_ready_is_seen_with_its_key_events,
    racing_grants_leave_the_greatest_role,
    racing_bumps_are_told_different_values,
    racing_fills_of_one_repository_have_one_winner,
    racing_puts_for_a_principals_last_place_have_one_winner,
    racing_puts_for_the_last_of_the_budget_have_one_winner,
    racing_claims_of_one_stage_have_one_winner,
    a_claim_and_a_sweep_at_the_edge_of_the_expiry_have_one_winner,
    racing_advances_of_one_delivery_have_one_winner,
    racing_starts_for_a_principals_last_place_have_one_winner,
);

/// These two always race on two handles (one handle would serialise the reader behind the writer), so they are run once.
#[test]
fn usage_is_one_snapshot() {
    conformance::usage_is_one_snapshot(&Engine::new("usage"), Race::new(Way::TwoHandles));
}

#[test]
fn listings_come_in_their_documented_order() {
    conformance::listings_come_in_their_documented_order(&Engine::new("orders"));
}

#[test]
fn a_recovery_run_is_read_as_one_snapshot() {
    conformance::a_recovery_run_is_read_as_one_snapshot(
        &Engine::new("recovery-snapshot"),
        Race::new(Way::TwoHandles),
    );
}

#[test]
fn decisions_on_answers_each_pair_once_in_order() {
    conformance::decisions_on_answers_each_pair_once_in_order(
        &Engine::new("decisions-on-order"),
        Race::new(Way::Threads),
    );
}

#[test]
fn decisions_on_is_one_snapshot() {
    conformance::decisions_on_is_one_snapshot(
        &Engine::new("decisions-on-snapshot"),
        Race::new(Way::TwoHandles),
    );
}

// ------------------------------------------------------------------------------------------------ the planted race

/// `leave_open` made of **two calls with a yield between them** (RFC 016 Amendment 1 §6): it reads the proposal, gives the other racer the chance to
/// do the same, then acts on what it read and says it succeeded. A correct engine has no such window; this is the decorator that has one.
struct TwoCalls {
    inner: Arc<dyn ChangeStore>,
}

impl ChangeStore for TwoCalls {
    fn create_change(&self, c: &ChangeRecord) -> Result<()> {
        self.inner.create_change(c)
    }
    fn get_change(&self, id: &str) -> Result<Option<ChangeRecord>> {
        self.inner.get_change(id)
    }
    fn list_changes(&self, repo: &RepoId, state: Option<ChangeState>) -> Result<Vec<ChangeRecord>> {
        self.inner.list_changes(repo, state)
    }
    fn leave_open(
        &self,
        id: &str,
        to: ChangeState,
        reason: Option<&str>,
        now: u64,
        retain_until: Option<u64>,
        expect_revisions: Option<u32>,
    ) -> Result<LeaveOutcome> {
        // The planted race: a read, a yield, then the act (whatever the other racer did in between) reported as done.
        match self.inner.get_change(id)? {
            None => Ok(LeaveOutcome::NotFound),
            Some(c) if c.state != ChangeState::Open => Ok(LeaveOutcome::NotOpen(c.state)),
            Some(_) => {
                std::thread::yield_now();
                std::thread::sleep(Duration::from_micros(500));
                self.inner
                    .leave_open(id, to, reason, now, retain_until, expect_revisions)?;
                Ok(LeaveOutcome::Left)
            }
        }
    }
    fn count_changes(&self, repo: &RepoId, state: Option<ChangeState>) -> Result<u64> {
        self.inner.count_changes(repo, state)
    }
    fn revisions_of(&self, id: &str) -> Result<Vec<RevisionRecord>> {
        self.inner.revisions_of(id)
    }
    fn expired_revisions(
        &self,
        now: u64,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<RevisionRecord>> {
        self.inner.expired_revisions(now, after, limit)
    }
    fn artifact_needed(&self, digest: &str, now: u64) -> Result<bool> {
        self.inner.artifact_needed(digest, now)
    }
    fn revision_by_digest(&self, repo: &RepoId, digest: &str) -> Result<Option<RevisionRecord>> {
        self.inner.revision_by_digest(repo, digest)
    }
    #[allow(clippy::too_many_arguments)]
    fn open_or_resume_intent(
        &self,
        intent_id: &str,
        repo: &RepoId,
        digest: &str,
        artifact_bytes: u64,
        pending_before: &[String],
        principal: &str,
        now: u64,
    ) -> Result<IntentRecord> {
        self.inner.open_or_resume_intent(
            intent_id,
            repo,
            digest,
            artifact_bytes,
            pending_before,
            principal,
            now,
        )
    }
    fn get_intent(&self, id: &str) -> Result<Option<IntentRecord>> {
        self.inner.get_intent(id)
    }
    fn open_intents(&self, repo: &RepoId) -> Result<Vec<IntentRecord>> {
        self.inner.open_intents(repo)
    }
    fn abandon_intent(&self, id: &str, now: u64) -> Result<bool> {
        self.inner.abandon_intent(id, now)
    }
    fn record_revision(
        &self,
        intent_id: &str,
        target: RevisionTarget<'_>,
        revision: &NewRevision,
        now: u64,
    ) -> Result<RecordOutcome> {
        self.inner.record_revision(intent_id, target, revision, now)
    }
    fn repo_flags(&self, repo: &RepoId) -> Result<RepoFlags> {
        self.inner.repo_flags(repo)
    }
    fn set_needs_recovery(&self, repo: &RepoId, reason: &str, now: u64) -> Result<()> {
        self.inner.set_needs_recovery(repo, reason, now)
    }
    fn clear_needs_recovery(&self, repo: &RepoId) -> Result<()> {
        self.inner.clear_needs_recovery(repo)
    }
    fn flagged_repos(&self) -> Result<Vec<RepoId>> {
        self.inner.flagged_repos()
    }
    fn usage(&self, repo: &RepoId, principal: &str, now: u64) -> Result<Usage> {
        self.inner.usage(repo, principal, now)
    }
    fn inject_failure(&self, point: FailPoint, on: bool) {
        self.inner.inject_failure(point, on);
    }
}

/// `reserve` made of **a count, a yield and an insert** (D2b, T5): it counts what the owner holds, refuses if the limit is reached, gives the other
/// racers the chance to do the same, then inserts with no limit. A correct engine counts and inserts in one step; this is the decorator that does not.
struct CountThenReserve {
    inner: Arc<dyn RepositoryStore>,
}

impl RepositoryStore for CountThenReserve {
    fn get(&self, id: &RepoId) -> Result<Option<RepositoryRecord>> {
        self.inner.get(id)
    }
    fn resolve(&self, owner: &Owner, name: &str) -> Result<Option<RepoId>> {
        self.inner.resolve(owner, name)
    }
    fn delete(&self, id: &RepoId) -> Result<()> {
        self.inner.delete(id)
    }
    fn reserve(&self, record: RepositoryRecord, owner_limit: Option<u64>) -> Result<Reservation> {
        if let Some(limit) = owner_limit {
            let owned = self.inner.count_owned(&record.owner)?;
            if owned >= limit {
                return Ok(Reservation::OwnerAtLimit { owned });
            }
            std::thread::yield_now();
            std::thread::sleep(Duration::from_micros(500));
        }
        self.inner.reserve(record, None)
    }
    fn mark_ready(&self, id: &RepoId, events: &[KeyEvent]) -> Result<()> {
        self.inner.mark_ready(id, events)
    }
    fn creating(&self) -> Result<Vec<RepositoryRecord>> {
        self.inner.creating()
    }
    fn known_ids(&self) -> Result<Vec<RepoId>> {
        self.inner.known_ids()
    }
    fn count_owned(&self, owner: &Owner) -> Result<u64> {
        self.inner.count_owned(owner)
    }
}

/// The world of the engine, with the planted race in every handle.
struct Planted(Engine);

impl World for Planted {
    fn fresh(&self, connections: usize) -> Vec<SuiteStores> {
        World::fresh(&self.0, connections)
            .into_iter()
            .map(|s| SuiteStores {
                changes: Arc::new(TwoCalls { inner: s.changes }),
                ..s
            })
            .collect()
    }
}

/// The world of the engine with the second planted race (`reserve` as a count, a yield and an insert) in every handle.
struct PlantedReserve(Engine);

impl World for PlantedReserve {
    fn fresh(&self, connections: usize) -> Vec<SuiteStores> {
        World::fresh(&self.0, connections)
            .into_iter()
            .map(|s| SuiteStores {
                repositories: Arc::new(CountThenReserve {
                    inner: s.repositories,
                }),
                ..s
            })
            .collect()
    }
}

/// What the failure of the suite said, as text.
fn failure_of(run: impl FnOnce() + std::panic::UnwindSafe) -> Option<String> {
    std::panic::catch_unwind(run).err().map(|payload| {
        payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
            .unwrap_or_else(|| "(a panic with no text)".to_owned())
    })
}

#[test]
fn a_planted_race_turns_the_suite_red() {
    for way in [Way::Threads, Way::TwoHandles] {
        let world = Planted(Engine::new(&format!(
            "planted-{}",
            way.name().replace(' ', "-")
        )));
        let message = failure_of(std::panic::AssertUnwindSafe(|| {
            conformance::leave_open_is_won_by_exactly_one(&world, Race::new(way));
        }))
        .unwrap_or_else(|| panic!("the suite did not fail on a planted race ({})", way.name()));
        // The failing message is kept (the run's log): it names the operation, the way, the round and the postcondition.
        eprintln!("PLANTED RACE, {}: {message}", way.name());
        assert!(
            message.contains("leave_open") && message.contains("exactly one Left"),
            "{message}"
        );
        assert!(message.contains(way.name()), "{message}");
    }
    // The same suite on the real engine passes (the control: the decorator is what failed).
    conformance::leave_open_is_won_by_exactly_one(
        &Engine::new("planted-control"),
        Race::new(Way::TwoHandles).with_rounds(10),
    );
}

#[test]
fn a_second_planted_race_over_reserve_turns_the_suite_red() {
    for way in [Way::Threads, Way::TwoHandles] {
        let world = PlantedReserve(Engine::new(&format!(
            "planted-reserve-{}",
            way.name().replace(' ', "-")
        )));
        let message = failure_of(std::panic::AssertUnwindSafe(|| {
            conformance::creations_for_the_owners_last_place_have_one_winner(
                &world,
                Race::new(way),
            );
        }))
        .unwrap_or_else(|| panic!("the suite did not fail on a planted race ({})", way.name()));
        eprintln!("PLANTED RACE (reserve), {}: {message}", way.name());
        assert!(
            message.contains("reserve") && message.contains(way.name()),
            "{message}"
        );
    }
    // The control: the same race on the real engine passes.
    conformance::creations_for_the_owners_last_place_have_one_winner(
        &Engine::new("planted-reserve-control"),
        Race::new(Way::TwoHandles).with_rounds(10),
    );
}

// ------------------------------------------------------------------------------------------------ the accounts' races (D2c)

/// The races of the account half (`planeter_auth::conformance`), each both ways, over the same database copies.
macro_rules! account_races {
    ($($name:ident),* $(,)?) => {
        mod accounts_threads_on_one_handle {
            use super::*;
            $( #[test] fn $name() { account_suite::$name(&Engine::new(concat!("at-", stringify!($name))), Race::new(Way::Threads)); } )*
        }
        mod accounts_two_handles_on_one_file {
            use super::*;
            $( #[test] fn $name() { account_suite::$name(&Engine::new(concat!("ah-", stringify!($name))), Race::new(Way::TwoHandles)); } )*
        }
    };
}

account_races!(
    racing_creations_of_one_handle_have_one_winner,
    racing_revocations_leave_an_administrator,
    racing_grants_write_one_event_per_change,
    racing_links_of_one_identity_have_one_winner,
    racing_token_creations_have_one_winner,
    a_token_is_not_made_from_a_sign_in_that_has_ended,
    nothing_begins_on_an_account_after_it_is_disabled,
    racing_password_writes_have_one_winner,
    racing_rehashes_have_one_winner,
    no_sign_in_is_opened_from_a_password_that_was_written_over,
    racing_touches_have_one_winner,
    the_event_an_operation_answers_is_the_one_it_wrote,
);

/// The snapshot race is always on two handles (on one the reader waits behind the writer); the orders are asserted once.
#[test]
fn the_reads_are_snapshots() {
    account_suite::the_reads_are_snapshots(
        &Engine::new("accounts-snapshots"),
        Race::new(Way::TwoHandles),
    );
}

/// The rule across the tables (I-3 widened), both directions, on the one engine of this repository.
#[test]
fn a_handle_is_held_by_one_principal_across_the_tables() {
    account_suite::a_handle_is_held_by_one_principal_across_the_tables(&Engine::new(
        "accounts-one-principal",
    ));
}

#[test]
fn the_account_listings_come_in_their_documented_order() {
    account_suite::the_account_listings_come_in_their_documented_order(&Engine::new(
        "accounts-orders",
    ));
}

// ------------------------------------------------------------------------------------------------ the third planted race, and the shim of today's operator

use planeter_auth::AccountEventKind;
use planeter_auth::{
    AccountDetail, AccountEvent, AccountEventStore, AccountList, AccountOps, AccountRefusal,
    EventBy, Granted, MadeToken, OthersEnded, PasswordHash, PasswordWritten, RepoRole, Revoked,
    RevokedToken, SoleAdministrator, TokenSpec,
};

/// What the decorator over the account operations does instead of the real thing.
#[derive(Clone, Copy)]
enum Planted3 {
    /// `revoke_role` made of **a read, a yield and a delete**: it asks whether the account is the sole administrator, gives the other racer the chance
    /// to ask the same, then deletes with no check of its own (the planted race of D2c).
    ReadThenRevoke,
    /// What the operator did before D2c: the operation answers **the newest event of the account, read afterwards** (not the event it wrote). The
    /// control of race 12: the suite must see the answer is another racer's.
    NewestEvent,
}

struct PlantedOps {
    inner: Arc<dyn AccountOps>,
    events: Arc<dyn AccountEventStore>,
    how: Planted3,
}

impl PlantedOps {
    /// The event as the old operator read it: the newest of the account, after a short wait (the other racers write theirs).
    fn newest(&self, handle: &str, wrote: AccountEvent) -> AccountEvent {
        if matches!(self.how, Planted3::NewestEvent) {
            std::thread::yield_now();
            std::thread::sleep(Duration::from_micros(300));
            if let Ok(mut recent) = self.events.recent(handle, 1)
                && let Some(e) = recent.pop()
            {
                return e;
            }
        }
        wrote
    }
}

impl AccountOps for PlantedOps {
    fn create_account(
        &self,
        handle: &str,
        name: &str,
        key: &str,
        hash: Option<String>,
        at: i64,
        by: EventBy,
        now: u64,
    ) -> std::result::Result<Vec<AccountEvent>, AccountRefusal> {
        self.inner
            .create_account(handle, name, key, hash, at, by, now)
    }
    fn write_password(
        &self,
        handle: &str,
        hash: &str,
        at: i64,
        kind: AccountEventKind,
        by: EventBy,
        now: u64,
        keep: Option<&str>,
        only_over: Option<&PasswordHash>,
    ) -> std::result::Result<Option<PasswordWritten>, AccountRefusal> {
        self.inner
            .write_password(handle, hash, at, kind, by, now, keep, only_over)
    }
    fn end_session(
        &self,
        handle: &str,
        session_handle: &str,
        keep: &str,
        by: EventBy,
        now: u64,
    ) -> std::result::Result<Option<AccountEvent>, AccountRefusal> {
        self.inner
            .end_session(handle, session_handle, keep, by, now)
    }
    fn end_other_sessions(
        &self,
        handle: &str,
        keep: &str,
        by: EventBy,
        now: u64,
    ) -> std::result::Result<OthersEnded, AccountRefusal> {
        self.inner.end_other_sessions(handle, keep, by, now)
    }
    fn link_oidc(
        &self,
        handle: &str,
        issuer: &str,
        subject: &str,
        by: EventBy,
        now: u64,
    ) -> std::result::Result<Option<AccountEvent>, AccountRefusal> {
        let wrote = self.inner.link_oidc(handle, issuer, subject, by, now)?;
        Ok(wrote.map(|e| self.newest(handle, e)))
    }
    fn unlink_oidc(
        &self,
        handle: &str,
        issuer: &str,
        subject: &str,
        by: EventBy,
        now: u64,
    ) -> std::result::Result<AccountEvent, AccountRefusal> {
        self.inner.unlink_oidc(handle, issuer, subject, by, now)
    }
    fn disable(
        &self,
        handle: &str,
        reason: String,
        at: i64,
        by: EventBy,
        now: u64,
    ) -> std::result::Result<Option<AccountEvent>, AccountRefusal> {
        self.inner.disable(handle, reason, at, by, now)
    }
    fn enable(
        &self,
        handle: &str,
        by: EventBy,
        now: u64,
    ) -> std::result::Result<Option<AccountEvent>, AccountRefusal> {
        self.inner.enable(handle, by, now)
    }
    fn grant_role(
        &self,
        handle: &str,
        owner: &str,
        name: &str,
        role: RepoRole,
        by: EventBy,
        now: u64,
    ) -> std::result::Result<Granted, AccountRefusal> {
        self.inner.grant_role(handle, owner, name, role, by, now)
    }
    fn revoke_role(
        &self,
        handle: &str,
        owner: &str,
        name: &str,
        allow_no_admin: bool,
        by: EventBy,
        now: u64,
    ) -> std::result::Result<Revoked, AccountRefusal> {
        if matches!(self.how, Planted3::ReadThenRevoke) && !allow_no_admin {
            // The planted race: a read of who administers, a yield, then the delete with no check of its own.
            let sole = self.inner.sole_administrator_of(handle, 20)?;
            if sole.repos.contains(&format!("{owner}/{name}")) {
                return Err(AccountRefusal::LastAdministrator);
            }
            std::thread::yield_now();
            std::thread::sleep(Duration::from_micros(500));
            return self.inner.revoke_role(handle, owner, name, true, by, now);
        }
        self.inner
            .revoke_role(handle, owner, name, allow_no_admin, by, now)
    }
    fn create_token(
        &self,
        spec: TokenSpec<'_>,
        by: EventBy,
        now: u64,
    ) -> std::result::Result<MadeToken, AccountRefusal> {
        let handle = spec.handle.to_owned();
        let mut made = self.inner.create_token(spec, by, now)?;
        made.event = self.newest(&handle, made.event);
        Ok(made)
    }
    fn revoke_token(
        &self,
        handle: &str,
        id: &str,
        by: EventBy,
        now: u64,
    ) -> std::result::Result<RevokedToken, AccountRefusal> {
        let mut revoked = self.inner.revoke_token(handle, id, by, now)?;
        revoked.event = self.newest(handle, revoked.event);
        Ok(revoked)
    }
    fn sole_administrator_of(
        &self,
        handle: &str,
        limit: usize,
    ) -> std::result::Result<SoleAdministrator, AccountRefusal> {
        self.inner.sole_administrator_of(handle, limit)
    }
    fn repo_has_administrator(
        &self,
        owner: &str,
        name: &str,
    ) -> std::result::Result<Option<bool>, AccountRefusal> {
        self.inner.repo_has_administrator(owner, name)
    }
    fn list_accounts(&self, limit: usize) -> std::result::Result<AccountList, AccountRefusal> {
        self.inner.list_accounts(limit)
    }
    fn collisions(&self) -> std::result::Result<Vec<(String, Vec<String>)>, AccountRefusal> {
        self.inner.collisions()
    }
    fn key_collisions(&self) -> std::result::Result<Vec<(String, Vec<String>)>, AccountRefusal> {
        self.inner.key_collisions()
    }
    fn all_handles(&self) -> std::result::Result<Vec<String>, AccountRefusal> {
        self.inner.all_handles()
    }
    fn show_account(
        &self,
        handle: &str,
        roles_limit: usize,
    ) -> std::result::Result<Option<AccountDetail>, AccountRefusal> {
        self.inner.show_account(handle, roles_limit)
    }
    fn recent_events(
        &self,
        handle: &str,
    ) -> std::result::Result<Vec<AccountEvent>, AccountRefusal> {
        self.inner.recent_events(handle)
    }
}

/// The world of the engine with the decorator in every handle.
struct PlantedAccounts(Engine, Planted3);

impl AccountWorld for PlantedAccounts {
    fn fresh(&self, connections: usize) -> Vec<AccountStores> {
        AccountWorld::fresh(&self.0, connections)
            .into_iter()
            .map(|s| AccountStores {
                ops: Arc::new(PlantedOps {
                    inner: s.ops.clone(),
                    events: s.events.clone(),
                    how: self.1,
                }),
                ..s
            })
            .collect()
    }
}

#[test]
fn a_third_planted_race_over_revoke_role_turns_the_suite_red() {
    for way in [Way::Threads, Way::TwoHandles] {
        let world = PlantedAccounts(
            Engine::new(&format!("planted-revoke-{}", way.name().replace(' ', "-"))),
            Planted3::ReadThenRevoke,
        );
        let message = failure_of(std::panic::AssertUnwindSafe(|| {
            account_suite::racing_revocations_leave_an_administrator(&world, Race::new(way));
        }))
        .unwrap_or_else(|| panic!("the suite did not fail on a planted race ({})", way.name()));
        eprintln!("PLANTED RACE (revoke_role), {}: {message}", way.name());
        assert!(
            message.contains("revoke_role")
                && message.contains("at most one revoked")
                && message.contains(way.name()),
            "{message}"
        );
    }
    // The control: the same race on the real engine passes.
    account_suite::racing_revocations_leave_an_administrator(
        &Engine::new("planted-revoke-control"),
        Race::new(Way::TwoHandles).with_rounds(10),
    );
}

/// The shim of the operator before D2c ("the newest event of the account", read afterwards): the suite turns red on it, on both ways. This is the
/// red of race 12 (the operations answered no event before this step, so there is no old code to run; the decorator is the old logic).
#[test]
fn the_operator_that_prints_the_newest_event_turns_race_12_red() {
    for way in [Way::Threads, Way::TwoHandles] {
        let world = PlantedAccounts(
            Engine::new(&format!("planted-newest-{}", way.name().replace(' ', "-"))),
            Planted3::NewestEvent,
        );
        let message = failure_of(std::panic::AssertUnwindSafe(|| {
            account_suite::the_event_an_operation_answers_is_the_one_it_wrote(
                &world,
                Race::new(way),
            );
        }))
        .unwrap_or_else(|| {
            panic!(
                "the suite did not fail on the old operator's logic ({})",
                way.name()
            )
        });
        eprintln!("OLD OPERATOR (newest event), {}: {message}", way.name());
        assert!(
            message.contains("exactly the events stored") && message.contains(way.name()),
            "{message}"
        );
    }
    account_suite::the_event_an_operation_answers_is_the_one_it_wrote(
        &Engine::new("planted-newest-control"),
        Race::new(Way::TwoHandles).with_rounds(10),
    );
}
