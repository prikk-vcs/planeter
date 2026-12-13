#![forbid(unsafe_code)]
//! `planeter-web` — planeter upper (surfaces) layer. See RFC 001/003.
//!
//! The web/API surface over the read path (RFC 003): the **rendering-safety core** ([`sanitize`] —
//! strict HTML/Markdown sanitization; [`security`] — the strict CSP, the security headers, and the
//! isolated content origin for raw bytes), the HTTP/OpenAPI read [`api`] and the server-rendered browse
//! [`ui`], both calling `planeter_core::ReadService` behind the one `authorize(_, Read, _)` gate; the
//! [`principal`] extractor (session cookie or bearer token), the [`cookies`] helpers (CSRF double-submit,
//! `HttpOnly`/`SameSite=Strict`/`Secure`; the provider sign-in's one-time state cookie is `Lax`), sign-in (local password or OIDC) with the login throttles, and
//! the trusted-proxy [`client_ip`](mod@client_ip) rules. Every read-path prikk call runs through the
//! [`gate`]: off the async workers, under a bounded number of concurrent invocations (IS-4).

pub mod account_events;
pub mod account_words;
pub mod api;
pub(crate) mod authn;
pub mod budget;
pub mod catalog;
pub mod changes;
pub mod client_ip;
pub mod cookies;
pub mod creation;
pub mod deliveries;
pub mod door;
pub mod edge;
pub mod errors;
pub mod gate;
pub mod headers;
pub mod hop;
pub mod keys;
pub mod lang_switch;
pub mod multipart;
pub mod openapi;
pub mod principal;
pub mod proposals;
pub mod quota;
pub mod reviews;
pub mod routes;
pub mod sanitize;
pub mod security;
pub mod timefmt;
pub mod transport;
pub mod ui;
pub mod way_back;

pub use api::AppState;
pub use client_ip::{TrustedProxies, bind_allowed, client_ip};
pub use gate::{AuthGate, BlockingGate, PrikkGate};
pub use routes::{Class, Entry, Routes, Surface};
pub use transport::{RateLimiter, TransportRuntime};

/// Every route the web surface serves, with its authorization class (IS-14): the API's and the UI's. The router
/// is built from this and from nothing else, so the table is complete by construction.
pub fn registry() -> Routes {
    api::routes().merge(ui::routes())
}

/// The full application router: the JSON read API under `/api/v1/…` merged with the browse UI.
///
/// Around the routes: unknown `/api/` paths and wrong methods on them answer in the API's one error shape
/// (other unknown paths keep the bare `404` of the UI), and every response passes through the
/// response-policy layer ([`headers`]): cache directives, `Vary`, `Permissions-Policy` and, behind
/// declared trusted proxies, HSTS.
pub fn router(state: AppState) -> axum::Router {
    let for_fallback = state.clone();
    let for_405 = state.clone();
    let for_layer = state.clone();
    let state_for_edge = state.clone();
    let state_for_hop = state.clone();
    registry()
        .build(state)
        .fallback(
            move |uri: axum::http::Uri, headers: axum::http::HeaderMap| {
                let state = for_fallback.clone();
                async move {
                    if uri.path().starts_with("/api/") {
                        api::code_response(&state, errors::ErrorCode::NotFound)
                    } else {
                        ui::edge_page(&state, &headers, uri.path(), ui::EdgePage::NotFound).await
                    }
                }
            },
        )
        .method_not_allowed_fallback(
            move |uri: axum::http::Uri, headers: axum::http::HeaderMap| {
                let state = for_405.clone();
                async move {
                    if uri.path().starts_with("/api/") {
                        let mut resp =
                            api::code_response(&state, errors::ErrorCode::MethodNotAllowed);
                        // The one write route answers POST (and nothing else); every other API route answers GET.
                        if uri.path().ends_with("/transport/propose") {
                            resp.headers_mut().insert(
                                axum::http::header::ALLOW,
                                axum::http::HeaderValue::from_static("POST"),
                            );
                        } else if uri.path().ends_with("/recovery") {
                            resp.headers_mut().insert(
                                axum::http::header::ALLOW,
                                axum::http::HeaderValue::from_static("GET, POST"),
                            );
                        }
                        return resp;
                    }
                    ui::edge_page(&state, &headers, uri.path(), ui::EdgePage::MethodNotAllowed)
                        .await
                }
            },
        )
        // The cross-site hop (RFC 014 Amendment 4): before any route runs, inside everything else (so that the security headers apply).
        .layer(axum::middleware::from_fn_with_state(
            state_for_hop,
            hop::cross_site_hop,
        ))
        .layer(axum::middleware::from_fn_with_state(
            state_for_edge,
            edge::framework_rejections,
        ))
        .layer(axum::extract::DefaultBodyLimit::max(edge::BODY_LIMIT))
        .layer(axum::middleware::from_fn_with_state(
            for_layer,
            headers::response_policy,
        ))
        .layer(axum::middleware::from_fn(lang_switch::remember_path))
        // Outermost: every response under `/account` is `no-store` and `no-referrer`, whatever produced it.
        .layer(axum::middleware::from_fn(headers::own_account_policy))
}
pub use sanitize::{render_markdown, sanitize_html};
pub use security::{
    ContentOrigin, ContentOriginCheck, REFUSE_SAME_HOST, WARN_SAME_HOST, app_csp,
    app_security_headers, check_content_origin, raw_content_headers,
};

/// Serve the read API on `addr` until the process is stopped.
pub async fn serve(state: AppState, addr: std::net::SocketAddr) -> std::io::Result<()> {
    serve_until(state, addr, std::future::pending()).await
}

/// Like [`serve`], and **stops gracefully when `shutdown` completes**: the listener stops accepting, the requests
/// already in flight run to their end, and then this returns. (The caller bounds the drain and decides what a
/// second signal means; see the `planeter` binary.)
pub async fn serve_until(
    state: AppState,
    addr: std::net::SocketAddr,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    serve_on(state, listener, shutdown).await
}

/// Like [`serve_until`], on a listener the caller **already bound**. A caller that announces that it is listening (the `planeter` binary
/// does) binds first, announces after the bind has succeeded, and then calls this: the announcement is then true when it is read, and a
/// connection started at once is queued by the kernel rather than refused.
pub async fn serve_on(
    state: AppState,
    listener: tokio::net::TcpListener,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    // Connect-info gives handlers the TCP peer, which the trusted-proxy rules turn into the client IP.
    axum::serve(
        listener,
        router(state).into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown)
    .await
}
