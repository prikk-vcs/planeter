//! **The conformance suite** (RFC 016 D-4; Amendment 1 §6): what any engine behind these traits must do **when callers race**, written once and
//! run by the engine's own tests. It names no engine: an engine supplies a [`World`], a closure that returns the stores of a fresh database,
//! and runs the functions of this module over it. Behind the `conformance` feature, so that no production build carries it.
//!
//! **How a race is made.** `threads` racers (8 to begin with) are released together on a barrier and each calls the operation under test; this
//! is repeated for `rounds` rounds (50 to begin with), **each round on fresh data**; a round passes only if the contract's postcondition holds,
//! and the first round that fails fails the run with a message that names the operation, the way, the round and the postcondition. The racing is
//! **finite and capped** (D-189): nothing here loops until it sees a failure, and it does not rely on parallel speed-up (racers interleave on the
//! database's lock and on `yield_now` on one core).
//!
//! **Two ways to race, both required.** [`Way::Threads`]: all racers share **one handle**, which is what the server does (one connection behind
//! one lock; that serialises everything and so proves little). [`Way::TwoHandles`]: the racers are spread over **two handles on one file**, which
//! is what an operator command beside the server does and what a second connection will do: the one that tests atomicity across connections.
//!
//! **A suite that cannot fail is not a suite.** The engine's tests plant a race (an operation made of two calls with a yield between them) in a
//! decorator and assert that the suite turns red on it, naming the postcondition.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};

use crate::change::{
    ChangeRecord, ChangeState, ChangeStore, ClaimOutcome, IntentState, LeaveOutcome, NewRevision,
    RecordOutcome, RevisionTarget,
};
use crate::delivery::{
    Advance, DeliveryRecord, DeliveryState, DeliveryStore, DeliveryUpdate, Start,
};
use crate::key_events::{KeyEvent, KeyEventStore, KeySource};
use crate::membership::{MembershipStore, Role, UserId};
use crate::model::{Owner, ProposalPolicy, RepoId, RepositoryRecord, Visibility};
use crate::recovery::RecoveryStore;
use crate::review::{
    CommentRecord, DecisionOutcome, DecisionRecord, ModerationOutcome, ReviewStore,
};
use crate::revision::RevisionStore;
use crate::stage::{Claim, Put, StageLimits, StageRecord, StageState, StageStore};
use crate::store::{RepositoryStore, Reservation, StoreError};

/// The stores of the suite, over one database (so that foreign keys hold across them).
#[derive(Clone)]
pub struct Stores {
    pub changes: Arc<dyn ChangeStore>,
    pub reviews: Arc<dyn ReviewStore>,
    pub deliveries: Arc<dyn DeliveryStore>,
    pub repositories: Arc<dyn RepositoryStore>,
    pub memberships: Arc<dyn MembershipStore>,
    pub revisions: Arc<dyn RevisionStore>,
    pub key_events: Arc<dyn KeyEventStore>,
    pub stages: Arc<dyn StageStore>,
    pub recoveries: Arc<dyn RecoveryStore>,
}

/// What an engine supplies: a **fresh database** (nothing in it) and `connections` handles on it, each with its own connection where the engine
/// has connections. The engine's closure is called once per round.
pub trait World: Sync {
    fn fresh(&self, connections: usize) -> Vec<Stores>;
}

/// How the racers reach the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// Every racer on one handle (the server's way).
    Threads,
    /// The racers spread over two handles on one file (an operator command beside the server).
    TwoHandles,
}

impl Way {
    pub fn name(self) -> &'static str {
        match self {
            Way::Threads => "threads on one handle",
            Way::TwoHandles => "two handles on one file",
        }
    }
    /// How many handles on the database this way races over (1 or 2): what a world is asked for.
    pub fn connections(self) -> usize {
        match self {
            Way::Threads => 1,
            Way::TwoHandles => 2,
        }
    }
}

/// How many racers, how many rounds, and which way.
#[derive(Debug, Clone, Copy)]
pub struct Race {
    pub way: Way,
    pub threads: usize,
    pub rounds: usize,
}

impl Race {
    /// The first sizes of the suite: 8 racers, 50 rounds.
    pub const fn new(way: Way) -> Race {
        Race {
            way,
            threads: 8,
            rounds: 50,
        }
    }
    pub const fn with_rounds(mut self, rounds: usize) -> Race {
        self.rounds = rounds;
        self
    }
}

// ------------------------------------------------------------------------------------------------ the harness

/// Run `f(i)` for `i` in `0..n`, each on a thread of its own, **released together** on a barrier; the results in order.
fn race<R: Send>(n: usize, f: impl Fn(usize) -> R + Sync) -> Vec<R> {
    let barrier = Barrier::new(n);
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..n)
            .map(|i| {
                let (barrier, f) = (&barrier, &f);
                scope.spawn(move || {
                    barrier.wait();
                    f(i)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a racer panicked"))
            .collect()
    })
}

/// The run failed: the operation, the way, the round and the postcondition that did not hold. (`pub` since D2c: the account half of the suite,
/// in `planeter-auth`, fails in this one voice.)
pub fn fail(
    op: &str,
    race: &Race,
    round: usize,
    postcondition: &str,
    found: impl std::fmt::Debug,
) -> ! {
    panic!(
        "conformance: {op} [{}] round {round} of {}: postcondition not met: {postcondition}; found: {found:?}",
        race.way.name(),
        race.rounds
    );
}

fn repo() -> RepoId {
    RepoId::new("r1")
}

fn pid(n: u64) -> String {
    format!("{n:064x}")
}

fn digest(round: usize, n: usize) -> String {
    format!("sha256:{:064x}", (round as u64) * 1000 + n as u64)
}

fn change(id: &str, by: &str) -> ChangeRecord {
    ChangeRecord {
        change_id: id.to_owned(),
        repo_id: repo(),
        title: format!("title {id}"),
        description: String::new(),
        target_ref: None,
        state: ChangeState::Open,
        closed_reason: None,
        opened_by: by.to_owned(),
        opened_at: 10,
        updated_at: 10,
        retain_until: None,
    }
}

/// A revision of `change_id` for the artifact `digest`, as a caller that derived its number before the accept would send it (`seq` is ignored by
/// `record_revision`).
fn revision(id: &str, change_id: &str, digest: &str, bytes: u64, by: &str) -> NewRevision {
    NewRevision {
        revision_id: id.to_owned(),
        change_id: change_id.to_owned(),
        repo_id: repo(),
        artifact_digest: digest.to_owned(),
        artifact_bytes: bytes,
        declared_base: None,
        claim_ids: vec![pid(500)],
        added_patch_ids: vec![pid(1)],
        declared_patch_ids: None,
        claim_outcomes: vec![ClaimOutcome {
            claim_id: pid(500),
            outcome: "adopted".to_owned(),
        }],
        submitter: by.to_owned(),
        author_key_ids: vec![],
        created_at: 100,
    }
}

/// A proposal with its first revision, recorded the way a push does (an intent, then the record), and the intent's id.
fn open_proposal(s: &Stores, id: &str, by: &str, bytes: u64) {
    let intent = format!("i-{id}-1");
    let dig = format!("sha256:{:064x}", fnv(id));
    s.changes
        .open_or_resume_intent(&intent, &repo(), &dig, bytes, &[], by, 10)
        .expect("set-up: intent");
    let out = s
        .changes
        .record_revision(
            &intent,
            RevisionTarget::New(&change(id, by)),
            &revision(&format!("v-{id}-1"), id, &dig, bytes, by),
            11,
        )
        .expect("set-up: record");
    assert!(
        matches!(out, RecordOutcome::Recorded { seq: 1 }),
        "set-up: {out:?}"
    );
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Handle `i` of the racers: one handle for [`Way::Threads`], the two alternately for [`Way::TwoHandles`]. (Generic since D2c: any handle type.)
pub fn at<S>(handles: &[S], i: usize) -> &S {
    &handles[i % handles.len()]
}

/// Each round on **fresh data**: `fresh(connections)` makes the handles of a new database, `body(round, handles)` races on them. (`pub` and
/// generic since D2c: the account half of the suite has handles of its own kind and the same rounds.)
pub fn rounds_over<S>(
    fresh: &dyn Fn(usize) -> Vec<S>,
    race: &Race,
    mut body: impl FnMut(usize, &[S]),
) {
    for round in 0..race.rounds {
        let handles = fresh(race.way.connections());
        assert_eq!(
            handles.len(),
            race.way.connections(),
            "the world gave the handles asked for"
        );
        body(round, &handles);
    }
}

fn rounds(world: &dyn World, race: &Race, body: impl FnMut(usize, &[Stores])) {
    rounds_over(&|n| world.fresh(n), race, body);
}

/// A repository record for the suite: owner `alice` unless given, `proposals` the default, a path that names nothing.
fn repository(id: &str, owner: &Owner, name: &str) -> RepositoryRecord {
    RepositoryRecord {
        repo_id: RepoId::new(id),
        owner: owner.clone(),
        name: name.to_owned(),
        visibility: Visibility::Private,
        created_at: 10,
        prikk_format_version: None,
        proposals: ProposalPolicy::default(),
        path: std::path::PathBuf::from(format!("/repos/{id}/.prikk")),
    }
}

fn alice() -> Owner {
    Owner::User("alice".to_owned())
}

/// A key event of `repo` for the key `n` (a valid 64-hex public key), source `creation`; `tag` goes in the key id so that a set is told from another.
fn key_event(repo: &RepoId, tag: &str, n: u64) -> KeyEvent {
    KeyEvent {
        repo_id: repo.clone(),
        key_id: format!("{tag}-{n}"),
        public_key: pid(n),
        source: KeySource::Creation,
        detail: String::new(),
        delivery_id: None,
        recorded_at: 10,
        backfilled: false,
    }
}

// ------------------------------------------------------------------------------------------------ T2: the operations

/// **`leave_open`** (Amendment 1 §2.2). A close and a landing racing for one open proposal: **exactly one** `Left`; every other call is
/// `NotOpen(state)` naming the state it found, which is the state the winner left it in; and the stored proposal is in that state.
pub fn leave_open_is_won_by_exactly_one(world: &dyn World, race: Race) {
    const OP: &str = "leave_open (a close against a landing)";
    rounds(world, &race, |round, h| {
        open_proposal(&h[0], "c", "alice", 1);
        let out = race_with(&race, |i| {
            let (to, reason) = if i % 2 == 0 {
                (ChangeState::Closed, Some("done"))
            } else {
                (ChangeState::Landed, None)
            };
            let r = at(h, i)
                .changes
                .leave_open("c", to, reason, 20 + i as u64, Some(1000), None);
            (to, r)
        });
        let lefts: Vec<ChangeState> = out
            .iter()
            .filter_map(|(to, r)| matches!(r, Ok(LeaveOutcome::Left)).then_some(*to))
            .collect();
        if lefts.len() != 1 {
            fail(OP, &race, round, "exactly one Left", &out);
        }
        let stored = h[0].changes.get_change("c").unwrap().unwrap().state;
        if stored != lefts[0] {
            fail(
                OP,
                &race,
                round,
                "the stored state is the winner's",
                (&stored, &lefts),
            );
        }
        for (_, r) in &out {
            match r {
                Ok(LeaveOutcome::Left) => {}
                Ok(LeaveOutcome::NotOpen(state)) if *state == stored => {}
                other => fail(
                    OP,
                    &race,
                    round,
                    "every loser is NotOpen(the state the winner left)",
                    other,
                ),
            }
        }
    });
}

/// **`leave_open` with `expect_revisions`** (a landing's compare-and-set) against a push: of the two, exactly one wins (never a revision on a
/// proposal that left `open`, IS-118 a): `(Recorded, RevisionsChanged)` or `(ProposalNotOpen(state), Left)`.
pub fn a_push_and_a_close_that_expects_no_revision_have_one_winner(world: &dyn World, race: Race) {
    const OP: &str = "record_revision against leave_open(expect 0 revisions)";
    rounds(world, &race, |round, h| {
        h[0].changes.create_change(&change("c", "alice")).unwrap();
        h[0].changes
            .open_or_resume_intent("i1", &repo(), &digest(round, 1), 5, &[], "alice", 10)
            .unwrap();
        let out = race_with(&Race { threads: 2, ..race }, |i| {
            let s = at(h, i);
            if i == 0 {
                let r = s.changes.record_revision(
                    "i1",
                    RevisionTarget::Existing,
                    &revision("v1", "c", &digest(round, 1), 5, "alice"),
                    20,
                );
                Side::Push(r)
            } else {
                Side::Close(s.changes.leave_open(
                    "c",
                    ChangeState::Closed,
                    Some("done"),
                    21,
                    Some(1000),
                    Some(0),
                ))
            }
        });
        let (push, close) = match (&out[0], &out[1]) {
            (Side::Push(p), Side::Close(c)) => (p, c),
            _ => unreachable!(),
        };
        let revisions = h[0].changes.revisions_of("c").unwrap().len();
        let state = h[0].changes.get_change("c").unwrap().unwrap().state;
        match (push, close) {
            (Ok(RecordOutcome::Recorded { seq: 1 }), Ok(LeaveOutcome::RevisionsChanged))
                if revisions == 1 && state == ChangeState::Open => {}
            (Ok(RecordOutcome::ProposalNotOpen(ChangeState::Closed)), Ok(LeaveOutcome::Left))
                if revisions == 0 && state == ChangeState::Closed => {}
            other => fail(
                OP,
                &race,
                round,
                "exactly one wins: (Recorded, RevisionsChanged) or (ProposalNotOpen(closed), Left), and never a revision on a closed proposal",
                (other, revisions, state),
            ),
        }
    });
}

enum Side {
    Push(Result<RecordOutcome, StoreError>),
    Close(Result<LeaveOutcome, StoreError>),
    Abandon(Result<bool, StoreError>),
}

impl std::fmt::Debug for Side {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Side::Push(r) => write!(f, "push {r:?}"),
            Side::Close(r) => write!(f, "close {r:?}"),
            Side::Abandon(r) => write!(f, "abandon {r:?}"),
        }
    }
}

/// Run `f(i)` on `race.threads` racers released together on a barrier (the harness of every race of the suite).
pub fn race_with<R: Send>(race: &Race, f: impl Fn(usize) -> R + Sync) -> Vec<R> {
    self::race(race.threads, f)
}

/// **`open_or_resume_intent`** (§2.2, I-2). Racers for one artifact all get **the same** intent, and the attempts add up to the number of
/// racers: at most one open intent per (repository, artifact), whoever came first.
pub fn racers_for_one_artifact_share_one_intent(world: &dyn World, race: Race) {
    const OP: &str = "open_or_resume_intent";
    rounds(world, &race, |round, h| {
        let dig = digest(round, 1);
        let out = race_with(&race, |i| {
            at(h, i).changes.open_or_resume_intent(
                &format!("i-{i}"),
                &repo(),
                &dig,
                7,
                &[],
                "alice",
                10,
            )
        });
        let mut ids = Vec::new();
        for r in &out {
            match r {
                Ok(rec) => ids.push(rec.intent_id.clone()),
                Err(_) => fail(
                    OP,
                    &race,
                    round,
                    "every caller gets an intent (no error)",
                    &out,
                ),
            }
        }
        if ids.iter().any(|id| *id != ids[0]) {
            fail(OP, &race, round, "all callers get the same intent id", &ids);
        }
        let open = h[0].changes.open_intents(&repo()).unwrap();
        if open.len() != 1 || open[0].attempts as usize != race.threads {
            fail(
                OP,
                &race,
                round,
                "one open intent, whose attempts are the number of callers",
                &open,
            );
        }
    });
}

/// **I-2 alone** (the invariant, not the operation's whole contract): however many racers, at most **one open intent** per (repository,
/// artifact) exists afterwards, and the ones that were answered were answered with it.
pub fn i2_one_open_intent_per_artifact(world: &dyn World, race: Race) {
    const OP: &str = "I-2 one open intent per (repository, artifact)";
    rounds(world, &race, |round, h| {
        let dig = digest(round, 1);
        let out = race_with(&race, |i| {
            at(h, i).changes.open_or_resume_intent(
                &format!("i-{i}"),
                &repo(),
                &dig,
                7,
                &[],
                "alice",
                10,
            )
        });
        let open = h[0].changes.open_intents(&repo()).unwrap();
        if open.len() > 1 {
            fail(OP, &race, round, "at most one open intent", &open);
        }
        for r in out.iter().flatten() {
            if open.first().map(|o| &o.intent_id) != Some(&r.intent_id) {
                fail(
                    OP,
                    &race,
                    round,
                    "an answered caller holds the open intent",
                    (&r.intent_id, &open),
                );
            }
        }
    });
}

/// **`record_revision`**, two pushes (or more) to one proposal at once (§2.2, IS-118 b): **all are recorded**, none is `Duplicate`, and the
/// revisions are numbered consecutively, each number once (I-4).
pub fn pushes_to_one_proposal_are_all_recorded_and_numbered_once(world: &dyn World, race: Race) {
    const OP: &str = "record_revision (pushes to one proposal)";
    rounds(world, &race, |round, h| {
        open_proposal(&h[0], "c", "alice", 1);
        for i in 0..race.threads {
            h[0].changes
                .open_or_resume_intent(
                    &format!("i-{i}"),
                    &repo(),
                    &digest(round, 10 + i),
                    1,
                    &[],
                    "alice",
                    12,
                )
                .unwrap();
        }
        // The caller derived its number before the accept, as the server does: the same one for every racer.
        let out = race_with(&race, |i| {
            at(h, i).changes.record_revision(
                &format!("i-{i}"),
                RevisionTarget::Existing,
                &revision(&format!("v-{i}"), "c", &digest(round, 10 + i), 1, "alice"),
                20,
            )
        });
        let mut seqs = Vec::new();
        for r in &out {
            match r {
                Ok(RecordOutcome::Recorded { seq }) => seqs.push(*seq),
                other => fail(
                    OP,
                    &race,
                    round,
                    "every push is Recorded (no Duplicate, no error)",
                    other,
                ),
            }
        }
        seqs.sort_unstable();
        let want: Vec<u32> = (2..2 + race.threads as u32).collect();
        if seqs != want {
            fail(
                OP,
                &race,
                round,
                "the numbers are the next ones, each once",
                (&seqs, &want),
            );
        }
        let stored: Vec<u32> = h[0]
            .changes
            .revisions_of("c")
            .unwrap()
            .iter()
            .map(|r| r.seq)
            .collect();
        if stored != (1..=1 + race.threads as u32).collect::<Vec<_>>() {
            fail(
                OP,
                &race,
                round,
                "the proposal's revisions are 1, 2, … once each",
                &stored,
            );
        }
    });
}

/// **I-4, the identical artifact** (the invariant: errors of the losers are the operation's contract, tested elsewhere): racers recording the
/// **same** intent and artifact leave exactly one revision of it, and exactly one racer was told `Recorded`.
pub fn one_artifact_is_one_revision(world: &dyn World, race: Race) {
    const OP: &str = "I-4 an identical artifact is one revision";
    rounds(world, &race, |round, h| {
        h[0].changes.create_change(&change("c", "alice")).unwrap();
        let dig = digest(round, 1);
        h[0].changes
            .open_or_resume_intent("i1", &repo(), &dig, 1, &[], "alice", 10)
            .unwrap();
        let out = race_with(&race, |i| {
            at(h, i).changes.record_revision(
                "i1",
                RevisionTarget::Existing,
                &revision(&format!("v-{i}"), "c", &dig, 1, "alice"),
                20,
            )
        });
        let recorded = out
            .iter()
            .filter(|r| matches!(r, Ok(RecordOutcome::Recorded { .. })))
            .count();
        let stored = h[0]
            .changes
            .revision_by_digest(&repo(), &dig)
            .unwrap()
            .into_iter()
            .count();
        let all = h[0].changes.revisions_of("c").unwrap().len();
        if recorded != 1 || stored != 1 || all != 1 {
            fail(
                OP,
                &race,
                round,
                "one revision of the artifact, and exactly one Recorded",
                (&out, stored, all),
            );
        }
    });
}

/// **I-4, the numbering** (the invariant): whatever the racers were told, a proposal's revisions are numbered 1, 2, … each once, and there are as
/// many as were `Recorded`.
pub fn i4_revisions_are_numbered_once_each(world: &dyn World, race: Race) {
    const OP: &str = "I-4 a proposal's revisions are numbered 1, 2, … once each";
    rounds(world, &race, |round, h| {
        open_proposal(&h[0], "c", "alice", 1);
        for i in 0..race.threads {
            h[0].changes
                .open_or_resume_intent(
                    &format!("i-{i}"),
                    &repo(),
                    &digest(round, 10 + i),
                    1,
                    &[],
                    "alice",
                    12,
                )
                .unwrap();
        }
        // Each racer derived its number before the accept, as the server does: the same one for all.
        let out = race_with(&race, |i| {
            at(h, i).changes.record_revision(
                &format!("i-{i}"),
                RevisionTarget::Existing,
                &revision(&format!("v-{i}"), "c", &digest(round, 10 + i), 1, "alice"),
                20,
            )
        });
        let recorded = out
            .iter()
            .filter(|r| matches!(r, Ok(RecordOutcome::Recorded { .. })))
            .count();
        let stored: Vec<u32> = h[0]
            .changes
            .revisions_of("c")
            .unwrap()
            .iter()
            .map(|r| r.seq)
            .collect();
        if stored != (1..=stored.len() as u32).collect::<Vec<_>>() || stored.len() != 1 + recorded {
            fail(
                OP,
                &race,
                round,
                "the numbers are 1, 2, … once each, one per Recorded (and the first)",
                (&stored, recorded),
            );
        }
    });
}

/// **`abandon_intent`** (§2.2): of racers abandoning one open intent, exactly one is `true`; the intent is abandoned once, and its time is the
/// winner's. A record racing an abandon: exactly one wins.
pub fn an_intent_is_abandoned_once_and_a_record_races_it_safely(world: &dyn World, race: Race) {
    const OP: &str = "abandon_intent";
    rounds(world, &race, |round, h| {
        h[0].changes
            .open_or_resume_intent("i1", &repo(), &digest(round, 1), 1, &[], "alice", 10)
            .unwrap();
        let out = race_with(&race, |i| {
            at(h, i).changes.abandon_intent("i1", 100 + i as u64)
        });
        let trues = out.iter().filter(|r| matches!(r, Ok(true))).count();
        if trues != 1 || out.iter().any(Result::is_err) {
            fail(OP, &race, round, "exactly one true, and no error", &out);
        }
        let i = h[0].changes.get_intent("i1").unwrap().unwrap();
        if i.state != IntentState::Abandoned {
            fail(OP, &race, round, "the intent is abandoned", &i);
        }
    });
    const OP2: &str = "abandon_intent against record_revision";
    rounds(world, &race, |round, h| {
        h[0].changes.create_change(&change("c", "alice")).unwrap();
        h[0].changes
            .open_or_resume_intent("i1", &repo(), &digest(round, 1), 1, &[], "alice", 10)
            .unwrap();
        let out = race_with(&Race { threads: 2, ..race }, |i| {
            let s = at(h, i);
            if i == 0 {
                Side::Push(s.changes.record_revision(
                    "i1",
                    RevisionTarget::Existing,
                    &revision("v1", "c", &digest(round, 1), 1, "alice"),
                    20,
                ))
            } else {
                Side::Abandon(s.changes.abandon_intent("i1", 21))
            }
        });
        let state = h[0].changes.get_intent("i1").unwrap().unwrap().state;
        let revisions = h[0].changes.revisions_of("c").unwrap().len();
        let ok = match (&out[0], &out[1]) {
            (Side::Push(Ok(RecordOutcome::Recorded { .. })), Side::Abandon(Ok(false))) => {
                state == IntentState::Complete && revisions == 1
            }
            (Side::Push(Ok(RecordOutcome::IntentNotOpen)), Side::Abandon(Ok(true))) => {
                state == IntentState::Abandoned && revisions == 0
            }
            _ => false,
        };
        if !ok {
            fail(
                OP2,
                &race,
                round,
                "exactly one wins: (Recorded, abandon refused) with a complete intent, or (IntentNotOpen, abandoned) with no revision",
                (&out, state, revisions),
            );
        }
    });
}

/// **`usage`** is **one snapshot** (§2.2): a reader racing a writer that opens an intent for a push and records it (the bytes move, in one
/// transaction, from the intent to the revision) never sees both counted, and never sees the parts of two moments. Always **two handles** (one
/// handle serialises the reader behind the writer).
pub fn usage_is_one_snapshot(world: &dyn World, race: Race) {
    const OP: &str = "usage (one snapshot)";
    const B: u64 = 1000;
    let race = Race {
        way: Way::TwoHandles,
        ..race
    };
    let handles = world.fresh(2);
    let (writer, reader) = (&handles[0], &handles[1]);
    let pushes = race.rounds.max(100) * 3;
    let done = AtomicBool::new(false);
    // The writer says it is about to begin push `k` (`begun` = k) **before** it opens the intent: the intents that exist are never more than
    // `begun`, and the revisions never more than the intents.
    let begun = std::sync::atomic::AtomicU64::new(0);
    let mut failure: Option<String> = None;
    std::thread::scope(|scope| {
        let readers: Vec<_> = (0..race.threads.min(3))
            .map(|_| {
                scope.spawn(|| {
                    let mut seen = Vec::new();
                    while !done.load(Ordering::Acquire) {
                        let before = begun.load(Ordering::SeqCst);
                        let u = reader.changes.usage(&repo(), "alice", 100).unwrap();
                        let after = begun.load(Ordering::SeqCst);
                        seen.push((before, after, u));
                    }
                    seen
                })
            })
            .collect();
        for k in 0..pushes {
            begun.store(k as u64 + 1, Ordering::SeqCst);
            let id = format!("c{k}");
            let dig = format!("sha256:{:064x}", 7_000_000 + k as u64);
            let intent = format!("i{k}");
            writer
                .changes
                .open_or_resume_intent(&intent, &repo(), &dig, B, &[], "alice", 10)
                .unwrap();
            let out = writer
                .changes
                .record_revision(
                    &intent,
                    RevisionTarget::New(&change(&id, "alice")),
                    &revision(&format!("v{k}"), &id, &dig, B, "alice"),
                    11,
                )
                .unwrap();
            assert!(matches!(out, RecordOutcome::Recorded { .. }), "{out:?}");
        }
        done.store(true, Ordering::Release);
        for t in readers {
            for (before, after, u) in t.join().unwrap() {
                // In one snapshot every push that exists costs B once (as a debt or as a revision): never more than B × the pushes begun, and
                // never fewer than B × the pushes that had finished beginning when the read started, less the one in flight. The two totals are
                // the same principal's, so they agree.
                if u.accepted_bytes > B * after
                    || u.accepted_bytes + B < B * before
                    || u.repo_retained_bytes != u.accepted_bytes
                    || u.open_changes > after
                {
                    failure.get_or_insert(format!("{u:?} with {before} to {after} pushes begun"));
                }
            }
        }
    });
    if let Some(found) = failure {
        fail(
            OP,
            &Race {
                rounds: pushes,
                ..race
            },
            pushes,
            "accepted bytes are B once per push that exists (never a debt and its revision both), and the repository's retained bytes are the same: the parts of one moment",
            found,
        );
    }
}

/// **`record_decision`** against a close (§2.3, IS-118 c): a decision that **begins after the close has returned** is never recorded
/// (`ProposalNotOpen(closed)`); one that races it either is recorded before it or is refused. A decision on a revision the proposal has not is
/// `NoSuchRevision`.
pub fn a_decision_is_never_recorded_after_the_close(world: &dyn World, race: Race) {
    const OP: &str = "record_decision (against a close)";
    rounds(world, &race, |round, h| {
        open_proposal(&h[0], "c", "alice", 1);
        let closed = AtomicBool::new(false);
        let decision = |i: usize, at: u64| DecisionRecord {
            change_id: "c".to_owned(),
            revision_seq: 1,
            reviewer: format!("rev-{i}"),
            verdict: "approve".to_owned(),
            note: None,
            created_at: at,
        };
        // (the close's answer, the answer of a decider's decision that began after the close had returned)
        let out = race_with(&race, |i| {
            let s = at(h, i);
            if i == 0 {
                let r = s.changes.leave_open(
                    "c",
                    ChangeState::Closed,
                    Some("done"),
                    30,
                    Some(1000),
                    None,
                );
                closed.store(true, Ordering::SeqCst);
                (Some(r), None)
            } else {
                // Each decider decides once as the close is on its way (the race of the window: either answer is right), waits without
                // touching the database until the close has returned, and decides once more: that decision began after the close returned and
                // must be refused. (Deciders that kept deciding would starve the close of the write lock, which is not what is tested.)
                let _ = s.reviews.record_decision(&decision(i, 100));
                let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
                while !closed.load(Ordering::SeqCst) {
                    assert!(std::time::Instant::now() < end, "the close never returned");
                    std::thread::sleep(std::time::Duration::from_micros(200));
                }
                (None, Some(s.reviews.record_decision(&decision(i, 101))))
            }
        });
        if !matches!(out[0].0, Some(Ok(LeaveOutcome::Left))) {
            fail(OP, &race, round, "the close is Left", &out[0].0);
        }
        for (_, after) in &out {
            if let Some(r) = after
                && !matches!(r, Ok(DecisionOutcome::ProposalNotOpen(ChangeState::Closed)))
            {
                fail(
                    OP,
                    &race,
                    round,
                    "a decision that began after the close returned is ProposalNotOpen(closed), never Recorded",
                    r,
                );
            }
        }
    });
    // A revision the proposal does not have, and a proposal that is not there.
    let handles = world.fresh(1);
    open_proposal(&handles[0], "c", "alice", 1);
    let d = |c: &str, seq: u32| DecisionRecord {
        change_id: c.to_owned(),
        revision_seq: seq,
        reviewer: "bob".to_owned(),
        verdict: "approve".to_owned(),
        note: None,
        created_at: 5,
    };
    assert_eq!(
        handles[0].reviews.record_decision(&d("c", 2)).unwrap(),
        DecisionOutcome::NoSuchRevision,
        "conformance: record_decision: a revision the proposal has not is NoSuchRevision"
    );
    assert_eq!(
        handles[0].reviews.record_decision(&d("nope", 1)).unwrap(),
        DecisionOutcome::NoSuchRevision,
        "conformance: record_decision: a proposal that is not there has no such revision"
    );
}

/// **`hide_comment` / `unhide_comment`** (§2.3): of racing moderators, exactly one is `Done` and the others `AlreadyInThatState`, and the log has
/// **one** entry; the same for unhiding.
pub fn racing_moderators_make_one_log_entry(world: &dyn World, race: Race) {
    const OP: &str = "hide_comment / unhide_comment";
    rounds(world, &race, |round, h| {
        open_proposal(&h[0], "c", "alice", 1);
        h[0].reviews
            .add_comment(&CommentRecord {
                comment_id: "m1".to_owned(),
                change_id: "c".to_owned(),
                revision_seq: 1,
                patch_id: None,
                path: None,
                line_from: None,
                line_to: None,
                parent: None,
                author: "bob".to_owned(),
                body: "a comment".to_owned(),
                created_at: 50,
                hidden: None,
            })
            .unwrap();
        let hides = race_with(&race, |i| {
            at(h, i)
                .reviews
                .hide_comment("m1", &format!("mod-{i}"), "off topic", 60 + i as u64)
        });
        check_one_done(OP, &race, round, "hide", &hides);
        if h[0].reviews.moderation_log("m1").unwrap().len() != 1 {
            fail(
                OP,
                &race,
                round,
                "one log entry for the hide",
                h[0].reviews.moderation_log("m1").unwrap(),
            );
        }
        let unhides = race_with(&race, |i| {
            at(h, i)
                .reviews
                .unhide_comment("m1", &format!("mod-{i}"), 80 + i as u64)
        });
        check_one_done(OP, &race, round, "unhide", &unhides);
        let log = h[0].reviews.moderation_log("m1").unwrap();
        if log.len() != 2 || log[0].action != "hide" || log[1].action != "unhide" {
            fail(
                OP,
                &race,
                round,
                "the log is one hide and one unhide, in that order",
                &log,
            );
        }
    });
}

fn check_one_done(
    op: &str,
    race: &Race,
    round: usize,
    what: &str,
    out: &[Result<ModerationOutcome, StoreError>],
) {
    let done = out
        .iter()
        .filter(|r| matches!(r, Ok(ModerationOutcome::Done)))
        .count();
    let already = out
        .iter()
        .filter(|r| matches!(r, Ok(ModerationOutcome::AlreadyInThatState)))
        .count();
    if done != 1 || already != out.len() - 1 {
        fail(
            op,
            race,
            round,
            &format!("{what}: exactly one Done, the others AlreadyInThatState"),
            out,
        );
    }
}

/// **`decisions_on`** (§2.3): **one answer per distinct pair, in the order (proposal, revision)**, and by reviewer within a pair.
pub fn decisions_on_answers_each_pair_once_in_order(world: &dyn World, race: Race) {
    const OP: &str = "decisions_on";
    let handles = world.fresh(1);
    for id in ["b", "a"] {
        open_proposal(&handles[0], id, "alice", 1);
    }
    let d = |c: &str, who: &str, at: u64| DecisionRecord {
        change_id: c.to_owned(),
        revision_seq: 1,
        reviewer: who.to_owned(),
        verdict: "approve".to_owned(),
        note: None,
        created_at: at,
    };
    for (c, who) in [("b", "zed"), ("a", "yan"), ("a", "bob"), ("b", "amy")] {
        assert_eq!(
            handles[0].reviews.record_decision(&d(c, who, 5)).unwrap(),
            DecisionOutcome::Recorded
        );
    }
    let pairs = vec![
        ("b".to_owned(), 1),
        ("a".to_owned(), 1),
        ("b".to_owned(), 1),
        ("a".to_owned(), 9),
    ];
    let got = handles[0].reviews.decisions_on(&pairs).unwrap();
    let got: Vec<(String, u32, String)> = got
        .into_iter()
        .map(|d| (d.change_id, d.revision_seq, d.reviewer))
        .collect();
    let want = vec![
        ("a".to_owned(), 1, "bob".to_owned()),
        ("a".to_owned(), 1, "yan".to_owned()),
        ("b".to_owned(), 1, "amy".to_owned()),
        ("b".to_owned(), 1, "zed".to_owned()),
    ];
    if got != want {
        fail(
            OP,
            &race,
            0,
            "one answer per distinct pair, in the order (proposal, revision), and by reviewer within a pair",
            (&got, &want),
        );
    }
}

/// **`decisions_on` is one snapshot** (§2.3), on two handles. The reader asks for `a`, a hundred others and `b`: a wide window, in which the
/// writer (which decides on `a` and then on `b` each round) commits many times. In one snapshot `b` is never ahead of `a`.
pub fn decisions_on_is_one_snapshot(world: &dyn World, race: Race) {
    const OP: &str = "decisions_on (one snapshot)";
    let d = |c: &str, who: &str, at: u64| DecisionRecord {
        change_id: c.to_owned(),
        revision_seq: 1,
        reviewer: who.to_owned(),
        verdict: "approve".to_owned(),
        note: None,
        created_at: at,
    };
    let race = Race {
        way: Way::TwoHandles,
        ..race
    };
    let handles = world.fresh(2);
    let mut pairs = vec![("a".to_owned(), 1u32)];
    for id in ["a", "b"] {
        open_proposal(&handles[0], id, "alice", 1);
    }
    for k in 0..100 {
        let id = format!("f{k}");
        open_proposal(&handles[0], &id, "alice", 1);
        pairs.push((id, 1));
    }
    pairs.push(("b".to_owned(), 1));
    let (writer, reader) = (&handles[0], &handles[1]);
    let done = AtomicBool::new(false);
    let rounds_n = race.rounds.max(100) * 4;
    let mut failure: Option<String> = None;
    std::thread::scope(|scope| {
        let readers: Vec<_> = (0..race.threads.min(3))
            .map(|_| {
                scope.spawn(|| {
                    let mut seen = Vec::new();
                    while !done.load(Ordering::Acquire) {
                        seen.push(reader.reviews.decisions_on(&pairs).unwrap());
                    }
                    seen
                })
            })
            .collect();
        for k in 1..=rounds_n as u64 {
            for c in ["a", "b"] {
                assert_eq!(
                    writer
                        .reviews
                        .record_decision(&DecisionRecord {
                            note: Some(k.to_string()),
                            ..d(c, "bob", k)
                        })
                        .unwrap(),
                    DecisionOutcome::Recorded
                );
            }
        }
        done.store(true, Ordering::Release);
        for t in readers {
            for seen in t.join().unwrap() {
                let at = |c: &str| {
                    seen.iter()
                        .find(|d| d.change_id == c)
                        .and_then(|d| d.note.as_deref())
                        .and_then(|n| n.parse::<u64>().ok())
                        .unwrap_or(0)
                };
                if at("b") > at("a") {
                    failure.get_or_insert(format!("a={} b={}", at("a"), at("b")));
                }
            }
        }
    });
    if let Some(found) = failure {
        fail(
            OP,
            &Race {
                rounds: rounds_n,
                ..race
            },
            rounds_n,
            "one snapshot: the writer's second decision (b) is never seen without its first (a) of the same round",
            found,
        );
    }
}

// ------------------------------------------------------------------------------------------------ T1.4: the other invariants

/// **I-1**: one delivery in flight per repository. Racers starting a delivery for one repository: exactly one is kept, the others are
/// `RepoBusy`, and the repository has one delivery in flight.
pub fn i1_one_delivery_in_flight_per_repository(world: &dyn World, race: Race) {
    const OP: &str = "I-1 one delivery in flight per repository";
    let limits = StageLimits {
        per_principal: 1000,
        total_bytes: 1 << 40,
    };
    rounds(world, &race, |round, h| {
        let out = race_with(&race, |i| {
            at(h, i).deliveries.start(
                DeliveryRecord {
                    delivery_id: format!("dl-{round:04}{i:020}"),
                    repo_id: repo(),
                    principal: format!("p{i}"),
                    state: DeliveryState::Staged,
                    archive_digest: String::new(),
                    archive_bytes: 1,
                    stage_dir: format!("d{i}"),
                    old_tip: None,
                    new_tip: None,
                    report_json: None,
                    reason: None,
                    created_at: 10,
                    updated_at: 10,
                    finished_at: None,
                },
                limits,
            )
        });
        let kept = out
            .iter()
            .filter(|r| matches!(r, Ok(Start::Started)))
            .count();
        let busy = out
            .iter()
            .filter(|r| matches!(r, Ok(Start::RepoBusy)))
            .count();
        let live = h[0].deliveries.non_final().unwrap();
        if kept != 1 || busy != out.len() - 1 || live.len() != 1 {
            fail(
                OP,
                &race,
                round,
                "exactly one start is kept, the others are RepoBusy",
                (&out, live.len()),
            );
        }
    });
}

// ------------------------------------------------------------------------------------------------ D2b: repositories

/// **`reserve`, one name** (RFC 016 Amendment 1 R-2, R-1). Racers reserving one `owner/name` under different ids: **exactly one** is
/// [`Reservation::Reserved`], every other call is [`Reservation::NameTaken`] (none is an error: a loser is told it lost, whatever handle it is on),
/// and one record is stored.
pub fn creations_of_one_name_have_one_winner(world: &dyn World, race: Race) {
    const OP: &str = "reserve (creations of one name)";
    rounds(world, &race, |round, h| {
        let out = race_with(&race, |i| {
            at(h, i)
                .repositories
                .reserve(repository(&format!("r{i}"), &alice(), "app"), None)
        });
        let reserved = out
            .iter()
            .filter(|r| matches!(r, Ok(Reservation::Reserved)))
            .count();
        let taken = out
            .iter()
            .filter(|r| matches!(r, Ok(Reservation::NameTaken)))
            .count();
        let stored = h[0].repositories.creating().unwrap().len();
        if reserved != 1 || taken != out.len() - 1 || stored != 1 {
            fail(
                OP,
                &race,
                round,
                "exactly one Reserved, every other call NameTaken (none an error), one record stored",
                (&out, stored),
            );
        }
    });
}

/// **`reserve`, the owner's last place** (R-2). The owner holds two records (one ready, one being created) under a limit of three; racers reserve
/// different names under that limit: **exactly one** is `Reserved`, every other is `OwnerAtLimit { owned: 3 }`, and the owner holds three.
pub fn creations_for_the_owners_last_place_have_one_winner(world: &dyn World, race: Race) {
    const OP: &str = "reserve (creations for the owner's last place)";
    rounds(world, &race, |round, h| {
        h[0].repositories
            .create(repository("ready", &alice(), "ready"))
            .unwrap();
        assert_eq!(
            h[0].repositories
                .reserve(repository("busy", &alice(), "busy"), Some(3))
                .unwrap(),
            Reservation::Reserved,
            "set-up"
        );
        let out = race_with(&race, |i| {
            at(h, i).repositories.reserve(
                repository(&format!("r{i}"), &alice(), &format!("n{i}")),
                Some(3),
            )
        });
        let reserved = out
            .iter()
            .filter(|r| matches!(r, Ok(Reservation::Reserved)))
            .count();
        let at_limit = out
            .iter()
            .filter(|r| matches!(r, Ok(Reservation::OwnerAtLimit { owned: 3 })))
            .count();
        let owned = h[0].repositories.count_owned(&alice()).unwrap();
        if reserved != 1 || at_limit != out.len() - 1 || owned != 3 {
            fail(
                OP,
                &race,
                round,
                "exactly one Reserved, every other call OwnerAtLimit{owned: 3}, the owner holds three",
                (&out, owned),
            );
        }
    });
}

/// **`mark_ready`, once, with the repository's first key events** (R-2). Racers make one repository ready, each with a set of events of its own:
/// **exactly one** call is `Ok`, every other is `NotFound` and **writes none of its events**; the stored events are the winner's whole set, once.
pub fn mark_ready_is_once_and_brings_one_set_of_key_events(world: &dyn World, race: Race) {
    const OP: &str = "mark_ready (once, with its key events)";
    rounds(world, &race, |round, h| {
        let id = RepoId::new("r1");
        assert_eq!(
            h[0].repositories
                .reserve(repository("r1", &alice(), "app"), None)
                .unwrap(),
            Reservation::Reserved,
            "set-up"
        );
        let out = race_with(&race, |i| {
            let tag = format!("t{i}");
            let events = [key_event(&id, &tag, 1), key_event(&id, &tag, 2)];
            at(h, i).repositories.mark_ready(&id, &events)
        });
        let ok = out.iter().filter(|r| r.is_ok()).count();
        let not_found = out
            .iter()
            .filter(|r| matches!(r, Err(StoreError::NotFound)))
            .count();
        let events = h[0].key_events.events(&id).unwrap();
        let one_set = events.len() == 2
            && events
                .iter()
                .all(|e| e.key_id.split('-').next() == events[0].key_id.split('-').next());
        let ready = h[0].repositories.get(&id).unwrap().is_some();
        if ok != 1 || not_found != out.len() - 1 || !one_set || !ready {
            fail(
                OP,
                &race,
                round,
                "exactly one Ok, every other NotFound, the repository ready, and one set of two events (the winner's)",
                (&out, &events, ready),
            );
        }
    });
}

/// **A repository seen ready is seen with its key events** (R-2): a writer makes a repository ready with two events while a reader polls the
/// repository and, the first time it finds it ready, reads its events: they are there. (Run on two handles it is the reader that is on another
/// connection; on one handle it is the reader that comes between the writer's calls.)
pub fn a_repository_seen_ready_is_seen_with_its_key_events(world: &dyn World, race: Race) {
    const OP: &str = "mark_ready (a reader sees ready only with the events)";
    rounds(world, &race, |round, h| {
        let id = RepoId::new("r1");
        assert_eq!(
            h[0].repositories
                .reserve(repository("r1", &alice(), "app"), None)
                .unwrap(),
            Reservation::Reserved,
            "set-up"
        );
        let out = race_with(&Race { threads: 2, ..race }, |i| {
            let s = at(h, i);
            if i == 0 {
                let events = [key_event(&id, "w", 1), key_event(&id, "w", 2)];
                s.repositories.mark_ready(&id, &events).unwrap();
                None
            } else {
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
                loop {
                    if s.repositories.get(&id).unwrap().is_some() {
                        return Some(s.key_events.events(&id).unwrap().len());
                    }
                    if std::time::Instant::now() > deadline {
                        return Some(usize::MAX);
                    }
                    std::thread::yield_now();
                }
            }
        });
        if out[1] != Some(2) {
            fail(
                OP,
                &race,
                round,
                "a reader that finds the repository ready finds its two events",
                &out,
            );
        }
    });
}

/// **`grant_at_least`** (R-2). Racers grant one user different roles on one repository: the stored role is **the greatest of them**, whatever order
/// they ran in; no grant is lost to another's.
pub fn racing_grants_leave_the_greatest_role(world: &dyn World, race: Race) {
    const OP: &str = "grant_at_least (racing grants)";
    const ROLES: [Role; 4] = [Role::Maintain, Role::Read, Role::Admin, Role::Write];
    rounds(world, &race, |round, h| {
        let user = UserId::new("bob");
        let out = race_with(&race, |i| {
            at(h, i)
                .memberships
                .grant_at_least(user.clone(), repo(), ROLES[i % ROLES.len()])
        });
        let asked = (0..race.threads)
            .map(|i| ROLES[i % ROLES.len()])
            .max()
            .unwrap();
        let stored = h[0].memberships.direct_repo_grants(&user, &repo()).unwrap();
        if out.iter().any(|r| r.is_err()) || stored != vec![asked] {
            fail(
                OP,
                &race,
                round,
                "every call Ok, and the stored role is the greatest asked",
                (&out, &stored, asked),
            );
        }
    });
}

/// **`bump`** (R-2). Racers bump one repository's counter, each several times (the window between an increment and the read of its value is a
/// few microseconds, so one call each seldom meets another): the values they are told are **1…N, each once** (a call is told the value *its own*
/// increment produced, never another's), and the counter reads N.
pub fn racing_bumps_are_told_different_values(world: &dyn World, race: Race) {
    const OP: &str = "bump (racing bumps)";
    const EACH: usize = 2;
    rounds(world, &race, |round, h| {
        let out = race_with(&race, |i| {
            (0..EACH)
                .map(|_| at(h, i).revisions.bump(&repo()))
                .collect::<Vec<_>>()
        });
        let mut told: Vec<u64> = out
            .iter()
            .flatten()
            .filter_map(|r| r.as_ref().ok().copied())
            .collect();
        told.sort_unstable();
        let n = (race.threads * EACH) as u64;
        let want: Vec<u64> = (1..=n).collect();
        let read = h[0].revisions.get(&repo()).unwrap();
        if told != want || read != n {
            fail(
                OP,
                &race,
                round,
                "the values told are 1..N, each once, and the counter reads N",
                (&told, read),
            );
        }
    });
}

/// **`record_if_none`** (R-2). Racers record a set of events each for one repository that has none: **exactly one** is `Ok(true)`, the others
/// `Ok(false)` (none is an error), and the stored rows are the winner's whole set, once.
pub fn racing_fills_of_one_repository_have_one_winner(world: &dyn World, race: Race) {
    const OP: &str = "record_if_none (racing fills)";
    rounds(world, &race, |round, h| {
        let id = repo();
        let out = race_with(&race, |i| {
            let tag = format!("t{i}");
            let events = [key_event(&id, &tag, 1), key_event(&id, &tag, 2)];
            at(h, i).key_events.record_if_none(&id, &events)
        });
        let wrote = out.iter().filter(|r| matches!(r, Ok(true))).count();
        let skipped = out.iter().filter(|r| matches!(r, Ok(false))).count();
        let rows = h[0].key_events.events(&id).unwrap();
        let one_set = rows.len() == 2
            && rows
                .iter()
                .all(|e| e.key_id.split('-').next() == rows[0].key_id.split('-').next());
        if wrote != 1 || skipped != out.len() - 1 || !one_set {
            fail(
                OP,
                &race,
                round,
                "exactly one true, every other false (none an error), and the rows are the winner's two events",
                (&out, &rows),
            );
        }
    });
}

// ------------------------------------------------------------------------------------------------ D2b: stages

/// A stage of `principal` holding `bytes`, for the suite.
fn stage(id: &str, principal: &str, bytes: u64, expires_at: u64) -> StageRecord {
    StageRecord {
        stage_id: id.to_owned(),
        principal: principal.to_owned(),
        owner: Owner::User(principal.to_owned()),
        name: "app".to_owned(),
        visibility: Visibility::Private,
        proposals: ProposalPolicy::default(),
        archive_digest: "a".repeat(64),
        archive_bytes: bytes,
        created_at: 10,
        expires_at,
        state: StageState::Staged,
        report: "{}".to_owned(),
    }
}

/// **`put`, a principal's last place** (R-2). The principal holds one stage under a limit of two; racers put one each: **exactly one** is `Kept`,
/// every other is `TooManyForPrincipal`, and the principal holds two.
pub fn racing_puts_for_a_principals_last_place_have_one_winner(world: &dyn World, race: Race) {
    const OP: &str = "put (a principal's last place)";
    let limits = StageLimits {
        per_principal: 2,
        total_bytes: 1 << 40,
    };
    rounds(world, &race, |round, h| {
        assert_eq!(
            h[0].stages
                .put(stage("held", "alice", 1, 1000), limits)
                .unwrap(),
            Put::Kept,
            "set-up"
        );
        let out = race_with(&race, |i| {
            at(h, i)
                .stages
                .put(stage(&format!("s{i}"), "alice", 1, 1000), limits)
        });
        let kept = out.iter().filter(|r| matches!(r, Ok(Put::Kept))).count();
        let full = out
            .iter()
            .filter(|r| matches!(r, Ok(Put::TooManyForPrincipal { limit: 2 })))
            .count();
        let held = h[0].stages.all().unwrap().len();
        if kept != 1 || full != out.len() - 1 || held != 2 {
            fail(
                OP,
                &race,
                round,
                "exactly one Kept, every other TooManyForPrincipal, two stages held",
                (&out, held),
            );
        }
    });
}

/// **`put`, the last of the byte budget** (R-2). Stages hold 60 of 100 bytes; racers (each a principal of its own) put 40 bytes each: **exactly
/// one** is `Kept`, every other is `BudgetExceeded`, and the stages hold 100.
pub fn racing_puts_for_the_last_of_the_budget_have_one_winner(world: &dyn World, race: Race) {
    const OP: &str = "put (the last of the byte budget)";
    let limits = StageLimits {
        per_principal: 100,
        total_bytes: 100,
    };
    rounds(world, &race, |round, h| {
        assert_eq!(
            h[0].stages
                .put(stage("held", "zed", 60, 1000), limits)
                .unwrap(),
            Put::Kept,
            "set-up"
        );
        let out = race_with(&race, |i| {
            at(h, i)
                .stages
                .put(stage(&format!("s{i}"), &format!("p{i}"), 40, 1000), limits)
        });
        let kept = out.iter().filter(|r| matches!(r, Ok(Put::Kept))).count();
        let over = out
            .iter()
            .filter(|r| matches!(r, Ok(Put::BudgetExceeded { limit: 100 })))
            .count();
        let held: u64 = h[0]
            .stages
            .all()
            .unwrap()
            .iter()
            .map(|r| r.archive_bytes)
            .sum();
        if kept != 1 || over != out.len() - 1 || held != 100 {
            fail(
                OP,
                &race,
                round,
                "exactly one Kept, every other BudgetExceeded, the stages hold 100 bytes",
                (&out, held),
            );
        }
    });
}

/// **`claim`** (R-2). Racers claim one stage: **exactly one** gets `Claimed` (the record, now `confirming`), every other is `InUse`.
pub fn racing_claims_of_one_stage_have_one_winner(world: &dyn World, race: Race) {
    const OP: &str = "claim (one stage)";
    let limits = StageLimits {
        per_principal: 10,
        total_bytes: 1 << 40,
    };
    rounds(world, &race, |round, h| {
        assert_eq!(
            h[0].stages
                .put(stage("s1", "alice", 1, 1000), limits)
                .unwrap(),
            Put::Kept,
            "set-up"
        );
        let out = race_with(&race, |i| at(h, i).stages.claim("s1", "alice", 500));
        let won = out
            .iter()
            .filter(|r| matches!(r, Ok(Claim::Claimed(rec)) if rec.state == StageState::Confirming))
            .count();
        let in_use = out.iter().filter(|r| matches!(r, Ok(Claim::InUse))).count();
        let stored = h[0].stages.get("s1").unwrap().map(|r| r.state);
        if won != 1 || in_use != out.len() - 1 || stored != Some(StageState::Confirming) {
            fail(
                OP,
                &race,
                round,
                "exactly one Claimed, every other InUse, the stage is confirming",
                (&out, stored),
            );
        }
    });
}

/// **`remove_if_expired` against `claim`, at the edge of the expiry** (R-2). A stage expires at 1000. Claimers (whose clocks say 999, a moment
/// before) and sweepers (whose clocks say 1000) race for it: **exactly one side wins**. Either one claim is `Claimed`, every other claim is
/// `InUse`, no removal happened and the stage is `confirming`; or one removal is `true`, no claim got the stage and it is gone. Never both:
/// a stage that a confirmation has claimed is not removed from under it.
pub fn a_claim_and_a_sweep_at_the_edge_of_the_expiry_have_one_winner(
    world: &dyn World,
    race: Race,
) {
    const OP: &str = "claim against remove_if_expired (the edge of the expiry)";
    let limits = StageLimits {
        per_principal: 10,
        total_bytes: 1 << 40,
    };
    rounds(world, &race, |round, h| {
        assert_eq!(
            h[0].stages
                .put(stage("s1", "alice", 1, 1000), limits)
                .unwrap(),
            Put::Kept,
            "set-up"
        );
        let out = race_with(&race, |i| {
            let s = &at(h, i).stages;
            if i % 2 == 0 {
                Side2::Claim(s.claim("s1", "alice", 999))
            } else {
                Side2::Sweep(s.remove_if_expired("s1", 1000))
            }
        });
        let claimed = out
            .iter()
            .filter(|r| matches!(r, Side2::Claim(Ok(Claim::Claimed(_)))))
            .count();
        let removed = out
            .iter()
            .filter(|r| matches!(r, Side2::Sweep(Ok(true))))
            .count();
        let stored = h[0].stages.get("s1").unwrap().map(|r| r.state);
        let ok = match (claimed, removed) {
            (1, 0) => stored == Some(StageState::Confirming),
            (0, 1) => stored.is_none(),
            _ => false,
        };
        let no_errors = out.iter().all(|r| match r {
            Side2::Claim(r) => r.is_ok(),
            Side2::Sweep(r) => r.is_ok(),
        });
        if !ok || !no_errors {
            fail(
                OP,
                &race,
                round,
                "one side wins: one claim and no removal (confirming), or one removal and no claim (gone)",
                (&out, stored),
            );
        }
    });
}

#[derive(Debug)]
enum Side2 {
    Claim(Result<Claim, StoreError>),
    Sweep(Result<bool, StoreError>),
}

/// A delivery of `principal` for `repo`, for the suite.
fn delivery(id: &str, repo: &str, principal: &str, bytes: u64) -> DeliveryRecord {
    DeliveryRecord {
        delivery_id: id.to_owned(),
        repo_id: RepoId::new(repo),
        principal: principal.to_owned(),
        state: DeliveryState::Staged,
        archive_digest: String::new(),
        archive_bytes: bytes,
        stage_dir: id.to_owned(),
        old_tip: None,
        new_tip: None,
        report_json: None,
        reason: None,
        created_at: 10,
        updated_at: 10,
        finished_at: None,
    }
}

/// **`DeliveryStore::advance`** (R-2). Racers move one `staged` delivery to different states: **exactly one** is `Advanced`, every other is
/// `Changed` naming the state it found, which is the state the winner left; and the stored state is the winner's.
pub fn racing_advances_of_one_delivery_have_one_winner(world: &dyn World, race: Race) {
    const OP: &str = "advance (one delivery)";
    const TO: [DeliveryState; 4] = [
        DeliveryState::Reported,
        DeliveryState::Failed,
        DeliveryState::Abandoned,
        DeliveryState::Expired,
    ];
    let limits = StageLimits {
        per_principal: 10,
        total_bytes: 1 << 40,
    };
    rounds(world, &race, |round, h| {
        assert_eq!(
            h[0].deliveries
                .start(delivery("d1", "r1", "alice", 1), limits)
                .unwrap(),
            Start::Started,
            "set-up"
        );
        let out = race_with(&race, |i| {
            at(h, i).deliveries.advance(
                "d1",
                DeliveryState::Staged,
                TO[i % TO.len()],
                DeliveryUpdate::default(),
                20,
            )
        });
        let won: Vec<DeliveryState> = out
            .iter()
            .filter_map(|r| match r {
                Ok(Advance::Advanced(rec)) => Some(rec.state),
                _ => None,
            })
            .collect();
        let stored = h[0].deliveries.get("d1").unwrap().map(|r| r.state);
        let losers_ok = out.iter().all(|r| match r {
            Ok(Advance::Advanced(_)) => true,
            Ok(Advance::Changed { actual }) => Some(*actual) == stored,
            _ => false,
        });
        if won.len() != 1 || stored != Some(won[0]) || !losers_ok {
            fail(
                OP,
                &race,
                round,
                "exactly one Advanced, every other Changed naming the winner's state, the stored state is the winner's",
                (&out, stored),
            );
        }
    });
}

/// **`DeliveryStore::start`, a principal's last place** (R-2). The principal has one delivery in flight under a limit of two; racers start one each
/// for repositories of their own: **exactly one** is `Started`, every other is `TooManyForPrincipal`.
pub fn racing_starts_for_a_principals_last_place_have_one_winner(world: &dyn World, race: Race) {
    const OP: &str = "start (a principal's last place)";
    let limits = StageLimits {
        per_principal: 2,
        total_bytes: 1 << 40,
    };
    rounds(world, &race, |round, h| {
        assert_eq!(
            h[0].deliveries
                .start(delivery("held", "rh", "alice", 1), limits)
                .unwrap(),
            Start::Started,
            "set-up"
        );
        let out = race_with(&race, |i| {
            at(h, i).deliveries.start(
                delivery(&format!("d{i}"), &format!("r{i}"), "alice", 1),
                limits,
            )
        });
        let started = out
            .iter()
            .filter(|r| matches!(r, Ok(Start::Started)))
            .count();
        let full = out
            .iter()
            .filter(|r| matches!(r, Ok(Start::TooManyForPrincipal { limit: 2 })))
            .count();
        let live = h[0].deliveries.non_final().unwrap().len();
        if started != 1 || full != out.len() - 1 || live != 2 {
            fail(
                OP,
                &race,
                round,
                "exactly one Started, every other TooManyForPrincipal, two in flight",
                (&out, live),
            );
        }
    });
}

/// **`RecoveryStore::get` and `recent` are one snapshot** (R-2). A run is being written (its steps begun and ended one by one, then the run
/// ended) while a reader reads it again and again: **every read** shows steps numbered 1…m in order with no gap, every step but the last ended,
/// and a run that shows its outcome shows all its steps, ended. (Always two handles in the engine's test: one handle would serialise the reader
/// behind the writer.)
pub fn a_recovery_run_is_read_as_one_snapshot(world: &dyn World, race: Race) {
    const OP: &str = "RecoveryStore::get and recent (one snapshot)";
    const STEPS: u32 = 6;
    fn consistent(r: &crate::recovery::RecoveryRecord) -> bool {
        let m = r.steps.len() as u32;
        let numbered = r
            .steps
            .iter()
            .enumerate()
            .all(|(i, s)| s.seq == i as u32 + 1);
        let ended_but_last = r
            .steps
            .iter()
            .take(r.steps.len().saturating_sub(1))
            .all(|s| s.ended_at.is_some());
        let finished =
            r.outcome.is_none() || (m == STEPS && r.steps.iter().all(|s| s.ended_at.is_some()));
        numbered && ended_but_last && finished
    }
    rounds(world, &race, |round, h| {
        let id = "x1";
        h[0].recoveries.begin(id, &repo(), "op", 10).unwrap();
        let out = race_with(&Race { threads: 2, ..race }, |i| {
            let s = at(h, i);
            if i == 0 {
                for n in 1..=STEPS {
                    s.recoveries.begin_step(id, n, "step", 11).unwrap();
                    s.recoveries.end_step(id, n, "ok", "", 12).unwrap();
                }
                s.recoveries.end(id, "recovered", 13).unwrap();
                Vec::new()
            } else {
                let mut bad = Vec::new();
                for _ in 0..2000 {
                    let got = s.recoveries.get(id).unwrap().unwrap();
                    let recent = s.recoveries.recent(&repo(), 5).unwrap();
                    if !consistent(&got) {
                        bad.push(got.clone());
                    }
                    if let Some(r) = recent.first()
                        && !consistent(r)
                    {
                        bad.push(r.clone());
                    }
                    if got.outcome.is_some() {
                        break;
                    }
                    std::thread::yield_now();
                }
                bad
            }
        });
        if !out[1].is_empty() {
            fail(
                OP,
                &race,
                round,
                "every read shows steps 1..m in order, ended but the last, and a finished run whole",
                &out[1][0],
            );
        }
    });
}

/// **The orders** (R-2, T2.10). Records go in in an order that is not the documented one; every listing that has an order comes back in it:
/// stages (`expired`, `all`: stage id), deliveries (`non_final`: created, then id; `all`: id), repositories (`creating`, `known_ids`: repository
/// id), key events (recorded, key id), recovery runs (`recent`: newest first, steps by number).
pub fn listings_come_in_their_documented_order(world: &dyn World) {
    let h = world.fresh(1);
    let h = &h[0];
    let limits = StageLimits {
        per_principal: 100,
        total_bytes: 1 << 40,
    };
    for id in ["s3", "s1", "s2"] {
        assert_eq!(
            h.stages.put(stage(id, "alice", 1, 50), limits).unwrap(),
            Put::Kept
        );
    }
    let ids = |v: Vec<StageRecord>| v.into_iter().map(|r| r.stage_id).collect::<Vec<_>>();
    assert_eq!(
        ids(h.stages.all().unwrap()),
        ["s1", "s2", "s3"],
        "stages: all"
    );
    assert_eq!(
        ids(h.stages.expired(60).unwrap()),
        ["s1", "s2", "s3"],
        "stages: expired"
    );

    for (id, repo, created) in [("d3", "r3", 5), ("d1", "r1", 10), ("d2", "r2", 10)] {
        let mut d = delivery(id, repo, "alice", 1);
        d.created_at = created;
        assert_eq!(h.deliveries.start(d, limits).unwrap(), Start::Started);
    }
    let dids = |v: Vec<DeliveryRecord>| v.into_iter().map(|r| r.delivery_id).collect::<Vec<_>>();
    assert_eq!(
        dids(h.deliveries.non_final().unwrap()),
        ["d3", "d1", "d2"],
        "deliveries: non_final"
    );
    assert_eq!(
        dids(h.deliveries.all().unwrap()),
        ["d1", "d2", "d3"],
        "deliveries: all"
    );

    let owner = alice();
    for (id, name) in [("c", "zeta"), ("a", "mid"), ("b", "alpha")] {
        assert!(matches!(
            h.repositories
                .reserve(repository(id, &owner, name), None)
                .unwrap(),
            Reservation::Reserved
        ));
    }
    let rids = |v: Vec<RepositoryRecord>| {
        v.into_iter()
            .map(|r| r.repo_id.as_str().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        rids(h.repositories.creating().unwrap()),
        ["a", "b", "c"],
        "repositories: creating"
    );
    let known: Vec<_> = h
        .repositories
        .known_ids()
        .unwrap()
        .iter()
        .map(|r| r.as_str().to_owned())
        .collect();
    assert_eq!(known, ["a", "b", "c"], "repositories: known_ids");
    for id in ["c", "a", "b"] {
        h.repositories.mark_ready(&RepoId::new(id), &[]).unwrap();
    }

    let r = RepoId::new("a");
    for (n, (tag, at)) in [("k2", 30), ("k1", 20), ("k3", 20)].into_iter().enumerate() {
        let mut e = key_event(&r, tag, n as u64 + 1);
        e.recorded_at = at;
        assert!(h.key_events.record(&e).unwrap());
    }
    let kids: Vec<_> = h
        .key_events
        .events(&r)
        .unwrap()
        .into_iter()
        .map(|e| e.key_id)
        .collect();
    assert_eq!(kids, ["k1-2", "k3-3", "k2-1"], "key events");

    for (id, at) in [("x-a", 10), ("x-c", 30), ("x-b", 30)] {
        h.recoveries.begin(id, &r, "op", at).unwrap();
    }
    h.recoveries.begin_step("x-a", 2, "second", 11).unwrap();
    h.recoveries.begin_step("x-a", 1, "first", 11).unwrap();
    let recent = h.recoveries.recent(&r, 10).unwrap();
    let rec: Vec<_> = recent.iter().map(|r| r.recovery_id.as_str()).collect();
    assert_eq!(rec, ["x-c", "x-b", "x-a"], "recovery: recent");
    let steps: Vec<_> = recent[2].steps.iter().map(|s| s.seq).collect();
    assert_eq!(steps, [1, 2], "recovery: steps by number");
}

/// Every race of the suite, one way: what an engine's test calls for each of [`Way::Threads`] and [`Way::TwoHandles`].
pub fn run_all(world: &dyn World, way: Way) {
    let race = Race::new(way);
    i1_one_delivery_in_flight_per_repository(world, race);
    i2_one_open_intent_per_artifact(world, race);
    one_artifact_is_one_revision(world, race);
    i4_revisions_are_numbered_once_each(world, race);
    leave_open_is_won_by_exactly_one(world, race);
    a_push_and_a_close_that_expects_no_revision_have_one_winner(world, race);
    racers_for_one_artifact_share_one_intent(world, race);
    pushes_to_one_proposal_are_all_recorded_and_numbered_once(world, race);
    an_intent_is_abandoned_once_and_a_record_races_it_safely(world, race);
    a_decision_is_never_recorded_after_the_close(world, race);
    racing_moderators_make_one_log_entry(world, race);
    decisions_on_answers_each_pair_once_in_order(world, race);
    decisions_on_is_one_snapshot(world, race);
    usage_is_one_snapshot(world, race);
    creations_of_one_name_have_one_winner(world, race);
    creations_for_the_owners_last_place_have_one_winner(world, race);
    mark_ready_is_once_and_brings_one_set_of_key_events(world, race);
    a_repository_seen_ready_is_seen_with_its_key_events(world, race);
    racing_grants_leave_the_greatest_role(world, race);
    racing_bumps_are_told_different_values(world, race);
    racing_fills_of_one_repository_have_one_winner(world, race);
    racing_puts_for_a_principals_last_place_have_one_winner(world, race);
    racing_puts_for_the_last_of_the_budget_have_one_winner(world, race);
    racing_claims_of_one_stage_have_one_winner(world, race);
    a_claim_and_a_sweep_at_the_edge_of_the_expiry_have_one_winner(world, race);
    racing_advances_of_one_delivery_have_one_winner(world, race);
    racing_starts_for_a_principals_last_place_have_one_winner(world, race);
    a_recovery_run_is_read_as_one_snapshot(world, race);
    listings_come_in_their_documented_order(world);
}
