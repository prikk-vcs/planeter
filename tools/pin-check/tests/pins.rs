//! The pin gate: it passes on the real repository and fails on each planted violation (RFC 010 D-5).
//! Planted fixtures are temporary directories, never files in the repository.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SHA: &str = "3d3c42e5aac5ba805825da76410c181273ba90b1";
const DIGEST: &str = "sha256:7c7b2c966bc9ee8cedfeef67e0e279108992c77681fa595db4a9d65c06ccc587";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A scratch repository with the given `(relative path, body)` files.
fn fixture(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pins-{name}"));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    for (rel, body) in files {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
    }
    root
}

fn run(root: &Path) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_planeter-pin-check"))
        .arg(root)
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.code().unwrap(), text)
}

fn workflow(body: &str) -> String {
    format!("name: t\non: push\njobs:\n  j:\n    runs-on: ubuntu-24.04\n    steps:\n{body}")
}

fn expect_fail(name: &str, files: &[(&str, &str)], needles: &[&str]) {
    let (code, text) = run(&fixture(name, files));
    assert_eq!(code, 1, "{name}: {text}");
    for n in needles {
        assert!(text.contains(n), "{name}: {n:?} missing from:\n{text}");
    }
}

#[test]
fn the_real_repository_passes() {
    let (code, text) = run(&repo_root());
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("OK"), "{text}");
}

#[test]
fn a_fully_pinned_chain_passes() {
    let wf = workflow(&format!(
        "      - uses: actions/checkout@{SHA} # v7.0.1\n      - uses: ./local-action\n      - run: rustup toolchain install 1.99.0 --profile minimal\n      - run: rustup component add clippy\n"
    ));
    let df = format!("FROM debian:bookworm-slim@{DIGEST} AS base\nFROM base\nFROM scratch\n");
    let (code, text) = run(&fixture(
        "ok",
        &[
            (".github/workflows/ci.yml", &wf),
            ("Dockerfile", &df),
            ("rust-toolchain.toml", "[toolchain]\nchannel = \"1.99.0\"\n"),
            (
                "README.md",
                "uses: actions/checkout@v7 (prose is not scanned)\n",
            ),
        ],
    ));
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_mutable_tag_is_named_with_file_and_line() {
    let wf = workflow("      - uses: actions/checkout@v7\n");
    expect_fail(
        "tag",
        &[(".github/workflows/ci.yml", &wf)],
        &[".github/workflows/ci.yml:7:", "\"v7\"", "40-hex"],
    );
}

#[test]
fn a_branch_ref_and_a_missing_ref_and_a_short_sha_fail() {
    let wf = workflow(
        "      - uses: dtolnay/rust-toolchain@stable\n      - uses: actions/checkout\n      - uses: actions/checkout@3d3c42e\n",
    );
    expect_fail(
        "refs",
        &[(".github/workflows/r.yml", &wf)],
        &["\"stable\"", "has no @<commit SHA>", "\"3d3c42e\""],
    );
}

#[test]
fn a_channel_toolchain_fails_in_every_form() {
    let wf = workflow(&format!(
        "      - uses: dtolnay/rust-toolchain@{SHA}\n        with:\n          toolchain: stable\n      - run: rustup default nightly\n"
    ));
    expect_fail(
        "channel",
        &[
            (".github/workflows/c.yml", &wf),
            ("rust-toolchain.toml", "[toolchain]\nchannel = \"stable\"\n"),
        ],
        &[
            "toolchain \"stable\" is not an explicit X.Y.Z",
            "rustup selects a toolchain by channel",
            "channel \"stable\" is not an explicit X.Y.Z",
        ],
    );
}

#[test]
fn a_from_without_a_digest_fails() {
    expect_fail(
        "from",
        &[(
            "Dockerfile",
            "FROM debian:bookworm-slim\nFROM --platform=linux/amd64 rust@sha256:abc\n",
        )],
        &[
            "Dockerfile:1:",
            "no @sha256: digest",
            "malformed sha256 digest",
        ],
    );
}

#[test]
fn a_from_built_from_a_variable_fails() {
    expect_fail(
        "arg",
        &[("Dockerfile", "ARG BASE=debian\nFROM ${BASE}\n")],
        &["built from a variable"],
    );
}

#[test]
fn a_service_image_and_a_docker_action_without_a_digest_fail() {
    let wf = workflow(
        "      - uses: docker://alpine:3.20\n      - name: x\n        image: postgres:16\n",
    );
    expect_fail(
        "images",
        &[(".github/workflows/i.yml", &wf)],
        &["docker action", "image \"postgres:16\""],
    );
}

#[test]
fn a_second_toolchain_version_fails_and_names_the_files() {
    let ci = workflow("      - run: rustup toolchain install 1.99.0 --profile minimal\n");
    let release = workflow("      - run: rustup toolchain install 1.98.1 --profile minimal\n");
    expect_fail(
        "two-toolchains",
        &[
            (".github/workflows/ci.yml", &ci),
            (".github/workflows/release.yml", &release),
        ],
        &[
            ".github/workflows/ci.yml:7:",
            ".github/workflows/release.yml:7:",
            "disagrees with the other workflows",
            "1.99.0 in .github/workflows/ci.yml",
            "1.98.1 in .github/workflows/release.yml",
        ],
    );
}

#[test]
fn one_toolchain_version_across_workflows_passes() {
    let wf = workflow("      - run: rustup toolchain install 1.99.0 --profile minimal\n");
    let (code, text) = run(&fixture(
        "one-toolchain",
        &[
            (".github/workflows/ci.yml", &wf),
            (".github/workflows/supply-chain.yml", &wf),
        ],
    ));
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_moving_runner_label_fails_in_runs_on_and_in_a_matrix() {
    let wf = "name: t\non: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps: []\n  b:\n    runs-on: ${{ matrix.os }}\n    strategy:\n      matrix:\n        include:\n          - target: x\n            os: macos-latest\n          - target: y\n            os: ubuntu-24.04-arm\n    steps: []\n  c:\n    runs-on: [self-hosted, windows-latest]\n    steps: []\n";
    expect_fail(
        "latest",
        &[(".github/workflows/l.yml", wf)],
        &[
            ".github/workflows/l.yml:5:",
            "\"ubuntu-latest\"",
            ".github/workflows/l.yml:13:",
            "\"macos-latest\"",
            "\"windows-latest\"",
            "3 mutable reference(s)",
        ],
    );
}

#[test]
fn a_bad_root_is_a_usage_error() {
    let (code, _) = run(Path::new("/definitely/not/a/directory"));
    assert_eq!(code, 2);
}

// ---- IS-32: the declared minimum compiler is the `msrv` job's, and nothing else's ----

/// A CI workflow with a build job on `build` and a job `msrv_id` on `msrv`.
fn two_job_ci(msrv_id: &str, build: &str, msrv: &str) -> String {
    format!(
        "name: t\non: push\njobs:\n  build:\n    runs-on: ubuntu-24.04\n    steps:\n      - run: rustup toolchain install {build} --profile minimal\n  {msrv_id}:\n    runs-on: ubuntu-24.04\n    steps:\n      - run: rustup toolchain install {msrv} --profile minimal\n"
    )
}

fn manifest(rust_version: &str) -> String {
    format!("[workspace.package]\nedition = \"2024\"\nrust-version = \"{rust_version}\"\n")
}

#[test]
fn the_msrv_job_may_differ_from_the_build_compiler_when_it_equals_rust_version() {
    let ci = two_job_ci("msrv", "1.99.0", "1.88.0");
    for declared in ["1.88.0", "1.88"] {
        let (code, text) = run(&fixture(
            "msrv-ok",
            &[
                (".github/workflows/ci.yml", &ci),
                ("Cargo.toml", &manifest(declared)),
            ],
        ));
        assert_eq!(code, 0, "{declared}: {text}");
    }
}

#[test]
fn a_planted_mismatch_between_the_msrv_job_and_rust_version_fails_and_names_both_files() {
    let ci = two_job_ci("msrv", "1.99.0", "1.87.0");
    expect_fail(
        "msrv-mismatch",
        &[
            (".github/workflows/ci.yml", &ci),
            ("Cargo.toml", &manifest("1.88.0")),
        ],
        &[
            ".github/workflows/ci.yml:11:",
            "job `msrv` builds with \"1.87.0\"",
            "Cargo.toml:3 declares rust-version 1.88.0",
        ],
    );
}

#[test]
fn a_declared_minimum_with_no_msrv_job_fails_and_names_cargo_toml() {
    let ci = workflow("      - run: rustup toolchain install 1.99.0 --profile minimal\n");
    expect_fail(
        "msrv-missing",
        &[
            (".github/workflows/ci.yml", &ci),
            ("Cargo.toml", &manifest("1.88.0")),
        ],
        &[
            "Cargo.toml:3:",
            "rust-version 1.88.0 is declared but no job `msrv`",
        ],
    );
}

#[test]
fn only_a_job_named_msrv_is_exempt_from_the_one_compiler_rule() {
    // Same two versions, but the second job is not called `msrv`: it is a second compiler.
    let ci = two_job_ci("lint", "1.99.0", "1.88.0");
    expect_fail(
        "msrv-wrong-name",
        &[
            (".github/workflows/ci.yml", &ci),
            ("Cargo.toml", &manifest("1.88.0")),
        ],
        &["disagrees with the other workflows", "no job `msrv`"],
    );
}

#[test]
fn the_msrv_job_does_not_count_towards_the_build_compilers_agreement() {
    // Build jobs in two files agree; the msrv job is a third version and is checked on its own.
    let a = two_job_ci("msrv", "1.99.0", "1.88.0");
    let b = workflow("      - run: rustup toolchain install 1.99.0 --profile minimal\n");
    let (code, text) = run(&fixture(
        "msrv-third-version",
        &[
            (".github/workflows/ci.yml", &a),
            (".github/workflows/release.yml", &b),
            ("Cargo.toml", &manifest("1.88.0")),
        ],
    ));
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_channel_in_the_msrv_job_is_still_refused() {
    let ci = two_job_ci("msrv", "1.99.0", "stable");
    expect_fail(
        "msrv-channel",
        &[
            (".github/workflows/ci.yml", &ci),
            ("Cargo.toml", &manifest("1.88.0")),
        ],
        &["rustup selects a toolchain by channel"],
    );
}

// ---------------------------------------------------------------- the rehearsal cannot reach the real package (RFC 010 D-10)

/// The three steps of the image gate: run the image the job built and check the binary's glibc needs against the image's (D-51), then
/// create and read a repository in it (RFC 010 Amendment 3).
const GATE: &str = r#"      - name: Run the image
        run: |
          IMAGE_ID="$(cat image-id.txt)"
          printf '%s\n' "${IMAGE_ID}" | grep -Eqx 'sha256:[0-9a-f]{64}'
          docker run --rm "${IMAGE_ID}" --version
      - name: Check the glibc needs
        run: cargo run --locked -p planeter-glibc-check -- ctx/amd64/planeter "$(docker run --rm --entrypoint ldd "${IMAGE_ID}" --version | head -n 1)"
      - name: The image creates and reads a repository
        run: |
          IMAGE_ID="$(cat image-id.txt)"
          tools/image-gate/run.sh "${IMAGE_ID}"
"#;

/// A release-shaped workflow: the real publish steps are push-only (one by its job's `if`), the rehearsal
/// steps are rehearsal-only and name only the rehearsal package.
fn release_shaped(extra_rehearsal_step: &str) -> String {
    format!(
        r#"name: r
on:
  push:
    tags: ["[0-9]+.[0-9]+.[0-9]+"]
  workflow_dispatch:
    inputs:
      mode:
        type: choice
        options: [dry-run, rehearsal]
jobs:
  image:
    runs-on: ubuntu-24.04
    steps:
      - name: BuildKit builder
        run: docker buildx create --name b --driver docker-container --driver-opt image=moby/buildkit@{DIGEST} --use
{GATE}      - name: Log in to ghcr
        if: github.event_name == 'push'
        env:
          GH_TOKEN: ${{{{ secrets.GITHUB_TOKEN }}}}
        run: printf '%s' "$GH_TOKEN" | docker login ghcr.io -u "$GITHUB_ACTOR" --password-stdin
      - name: Build image (dry run)
        if: inputs.mode == 'dry-run'
        run: docker buildx build --output type=cacheonly .
      - name: Build and push (rehearsal)
        id: rehearsal_push
        if: inputs.mode == 'rehearsal'
        env:
          IMAGE: ghcr.io/prikk-vcs/planeter-rehearsal:rehearsal
        run: docker buildx build --push --tag "$IMAGE" .
      - name: Attest rehearsal image
        if: inputs.mode == 'rehearsal'
        uses: actions/attest@{SHA}
        with:
          subject-name: ghcr.io/prikk-vcs/planeter-rehearsal
          push-to-registry: true
      - name: Build and push
        if: github.event_name == 'push'
        run: |
          docker buildx build --push \
            --tag ghcr.io/prikk-vcs/planeter:"$TAG" --tag ghcr.io/prikk-vcs/planeter:latest .
{extra_rehearsal_step}  publish:
    if: github.event_name == 'push'
    runs-on: ubuntu-24.04
    steps:
      - name: Notes
        run: echo "use ghcr.io/prikk-vcs/planeter:$TAG"
      - name: Publish
        run: gh release create "$TAG" --repo prikk-vcs/planeter
"#
    )
}

#[test]
fn a_release_shaped_workflow_with_a_confined_rehearsal_passes() {
    let (code, text) = run(&fixture(
        "rehearsal-ok",
        &[(".github/workflows/release.yml", &release_shaped(""))],
    ));
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_step_naming_the_real_image_without_the_push_condition_fails() {
    // The real image named by a step that also runs in a dispatch…
    let wf = release_shaped("").replace(
        "      - name: Build and push\n        if: github.event_name == 'push'\n",
        "      - name: Build and push\n",
    );
    expect_fail(
        "real-no-push",
        &[(".github/workflows/release.yml", &wf)],
        &[
            "a step naming the real image",
            "github.event_name == 'push'",
        ],
    );
    // …or by a step whose condition names a dispatch mode instead.
    let wf = release_shaped("").replace(
        "      - name: Build and push\n        if: github.event_name == 'push'\n",
        "      - name: Build and push\n        if: inputs.mode == 'dry-run'\n",
    );
    expect_fail(
        "real-in-dry-run",
        &[(".github/workflows/release.yml", &wf)],
        &["a step naming the real image"],
    );
    // The job-level `if` counts: removing the publish job's makes its note step fail.
    let wf = release_shaped("").replace(
        "  publish:\n    if: github.event_name == 'push'\n",
        "  publish:\n",
    );
    expect_fail(
        "job-no-push",
        &[(".github/workflows/release.yml", &wf)],
        &["a step naming the real image"],
    );
}

#[test]
fn a_step_naming_both_the_real_image_and_the_rehearsal_package_fails() {
    let wf = release_shaped("").replace(
        "          IMAGE: ghcr.io/prikk-vcs/planeter-rehearsal:rehearsal\n",
        "          IMAGE: ghcr.io/prikk-vcs/planeter-rehearsal:rehearsal ghcr.io/prikk-vcs/planeter:latest\n",
    );
    expect_fail(
        "both",
        &[(".github/workflows/release.yml", &wf)],
        &["names both the real image"],
    );
}

#[test]
fn a_rehearsal_step_that_can_also_run_on_a_tag_push_fails() {
    for (name, cond) in [
        (
            "or-push",
            "inputs.mode == 'rehearsal' || github.event_name == 'push'",
        ),
        (
            "and-push",
            "inputs.mode == 'rehearsal' && github.event_name == 'push'",
        ),
    ] {
        let wf = release_shaped("").replace(
            "        id: rehearsal_push\n        if: inputs.mode == 'rehearsal'\n",
            &format!("        id: rehearsal_push\n        if: {cond}\n"),
        );
        expect_fail(
            name,
            &[(".github/workflows/release.yml", &wf)],
            &["a rehearsal step can also run on a tag push"],
        );
    }
}

#[test]
fn a_step_naming_the_rehearsal_package_without_the_rehearsal_condition_fails() {
    let wf = release_shaped("").replace(
        "        id: rehearsal_push\n        if: inputs.mode == 'rehearsal'\n",
        "        id: rehearsal_push\n",
    );
    expect_fail(
        "rehearsal-unconditioned",
        &[(".github/workflows/release.yml", &wf)],
        &["a step in the rehearsal path must have inputs.mode == 'rehearsal'"],
    );
}

#[test]
fn a_rehearsal_step_that_pushes_somewhere_else_fails() {
    let step = "      - name: Push elsewhere\n        if: inputs.mode == 'rehearsal'\n        uses: docker/build-push-action@3d3c42e5aac5ba805825da76410c181273ba90b1\n        with:\n          push: true\n          tags: ghcr.io/someone/else:x\n";
    expect_fail(
        "push-elsewhere",
        &[(".github/workflows/release.yml", &release_shaped(step))],
        &["pushes to something other than ghcr.io/prikk-vcs/planeter-rehearsal"],
    );
    let step = "      - name: Push by hand\n        if: inputs.mode == 'rehearsal'\n        run: docker push ghcr.io/someone/else:x\n";
    expect_fail(
        "docker-push",
        &[(".github/workflows/release.yml", &release_shaped(step))],
        &["pushes to something other than"],
    );
}

#[test]
fn a_rehearsal_step_that_names_a_release_a_tag_or_crates_io_fails() {
    for (name, cmd) in [
        ("gh-release", "gh release create x"),
        ("git-tag", "git tag -s x"),
        ("git-push", "git push origin x"),
        ("cargo-publish", "cargo publish -p planeter"),
        ("crates", "curl https://crates.io/api/v1/crates"),
    ] {
        let step = format!(
            "      - name: Oops\n        if: inputs.mode == 'rehearsal'\n        run: {cmd}\n"
        );
        expect_fail(
            name,
            &[(".github/workflows/release.yml", &release_shaped(&step))],
            &["a rehearsal step names a release, tag or crates.io"],
        );
    }
}

// ---------------------------------------------------------------- the toolchain installed by the runner's own rustup (RFC 010 D-11)

fn rustup_step(cmds: &str) -> String {
    format!("      - name: Rust toolchain\n        run: |\n{cmds}")
}

#[test]
fn a_rustup_install_of_one_pinned_version_passes() {
    let wf = workflow(&rustup_step(
        "          set -euo pipefail\n          rustup toolchain install 1.99.0 --profile minimal --component rustfmt --component clippy --no-self-update\n          rustup default 1.99.0\n",
    ));
    let (code, text) = run(&fixture("rustup-ok", &[(".github/workflows/ci.yml", &wf)]));
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_rustup_channel_or_latest_or_variable_fails() {
    for (name, cmd) in [
        (
            "stable",
            "rustup toolchain install stable --profile minimal",
        ),
        ("default-beta", "rustup default beta"),
        ("latest", "rustup install latest"),
        ("short", "rustup toolchain install 1.99 --profile minimal"),
        (
            "variable",
            "rustup toolchain install \"$TOOLCHAIN\" --no-self-update",
        ),
    ] {
        let wf = workflow(&rustup_step(&format!("          {cmd}\n")));
        expect_fail(
            &format!("rustup-{name}"),
            &[(".github/workflows/ci.yml", &wf)],
            &["rustup selects"],
        );
    }
}

#[test]
fn rustup_versions_must_agree_across_workflows_and_the_msrv_job_keeps_its_exception() {
    let ci = workflow(&rustup_step(
        "          rustup toolchain install 1.99.0 --profile minimal\n",
    ));
    let release = workflow(&rustup_step(
        "          rustup toolchain install 1.98.1 --profile minimal\n",
    ));
    expect_fail(
        "rustup-two",
        &[
            (".github/workflows/ci.yml", &ci),
            (".github/workflows/release.yml", &release),
        ],
        &[
            "disagrees with the other workflows",
            "1.99.0 in .github/workflows/ci.yml",
            "1.98.1 in .github/workflows/release.yml",
        ],
    );
    // A `toolchain:` input and a rustup command are compared with each other, too.
    let action = workflow(&format!(
        "      - uses: dtolnay/rust-toolchain@{SHA}\n        with:\n          toolchain: 1.98.1\n"
    ));
    expect_fail(
        "rustup-vs-input",
        &[
            (".github/workflows/ci.yml", &ci),
            (".github/workflows/r.yml", &action),
        ],
        &["disagrees with the other workflows"],
    );
    // The msrv job may differ when it equals rust-version.
    let msrv = "name: t\non: push\njobs:\n  build:\n    runs-on: ubuntu-24.04\n    steps:\n      - run: rustup toolchain install 1.99.0 --profile minimal\n  msrv:\n    runs-on: ubuntu-24.04\n    steps:\n      - run: rustup toolchain install 1.88.0 --profile minimal\n";
    let (code, text) = run(&fixture(
        "rustup-msrv",
        &[
            (".github/workflows/ci.yml", msrv),
            (
                "Cargo.toml",
                "[workspace.package]\nrust-version = \"1.88.0\"\n",
            ),
        ],
    ));
    assert_eq!(code, 0, "{text}");
    let (code, text) = run(&fixture(
        "rustup-msrv-wrong",
        &[
            (".github/workflows/ci.yml", msrv),
            (
                "Cargo.toml",
                "[workspace.package]\nrust-version = \"1.87.0\"\n",
            ),
        ],
    ));
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("job `msrv` builds with \"1.88.0\""), "{text}");
}

// ---------------------------------------------------------------- only GitHub-owned actions, pinned images, no token on a command line (RFC 010 D-11)

#[test]
fn an_action_outside_the_actions_owner_fails_even_when_pinned() {
    for (name, uses) in [
        ("dtolnay", "dtolnay/rust-toolchain"),
        ("docker", "docker/login-action"),
        ("third-party", "softprops/action-gh-release"),
        ("lookalike", "actionsx/checkout"),
    ] {
        let wf = workflow(&format!("      - uses: {uses}@{SHA}\n"));
        expect_fail(
            &format!("owner-{name}"),
            &[(".github/workflows/o.yml", &wf)],
            &["is not from the `actions/` owner"],
        );
    }
    // A docker:// action is outside the owner too, digest or not.
    let wf = workflow(&format!("      - uses: docker://alpine@{DIGEST}\n"));
    expect_fail(
        "owner-docker-uri",
        &[(".github/workflows/o.yml", &wf)],
        &["is not from the `actions/` owner"],
    );
    // The four GitHub-owned actions the chain uses pass.
    let wf = workflow(&format!(
        "      - uses: actions/checkout@{SHA}\n      - uses: actions/upload-artifact@{SHA}\n      - uses: actions/download-artifact@{SHA}\n      - uses: actions/attest@{SHA}\n"
    ));
    let (code, text) = run(&fixture("owner-ok", &[(".github/workflows/o.yml", &wf)]));
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_builder_image_or_a_docker_run_or_pull_without_a_digest_fails() {
    for (name, cmd, needle) in [
        (
            "create-no-image",
            "docker buildx create --name b --driver docker-container --use".to_owned(),
            "must set `--driver-opt image=",
        ),
        (
            "create-tag",
            "docker buildx create --driver docker-container --driver-opt image=moby/buildkit:buildx-stable-1 --use".to_owned(),
            "must set `--driver-opt image=",
        ),
        (
            "create-short-digest",
            "docker buildx create --driver docker-container --driver-opt image=moby/buildkit@sha256:abc --use".to_owned(),
            "must set `--driver-opt image=",
        ),
        (
            "create-variable",
            "docker buildx create --driver docker-container --driver-opt image=$BUILDKIT --use".to_owned(),
            "must set `--driver-opt image=",
        ),
        ("run-tag", "docker run --rm alpine:3.20 true".to_owned(), "`docker run` of an image not referenced"),
        ("pull-tag", "docker pull debian:bookworm".to_owned(), "`docker pull` of an image not referenced"),
    ] {
        let wf = workflow(&format!("      - name: x\n        run: {cmd}\n"));
        expect_fail(name, &[(".github/workflows/d.yml", &wf)], &[needle]);
    }
    let ok = format!(
        "      - run: docker buildx create --driver docker-container --driver-opt image=moby/buildkit@{DIGEST} --use\n      - run: docker run --rm alpine@{DIGEST} true\n      - run: docker pull debian@{DIGEST}\n"
    );
    let (code, text) = run(&fixture(
        "digests-ok",
        &[(".github/workflows/d.yml", &workflow(&ok))],
    ));
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_token_on_a_command_line_or_in_a_script_fails() {
    let login = |body: &str| {
        workflow(&format!(
            "      - name: Log in\n        if: github.event_name == 'push'\n        env:\n          GH_TOKEN: ${{{{ secrets.GITHUB_TOKEN }}}}\n        run: {body}\n"
        ))
    };
    for (name, body, needle) in [
        (
            "password",
            "docker login ghcr.io -u me --password \"$GH_TOKEN\"",
            "must read the credential with `--password-stdin`",
        ),
        (
            "short",
            "docker login ghcr.io -u me -p \"$GH_TOKEN\"",
            "must read the credential with `--password-stdin`",
        ),
        (
            "eq",
            "docker login ghcr.io -u me --password=\"$GH_TOKEN\"",
            "must read the credential with `--password-stdin`",
        ),
        (
            "no-stdin",
            "docker login ghcr.io",
            "must read the credential with `--password-stdin`",
        ),
        (
            "interpolated",
            "echo ${{ secrets.GITHUB_TOKEN }} | docker login ghcr.io -u me --password-stdin",
            "interpolated into a script or command line",
        ),
        (
            "interpolated-job-token",
            "echo ${{ github.token }} | docker login ghcr.io -u me --password-stdin",
            "interpolated into a script or command line",
        ),
    ] {
        expect_fail(
            &format!("login-{name}"),
            &[(".github/workflows/l.yml", &login(body))],
            &[needle],
        );
    }
    // The correct form passes: the token in `env:`, piped on standard input.
    let ok = login(
        "printf '%s' \"$GH_TOKEN\" | docker login ghcr.io -u \"$GITHUB_ACTOR\" --password-stdin",
    );
    let (code, text) = run(&fixture("login-ok", &[(".github/workflows/l.yml", &ok)]));
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_registry_login_outside_a_tag_push_or_a_rehearsal_fails() {
    for (name, cond) in [
        ("none", ""),
        ("dry-run", "        if: inputs.mode == 'dry-run'\n"),
    ] {
        let wf = workflow(&format!(
            "      - name: Log in\n{cond}        env:\n          GH_TOKEN: ${{{{ secrets.GITHUB_TOKEN }}}}\n        run: printf '%s' \"$GH_TOKEN\" | docker login ghcr.io -u me --password-stdin\n"
        ));
        expect_fail(
            &format!("login-where-{name}"),
            &[(".github/workflows/l.yml", &wf)],
            &["a registry login must run only on a tag push"],
        );
    }
}

#[test]
fn a_rehearsal_push_by_a_script_to_another_package_fails() {
    let step = "      - name: Push elsewhere\n        if: inputs.mode == 'rehearsal'\n        run: docker buildx build --output \"type=image,name=ghcr.io/someone/else,push=true\" .\n";
    expect_fail(
        "script-push-elsewhere",
        &[(".github/workflows/release.yml", &release_shaped(step))],
        &["pushes to something other than"],
    );
    let step = "      - name: Push elsewhere\n        if: inputs.mode == 'rehearsal'\n        run: docker buildx build --push --tag ghcr.io/someone/else:x .\n";
    expect_fail(
        "script-push-flag",
        &[(".github/workflows/release.yml", &release_shaped(step))],
        &["pushes to something other than"],
    );
}

// ---------------------------------------------------------------- the image gate (D-51)

#[test]
fn a_workflow_that_runs_the_image_and_checks_its_glibc_before_it_pushes_passes() {
    let (code, text) = run(&fixture(
        "gate-ok",
        &[(".github/workflows/release.yml", &release_shaped(""))],
    ));
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_push_or_an_attestation_before_the_image_is_run_fails() {
    // The gate removed altogether: the pushes and the attestation of the job are all findings, one per job.
    let wf = release_shaped("").replace(GATE, "");
    expect_fail(
        "gate-missing",
        &[(".github/workflows/release.yml", &wf)],
        &["job `image` pushes or attests an image without a step before it that runs the image"],
    );
    // Only the run, or only the glibc check, is not the gate.
    let only_run = release_shaped("").replace(
        "      - name: Check the glibc needs\n        run: cargo run --locked -p planeter-glibc-check -- ctx/amd64/planeter \"$(docker run --rm --entrypoint ldd \"${IMAGE_ID}\" --version | head -n 1)\"\n",
        "",
    );
    assert_ne!(only_run, release_shaped(""));
    expect_fail(
        "gate-run-only",
        &[(".github/workflows/release.yml", &only_run)],
        &["without a step before it that runs the image"],
    );
    let only_check = release_shaped("").replace(
        "          docker run --rm \"${IMAGE_ID}\" --version\n",
        "          true\n",
    );
    assert_ne!(only_check, release_shaped(""));
    expect_fail(
        "gate-check-only",
        &[(".github/workflows/release.yml", &only_check)],
        &["without a step before it that runs the image"],
    );
    // The gate after the push is too late.
    let late = release_shaped("").replace(GATE, "").replace(
        "      - name: Build and push\n        if: github.event_name == 'push'",
        &format!("{GATE}      - name: Build and push\n        if: github.event_name == 'push'"),
    );
    expect_fail(
        "gate-late",
        &[(".github/workflows/release.yml", &late)],
        &["pushes or attests an image without a step before it"],
    );
}

#[test]
fn a_publishing_job_may_rely_on_a_gate_in_a_job_it_needs_and_not_on_one_it_does_not() {
    // Gate in `build`, publication in `ship` (which needs it): fine.
    let split = |needs: &str| {
        format!(
            r#"name: r
on:
  push:
    tags: ["[0-9]+.[0-9]+.[0-9]+"]
jobs:
  build:
    runs-on: ubuntu-24.04
    steps:
{GATE}  ship:
    if: github.event_name == 'push'
{needs}    runs-on: ubuntu-24.04
    steps:
      - name: Join
        run: docker buildx imagetools create --tag ghcr.io/prikk-vcs/planeter:"$TAG" a b
"#
        )
    };
    let (code, text) = run(&fixture(
        "gate-needs",
        &[(
            ".github/workflows/release.yml",
            &split("    needs: build\n"),
        )],
    ));
    assert_eq!(code, 0, "{text}");
    expect_fail(
        "gate-not-needed",
        &[(".github/workflows/release.yml", &split(""))],
        &["job `ship` pushes or attests an image"],
    );
}

#[test]
fn a_docker_run_of_anything_but_a_digest_or_the_image_just_built_still_fails() {
    // `${IMAGE_ID}` is accepted only after the id was checked to be sha256:<64 hex> in the same step.
    let unchecked = release_shaped("").replace(
        "          printf '%s\\n' \"${IMAGE_ID}\" | grep -Eqx 'sha256:[0-9a-f]{64}'\n",
        "",
    );
    assert_ne!(unchecked, release_shaped(""));
    expect_fail(
        "run-unchecked-id",
        &[(".github/workflows/release.yml", &unchecked)],
        &["`docker run` of an image not referenced by @sha256"],
    );
    let by_tag = release_shaped("").replace(
        "docker run --rm \"${IMAGE_ID}\" --version",
        "docker run --rm planeter:latest --version",
    );
    expect_fail(
        "run-by-tag",
        &[(".github/workflows/release.yml", &by_tag)],
        &["`docker run` of an image not referenced by @sha256"],
    );
}

#[test]
fn an_image_that_was_not_made_to_do_real_work_is_not_published() {
    let whole = release_shaped("");
    const STEP: &str = "      - name: The image creates and reads a repository\n        run: |\n          IMAGE_ID=\"$(cat image-id.txt)\"\n          tools/image-gate/run.sh \"${IMAGE_ID}\"\n";
    assert!(whole.contains(STEP), "{whole}");
    const COMMAND: &str = "          tools/image-gate/run.sh \"${IMAGE_ID}\"\n";
    for (case, wf) in [
        // not there at all
        ("work-missing", whole.replace(STEP, "")),
        // its failure swallowed
        (
            "work-tolerated",
            whole.replace(COMMAND, "          tools/image-gate/run.sh \"${IMAGE_ID}\" || true\n"),
        ),
        (
            "work-continue",
            whole.replace(
                "      - name: The image creates and reads a repository\n",
                "      - name: The image creates and reads a repository\n        continue-on-error: true\n",
            ),
        ),
        // left out of some mode
        (
            "work-conditional",
            whole.replace(
                "      - name: The image creates and reads a repository\n",
                "      - name: The image creates and reads a repository\n        if: github.event_name == 'push'\n",
            ),
        ),
        // only mentioned
        (
            "work-mentioned",
            whole.replace(COMMAND, "          echo tools/image-gate/run.sh \"${IMAGE_ID}\"\n"),
        ),
    ] {
        assert_ne!(wf, whole, "{case}");
        expect_fail(
            case,
            &[(".github/workflows/release.yml", &wf)],
            &["a step that runs `tools/image-gate/run.sh"],
        );
    }
    // In the one-line form it counts.
    let one_line = whole.replace(
        STEP,
        "      - name: The image creates and reads a repository\n        run: tools/image-gate/run.sh \"${IMAGE_ID}\"\n",
    );
    let (code, text) = run(&fixture(
        "work-one-line",
        &[(".github/workflows/release.yml", &one_line)],
    ));
    assert_eq!(code, 0, "{text}");
}

/// IS-93: the gate cannot be given other options by the workflow that runs it.
#[test]
fn a_release_that_gives_the_image_gate_other_options_fails() {
    let whole = release_shaped("");
    const NAME: &str = "      - name: The image creates and reads a repository\n";
    const COMMAND: &str = "          tools/image-gate/run.sh \"${IMAGE_ID}\"\n";
    for option in ["GATE_FLAGS", "CONTAINER_ENGINE"] {
        for (case, wf) in [
            (
                "workflow-env",
                whole.replace("jobs:\n", &format!("env:\n  {option}: x\njobs:\n")),
            ),
            (
                "job-env",
                whole.replace(
                    "  image:\n    runs-on: ubuntu-24.04\n",
                    &format!("  image:\n    runs-on: ubuntu-24.04\n    env:\n      {option}: x\n"),
                ),
            ),
            (
                "step-env",
                whole.replace(
                    NAME,
                    &format!("{NAME}        env:\n          {option}: x\n"),
                ),
            ),
            (
                "command-line",
                whole.replace(
                    COMMAND,
                    &format!("          {option}=x tools/image-gate/run.sh \"${{IMAGE_ID}}\"\n"),
                ),
            ),
            (
                "exported",
                whole.replace(COMMAND, &format!("          export {option}=x\n{COMMAND}")),
            ),
            (
                "an-earlier-step",
                whole.replace(
                    NAME,
                    &format!("      - run: echo \"{option}=x\" >> \"$GITHUB_ENV\"\n{NAME}"),
                ),
            ),
        ] {
            assert_ne!(wf, whole, "{case}");
            let named = format!("the release workflow names `{option}`");
            expect_fail(
                &format!("options-{case}-{option}"),
                &[(".github/workflows/release.yml", &wf)],
                &[&named],
            );
        }
    }
}

/// The flags the gate starts the image with are the flags a person is told to use, and the profile it loads is the profile shown.
#[test]
fn the_gates_flags_and_profile_are_the_documented_ones() {
    let script = std::fs::read_to_string(repo_root().join("tools/image-gate/run.sh")).unwrap();
    let page = std::fs::read_to_string(repo_root().join("docs/container.md")).unwrap();
    let in_gate = |name: &str, engine: &str| -> (String, Vec<String>) {
        let flags = script
            .lines()
            .find_map(|l| {
                l.strip_prefix(&format!("{name}=\""))
                    .and_then(|r| r.strip_suffix('"'))
            })
            .unwrap_or_else(|| panic!("no {name} in the gate"));
        let words = flags.split_whitespace().filter(|w| !w.starts_with("--"));
        (engine.to_owned(), words.map(str::to_owned).collect())
    };
    let gate = [
        in_gate("docker_flags", "docker"),
        in_gate("docker_ubuntu_flags", "docker"),
        in_gate("podman_flags", "podman"),
    ];
    // Every fenced block of the page that runs the image, in the order of the page: its engine and its flags.
    let documented: Vec<(String, Vec<String>)> = page
        .split("```")
        .skip(1)
        .step_by(2)
        .filter_map(|block| {
            let engine = ["docker", "podman"]
                .into_iter()
                .find(|e| block.contains(&format!("\n{e} run ")))?;
            let words: Vec<&str> = block.split_whitespace().collect();
            let flags = words
                .windows(2)
                .filter(|w| w[0] == "--security-opt" || w[0] == "--cap-add")
                .map(|w| w[1].trim_matches('\'').to_owned())
                .collect();
            Some((engine.to_owned(), flags))
        })
        .collect();
    assert_eq!(documented, gate, "the gate and the page differ");
    let profile =
        std::fs::read_to_string(repo_root().join("tools/image-gate/planeter-container.apparmor"))
            .unwrap();
    let rules: Vec<&str> = profile.lines().filter(|l| !l.starts_with('#')).collect();
    assert!(
        page.contains(&rules.join("\n")),
        "docs/container.md does not show the profile the gate loads"
    );
}

// ---- D-51 identity: the pushed image is the image that was run ----

const IDENTITY_REAL: &str = r#"      - name: Identity
        if: github.event_name == 'push'
        run: |
          IMAGE_ID="$(cat image-id.txt)"
          ref="ghcr.io/prikk-vcs/planeter"
          cargo run --locked --release -q -p planeter-image-identity -- same "${IMAGE_ID}" "${config}"
"#;
const IDENTITY_REHEARSAL: &str = r#"      - name: Identity (rehearsal)
        if: inputs.mode == 'rehearsal'
        run: |
          IMAGE_ID="$(cat image-id.txt)"
          ref="ghcr.io/prikk-vcs/planeter-rehearsal"
          cargo run --locked --release -q -p planeter-image-identity -- same "${IMAGE_ID}" "${config}"
"#;

/// A job that pushes by digest, once for a release and once for a rehearsal, then uploads the digest.
fn digest_shaped(
    identity_real: &str,
    identity_rehearsal: &str,
    upload_before_rehearsal_identity: bool,
) -> String {
    let upload = format!(
        "      - uses: actions/upload-artifact@{SHA} # v7\n        with:\n          name: digest\n          path: digest/*\n"
    );
    let (early, late) = if upload_before_rehearsal_identity {
        (upload.as_str(), "")
    } else {
        ("", upload.as_str())
    };
    format!(
        r#"name: r
on:
  push:
    tags: ["[0-9]+.[0-9]+.[0-9]+"]
  workflow_dispatch:
    inputs:
      mode:
        type: choice
        options: [dry-run, rehearsal]
jobs:
  image:
    runs-on: ubuntu-24.04
    steps:
      - name: BuildKit builder
        run: docker buildx create --name b --driver docker-container --driver-opt image=moby/buildkit@{DIGEST} --use
{GATE}      - name: Log in to ghcr
        if: github.event_name == 'push'
        env:
          GH_TOKEN: ${{{{ secrets.GITHUB_TOKEN }}}}
        run: printf '%s' "$GH_TOKEN" | docker login ghcr.io -u "$GITHUB_ACTOR" --password-stdin
      - name: Build and push by digest
        if: github.event_name == 'push'
        run: |
          docker buildx build --output "type=image,name=ghcr.io/prikk-vcs/planeter,push-by-digest=true,name-canonical=true,push=true" --metadata-file meta.json .
{identity_real}      - name: Log in to ghcr (rehearsal)
        if: inputs.mode == 'rehearsal'
        env:
          GH_TOKEN: ${{{{ secrets.GITHUB_TOKEN }}}}
        run: printf '%s' "$GH_TOKEN" | docker login ghcr.io -u "$GITHUB_ACTOR" --password-stdin
      - name: Build and push by digest (rehearsal)
        if: inputs.mode == 'rehearsal'
        run: |
          docker buildx build --output "type=image,name=ghcr.io/prikk-vcs/planeter-rehearsal,push-by-digest=true,name-canonical=true,push=true" --metadata-file meta.json .
{early}{identity_rehearsal}{late}"#
    )
}

#[test]
fn a_push_by_digest_followed_by_the_identity_check_passes() {
    let (code, text) = run(&fixture(
        "identity-ok",
        &[(
            ".github/workflows/release.yml",
            &digest_shaped(IDENTITY_REAL, IDENTITY_REHEARSAL, false),
        )],
    ));
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_push_by_digest_without_the_identity_check_fails_for_each_push() {
    expect_fail(
        "identity-none",
        &[(
            ".github/workflows/release.yml",
            &digest_shaped("", "", false),
        )],
        &["job `image` pushes an image by digest without a step after it"],
    );
    // Only the rehearsal is checked: the release push is a finding of its own (and the rehearsal one is not).
    let (code, text) = run(&fixture(
        "identity-real-missing",
        &[(
            ".github/workflows/release.yml",
            &digest_shaped("", IDENTITY_REHEARSAL, false),
        )],
    ));
    assert_eq!(code, 1, "{text}");
    assert_eq!(
        text.matches("pushes an image by digest without a step after it")
            .count(),
        1,
        "{text}"
    );
    let (code, text) = run(&fixture(
        "identity-rehearsal-missing",
        &[(
            ".github/workflows/release.yml",
            &digest_shaped(IDENTITY_REAL, "", false),
        )],
    ));
    assert_eq!(code, 1, "{text}");
    assert_eq!(
        text.matches("pushes an image by digest without a step after it")
            .count(),
        1,
        "{text}"
    );
}

#[test]
fn the_identity_check_must_come_before_the_digest_is_handed_on() {
    // The check after the upload of the digest is too late.
    expect_fail(
        "identity-after-upload",
        &[(
            ".github/workflows/release.yml",
            &digest_shaped(IDENTITY_REAL, IDENTITY_REHEARSAL, true),
        )],
        &["pushes an image by digest without a step after it"],
    );
}

#[test]
fn a_step_that_only_names_the_tool_is_not_the_check() {
    // `platform` and `config` read the registry but compare nothing: only `same` is the comparison.
    let reads_only = IDENTITY_REAL.replace(
        " same \"${IMAGE_ID}\" \"${config}\"",
        " platform index.json amd64",
    );
    assert_ne!(reads_only, IDENTITY_REAL);
    expect_fail(
        "identity-reads-only",
        &[(
            ".github/workflows/release.yml",
            &digest_shaped(&reads_only, IDENTITY_REHEARSAL, false),
        )],
        &["pushes an image by digest without a step after it"],
    );
}

// ------------------------------------------------------------------------------------------------ the gate tools (IS-58)

const TOOLS_OK: &str = "      - run: |\n          cargo install cargo-deny --version 0.20.2 --locked\n          cargo install cargo-audit --version 0.23.0 --locked\n";

#[test]
fn the_gate_tools_pinned_exactly_with_locked_pass_in_every_accepted_spelling() {
    // two commands, `--version=`, flags in any order, a `+toolchain`, a comment that would be a violation, and a chain with `&&`.
    let body = format!(
        "{TOOLS_OK}      - run: cargo install --locked --version=0.20.2 cargo-deny\n      - run: cargo +1.99.1 install cargo-audit --locked --version 0.23.0\n      - run: cargo --version && cargo install cargo-audit --version 0.23.0 --locked\n      # cargo install cargo-deny --locked  (a comment is not a command)\n"
    );
    let (code, text) = run(&fixture(
        "tools-ok",
        &[(".github/workflows/ci.yml", &workflow(&body))],
    ));
    assert_eq!(code, 0, "{text}");
}

#[test]
fn the_old_current_form_with_two_crates_and_no_version_fails() {
    expect_fail(
        "tools-old-form",
        &[(
            ".github/workflows/ci.yml",
            &workflow("      - run: cargo install cargo-deny cargo-audit --locked\n"),
        )],
        &[
            ".github/workflows/ci.yml:7",
            "several crates in one command (cargo-deny, cargo-audit)",
        ],
    );
}

#[test]
fn a_gate_tool_without_a_version_fails() {
    expect_fail(
        "tools-no-version",
        &[(
            ".github/workflows/ci.yml",
            &workflow("      - run: cargo install cargo-deny --locked\n"),
        )],
        &["cargo install cargo-deny` is not pinned"],
    );
}

#[test]
fn a_gate_tool_with_a_range_a_partial_version_or_latest_fails_in_every_form() {
    for (i, v) in [
        "^0.20.2",
        "~0.20.2",
        "=0.20.2",
        "0.20",
        "0",
        "*",
        ">=0.20",
        "latest",
        "0.20.2-rc.1",
        "v0.20.2",
    ]
    .iter()
    .enumerate()
    {
        expect_fail(
            &format!("tools-range-{i}"),
            &[(
                ".github/workflows/ci.yml",
                &workflow(&format!(
                    "      - run: cargo install cargo-audit --version {v} --locked\n"
                )),
            )],
            &["is not an exact version"],
        );
    }
}

#[test]
fn a_gate_tool_without_locked_fails() {
    expect_fail(
        "tools-no-locked",
        &[(
            ".github/workflows/ci.yml",
            &workflow("      - run: cargo install cargo-deny --version 0.20.2\n"),
        )],
        &["lacks `--locked`"],
    );
}

#[test]
fn any_other_crate_and_any_other_flag_fail_the_list_is_closed() {
    expect_fail(
        "tools-other-crate",
        &[(
            ".github/workflows/ci.yml",
            &workflow("      - run: cargo install ripgrep --version 14.1.1 --locked\n"),
        )],
        &["the only crates a workflow may install are cargo-deny and cargo-audit"],
    );
    for (i, flag) in [
        "--git https://example.invalid/x",
        "--path .",
        "--force",
        "--root /tmp/x",
        "--features foo",
    ]
    .iter()
    .enumerate()
    {
        expect_fail(
            &format!("tools-flag-{i}"),
            &[(
                ".github/workflows/ci.yml",
                &workflow(&format!(
                    "      - run: cargo install cargo-deny --version 0.20.2 --locked {flag}\n"
                )),
            )],
            &["is not part of the closed form"],
        );
    }
    expect_fail(
        "tools-no-crate",
        &[(
            ".github/workflows/ci.yml",
            &workflow("      - run: cargo install --locked\n"),
        )],
        &["names no crate"],
    );
}

#[test]
fn the_workflows_must_name_the_same_version_of_each_tool_and_the_message_names_the_files() {
    let a = workflow(TOOLS_OK);
    let b = workflow(&TOOLS_OK.replace("0.20.2", "0.20.1"));
    expect_fail(
        "tools-disagree",
        &[
            (".github/workflows/ci.yml", &a),
            (".github/workflows/release.yml", &b),
        ],
        &[
            "cargo-deny \"0.20.1\" disagrees with the other workflows",
            "0.20.2 in .github/workflows/ci.yml:",
            "0.20.1 in .github/workflows/release.yml:",
        ],
    );
    // the other tool alone disagreeing is caught too
    let c = workflow(&TOOLS_OK.replace("0.23.0", "0.22.2"));
    expect_fail(
        "tools-disagree-audit",
        &[
            (".github/workflows/ci.yml", &a),
            (".github/workflows/supply-chain.yml", &c),
        ],
        &["cargo-audit \"0.22.2\" disagrees"],
    );
    let (code, text) = run(&fixture(
        "tools-agree",
        &[
            (".github/workflows/ci.yml", &a),
            (".github/workflows/release.yml", &a),
            (".github/workflows/supply-chain.yml", &a),
        ],
    ));
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_cargo_install_outside_a_workflow_is_prose_and_is_not_scanned() {
    let (code, text) = run(&fixture(
        "tools-prose",
        &[
            (".github/workflows/ci.yml", &workflow(TOOLS_OK)),
            ("README.md", "cargo install planeter --locked\n"),
            ("docs/x.md", "cargo install cargo-deny cargo-audit\n"),
        ],
    ));
    assert_eq!(code, 0, "{text}");
}

// ---- IS-67: `docker … | head` under pipefail ------------------------------------------------------------------------------------

fn pipe_workflow(step: &str) -> String {
    workflow(&format!(
        "      - uses: actions/checkout@{SHA} # v7.0.1\n      - name: glibc\n        run: |\n{step}"
    ))
}

const OLD_LINE: &str = "          set -euo pipefail\n          base=\"$(docker run --rm --platform \"linux/${ARCH}\" --entrypoint ldd \"ghcr.io/x/y@sha256:7c7b2c966bc9ee8cedfeef67e0e279108992c77681fa595db4a9d65c06ccc587\" --version | head -n 1)\"\n";

#[test]
fn a_docker_command_piped_into_head_under_pipefail_fails_and_names_the_step() {
    expect_fail(
        "pipe-old",
        &[(".github/workflows/release.yml", &pipe_workflow(OLD_LINE))],
        &["IS-67", "release.yml:", "piped into `head`"],
    );
    // the same through a continued line, a plain assignment, `docker buildx`, and a step that gets pipefail from `shell: bash`
    let continued = "          set -eo pipefail\n          docker run --rm \\\n            --entrypoint ldd ghcr.io/x/y@sha256:7c7b2c966bc9ee8cedfeef67e0e279108992c77681fa595db4a9d65c06ccc587 --version \\\n            | head -n 1\n";
    expect_fail(
        "pipe-continued",
        &[(".github/workflows/release.yml", &pipe_workflow(continued))],
        &["IS-67"],
    );
    let buildx = "          set -euo pipefail\n          docker buildx imagetools inspect ghcr.io/x/y@sha256:7c7b2c966bc9ee8cedfeef67e0e279108992c77681fa595db4a9d65c06ccc587 | head -n 3\n";
    expect_fail(
        "pipe-buildx",
        &[(".github/workflows/release.yml", &pipe_workflow(buildx))],
        &["IS-67"],
    );
    let shell = workflow(&format!(
        "      - uses: actions/checkout@{SHA} # v7.0.1\n      - name: glibc\n        shell: bash\n        run: docker run --rm --entrypoint ldd ghcr.io/x/y@sha256:7c7b2c966bc9ee8cedfeef67e0e279108992c77681fa595db4a9d65c06ccc587 --version | head -n 1\n"
    ));
    expect_fail(
        "pipe-shell-bash",
        &[(".github/workflows/release.yml", &shell)],
        &["IS-67"],
    );
}

#[test]
fn the_fixed_form_and_the_pipes_that_cannot_race_pass() {
    let ok = |name: &str, step: &str| {
        let (code, text) = run(&fixture(
            name,
            &[(".github/workflows/release.yml", &pipe_workflow(step))],
        ));
        assert_eq!(code, 0, "{name}: {text}");
    };
    // the fix: the whole output into a variable, then the first line of the variable
    ok(
        "pipe-fixed",
        "          set -euo pipefail\n          if ! out=\"$(docker run --rm --entrypoint ldd ghcr.io/x/y@sha256:7c7b2c966bc9ee8cedfeef67e0e279108992c77681fa595db4a9d65c06ccc587 --version)\"; then exit 1; fi\n          base=\"${out%%$'\\n'*}\"\n",
    );
    // `head` after something that is not docker, and `docker … | tee` (tee reads everything), are not this race
    ok(
        "pipe-not-docker",
        "          set -euo pipefail\n          printf 'a\\nb\\n' | head -n 1\n          docker run --rm ghcr.io/x/y@sha256:7c7b2c966bc9ee8cedfeef67e0e279108992c77681fa595db4a9d65c06ccc587 --version | tee v.txt\n",
    );
    // a step whose shell has no pipefail (the runner's default `bash -e`) is outside the rule: a pipeline's status is its last command's
    ok(
        "pipe-no-pipefail",
        "          docker run --rm ghcr.io/x/y@sha256:7c7b2c966bc9ee8cedfeef67e0e279108992c77681fa595db4a9d65c06ccc587 --version | head -n 1\n",
    );
    // `||` is not a pipe
    ok(
        "pipe-or",
        "          set -euo pipefail\n          docker run --rm ghcr.io/x/y@sha256:7c7b2c966bc9ee8cedfeef67e0e279108992c77681fa595db4a9d65c06ccc587 --version || head -n 1 /dev/null\n",
    );
}

// ---- IS-89: a member declares no source or version of its own ----

const MEMBER: &str = "crates/m/Cargo.toml";

/// A member manifest in the shapes this repository uses, all inherited.
const INHERITED: &str = r#"[package]
name = "m"
version.workspace = true
description = "a description with a [bracket], a \"quote\" and # no comment"

[features]
extra = []

[dependencies]
# version = "1" in a comment
a = { workspace = true }
b = { workspace = true, features = [
    "version",   # a feature that is called like a key
    "path",
] }
c.workspace = true

[dev-dependencies]
d = { workspace = true, default-features = false }

[target.'cfg(unix)'.dependencies]
e = { workspace = true }

[dependencies.f]
workspace = true
features = ["git"]

[[bin]]
name = "m"
path = "src/main.rs"
"#;

#[test]
fn a_member_that_inherits_every_dependency_passes() {
    let (code, text) = run(&fixture("member-inherited", &[(MEMBER, INHERITED)]));
    assert_eq!(code, 0, "{text}");
}

#[test]
fn the_roots_own_declarations_are_not_a_members() {
    // (`x`, with a path, is a crate of the workspace and so at its version: IS-103)
    let root = "[workspace]\nmembers = []\n[workspace.package]\nversion = \"0.1.0\"\n[workspace.dependencies]\nserde = \"1\"\nx = { path = \"x\", version = \"0.1.0\" }\n";
    let (code, text) = run(&fixture("member-root", &[("Cargo.toml", root)]));
    assert_eq!(code, 0, "{text}");
}

/// Each kind of table, in each way an entry can be written: the file and the line are named.
#[test]
fn a_members_own_version_path_or_git_is_refused_in_every_kind_of_table() {
    let cases: &[(&str, &str, usize, &str)] = &[
        (
            "normal-string",
            "[dependencies]\nserde = \"1\"\n",
            2,
            "`serde` has its own `version`",
        ),
        (
            "normal-literal",
            "[dependencies]\n\nserde = '1'\n",
            3,
            "`serde` has its own `version`",
        ),
        (
            "inline-version",
            "[dependencies]\nserde = { version = \"1\", features = [\"derive\"] }\n",
            2,
            "`serde` has its own `version`",
        ),
        (
            "inline-path",
            "[dependencies]\nx = { path = \"../x\" }\n",
            2,
            "`x` has its own `path`",
        ),
        (
            "inline-both",
            "[dependencies]\nx = { path = \"../x\", version = \"0.1.0\" }\n",
            2,
            "`x` has its own `path`, `version`",
        ),
        (
            "inline-git",
            "[dependencies]\nx = { git = \"https://example.invalid/x\" }\n",
            2,
            "`x` has its own `git`",
        ),
        (
            "inline-over-lines",
            "[dependencies]\nx = { features = [\n  \"a\",\n], version = \"1\" }\n",
            2,
            "`x` has its own `version`",
        ),
        (
            "dev",
            "[dependencies]\n[dev-dependencies]\nserde_json = \"1\"\n",
            3,
            "`serde_json` has its own `version`",
        ),
        (
            "build",
            "[build-dependencies]\ncc = { version = \"1\" }\n",
            2,
            "`cc` has its own `version`",
        ),
        (
            "target",
            "[target.'cfg(unix)'.dependencies]\nlibc = \"0.2\"\n",
            2,
            "`libc` has its own `version`",
        ),
        (
            "target-dev",
            "[target.\"cfg(windows)\".dev-dependencies]\nx = { path = \"x\" }\n",
            2,
            "`x` has its own `path`",
        ),
        (
            "target-build",
            "[target.x86_64-unknown-linux-gnu.build-dependencies]\ncc = \"1\"\n",
            2,
            "`cc` has its own `version`",
        ),
        (
            "underscore",
            "[dev_dependencies]\ncc = \"1\"\n",
            2,
            "`cc` has its own `version`",
        ),
        (
            "dotted-key",
            "[dependencies]\nserde.version = \"1\"\nserde.features = [\"derive\"]\n",
            2,
            "`serde` has its own `version`",
        ),
        (
            "sub-table",
            "[dependencies.serde]\nfeatures = [\"derive\"]\nversion = \"1\"\n",
            3,
            "`serde` has its own `version`",
        ),
        (
            "target-sub-table",
            "[target.'cfg(unix)'.dependencies.x]\npath = \"x\"\n",
            2,
            "`x` has its own `path`",
        ),
        (
            "quoted-name",
            "[dependencies]\n\"serde\" = \"1\"\n",
            2,
            "`serde` has its own `version`",
        ),
        (
            "top-level-dotted",
            "dependencies.serde = \"1\"\n",
            1,
            "`serde` has its own `version`",
        ),
        (
            "renamed",
            "[dependencies]\ny = { package = \"x\", version = \"1\" }\n",
            2,
            "`y` has its own `version`",
        ),
        (
            "after-multiline-string",
            "[package]\ndescription = \"\"\"\n[dependencies]\n\"\"\"\n[dependencies]\nserde = \"1\"\n",
            6,
            "`serde` has its own `version`",
        ),
    ];
    for (name, manifest, line, needle) in cases {
        expect_fail(
            &format!("member-{name}"),
            &[(MEMBER, manifest)],
            &[
                &format!("{MEMBER}:{line}: "),
                needle,
                "1 mutable reference(s)",
            ],
        );
    }
}

/// A member manifest named `m` with `rest` after its `[package]` table (the package is on lines 1-2, so `rest` starts on line 3).
fn named_m(rest: &str) -> String {
    format!("[package]\nname = \"m\"\n{rest}")
}

/// **The one exception to IS-89**: a crate's dependency on itself, `path = "."`, in `[dev-dependencies]` (the engine's own tests enable its
/// `test-support` feature with it; `cargo package` drops a path-only dev-dependency, and the workspace form would carry a version).
#[test]
fn a_crates_dev_dependency_on_itself_by_the_path_dot_passes_in_each_way_it_can_be_written() {
    let cases: &[(&str, &str)] = &[
        (
            "inline",
            "[dev-dependencies]\nm = { path = \".\", features = [\"test-support\"] }\n",
        ),
        ("inline-literal", "[dev-dependencies]\nm = { path = '.' }\n"),
        (
            "sub-table",
            "[dev-dependencies.m]\npath = \".\"\nfeatures = [\"test-support\"]\n",
        ),
        (
            "dotted",
            "[dev-dependencies]\nm.path = \".\"\nm.features = [\"a\"]\n",
        ),
        (
            "with-others",
            "[dev-dependencies]\nserde = { workspace = true }\nm = { path = \".\", features = [\"a\"] }\n",
        ),
    ];
    for (name, rest) in cases {
        let (code, text) = run(&fixture(
            &format!("member-self-{name}"),
            &[(MEMBER, &named_m(rest))],
        ));
        assert_eq!(code, 0, "{name}: {text}");
    }
}

/// Everything near the exception is still refused, with the same sentence (IS-89): a version beside the path, the other kinds of table, another
/// path, another crate's name, a git source, and a manifest that does not name its package.
#[test]
fn nothing_else_that_names_its_own_path_is_let_through_by_the_exception() {
    // (name, the manifest, the line of the entry, what the message names)
    let cases: &[(&str, String, usize, &str)] = &[
        (
            "with-a-version",
            named_m("[dev-dependencies]\nm = { path = \".\", version = \"0.1.0\" }\n"),
            4,
            "`m` has its own `path`, `version`",
        ),
        (
            "sub-table-with-a-version",
            named_m("[dev-dependencies.m]\npath = \".\"\nversion = \"0.1.0\"\n"),
            4,
            "`m` has its own `path`, `version`",
        ),
        (
            "in-dependencies",
            named_m("[dependencies]\nm = { path = \".\" }\n"),
            4,
            "`m` has its own `path`",
        ),
        (
            "in-build-dependencies",
            named_m("[build-dependencies]\nm = { path = \".\" }\n"),
            4,
            "`m` has its own `path`",
        ),
        (
            "in-a-target-dev-dependencies",
            named_m("[target.'cfg(unix)'.dev-dependencies]\nm = { path = \".\" }\n"),
            4,
            "`m` has its own `path`",
        ),
        (
            "in-underscore-dev-dependencies",
            named_m("[dev_dependencies]\nm = { path = \".\" }\n"),
            4,
            "`m` has its own `path`",
        ),
        (
            "another-path",
            named_m("[dev-dependencies]\nm = { path = \"../m\" }\n"),
            4,
            "`m` has its own `path`",
        ),
        (
            "dot-slash",
            named_m("[dev-dependencies]\nm = { path = \"./\" }\n"),
            4,
            "`m` has its own `path`",
        ),
        (
            "git",
            named_m("[dev-dependencies]\nm = { git = \"https://example.invalid/m\" }\n"),
            4,
            "`m` has its own `git`",
        ),
        (
            "path-and-git",
            named_m(
                "[dev-dependencies]\nm = { path = \".\", git = \"https://example.invalid/m\" }\n",
            ),
            4,
            "`m` has its own `path`, `git`",
        ),
        (
            "another-crate-by-the-same-path",
            named_m("[dev-dependencies]\nx = { path = \".\" }\n"),
            4,
            "`x` has its own `path`",
        ),
        (
            "another-crate-by-its-own-path",
            named_m("[dev-dependencies]\nx = { path = \"../x\" }\n"),
            4,
            "`x` has its own `path`",
        ),
        (
            "no-package-name",
            "[dev-dependencies]\nm = { path = \".\" }\n".to_owned(),
            2,
            "`m` has its own `path`",
        ),
        (
            "a-version-alone",
            named_m("[dev-dependencies]\nm = \"0.1.0\"\n"),
            4,
            "`m` has its own `version`",
        ),
        (
            "the-exception-does-not-excuse-a-second-entry",
            named_m("[dev-dependencies]\nm = { path = \".\" }\nx = { path = \"../x\" }\n"),
            5,
            "`x` has its own `path`",
        ),
    ];
    for (name, manifest, line, needle) in cases {
        expect_fail(
            &format!("member-self-no-{name}"),
            &[(MEMBER, manifest.as_str())],
            &[
                &format!("{MEMBER}:{line}: "),
                needle,
                "1 mutable reference(s)",
            ],
        );
    }
}

// ------------------------------------------------------------------------------------------- the prikk binary (IS-102)

/// A workflow as ours installs prikk: one step with a target and a `.tar.gz`, one with a target and an extension per system.
const PRIKK_WF: &str = r#"name: t
on: push
env:
  PRIKK_VERSION: "0.63.0"
jobs:
  j:
    runs-on: ubuntu-24.04
    steps:
      - name: Install prikk
        run: |
          set -euo pipefail
          T=x86_64-unknown-linux-gnu
          curl -fsSLO "https://github.com/prikk-vcs/prikk/releases/download/${PRIKK_VERSION}/prikk-${T}.tar.gz"
          want="$(tr -d '\r' < "$GITHUB_WORKSPACE/prikk.sha256" | grep -F "  prikk-${T}.tar.gz")"
          echo "$want"
          echo "$want" | sha256sum -c -
          tar -xzf "prikk-${T}.tar.gz"
      - name: Install prikk everywhere
        shell: bash
        run: |
          set -euo pipefail
          case "$RUNNER_OS" in
            macOS) T=aarch64-apple-darwin; EXT=tar.gz ;;
            Windows) T=x86_64-pc-windows-msvc; EXT=zip ;;
          esac
          curl -fsSLO "https://github.com/prikk-vcs/prikk/releases/download/${PRIKK_VERSION}/prikk-${T}.${EXT}"
          want="$(tr -d '\r' < "$GITHUB_WORKSPACE/prikk.sha256" | grep -F "  prikk-${T}.${EXT}")"
          if command -v sha256sum >/dev/null 2>&1; then echo "$want" | sha256sum -c -; else echo "$want" | shasum -a 256 -c -; fi
          tar -xzf "prikk-${T}.${EXT}"
"#;

fn prikk_dockerfile() -> String {
    format!(
        r#"FROM debian:trixie-slim@{DIGEST}
ARG PRIKK_VERSION=0.63.0
COPY prikk.sha256 /tmp/prikk.sha256
RUN set -eu; \
    case "$TARGETARCH" in \
      amd64) T=x86_64-unknown-linux-gnu ;; \
      arm64) T=aarch64-unknown-linux-gnu ;; \
    esac; \
    cd /tmp; \
    curl -fsSLO "https://github.com/prikk-vcs/prikk/releases/download/${{PRIKK_VERSION}}/prikk-${{T}}.tar.gz"; \
    want="$(grep -F "  prikk-${{T}}.tar.gz" /tmp/prikk.sha256)"; \
    echo "$want" | sha256sum -c -; \
    tar -xzf "prikk-${{T}}.tar.gz" -C /usr/local/bin prikk
"#
    )
}

fn prikk_sums() -> String {
    let value = "0".repeat(64);
    [
        "x86_64-unknown-linux-gnu.tar.gz",
        "aarch64-unknown-linux-gnu.tar.gz",
        "aarch64-apple-darwin.tar.gz",
        "x86_64-pc-windows-msvc.zip",
    ]
    .iter()
    .fold("# the values\n# prikk 0.63.0\n".to_owned(), |all, a| {
        format!("{all}{value}  prikk-{a}\n")
    })
}

fn prikk_run(name: &str, wf: &str, df: &str, sums: Option<&str>) -> (i32, String) {
    let mut files = vec![(".github/workflows/ci.yml", wf), ("Dockerfile", df)];
    if let Some(sums) = sums {
        files.push(("prikk.sha256", sums));
    }
    run(&fixture(name, &files))
}

/// `text` with `old` replaced, once at least: a planting that changes nothing proves nothing.
fn planted(text: &str, old: &str, new: &str) -> String {
    assert!(text.contains(old), "{old:?}");
    text.replacen(old, new, 1)
}

#[test]
fn a_prikk_download_checked_against_the_trees_value_passes() {
    let (code, text) = prikk_run(
        "prikk-ok",
        PRIKK_WF,
        &prikk_dockerfile(),
        Some(&prikk_sums()),
    );
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_download_of_prikk_that_is_not_checked_is_refused() {
    let df = prikk_dockerfile();
    let check = "          echo \"$want\" | sha256sum -c -\n";
    let select = "          want=\"$(tr -d '\\r' < \"$GITHUB_WORKSPACE/prikk.sha256\" | grep -F \"  prikk-${T}.tar.gz\")\"\n";
    let workflows = [
        ("no-check", planted(PRIKK_WF, check, "")),
        (
            "upstreams-own",
            planted(
                PRIKK_WF,
                check,
                "          sha256sum -c \"prikk-${T}.tar.gz.sha256\"\n",
            ),
        ),
        (
            "or-true",
            planted(
                PRIKK_WF,
                check,
                "          echo \"$want\" | sha256sum -c - || true\n",
            ),
        ),
        (
            "and",
            planted(
                PRIKK_WF,
                check,
                "          echo \"$want\" | sha256sum -c - && echo fine\n",
            ),
        ),
        (
            "piped",
            planted(
                PRIKK_WF,
                check,
                "          echo \"$want\" | sha256sum -c - | cat\n",
            ),
        ),
        (
            "in-an-if",
            planted(
                PRIKK_WF,
                check,
                "          if echo \"$want\" | sha256sum -c -; then :; fi\n",
            ),
        ),
        (
            "negated",
            planted(
                PRIKK_WF,
                check,
                "          ! echo \"$want\" | sha256sum -c -\n",
            ),
        ),
        (
            "after-tar",
            planted(
                &planted(PRIKK_WF, check, ""),
                "          tar -xzf \"prikk-${T}.tar.gz\"\n",
                &format!("          tar -xzf \"prikk-${{T}}.tar.gz\"\n{check}"),
            ),
        ),
        (
            "no-set-e",
            planted(
                PRIKK_WF,
                "          set -euo pipefail\n",
                "          set -uo pipefail\n",
            ),
        ),
        (
            "set-plus-e",
            planted(PRIKK_WF, check, &format!("          set +e\n{check}")),
        ),
        (
            "want-again",
            planted(
                PRIKK_WF,
                check,
                &format!("          want=\"other\"\n{check}"),
            ),
        ),
        (
            "other-archive",
            planted(
                PRIKK_WF,
                "grep -F \"  prikk-${T}.tar.gz\"",
                "grep -F \"  prikk-other.tar.gz\"",
            ),
        ),
        (
            "other-list",
            planted(
                PRIKK_WF,
                "\"$GITHUB_WORKSPACE/prikk.sha256\"",
                "\"$RUNNER_TEMP/prikk.sha256\"",
            ),
        ),
        (
            "no-selection",
            planted(
                PRIKK_WF,
                select,
                "          want=\"$(cat prikk-${T}.tar.gz.sha256)\"\n",
            ),
        ),
    ];
    for (name, wf) in workflows {
        let (code, text) = prikk_run(&format!("prikk-{name}"), &wf, &df, Some(&prikk_sums()));
        assert_eq!(code, 1, "{name}: {text}");
        assert!(
            text.contains(
                ".github/workflows/ci.yml:13: the download of prikk-${T}.tar.gz is not checked"
            ),
            "{name}: {text}"
        );
    }
    // other ways of fetching it
    let url = "https://github.com/prikk-vcs/prikk/releases/download/${PRIKK_VERSION}/prikk-${T}.tar.gz\"\n";
    let fetched_otherwise = [
        (
            "literal-version",
            planted(
                PRIKK_WF,
                url,
                "https://github.com/prikk-vcs/prikk/releases/download/0.62.0/prikk-${T}.tar.gz\"\n",
            ),
        ),
        (
            "latest",
            planted(
                PRIKK_WF,
                url,
                "https://github.com/prikk-vcs/prikk/releases/latest/download/prikk-${T}.tar.gz\"\n",
            ),
        ),
        (
            "gh",
            planted(
                PRIKK_WF,
                check,
                &format!("{check}          gh release download --repo prikk-vcs/prikk\n"),
            ),
        ),
        (
            "their-checksum",
            planted(
                PRIKK_WF,
                check,
                &format!(
                    "{check}          curl -fsSLO \"https://github.com/prikk-vcs/prikk/releases/download/${{PRIKK_VERSION}}/prikk-${{T}}.tar.gz.sha256\"\n"
                ),
            ),
        ),
        (
            "installer",
            planted(
                PRIKK_WF,
                check,
                &format!(
                    "{check}          curl -fsSL https://raw.githubusercontent.com/prikk-vcs/prikk/main/install.sh | sh\n"
                ),
            ),
        ),
    ];
    for (name, wf) in fetched_otherwise {
        let (code, text) = prikk_run(&format!("prikk-{name}"), &wf, &df, Some(&prikk_sums()));
        assert_eq!(code, 1, "{name}: {text}");
        assert!(
            text.contains("prikk is fetched only by `curl` of a release archive"),
            "{name}: {text}"
        );
    }
    let wf = planted(
        PRIKK_WF,
        "env:\n",
        "env:\n  PRIKK_URL: https://github.com/prikk-vcs/prikk/releases\n",
    );
    let (code, text) = prikk_run("prikk-outside", &wf, &df, Some(&prikk_sums()));
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("ci.yml:4: prikk's repository is named outside a step"),
        "{text}"
    );
    // the Dockerfile
    for (name, planted_df, needle) in [
        (
            "df-no-check",
            planted(&df, "    echo \"$want\" | sha256sum -c -; \\\n", ""),
            "is not checked",
        ),
        (
            "df-or-true",
            planted(&df, "sha256sum -c -; \\", "sha256sum -c - || true; \\"),
            "is not checked",
        ),
        (
            "df-no-set-e",
            planted(&df, "RUN set -eu; \\", "RUN set -u; \\"),
            "is not checked",
        ),
        (
            "df-no-copy",
            planted(&df, "COPY prikk.sha256 /tmp/prikk.sha256\n", ""),
            "the list is not in the image",
        ),
        (
            "df-written-over",
            planted(
                &df,
                "    cd /tmp; \\\n",
                "    cd /tmp; \\\n    curl -o /tmp/prikk.sha256 https://example.invalid/x; \\\n",
            ),
            "something is written over",
        ),
    ] {
        let (code, text) = prikk_run(
            &format!("prikk-{name}"),
            PRIKK_WF,
            &planted_df,
            Some(&prikk_sums()),
        );
        assert_eq!(code, 1, "{name}: {text}");
        assert!(text.contains(needle), "{name}: {text}");
    }
}

#[test]
fn every_archive_a_download_can_fetch_has_a_value() {
    let df = prikk_dockerfile();
    for (archive, file) in [
        ("prikk-x86_64-unknown-linux-gnu.tar.gz", "ci.yml"),
        ("prikk-aarch64-unknown-linux-gnu.tar.gz", "Dockerfile"),
        ("prikk-aarch64-apple-darwin.tar.gz", "ci.yml"),
        ("prikk-x86_64-pc-windows-msvc.zip", "ci.yml"),
    ] {
        let sums: String = prikk_sums()
            .lines()
            .filter(|l| !l.ends_with(archive))
            .map(|l| format!("{l}\n"))
            .collect();
        let (code, text) = prikk_run(
            &format!("prikk-without-{archive}"),
            PRIKK_WF,
            &df,
            Some(&sums),
        );
        assert_eq!(code, 1, "{archive}: {text}");
        assert!(
            text.contains(&format!("prikk.sha256 has no value for {archive}")),
            "{text}"
        );
        assert!(text.contains(file), "{archive}: {text}");
    }
    let (code, text) = prikk_run("prikk-no-list", PRIKK_WF, &df, None);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("prikk.sha256 is missing"), "{text}");
    let wf = planted(
        PRIKK_WF,
        "          T=x86_64-unknown-linux-gnu\n",
        "          T=\"$(uname -m)\"\n",
    );
    let (code, text) = prikk_run("prikk-no-target", &wf, &df, Some(&prikk_sums()));
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("cannot tell which archives prikk-${T}.tar.gz names"),
        "{text}"
    );
}

#[test]
fn the_list_is_for_the_prikk_version_in_use() {
    let df = prikk_dockerfile();
    let old = planted(&prikk_sums(), "# prikk 0.63.0", "# prikk 0.62.0");
    let (code, text) = prikk_run("prikk-old-list", PRIKK_WF, &df, Some(&old));
    assert_eq!(code, 1, "{text}");
    for needle in [
        "prikk.sha256:2: the values are for prikk 0.62.0, and .github/workflows/ci.yml:4 names PRIKK_VERSION 0.63.0",
        "Dockerfile:2 names PRIKK_VERSION 0.63.0",
    ] {
        assert!(text.contains(needle), "{needle}: {text}");
    }
    let value = "0".repeat(64);
    for (name, sums, needle) in [
        (
            "no-version",
            planted(&prikk_sums(), "# prikk 0.63.0\n", ""),
            "0 `# prikk X.Y.Z` lines",
        ),
        (
            "two-versions",
            planted(
                &prikk_sums(),
                "# prikk 0.63.0\n",
                "# prikk 0.63.0\n# prikk 0.63.0\n",
            ),
            "2 `# prikk X.Y.Z` lines",
        ),
        (
            "short",
            planted(&prikk_sums(), &value, "abc"),
            "not `<64 lowercase hex>",
        ),
        (
            "twice",
            format!(
                "{}{value}  prikk-x86_64-pc-windows-msvc.zip\n",
                prikk_sums()
            ),
            "has two values",
        ),
    ] {
        let (code, text) = prikk_run(&format!("prikk-{name}"), PRIKK_WF, &df, Some(&sums));
        assert_eq!(code, 1, "{name}: {text}");
        assert!(text.contains(needle), "{name}: {text}");
    }
}

// ------------------------------------------------------------------------------- the internal crates' versions (IS-103)

const ROOT_MANIFEST: &str = "[workspace]\nmembers = [\"a\"]\n\n[workspace.package]\nversion = \"0.11.0\"\n\n[workspace.dependencies]\nplaneter-core = { version = \"0.11.0\", path = \"crates/planeter-core\" }\nplaneter-web = { path = \"crates/planeter-web\", version = \"0.11.0\" }\nserde = { version = \"1\", features = [\"derive\"] }\n";

#[test]
fn internal_crates_at_the_workspaces_version_pass() {
    let (code, text) = run(&fixture("root-ok", &[("Cargo.toml", ROOT_MANIFEST)]));
    assert_eq!(code, 0, "{text}");
}

#[test]
fn an_internal_crate_at_another_version_is_refused_in_every_form() {
    let entry = "planeter-core = { version = \"0.11.0\", path = \"crates/planeter-core\" }\n";
    for (name, new, has) in [
        (
            "older",
            "planeter-core = { version = \"0.10.0\", path = \"crates/planeter-core\" }\n",
            "version \"0.10.0\"",
        ),
        (
            "caret",
            "planeter-core = { version = \"^0.11.0\", path = \"crates/planeter-core\" }\n",
            "version \"^0.11.0\"",
        ),
        (
            "none",
            "planeter-core = { path = \"crates/planeter-core\" }\n",
            "no version",
        ),
        (
            "string",
            "planeter-core = \"0.10.0\"\n",
            "version \"0.10.0\"",
        ),
        (
            "dotted",
            "planeter-core.version = \"0.10.0\"\nplaneter-core.path = \"crates/planeter-core\"\n",
            "version \"0.10.0\"",
        ),
        (
            "a-path-under-another-name",
            "core = { version = \"0.10.0\", path = \"crates/planeter-core\" }\n",
            "version \"0.10.0\"",
        ),
    ] {
        let manifest = planted(ROOT_MANIFEST, entry, new);
        let (code, text) = run(&fixture(
            &format!("root-{name}"),
            &[("Cargo.toml", &manifest)],
        ));
        assert_eq!(code, 1, "{name}: {text}");
        assert!(
            text.contains("Cargo.toml:8: the internal crate"),
            "{name}: {text}"
        );
        assert!(text.contains(has), "{name}: {text}");
        assert!(
            text.contains("[workspace.package] version is \"0.11.0\""),
            "{name}: {text}"
        );
    }
    // its own table, and a release that moved the workspace's version and forgot both entries
    let table = planted(
        ROOT_MANIFEST,
        entry,
        "[workspace.dependencies.planeter-core]\nversion = \"0.10.0\"\npath = \"crates/planeter-core\"\n[workspace.dependencies]\n",
    );
    let (code, text) = run(&fixture("root-table", &[("Cargo.toml", &table)]));
    assert_eq!(code, 1, "{text}");
    let bumped = planted(
        ROOT_MANIFEST,
        "[workspace.package]\nversion = \"0.11.0\"",
        "[workspace.package]\nversion = \"0.11.1\"",
    );
    let (code, text) = run(&fixture("root-bumped", &[("Cargo.toml", &bumped)]));
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("`planeter-core`") && text.contains("`planeter-web`"),
        "{text}"
    );
}
