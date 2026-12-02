//! The words an account is described in, **in one place**: the operator's `planeter operator account list` and `show`, and the person's own
//! overview (`/account`), say "yes", "no", "active" and "disabled" through these two functions, so a word changes in both or in neither
//! (RFC 014 Amendment 2, D; the handoff `account-pages-tokens-handoff-v1`, decision 5).

use crate::catalog::{Key, T};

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
