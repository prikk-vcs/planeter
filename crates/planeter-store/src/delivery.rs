//! Deliveries of a maintainer's repository archive to a hosted repository (RFC 008, landing by delivery): the records of the
//! **delivery engine** (`planeter-transport::delivery`).
//!
//! A delivery is staged (the archive is verified in a scratch repository and the written rule is applied), reported to the maintainer,
//! confirmed, exchanged for the live repository and finished. **Every step that moves anything is preceded by its state here**, so a
//! restart knows what was done: the state is the *intent* (RFC 008 D-7).
//!
//! ```text
//!  staged ──► reported ──► confirmed ──► exchanged ──► reaccepting ──► done
//!    │           │            │             │              │
//!    └───────────┴────────────┴─────────────┴──────────────┴──► failed        (a refusal, or a failure that is never rolled back)
//!    └──► abandoned (a confirm that never exchanged, found at start; a stage nobody confirmed)      expired (the stage's day is over)
//! ```
//!
//! **At most one delivery per repository is in a non-final state** (a partial unique index, and the same check inside the transaction
//! of the in-memory store): a second `start` is refused as `RepoBusy`. Transitions go through [`transition`], which refuses an illegal
//! one, and are compare-and-set on the state the caller saw. The table is created idempotently; no existing table changes.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::model::RepoId;
use crate::stage::StageLimits;
use crate::store::{Result, StoreError};

/// Where a delivery is in its life (see the module documentation for the order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeliveryState {
    /// The archive is uploaded and being verified in the stage.
    Staged,
    /// The report exists: acceptable (waiting for the confirmation) — a refusal is `Failed` with its reason.
    Reported,
    /// The confirmation holds the write lease and has written its intent; nothing has moved yet.
    Confirmed,
    /// The stage and the live repository were exchanged.
    Exchanged,
    /// The open proposals' retained artifacts are being accepted again.
    Reaccepting,
    /// Finished: the repository is the delivered one and the previous generation is gone.
    Done,
    /// Refused by the rule, or failed (the reason says which).
    Failed,
    /// Never confirmed, or a confirmation that never moved anything: the stage was discarded.
    Abandoned,
    /// The stage's day was over.
    Expired,
}

impl DeliveryState {
    pub fn as_str(self) -> &'static str {
        match self {
            DeliveryState::Staged => "staged",
            DeliveryState::Reported => "reported",
            DeliveryState::Confirmed => "confirmed",
            DeliveryState::Exchanged => "exchanged",
            DeliveryState::Reaccepting => "reaccepting",
            DeliveryState::Done => "done",
            DeliveryState::Failed => "failed",
            DeliveryState::Abandoned => "abandoned",
            DeliveryState::Expired => "expired",
        }
    }

    pub fn parse(text: &str) -> Result<Self> {
        Ok(match text {
            "staged" => DeliveryState::Staged,
            "reported" => DeliveryState::Reported,
            "confirmed" => DeliveryState::Confirmed,
            "exchanged" => DeliveryState::Exchanged,
            "reaccepting" => DeliveryState::Reaccepting,
            "done" => DeliveryState::Done,
            "failed" => DeliveryState::Failed,
            "abandoned" => DeliveryState::Abandoned,
            "expired" => DeliveryState::Expired,
            other => {
                return Err(StoreError::Backend(format!("bad delivery state {other:?}")));
            }
        })
    }

    /// No transition leaves a final state.
    pub fn is_final(self) -> bool {
        matches!(
            self,
            DeliveryState::Done
                | DeliveryState::Failed
                | DeliveryState::Abandoned
                | DeliveryState::Expired
        )
    }

    /// Every state, in the order of the diagram (for tests and the metrics).
    pub const ALL: [DeliveryState; 9] = [
        DeliveryState::Staged,
        DeliveryState::Reported,
        DeliveryState::Confirmed,
        DeliveryState::Exchanged,
        DeliveryState::Reaccepting,
        DeliveryState::Done,
        DeliveryState::Failed,
        DeliveryState::Abandoned,
        DeliveryState::Expired,
    ];
}

/// Why a transition was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionError {
    /// There is no such delivery.
    NotFound,
    /// The diagram has no such step.
    Illegal {
        from: DeliveryState,
        to: DeliveryState,
    },
    /// The delivery is not in the state the caller saw (someone else moved it).
    Changed { actual: DeliveryState },
}

/// The one function that decides whether a step is allowed.
pub fn transition(
    from: DeliveryState,
    to: DeliveryState,
) -> std::result::Result<(), TransitionError> {
    use DeliveryState as S;
    let ok = matches!(
        (from, to),
        (
            S::Staged,
            S::Reported | S::Failed | S::Abandoned | S::Expired
        ) | (
            S::Reported,
            S::Confirmed | S::Failed | S::Abandoned | S::Expired
        ) | (S::Confirmed, S::Exchanged | S::Failed | S::Abandoned)
            | (S::Exchanged, S::Reaccepting | S::Failed)
            | (S::Reaccepting, S::Done | S::Failed)
    );
    if ok {
        Ok(())
    } else {
        Err(TransitionError::Illegal { from, to })
    }
}

/// One delivery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryRecord {
    /// `dl-` and 24 hexadecimal characters.
    pub delivery_id: String,
    pub repo_id: RepoId,
    /// The user who started it: the only one who may confirm it.
    pub principal: String,
    pub state: DeliveryState,
    /// SHA-256 of the staged archive (the confirmation checks the file against it).
    pub archive_digest: String,
    pub archive_bytes: u64,
    /// The directory's **name** under the repositories' `.deliveries` directory (never a path).
    pub stage_dir: String,
    /// The live `heads/main` tip block id when the delivery was reported, and the staged one.
    pub old_tip: Option<String>,
    pub new_tip: Option<String>,
    /// The closed report of RFC 008 D-5, serialised by the transport. Opaque here.
    pub report_json: Option<String>,
    /// The closed reason when `Failed` (or a note when `Abandoned`).
    pub reason: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
    pub finished_at: Option<u64>,
}

/// What a transition may set besides the state.
#[derive(Debug, Clone, Default)]
pub struct DeliveryUpdate {
    pub old_tip: Option<String>,
    pub new_tip: Option<String>,
    pub report_json: Option<String>,
    pub reason: Option<String>,
}

/// Why a delivery was not started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartRefusal {
    /// The repository already has a delivery in a non-final state.
    RepoBusy,
    /// The principal already has [`StageLimits::per_principal`] deliveries in a non-final state.
    TooManyForPrincipal { limit: u32 },
    /// The non-final deliveries would hold more than [`StageLimits::total_bytes`].
    BudgetExceeded { limit: u64 },
    /// A delivery with this id exists (a collision of random ids).
    IdTaken,
}

/// Persistence of [`DeliveryRecord`]s.
pub trait DeliveryStore: Send + Sync {
    /// Keep a new delivery (state `Staged`) if the repository has none in flight and it fits under `limits`; the checks and the
    /// insert are one step.
    fn start(
        &self,
        record: DeliveryRecord,
        limits: StageLimits,
    ) -> Result<std::result::Result<(), StartRefusal>>;

    fn get(&self, delivery_id: &str) -> Result<Option<DeliveryRecord>>;

    /// Record what the upload turned out to be (its digest and size), while the delivery is `Staged`. `false` when it is not.
    fn set_archive(&self, delivery_id: &str, digest: &str, bytes: u64) -> Result<bool>;

    /// Move a delivery from `from` to `to` (compare-and-set; [`transition`] decides legality) and set what `update` carries.
    /// `finished_at` is set when `to` is final.
    fn advance(
        &self,
        delivery_id: &str,
        from: DeliveryState,
        to: DeliveryState,
        update: DeliveryUpdate,
        now: u64,
    ) -> Result<std::result::Result<DeliveryRecord, TransitionError>>;

    /// Every delivery not in a final state, oldest first.
    fn non_final(&self) -> Result<Vec<DeliveryRecord>>;

    /// The non-final delivery of a repository, if any.
    fn in_flight(&self, repo_id: &RepoId) -> Result<Option<DeliveryRecord>>;

    /// The last delivery of the repository that finished `Done` (who, when, old and new tip), for the repository page.
    fn last_done(&self, repo_id: &RepoId) -> Result<Option<DeliveryRecord>>;

    /// Every delivery (tests and the sweep), in id order.
    fn all(&self) -> Result<Vec<DeliveryRecord>>;
}

pub fn refusal(
    rows: &[DeliveryRecord],
    new: &DeliveryRecord,
    limits: StageLimits,
) -> Option<StartRefusal> {
    if rows.iter().any(|r| r.delivery_id == new.delivery_id) {
        return Some(StartRefusal::IdTaken);
    }
    let live: Vec<&DeliveryRecord> = rows.iter().filter(|r| !r.state.is_final()).collect();
    if live.iter().any(|r| r.repo_id == new.repo_id) {
        return Some(StartRefusal::RepoBusy);
    }
    let mine = live.iter().filter(|r| r.principal == new.principal).count();
    if mine as u64 >= u64::from(limits.per_principal) {
        return Some(StartRefusal::TooManyForPrincipal {
            limit: limits.per_principal,
        });
    }
    let held: u64 = live.iter().map(|r| r.archive_bytes).sum();
    if held.saturating_add(new.archive_bytes) > limits.total_bytes {
        return Some(StartRefusal::BudgetExceeded {
            limit: limits.total_bytes,
        });
    }
    None
}

pub fn applied(
    mut row: DeliveryRecord,
    to: DeliveryState,
    update: DeliveryUpdate,
    now: u64,
) -> DeliveryRecord {
    row.state = to;
    row.updated_at = now;
    if to.is_final() {
        row.finished_at = Some(now);
    }
    if update.old_tip.is_some() {
        row.old_tip = update.old_tip;
    }
    if update.new_tip.is_some() {
        row.new_tip = update.new_tip;
    }
    if update.report_json.is_some() {
        row.report_json = update.report_json;
    }
    if update.reason.is_some() {
        row.reason = update.reason;
    }
    row
}

// ---------------------------------------------------------------------------------------------------- in memory

/// An in-memory [`DeliveryStore`] (tests and development).
#[derive(Default)]
pub struct InMemoryDeliveryStore {
    rows: Mutex<HashMap<String, DeliveryRecord>>,
}

impl InMemoryDeliveryStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, HashMap<String, DeliveryRecord>>> {
        self.rows
            .lock()
            .map_err(|_| StoreError::Backend("delivery store lock poisoned".to_owned()))
    }
}

impl DeliveryStore for InMemoryDeliveryStore {
    fn start(
        &self,
        record: DeliveryRecord,
        limits: StageLimits,
    ) -> Result<std::result::Result<(), StartRefusal>> {
        let mut rows = self.lock()?;
        let all: Vec<DeliveryRecord> = rows.values().cloned().collect();
        if let Some(r) = refusal(&all, &record, limits) {
            return Ok(Err(r));
        }
        rows.insert(record.delivery_id.clone(), record);
        Ok(Ok(()))
    }

    fn get(&self, delivery_id: &str) -> Result<Option<DeliveryRecord>> {
        Ok(self.lock()?.get(delivery_id).cloned())
    }

    fn set_archive(&self, delivery_id: &str, digest: &str, bytes: u64) -> Result<bool> {
        let mut rows = self.lock()?;
        match rows
            .get_mut(delivery_id)
            .filter(|r| r.state == DeliveryState::Staged)
        {
            Some(r) => {
                r.archive_digest = digest.to_owned();
                r.archive_bytes = bytes;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    fn advance(
        &self,
        delivery_id: &str,
        from: DeliveryState,
        to: DeliveryState,
        update: DeliveryUpdate,
        now: u64,
    ) -> Result<std::result::Result<DeliveryRecord, TransitionError>> {
        let mut rows = self.lock()?;
        let Some(row) = rows.get(delivery_id).cloned() else {
            return Ok(Err(TransitionError::NotFound));
        };
        if row.state != from {
            return Ok(Err(TransitionError::Changed { actual: row.state }));
        }
        if let Err(e) = transition(from, to) {
            return Ok(Err(e));
        }
        let next = applied(row, to, update, now);
        rows.insert(delivery_id.to_owned(), next.clone());
        Ok(Ok(next))
    }

    fn non_final(&self) -> Result<Vec<DeliveryRecord>> {
        let mut out: Vec<DeliveryRecord> = self
            .lock()?
            .values()
            .filter(|r| !r.state.is_final())
            .cloned()
            .collect();
        out.sort_by(|a, b| (a.created_at, &a.delivery_id).cmp(&(b.created_at, &b.delivery_id)));
        Ok(out)
    }

    fn in_flight(&self, repo_id: &RepoId) -> Result<Option<DeliveryRecord>> {
        Ok(self
            .lock()?
            .values()
            .find(|r| &r.repo_id == repo_id && !r.state.is_final())
            .cloned())
    }

    fn last_done(&self, repo_id: &RepoId) -> Result<Option<DeliveryRecord>> {
        Ok(self
            .lock()?
            .values()
            .filter(|r| &r.repo_id == repo_id && r.state == DeliveryState::Done)
            .max_by_key(|r| (r.finished_at, r.delivery_id.clone()))
            .cloned())
    }

    fn all(&self) -> Result<Vec<DeliveryRecord>> {
        let mut out: Vec<DeliveryRecord> = self.lock()?.values().cloned().collect();
        out.sort_by(|a, b| a.delivery_id.cmp(&b.delivery_id));
        Ok(out)
    }
}
