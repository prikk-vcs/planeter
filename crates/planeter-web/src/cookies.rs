//! Minimal cookie handling (no crate): read one cookie from a `Cookie` header, and format `Set-Cookie`
//! values that are `HttpOnly`, `SameSite=Strict`, `Secure`, `Path=/` — the browser-session posture
//! WEB-05/`STD-6` requires. **One cookie is `SameSite=Lax`**: the one-time state of a sign-in through a provider (see `same_site`, below). TLS is proxy-terminated (owner ruling 2026-09-23), so `Secure` is always set;
//! browsers treat `localhost` as a secure context for development.

use axum::http::HeaderMap;

pub const SESSION_COOKIE: &str = "planeter_session";
pub const CSRF_COOKIE: &str = "planeter_csrf";
pub const OIDC_STATE_COOKIE: &str = "planeter_oidc_state";
/// Says "this arrival was already hopped" for ten seconds (RFC 014 Amendment 4): `Lax`, a fixed value, no data.
pub const HOP_COOKIE: &str = "planeter_hop";

/// The value of cookie `name` from the request's `Cookie` header(s), if present.
pub fn get_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(axum::http::header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|kv| {
            let (k, v) = kv.trim().split_once('=')?;
            (k == name).then(|| v.to_owned())
        })
        .next()
}

/// The `SameSite` of a cookie. `Strict`, but for the one-time state of a sign-in through a provider (RFC 014 Amendment 3, A): that
/// cookie has to come back with a navigation **the provider's own page started**, which is another site's, and a browser sends no `Strict`
/// cookie with it. It holds only the state, which must equal the query's and is consumed once at the server, with PKCE.
fn same_site(name: &str) -> &'static str {
    if name == OIDC_STATE_COOKIE || name == HOP_COOKIE {
        "Lax"
    } else {
        "Strict"
    }
}

/// A `Set-Cookie` value for a session-style cookie with a lifetime in seconds.
pub fn set_cookie(name: &str, value: &str, max_age_secs: u64) -> String {
    let same_site = same_site(name);
    format!(
        "{name}={value}; Path=/; Max-Age={max_age_secs}; HttpOnly; Secure; SameSite={same_site}"
    )
}

/// A `Set-Cookie` value that clears `name`.
pub fn clear_cookie(name: &str) -> String {
    let same_site = same_site(name);
    format!("{name}=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite={same_site}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::header::COOKIE;

    #[test]
    fn reads_the_named_cookie_among_several() {
        let mut h = HeaderMap::new();
        h.insert(COOKIE, "a=1; planeter_session=abc; b=2".parse().unwrap());
        assert_eq!(get_cookie(&h, SESSION_COOKIE).as_deref(), Some("abc"));
        assert_eq!(get_cookie(&h, "zzz"), None);
    }

    /// Every cookie of planeter's with all its attributes (the language cookie is the catalog's). A change to one is a change here.
    #[test]
    fn each_cookie_has_exactly_these_attributes() {
        let table = [
            (
                set_cookie(SESSION_COOKIE, "v", 60),
                "planeter_session=v; Path=/; Max-Age=60; HttpOnly; Secure; SameSite=Strict",
            ),
            (
                clear_cookie(SESSION_COOKIE),
                "planeter_session=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Strict",
            ),
            (
                set_cookie(CSRF_COOKIE, "v", 60),
                "planeter_csrf=v; Path=/; Max-Age=60; HttpOnly; Secure; SameSite=Strict",
            ),
            (
                clear_cookie(CSRF_COOKIE),
                "planeter_csrf=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Strict",
            ),
            (
                set_cookie(OIDC_STATE_COOKIE, "v", 600),
                "planeter_oidc_state=v; Path=/; Max-Age=600; HttpOnly; Secure; SameSite=Lax",
            ),
            (
                clear_cookie(OIDC_STATE_COOKIE),
                "planeter_oidc_state=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax",
            ),
            (
                crate::catalog::lang_cookie("ja"),
                "planeter_lang=ja; Path=/; Max-Age=31536000; Secure; SameSite=Lax",
            ),
        ];
        for (made, wanted) in table {
            assert_eq!(made, wanted);
        }
    }
}
