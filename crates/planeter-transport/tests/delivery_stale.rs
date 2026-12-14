//! **Nothing is removed on a stale answer** (IS-116; release 0.12.2). A delivery's directory can hold `previous`, the repository as it
//! was, and after a failed put-back it is the only copy of the live one. Only a completed install removes it. Each test puts the second
//! actor exactly where it matters (the engine's own named points, a store that errors, an obstacle in the window): no thread race and no
//! sleep. **Real prikk**; without one the tests print why and skip.

#[path = "support/archives.rs"]
mod archives;
#[path = "support/delivery_world.rs"]
mod world;

use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use planeter_core::HostingService;
use planeter_store::{
    Advance, ChangeStore, DeliveryRecord, DeliveryState, DeliveryStore, DeliveryUpdate, Owner,
    ProposalPolicy, RepoId, RepositoryRecord, RepositoryStore, StageLimits, Start, StoreError,
};
use planeter_transport::delivery::{DeliveryConfig, DeliveryError, DeliveryService};
use world::*;

type StoreResult<T> = Result<T, StoreError>;

macro_rules! need_prikk {
    () => {
        if !prikk_ok() {
            eprintln!("skipping: prikk is not on PATH");
            return;
        }
    };
}

/// A live repository made from H0 and a delivery of D1 to it, checked and accepted (`reported`).
fn reported(name: &str, hook: Option<Hook>) -> (Services, String) {
    let fx = fixtures();
    let base = scratch(name);
    create_live(&base, &fx.h0, &[&fx.m1, &fx.m2]);
    let s = open(&base, hook);
    let (id, report) = deliver(&s, &fx.d1).unwrap();
    assert!(report.is_acceptable(), "{report:?}");
    (s, id)
}

fn dir_of(s: &Services, id: &str) -> PathBuf {
    s.base.join("root/.deliveries").join(id)
}

fn state(s: &Services, id: &str) -> DeliveryState {
    s.deliveries.get(id).unwrap().unwrap().state
}

/// The hash of every file of the repository at `repo` (its `.prikk`), to say that two are the same repository.
fn prikk_tree(repo: &std::path::Path) -> Vec<(String, String)> {
    tree_files(repo)
}

// ------------------------------------------------------------------------------------------------ a second confirm

/// The first confirm, run from inside the second one's hook: it exchanges and then **stops** (a panic at `after_exchange`, as a task that
/// died there), and leaves `previous` for the next start and for an administrator.
struct SecondConfirm {
    services: Arc<OnceLock<(Arc<DeliveryService>, RepositoryRecord, String)>>,
    ran: Arc<AtomicBool>,
    after_first: Arc<dyn Fn() + Send + Sync>,
}

impl SecondConfirm {
    fn hook(self) -> Hook {
        let armed = Arc::new(AtomicBool::new(false));
        Arc::new(move |point: &str| {
            if point == "after_exchange" && armed.load(Ordering::SeqCst) {
                panic!("the first confirm stops here");
            }
            if point == "confirm_read"
                && let Some((delivery, record, id)) = self.services.get()
                && !self.ran.swap(true, Ordering::SeqCst)
            {
                armed.store(true, Ordering::SeqCst);
                let first =
                    catch_unwind(AssertUnwindSafe(|| delivery.confirm(&alice(), record, id)));
                assert!(first.is_err(), "the first confirm was to stop: {first:?}");
                armed.store(false, Ordering::SeqCst);
                (self.after_first)();
            }
        })
    }
}

fn second_confirm(name: &str, after_first: Arc<dyn Fn() + Send + Sync>, expect_clock: bool) {
    let services = Arc::new(OnceLock::new());
    let ran = Arc::new(AtomicBool::new(false));
    let hook = SecondConfirm {
        services: Arc::clone(&services),
        ran: Arc::clone(&ran),
        after_first,
    }
    .hook();
    let fx = fixtures();
    let base = scratch(name);
    create_live(&base, &fx.h0, &[&fx.m1, &fx.m2]);
    let mut s = open(&base, Some(hook.clone()));
    if expect_clock {
        // the same engine over a clock the test can move
        s = open_with_clock(&base, hook);
    }
    let (id, report) = deliver(&s, &fx.d1).unwrap();
    assert!(report.is_acceptable(), "{report:?}");
    let before = prikk_tree(&s.record.path);
    let dir = dir_of(&s, &id);
    assert!(
        services
            .set((Arc::clone(&s.delivery), s.record.clone(), id.clone()))
            .is_ok()
    );
    let second = s.delivery.confirm(&alice(), &s.record, &id);
    assert!(ran.load(Ordering::SeqCst), "the first confirm ran");
    assert!(
        dir.join("previous/.prikk").is_dir(),
        "the previous generation is still there ({second:?})"
    );
    assert_eq!(
        prikk_tree(&dir.join("previous")),
        before,
        "and it is the repository as it was"
    );
    assert!(
        matches!(
            second,
            Err(DeliveryError::NotConfirmable(DeliveryState::Confirmed))
        ),
        "{second:?}"
    );
    assert_eq!(state(&s, &id), DeliveryState::Confirmed);
}

#[test]
fn a_second_confirm_that_read_reported_before_the_first_stopped_removes_nothing() {
    need_prikk!();
    second_confirm("stale-second", Arc::new(|| {}), false);
}

static CLOCK_AHEAD: AtomicU64 = AtomicU64::new(0);

fn shifted_clock() -> u64 {
    real_clock() + CLOCK_AHEAD.load(Ordering::SeqCst)
}

/// [`open`], with the delivery engine on [`shifted_clock`] (the other services keep the real one).
fn open_with_clock(base: &std::path::Path, hook: Hook) -> Services {
    let mut s = open(base, None);
    let delivery = DeliveryService::new(
        s.hosting.clone(),
        s.deliveries.clone() as Arc<dyn DeliveryStore>,
        s.changes.clone() as Arc<dyn ChangeStore>,
        s.artifacts.clone(),
        s.export.clone(),
        s.leases.clone(),
        s.metrics.clone(),
        DeliveryConfig::default(),
    )
    .unwrap()
    .with_clock(shifted_clock)
    .with_failpoint(hook);
    s.delivery = Arc::new(delivery);
    s
}

#[test]
fn a_second_confirm_past_the_stages_life_removes_nothing() {
    need_prikk!();
    let past = DeliveryConfig::default().stage_ttl.as_secs() + 60;
    second_confirm(
        "stale-expired",
        Arc::new(move || CLOCK_AHEAD.store(past, Ordering::SeqCst)),
        true,
    );
}

// ------------------------------------------------------------------------------------------------ both renames fail

#[test]
fn when_neither_rename_works_nothing_is_removed_and_the_next_start_completes() {
    need_prikk!();
    let live: Arc<Mutex<Option<PathBuf>>> = Arc::default();
    let at = Arc::clone(&live);
    // In the window the live directory is gone: something is put there that neither rename can replace.
    let hook: Hook = Arc::new(move |point: &str| {
        if point == "between_renames" {
            let live = at.lock().unwrap().clone().unwrap();
            fs::create_dir_all(live.join("in-the-way")).unwrap();
        }
    });
    let (s, id) = reported("stale-window", Some(hook));
    *live.lock().unwrap() = Some(s.record.path.clone());
    let before = prikk_tree(&s.record.path);
    let dir = dir_of(&s, &id);

    let answer = s.delivery.confirm(&alice(), &s.record, &id);
    assert!(
        dir.join("previous/.prikk").is_dir(),
        "the only copy of the live repository is still there ({answer:?})"
    );
    assert_eq!(prikk_tree(&dir.join("previous")), before);
    assert!(
        dir.join("repo/.prikk").is_dir(),
        "and so is the stage ({answer:?})"
    );
    assert!(
        matches!(&answer, Err(DeliveryError::Incomplete { delivery_id }) if delivery_id == &id),
        "{answer:?}"
    );
    assert_eq!(state(&s, &id), DeliveryState::Confirmed);
    assert!(
        s.changes
            .repo_flags(&s.record.repo_id)
            .unwrap()
            .needs_recovery
    );
    let view = s.delivery.view(&alice(), &id).unwrap();
    assert!(
        view.needs_recovery,
        "the delivery says it needs recovery: {view:?}"
    );

    // The obstacle is taken away; a restart completes the delivery from its intent.
    fs::remove_dir_all(&s.record.path).unwrap();
    let base = s.base.clone();
    drop(s);
    let s = open(&base, None);
    let report = s.delivery.reconcile_at_start();
    assert_eq!(report.completed, vec![id.clone()], "{report:?}");
    assert_eq!(state(&s, &id), DeliveryState::Done);
    assert!(s.record.path.join(".prikk").is_dir());
    assert!(!dir.exists(), "a completed install removes its directory");
    assert!(
        !s.changes
            .repo_flags(&s.record.repo_id)
            .unwrap()
            .needs_recovery
    );
}

// ------------------------------------------------------------------------------------------------ an error is not an absence

/// A repository store that cannot read.
struct Unreadable;

fn down<T>() -> StoreResult<T> {
    Err(StoreError::Backend("the database cannot be read".into()))
}

impl RepositoryStore for Unreadable {
    fn create(&self, _: RepositoryRecord) -> StoreResult<()> {
        down()
    }
    fn get(&self, _: &RepoId) -> StoreResult<Option<RepositoryRecord>> {
        down()
    }
    fn resolve(&self, _: &Owner, _: &str) -> StoreResult<Option<RepoId>> {
        down()
    }
    fn rename(&self, _: &RepoId, _: Owner, _: String) -> StoreResult<()> {
        down()
    }
    fn set_prikk_format_version(&self, _: &RepoId, _: String) -> StoreResult<()> {
        down()
    }
    fn set_proposals(&self, _: &RepoId, _: ProposalPolicy) -> StoreResult<()> {
        down()
    }
    fn delete(&self, _: &RepoId) -> StoreResult<()> {
        down()
    }
    fn list_by_owner(&self, _: &Owner) -> StoreResult<Vec<RepositoryRecord>> {
        down()
    }
    fn reserve(
        &self,
        _: RepositoryRecord,
        _: Option<u64>,
    ) -> StoreResult<planeter_store::Reservation> {
        down()
    }
    fn mark_ready(&self, _: &RepoId, _: &[planeter_store::KeyEvent]) -> StoreResult<()> {
        down()
    }
    fn creating(&self) -> StoreResult<Vec<RepositoryRecord>> {
        down()
    }
    fn known_ids(&self) -> StoreResult<Vec<RepoId>> {
        down()
    }
    fn count_owned(&self, _: &Owner) -> StoreResult<u64> {
        down()
    }
}

fn engine_over(
    s: &Services,
    hosting: Arc<HostingService>,
    deliveries: Arc<dyn DeliveryStore>,
) -> DeliveryService {
    DeliveryService::new(
        hosting,
        deliveries,
        s.changes.clone() as Arc<dyn ChangeStore>,
        s.artifacts.clone(),
        s.export.clone(),
        s.leases.clone(),
        s.metrics.clone(),
        DeliveryConfig::default(),
    )
    .unwrap()
}

#[test]
fn a_start_that_cannot_read_the_repository_leaves_the_row_and_its_directory() {
    need_prikk!();
    // a confirm that dies in the window: the live directory is `previous` and the stage waits
    let hook: Hook = Arc::new(|point: &str| {
        if point == "between_renames" {
            panic!("killed in the window");
        }
    });
    let (s, id) = reported("stale-record", Some(hook));
    let died = catch_unwind(AssertUnwindSafe(|| {
        s.delivery.confirm(&alice(), &s.record, &id)
    }));
    assert!(died.is_err());
    let dir = dir_of(&s, &id);
    let row = s.deliveries.get(&id).unwrap().unwrap();
    assert_eq!(row.state, DeliveryState::Confirmed);

    let blind = Arc::new(HostingService::new(
        s.base.join("root"),
        Arc::new(Unreadable) as Arc<dyn RepositoryStore>,
    ));
    let out = engine_over(&s, blind, s.deliveries.clone()).reconcile_at_start();
    assert!(dir.join("previous/.prikk").is_dir(), "{out:?}");
    assert!(dir.join("repo/.prikk").is_dir(), "{out:?}");
    assert_eq!(s.deliveries.get(&id).unwrap().unwrap(), row, "{out:?}");
    assert_eq!(out.left, vec![id.clone()], "{out:?}");
    assert!(
        s.changes
            .repo_flags(&s.record.repo_id)
            .unwrap()
            .needs_recovery,
        "an install had begun"
    );

    // a start that can read completes it
    let base = s.base.clone();
    drop(s);
    let s = open(&base, None);
    let out = s.delivery.reconcile_at_start();
    assert_eq!(out.completed, vec![id.clone()], "{out:?}");
    assert!(s.record.path.join(".prikk").is_dir());
}

/// A delivery store whose second listing of the unfinished deliveries fails: the start's own loop reads them, its sweep cannot.
struct ListsOnce {
    inner: Arc<dyn DeliveryStore>,
    listings: AtomicUsize,
}

impl DeliveryStore for ListsOnce {
    fn start(&self, record: DeliveryRecord, limits: StageLimits) -> StoreResult<Start> {
        self.inner.start(record, limits)
    }
    fn get(&self, id: &str) -> StoreResult<Option<DeliveryRecord>> {
        self.inner.get(id)
    }
    fn set_archive(&self, id: &str, digest: &str, bytes: u64) -> StoreResult<bool> {
        self.inner.set_archive(id, digest, bytes)
    }
    fn advance(
        &self,
        id: &str,
        from: DeliveryState,
        to: DeliveryState,
        update: DeliveryUpdate,
        now: u64,
    ) -> StoreResult<Advance> {
        self.inner.advance(id, from, to, update, now)
    }
    fn non_final(&self) -> StoreResult<Vec<DeliveryRecord>> {
        if self.listings.fetch_add(1, Ordering::SeqCst) == 0 {
            self.inner.non_final()
        } else {
            down()
        }
    }
    fn in_flight(&self, repo_id: &RepoId) -> StoreResult<Option<DeliveryRecord>> {
        self.inner.in_flight(repo_id)
    }
    fn last_done(&self, repo_id: &RepoId) -> StoreResult<Option<DeliveryRecord>> {
        self.inner.last_done(repo_id)
    }
    fn all(&self) -> StoreResult<Vec<DeliveryRecord>> {
        self.inner.all()
    }
}

#[test]
fn a_start_that_cannot_list_the_deliveries_sweeps_nothing() {
    need_prikk!();
    let base = scratch("stale-sweep");
    let fx = fixtures();
    create_live(&base, &fx.h0, &[&fx.m1, &fx.m2]);
    let s = open(&base, None);
    // a directory that looks like a delivery's and that no row owns: a start that can list removes it
    let orphan = s
        .base
        .join("root/.deliveries")
        .join(format!("dl-{}", "0".repeat(24)));
    fs::create_dir_all(orphan.join("in")).unwrap();
    let lists_once = Arc::new(ListsOnce {
        inner: s.deliveries.clone(),
        listings: AtomicUsize::new(0),
    });
    let out = engine_over(&s, s.hosting.clone(), lists_once.clone()).reconcile_at_start();
    assert_eq!(lists_once.listings.load(Ordering::SeqCst), 2);
    assert!(orphan.is_dir(), "{out:?}");
    assert!(out.swept.is_empty(), "{out:?}");

    let out = s.delivery.reconcile_at_start();
    assert_eq!(out.swept.len(), 1, "{out:?}");
    assert!(!orphan.exists());
}
