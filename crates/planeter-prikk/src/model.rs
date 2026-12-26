//! Typed models of prikk's `--format json` output (RFC 001 D-2 / PKI-4).
//!
//! Modeled on prikk 0.43.0's hand-written JSON (verified against prikk source). Every document is a
//! top-level object whose first field is a `schema_version` string; the driver (T3) checks it. Unknown
//! *fields* are ignored (serde default — forward-compatible); unknown enum *variants* error and are
//! caught by the version pin (RFC 001 D-3 / PK-18: pre-1.0 JSON may drift, so planeter pins the prikk
//! version it drives).

use serde::Deserialize;

// ----------------------------------------------------------------------------
// Shared unions
// ----------------------------------------------------------------------------

/// A path in an operation: either resolved to a path, or an unresolved node id.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum PathRef {
    Resolved { path: String },
    Unresolved { unresolved_node_id: String },
}

/// Blob content as `show` reports it (tagged by inner `kind`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum BlobContent {
    Text { text: String },
    Binary { blob_id: String, size: u64 },
    Unavailable { blob_id: String },
}

// ----------------------------------------------------------------------------
// `log` — schema_version "log-report-v1"
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LogReport {
    pub schema_version: String,
    pub repository: String,
    #[serde(rename = "ref")]
    pub ref_name: String,
    pub current_branch: Option<String>,
    pub blocks: Vec<LogBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LogBlock {
    pub block_id: String,
    pub ref_state_id: String,
    pub update_seq: u64,
    /// Debug rendering of prikk's block kind: `Root` | `Normal` | `Merge` | `Repair` | `Import`.
    /// Kept as a string (open vocabulary; robust to prikk adding kinds pre-1.0).
    pub kind: String,
    pub rollback_block: bool,
    pub parent_count: u64,
    pub patch_count: u64,
    pub rollback_patch_count: u64,
    pub required_attestation_count: u64,
    pub patch_messages: Vec<PatchMessage>,
    pub previous_ref_state_id: Option<String>,
    /// The key ids that sealed this block (RFC 008: the stage's rule reads the tip's sealers). Empty when the report has none.
    #[serde(default)]
    pub sealed_by: Vec<String>,
    /// The blocks this one continues. Empty when the report has none.
    #[serde(default)]
    pub parent_block_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PatchMessage {
    pub patch_id: String,
    pub message: String,
}

// ----------------------------------------------------------------------------
// `show` — schema_version "show-report-v1"
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ShowReport {
    pub schema_version: String,
    pub patches: Vec<ShowPatch>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ShowPatch {
    pub patch_id: String,
    /// `true` = committed but unsealed (queued).
    pub queued: bool,
    pub operations: Vec<Operation>,
}

/// A `show` operation. `kind` is the top-level operation kind (same kebab vocabulary as `content`'s
/// tag); `content` is the tagged detail.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Operation {
    pub kind: String,
    pub paths: Vec<PathRef>,
    pub content: OperationContent,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum OperationContent {
    CreateFile {
        content: BlobContent,
        mode: u32,
    },
    DeleteNode {
        preimage: DeletePreimage,
    },
    EditText {
        old_span_text: String,
        replacement_text: String,
    },
    ReplaceBinary {
        old: BlobContent,
        new: BlobContent,
    },
    RenamePath {
        author_key_id: String,
    },
    ChangePerm {
        old_mode: u32,
        new_mode: u32,
    },
    CreateSymlink {
        target: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum DeletePreimage {
    File { content: BlobContent },
    Symlink { old_target: String },
}

// ----------------------------------------------------------------------------
// `verify` — schema_version "verify-report-v1"
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct VerifyReport {
    pub schema_version: String,
    pub verdict: Verdict,
    pub active_sessions: ActiveSessions,
    pub stages: Vec<Stage>,
    /// prikk 0.54.0 (PK-70): the objects nothing in the repository reaches any more (after `received remove`), a **warning**:
    /// their publication trust is not checked, the bytes stay, and `verify` still exits 0 on this alone. A 0.53-style report has
    /// no such array (`default`: empty). **Recorded, not shown**: the verification page's verdict stays `verdict.ok`.
    #[serde(default)]
    pub unreached_objects: Vec<UnreachedObject>,
    /// RFC 008: who sealed each block (`block_seals`) and the publication-trust findings, as `verify --format json` prints them.
    /// Empty when the report has none.
    #[serde(default)]
    pub block_seals: Vec<BlockSeal>,
    #[serde(default)]
    pub publication_trust_issues: Vec<serde_json::Value>,
    /// prikk 0.60.0 (RFC 172, design D): **history received under a key this repository has not adopted**. It is *not verified*, and `verify` says
    /// so here and **exits 0** (it did on 0.58.0 and 0.59.0 as a failed `publication-trust` condition, exit 1). The array is always present on
    /// 0.60.0, the floor (empty when there is none); it was absent on 0.58.0 and 0.59.0, which are no longer supported. **`default` stays** (a later prikk could omit an
    /// empty array: cheap, and the model is tolerant): absent reads as empty, which is what "nothing received" means. Each item is
    /// `{code, key_id, message, object_id, object_type}`; the items are kept as they came, and [`VerifyReport::received_unadopted_notes`] reads the
    /// two fields a page may show. **Never an item of `publication_trust_issues`**, which keeps its meaning (every item blocks).
    #[serde(default)]
    pub received_unadopted: Vec<serde_json::Value>,
    /// prikk 0.66.0 (PK-110, IS-115): **history signed by a key that was removed, reached only through branches a trusted key closed**. prikk
    /// sets it aside (it stays readable, writers refuse to build on it) and the verification **passes**: `verify` exits 0 and `verdict.ok` is
    /// true. The array is always present from 0.66.0 on (empty when there is none), so on the floor (0.70.0) it always is; `default` stays
    /// (cheap, and the model is tolerant): absent reads as empty. Each item is `{code, key_id, message, object_id, object_type, ref_name}`
    /// and is **one object** (a block, a ref-state or a ref-update) of **one** closed branch (`ref_name`), so a branch with six objects has six
    /// items; the items are kept as they came, and [`VerifyReport::closed_branch_set_aside_notes`] reads what a page may show.
    /// **Never an item of `publication_trust_issues`** (that is empty on this alone).
    #[serde(default)]
    pub closed_branch_set_aside: Vec<serde_json::Value>,
}

/// What a page may show of one `closed_branch_set_aside` item: the key id, the closed branch and prikk's own sentence. All three are prikk's
/// text, kept as it came; an item without a string field gets an empty one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetAsideNote {
    pub key_id: String,
    pub ref_name: String,
    pub message: String,
}

/// What a page may show of one `received_unadopted` item: the key id and prikk's own sentence (it says the history is not verified and what to
/// do about it). Both are prikk's text, kept as it came; an item without a string field gets an empty one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedUnadoptedNote {
    pub key_id: String,
    pub message: String,
}

/// The id prikk 0.58.0 and 0.59.0 gave, as a failed condition, to what 0.60.0 reports as `received_unadopted`.
pub const PUBLICATION_TRUST_CONDITION: &str = "publication-trust";

/// One block and the keys that sealed it (`verify --format json`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BlockSeal {
    pub block_id: String,
    #[serde(default)]
    pub sealed_by: Vec<String>,
}

impl VerifyReport {
    /// How many unreached objects prikk reported (the `unreached objects: N` line of the text report).
    pub fn unreached_count(&self) -> usize {
        self.unreached_objects.len()
    }

    /// The `received_unadopted` items, reduced to what a page may show (see [`ReceivedUnadoptedNote`]).
    pub fn received_unadopted_notes(&self) -> Vec<ReceivedUnadoptedNote> {
        let text = |v: &serde_json::Value, k: &str| {
            v.get(k)
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        self.received_unadopted
            .iter()
            .map(|v| ReceivedUnadoptedNote {
                key_id: text(v, "key_id"),
                message: text(v, "message"),
            })
            .collect()
    }

    /// The `closed_branch_set_aside` items, reduced to what a page may show (see [`SetAsideNote`]).
    pub fn closed_branch_set_aside_notes(&self) -> Vec<SetAsideNote> {
        let text = |v: &serde_json::Value, k: &str| {
            v.get(k)
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        self.closed_branch_set_aside
            .iter()
            .map(|v| SetAsideNote {
                key_id: text(v, "key_id"),
                ref_name: text(v, "ref_name"),
                message: text(v, "message"),
            })
            .collect()
    }

    /// **How many closed branches** the set-aside items belong to (the distinct `ref_name`s): the number the page's sentence counts. The items are
    /// one per object, so their number is [`VerifyReport::closed_branch_set_aside`]`.len()`, not this.
    pub fn closed_branch_set_aside_branches(&self) -> usize {
        self.closed_branch_set_aside
            .iter()
            .filter_map(|v| v.get("ref_name").and_then(serde_json::Value::as_str))
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    }

    /// **Whether repository creation may call this repository verified**: prikk's verdict is `ok` **and** nothing is received under an unadopted
    /// key. On 0.60.0 (the floor) the second part keeps what a person saw before the floor moved: history under a key left out is *not verified*
    /// (0.58.0 and 0.59.0, no longer supported, failed the verdict instead and the second part was always true there).
    pub fn verified_for_creation(&self) -> bool {
        self.verdict.ok && self.received_unadopted.is_empty()
    }

    /// The ids of the conditions that keep [`VerifyReport::verified_for_creation`] false: prikk's failed conditions, and **`publication-trust`
    /// for received history under an unadopted key** (the id 0.58.0 and 0.59.0 gave it, as a failed condition: the creation gate, the stage's
    /// `verify_failures` and the refusal's `conditions` name it as they did, so that what a person saw does not change with prikk's version).
    /// The sentence that says *why* is [`VerifyReport::received_unadopted_notes`], prikk's own words, shown apart from the conditions.
    pub fn failure_ids_for_creation(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .verdict
            .failed_conditions
            .iter()
            .map(|c| c.id.clone())
            .collect();
        if !self.received_unadopted.is_empty()
            && !ids.iter().any(|i| i == PUBLICATION_TRUST_CONDITION)
        {
            ids.push(PUBLICATION_TRUST_CONDITION.to_owned());
        }
        ids
    }
}

/// One object that nothing reaches (`verify-report-v1`, 0.54.0).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct UnreachedObject {
    pub object_id: String,
    pub object_type: UnreachedKind,
}

/// The type of an unreached object: `block` and `ref-state` (the two types publication trust applies to) and, since prikk 0.56.0,
/// `patch` and `blob` (content left behind by a received ref removed, a killed or failed accept, a refused import). Any
/// other value is kept as it came, never mapped to one of these.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(from = "String")]
pub enum UnreachedKind {
    Block,
    RefState,
    Patch,
    Blob,
    Other(String),
}

impl From<String> for UnreachedKind {
    fn from(s: String) -> Self {
        match s.as_str() {
            "block" => UnreachedKind::Block,
            "ref-state" => UnreachedKind::RefState,
            "patch" => UnreachedKind::Patch,
            "blob" => UnreachedKind::Blob,
            _ => UnreachedKind::Other(s),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Verdict {
    pub ok: bool,
    pub failed_conditions: Vec<FailedCondition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct FailedCondition {
    pub id: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ActiveSessions {
    pub count: u64,
    pub verified_count: u64,
}

/// One verification stage, tagged by `status`; `stage` is the stage label (see prikk's 14-stage order).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Stage {
    Evaluated { stage: String },
    Failed { stage: String, message: String },
    NotEvaluated { stage: String, blocked_by: String },
    Halted { stage: String, after: String },
}

// ----------------------------------------------------------------------------
// `branch` — schema_version "branch-list-v1"
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BranchList {
    pub schema_version: String,
    pub branches: Vec<Branch>,
    pub received: Vec<ReceivedRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Branch {
    pub ref_name: String,
    pub ref_state_id: String,
    pub closed: bool,
    pub current: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ReceivedRef {
    pub ref_name: String,
    pub ref_state_id: String,
}

// ----------------------------------------------------------------------------
// `tag` — schema_version "tag-list-v1"
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TagList {
    pub schema_version: String,
    pub tags: Vec<Tag>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Tag {
    pub ref_name: String,
    pub target_block_id: String,
}

// ----------------------------------------------------------------------------
// `status` — schema_version "status-report-v1"
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StatusReport {
    pub schema_version: String,
    pub repository: String,
    pub active_wal_records: u64,
    pub trailing_partial_wal_bytes: u64,
    pub heads_main_ref_state: Option<String>,
    pub current_branch: Option<String>,
    pub provisional_worktree: Option<ProvisionalWorktree>,
    pub interrupted_materialization: Option<InterruptedMaterialization>,
    pub queue: Queue,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProvisionalWorktree {
    #[serde(rename = "ref")]
    pub ref_name: String,
    pub block_id: String,
    pub replay_verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct InterruptedMaterialization {
    pub routes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Queue {
    pub count: u64,
    pub target_ref: Option<String>,
    pub target_ref_status: Option<String>,
    pub threshold_status: Option<String>,
    pub warn_threshold: Option<u64>,
    pub hard_limit: Option<u64>,
    pub patches: Vec<QueuedPatch>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct QueuedPatch {
    pub patch_id: String,
    pub message: Option<String>,
    pub operations: Vec<QueuedOperation>,
}

/// A queued operation (leaner than `show`'s `Operation`: no `content`). `author_key_id` is present
/// only when `kind == "rename-path"`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct QueuedOperation {
    pub kind: String,
    pub paths: Vec<PathRef>,
    #[serde(default)]
    pub author_key_id: Option<String>,
}

// ----------------------------------------------------------------------------
// `worktree-status` — schema_version "worktree-status-report-v1"
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WorktreeStatusReport {
    pub schema_version: String,
    pub repository: String,
    #[serde(rename = "ref")]
    pub ref_name: String,
    pub current_branch: Option<String>,
    pub tracked_files: u64,
    pub unchanged_files: u64,
    pub clean: bool,
    pub refused_count: u64,
    pub refused_declaration_count: u64,
    pub queued_elsewhere: Option<String>,
    pub changes: Vec<WorktreeChange>,
    pub declarations: Vec<Declaration>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WorktreeChange {
    pub path: String,
    /// `missing` | `modified` | `untracked` | `unsupported-path`.
    pub kind: String,
    pub detail: String,
    /// `authored` | `refused`.
    pub authoring: String,
    pub refusal: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Declaration {
    pub old_path: String,
    pub new_path: String,
    /// `rename` | `deletion` | `deletion-ignored` | `never-tracked` | `refused`.
    pub resolution: String,
    pub refusal: Option<String>,
    /// Non-null only for `resolution == "rename"`.
    pub content_changed: Option<bool>,
    pub mode_changed: Option<bool>,
}

// ----------------------------------------------------------------------------
// `checkout --patch-plan --content-path` — schema_version "patch-plan-content-v1"
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PatchPlanContent {
    pub schema_version: String,
    #[serde(rename = "ref")]
    pub ref_name: String,
    pub target_block_id: String,
    pub coverage: Coverage,
    pub content: Vec<PathContentEntry>,
    pub not_found: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Coverage {
    pub applied_operation_kinds: Vec<String>,
    pub walk: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PathContentEntry {
    pub path: String,
    pub mode: u32,
    pub content: PathContent,
}

/// Content in a patch-plan entry (like [`BlobContent`] but with `opaque`, no `unavailable`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum PathContent {
    Text { text: String },
    Binary { blob_id: String, size: u64 },
    Opaque { size: u64 },
}

// ----------------------------------------------------------------------------
// `tree` — schema_version "tree-listing-v1" (prikk 0.46.0; ledger PK-23)
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TreeListing {
    pub schema_version: String,
    /// The resolved point (a ref name, e.g. `"heads/main"`, or a block id).
    pub point: String,
    /// The block the listing was resolved to (null for an empty repository).
    pub target_block_id: Option<String>,
    /// The path-component prefix filter applied, if any.
    pub prefix: Option<String>,
    pub entries: Vec<TreeEntry>,
}

/// One present leaf path (prikk emits leaves only — planeter builds directories from segments).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TreeEntry {
    pub path: String,
    /// `file` | `symlink`.
    pub kind: String,
    /// `text` | `binary` (checkout's classification; the same axis `cat` reports). Absent for kinds
    /// where it does not apply (e.g. a symlink).
    #[serde(default)]
    pub encoding: Option<String>,
    /// The full file mode (e.g. `33188`), not a short form.
    pub mode: u32,
    #[serde(default)]
    pub size: u64,
    /// Present for **binary** entries only — a cache hint, never a retrieval key.
    #[serde(default)]
    pub content_id: Option<String>,
    /// The link target, for a `symlink` entry.
    #[serde(default)]
    pub target: Option<String>,
}

// ----------------------------------------------------------------------------
// `cat --format json` — schema_version "path-content-v1" (prikk 0.46.0; ledger PK-24)
// ----------------------------------------------------------------------------

/// The metadata `cat --format json` reports (no bytes) — same fields as one [`TreeEntry`], plus the
/// resolved point. Used to decide inline-render vs. download before fetching bytes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PathContentMeta {
    pub schema_version: String,
    pub point: String,
    pub target_block_id: Option<String>,
    pub path: String,
    /// `file` | `symlink`.
    pub kind: String,
    /// `text` | `binary`.
    #[serde(default)]
    pub encoding: Option<String>,
    pub mode: u32,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub content_id: Option<String>,
}

// ----------------------------------------------------------------------------
// `key status` / `trust maintainer list` / `trust maintainer check`
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct KeyStatus {
    pub schema_version: String,
    pub roles: Vec<KeyRole>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct KeyRole {
    /// `author` | `maintainer`.
    pub role: String,
    pub source: String,
    pub path: String,
    pub usable: bool,
    pub reason: Option<String>,
    pub key_id: String,
    /// `environment` | `default`.
    pub key_id_source: String,
    pub public_key: Option<String>,
    /// `unrecorded` | `matches` | `mismatch` | `not-adopted`, or null.
    pub binding: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TrustList {
    pub schema_version: String,
    pub keys: Vec<TrustedKey>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TrustedKey {
    pub key_id: String,
    pub public_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TrustCheck {
    pub schema_version: String,
    pub key_id: String,
    pub trusted: bool,
    pub public_key: Option<String>,
}

// ----------------------------------------------------------------------------
// Tests: parse representative prikk JSON to lock the serde attributes (tagging,
// renaming, nullability) against the documented 0.43.0 shapes.
// ----------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_log_report_with_root_block() {
        let json = r#"{
            "schema_version": "log-report-v1",
            "repository": "/r/.prikk",
            "ref": "heads/main",
            "current_branch": null,
            "blocks": [{
                "block_id": "b1", "ref_state_id": "r1", "update_seq": 0,
                "kind": "Root", "rollback_block": false, "parent_count": 0,
                "patch_count": 1, "rollback_patch_count": 0, "required_attestation_count": 0,
                "patch_messages": [{"patch_id": "p1", "message": "init"}],
                "previous_ref_state_id": null
            }]
        }"#;
        let r: LogReport = serde_json::from_str(json).unwrap();
        assert_eq!(r.schema_version, "log-report-v1");
        assert_eq!(r.ref_name, "heads/main");
        assert_eq!(r.current_branch, None);
        assert_eq!(r.blocks[0].kind, "Root");
        assert_eq!(r.blocks[0].patch_messages[0].message, "init");
        assert_eq!(r.blocks[0].previous_ref_state_id, None);
    }

    #[test]
    fn parses_verify_report_with_tagged_stage_variants() {
        let json = r#"{
            "schema_version": "verify-report-v1",
            "verdict": {"ok": false, "failed_conditions": [{"id": "stage-failure", "message": "boom"}]},
            "active_sessions": {"count": 0, "verified_count": 1},
            "stages": [
                {"stage": "objects", "status": "evaluated"},
                {"stage": "refs", "status": "failed", "message": "bad"},
                {"stage": "wal-replay", "status": "not_evaluated", "blocked_by": "refs"},
                {"stage": "commit-index", "status": "halted", "after": "refs"}
            ]
        }"#;
        let r: VerifyReport = serde_json::from_str(json).unwrap();
        assert!(!r.verdict.ok);
        assert_eq!(r.verdict.failed_conditions[0].id, "stage-failure");
        assert_eq!(
            r.stages[0],
            Stage::Evaluated {
                stage: "objects".into()
            }
        );
        assert_eq!(
            r.stages[2],
            Stage::NotEvaluated {
                stage: "wal-replay".into(),
                blocked_by: "refs".into()
            }
        );
    }

    #[test]
    fn parses_show_operation_content_union() {
        let json = r#"{
            "schema_version": "show-report-v1",
            "patches": [{
                "patch_id": "p1", "queued": true,
                "operations": [
                    {"kind": "edit-text", "paths": [{"path": "a.txt"}],
                     "content": {"kind": "edit-text", "old_span_text": "x", "replacement_text": "y"}},
                    {"kind": "create-file", "paths": [{"path": "b.txt"}],
                     "content": {"kind": "create-file", "content": {"kind": "text", "text": "hi"}, "mode": 420}},
                    {"kind": "delete-node", "paths": [{"unresolved_node_id": "n9"}],
                     "content": {"kind": "delete-node", "preimage": {"kind": "symlink", "old_target": "t"}}}
                ]
            }]
        }"#;
        let r: ShowReport = serde_json::from_str(json).unwrap();
        let ops = &r.patches[0].operations;
        assert!(matches!(ops[0].content, OperationContent::EditText { .. }));
        assert_eq!(
            ops[1].paths[0],
            PathRef::Resolved {
                path: "b.txt".into()
            }
        );
        assert_eq!(
            ops[2].paths[0],
            PathRef::Unresolved {
                unresolved_node_id: "n9".into()
            }
        );
        match &ops[2].content {
            OperationContent::DeleteNode { preimage } => {
                assert_eq!(
                    *preimage,
                    DeletePreimage::Symlink {
                        old_target: "t".into()
                    }
                );
            }
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn parses_status_queue_nullable_and_optional_author_key() {
        let json = r#"{
            "schema_version": "status-report-v1",
            "repository": "/r/.prikk",
            "active_wal_records": 0, "trailing_partial_wal_bytes": 0,
            "heads_main_ref_state": null, "current_branch": "main",
            "provisional_worktree": null, "interrupted_materialization": null,
            "queue": {
                "count": 2, "target_ref": "heads/main", "target_ref_status": null,
                "threshold_status": null, "warn_threshold": null, "hard_limit": null,
                "patches": [{
                    "patch_id": "p1", "message": null,
                    "operations": [
                        {"kind": "rename-path", "paths": [{"path": "a"}, {"path": "b"}], "author_key_id": "k1"},
                        {"kind": "edit-text", "paths": [{"path": "a"}]}
                    ]
                }]
            }
        }"#;
        let r: StatusReport = serde_json::from_str(json).unwrap();
        assert_eq!(r.heads_main_ref_state, None);
        assert_eq!(r.queue.count, 2);
        let ops = &r.queue.patches[0].operations;
        assert_eq!(ops[0].author_key_id.as_deref(), Some("k1"));
        assert_eq!(ops[1].author_key_id, None); // absent, not null
    }

    #[test]
    fn parses_patch_plan_content_union_with_opaque_and_not_found() {
        let json = r#"{
            "schema_version": "patch-plan-content-v1",
            "ref": "heads/main", "target_block_id": "b1",
            "coverage": {"applied_operation_kinds": ["edit-text"], "walk": "single-parent"},
            "content": [
                {"path": "a.txt", "mode": 420, "content": {"kind": "text", "text": "hi"}},
                {"path": "big.bin", "mode": 420, "content": {"kind": "opaque", "size": 99}}
            ],
            "not_found": ["missing"]
        }"#;
        let r: PatchPlanContent = serde_json::from_str(json).unwrap();
        assert_eq!(r.ref_name, "heads/main");
        assert_eq!(r.content[1].content, PathContent::Opaque { size: 99 });
        assert_eq!(r.not_found, vec!["missing".to_owned()]);
    }

    #[test]
    fn parses_tree_listing_and_path_content() {
        let t: TreeListing = serde_json::from_str(
            r#"{"schema_version":"tree-listing-v1","point":"heads/main",
                "target_block_id":"b1","prefix":null,"entries":[
                {"path":"README.md","kind":"file","encoding":"text","mode":33188,"size":12},
                {"path":"data.bin","kind":"file","encoding":"binary","mode":33188,"size":7,"content_id":"c1"}]}"#,
        )
        .unwrap();
        assert_eq!(t.point, "heads/main");
        assert_eq!(t.entries[0].encoding.as_deref(), Some("text"));
        assert_eq!(t.entries[0].content_id, None); // text has no content_id
        assert_eq!(t.entries[1].content_id.as_deref(), Some("c1")); // binary does
        assert_eq!(t.entries[1].size, 7);

        let c: PathContentMeta = serde_json::from_str(
            r#"{"schema_version":"path-content-v1","point":"heads/main","target_block_id":"b1",
                "path":"data.bin","kind":"file","encoding":"binary","mode":33188,"size":7,"content_id":"c1"}"#,
        )
        .unwrap();
        assert_eq!(c.path, "data.bin");
        assert_eq!(c.encoding.as_deref(), Some("binary"));
        assert_eq!(c.size, 7);
    }

    #[test]
    fn parses_branch_tag_key_trust_shapes() {
        let b: BranchList = serde_json::from_str(
            r#"{"schema_version":"branch-list-v1",
                "branches":[{"ref_name":"heads/main","ref_state_id":"r1","closed":false,"current":true}],
                "received":[{"ref_name":"remotes/o/main","ref_state_id":"r2"}]}"#,
        )
        .unwrap();
        assert!(b.branches[0].current);
        assert_eq!(b.received[0].ref_name, "remotes/o/main");

        let k: KeyStatus = serde_json::from_str(
            r#"{"schema_version":"key-status-v1","roles":[
                {"role":"author","source":"seed","path":"/s","usable":true,"reason":null,
                 "key_id":"k","key_id_source":"default","public_key":"ab","binding":null}]}"#,
        )
        .unwrap();
        assert_eq!(k.roles[0].binding, None);

        let c: TrustCheck = serde_json::from_str(
            r#"{"schema_version":"trust-check-v1","key_id":"k","trusted":false,"public_key":null}"#,
        )
        .unwrap();
        assert!(!c.trusted);
        assert_eq!(c.public_key, None);
    }
}

// ----------------------------------------------------------------------------
// `archive verify` — schema_version "prepo-verify-report-v1" (RFC 004 part 2: the serve gate)
// ----------------------------------------------------------------------------

/// What `prikk archive verify --format json` says about an archive file: structure, reference closure and every
/// signature against the archive's own carried material. An archive is served only if [`ArchiveVerifyReport::passed`].
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ArchiveVerifyReport {
    pub schema_version: String,
    pub ok: bool,
    pub structure: ArchiveCheck,
    pub closure: ArchiveCheck,
    #[serde(default)]
    pub damaged: Vec<serde_json::Value>,
    #[serde(default)]
    pub interrupted_appends: Vec<serde_json::Value>,
    /// The maintainer keys the archive **carries** (its exporter's own adopted set). Inert: carried, not trusted, and never
    /// inferred from the archive by this forge (RFC 004 D-4): adopting one is a person's explicit act.
    #[serde(default)]
    pub maintainer_keys: Vec<CarriedKey>,
}

/// One maintainer key an archive carries (`archive verify`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CarriedKey {
    /// prikk's key id (`ed25519-` and 16 hexadecimal characters).
    pub key_id: String,
    /// The public key, 64 lowercase hexadecimal characters — what `prikk key public` prints on the maintainer's machine.
    pub public_key: String,
    /// prikk's word for it (`carried, not adopted`).
    #[serde(default)]
    pub status: String,
}

impl CarriedKey {
    /// Whether the two fields have the shape prikk gives them. A carried key whose fields are anything else is not passed
    /// to `trust maintainer add` (the values come from the archive, which is hostile input).
    pub fn is_well_formed(&self) -> bool {
        let hex = |s: &str, n: usize| {
            s.len() == n && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        };
        self.key_id
            .strip_prefix("ed25519-")
            .is_some_and(|rest| hex(rest, 16))
            && hex(&self.public_key, 64)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ArchiveCheck {
    pub ok: bool,
}

// ----------------------------------------------------------------------------
// `archive import` — schema_version "prepo-import-report-v1" (RFC 004 part 7: the creation from an archive)
// ----------------------------------------------------------------------------

/// What `prikk archive import --format json` says: how many objects were written, and where each ref the archive
/// carries **landed** — a published local branch (`--adopt`, absent locally, signed by an adopted key, verified) or under
/// `remotes/` with prikk's reason (PK-67).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ArchiveImportReport {
    pub schema_version: String,
    pub ok: bool,
    #[serde(default)]
    pub written_objects: std::collections::BTreeMap<String, u64>,
    #[serde(default)]
    pub merged_objects: std::collections::BTreeMap<String, u64>,
    #[serde(default)]
    pub landings: Vec<Landing>,
    #[serde(default)]
    pub note: Option<String>,
}

impl ArchiveImportReport {
    /// Every object the import wrote or merged (patches, blobs, blocks, ref-states, …).
    pub fn object_count(&self) -> u64 {
        self.written_objects
            .values()
            .chain(self.merged_objects.values())
            .sum()
    }
}

/// Where one ref of an archive landed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Landing {
    /// The ref's name in the archive.
    pub ref_name: String,
    /// The name it was landed under (`heads/main` when published, `remotes/heads/main` when not).
    pub landed_as: String,
    /// Published as a local branch by `--adopt`.
    pub adopted: bool,
    /// Why it is not a published branch, in prikk's words (`null` when it is, or when there is nothing to add).
    #[serde(default)]
    pub remote_reason: Option<String>,
    #[serde(default)]
    pub publication_trusted: bool,
}

impl ArchiveVerifyReport {
    /// Every part says ok and nothing is damaged or interrupted.
    pub fn passed(&self) -> bool {
        self.ok
            && self.structure.ok
            && self.closure.ok
            && self.damaged.is_empty()
            && self.interrupted_appends.is_empty()
    }
}
