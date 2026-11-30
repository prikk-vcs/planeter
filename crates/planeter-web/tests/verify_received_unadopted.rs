//! prikk 0.60.0 (RFC 172, design D; ledger PK-96): history received under a key the repository has not adopted is reported by `verify` as
//! `received_unadopted[]` with **exit 0** (0.58.0 and 0.59.0 failed the verdict instead). The Verification page lists it **apart, only when there is
//! something**, under its own heading, in prikk's own words, with "This history is not verified."; **the badge and `ok` are prikk's and do not
//! change** (prikk says the verification passed). With nothing received the page is what it was.
//!
//! A real repository: maintainer A imports, without adopting, the archive of maintainer B (another key), so B's ref sits under `remotes/`. The tests
//! self-skip, saying why, on a prikk older than 0.60.0 (there the same repository fails the verdict, which `verify_failure.rs` and the stage tests cover).

#[path = "../../planeter-transport/tests/support/archives.rs"]
mod archives;

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use tower::ServiceExt;

use planeter_auth::{
    Authenticator, InMemoryAccountStore, InMemoryCredentialStore, InMemorySessionStore,
    InsecureStubHasher,
};
use planeter_core::{HostingService, NullAuditSink, ReadService};
use planeter_store::{
    InMemoryMembershipStore, InMemoryRepositoryStore, MembershipStore, Owner, RepoId,
    RepositoryRecord, RepositoryStore, Visibility,
};
use planeter_web::budget::MIB;
use planeter_web::{AppState, BlockingGate, ContentOrigin, PrikkGate, TrustedProxies, router};

const HEADING_EN: &str = "History received under a key this repository has not trusted";
const HEADING_JA: &str = "このリポジトリが信頼していない鍵で受け取った履歴";

fn prikk_at_least_0_60() -> bool {
    let Ok(out) = Command::new("prikk").arg("--version").output() else {
        return false;
    };
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let v: Vec<u64> = text
        .split_whitespace()
        .last()
        .unwrap_or("")
        .split('.')
        .filter_map(|n| n.parse().ok())
        .collect();
    v.len() == 3 && (v[0], v[1]) >= (0, 60)
}

fn have(tool: &str) -> bool {
    Command::new(tool)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("verify-received-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn app(tag: &str, repos: Vec<(&'static str, PathBuf)>) -> Router {
    let root = scratch(&format!("{tag}-hosting-root"));
    let store = Arc::new(InMemoryRepositoryStore::new());
    for (i, (name, path)) in repos.into_iter().enumerate() {
        store
            .create(RepositoryRecord {
                repo_id: RepoId::new(format!("r{i}")),
                owner: Owner::User("alice".into()),
                name: name.into(),
                visibility: Visibility::Public,
                created_at: 0,
                prikk_format_version: None,
                proposals: Default::default(),
                path,
            })
            .unwrap();
    }
    let hosting = HostingService::new(root, store as Arc<dyn RepositoryStore>)
        .with_sandbox(planeter_prikk::Sandbox::Unconfined);
    let membership: Arc<dyn MembershipStore> = Arc::new(InMemoryMembershipStore::new());
    let read = Arc::new(ReadService::new(
        Arc::new(hosting),
        membership,
        Arc::new(NullAuditSink),
    ));
    let hasher = Arc::new(InsecureStubHasher);
    router(AppState {
        read,
        gate: Arc::new(PrikkGate::default().with_budget(2048 * MIB)),
        auth_gate: Arc::new(BlockingGate::auth_default()),
        auth: Arc::new(Authenticator::new(
            Arc::new(InMemoryAccountStore::new()),
            Arc::new(InMemoryCredentialStore::new()),
            hasher.clone(),
            hasher,
        )),
        content_origin: ContentOrigin::new("https://raw.planeter.example"),
        sessions: Arc::new(InMemorySessionStore::new()),
        now_unix: || 1_000_000,
        login_throttle: Arc::new(planeter_auth::LoginThrottle::default()),
        ip_throttle: Arc::new(planeter_auth::LoginThrottle::new(20, 15 * 60)),
        trusted_proxies: Arc::new(TrustedProxies::default()),
        oidc: None,
        transport: None,
        creation: None,
    })
}

async fn get(r: &Router, uri: &str, lang: &str) -> (StatusCode, String) {
    let resp = r
        .clone()
        .oneshot(
            Request::builder()
                .uri(uri)
                .header(header::HOST, "forge.example")
                .header(header::ACCEPT_LANGUAGE, lang)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

/// A repository holding **received history under a key it has not adopted**, and a sound one beside it (`good`).
fn world(tag: &str) -> Router {
    let base = scratch(&format!("{tag}-repos"));
    // A took B's history in without adopting B's key: B's ref is under `remotes/`, B's blocks are sealed by a key A does not trust.
    let (_archive, _keys) = archives::unverifiable_archive(&base, "recv");
    let recv = base.join("recv-a");
    let good = archives::Maintainer::new(&base, "good").work;
    app(tag, vec![("recv", recv), ("good", good)])
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_real_repository_with_received_history_lists_it_apart_in_both_languages_and_keeps_the_badge()
 {
    if !have("prikk") || !have("prlimit") || !prikk_at_least_0_60() {
        eprintln!(
            "skipping: needs prikk 0.60.0 or later (and prlimit): older versions fail the verdict for this repository instead"
        );
        return;
    }
    let r = world("listed");
    let (s, page) = get(&r, "/alice/recv/verify", "en").await;
    assert_eq!(s, StatusCode::OK, "{page}");
    // the badge is prikk's: verification passed, every stage evaluated
    assert!(page.contains("badge ok\">Verified<"), "{page}");
    assert!(!page.contains("Verification failed"), "{page}");
    // the new part, only here: its heading, the sentence with the count, and prikk's own words as text
    assert!(page.contains(&format!("<h2>{HEADING_EN}</h2>")), "{page}");
    assert!(
        page.contains("This history is not verified. prikk reported 2 items; its own words follow, in English."),
        "{page}"
    );
    assert!(
        page.contains("which this repository has not adopted, is not verified"),
        "prikk's own sentence: {page}"
    );
    // escaped as text: the sentence names `<hex>`, which must not become markup
    assert!(
        page.contains("&#60;hex&#62;") && !page.contains("<hex>"),
        "{page}"
    );
    let key = page
        .split("<code>ed25519-")
        .nth(1)
        .and_then(|t| t.split("</code>").next())
        .expect("a key id");
    assert_eq!(key.len(), 16, "the key id, as prikk names it: {key}");
    // the heading comes before the table of stages, after nothing that says "found"
    assert!(page.find(HEADING_EN).unwrap() < page.find("<table>").unwrap());
    assert!(
        !page.contains("What was found"),
        "it is not a failed condition: {page}"
    );

    // Japanese: the two catalog messages, and prikk's own words stay English
    let (s, ja) = get(&r, "/alice/recv/verify", "ja").await;
    assert_eq!(s, StatusCode::OK, "{ja}");
    assert!(ja.contains(&format!("<h2>{HEADING_JA}</h2>")), "{ja}");
    assert!(
        ja.contains("この履歴は検証されていません。prikk が報告した項目は 2 件です。以下は prikk 自身の文言（英語）です。"),
        "{ja}"
    );
    assert!(
        ja.contains("which this repository has not adopted, is not verified"),
        "{ja}"
    );
    assert!(!ja.contains(HEADING_EN), "{ja}");

    // the API: prikk's verdict stays `ok`, and the array is listed beside it
    let (s, body) = get(&r, "/api/v1/repos/alice/recv/verify", "en").await;
    assert_eq!(s, StatusCode::OK, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["ok"], true, "{body}");
    assert_eq!(v["failed_conditions"], serde_json::json!([]), "{body}");
    assert_eq!(
        v["received_unadopted"].as_array().unwrap().len(),
        2,
        "{body}"
    );
    assert_eq!(v["received_unadopted_total"], 2, "{body}");
    assert_eq!(
        v["received_unadopted"][0]["key_id"],
        format!("ed25519-{key}")
    );
    // the saved pages (evidence)
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let _ = std::fs::write(dir.join("verify-received-unadopted.en.html"), &page);
    let _ = std::fs::write(dir.join("verify-received-unadopted.ja.html"), &ja);
    let _ = std::fs::write(dir.join("verify-received-unadopted.api.json"), &body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_nothing_received_the_page_and_the_document_are_what_they_were() {
    if !have("prikk") || !have("prlimit") {
        eprintln!("skipping: needs prikk and prlimit on PATH");
        return;
    }
    // (runs on every prikk version: with 0.58.0 and 0.59.0 the array is absent, with 0.60.0 it is empty)
    let r = world("nothing");
    for lang in ["en", "ja"] {
        let (s, page) = get(&r, "/alice/good/verify", lang).await;
        assert_eq!(s, StatusCode::OK, "{page}");
        assert!(page.contains("badge ok\">"), "{page}");
        for heading in [HEADING_EN, HEADING_JA] {
            assert!(!page.contains(heading), "{lang}: {page}");
        }
        assert!(!page.contains("This history is not verified"), "{lang}");
        assert!(!page.contains("検証されていません"), "{lang}");
        // the markup around the new block is the old markup, byte for byte: the intro paragraph, one empty line (the old `{% endif %}` of the
        // findings) and the table
        assert!(
            page.contains("</p>\n\n<table>\n<caption class=\"visually-hidden\">"),
            "{lang}: {page}"
        );
        if lang == "en" {
            let _ = std::fs::write(
                PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("verify-nothing-received.en.html"),
                &page,
            );
        }
    }
    let (_, body) = get(&r, "/api/v1/repos/alice/good/verify", "en").await;
    assert!(!body.contains("received_unadopted"), "{body}");
    assert!(body.contains("\"ok\":true"), "{body}");
}
