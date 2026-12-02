//! The words an account is described in, **in one place**: the operator's `planeter operator account list` and `show`, and the person's own
//! overview (`/account`), say "yes", "no", "active" and "disabled" through these two functions, so a word changes in both or in neither
//! (RFC 014 Amendment 2, D; the handoff `account-pages-tokens-handoff-v1`, decision 5).

use crate::catalog::{Key, T};
use planeter_core::ScopeAccess;

/// "yes" or "no", in the reader's language.
pub fn yes_no(t: &T, value: bool) -> String {
    t.get(if value {
        Key::OperatorAccountListYes
    } else {
        Key::OperatorAccountListNo
    })
}

/// "active" or "disabled", in the reader's language.
pub fn state_word(t: &T, disabled: bool) -> String {
    t.get(if disabled {
        Key::OperatorAccountListDisabled
    } else {
        Key::OperatorAccountListActive
    })
}

/// A token's scope as a word: `read-only`, `write` or `full` (the operator's `token list` and the person's tokens page).
pub fn scope_word(t: &T, access: ScopeAccess) -> String {
    t.get(match access {
        ScopeAccess::ReadOnly => Key::OperatorTokenListReadOnly,
        ScopeAccess::Write => Key::OperatorTokenListWrite,
        ScopeAccess::Full => Key::OperatorTokenListFull,
    })
}

/// What a scope lets the token do, in a sentence (the operator's `token create` and the person's tokens page).
pub fn scope_sentence(t: &T, access: ScopeAccess) -> String {
    t.get(match access {
        ScopeAccess::ReadOnly => Key::OperatorTokenScopeReadOnly,
        ScopeAccess::Write => Key::OperatorTokenScopeWrite,
        ScopeAccess::Full => Key::OperatorTokenScopeFull,
    })
}
