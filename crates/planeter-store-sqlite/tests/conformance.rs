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

impl World for Engine {
    fn fresh(&self, connections: usize) -> Vec<SuiteStores> {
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
            .map(|_| {
                let s = Stores::open(&path).expect("open a handle on the fresh database");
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
    fn create(&self, r: RepositoryRecord) -> Result<()> {
        self.inner.create(r)
    }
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
        self.0
            .fresh(connections)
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
        self.0
            .fresh(connections)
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
