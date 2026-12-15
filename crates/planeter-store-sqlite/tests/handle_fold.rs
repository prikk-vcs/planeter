//! **R-4 for the handle key** (RFC 016 Amendment 1; handoff 5, T5): two handles are the same name to a person when they differ only by case,
//! and "case" is **ASCII case folding**, nothing wider. Two places decide it: Rust (`planeter_core::creation::handle_key`, which is
//! `to_ascii_lowercase`, stored with the account) and the engine's SQL (`lower(...)`, which `handle_taken` applies to the organizations, the teams and
//! the owners of repositories, whose keys are **not stored yet**). They must agree on **every character**, or two handles one of them calls the same
//! and the other does not could both exist.
//!
//! The handle rules admit ASCII only (`check_new_handle`: `a-z`, `0-9`, `.`, `_`, `-`; `check_owner_handle` for the handles that already exist: shown
//! below). This test does not trust the rule to keep it so: it compares the two folds on **every Unicode scalar value**, so a character that one folds
//! and the other does not, or that they fold to different things, fails here by name.

use planeter_core::creation::{check_new_handle, check_owner_handle, handle_key};
use planeter_store_sqlite::SqliteDb;

/// Every Unicode scalar value, in order, as one string (about 4 MB).
fn every_char() -> String {
    (0..=0x10_FFFFu32).filter_map(char::from_u32).collect()
}

fn sql_lower(db: &SqliteDb, text: &str) -> String {
    let conn = db.lock().unwrap();
    conn.query_row("SELECT lower(?1)", [text], |r| r.get(0))
        .unwrap()
}

#[test]
fn sql_lower_and_the_rust_key_agree_on_every_character_and_fold_no_non_ascii_character() {
    let db = SqliteDb::open_in_memory().unwrap();
    let all = every_char();
    let rust = handle_key(&all);
    let sql = sql_lower(&db, &all);
    // The two folds agree on the whole range at once; if not, find the characters, one by one, so the failure names them.
    if rust != sql {
        let wrong: Vec<char> = all
            .chars()
            .filter(|c| {
                let one = c.to_string();
                handle_key(&one) != sql_lower(&db, &one)
            })
            .take(20)
            .collect();
        panic!("the Rust key and SQL lower() fold differently: {wrong:?}");
    }
    // A non-ASCII character is folded by neither: its key is itself (so `É` and `é` are two names, in Rust and in SQL, and the handle rules
    // do not admit either).
    for c in all.chars().filter(|c| !c.is_ascii()) {
        let one = c.to_string();
        assert_eq!(handle_key(&one), one, "Rust folded {c:?}");
        assert_eq!(sql_lower(&db, &one), one, "SQL folded {c:?}");
    }
    // The ASCII range folds `A-Z` and nothing else.
    for c in all.chars().filter(char::is_ascii) {
        let one = c.to_string();
        let folded = if c.is_ascii_uppercase() {
            c.to_ascii_lowercase().to_string()
        } else {
            one.clone()
        };
        assert_eq!(handle_key(&one), folded, "Rust, {c:?}");
        assert_eq!(sql_lower(&db, &one), folded, "SQL, {c:?}");
    }
}

#[test]
fn the_handle_rules_admit_ascii_only_so_the_fold_never_meets_a_character_it_does_not_share() {
    let reserved = |_: &str| false;
    let mut admitted_new = 0;
    let mut admitted_owner = 0;
    for c in (0..=0x10_FFFFu32).filter_map(char::from_u32) {
        // A character is "admitted" when a handle made of it (between two letters, so that the start and end rules are not what refuse it) is.
        let handle = format!("a{c}a");
        if check_new_handle(&handle, &reserved).is_ok() {
            admitted_new += 1;
            assert!(c.is_ascii(), "a new handle admits {c:?}");
        }
        if check_owner_handle(&handle, &reserved).is_ok() {
            admitted_owner += 1;
            assert!(c.is_ascii(), "an owner handle admits {c:?}");
        }
    }
    // Lowercase letters, digits, `.`, `_`, `-` for a new handle: 26 + 10 + 3.
    assert_eq!(admitted_new, 39);
    // An owner handle that already exists: ASCII letters of both cases, digits, `.`, `_`, `-`, `@`, `+`, `~`: 52 + 10 + 6.
    assert_eq!(admitted_owner, 68);
}
