//! prikk 0.66.0 (PK-110, IS-115): history signed by a key that was **removed**, reached only through branches a trusted key **closed**, is reported by
//! `verify` as `closed_branch_set_aside[]` with **exit 0**: prikk set it aside and the verification passed. The Verification page lists it **apart, only
//! when there is something**, under its own heading, in prikk's own words, with the sentence that counts the closed branches; **the badge and `ok` are
//! prikk's and do not change**. With nothing set aside the page and the document are what they were.
//!
//! A real repository (`archives::closed_branch_set_aside_repo`): A makes `heads/main`, B signs two changes on `heads/old`, A closes `heads/old` and
//! removes B's key. The floor is prikk 0.70.0, so there is no version guard: the tests self-skip only where there is no `prikk` or `prlimit` on `PATH`.

#[path = "../../planeter-transport/tests/support/archives.rs"]
mod archives;

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use tower::ServiceExt;

use planeter_auth::{Authenticator, InsecureStubHasher};
use planeter_core::{HostingService, NullAuditSink, ReadService};
use planeter_store::{
    MembershipStore, Owner, RepoId, RepositoryRecord, RepositoryStore, Visibility,
};
use planeter_store_sqlite::Stores;
use planeter_web::budget::MIB;
use planeter_web::{AppState, BlockingGate, ContentOrigin, PrikkGate, TrustedProxies, router};

const HEADING_EN: &str = "History of a removed key, reached only through closed branches";
const HEADING_JA: &str = "取り除かれた鍵の履歴（閉じられたブランチからのみたどれるもの）";
const RECEIVED_HEADING_EN: &str = "History received under a key this repository has not trusted";

fn have(tool: &str) -> bool {
    Command::new(tool)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("verify-set-aside-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn app(tag: &str, repos: Vec<(&'static str, PathBuf)>) -> Router {
    let stores = Stores::open_in_memory().unwrap();
    let root = scratch(&format!("{tag}-hosting-root"));
    let store = stores.repositories.clone();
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
    let membership: Arc<dyn MembershipStore> = stores.memberships.clone();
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
            stores.accounts.clone(),
            stores.credentials.clone(),
            hasher.clone(),
            hasher,
        )),
        content_origin: ContentOrigin::new("https://raw.planeter.example"),
        sessions: stores.sessions.clone(),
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

/// A repository whose removed key's history is reached only through a closed branch, and a sound one beside it (`good`).
fn world(tag: &str) -> Router {
    let base = scratch(&format!("{tag}-repos"));
    let set_aside = archives::closed_branch_set_aside_repo(&base, "closed");
    let good = archives::Maintainer::new(&base, "good").work;
    app(tag, vec![("closed", set_aside), ("good", good)])
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_real_repository_with_a_set_aside_branch_lists_it_apart_in_both_languages_and_keeps_the_badge()
 {
    if !have("prikk") || !have("prlimit") {
        eprintln!("skipping: needs prikk and prlimit on PATH");
        return;
    }
    let r = world("listed");
    let (s, page) = get(&r, "/alice/closed/verify", "en").await;
    assert_eq!(s, StatusCode::OK, "{page}");
    // the badge is prikk's: verification passed, every stage evaluated
    assert!(page.contains("badge ok\">Verified<"), "{page}");
    assert!(!page.contains("Verification failed"), "{page}");
    // the new part, only here: its heading, the sentence with the count of closed BRANCHES (one, though prikk lists six objects), prikk's words as text
    assert!(page.contains(&format!("<h2>{HEADING_EN}</h2>")), "{page}");
    assert!(
        page.contains("History signed by a key that was removed is reached only through 1 closed branch. A trusted key closed it, so prikk set it aside and the verification passed. Its own words follow, in English."),
        "{page}"
    );
    assert!(
        page.contains("is reached only by closed branches (heads/old): set aside, still readable"),
        "prikk's own sentence: {page}"
    );
    assert_eq!(
        page.matches("set aside, still readable").count(),
        6,
        "one row per object prikk reported: {page}"
    );
    // a set-aside branch is not a received one, and not a failed condition
    assert!(!page.contains(RECEIVED_HEADING_EN), "{page}");
    assert!(!page.contains("What was found"), "{page}");
    // the heading comes before the table of stages
    assert!(page.find(HEADING_EN).unwrap() < page.find("<table>").unwrap());

    // Japanese: the two catalog messages, and prikk's own words stay English
    let (s, ja) = get(&r, "/alice/closed/verify", "ja").await;
    assert_eq!(s, StatusCode::OK, "{ja}");
    assert!(ja.contains(&format!("<h2>{HEADING_JA}</h2>")), "{ja}");
    assert!(
        ja.contains("取り除かれた鍵が署名した履歴は、閉じられたブランチ 1 件からのみたどれます。信頼された鍵が閉じたため、prikk はそれらを検証の対象から外し、検証は通りました。以下は prikk 自身の文言（英語）です。"),
        "{ja}"
    );
    assert!(
        ja.contains("is reached only by closed branches (heads/old): set aside, still readable"),
        "{ja}"
    );
    assert!(!ja.contains(HEADING_EN), "{ja}");

    // the API: prikk's verdict stays `ok`, and the list is beside it with the two counts
    let (s, body) = get(&r, "/api/v1/repos/alice/closed/verify", "en").await;
    assert_eq!(s, StatusCode::OK, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["ok"], true, "{body}");
    assert_eq!(v["failed_conditions"], serde_json::json!([]), "{body}");
    assert_eq!(
        v["closed_branch_set_aside"].as_array().unwrap().len(),
        6,
        "{body}"
    );
    assert_eq!(v["closed_branch_set_aside_total"], 6, "{body}");
    assert_eq!(v["closed_branch_set_aside_branches"], 1, "{body}");
    assert_eq!(v["closed_branch_set_aside"][0]["ref_name"], "heads/old");
    assert!(v.get("received_unadopted").is_none(), "{body}");
    // the saved pages (evidence)
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let _ = std::fs::write(dir.join("verify-closed-branch-set-aside.en.html"), &page);
    let _ = std::fs::write(dir.join("verify-closed-branch-set-aside.ja.html"), &ja);
    let _ = std::fs::write(dir.join("verify-closed-branch-set-aside.api.json"), &body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_nothing_set_aside_the_page_and_the_document_are_what_they_were() {
    if !have("prikk") || !have("prlimit") {
        eprintln!("skipping: needs prikk and prlimit on PATH");
        return;
    }
    // (prikk 0.70.0, the floor, prints the array present and empty here; a prikk that omitted an empty array reads the same: `serde(default)`)
    let r = world("nothing");
    for lang in ["en", "ja"] {
        let (s, page) = get(&r, "/alice/good/verify", lang).await;
        assert_eq!(s, StatusCode::OK, "{page}");
        assert!(page.contains("badge ok\">"), "{page}");
        for heading in [HEADING_EN, HEADING_JA] {
            assert!(!page.contains(heading), "{lang}: {page}");
        }
        assert!(!page.contains("is reached only through"), "{lang}");
        assert!(!page.contains("閉じられたブランチ"), "{lang}");
        // the markup around the new block is the old markup, byte for byte: the intro paragraph, one empty line (the old `{% endif %}` of the
        // findings) and the table
        assert!(
            page.contains("</p>\n\n<table>\n<caption class=\"visually-hidden\">"),
            "{lang}: {page}"
        );
        if lang == "en" {
            let _ = std::fs::write(
                PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("verify-nothing-set-aside.en.html"),
                &page,
            );
        }
    }
    let (_, body) = get(&r, "/api/v1/repos/alice/good/verify", "en").await;
    assert!(!body.contains("closed_branch_set_aside"), "{body}");
    assert!(body.contains("\"ok\":true"), "{body}");
}
