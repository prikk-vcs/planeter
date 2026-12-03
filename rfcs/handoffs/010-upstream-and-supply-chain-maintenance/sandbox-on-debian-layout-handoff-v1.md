# The sandbox on Debian and Ubuntu, and gates that run what we ship (IS-87, IS-88) — Implementation Handoff (v1)

| | |
|---|---|
| Document | **Release-blocking. Do this before anything else; 0.12.0 has no candidate until it is done.** Your finding is right: I reproduced it on the published `0.11.0` image (with the code's arguments neither `prikk` nor `curl` starts; with `/lib64` → `usr/lib64` both do), and the line is in all twelve releases. Stopping at step one instead of working round it was the right call. |
| Status | Assigned 2026-12-03. The sui-id run (§2 of the previous handoff) waits and follows this. |
| Basis | RFC 010 **Amendment 3** (read it first); your review request and `rig/`; `planeter-prikk/src/sandbox.rs` (≈ line 445), `planeter-core/src/fetch.rs` (≈ line 195), `planeter-prikk/src/cli.rs::probe_binary`, `planeter/src/main.rs` (≈ line 124); `.github/workflows/{ci,release}.yml`; `planeter-pin-check`; the `Dockerfile` header and `docs/RELEASING.md` (IS-18). |
| Audience | Dev team. **Heat: CI does the heavy work (it costs this machine nothing). Locally: the touched crates' tests through the runner; an image build or release build only when no other build is running; no whole-suite run.** |

## 1. The layout (Amendment 3 A) — IS-87
- One function in `planeter-prikk` returns the `bwrap` arguments for `/lib`, `/lib64`, `/bin`, `/sbin` from a given root: link into `/usr` (relative `usr/…` or absolute `/usr/…`) → `--symlink` with the host's own text; real directory → `--ro-bind`; link elsewhere, or absent → nothing. Both sandboxes call it; **no second copy of the list remains** (a source test).
- Tests over fixture roots: the Debian/Ubuntu layout (`lib64` → `usr/lib64`), the Arch layout (`lib64` → `usr/lib`), no merged `/usr` (real directories), no `/lib64` (arm64), a link out of `/usr`. Mutation: the old fixed list put back fails the Debian fixture.

## 2. CI runs the sandboxed tests (C)
- The Linux test job installs `bubblewrap` and enables what it needs on `ubuntu-24.04` (unprivileged user namespaces are restricted by AppArmor there; say exactly what you set and why it is acceptable on a one-job runner).
- **A test that would skip for want of `bwrap` or the sandbox fails in CI.** The mechanism is yours (a variable the shared skip helpers read, for example); what I need is that no such test can skip there unnoticed, and a test that shows it. Skips for other reasons are unchanged.
- **Show it red first:** this change alone, on the code before §1, in a draft pull request (closed afterwards): the run fails on Ubuntu with the `execvp` line. Then merge in order: §1, then §2, `main` green.
- **Expect more than the loader.** The sandboxed tests have never run on Ubuntu or Debian. Report **every** failure with its numbers. **Do not loosen a ceiling, a limit, a sandbox flag or an assertion to make one pass:** bring it to me.

## 3. The server proves its sandbox at start (B)
- Before listening: `prikk --version` through the sandbox, `prlimit` and flags the server will use (the same command builder, not a copy), bounded in time and output; with an identity provider configured, `curl --version` through the fetcher's. No `bwrap`, or a sandbox that cannot run its program → **refuse to start**: one sentence naming the program, `bwrap`'s first line (made printable), and where the documentation is. A missing `prikk` behaves as before.
- Tests for each refusal and for the pass. The server-binary tests that use a stand-in `prikk` must still mean what they meant: say which needed a change and why; **no switch that turns the check off in a production build.**

## 4. The release gate runs the image (D)
- In `release.yml`, per architecture, before any push or attestation: start the server in the built image with the documented flags, see the listening line, create an account and a token with the operator commands, **create a repository (201), read its page and its refs (200)**. Throw-away values only; no secret in the log.
- `planeter-pin-check` refuses a workflow that pushes or attests without that step, as it does for the two it knows. Run the workflow's `dry-run` and give its id; both architectures.
- **Show that the gate bites:** on a branch, with the old list restored, the dry run fails (or, if a dry run cannot be run from a branch, build that image locally once and run the step's script against it: say which).

## 5. The documented flags (E) — IS-88
- Your measurement: `seccomp=unconfined` alone cannot mount `/proc`; the advised `--cap-add SYS_ADMIN` makes `bwrap` refuse. Find **the narrowest set that works**, on Docker (the CI runner) and on rootless Podman, **each flag shown necessary by leaving it out**; prefer a narrower form where one exists (for example `unmask=/proc/*` before `unmask=ALL`).
- A short page, `docs/container.md`: the full run command for each, what each flag loosens in the **container's** confinement and why planeter needs it, the volumes and settings a first start needs. The `Dockerfile` header, `RELEASING.md` and the release-notes line of `release.yml` point to it; the README links it. Wrong advice is removed.

## 6. Then
- Run `rig/step1.sh` on the **fixed image as built**: is a private authority added by `update-ca-certificates` honoured, with no other change? State the answer in `docs/accounts.md` in place of the fault.
- `CHANGELOG.md`: the "Known fault" paragraph becomes the **first** entry of `[Unreleased]`: what failed, where, since when (every release), and that it is fixed.

## Non-change scope
No ceiling, limit, quota or sandbox isolation flag changes; no new bind beyond §1; no dependency, pin, floor or version; no edit of STATUS, SCHEDULE, ledgers, RFCs, threat model, security reviews; no tag, no publish; nothing is changed on GitHub releases or the registry.

## Acceptance criteria
CI is green on `main` with the sandboxed tests running and none skipped for want of the sandbox; the dry run's image gate creates and reads a repository on both architectures; a server whose sandbox cannot work does not start and says why; the documented command, followed as written, gives a working server.

## Required evidence
Commits (hash → what); the red run's id (§2) and the green one; every Ubuntu failure found and what was done; the self-check's sentences; the dry run's id and the gate's output; the flag table (each left out → what happened); `rig/step1.sh` on the fixed image; heat lines of any local build; deviations and open questions. Final reply: the review-request path only.
