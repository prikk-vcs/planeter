//! The per-repository **revision counter** (RFC 004 D-2): a number planeter bumps, under the repository's W lease,
//! every time a write to the repository completes. It is the primary signal of the transport's state fingerprint
//! (the cache key of a fetch and its `ETag`); the transport also cross-checks the repository's files, so an
//! out-of-band write invalidates the cache too. A repository that has never been written has revision 0.

use crate::model::RepoId;
use crate::store::Result;

/// Where revision counters are kept. Implementations must be safe to share across threads.
pub trait RevisionStore: Send + Sync {
    /// The repository's current revision (0 if it has none yet).
    fn get(&self, repo_id: &RepoId) -> Result<u64>;
    /// Add one to the repository's revision and return **the value this call produced** (RFC 016 Amendment 1 R-2): of several callers bumping
    /// one repository, whatever handle each is on, the values returned are all different (1, 2, … in the order the increments were made), and
    /// the counter reads the last. A caller is never told another's value.
    fn bump(&self, repo_id: &RepoId) -> Result<u64>;
}
