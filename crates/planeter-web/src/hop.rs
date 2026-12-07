//! The cross-site hop (RFC 014 Amendment 4): **a navigation that starts on planeter's own page is planeter's own.**
//!
//! A person who follows a link to planeter from a chat, a mail or another site arrives with none of the `SameSite=Strict` cookies, so a
//! private repository of their own answers "not found" and a reload does not help (IS-97); the same arrival is given a new CSRF cookie that
//! replaces the one the browser has (IS-99). The cookies stay `Strict`. Instead a request that is *a cross-site navigation* (a `GET` or
//! `HEAD` with `Sec-Fetch-Site: cross-site`, `Sec-Fetch-Mode: navigate`, `Sec-Fetch-Dest: document`) to a page of the application on its own
//! host is answered, **before any route runs**, with a small page of planeter's own: `200`, `no-store`, `no-referrer`, no script, one sentence
//! and a visible link, and `<meta http-equiv="refresh" content="0; url=…">` to **the same path and query**. The next request is started by
//! planeter's own page, so the browser sends the cookies and the person lands where they were going.
//!
//! **What the page is, so that it is not a new door.** It says nothing about the target (the same page for a private repository, a public
//! one and one that does not exist: it reads no session, no database and no repository). The target is the request's own path and query,
//! **emitted only if the path begins with a single `/`**, whose second character (percent-decoded) is not `/` or `\`, which holds no control
//! character (raw or percent-encoded) and which is not overlong; anything else is not hopped and is served as it is today. It sets no CSRF
//! and no session cookie and clears none. It sets one cookie, `planeter_hop` (`Lax`, ten seconds, a fixed value), and a request that carries
//! it is never hopped. Only `GET` and `HEAD`.

use askama::Template;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;

use crate::api::AppState;
use crate::catalog::{Key, T, negotiate_from_headers};
use crate::cookies::{HOP_COOKIE, get_cookie, set_cookie};

/// How long the browser keeps the cookie that says "this arrival was already hopped".
const HOP_COOKIE_SECS: u64 = 10;

/// The longest path-and-query the page will repeat (a longer one is served as it is today).
const TARGET_MAX: usize = 2048;

/// Paths that are not pages of the application: the API, the provider's callback (Amendment 3), the static asset and the raw content.
fn is_a_page(path: &str) -> bool {
    !(path == "/api"
        || path.starts_with("/api/")
        || path == "/login/oidc/callback"
        || path.starts_with("/static/")
        || path.starts_with("/raw/"))
}

/// The answer the pure decision gives.
#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    /// Serve the request as it is.
    Serve,
    /// Answer with the hop page, to this path and query.
    Hop(String),
}

/// A target that stays on this host: one `/` and then not `/` or `\` (also not as `%2f`, `%2F`, `%5c` or `%5C`), no control character (raw or
/// as `%00`-`%1f`, `%7f`), and not overlong.
pub fn safe_target(target: &str) -> bool {
    let bytes = target.as_bytes();
    if bytes.is_empty() || bytes.len() > TARGET_MAX || bytes[0] != b'/' {
        return false;
    }
    if bytes.iter().any(|b| b.is_ascii_control()) || !target.is_ascii() {
        return false;
    }
    // the second character, as the browser will read it
    let rest = &target[1..];
    let lower = rest.to_ascii_lowercase();
    if rest.starts_with(['/', '\\']) || lower.starts_with("%2f") || lower.starts_with("%5c") {
        return false;
    }
    // an encoded control character anywhere
    let b = lower.as_bytes();
    for i in 0..b.len().saturating_sub(2) {
        if b[i] == b'%'
            && let (Some(h), Some(l)) = (hex(b.get(i + 1)), hex(b.get(i + 2)))
        {
            let v = h * 16 + l;
            if v < 0x20 || v == 0x7f {
                return false;
            }
        }
    }
    true
}

fn hex(b: Option<&u8>) -> Option<u8> {
    match *b? {
        c @ b'0'..=b'9' => Some(c - b'0'),
        c @ b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

/// Whether this request is a cross-site navigation to a page of the application, and where the page would send the person. Pure: the
/// request's method, its path and query, its headers, and whether the `Host` is the content host.
pub fn decide(
    method: &Method,
    target: &str,
    headers: &HeaderMap,
    on_content_host: bool,
) -> Decision {
    if !(method == Method::GET || method == Method::HEAD) || on_content_host {
        return Decision::Serve;
    }
    let is = |name: &str, want: &str| headers.get(name).and_then(|v| v.to_str().ok()) == Some(want);
    if !(is("sec-fetch-site", "cross-site")
        && is("sec-fetch-mode", "navigate")
        && is("sec-fetch-dest", "document"))
    {
        return Decision::Serve;
    }
    let path = target.split(['?', '#']).next().unwrap_or("");
    if !is_a_page(path) || get_cookie(headers, HOP_COOKIE).is_some() || !safe_target(target) {
        return Decision::Serve;
    }
    Decision::Hop(target.to_owned())
}

/// The layer: before the routes. It reads no session and touches no store.
pub async fn cross_site_hop(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let target = req
        .uri()
        .path_and_query()
        .map_or_else(|| req.uri().path().to_owned(), |pq| pq.as_str().to_owned());
    // The content host never hops (a raw file is not a page).
    let peer = req
        .extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .map(|c| c.0.ip());
    let host = crate::client_ip::effective_host(peer, req.headers(), &state.trusted_proxies);
    let on_content_host = !state.content_origin.same_host_as_app()
        && state.content_origin.serves_raw_on(host.as_deref());
    match decide(req.method(), &target, req.headers(), on_content_host) {
        Decision::Serve => next.run(req).await,
        Decision::Hop(to) => hop_page(req.method() == Method::HEAD, req.headers(), &to),
    }
}

/// The page itself: four messages through the catalog, no script, a real link. The target is escaped by the template (an attribute value).
#[derive(Template)]
#[template(path = "hop.html")]
struct HopTpl {
    t: T,
    to: String,
}

fn hop_page(head: bool, request_headers: &HeaderMap, to: &str) -> Response {
    let html = HopTpl {
        t: T::new(negotiate_from_headers(request_headers)),
        to: to.to_owned(),
    }
    .render()
    .unwrap_or_default();
    let mut resp = Response::new(if head {
        axum::body::Body::empty()
    } else {
        axum::body::Body::from(html)
    });
    *resp.status_mut() = StatusCode::OK;
    let h = resp.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    if let Ok(v) = HeaderValue::from_str(&set_cookie(HOP_COOKIE, "1", HOP_COOKIE_SECS)) {
        h.append(header::SET_COOKIE, v);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(
        site: Option<&str>,
        mode: Option<&str>,
        dest: Option<&str>,
        cookie: Option<&str>,
    ) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (name, v) in [
            ("sec-fetch-site", site),
            ("sec-fetch-mode", mode),
            ("sec-fetch-dest", dest),
            ("cookie", cookie),
        ] {
            if let Some(v) = v {
                h.insert(name, HeaderValue::from_str(v).unwrap());
            }
        }
        h
    }

    fn cross() -> HeaderMap {
        headers(Some("cross-site"), Some("navigate"), Some("document"), None)
    }

    /// The table of header sets (RFC 014 Amendment 4, D): each header absent, each value that is not the one, the methods, the hosts, the
    /// paths that are not pages and the cookie.
    #[test]
    fn the_table_of_header_sets() {
        let get = Method::GET;
        let to = "/alice/private?tab=x";
        let hop = Decision::Hop(to.to_owned());
        // the one that hops, GET and HEAD
        assert_eq!(decide(&get, to, &cross(), false), hop);
        assert_eq!(decide(&Method::HEAD, to, &cross(), false), hop);
        // each header absent
        assert_eq!(
            decide(
                &get,
                to,
                &headers(None, Some("navigate"), Some("document"), None),
                false
            ),
            Decision::Serve
        );
        assert_eq!(
            decide(
                &get,
                to,
                &headers(Some("cross-site"), None, Some("document"), None),
                false
            ),
            Decision::Serve
        );
        assert_eq!(
            decide(
                &get,
                to,
                &headers(Some("cross-site"), Some("navigate"), None, None),
                false
            ),
            Decision::Serve
        );
        // site: same-origin, same-site, none
        for site in ["same-origin", "same-site", "none", "Cross-Site", ""] {
            assert_eq!(
                decide(
                    &get,
                    to,
                    &headers(Some(site), Some("navigate"), Some("document"), None),
                    false
                ),
                Decision::Serve,
                "{site}"
            );
        }
        // mode and dest that are not a navigation to a document
        for mode in ["cors", "no-cors", "same-origin", "websocket"] {
            assert_eq!(
                decide(
                    &get,
                    to,
                    &headers(Some("cross-site"), Some(mode), Some("document"), None),
                    false
                ),
                Decision::Serve,
                "{mode}"
            );
        }
        for dest in [
            "iframe", "image", "script", "style", "empty", "frame", "embed", "object",
        ] {
            assert_eq!(
                decide(
                    &get,
                    to,
                    &headers(Some("cross-site"), Some("navigate"), Some(dest), None),
                    false
                ),
                Decision::Serve,
                "{dest}"
            );
        }
        // methods that change state, and the others
        for m in [
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ] {
            assert_eq!(decide(&m, to, &cross(), false), Decision::Serve, "{m}");
        }
        // the content host
        assert_eq!(decide(&get, to, &cross(), true), Decision::Serve);
        // what is not a page of the application
        for path in [
            "/api",
            "/api/v1/repos",
            "/login/oidc/callback",
            "/login/oidc/callback?code=x&state=y",
            "/static/app.css",
            "/raw/alice/r/file",
        ] {
            assert_eq!(
                decide(&get, path, &cross(), false),
                Decision::Serve,
                "{path}"
            );
        }
        // a pages that merely look like those
        for path in [
            "/apiary",
            "/login",
            "/login/oidc/start",
            "/staticx",
            "/rawx/a",
        ] {
            assert_eq!(
                decide(&get, path, &cross(), false),
                Decision::Hop(path.to_owned()),
                "{path}"
            );
        }
        // the cookie that says it was hopped; another cookie does not
        assert_eq!(
            decide(
                &get,
                to,
                &headers(
                    Some("cross-site"),
                    Some("navigate"),
                    Some("document"),
                    Some("planeter_hop=1")
                ),
                false
            ),
            Decision::Serve
        );
        assert_eq!(
            decide(
                &get,
                to,
                &headers(
                    Some("cross-site"),
                    Some("navigate"),
                    Some("document"),
                    Some("a=b; planeter_hop=1; c=d")
                ),
                false
            ),
            Decision::Serve
        );
        assert_eq!(
            decide(
                &get,
                to,
                &headers(
                    Some("cross-site"),
                    Some("navigate"),
                    Some("document"),
                    Some("planeter_session=x")
                ),
                false
            ),
            hop
        );
    }

    /// The path rule: only a path on this host is repeated.
    #[test]
    fn the_path_rule() {
        for ok in [
            "/",
            "/a",
            "/alice/r?x=1&y=2",
            "/a%20b",
            "/%41",
            "/a//b",
            "/a/%2f%2f",
            "/a?next=//x.test",
            "/a?next=/\\x.test",
        ] {
            assert!(safe_target(ok), "{ok}");
        }
        let long = format!("/{}", "a".repeat(TARGET_MAX));
        for bad in [
            "",
            "x",
            "a/b",
            "//x.test",
            "//",
            "/\\x.test",
            "/\\",
            "/%2fx.test",
            "/%2Fx.test",
            "/%5cx.test",
            "/%5Cx.test",
            "/%2f%2fx.test",
            "/a\nb",
            "/a\rb",
            "/a\tb",
            "/a\u{0}b",
            "/a%0ab",
            "/a%0D",
            "/a%00",
            "/a%1f",
            "/a%7f",
            "/é",
            "/a\u{7f}",
            long.as_str(),
        ] {
            assert!(!safe_target(bad), "{bad:?}");
        }
        // and the table agrees: a target that is not safe is not hopped
        assert_eq!(
            decide(&Method::GET, "//x.test", &cross(), false),
            Decision::Serve
        );
        assert_eq!(
            decide(&Method::GET, "/%2f%2fx.test", &cross(), false),
            Decision::Serve
        );
    }

    #[test]
    fn the_page_is_the_same_for_every_target_and_escapes_the_one_it_repeats() {
        let h = HeaderMap::new();
        let page = |to: &str| {
            let r = hop_page(false, &h, to);
            let (parts, body) = r.into_parts();
            let bytes = futures_executor_block(body);
            (parts, String::from_utf8(bytes).unwrap())
        };
        let (parts, body) = page("/alice/private");
        assert_eq!(parts.status, StatusCode::OK);
        assert_eq!(parts.headers[header::CACHE_CONTROL], "no-store");
        assert_eq!(parts.headers[header::REFERRER_POLICY], "no-referrer");
        let cookies: Vec<_> = parts
            .headers
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|v| v.to_str().unwrap().to_owned())
            .collect();
        assert_eq!(
            cookies,
            ["planeter_hop=1; Path=/; Max-Age=10; HttpOnly; Secure; SameSite=Lax"]
        );
        assert!(!body.contains("<script"));
        assert!(body.contains("content=\"0; url=/alice/private\""));
        assert!(body.contains("<a href=\"/alice/private\">Continue to the page</a>"));
        // the target is the only thing that changes: the page says nothing about it
        let (_, other) = page("/someone/else");
        assert_eq!(
            body.replace("/alice/private", "X"),
            other.replace("/someone/else", "X")
        );
        // an attribute cannot be broken out of
        let (_, hostile) = page("/a\"><script>x</script>'&");
        assert!(!hostile.contains("<script"), "{hostile}");
        assert!(
            hostile.contains("/a&#34;&#62;&#60;script&#62;x&#60;/script&#62;&#39;&#38;")
                || hostile.contains("&quot;"),
            "{hostile}"
        );
    }

    fn futures_executor_block(body: axum::body::Body) -> Vec<u8> {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(async { axum::body::to_bytes(body, 1 << 20).await.unwrap().to_vec() })
    }
}
