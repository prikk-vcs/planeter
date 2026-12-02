//! The way back after a sign-in (RFC 014 Amendment 2, D 5; the handoff `account-pages-tokens-handoff-v1`, decision 10).
//!
//! A person who is sent to the sign-in page from a page of their own account comes back to that page. **The way back is one of a fixed list of
//! local pages named here**, never a value of the request: [`WayBack`] has one member per page, a short code names it (`/login?return=…`), and
//! [`WayBack::from_code`] maps a code to a member **or to nothing**. The code is carried through both sign-in paths (the password form's hidden
//! field; the provider's pending login, which the server keeps and the browser never sees), used once, and **an unknown or missing code means the
//! home page** ([`destination`]). Nothing the request says is ever put in a `Location`.

/// A page a sign-in may return to. A new page is a new member here, and nowhere else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WayBack {
    /// `/account/tokens`: the tokens page, which needs a recent sign-in.
    AccountTokens,
}

impl WayBack {
    /// Every member, for the tests.
    pub const ALL: [WayBack; 1] = [WayBack::AccountTokens];

    /// The short code in a sign-in link (`/login?return=account-tokens`).
    pub fn code(self) -> &'static str {
        match self {
            WayBack::AccountTokens => "account-tokens",
        }
    }

    /// The local path this member names: written here, never built from anything a request sent.
    pub fn path(self) -> &'static str {
        match self {
            WayBack::AccountTokens => "/account/tokens",
        }
    }

    /// The member a code names, or `None` for anything else: a made-up value, an address, an empty string, a long one. A comparison with the
    /// codes of the list and nothing more (no parsing, no decoding).
    pub fn from_code(code: &str) -> Option<WayBack> {
        WayBack::ALL.into_iter().find(|w| w.code() == code)
    }
}

/// Where a sign-in ends: the page its code names, or the home page for a missing, empty or unknown code.
pub fn destination(code: Option<&str>) -> &'static str {
    code.and_then(WayBack::from_code).map_or("/", WayBack::path)
}

/// The sign-in page's address for a way back: `/login` alone for none, `/login?return={code}` for a member.
pub fn sign_in_address(back: Option<WayBack>) -> String {
    match back {
        Some(w) => format!("/login?return={}", w.code()),
        None => "/login".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_names_a_member_and_nothing_else_does() {
        assert_eq!(
            WayBack::from_code("account-tokens"),
            Some(WayBack::AccountTokens)
        );
        for code in [
            "",
            "https://evil.example/",
            "//evil.example",
            "/account/../x",
            "/account/tokens",
            "ACCOUNT-TOKENS",
            "account-tokens ",
            "account-tokens\n",
            "account%2Dtokens",
            &"x".repeat(5000),
        ] {
            assert_eq!(WayBack::from_code(code), None, "{code:?}");
            assert_eq!(destination(Some(code)), "/", "{code:?}");
        }
        assert_eq!(destination(None), "/");
        assert_eq!(destination(Some("account-tokens")), "/account/tokens");
    }

    #[test]
    fn every_member_round_trips_and_names_a_local_path() {
        for w in WayBack::ALL {
            assert_eq!(WayBack::from_code(w.code()), Some(w));
            assert!(w.path().starts_with('/') && !w.path().starts_with("//"));
            assert!(!w.path().contains(".."));
            assert_eq!(
                sign_in_address(Some(w)),
                format!("/login?return={}", w.code())
            );
        }
        assert_eq!(sign_in_address(None), "/login");
    }
}
