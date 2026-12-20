//! What the forge learned about an archive before anyone trusted it (RFC 004 part 7): the maintainer keys it carries, where each
//! of its refs would land, how many objects it holds, and whether the repository it makes would verify.
//!
//! The record is written when an archive is **staged** and read when the creator confirms. It lives in this crate because every
//! fact in it is something prikk said; it is stored as JSON text by the stage store, which treats it as opaque.

use serde::{Deserialize, Serialize};

/// The most refs a record lists (a hostile archive may carry a great many; the count is kept in full).
pub const REFS_LISTED_MAX: usize = 200;
/// The most maintainer keys an archive may carry for a stage to be kept: **the one bound on trusted keys** (RFC 013 D-6), defined in [`crate::keys`].
pub use crate::keys::KEYS_MAX;

/// Is this ref a tag? prikk names the kinds: `heads/…` is a branch, `tags/…` is a tag (a `remotes/…` copy is neither, and is shown as a received copy).
pub fn is_tag_ref(ref_name: &str) -> bool {
    ref_name.starts_with("tags/")
}

/// One carried maintainer key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundKey {
    /// prikk's short id.
    pub key_id: String,
    /// The public key, 64 lowercase hexadecimal characters: the **fingerprint** the creator is asked to type.
    pub public_key: String,
}

/// Where one ref of the archive lands **if every carried key is adopted** (the best case).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundRef {
    pub ref_name: String,
    /// It would be a published branch.
    pub publishable: bool,
    /// The name it would land under.
    pub landed_as: String,
    /// prikk's reason when it would not be published (its words, kept as they came).
    pub reason: Option<String>,
}

/// How many of prikk's `received_unadopted` sentences a stage or a page lists (one item per received block and ref-state, so a long received
/// history is a long array; the rest is a count).
pub const RECEIVED_UNADOPTED_LISTED_MAX: usize = 20;

/// Everything the stage kept about an archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveFindings {
    pub keys: Vec<FoundKey>,
    pub refs: Vec<FoundRef>,
    /// How many refs the archive carries (more than `refs` lists when it carries a great many).
    pub refs_total: u64,
    /// How many of **all** the archive's refs are tags (`tags/…`), the hidden ones too: the page says "branches and tags" when there is one, whatever its
    /// list shows. Internal: the stage's JSON view does not carry it. A stage kept before this field existed reads 0 and the page looks at the listed refs.
    #[serde(default)]
    pub tags_total: u64,
    /// Objects by kind (`patch`, `blob`, `block`, …), as the dry-run import wrote them.
    pub objects: std::collections::BTreeMap<String, u64>,
    pub object_total: u64,
    /// The repository that the dry run made — every carried key adopted — passed `verify`.
    pub verifies_with_all_keys: bool,
    /// The ids of the conditions that failed when it did not (prikk's ids, e.g. `publication-trust`). **For history that the dry run received under
    /// a key it does not carry** (prikk 0.60.0 reports it as `received_unadopted[]` and exits 0; 0.58.0 and 0.59.0 failed `publication-trust`)
    /// the id is `publication-trust` on every version, so what a person sees does not depend on prikk's version.
    pub verify_failures: Vec<String>,
    /// prikk's own sentences for history the dry run received under a key the archive does not carry (prikk 0.60.0's `received_unadopted[]`):
    /// **not verified**, in prikk's words, kept as they came and shown as text, apart from `verify_failures` (they are not conditions). Always
    /// empty with prikk 0.58.0 and 0.59.0, which report the same case as the failed condition. A stage kept before this field existed reads as empty.
    #[serde(default)]
    pub received_unadopted: Vec<String>,
    /// How many `received_unadopted` items prikk reported (more than `received_unadopted` lists when there are more than
    /// [`RECEIVED_UNADOPTED_LISTED_MAX`]: one per received block and ref-state).
    #[serde(default)]
    pub received_unadopted_total: u64,
    /// prikk's own note about the import (kept as it came, may be empty).
    pub note: Option<String>,
}

impl ArchiveFindings {
    /// The JSON text the stage store keeps.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_owned())
    }

    /// Read it back; `None` for anything that is not this record.
    pub fn from_json(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }
}
