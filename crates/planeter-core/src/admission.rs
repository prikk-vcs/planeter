//! The read-path cost model and the repository size estimate (RFC 011 D-1, D-3).
//!
//! A read is admitted by **estimated memory**, not just by process count (investigation I1/C2: the gate
//! bounded the number of prikk processes while 8 concurrent `verify` calls on a 1 GiB repository used
//! 16 GB). The estimate has two inputs: the repository's **store size S** — a fresh walk of its `.prikk`
//! directory ([`store_size`], 50–65 µs, no cache) — and the verb, through the one table below.
//!
//! # The table is a per-release measurement, not a constant
//!
//! [`ReadVerb::rule`] is matched **exhaustively** (adding a read verb without a cost does not compile),
//! and every rule carries the prikk version it was measured on ([`MEASURED_ON`]). A test fails when that
//! differs from [`planeter_prikk::cli::MIN_PRIKK_VERSION`], so the table is re-measured at every floor
//! change (`docs/UPSTREAM.md`, re-baseline procedure). prikk's own multiples are undocumented and depend on
//! history since the last snapshot (ledger PK-53).
//!
//! # Worst-case multiples (investigation I1; they never under-predict)
//!
//! Peak memory follows S plus the largest single object, which no `stat` reveals, so the multiples are the
//! worst case — a repository dominated by one large file: `tree`/`cat` 2.1 × S, `verify` 4.1 × S. For
//! many-small-file repositories this over-reserves up to 2.1× (accepted: capacity, never safety). `log`,
//! `branch` and `tag` are flat (≈ 9.5 MB). `show` is *not*: it follows the patch's content (up to ≈ 3.1 × S for
//! text), so it carries the worst-case multiple 3.6 × S (chosen so that its ceiling clears the measured RLIMIT_DATA need). The patch-plan `file` read is the tree
//! pre-check plus ≈ 3.1 × the file, and the file is bounded by [`CONTENT_MAX_BYTES`].
//!
//! Every cost has a floor of [`COST_FLOOR`]: prikk's own working set, and the reason a ceiling of
//! `cost × 1.5` cannot be smaller than a process needs to start.

use std::path::Path;

/// One mebibyte.
pub const MIB: u64 = 1 << 20;

/// The smallest cost any read is admitted with (and so the smallest ceiling is `COST_FLOOR × 1.5`).
pub const COST_FLOOR: u64 = 16 * MIB;

/// The most a read may cost to be in the **light class** (RFC 011 R-1): reads at the floor (`log`, refs, a
/// `show` of a small patch, a tiny repository's `tree`) draw from the light pool of the budget, everything
/// above from the heavy pool, so a cheap read never queues behind a large one.
pub const LIGHT_CLASS_MAX_COST: u64 = 2 * COST_FLOOR;

/// The ceiling is this many tenths of the cost (15 = 1.5 ×; was 1.25 ×). The ceiling is an address-space
/// limit (`RLIMIT_DATA`), and `verify` of a single-large-file repository needs 0.98 of a 1.25 × ceiling
/// (T5 of the first build); it reserves no budget, so a wider margin costs enforcement tightness only.
pub const CEILING_TENTHS: u64 = 15;

/// The floor for `show`: a 10,000-file patch of small files already needs ≈ 18.8 MB (prikk 0.52.0), above
/// [`COST_FLOOR`], and a store walk cannot see the size of a patch.
pub const SHOW_FLOOR: u64 = 32 * MIB;

/// The most content one response will carry: **one constant for both** the raw route and the API's
/// `file` view (RFC 011 D-3). A larger file is answered `too_large`. The server's own buffer, and prikk's
/// (≈ 3.1 × the file for `file`), are thereby bounded.
pub const CONTENT_MAX_BYTES: u64 = 4 * MIB;

/// The prikk version the cost table was measured on (`MIN_PRIKK_VERSION` when the floor was last raised).
///
/// The floor is 0.71.0 (release 0.16.0, the package `prikk-0-71-0-floor`; 0.70.0 from 0.14.0 (2026-12-26, the package `prikk-0-70-0-floor`) to 0.15.0; 0.69.0 for a while in this history, since 2026-12-20; 0.63.0 for 0.12.0 and 0.13.0; 0.62.0 before it, never released; 0.60.0 for release 0.11.0). The table was first measured on **0.54.1** (the same code as 0.54.0, an installer fix)
/// at the 0.54 re-baseline: the seven read verbs on the eleven fixtures of the investigation (nothing tripped its 1.5 × ceiling), and `extract` anew;
/// re-validated on **0.55.0** (2026-10-29) with the same script (nothing tripped; `extract` moved by at most 1 MiB).
///
/// **Re-validated on 0.57.0** (2026-11-14) with the same scripts, the eleven fixtures rebuilt by 0.57.0 (so format 8): all 77 rows (seven verbs
/// × eleven fixtures) fit their cost and none tripped its ceiling; the highest peak RSS / ceiling is 0.686 (0.55.0: 0.665) and the highest smallest
/// working `RLIMIT_DATA` / ceiling 0.815 (the same row, `bin64one`/`verify`). `extract`, 42 shapes: all extract with the same file counts and bytes;
/// 26 figures moved by more than 5 %, all upwards, none by more than 7 MiB; the worst `VmData` / largest-file ratio is **9.16** (`deepedit8x128`: 8 MiB
/// edited 128 times, plan: 73.3 MiB against 66.8 on 0.55.0), above the 9.0 × that the rule had until 0.6.0 (now 9.5 ×, which covers it with 3.7 %, and
/// with the 8 MiB base the rule's cost is 84 MiB against the 73.3 held) and far inside the ceiling (126 MiB). Logs: `prikk-0-57-rebaseline-logs/` of the review request. The table test requires the floor's own
/// minor version, so this is the version the table was last measured on.
///
/// **Re-validated on 0.58.0** (2026-11-19, the 0.58 re-baseline, D-97 / PK-85) with the same scripts and the eleven fixtures rebuilt by 0.58.0: all 77
/// rows fit their cost, none tripped its ceiling, and **no row moved by more than 5 %** (neither its smallest working `RLIMIT_DATA` nor its peak RSS);
/// the highest peak RSS / ceiling is 0.705 (0.57.0: 0.686, `files10k`/`tree`) and the highest smallest working `RLIMIT_DATA` / ceiling 0.815 (the same
/// row as on 0.57.0, `bin64one`/`verify`). `extract`, 42 shapes: the same file counts and bytes; 3 figures moved by more than 5 %, all downwards and
/// none by more than 6.5 MiB (the worst `VmData` / largest-file ratio is **8.59**, `deepedit1x63`: 1 MiB edited 63 times; `deepedit8x128` is 8.35 in both
/// its plan and its write, where 0.57.0's plan said 9.16, so nothing is above the 9.5 × of the rule). Logs: `prikk-0-58-rebaseline-logs/` of the review request. So the table and the 9.5 × rule stand and only the version they were
/// measured on moves.
///
/// **Re-validated on 0.60.0** (2026-12-01, release 0.11.0, the floor move; ledger PK-96) with the same scripts (`t5.py`, `build.py`, `measure.py`) and the eleven
/// fixtures rebuilt by 0.60.0: all 77 rows fit their cost and **none tripped its ceiling**; the highest peak RSS / ceiling is 0.709 (0.58.0: 0.705, `files10k`/`tree`) and the
/// highest smallest working `RLIMIT_DATA` / ceiling 0.815 (the same row as on 0.58.0, `bin64one`/`verify`). 12 of the 154 figures moved by more than 5 %, in both
/// directions (the largest rise 12.4 %, `hist1000`/`verify`, from 0.304 to 0.341 of its ceiling; the largest fall 26.6 %, `m1`/`cat`), and none moved a row near its
/// ceiling. `extract`, 42 shapes: the same file counts and bytes; 6 figures moved by more than 5 %, all upwards and none by more than 4.7 MiB (`deepedit8x8` 56.0 to
/// 60.7 MiB); the worst `VmData` / largest-file ratio is **8.87** (`deepedit4x63`: 4 MiB edited 63 times), under the 9.5 × (plus 8 MiB) of the rule. So the table and the
/// 9.5 × rule stand and only the version they were measured on moves. Logs: `release-0-11-0-candidate-logs/remeasure/` of the review request.
///
/// **Re-validated on 0.62.0** (2026-12-02, the 0.12.0 floor move; ledger PK-98, PK-99) with the same scripts and the eleven fixtures rebuilt by 0.62.0 (a format-9
/// repository by default): all 77 rows fit their cost and **none tripped its ceiling**; the highest peak RSS / ceiling is 0.693 (0.60.0: 0.709, `files10k`/`tree`, now
/// `files10k`/`cat`) and the highest smallest working `RLIMIT_DATA` / ceiling 0.815 (the same row as on 0.58.0 and 0.60.0, `bin64one`/`verify`). 2 of the 154 figures moved
/// by more than 5 % (`files10k`/`tree` peak RSS, down 8.5 %; `files10k`/`verify` smallest working limit, up 5.0 %, from 0.566 to 0.594 of its ceiling), and neither is near its
/// ceiling. `extract`, 42 shapes: the same file counts and bytes; 2 figures moved by more than 5 %, both downwards and both of a plan-only shape under 1 MiB (`deep70`,
/// `tree1000x10k`); the worst `VmData` / largest-file ratio is again **8.87** (`deepedit4x63`), under the 9.5 × (plus 8 MiB) of the rule. So the table and the 9.5 × rule stand
/// and only the version they were measured on moves. Logs: `prikk-0-62-0-floor-logs/remeasure/` of the review request.
///
/// **Re-validated on 0.63.0** (2026-12-04, the 0.12.0 floor move to it; ledger PK-100, PK-101) with the same scripts and the eleven fixtures rebuilt by 0.63.0 (a
/// format-10 repository by default): all 77 rows fit their cost and **none tripped its ceiling**; the highest peak RSS / ceiling is 0.725 (`files10k`/`tree`; 0.62.0:
/// 0.693, `files10k`/`cat`) and the highest smallest working `RLIMIT_DATA` / ceiling 0.815 (the same row as since 0.58.0, `bin64one`/`verify`). 2 of the 154 figures
/// moved by more than 5 %, both a peak RSS and both upwards (`files10k`/`tree` +11.8 %, back to about its 0.60.0 figure; `hist1000`/`verify` +7.9 %, from 0.533 to 0.576
/// of its ceiling), and neither is near its ceiling. `extract`, 42 shapes: the same file counts and bytes, and **no figure moved by more than 5 %**; the worst `VmData` /
/// largest-file ratio is again **8.87** (`deepedit4x63`), under the 9.5 × (plus 8 MiB) of the rule. So the table and the 9.5 × rule stand and only the version they were
/// measured on moves. Logs: `prikk-0-63-0-floor-logs/remeasure/` of the review request.
/// **Re-validated on 0.69.0** (2026-12-20, the 0.14.0 floor move to it; ledger PK-112, PK-113) with the same scripts and the eleven fixtures rebuilt by 0.69.0 (a
/// format-10 repository): all 77 rows fit their ceiling and **none tripped it**; the highest peak RSS / ceiling is 0.677 (`files10k`/`cat`; 0.63.0: 0.725,
/// `files10k`/`tree`) and the highest smallest working `RLIMIT_DATA` / ceiling 0.815 (`bin64one`/`verify`, as on 0.63.0 and 0.68.0). Against 0.68.0, 8 of the 147
/// figures moved by more than 5 % (seven peak RSS, +5.4 to +5.5 %, one of them the same 0.7 MiB in each of six rows, and one smallest working limit, +5.2 %), none near its ceiling; against
/// 0.63.0, 30 moved (the `cat` and `tree` of the large histories down by up to 98 %). Six rows are a few per mille over their cost figure and under their
/// ceiling (`files10k`/`tree` and `cat`, `txt64`/`tree` and `verify`, `bin64one`/`tree` and `verify`: at most 1.016 ×); **the cost figures stay**. `extract`: **only three of its shapes were run again**
/// (`deepedit4x63`, `tree1000x10k` and its `p5k` variant, each plan only and whole: six of the 42 rows of the table), because prikk's letter of 0.69.0 names no change of `extract`;
/// they gave the same file counts and bytes and **no figure moved by more than 5 % against 0.68.0**, and the worst `VmData` / largest-file ratio is again **8.87**
/// (`deepedit4x63`), under the 9.5 × (plus 8 MiB) of the rule. **The other 36 of the 42 rows are carried from 0.68.0 and 0.63.0**, not measured on 0.69.0.
/// So the table and the 9.5 × rule stand and only the version they were measured on moves. Logs: `prikk-0-69-0-floor-logs/remeasure/` of the review request.
/// **Re-validated on 0.70.0** (2026-12-26, the 0.14.0 floor move to it; ledger PK-114) with the same scripts and the eleven fixtures rebuilt by the published 0.70.0 (a
/// format-10 repository), at one core in one window: all 77 rows fit their ceiling and **none tripped it**; the highest peak RSS / ceiling is 0.696 (`files10k`/`cat`; 0.69.0: 0.677)
/// and the highest smallest working `RLIMIT_DATA` / ceiling 0.815 (`bin64one`/`verify`, as on 0.69.0, 0.68.0 and 0.63.0). Against 0.69.0, 7 of the 154 figures moved by more than 5 % (six peak RSS,
/// -5.9 to -6.3 %, and one, +5.5 %: `m1000`/`cat`), none near its ceiling; against 0.63.0, 28 moved (the `cat` and `tree` of the large histories down by up to 99 %). The same six rows are a
/// few per mille over their cost figure and under their ceiling (`files10k`/`tree` and `cat`, `txt64`/`tree` and `verify`, `bin64one`/`tree` and `verify`: at most 1.044 ×, `files10k`/`cat`;
/// on 0.69.0 at most 1.016 ×); **the cost figures stay**. `extract`: **the same three shapes were run again** (`deepedit4x63`, `tree1000x10k` and its `p5k` variant, each plan only and whole: six
/// of the 42 rows), because prikk's letter of 0.70.0 names no change of `extract`; **no figure moved by more than 5 % against 0.69.0**, and the worst `VmData` / largest-file ratio is again
/// **8.87** (`deepedit4x63`), under the 9.5 × (plus 8 MiB) of the rule. **The other 36 of the 42 rows are carried from 0.68.0 and 0.63.0**, not measured on 0.69.0 or 0.70.0.
/// So the table and the 9.5 × rule stand and only the version they were measured on moves. Logs: `prikk-0-70-0-floor-logs/remeasure/` of the review request.
/// **Re-validated on 0.71.0** (measured 2026-12-29, the 0.16.0 floor move to it; ledger PK-117, PK-118) with the same scripts and the eleven fixtures rebuilt by the published 0.71.0 (a
/// format-10 repository), at one core in one window: all 77 rows fit their ceiling and **none tripped it**; the highest peak RSS / ceiling is 0.693 (`files10k`/`cat`; 0.70.0: 0.696)
/// and the highest smallest working `RLIMIT_DATA` / ceiling 0.815 (`bin64one`/`verify`, as on 0.70.0, 0.69.0, 0.68.0 and 0.63.0). Against 0.70.0, 3 of the 154 figures moved by more than 5 % (three peak RSS:
/// `files10k`/`show` +7.4 %, `m1`/`verify` +7.0 %, `m1000`/`cat` -7.1 %), none near its ceiling. The same six rows are a few per cent over their cost figure and under their ceiling
/// (`files10k`/`tree` and `cat`, `txt64`/`tree` and `verify`, `bin64one`/`tree` and `verify`: at most 1.039 ×, `files10k`/`cat`; on 0.70.0 at most 1.044 ×); **the cost figures stay**. `extract`: **the same three
/// shapes were run again** (`deepedit4x63`, `tree1000x10k` and its `p5k` variant, each plan only and whole, twice: six of the 42 rows), because prikk's notes of 0.71.0 name no change of `extract` beyond two
/// refusal ids it does not use here; **no figure moved by more than 5 % against 0.70.0**, and the worst `VmData` / largest-file ratio is again **8.87** (`deepedit4x63`), under the 9.5 × (plus 8 MiB) of
/// the rule. **The other 36 of the 42 rows are carried from 0.68.0 and 0.63.0**, not measured on 0.69.0, 0.70.0 or 0.71.0. So the table and the 9.5 × rule stand and only the version they were
/// measured on moves. Logs: `prikk-0-71-0-floor-logs/remeasure/` of the review request.
pub const MEASURED_ON: (u64, u64, u64) = (0, 71, 0);

/// The most entries a store walk will visit before giving up (a sane store has about forty files).
pub const MAX_STORE_ENTRIES: usize = 100_000;

/// A read the service performs, for costing. Matched exhaustively wherever a cost is derived.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReadVerb {
    /// `log` (history).
    Log,
    /// `show` (a change).
    Show,
    /// `branch` + `tag`.
    Refs,
    /// `tree`.
    Tree,
    /// `cat` — the raw bytes and the metadata read that precedes them.
    Cat,
    /// The API's `file` view: a `tree` pre-check for the file's size, then `checkout --patch-plan`.
    FileContent,
    /// `verify`.
    Verify,
    /// `extract` (RFC 005 part 5b): the files of one point written into a fresh directory. Its memory follows the **largest
    /// single file** it reads (about twice it; a file edited many times, replayed, up to about 8.6 ×), not the store: so the
    /// cost is a multiple of the configured extraction byte bound ([`planeter_prikk::extract::DEFAULT_MAX_BYTES`]), because the
    /// largest file of a point is not known before the call and `--plan-only` costs the same memory as a write (measured).
    Extract,
    /// `sync have <ref> --output` (RFC 004 part 8): the have-list of one published branch, written to a file. Its memory is small and
    /// follows the branch's patches, not the store (measured: `have-route-logs/t0/` of the part's review request).
    SyncHave,
}

/// How a verb's cost is derived: `max(floor, (S × store_tenths + CONTENT_MAX_BYTES × content_tenths) / 10)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CostRule {
    /// The prikk version this entry was measured on.
    pub measured_on: (u64, u64, u64),
    /// The multiple of the store size, in tenths (21 = 2.1 ×).
    pub store_tenths: u64,
    /// The multiple of [`CONTENT_MAX_BYTES`], in tenths (31 = 3.1 ×): the bounded content a read holds.
    pub content_tenths: u64,
    /// The multiple of the **extraction byte bound** (`--max-bytes`), in tenths (95 = 9.5 ×). Zero for every verb but `extract`.
    pub bound_tenths: u64,
    /// A fixed addition, for `extract` (prikk's own working set and the pending set it reads). Zero for the others.
    pub base: u64,
    /// The smallest cost.
    pub floor: u64,
}

impl ReadVerb {
    /// Every verb (kept in step with the enum by `tests/admission.rs`).
    pub const ALL: [ReadVerb; 9] = [
        ReadVerb::Log,
        ReadVerb::Show,
        ReadVerb::Refs,
        ReadVerb::Tree,
        ReadVerb::Cat,
        ReadVerb::FileContent,
        ReadVerb::Verify,
        ReadVerb::Extract,
        ReadVerb::SyncHave,
    ];

    /// The cost rule: **the one table**. No wildcard arm — a new verb must be given a cost here.
    pub const fn rule(self) -> CostRule {
        let (store_tenths, content_tenths, bound_tenths, base, floor) = match self {
            // Flat: ≈ 9.5 MB at any repository size.
            ReadVerb::Log | ReadVerb::Refs => (0, 0, 0, 0, COST_FLOOR),
            // `show` follows the *patch's content*, which no store walk can see: flat (≈ 9 MB) for a patch of
            // small binary files, ≈ 18.8 MB for a 10,000-file patch, ≈ 2.1 × S for one large binary file and
            // ≈ 3.1 × S for text (`txt200`: 642 MB; measured 2026-10-18). Its *address-space* need, which is what the
            // ceiling (RLIMIT_DATA) counts, is ≈ 4.06 × S, so the multiple is 3.6: ceiling 4.5 × S clears it with ~10%.
            ReadVerb::Show => (36, 0, 0, 0, SHOW_FLOOR),
            ReadVerb::Tree | ReadVerb::Cat => (21, 0, 0, 0, COST_FLOOR),
            ReadVerb::Verify => (41, 0, 0, 0, COST_FLOOR),
            // The tree pre-check (2.1 × S) and the patch-plan read, whose content is ≤ CONTENT_MAX_BYTES.
            ReadVerb::FileContent => (21, 31, 0, 0, COST_FLOOR),
            // `extract` (prikk 0.54.1, part 5b T4): `VmData` = 0.26 MiB + 2.00 × the largest file (+ 0.7 MiB per 1,000
            // pending patches) for a tree, one big file, a claim, a plan or a write alike; a file **edited many times**,
            // replayed from the start, reaches 7.0 to 8.6 × its size (8 MiB × 8 edits: 7.0; × 63: 7.9; 1 MiB × 63: 8.6;
            // 16 MiB × 63: 8.6; 8 MiB × 128: 8.35, and 9.16 on 0.57.0's plan, 8.35 on 0.58.0, see `MEASURED_ON`). 9.0 × covered the worst measured on 0.54.1 with 5 %; the worst on 0.57.0 (9.16) is above it by itself, so the multiple is **9.5 ×** (covers 9.16 with 3.7 %, the worst of 0.54.1 with 10 %); the ceiling (1.5 ×) is 14.25 ×.
            // The store size does not enter. 8 MiB is prikk's floor plus the pending set (5,000 pending: +4 MiB).
            ReadVerb::Extract => (0, 0, 95, 8 * MIB, COST_FLOOR),
            // `sync have` (prikk 0.55.0 and 0.54.1 alike, RFC 004 part 8 T0): the file is 32 bytes a patch plus 60 (92 B for 1, 32,060 B for
            // 1,000, 160,060 B for 5,000); VmPeak 8.4, 8.9 and 10.0 MiB at those sizes, in one to four milliseconds; the least RLIMIT_DATA
            // under which it still runs is 1 MiB (1 and 1,000 patches) and 2 MiB (5,000); after the forge has accepted 5,000 unsealed
            // patches (which the file does not list but the process reads) VmPeak is 10.0 to 11.6 MiB and the least RLIMIT_DATA 2 to 3.5
            // MiB. The ceiling of 1.5 x the floor is 24 MiB: more than six times the room at the largest measured shape (5,000 sealed and
            // 5,000 pending), and about three times at 20,000 sealed (extrapolated, labelled so in the review request). That is the floor
            // class (light pool), whatever the store size: flat at the floor. A test holds the rule to every measured row.
            ReadVerb::SyncHave => (0, 0, 0, 0, COST_FLOOR),
        };
        CostRule {
            measured_on: MEASURED_ON,
            store_tenths,
            content_tenths,
            bound_tenths,
            base,
            floor,
        }
    }

    /// The estimated peak memory, in bytes, of this read against a store of `store_bytes`.
    ///
    /// For `extract` this is the cost under the **default** extraction bound; use [`ReadVerb::cost_with_bound`] for the
    /// configured one.
    pub fn cost(self, store_bytes: u64) -> u64 {
        self.cost_with_bound(store_bytes, planeter_prikk::extract::DEFAULT_MAX_BYTES)
    }

    /// [`ReadVerb::cost`] with the configured extraction byte bound (`--max-bytes`); the bound enters only the cost of
    /// `extract`.
    pub fn cost_with_bound(self, store_bytes: u64, extract_max_bytes: u64) -> u64 {
        let r = self.rule();
        let tenths = u128::from(store_bytes) * u128::from(r.store_tenths)
            + u128::from(CONTENT_MAX_BYTES) * u128::from(r.content_tenths)
            + u128::from(extract_max_bytes) * u128::from(r.bound_tenths);
        u64::try_from(tenths / 10)
            .unwrap_or(u64::MAX)
            .saturating_add(r.base)
            .max(r.floor)
    }

    /// A short name for log lines.
    pub const fn name(self) -> &'static str {
        match self {
            ReadVerb::Log => "log",
            ReadVerb::Show => "show",
            ReadVerb::Refs => "refs",
            ReadVerb::Tree => "tree",
            ReadVerb::Cat => "cat",
            ReadVerb::FileContent => "file",
            ReadVerb::Verify => "verify",
            ReadVerb::Extract => "extract",
            ReadVerb::SyncHave => "have",
        }
    }
}

/// The memory ceiling for one call: `cost × 1.5` ([`CEILING_TENTHS`]), never above `budget` (when there is
/// one) — and never below the cost itself, which the budget check already guarantees fits.
pub fn ceiling_for(cost: u64, budget: Option<u64>) -> u64 {
    let ceiling =
        u64::try_from(u128::from(cost) * u128::from(CEILING_TENTHS) / 10).unwrap_or(u64::MAX);
    match budget {
        Some(b) => ceiling.min(b).max(cost.min(b)),
        None => ceiling,
    }
}

/// One regular file of the store as [`store_signature`] sees it: its path relative to `.prikk`, its size and its modification
/// time in nanoseconds since the epoch.
pub type StoreFile = (String, u64, u128);

/// The **store signature** (re-baseline handoff v2, D1): the sorted list of `(path relative to .prikk, size, mtime in ns)` of every regular
/// file under `<repo_root>/.prikk`, **leaving out `*.lock` files** (prikk creates and removes those even when it refuses cleanly).
/// Two equal signatures taken around a failed accept are positive evidence that the store did not change; anything else, or a signature
/// that could not be read, is not. The same bounded walk as [`store_size`]: `lstat` only, symlinks never followed, at most
/// [`MAX_STORE_ENTRIES`] entries, any failure is an error and never a guess.
///
/// **Strict on purpose, unlike the size walk and the digest walk** (IS-74, IS-75: an entry that vanishes between being listed and being looked at is
/// nothing there): equal signatures are *positive evidence that the store did not change*, a file that vanished mid-walk **is** a change, and an error
/// here makes the caller treat the store as possibly changed. Do not "fix" it by symmetry.
pub fn store_signature(repo_root: &Path) -> Result<Vec<StoreFile>, StoreSizeError> {
    store_signature_limited(repo_root, MAX_STORE_ENTRIES)
}

/// [`store_signature`] with an explicit entry bound (so the bound itself can be tested cheaply).
pub fn store_signature_limited(
    repo_root: &Path,
    max_entries: usize,
) -> Result<Vec<StoreFile>, StoreSizeError> {
    let root = repo_root.join(".prikk");
    let mut files: Vec<StoreFile> = Vec::new();
    let mut seen: usize = 0;
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).map_err(StoreSizeError::Io)? {
            let entry = entry.map_err(StoreSizeError::Io)?;
            seen += 1;
            if seen > max_entries {
                return Err(StoreSizeError::TooManyEntries);
            }
            let path = entry.path();
            let md = std::fs::symlink_metadata(&path).map_err(StoreSizeError::Io)?;
            let kind = md.file_type();
            if kind.is_dir() {
                stack.push(path);
            } else if kind.is_file() {
                let rel = path
                    .strip_prefix(&root)
                    .map_err(|e| StoreSizeError::Io(std::io::Error::other(e)))?
                    .to_string_lossy()
                    .into_owned();
                if rel.ends_with(".lock") {
                    continue;
                }
                let mtime = md
                    .modified()
                    .map_err(StoreSizeError::Io)?
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|e| StoreSizeError::Io(std::io::Error::other(e)))?
                    .as_nanos();
                files.push((rel, md.len(), mtime));
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Why the store could not be sized.
#[derive(Debug)]
pub enum StoreSizeError {
    /// A directory or file could not be read (including a missing `.prikk`).
    Io(std::io::Error),
    /// More than [`MAX_STORE_ENTRIES`] entries: not a store this server will walk.
    TooManyEntries,
}

impl std::fmt::Display for StoreSizeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreSizeError::Io(e) => write!(f, "the repository store could not be measured: {e}"),
            StoreSizeError::TooManyEntries => {
                write!(
                    f,
                    "the repository store has more than {MAX_STORE_ENTRIES} entries"
                )
            }
        }
    }
}

impl std::error::Error for StoreSizeError {}

/// The repository's store size **S**: the apparent bytes of every regular file under
/// `<repo_root>/.prikk`, found by a fresh walk. `lstat` only — **symlinks are never followed** and add
/// nothing — and no cache (a cache saves ≤ 65 µs and adds a staleness window: investigation I1). Bounded
/// by [`MAX_STORE_ENTRIES`]; any failure is an error, never a guess, **except that an entry that disappears between being listed and being
/// looked at has size zero: it is gone** (IS-74: prikk creates and removes files while it writes, and a read that arrives meanwhile must not be
/// refused for a file the next listing would not show). That is `NotFound` from the `lstat` of a listed entry and `NotFound` from the listing of a
/// **sub**directory that was listed and is gone; the entry still counts toward the bound. Every other error stays an error (permission denied, an I/O
/// error, too many entries), and so does a missing `.prikk` itself: a repository whose store is not there is not one to read.
pub fn store_size(repo_root: &Path) -> Result<u64, StoreSizeError> {
    store_size_limited(repo_root, MAX_STORE_ENTRIES)
}

/// [`store_size`] with an explicit entry bound (so the bound itself can be tested cheaply).
pub fn store_size_limited(repo_root: &Path, max_entries: usize) -> Result<u64, StoreSizeError> {
    store_size_walk(repo_root, max_entries, &mut |_, _| {})
}

/// The two places of the walk where something can change under it: a test (and only a test) acts there, to make a file vanish deterministically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WalkStep {
    /// A directory was taken off the stack and is about to be listed.
    BeforeList,
    /// An entry was listed and is about to be looked at.
    BeforeStat,
}

/// The walk of [`store_size_limited`], with `hook` called at each [`WalkStep`] (production passes an empty one, which costs nothing).
fn store_size_walk<F: FnMut(WalkStep, &Path)>(
    repo_root: &Path,
    max_entries: usize,
    hook: &mut F,
) -> Result<u64, StoreSizeError> {
    let root = repo_root.join(".prikk");
    let mut total: u64 = 0;
    let mut seen: usize = 0;
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        hook(WalkStep::BeforeList, &dir);
        let listing = match std::fs::read_dir(&dir) {
            Ok(l) => l,
            // A subdirectory that was listed and is gone: nothing in it. The root is not a subdirectory: its absence is an error.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && dir != root => continue,
            Err(e) => return Err(StoreSizeError::Io(e)),
        };
        for entry in listing {
            let entry = match entry {
                Ok(entry) => entry,
                // The directory vanished while it was being read: what was listed before counted, the rest is gone.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound && dir != root => break,
                Err(e) => return Err(StoreSizeError::Io(e)),
            };
            seen += 1;
            if seen > max_entries {
                return Err(StoreSizeError::TooManyEntries);
            }
            let path = entry.path();
            hook(WalkStep::BeforeStat, &path);
            let md = match std::fs::symlink_metadata(&path) {
                Ok(md) => md,
                // Listed and gone: size zero.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(StoreSizeError::Io(e)),
            };
            let kind = md.file_type();
            if kind.is_dir() {
                stack.push(path);
            } else if kind.is_file() {
                total = total.saturating_add(md.len());
            }
        }
    }
    Ok(total)
}

#[cfg(test)]
mod walk_tests {
    //! IS-74: an entry that vanishes between the listing and the stat is nothing; every other failure still refuses. Deterministic: the hook of
    //! `store_size_walk` makes the change at the exact step, no thread, no timing.
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A fresh `<repo>/.prikk` under the system's temp directory (unique per call; removed by the test).
    fn repo() -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "planeter-walk-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".prikk")).unwrap();
        dir
    }

    fn put(path: &Path, bytes: usize) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, vec![b'x'; bytes]).unwrap();
    }

    #[test]
    fn a_file_removed_between_the_listing_and_the_stat_is_nothing() {
        let repo = repo();
        let store = repo.join(".prikk");
        put(&store.join("keep"), 10);
        put(&store.join("goes"), 1000);
        put(&store.join("also-keeps"), 5);
        let mut removed = 0;
        let size = store_size_walk(&repo, 100, &mut |step, path| {
            if step == WalkStep::BeforeStat && path.ends_with("goes") {
                std::fs::remove_file(path).unwrap();
                removed += 1;
            }
        });
        assert_eq!(removed, 1, "the hook ran at the step");
        assert_eq!(size.unwrap(), 15, "the size of what is left");
        std::fs::remove_dir_all(&repo).unwrap();
    }

    #[test]
    fn a_subdirectory_removed_after_it_was_listed_is_nothing() {
        let repo = repo();
        let store = repo.join(".prikk");
        put(&store.join("sub").join("big"), 5000);
        put(&store.join("top"), 7);
        let size = store_size_walk(&repo, 100, &mut |step, path| {
            if step == WalkStep::BeforeList && path.ends_with("sub") {
                std::fs::remove_dir_all(path).unwrap();
            }
        });
        assert_eq!(size.unwrap(), 7);
        std::fs::remove_dir_all(&repo).unwrap();
    }

    #[test]
    fn a_file_replaced_by_a_directory_of_the_same_name_is_what_is_there_now() {
        let repo = repo();
        let store = repo.join(".prikk");
        put(&store.join("thing"), 900);
        put(&store.join("other"), 1);
        let size = store_size_walk(&repo, 100, &mut |step, path| {
            if step == WalkStep::BeforeStat && path.ends_with("thing") {
                std::fs::remove_file(path).unwrap();
                put(&path.join("inside"), 40);
            }
        });
        assert_eq!(
            size.unwrap(),
            41,
            "the stat sees the directory; it is walked; no panic, no loop"
        );
        std::fs::remove_dir_all(&repo).unwrap();
    }

    #[test]
    fn a_directory_that_cannot_be_read_is_still_an_error() {
        let repo = repo();
        let store = repo.join(".prikk");
        put(&store.join("locked").join("f"), 3);
        std::fs::set_permissions(store.join("locked"), std::fs::Permissions::from_mode(0o000))
            .unwrap();
        if std::fs::read_dir(store.join("locked")).is_ok() {
            // Running as a user that can read it anyway (root): the case cannot be made here.
            std::fs::set_permissions(store.join("locked"), std::fs::Permissions::from_mode(0o755))
                .unwrap();
            std::fs::remove_dir_all(&repo).unwrap();
            eprintln!("skipping: this user can read a directory with no permissions");
            return;
        }
        let r = store_size_walk(&repo, 100, &mut |_, _| {});
        std::fs::set_permissions(store.join("locked"), std::fs::Permissions::from_mode(0o755))
            .unwrap();
        match r {
            Err(StoreSizeError::Io(e)) => {
                assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied)
            }
            other => panic!("expected the permission error, got {other:?}"),
        }
        std::fs::remove_dir_all(&repo).unwrap();
    }

    #[test]
    fn a_missing_store_is_still_an_error() {
        let repo = std::env::temp_dir().join(format!("planeter-walk-none-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&repo);
        assert!(matches!(
            store_size_walk(&repo, 100, &mut |_, _| {}),
            Err(StoreSizeError::Io(_))
        ));
        // ...also when the store vanishes after the walk began (the root is not a subdirectory).
        let repo = self::repo();
        let r = store_size_walk(&repo, 100, &mut |step, path| {
            if step == WalkStep::BeforeList && path.ends_with(".prikk") {
                std::fs::remove_dir_all(path).unwrap();
            }
        });
        assert!(
            matches!(r, Err(StoreSizeError::Io(ref e)) if e.kind() == std::io::ErrorKind::NotFound),
            "{r:?}"
        );
        std::fs::remove_dir_all(&repo).unwrap();
    }

    #[test]
    fn the_entry_bound_still_counts_the_entries_that_vanished() {
        let repo = repo();
        let store = repo.join(".prikk");
        for i in 0..10 {
            put(&store.join(format!("f{i}")), 1);
        }
        // Every entry is gone by the time it is looked at: nothing is counted in bytes, and the bound is still reached.
        let r = store_size_walk(&repo, 5, &mut |step, path| {
            if step == WalkStep::BeforeStat {
                std::fs::remove_file(path).unwrap();
            }
        });
        assert!(matches!(r, Err(StoreSizeError::TooManyEntries)), "{r:?}");
        // And within the bound the vanished entries add nothing.
        let repo2 = self::repo();
        for i in 0..4 {
            put(&repo2.join(".prikk").join(format!("g{i}")), 9);
        }
        let ok = store_size_walk(&repo2, 5, &mut |step, path| {
            if step == WalkStep::BeforeStat {
                std::fs::remove_file(path).unwrap();
            }
        });
        assert_eq!(ok.unwrap(), 0);
        std::fs::remove_dir_all(&repo).unwrap();
        std::fs::remove_dir_all(&repo2).unwrap();
    }
}
