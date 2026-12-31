//! The English catalog (RFC 012 D-3): whole sentences with named placeholders. The wording follows
//! `docs/glossary.md` (RFC 012 D-4, plain words): a change to a user-facing message is a change to that page
//! first, and `tests/glossary.rs` fails if the two disagree. The order follows [`super::Key`].

use super::{Entry, msg, plural_msg};

/// The server's messages for this language.
pub static DEF: super::LangDef = super::LangDef::new(&planeter_i18n::languages::en::EN, CATALOG);

pub const CATALOG: &[Entry] = &[
    // layout and navigation
    msg("layout.sign_in", "Sign in"),
    msg("layout.sign_out", "Sign out"),
    msg("layout.skip", "Skip to content"),
    msg("layout.nav_repository", "Repository"),
    msg("layout.footer", "{product} {version}"),
    msg("layout.language", "Language"),
    msg("nav.code", "Files"),
    msg("nav.history", "History"),
    msg("nav.refs", "Branches and tags"),
    msg("nav.verify", "Verification"),
    // page titles (one pattern: page · context · product)
    msg("title.home", "Find a repository · {product}"),
    msg(
        "title.home_error",
        "Find a repository · address not recognised · {product}",
    ),
    msg("title.busy", "Busy · {path} · {product}"),
    msg("title.login", "Sign in · {product}"),
    msg("title.login_failed", "Sign in · not accepted · {product}"),
    msg(
        "title.login_locked",
        "Sign in · too many attempts · {product}",
    ),
    msg("title.not_found", "Not found · {path} · {product}"),
    msg("title.unavailable", "Unavailable · {path} · {product}"),
    msg(
        "title.too_large",
        "Too large to show here · {path} · {product}",
    ),
    msg("title.repo", "{repo} · {product}"),
    msg("title.tree", "{prefix} · {repo} · {product}"),
    msg("title.file", "{path} · {repo} · {product}"),
    msg("title.history", "History · {repo} · {product}"),
    msg("title.change", "Change {target} · {repo} · {product}"),
    msg("title.refs", "Branches and tags · {repo} · {product}"),
    msg("title.verify", "Verification · {repo} · {product}"),
    // home
    msg(
        "home.intro",
        "planeter hosts prikk repositories. To open one, enter its address, written as {address}.",
    ),
    msg("home.address_example", "owner/name"),
    msg("home.address_label", "Repository address"),
    msg(
        "home.address_error",
        "That is not a repository address. Write it as {address}.",
    ),
    msg("home.open", "Open repository"),
    // sign-in
    msg("login.heading", "Sign in"),
    msg(
        "login.failed",
        "The username or password was not correct. Check both and try again.",
    ),
    msg("login.sso", "Sign in with single sign-on"),
    msg(
        "login.passwords_off",
        "Password sign-in is turned off on this server. Sign in through the sign-in provider.",
    ),
    msg("login.user", "Username"),
    msg("login.password", "Password"),
    msg("login.submit", "Sign in"),
    msg(
        "login.locked",
        "Too many sign-in attempts. Wait a few minutes and try again.",
    ),
    // the plain pages
    msg("not_found.heading", "Not found"),
    msg(
        "not_found.body",
        "There is no repository at this address, or you do not have access to it. Check the address, or sign in if the repository is private.",
    ),
    msg("unavailable.heading", "Temporarily unavailable"),
    msg(
        "unavailable.body",
        "This repository could not be read right now. Try again in a little while. If it keeps happening, tell the person who runs this server.",
    ),
    msg("busy.heading", "The server is busy"),
    msg(
        "busy.body",
        "Too many requests are being handled right now. Try again in a little while.",
    ),
    msg("too_large.heading", "Too large to show here"),
    msg(
        "too_large.body",
        "This is too large for this server to show. You can download it, or tell the person who runs this server.",
    ),
    // a missing path in a repository the reader may read (IS-45); the heading and title are `not_found.*`
    msg(
        "no_such_path.body",
        "This file or folder was not found in this repository. Check the path, or go back to the files.",
    ),
    msg("no_such_path.link", "Go to the files"),
    // repository, tree, file
    msg("repo.location", "Showing {point}"),
    msg("repo.location_branch", "Showing {point} · branch {branch}"),
    msg("tree.at", "Showing {point}"),
    msg("listing.size_and_encoding", "{size} · {encoding}"),
    msg("listing.caption", "Files and folders"),
    msg("listing.name", "Name"),
    msg("listing.details", "Size and type"),
    msg("listing.folder", "folder"),
    msg(
        "file.binary",
        "This file is not text, so it cannot be shown here. {download}.",
    ),
    msg("file.download_named", "Download {name}"),
    // sizes
    msg("size.bytes", "{value} B"),
    msg("size.kib", "{value} KiB"),
    msg("size.mib", "{value} MiB"),
    msg("size.gib", "{value} GiB"),
    // assurance labels (trust-bearing)
    msg("assurance.verified", "Verified"),
    msg("assurance.sealed", "Signed into the history"),
    msg("assurance.queued", "Held here, not signed in"),
    msg("assurance.unverified", "Verification failed"),
    msg("assurance.verify_unavailable", "Could not be checked now"),
    // in-place explanations (a native <details>, no script); the wording is on the glossary page.
    msg("explain.summary", "What does this mean?"),
    msg(
        "explain.verified",
        "prikk ran all of its checks on this repository just now, and they found no problems.",
    ),
    msg(
        "explain.signed",
        "A maintainer signed this patch into the project's history. The Verification page shows whether the whole repository checks out.",
    ),
    msg(
        "explain.queued",
        "This patch is held on this server. A maintainer has not signed it into the project's history, so it is not part of the verified record.",
    ),
    msg(
        "explain.failed",
        "prikk checked this repository and found problems. The Verification page lists what was found.",
    ),
    msg(
        "explain.failed_here",
        "prikk checked this repository and found problems. They are listed below.",
    ),
    msg("explain.unavailable", "Try again in a little while."),
    msg("explain.patch", "A patch is one recorded edit."),
    msg(
        "explain.rollback",
        "A rollback is a change that undoes an earlier change.",
    ),
    // history, change, refs, verify
    msg("history.heading", "History {ref}"),
    msg("history.rollback", "rollback"),
    plural_msg("history.patch_count", "{count} patch", "{count} patches"),
    msg(
        "history.empty",
        "There are no signed changes on this branch yet.",
    ),
    msg("history.col.change", "Change"),
    msg("history.col.kind", "Kind"),
    msg("history.col.patches", "Patches"),
    msg("history.change_fallback", "Change {id}"),
    msg("change.heading", "Change {target}"),
    msg("change.patch", "patch {id}"),
    msg("change.col.operation", "Operation"),
    msg("change.col.paths", "Paths"),
    msg("refs.branches", "Branches"),
    msg("refs.tags", "Tags"),
    msg("refs.current", "current"),
    msg("refs.closed", "closed"),
    msg("refs.no_tags", "No tags."),
    msg("refs.heading", "Branches and tags"),
    msg("refs.col.branch", "Branch"),
    msg("refs.col.tag", "Tag"),
    msg("refs.col.state", "State"),
    msg("refs.col.target", "Target"),
    msg("verify.heading", "Verification"),
    msg(
        "verify.intro",
        "These checks were run just now, when you opened this page. They are never reused from an earlier visit.",
    ),
    msg("verify.findings", "What was found"),
    msg(
        "verify.received_unadopted.heading",
        "History received under a key this repository has not trusted",
    ),
    plural_msg(
        "verify.received_unadopted.note",
        "This history is kept apart from the repository's branches and is not verified. prikk reported {count} item; its own words follow, in English.",
        "This history is kept apart from the repository's branches and is not verified. prikk reported {count} items; its own words follow, in English.",
    ),
    msg(
        "verify.set_aside.heading",
        "History of a removed key, reached only through closed branches",
    ),
    plural_msg(
        "verify.set_aside.note",
        "History signed by a key that was removed is reached only through {count} closed branch. A trusted key closed it, so prikk set it aside and the verification passed. Its own words follow, in English.",
        "History signed by a key that was removed is reached only through {count} closed branches. A trusted key closed them, so prikk set them aside and the verification passed. Their own words follow, in English.",
    ),
    msg("verify.status.evaluated", "completed"),
    msg("verify.status.failed", "problem found"),
    msg(
        "verify.status.not_evaluated",
        "not run (blocked by {check})",
    ),
    // The status of a not-run check whose blocker prikk did not name (never seen from prikk 0.52).
    msg("verify.status.not_run", "not run"),
    msg("verify.status.halted", "stopped early"),
    msg(
        "verify.status.halted_after",
        "stopped early (after {check})",
    ),
    msg("verify.col.stage", "Check"),
    msg("verify.col.status", "Status"),
    msg("verify.col.detail", "Detail"),
    // the API's error messages and hints
    msg("error.not_found.message", "No such resource."),
    msg(
        "error.not_found.hint",
        "Check the owner, the repository name and the path, and that your token may read it.",
    ),
    msg(
        "error.unavailable.message",
        "The repository could not be read right now.",
    ),
    msg("error.unavailable.hint", "Try again in a little while."),
    msg("error.busy.message", "The server is busy."),
    msg(
        "error.busy.hint",
        "Retry after the number of seconds in the Retry-After header.",
    ),
    msg("error.invalid_request.message", "The request is malformed."),
    msg(
        "error.invalid_request.hint",
        "Check the request against the OpenAPI document at {document}.",
    ),
    msg(
        "error.method_not_allowed.message",
        "That method is not supported here.",
    ),
    msg("error.method_not_allowed.hint", "Use GET."),
    msg(
        "error.raw_elsewhere.message",
        "Raw file bytes are not served from this address.",
    ),
    msg(
        "error.raw_elsewhere.hint",
        "Use the link on the file's page, or the content origin named in the OpenAPI document.",
    ),
    msg(
        "error.too_large.message",
        "This is too large to serve here.",
    ),
    msg(
        "error.too_large.hint",
        "Download it from the content origin, or tell the operator.",
    ),
    msg(
        "error.too_large.raw_hint",
        "This server does not serve files that large; ask the person who runs this server.",
    ),
    msg(
        "error.internal.message",
        "The server could not complete the request.",
    ),
    msg(
        "error.internal.hint",
        "Try again later; if it persists, tell the operator.",
    ),
    msg(
        "error.transport_off.message",
        "Artifact fetches are not set up on this server.",
    ),
    msg(
        "error.transport_off.hint",
        "Ask the person who runs this server to configure the export spool.",
    ),
    msg(
        "error.unknown_ref.message",
        "The repository has no ref with that name.",
    ),
    msg(
        "error.unknown_ref.hint",
        "Take the ref names from the advertisement of the repository.",
    ),
    msg(
        "error.unknown_kind.message",
        "That fetch kind is not supported.",
    ),
    msg(
        "error.unknown_kind.hint",
        "Use kind=archive or kind=bundle.",
    ),
    msg(
        "error.bundle_of_received_ref.message",
        "A received ref cannot be fetched as a bundle.",
    ),
    msg(
        "error.bundle_of_received_ref.hint",
        "Fetch the whole repository with kind=archive instead.",
    ),
    msg("error.no_have_list.message", "That ref has no have-list."),
    msg(
        "error.no_have_list.hint",
        "Ask for the have-list of a published branch: take the name from the advertisement.",
    ),
    msg(
        "error.not_verified.message",
        "The exported artifact did not pass verification, so it was not served.",
    ),
    msg(
        "error.not_verified.hint",
        "Try again in a little while, or fetch a published ref as kind=bundle.",
    ),
    msg(
        "error.export_failed.message",
        "The artifact could not be exported right now.",
    ),
    msg("error.export_failed.hint", "Try again in a little while."),
    msg(
        "error.export_failed.deadline_hint",
        "The export took longer than this server allows; ask the person who runs this server to raise the export deadline.",
    ),
    msg(
        "error.export_failed.ceiling_hint",
        "The export needs more memory than this server allows; ask the person who runs this server to raise the export memory limit.",
    ),
    msg(
        "error.export_failed.spool_hint",
        "The artifact is larger than the whole export spool; ask the person who runs this server to enlarge it.",
    ),
    msg("error.rate_limited.message", "Too many requests."),
    msg(
        "error.rate_limited.hint",
        "Retry after the number of seconds in the Retry-After header.",
    ),
    msg(
        "error.range_not_satisfiable.message",
        "The requested byte range cannot be served.",
    ),
    msg(
        "error.range_not_satisfiable.hint",
        "Ask for a range inside the artifact; the Content-Range header gives its size.",
    ),
    msg(
        "error.invalid_request.ref_hint",
        "A bundle needs a ref: add ref=NAME, taking the name from the advertisement.",
    ),
    // quota refusals of a proposal (RFC 005 D-9)
    msg(
        "quota.open_proposals.message",
        "You already have {used} open proposals in this repository, and the limit is {limit}.",
    ),
    msg(
        "quota.open_proposals.hint",
        "Close one of your open proposals.",
    ),
    msg(
        "quota.accepted_bytes.message",
        "You have already sent {used} MiB to this repository, and the limit is {limit} MiB.",
    ),
    msg(
        "quota.accepted_bytes.hint",
        "Ask the person who runs this server to raise the limit, because what you have sent stays on the server even after a proposal is closed.",
    ),
    msg(
        "quota.revisions.message",
        "This proposal already has {used} revisions, and the limit is {limit}.",
    ),
    msg(
        "quota.revisions.hint",
        "Open a new proposal for further work.",
    ),
    msg(
        "quota.capacity.message",
        "This repository has reached its capacity for proposals: {used} MiB of {limit} MiB are in use.",
    ),
    msg(
        "quota.capacity.hint",
        "Ask a maintainer to close finished proposals, or ask the person who runs this server to raise the capacity.",
    ),
    // making a proposal (RFC 004 part 3b)
    msg(
        "error.forbidden.message",
        "You can read this repository, but you may not make proposals to it.",
    ),
    msg(
        "error.forbidden.hint",
        "Ask a maintainer for write access, or to open proposals to every signed-in user.",
    ),
    msg(
        "error.length_required.message",
        "The proposal did not say how long it is.",
    ),
    msg(
        "error.length_required.hint",
        "Send the proposal with a Content-Length header.",
    ),
    msg(
        "error.payload_too_large.message",
        "That proposal is larger than this server accepts.",
    ),
    msg(
        "error.payload_too_large.hint",
        "Ask the person who runs this server to raise the limit.",
    ),
    msg(
        "error.needs_recovery.message",
        "This repository is waiting for recovery after a write that did not finish, so it takes no new proposals right now.",
    ),
    msg(
        "error.needs_recovery.hint",
        "Try again later. Reading is not affected, and the person who runs this server can see why in the server log.",
    ),
    msg(
        "error.quota_exceeded.message",
        "A limit on proposals to this repository was reached.",
    ),
    msg(
        "error.quota_exceeded.hint",
        "The details are in this response: for open proposals close one, for revisions open a new proposal, and for what the server stores ask the person who runs it.",
    ),
    msg(
        "error.base_unknown.message",
        "The base you named is not in this repository's history.",
    ),
    msg(
        "error.base_unknown.hint",
        "Send the base first, or leave it out.",
    ),
    msg(
        "error.declaration_misses_added.message",
        "Your list of patches leaves out patches that this artifact added.",
    ),
    msg(
        "error.declaration_misses_added.hint",
        "Your artifact is already on this server; send the same artifact again with a corrected list.",
    ),
    msg(
        "error.declared_not_held.message",
        "Your list of patches names patches this repository does not hold.",
    ),
    msg(
        "error.declared_not_held.hint",
        "Your artifact is already on this server; send the same artifact again with a corrected list.",
    ),
    msg(
        "error.no_new_content.message",
        "This artifact adds nothing that the repository did not already hold.",
    ),
    msg(
        "error.no_new_content.hint",
        "There is nothing to propose, so if you changed something, build the artifact again.",
    ),
    msg(
        "error.unknown_proposal.message",
        "This repository has no proposal with that id.",
    ),
    msg(
        "error.unknown_proposal.hint",
        "Take the id from an earlier response, or leave it out to open a new proposal.",
    ),
    msg(
        "error.proposal_not_open.message",
        "That proposal has landed or been closed, so it takes no more revisions.",
    ),
    msg(
        "error.proposal_not_open.hint",
        "Open a new proposal instead.",
    ),
    msg(
        "error.not_your_proposal.message",
        "That proposal was opened by somebody else.",
    ),
    msg(
        "error.not_your_proposal.hint",
        "Open a proposal of your own, or ask a maintainer.",
    ),
    msg(
        "error.accept_refused.message",
        "prikk refused this artifact, and nothing was added to the repository.",
    ),
    msg(
        "error.accept_refused.hint",
        "Read the reason in the detail field, then fix the artifact and send it again.",
    ),
    msg(
        "error.intent_pending.message",
        "Somebody else has already started sending this exact artifact and it has not finished.",
    ),
    msg(
        "error.intent_pending.hint",
        "Try again once the repository has recovered.",
    ),
    msg(
        "error.incomplete.message",
        "The repository did not finish taking in your artifact.",
    ),
    msg(
        "error.incomplete.hint",
        "Send the same artifact again once the repository has recovered.",
    ),
    msg(
        "error.invalid_request.framing_hint",
        "Start the body with PLANETER-PROPOSE-1, then the metadata length, the metadata and the artifact, as the API document describes.",
    ),
    msg(
        "error.invalid_request.metadata_hint",
        "Fix the field named in the reason and send the proposal again, as the API document lists the fields.",
    ),
    msg(
        "error.forbidden_admin.message",
        "You can read this repository, but you may not administer it.",
    ),
    msg(
        "error.forbidden_admin.hint",
        "Ask an administrator of the repository.",
    ),
    msg(
        "error.propose_off.message",
        "Proposals are not set up on this server.",
    ),
    msg(
        "error.propose_off.hint",
        "Ask the person who runs this server to configure the artifact store.",
    ),
    msg(
        "propose.held",
        "Your work is held for review on this server, and no branch has changed.",
    ),
    msg(
        "propose.already_recorded",
        "This exact artifact was already recorded, so nothing was added, and no branch has changed.",
    ),
    // recovery (RFC 004 part 4)
    msg(
        "recovery.cause.accept_deadline",
        "An accept took longer than this server allows and was stopped.",
    ),
    msg(
        "recovery.cause.accept_ceiling",
        "An accept needed more memory than this server allows and was stopped.",
    ),
    msg("recovery.cause.accept_failed", "An accept failed part-way."),
    msg(
        "recovery.cause.accept_unreadable",
        "An accept finished but what it printed could not be read.",
    ),
    msg(
        "recovery.cause.accept_not_recorded",
        "An accept finished but its record could not be saved.",
    ),
    msg(
        "recovery.cause.server_stopped",
        "The server stopped while a write was in progress.",
    ),
    msg(
        "recovery.cause.delivery_unfinished",
        "The server stopped while a delivery was being carried out.",
    ),
    msg(
        "recovery.cause.other",
        "The flag was set for a reason this server does not recognise.",
    ),
    msg(
        "recovery.blocker.cause_not_ours",
        "The flag was not set by an unfinished accept, so it is not cleared by itself.",
    ),
    msg(
        "recovery.blocker.lease_held",
        "The repository's lease is held right now.",
    ),
    msg(
        "recovery.blocker.foreign_process",
        "A process that is not this server's is using the repository.",
    ),
    msg(
        "recovery.blocker.doctor_problems",
        "The repository check found problems that need a person.",
    ),
    msg(
        "recovery.blocker.output_unreadable",
        "The output of a repository tool could not be read, so nothing was changed.",
    ),
    msg(
        "recovery.blocker.unexpected_lock",
        "A lock of an unexpected kind, or outside the repository, was found.",
    ),
    msg(
        "recovery.blocker.too_many_open_intents",
        "More proposals are waiting than the lease records account for.",
    ),
    msg(
        "recovery.blocker.processes_uninspected",
        "Some processes could not be inspected, so it cannot be ruled out that one of them is using the repository.",
    ),
    plural_msg(
        "recovery.note.unreached_objects",
        "The repository check found {count} stored item that nothing uses. This does not stop recovery, and nothing needs to be done about it.",
        "The repository check found {count} stored items that nothing uses. This does not stop recovery, and nothing needs to be done about it.",
    ),
    msg(
        "recovery.outcome.recovered",
        "The repository is writable again.",
    ),
    msg(
        "recovery.outcome.stopped",
        "Recovery stopped and changed nothing more, and the flag is still set.",
    ),
    msg(
        "recovery.outcome.not_now",
        "The repository is busy right now, so try again.",
    ),
    msg(
        "recovery.outcome.nothing_to_do",
        "The repository was not waiting for recovery.",
    ),
    msg(
        "error.unknown_intent.message",
        "That is not an open proposal of this repository.",
    ),
    msg(
        "error.unknown_intent.hint",
        "Take the ids from the open proposals in the recovery plan.",
    ),
    // pages that used to be bare strings (T7): a heading, one sentence, one link
    msg("page.link.sign_in", "Go to the sign-in page"),
    msg("page.link.home", "Go to the home page"),
    msg("page.template_error", "template error"),
    msg(
        "page.csrf.title",
        "The request was not accepted · {product}",
    ),
    msg("page.csrf.heading", "The request was not accepted"),
    msg(
        "page.csrf.body",
        "The form could not be confirmed as yours, so nothing was done. Go back, reload the page and try again.",
    ),
    msg(
        "page.form_incomplete.title",
        "The form was incomplete · {product}",
    ),
    msg("page.form_incomplete.heading", "The form was incomplete"),
    msg(
        "page.form_incomplete.body",
        "Some fields were empty, so nothing was done. Go back and fill them in.",
    ),
    msg(
        "page.sso_off.title",
        "Single sign-on is not set up · {product}",
    ),
    msg("page.sso_off.heading", "Single sign-on is not set up"),
    msg(
        "page.sso_off.body",
        "This server has no single sign-on provider configured. Try signing in with your username instead.",
    ),
    msg(
        "page.sso_down.title",
        "Single sign-on is not available right now · {product}",
    ),
    msg(
        "page.sso_down.heading",
        "Single sign-on is not available right now",
    ),
    msg(
        "page.sso_down.body",
        "The sign-in provider could not be reached. Try signing in with your username instead.",
    ),
    msg(
        "page.sso_incomplete.title",
        "The sign-in did not complete · {product}",
    ),
    msg(
        "page.sso_incomplete.heading",
        "The sign-in did not complete",
    ),
    msg(
        "page.sso_incomplete.body",
        "The sign-in provider's reply was incomplete. Try signing in with your username instead.",
    ),
    msg("page.signed_in.title", "Signed in · {product}"),
    msg("page.signed_in.heading", "Signed in"),
    msg("page.signed_in.body", "You are signed in."),
    msg("page.signed_in.continue", "Continue"),
    msg(
        "page.sso_mismatch.title",
        "The sign-in did not match · {product}",
    ),
    msg("page.sso_mismatch.heading", "The sign-in did not match"),
    msg(
        "page.sso_mismatch.body",
        "The sign-in could not be matched to the request that started it. Try signing in with your username instead.",
    ),
    msg(
        "page.sso_expired.title",
        "The sign-in has expired · {product}",
    ),
    msg("page.sso_expired.heading", "The sign-in has expired"),
    msg(
        "page.sso_expired.body",
        "The sign-in took too long and has expired. Try signing in with your username instead.",
    ),
    msg(
        "page.sso_refused.title",
        "The sign-in was not accepted · {product}",
    ),
    msg("page.sso_refused.heading", "The sign-in was not accepted"),
    msg(
        "page.sso_refused.body",
        "The sign-in provider did not accept the sign-in. Try signing in with your username instead.",
    ),
    msg(
        "page.sso_unlinked.title",
        "This account is not linked · {product}",
    ),
    msg("page.sso_unlinked.heading", "This account is not linked"),
    msg(
        "page.sso_unlinked.body",
        "This single sign-on identity is not linked to a planeter account. Ask the person who runs this server.",
    ),
    msg(
        "page.sso_disabled.title",
        "This account is disabled · {product}",
    ),
    msg("page.sso_disabled.heading", "This account is disabled"),
    msg(
        "page.sso_disabled.body",
        "This account has been disabled. Ask the person who runs this server.",
    ),
    msg(
        "page.server_error.title",
        "Something went wrong · {product}",
    ),
    msg("page.server_error.heading", "Something went wrong"),
    msg(
        "page.server_error.body",
        "Something went wrong on the server, and you were not signed in. Try again in a little while.",
    ),
    // proposals you can see (RFC 005 part 5)
    msg(
        "error.reason_required.message",
        "A proposal is closed with a reason, and none was given.",
    ),
    msg(
        "error.reason_required.hint",
        "Add a reason of a sentence or two, and send the request again.",
    ),
    msg(
        "error.proposal_final.message",
        "That proposal has already landed or been closed, so it cannot be closed again.",
    ),
    msg(
        "error.proposal_final.hint",
        "Nothing more can be done to it; open a new proposal for further work.",
    ),
    msg(
        "error.artifact_removed.message",
        "The files of that revision were kept until {date} and have since been removed.",
    ),
    msg(
        "error.artifact_removed.hint",
        "If they are still needed, ask the person who proposed them to send them again.",
    ),
    msg(
        "error.changes_unavailable.partly_landed.message",
        "Some of this revision's work has landed in the project's branch and some is still waiting here, so its changes cannot be shown as one change.",
    ),
    msg(
        "error.changes_unavailable.partly_landed.hint",
        "Look at the project's history for what landed. The rest is still held for review.",
    ),
    msg(
        "error.changes_unavailable.claim_not_held.message",
        "The changes of this revision cannot be shown here any more.",
    ),
    msg(
        "error.changes_unavailable.claim_not_held.hint",
        "Its work is no longer waiting here for review, so look at the project's history or download the revision's files and read them on your own computer.",
    ),
    msg(
        "error.changes_unavailable.not_one_change.message",
        "This revision is not one chain of changes, so no file-by-file view is made.",
    ),
    msg(
        "error.changes_unavailable.not_one_change.hint",
        "The view needs one line of work with a single end, so download the revision's files and read them on your own computer.",
    ),
    msg(
        "error.changes_unavailable.tree_too_large.message",
        "This revision has too many files, or files too large, for a file-by-file view.",
    ),
    msg(
        "error.changes_unavailable.tree_too_large.hint",
        "Download the revision's files and read them on your own computer.",
    ),
    msg(
        "error.changes_unavailable.busy.message",
        "The server is busy building file-by-file views right now.",
    ),
    msg(
        "error.changes_unavailable.busy.hint",
        "Try again in a moment.",
    ),
    msg(
        "error.changes_unavailable.timed_out.message",
        "Building the file-by-file view took too long and was stopped.",
    ),
    msg(
        "error.changes_unavailable.timed_out.hint",
        "Try again later, and if it keeps happening, download the revision's files and read them on your own computer.",
    ),
    msg(
        "error.changes_unavailable.failed.message",
        "The file-by-file view could not be built.",
    ),
    msg(
        "error.changes_unavailable.failed.hint",
        "Try again later; nothing was changed, and the person who runs this server can see why in the server log.",
    ),
    msg(
        "error.forbidden_review.message",
        "You can read this repository, but only people who review or merge here can download what was proposed.",
    ),
    msg(
        "error.forbidden_review.hint",
        "Ask a maintainer to give you that access.",
    ),
    msg(
        "error.forbidden_close.message",
        "You can read this repository, but only the person who made this proposal, or a maintainer, can close it.",
    ),
    msg(
        "error.forbidden_close.hint",
        "Ask them to close it, or ask a maintainer for write access.",
    ),
    msg("nav.proposals", "Proposals"),
    msg("title.proposals", "Proposals · {repo} · {product}"),
    msg("title.proposal", "{title} · Proposals · {repo} · {product}"),
    msg("proposals.heading", "Proposals"),
    msg(
        "proposals.intro",
        "Work that people have put forward for review in this repository.",
    ),
    msg(
        "proposals.no_merge",
        "This server does not merge anything itself; a maintainer signs the work on their own computer.",
    ),
    msg("proposals.filter.label", "Which proposals to show"),
    msg("proposals.filter.all", "All"),
    msg("proposals.empty", "There are no proposals to show."),
    msg("proposals.col.proposal", "Proposal"),
    msg("proposals.col.by", "Proposed by"),
    msg("proposals.col.state", "State"),
    msg("proposals.col.updated", "Last changed"),
    msg("proposals.col.summary", "Summary"),
    msg("proposals.more", "Show more proposals"),
    msg("proposal.state.open", "Open"),
    msg("proposal.state.landed", "Landed"),
    msg("proposal.state.closed", "Closed"),
    msg(
        "proposal.what.open",
        "Held for review: not yet part of the project's history.",
    ),
    msg(
        "proposal.what.landed",
        "Landed: a maintainer has signed this work into the project's history.",
    ),
    msg(
        "proposal.what.closed",
        "Closed: it will not become part of the project's history.",
    ),
    plural_msg(
        "proposal.summary",
        "{count} patch in {revisions}",
        "{count} patches in {revisions}",
    ),
    plural_msg(
        "proposal.revisions_count",
        "{count} revision",
        "{count} revisions",
    ),
    msg("proposal.by", "Proposed by {who}"),
    msg("proposal.when", "Last changed {when}"),
    msg("proposal.closed_reason", "Reason: {reason}"),
    msg("proposal.details", "Details"),
    msg("proposal.description", "Description"),
    msg("proposal.no_description", "No description was given."),
    msg("changes.link", "See the changes in revision {seq}"),
    msg(
        "title.changes",
        "Changes in revision {seq} of proposal #{id} · {repo} · {product}",
    ),
    msg(
        "changes.heading",
        "Changes in revision {seq} of proposal #{id}",
    ),
    msg(
        "changes.statement.landed",
        "These changes have landed: they are part of the project's branch.",
    ),
    msg(
        "changes.statement.rebuilt",
        "These files are rebuilt from the patches in this revision. Nothing here is signed.",
    ),
    msg(
        "changes.statement.provisional",
        "No earlier check of this repository's history was available, so the files were rebuilt by replaying the history from the start. They match the patches; the history itself has not been checked.",
    ),
    msg(
        "changes.statement.base_differs",
        "This revision says it was built on {declared}, but its first patch continues from {real}. The changes below are compared with {real}.",
    ),
    msg(
        "changes.statement.base_differs_none",
        "This revision says it was built on {declared}, but its first patch starts the history, so there are no earlier files to compare with.",
    ),
    msg(
        "changes.statement.starts",
        "This revision starts the history, so there are no earlier files to compare with.",
    ),
    msg(
        "changes.statement.compared",
        "Compared with {before} (the point in history the first patch continues from).",
    ),
    msg("changes.ids.summary", "The full ids"),
    msg("changes.ids.before", "Compared with: {id}"),
    msg("changes.ids.after", "This revision ends at: {id}"),
    plural_msg(
        "changes.summary.files",
        "{count} file changed",
        "{count} files changed",
    ),
    plural_msg(
        "changes.summary.added",
        "{count} line added",
        "{count} lines added",
    ),
    plural_msg(
        "changes.summary.removed",
        "{count} line removed",
        "{count} lines removed",
    ),
    msg("changes.summary", "{files}, {added}, {removed}"),
    msg(
        "changes.summary.unshown",
        "{number} of them cannot be shown as text (see the Notes column).",
    ),
    msg("changes.none", "This revision changes no files."),
    msg("changes.table.caption", "Files changed in revision {seq}"),
    msg("changes.col.file", "File"),
    msg("changes.col.change", "Change"),
    msg("changes.col.lines", "Lines"),
    msg("changes.col.notes", "Notes"),
    msg("changes.status.added", "Added"),
    msg("changes.status.modified", "Changed"),
    msg("changes.status.deleted", "Deleted"),
    msg("changes.status.type_changed", "Type changed"),
    msg("changes.row.lines", "{added} added, {removed} removed"),
    msg("changes.row.lines_none", "No line counts"),
    msg(
        "changes.note.too_large",
        "This file is too large to show here.",
    ),
    msg(
        "changes.note.not_utf8",
        "This file is not UTF-8 text, so it cannot be shown as text.",
    ),
    msg(
        "changes.note.binary",
        "This is a binary file, so it cannot be shown as text.",
    ),
    msg(
        "changes.note.symlink",
        "This path changed between a file and a symbolic link, so it cannot be shown as text.",
    ),
    msg(
        "changes.note.directory",
        "This path is a folder, or became one, so there is no text to show.",
    ),
    msg(
        "changes.note.unreadable",
        "This entry is not an ordinary file, or is nested too deeply, so nothing is shown.",
    ),
    msg("changes.note.link", "A symbolic link: its target is shown."),
    msg("changes.earlier", "Earlier files"),
    msg("changes.more", "More files"),
    msg(
        "title.changes_file",
        "Changes to {path} in revision {seq} · {repo} · {product}",
    ),
    msg(
        "changes.file.escaped",
        "The name of this file contains unusual characters, which are shown as escape codes beginning with a backslash.",
    ),
    msg("changes.file.status", "Change: {status}"),
    msg("changes.file.caption", "Changes to {path}"),
    msg("changes.diff.col.old", "Old line"),
    msg("changes.diff.col.new", "New line"),
    msg("changes.diff.col.text", "Text"),
    msg("changes.hunk", "{before}, {after}"),
    msg("changes.hunk.before_one", "Line {from} before"),
    msg("changes.hunk.before_many", "Lines {from}–{to} before"),
    msg("changes.hunk.before_none", "No lines before"),
    msg("changes.hunk.after_one", "line {from} after"),
    msg("changes.hunk.after_many", "lines {from}–{to} after"),
    msg("changes.hunk.after_none", "no lines after"),
    msg("changes.row.added", "Added line"),
    msg("changes.row.removed", "Removed line"),
    msg("changes.row.same", "Unchanged line"),
    plural_msg(
        "changes.file.truncated",
        "{count} more line is not shown.",
        "{count} more lines are not shown.",
    ),
    msg(
        "changes.file.approximate",
        "This file changed so much that it is shown as all of the old lines removed and all of the new lines added.",
    ),
    msg(
        "changes.file.cut_lines",
        "Lines that were too long are cut, and each cut says how much was left out.",
    ),
    plural_msg(
        "changes.cut.chars",
        "…({count} more character not shown)",
        "…({count} more characters not shown)",
    ),
    plural_msg(
        "changes.cut.bytes",
        "…({count} more byte of the name not shown)",
        "…({count} more bytes of the name not shown)",
    ),
    msg("changes.file.empty", "This file has no lines."),
    msg("changes.link.added", "This is a symbolic link to {target}."),
    msg(
        "changes.link.deleted",
        "This was a symbolic link to {target}.",
    ),
    msg(
        "changes.link.modified",
        "This is a symbolic link to {target}. It used to point to {old}.",
    ),
    msg(
        "changes.file.download",
        "Download revision {seq} to read it",
    ),
    msg("changes.file.back", "Back to the list of files"),
    msg("changes.file.prev", "Previous changed file"),
    msg("changes.file.next", "Next changed file"),
    msg(
        "title.changes_unavailable",
        "{heading} · Revision {seq} of proposal #{id} · {repo} · {product}",
    ),
    msg(
        "changes.unavailable.partly_landed.heading",
        "These changes cannot be shown as one change",
    ),
    msg(
        "changes.unavailable.partly_landed.body",
        "Some of this revision's work has landed in the project's branch and some is still waiting here. Look at the project's history for what landed. The rest is still held for review.",
    ),
    msg(
        "changes.unavailable.claim_not_held.heading",
        "These changes cannot be shown here any more",
    ),
    msg(
        "changes.unavailable.claim_not_held.body",
        "The work of this revision is no longer held here as a proposal, for example because it arrived as signed history. Look at the repository's history instead.",
    ),
    msg(
        "changes.unavailable.not_one_change.heading",
        "This revision cannot be shown file by file",
    ),
    msg(
        "changes.unavailable.not_one_change.body",
        "The patches of this revision do not form one single sequence, so they cannot be shown file by file. Ask the person who proposed it to send them again as one sequence.",
    ),
    msg(
        "changes.unavailable.tree_too_large.heading",
        "This revision is too large to show",
    ),
    msg(
        "changes.unavailable.tree_too_large.body",
        "This revision has too many files, or files that are too large, to show file by file. Read it on your own computer instead.",
    ),
    msg("changes.unavailable.busy.heading", "The server is busy"),
    msg(
        "changes.unavailable.busy.body",
        "The server is busy showing other changes right now. Try again in a moment.",
    ),
    msg(
        "changes.unavailable.timed_out.heading",
        "Showing the changes took too long",
    ),
    msg(
        "changes.unavailable.timed_out.body",
        "Showing these changes took too long and was stopped. It is worth trying again in a moment; if it keeps happening, read the revision on your own computer instead.",
    ),
    msg(
        "changes.unavailable.failed.heading",
        "The changes could not be shown",
    ),
    msg(
        "changes.unavailable.failed.body",
        "The changes of this revision could not be shown, and nothing was changed. Try again in a moment, and if it keeps happening, tell the person who runs this server.",
    ),
    msg("proposal.revisions.heading", "Revisions"),
    msg("proposal.revisions.col.revision", "Revision"),
    msg("proposal.revisions.col.by", "Sent by"),
    msg("proposal.revisions.col.sent", "Sent"),
    msg("proposal.revisions.col.added", "Patches added"),
    msg("proposal.revisions.col.built_on", "Built on"),
    msg("proposal.revisions.col.declared", "Patch list"),
    msg("proposal.revisions.col.files", "Files"),
    msg("proposal.revision.declared", "Listed by the sender"),
    msg(
        "proposal.revision.undeclared",
        "Not listed by the sender, so the patches may be incomplete",
    ),
    msg("proposal.revision.no_base", "No base was given"),
    msg(
        "proposal.revision.claims",
        "Claims, as the server found them",
    ),
    msg("proposal.revision.keys", "Keys that signed the patches"),
    msg("proposal.revision.download", "Download revision {seq}"),
    msg("proposal.revision.removed", "Removed"),
    msg("proposal.patches.heading", "Patches"),
    plural_msg(
        "proposal.patches.pending",
        "{count} patch is still held by this server and not signed in yet.",
        "{count} patches are still held by this server and not signed in yet.",
    ),
    msg(
        "proposal.patches.truncated",
        "Showing the first {limit} patches.",
    ),
    msg("proposal.patches.col.patch", "Patch"),
    msg("proposal.patches.col.status", "Status"),
    msg("proposal.patch.unknown", "Cannot tell"),
    msg(
        "proposal.patch.unknown_explain",
        "This server cannot tell whether this patch has been signed in (the history is longer than it reads).",
    ),
    msg("proposal.patch.not_listed", "Not listed here"),
    msg(
        "proposal.patch.not_listed_explain",
        "This patch is not one of the unsigned patches this server holds, and it is not in the project's history, so nothing is said about it.",
    ),
    msg(
        "proposal.retention.kept",
        "The files of this proposal are kept until {date}.",
    ),
    msg(
        "proposal.retention.partly",
        "Some of the files of this proposal are kept until {date}; others have been removed.",
    ),
    msg(
        "proposal.retention.removed",
        "The files of this proposal were kept until {date} and have since been removed.",
    ),
    msg("proposal.close.heading", "Close this proposal"),
    msg("proposal.close.reason", "Why is it being closed?"),
    msg("proposal.close.button", "Close proposal"),
    msg(
        "proposal.close.consequence",
        "Closing keeps the record and the files; nobody can reopen it.",
    ),
    msg("proposal.download", "Download the files of revision {seq}"),
    plural_msg(
        "repo.open_proposals",
        "{count} open proposal",
        "{count} open proposals",
    ),
    msg("proposal.back", "Back to the proposal"),
    msg(
        "proposal.close.too_long",
        "The reason is longer than 1,000 characters. Shorten it and try again.",
    ),
    msg("proposal.closed_line", "Reason: {reason}"),
    msg(
        "proposal.sighting",
        "Also found in history received here (not verified here): {ref}",
    ),
    msg(
        "proposal.sighting_explain",
        "A history received here can be replaced, so this does not show that the work has landed.",
    ),
    msg(
        "error.comments_closed.message",
        "Comments on this proposal closed on {date}, when the time for talking about it after it was finished ran out.",
    ),
    msg(
        "error.comments_closed.hint",
        "Start a new proposal if there is more to say about the work.",
    ),
    msg(
        "error.decisions_closed.message",
        "This proposal has landed or been closed, so it takes no more review decisions.",
    ),
    msg(
        "error.decisions_closed.hint",
        "A decision can be recorded only while a proposal is open; comments are still welcome for a while.",
    ),
    msg(
        "error.revision_not_current.message",
        "A decision is about the newest revision, and the newest is revision {current}.",
    ),
    msg(
        "error.revision_not_current.hint",
        "Leave the revision out to decide on the newest one; an earlier revision is history.",
    ),
    msg(
        "error.self_approval.message",
        "You cannot approve work that you sent yourself.",
    ),
    msg(
        "error.self_approval.hint",
        "Ask someone else to review it; you can still ask for changes or leave a comment.",
    ),
    msg(
        "error.comment_state.message",
        "That comment is already in the state you asked for.",
    ),
    msg(
        "error.comment_state.hint",
        "Read the proposal again to see the comment as it is now.",
    ),
    msg(
        "error.forbidden_comment.message",
        "You can read this repository, but you need to be signed in to comment on it.",
    ),
    msg(
        "error.forbidden_comment.hint",
        "Sign in, or send the request with an access token.",
    ),
    msg(
        "error.forbidden_decision.message",
        "You can read this repository, but only people who review here can record a decision.",
    ),
    msg(
        "error.forbidden_decision.hint",
        "Ask a maintainer to give you that access.",
    ),
    msg(
        "error.forbidden_hide.message",
        "You can read this repository, but only people who administer it can hide or show a comment.",
    ),
    msg(
        "error.forbidden_hide.hint",
        "Ask an administrator of the repository.",
    ),
    msg(
        "error.rate_comments.message",
        "You have commented on this proposal many times in the last hour.",
    ),
    msg(
        "error.rate_comments.hint",
        "Wait a little and try again; the Retry-After header says how long.",
    ),
    msg(
        "error.rate_decisions.message",
        "You have recorded many decisions on this proposal in the last hour.",
    ),
    msg(
        "error.rate_decisions.hint",
        "Wait a little and try again; the Retry-After header says how long.",
    ),
    msg(
        "error.invalid_request.comment_hint",
        "Fix the field named in the reason and send the comment again, as the API document lists the fields.",
    ),
    msg(
        "error.invalid_request.decision_hint",
        "Fix the field named in the reason and send the decision again, as the API document lists the fields.",
    ),
    msg(
        "error.invalid_request.hide_hint",
        "Give a reason of a sentence or two, up to 500 characters, and send the request again.",
    ),
    msg("review.line.awaiting", "Awaiting review"),
    plural_msg(
        "review.line.approved",
        "Approved by {count} person",
        "Approved by {count} people",
    ),
    plural_msg(
        "review.line.changes",
        "Changes requested by {count} person",
        "Changes requested by {count} people",
    ),
    msg(
        "review.means.awaiting",
        "No reviewer has given a decision on revision {revision} yet. Reviewing does not merge anything.",
    ),
    msg(
        "review.means.approved",
        "Approved here means reviewers said they are happy with revision {revision}. It does not merge anything.",
    ),
    msg(
        "review.means.changes",
        "A reviewer asked for changes to revision {revision}. That is their opinion; it does not merge or block anything.",
    ),
    msg(
        "review.earlier_note",
        "Approved on an earlier revision; revision {revision} has not been reviewed.",
    ),
    msg("review.word.approved", "Approved"),
    msg("review.word.changes", "Changes requested"),
    msg("review.heading", "Review"),
    msg(
        "review.decisions.heading",
        "Decisions on revision {revision}",
    ),
    msg(
        "review.decisions.none",
        "Nobody has decided on this revision yet.",
    ),
    msg(
        "review.decision.approve",
        "{who} approved revision {revision}",
    ),
    msg(
        "review.decision.request_changes",
        "{who} asked for changes to revision {revision}",
    ),
    msg("review.decision.note", "Note: {note}"),
    msg("review.earlier.heading", "Decisions on earlier revisions"),
    msg(
        "review.earlier.explain",
        "These were given for revisions that have since been replaced. They are history and count for nothing now.",
    ),
    msg("comments.heading", "Comments"),
    msg("comments.none", "There are no comments yet."),
    msg("comments.more", "Show more comments"),
    plural_msg("comments.count", "{count} comment", "{count} comments"),
    msg(
        "comment.meta",
        "{who} · {when} · written on revision {revision}",
    ),
    msg("comment.anchor.patch", "On patch {patch}"),
    msg("comment.anchor.path", "On {path}"),
    msg("comment.anchor.lines", "On {path}, lines {from}–{to}"),
    msg("comment.anchor.line", "On {path}, line {line}"),
    msg("comment.hidden", "Hidden by a maintainer: {reason}"),
    msg(
        "comment.hidden_admin",
        "Hidden by {who} on {when}: {reason}. You can read it because you administer this repository.",
    ),
    msg("comment.reply.label", "Your reply"),
    msg("comment.reply.button", "Reply"),
    msg("comment.form.heading", "Add a comment"),
    msg("comment.form.body", "Your comment (Markdown is allowed)"),
    msg(
        "comment.form.patch",
        "About a patch (optional): the first characters of its id",
    ),
    msg("comment.form.path", "About a file (optional): its path"),
    msg("comment.form.from", "From line (optional)"),
    msg("comment.form.to", "To line (optional)"),
    msg("comment.form.button", "Comment"),
    msg(
        "comment.form.consequence",
        "Everyone who can read this repository will see your comment. You cannot edit or delete it afterwards; a maintainer can hide it.",
    ),
    msg("comment.refused.heading", "Your comment was not added"),
    msg("comment.refusal.body_empty", "A comment needs some text."),
    msg(
        "comment.refusal.body_too_long",
        "A comment can hold up to 16 KiB of text.",
    ),
    msg(
        "comment.refusal.patch",
        "No patch of this proposal starts with those characters, or more than one does.",
    ),
    msg(
        "comment.refusal.path",
        "A path is 1 to 1,024 characters, with no control characters.",
    ),
    msg(
        "comment.refusal.lines_need_a_path",
        "Lines need a file path to belong to.",
    ),
    msg(
        "comment.refusal.lines_incomplete",
        "Give the first line as well as the last.",
    ),
    msg("comment.refusal.line_zero", "Line numbers start at 1."),
    msg(
        "comment.refusal.line_order",
        "The first line must not come after the last.",
    ),
    msg(
        "comment.refusal.parent",
        "That reply cannot be added there: a thread is one level deep.",
    ),
    msg(
        "decision.form.heading",
        "Your decision on revision {revision}",
    ),
    msg("decision.form.approve", "Approve"),
    msg("decision.form.request_changes", "Request changes"),
    msg("decision.form.note", "Note (optional)"),
    msg("decision.form.button", "Record decision"),
    msg(
        "decision.form.consequence",
        "This is recorded on revision {revision} only, and everyone who can read this repository will see it. You can change it while the proposal is open. It does not carry over to a later revision, and it does not merge anything.",
    ),
    msg(
        "decision.form.self",
        "You sent part of this proposal, so you cannot approve it. You can still ask for changes.",
    ),
    msg("decision.refused.heading", "Your decision was not recorded"),
    msg(
        "decision.refusal.note_too_long",
        "A note can hold up to 2 KiB of text.",
    ),
    msg("hide.form.reason", "Reason for hiding"),
    msg("hide.form.button", "Hide comment"),
    msg(
        "hide.form.consequence",
        "The comment stays on record. Only people who administer this repository will see its text; everyone else sees your reason. You can show it again.",
    ),
    msg("unhide.form.button", "Show comment again"),
    msg(
        "unhide.form.consequence",
        "Everyone who can read this repository will see the text again.",
    ),
    msg("hide.refused.heading", "The comment was not changed"),
    msg(
        "hide.refusal.reason",
        "Hiding needs a reason of up to 500 characters.",
    ),
    msg("proposals.col.review", "Review"),
    // repository creation (RFC 004 part 7)
    msg(
        "error.repository_quota.message",
        "{owner} already has {used} repositories, the most this server allows ({limit}).",
    ),
    msg(
        "error.repository_quota.hint",
        "Ask the person who runs this server to raise the limit.",
    ),
    msg(
        "error.name_taken.message",
        "There is already a repository with that name here.",
    ),
    msg(
        "error.name_taken.hint",
        "Choose another name and send the request again.",
    ),
    msg(
        "error.stage_limit.message",
        "You already have {limit} archives waiting to be confirmed.",
    ),
    msg(
        "error.stage_limit.hint",
        "Confirm one, or wait: an archive that is not confirmed is removed after a day.",
    ),
    msg(
        "error.stage_budget.message",
        "This server is already holding as many archives as it is allowed to.",
    ),
    msg(
        "error.stage_budget.hint",
        "Try again in a little while, and if it keeps happening, tell the person who runs this server.",
    ),
    msg(
        "error.archive_refused.message",
        "The archive was not accepted.",
    ),
    msg(
        "error.archive_refused.hint",
        "prikk's own words are in the detail field; ask the maintainer for a new archive (prikk archive export) and send that.",
    ),
    msg(
        "error.archive_keys.message",
        "The archive lists maintainer keys this server cannot read.",
    ),
    msg(
        "error.archive_keys.hint",
        "Ask the maintainer for a new archive made with a current prikk.",
    ),
    msg(
        "error.stage_expired.message",
        "That archive was kept for a day, and the day is over.",
    ),
    msg("error.stage_expired.hint", "Send the archive again."),
    msg(
        "error.stage_in_use.message",
        "That archive is being used to create a repository right now.",
    ),
    msg(
        "error.stage_in_use.hint",
        "Wait for that to finish, then look at the result.",
    ),
    msg(
        "error.adopt_mismatch.message",
        "The fingerprint you typed for key {key} is not the one the archive carries.",
    ),
    msg(
        "error.adopt_mismatch.hint",
        "Nothing was created, so compare it again with what the maintainer told you.",
    ),
    msg(
        "error.adopt_malformed.message",
        "What you typed for key {key} is not a fingerprint.",
    ),
    msg(
        "error.adopt_malformed.hint",
        "A fingerprint is 64 letters and digits from a to f and 0 to 9, spaces are fine, and nothing was created.",
    ),
    msg(
        "error.adopt_unaddressed.message",
        "You have not said what to do with {keys}.",
    ),
    msg(
        "error.adopt_unaddressed.hint",
        "Nothing was created, so type the fingerprint of each key you trust and choose not to trust the others.",
    ),
    msg(
        "error.adopt_other.message",
        "Your answer does not match the keys in this archive.",
    ),
    msg(
        "error.adopt_other.hint",
        "Nothing was created, so name each key in the archive once, either with its fingerprint or as a key to leave out.",
    ),
    msg(
        "error.creation_verify.message",
        "The repository this archive makes does not pass prikk's checks, so it was not created.",
    ),
    msg(
        "error.creation_verify.hint",
        "Nothing was kept, the conditions field says what failed, and the maintainer can make a new archive.",
    ),
    msg(
        "error.forbidden_create.message",
        "You cannot create a repository there.",
    ),
    msg(
        "error.forbidden_create.hint",
        "Use your own username, or the name of an organization you belong to.",
    ),
    msg(
        "error.forbidden_create_signin.message",
        "Creating a repository needs an account.",
    ),
    msg(
        "error.forbidden_create_signin.hint",
        "Send the request with the token of the account that will own the repository.",
    ),
    msg(
        "error.invalid_request.name_hint",
        "The field and reason in this response say which value was refused, so fix it and send the request again as the API document lists the fields.",
    ),
    msg(
        "error.import_off.message",
        "This server is not set up to create repositories from an archive.",
    ),
    msg(
        "error.import_off.hint",
        "Ask the person who runs this server to configure the artifact directory.",
    ),
    msg(
        "error.rate_creations.message",
        "You have started too many new repositories in the last hour.",
    ),
    msg(
        "error.rate_creations.hint",
        "Retry after the number of seconds in the Retry-After header.",
    ),
    msg(
        "error.create_timed_out.message",
        "Creating the repository took longer than this server allows, so nothing was kept.",
    ),
    msg(
        "error.create_timed_out.hint",
        "Try again, and if it keeps happening the archive is too large for this server, so tell the person who runs it.",
    ),
    msg(
        "error.create_too_big.message",
        "The archive needs more memory than this server allows for one.",
    ),
    msg(
        "error.create_too_big.hint",
        "Nothing was kept, so ask the person who runs this server whether the limit can be raised.",
    ),
    msg(
        "error.import_too_large.message",
        "That archive is larger than this server accepts.",
    ),
    msg(
        "error.import_too_large.hint",
        "Ask the maintainer for a smaller archive, or ask the person who runs this server to raise the limit.",
    ),
    msg(
        "error.delivery_too_large.message",
        "That archive is larger than this server accepts.",
    ),
    msg(
        "error.delivery_too_large.hint",
        "Deliver a repository of at most {limit} MiB, or ask the person who runs this server to raise PLANETER_IMPORT_MAX_MB.",
    ),
    msg(
        "error.import_length.message",
        "The request did not say how long it is.",
    ),
    msg(
        "error.import_length.hint",
        "Send the archive with a Content-Length header.",
    ),
    msg(
        "error.invalid_request.import_framing_hint",
        "Start the body with PLANETER-IMPORT-1, then the metadata length, the metadata and the archive, as the API document describes.",
    ),
    msg("title.new", "New repository · {product}"),
    msg("new.heading", "New repository"),
    msg(
        "new.intro",
        "Choose how to start. Nothing is created until you press the button of the choice you made.",
    ),
    msg("new.owner", "Owner"),
    msg(
        "new.owner_hint",
        "Your own username, or the name of an organization you belong to.",
    ),
    msg("new.name", "Repository name"),
    msg(
        "new.name_hint",
        "Lowercase letters, digits, dots, hyphens and underscores, up to 64 characters.",
    ),
    msg("new.visibility", "Who can read it"),
    msg("new.visibility.public", "Anyone, signed in or not"),
    msg("new.visibility.internal", "Anyone who is signed in"),
    msg("new.visibility.private", "Only people you give access to"),
    msg("new.proposals", "Who can send proposals"),
    msg("new.proposals.members", "People you give write access to"),
    msg("new.proposals.any", "Any signed-in person who can read it"),
    msg(
        "new.proposals.any_explain",
        "Choose the second one for a public project that takes contributions from people you do not know. Their work is held for review and never changes a branch by itself.",
    ),
    msg("new.empty.heading", "Empty repository"),
    msg("new.empty.explain", "Start with no history."),
    msg("new.empty.button", "Create empty repository"),
    msg(
        "new.empty.consequence",
        "This creates the repository now. You will be its administrator, and the people you chose above can read it.",
    ),
    msg(
        "new.import.heading",
        "From an archive a maintainer gave you",
    ),
    msg(
        "new.import.explain",
        "A maintainer can export a whole repository as one archive file (prikk archive export). Upload it here to start with all of its history. You will see what it contains before anything is created.",
    ),
    msg("new.import.file", "Archive file"),
    msg(
        "new.import.max",
        "The largest archive this server accepts is {size}.",
    ),
    msg("new.import.button", "Upload and check the archive"),
    msg(
        "new.import.consequence",
        "The archive is checked and kept for one day. No repository is created yet, and nothing in it is trusted.",
    ),
    msg(
        "new.import.off",
        "This server is not set up to create a repository from an archive.",
    ),
    msg("new.refused.heading", "The repository was not created"),
    msg("new.error.owner", "That owner is not a valid name."),
    msg("new.error.name.empty", "Give the repository a name."),
    msg(
        "new.error.name.too_long",
        "The name can be up to 64 characters.",
    ),
    msg(
        "new.error.name.uppercase",
        "Use lowercase letters only, so that two names never differ only by case.",
    ),
    msg(
        "new.error.name.bad_character",
        "The name can have lowercase letters, digits, dots, hyphens and underscores only.",
    ),
    msg(
        "new.error.name.bad_start",
        "The name must start with a letter or a digit.",
    ),
    msg(
        "new.error.name.dotted",
        "The name cannot contain two dots in a row, or end with a dot or with .git.",
    ),
    msg(
        "new.error.name.reserved",
        "This server uses that name for itself. Choose another.",
    ),
    msg(
        "new.error.visibility",
        "Choose who can read the repository.",
    ),
    msg("new.error.proposals", "Choose who can send proposals."),
    msg("new.error.file", "Choose the archive file to upload."),
    msg(
        "new.error.upload",
        "The upload could not be read as a form with a file. Nothing was kept.",
    ),
    msg("title.stage", "Check the archive · {product}"),
    msg("stage.heading", "Archive for {repo}"),
    msg(
        "stage.intro",
        "prikk found nothing wrong inside the archive. That does not make it trustworthy. Nothing has been created yet.",
    ),
    msg("stage.size", "Size: {size}"),
    msg("stage.digest", "SHA-256: {digest}"),
    msg("stage.expires", "Kept until {when}, then removed."),
    plural_msg(
        "stage.objects",
        "It holds {count} item in all.",
        "It holds {count} items in all.",
    ),
    msg("stage.refs.heading", "Branches in the archive"),
    msg(
        "stage.ref.published",
        "{ref}: becomes a branch of the new repository if you trust the key that signed it",
    ),
    msg(
        "stage.ref.kept",
        "{ref}: would be kept as a received copy, not as a branch ({reason})",
    ),
    msg(
        "stage.ref.received",
        "{ref}: a copy the maintainer received from somewhere else; it is always kept as a received copy",
    ),
    plural_msg(
        "stage.ref.more",
        "and {count} more branch",
        "and {count} more branches",
    ),
    // An archive that holds a tag (prikk 0.69.0 takes it again): the heading, a tag's two lines and the "more" line say so; an archive with no tag keeps the four messages above.
    msg(
        "stage.refs.heading_with_tags",
        "Branches and tags in the archive",
    ),
    msg(
        "stage.tag.published",
        "{ref}: becomes a tag of the new repository if you trust the key that signed it",
    ),
    msg(
        "stage.tag.kept",
        "{ref}: would be kept as a received copy, not as a tag ({reason})",
    ),
    plural_msg(
        "stage.ref.more_mixed",
        "and {count} more branch or tag",
        "and {count} more branches or tags",
    ),
    msg(
        "stage.verifies.yes",
        "If you trust every key below, the new repository passes all of prikk's checks.",
    ),
    msg(
        "stage.verifies.no",
        "Even if you trust every key below, the new repository would fail prikk's checks ({problems}). You can still create it without trusting any key.",
    ),
    msg(
        "stage.verifies.received",
        "prikk reports this as received history, listed below, and not as a failed check.",
    ),
    msg("stage.keys.heading", "Maintainer keys in the archive"),
    msg(
        "stage.keys.explain",
        "The archive lists these as its maintainers' keys. Anyone can write anything into an archive, so its own list proves nothing. Ask the maintainer, by some way other than this archive, for the fingerprint of their key, and type it below. Only the keys you type are trusted.",
    ),
    msg(
        "stage.keys.none",
        "The archive lists no maintainer keys, so there is nothing to trust. The repository will be created without trusting anything.",
    ),
    msg("stage.key.id", "Key {key}"),
    msg("stage.key.fingerprint", "Fingerprint to compare:"),
    msg("stage.key.input", "Type the fingerprint to trust this key"),
    msg("stage.key.skip", "Do not trust this key"),
    msg(
        "stage.confirm.button",
        "Create the repository and trust the keys I typed",
    ),
    msg(
        "stage.confirm.consequence",
        "This creates {repo}, imports the archive and trusts exactly the keys whose fingerprints you typed. If anything goes wrong, nothing is kept.",
    ),
    msg(
        "stage.none.button",
        "Create the repository without trusting any key",
    ),
    msg(
        "stage.none.consequence",
        "This creates {repo} and keeps everything as received copies. Nothing is verified or trusted until a key is trusted, and this version cannot trust a key later.",
    ),
    msg("stage.back", "Start over"),
    msg("stage.refused.heading", "The repository was not created"),
    msg("title.created", "{repo} created · {product}"),
    msg("created.heading", "Repository {repo} created"),
    msg(
        "created.branch.published",
        "{ref}: a branch of the repository",
    ),
    msg("created.tag.published", "{ref}: a tag of the repository"),
    msg(
        "created.branch.kept",
        "{ref}: kept as a received copy named {landed} ({reason})",
    ),
    msg(
        "created.branch.kept_plain",
        "{ref}: kept as a received copy named {landed}",
    ),
    msg(
        "created.verified",
        "The repository passed all of prikk's checks.",
    ),
    msg(
        "created.unverified",
        "The repository does not pass all of prikk's checks, because some branches are signed by keys you did not trust. Nothing is verified or trusted until a key is trusted, and this version cannot trust a key later.",
    ),
    msg("created.trusted", "Trusted keys: {keys}."),
    msg("created.none_trusted", "No key was trusted."),
    msg("created.open", "Open {repo}"),
    msg("created.next", "Next: open the repository to look at it."),
    // repository creation (RFC 004 part 7)
    msg("new.signin", "Sign in to create a repository."),
    msg("new.nav", "New repository"),
    msg("stage.prikk", "prikk's own words: {detail}"),
    msg(
        "stage.error.both",
        "You typed a fingerprint for key {key} and also chose not to trust it. Do one or the other.",
    ),
    msg("stage.error.verify", "The failed checks: {conditions}."),
    msg(
        "stage.gone",
        "That archive is not here any more. It may have been used already, or its day may be over.",
    ),
    msg("stage.gone.link", "Create a repository"),
    // ---- what no route handles, and a request that is too large (japanese-final-handoff T2)
    msg(
        "error.payload_too_large.request_message",
        "That request is larger than this server accepts.",
    ),
    msg(
        "error.payload_too_large.request_hint",
        "Send a smaller request, or ask the person who runs this server.",
    ),
    msg(
        "page.method_not_allowed.title",
        "That action is not available here · {product}",
    ),
    msg(
        "page.method_not_allowed.heading",
        "That action is not available here",
    ),
    msg(
        "page.method_not_allowed.body",
        "This address does not take that kind of request, so nothing was done. Go back and use the links and buttons of the page.",
    ),
    msg(
        "page.payload_too_large.title",
        "The request was too large · {product}",
    ),
    msg(
        "page.payload_too_large.heading",
        "The request was too large",
    ),
    msg(
        "page.payload_too_large.body",
        "What you sent is larger than this server accepts in one request, so nothing was done. Send less, or ask the person who runs this server.",
    ),
    msg(
        "error.delivery_busy.message",
        "Another delivery to this repository is already in progress, or the repository is busy with another write.",
    ),
    msg(
        "error.delivery_busy.hint",
        "Wait a moment, then try again; if a delivery of yours is waiting to be confirmed, confirm it or cancel it first.",
    ),
    msg(
        "error.delivery_not_confirmable.message",
        "This delivery cannot be confirmed now.",
    ),
    msg(
        "error.delivery_not_confirmable.hint",
        "Look at the delivery to see where it stands, because only a delivery that was checked and accepted can be confirmed, and only once.",
    ),
    msg(
        "error.forbidden_deliver.message",
        "You may read this repository, but you may not deliver to it.",
    ),
    msg(
        "error.forbidden_deliver.hint",
        "Only a maintainer of the repository can deliver, so ask one, or use a token that is allowed to deliver.",
    ),
    msg(
        "delivery.state.staged.message",
        "Your archive is being checked.",
    ),
    msg(
        "delivery.state.staged.hint",
        "Wait a moment, then look at this delivery again.",
    ),
    msg(
        "delivery.accepted.message",
        "Delivering replaces this repository's branch {ref} with yours. It is accepted only if yours continues from the current one; nothing is signed by this server.",
    ),
    msg(
        "delivery.accepted.hint",
        "To carry it out, confirm it. To give it up, cancel it. A delivery that is not confirmed is removed after a day.",
    ),
    msg(
        "delivery.state.confirmed.message",
        "The delivery is being carried out.",
    ),
    msg(
        "delivery.state.confirmed.hint",
        "Wait a moment, then look at this delivery again. Do not send it again.",
    ),
    msg(
        "delivery.state.exchanged.message",
        "The new branch is in place. The open proposals are about to be put back on it.",
    ),
    msg(
        "delivery.state.exchanged.hint",
        "Wait a moment, then look at this delivery again.",
    ),
    msg(
        "delivery.state.reaccepting.message",
        "The open proposals are being put back on the new branch.",
    ),
    msg(
        "delivery.state.reaccepting.hint",
        "Wait a moment, then look at this delivery again.",
    ),
    msg(
        "delivery.state.done.message",
        "The delivery is done: this repository's branch is now yours.",
    ),
    msg(
        "delivery.state.done.hint",
        "Every proposal that was open stays open. A proposal whose work is in your branch will show as landed.",
    ),
    msg(
        "delivery.state.failed.message",
        "The delivery did not go through.",
    ),
    msg(
        "delivery.state.failed.hint",
        "Look at the reason, then deliver again.",
    ),
    msg(
        "delivery.state.abandoned.message",
        "This delivery was given up.",
    ),
    msg(
        "delivery.state.abandoned.hint",
        "Deliver again when you are ready.",
    ),
    msg(
        "delivery.state.expired.message",
        "This delivery waited for more than a day and was removed.",
    ),
    msg("delivery.state.expired.hint", "Deliver again."),
    msg(
        "delivery.needs_recovery.message",
        "The server stopped while this delivery was being carried out.",
    ),
    msg(
        "delivery.needs_recovery.hint",
        "It finishes by itself when the server checks the repository. If it does not, ask an administrator of the repository to run the repository's recovery.",
    ),
    msg(
        "delivery.reason.no_main.message",
        "Your archive has no branch named {ref}.",
    ),
    msg(
        "delivery.reason.no_main.hint",
        "Deliver the archive of a repository that has the project's branch.",
    ),
    msg(
        "delivery.reason.unadopted_key.message",
        "Some of your history is signed by a key this repository does not trust.",
    ),
    msg(
        "delivery.reason.unadopted_key.hint",
        "Only the keys listed here can deliver.",
    ),
    msg(
        "delivery.reason.not_a_successor.message",
        "Your archive does not continue this repository's branch {ref}.",
    ),
    msg(
        "delivery.reason.not_a_successor.hint",
        "Update your repository from this one, then deliver again.",
    ),
    msg(
        "delivery.reason.older_or_diverged.message",
        "Your branch does not continue from this repository's branch.",
    ),
    msg(
        "delivery.reason.older_or_diverged.hint",
        "Update your repository from the project's branch, then deliver again.",
    ),
    msg(
        "delivery.reason.unrelated.message",
        "Your archive has nothing in common with this repository's history.",
    ),
    msg(
        "delivery.reason.unrelated.hint",
        "Deliver from a repository that was made from this one. A different history cannot replace it.",
    ),
    msg(
        "delivery.reason.branch_missing.message",
        "This repository has a branch your delivery does not have ({ref}).",
    ),
    msg(
        "delivery.reason.branch_missing.hint",
        "A delivery may add branches but never remove one.",
    ),
    msg(
        "delivery.reason.nothing_to_deliver.message",
        "Your archive changes nothing in this repository.",
    ),
    msg(
        "delivery.reason.nothing_to_deliver.hint",
        "There is nothing new to deliver.",
    ),
    msg(
        "delivery.reason.damaged_archive.message",
        "The archive could not be read, or it does not check out.",
    ),
    msg(
        "delivery.reason.damaged_archive.hint",
        "Make the archive again with prikk, and send it again.",
    ),
    msg(
        "delivery.reason.unknown_format.message",
        "This repository is in a format this version of planeter does not deliver to.",
    ),
    msg(
        "delivery.reason.unknown_format.hint",
        "Nothing was changed. Tell the person who runs this server.",
    ),
    msg(
        "delivery.reason.format_differs.message",
        "The copy of this repository made for your delivery came out in a different format, so nothing was installed.",
    ),
    msg(
        "delivery.reason.format_differs.hint",
        "Nothing was changed. This is not a fault of your archive. Tell the person who runs this server.",
    ),
    msg(
        "delivery.reason.moved.message",
        "This repository changed while your delivery was waiting.",
    ),
    msg(
        "delivery.reason.moved.hint",
        "Update your repository from the project's branch, then deliver again.",
    ),
    msg(
        "delivery.reason.exchange_failed.message",
        "The delivery could not be put in place, and nothing was changed.",
    ),
    msg(
        "delivery.reason.exchange_failed.hint",
        "Tell the person who runs this server, then try again.",
    ),
    msg(
        "delivery.reason.verify_failed.message",
        "The branch was replaced, but the repository no longer passes its checks.",
    ),
    msg(
        "delivery.reason.verify_failed.hint",
        "The repository waits for an administrator of the repository. Do not deliver again until it has been looked at.",
    ),
    msg(
        "delivery.reason.publication_trust.message",
        "The branch was replaced, but one of its changes is signed by a key this repository does not trust.",
    ),
    msg(
        "delivery.reason.publication_trust.hint",
        "The repository waits for an administrator of the repository. Do not deliver again until it has been looked at.",
    ),
    msg(
        "delivery.reason.timed_out.message",
        "Checking your archive took longer than this server allows.",
    ),
    msg(
        "delivery.reason.timed_out.hint",
        "Try again later, or ask the person who runs this server.",
    ),
    msg(
        "delivery.reason.ceiling.message",
        "Your archive needs more memory to check than this server allows.",
    ),
    msg(
        "delivery.reason.ceiling.hint",
        "Tell the person who runs this server.",
    ),
    msg(
        "delivery.reason.unavailable.message",
        "Your archive could not be checked right now.",
    ),
    msg(
        "delivery.reason.unavailable.hint",
        "Try again in a little while.",
    ),
    msg(
        "delivery.reason.repository_gone.message",
        "This repository no longer exists.",
    ),
    msg(
        "delivery.reason.repository_gone.hint",
        "Nothing was changed.",
    ),
    msg(
        "repo.delivered_by",
        "Delivered by {name} on {date}: signed by a key this repository trusts and checked by prikk.",
    ),
    msg("repo.project_branch", "The project's branch is {ref}."),
    msg("repo.trusted_keys", "Keys this repository trusts"),
    msg("repo.keys.count", "({total})"),
    msg("repo.keys.none", "This repository trusts no keys."),
    msg(
        "repo.keys.unavailable",
        "The keys this repository trusts cannot be read now.",
    ),
    msg(
        "repo.keys.source.creation",
        "From the repository's creation.",
    ),
    msg(
        "repo.keys.source.creation_recorded",
        "From the repository's creation (recorded on {date}).",
    ),
    msg(
        "repo.keys.source.operator",
        "Added by this server's operator on {date}: {reason}",
    ),
    msg(
        "repo.keys.source.delivery",
        "Added by a delivery on {date}.",
    ),
    msg("repo.keys.source.not_recorded", "Source not recorded."),
    msg(
        "stage.key.slots",
        "This repository can trust at most {max} keys. Keys cannot be removed yet, so each key you add uses one for the repository's whole life. Adopting all {carried} leaves {left}; adopting fewer leaves more.",
    ),
    msg(
        "stage.key.slots_one",
        "This repository can trust at most {max} keys. Keys cannot be removed yet, so each key you add uses one for the repository's whole life. Adopting this key leaves {left}.",
    ),
    msg(
        "operator.help.purpose",
        "For the person who runs this server. It needs the server's data and cannot be run from the web. Stop the server first.",
    ),
    msg(
        "operator.help.usage",
        "usage: planeter operator key add OWNER/NAME --key-id ID --public-key HEX --reason TEXT [--lang en|ja]\n       planeter operator --help\n\nkey add        make one more public key a maintainer key of one repository, so that the repository accepts deliveries signed by it; it only ever adds a key\n--key-id       the key's id: ed25519- and 16 characters, 0-9 and a-f in lower case\n--public-key   the public key: 64 characters, 0-9 and a-f in lower case\n--reason       why the key is added, 1 to 200 characters; the repository's page shows it\n--lang         the language of these messages (default: the one LC_ALL, LC_MESSAGES or LANG names, else English)",
    ),
    msg(
        "operator.help.exit_codes",
        "exit codes: 0 done; 1 refused (the repository or the key); 2 the command line; 3 the server is running, or its lock cannot be taken; 4 prikk or the record failed after a change; 5 local files or the database",
    ),
    msg(
        "operator.error.usage",
        "This command line is not understood. Run planeter operator --help to see what it takes.",
    ),
    msg(
        "operator.error.repo_form",
        "The repository must be written OWNER/NAME. Check it and run the command again.",
    ),
    msg(
        "operator.error.reason_missing",
        "A reason is required: say why the key is added, in 1 to {max} characters.",
    ),
    msg(
        "operator.error.reason_long",
        "The reason is {length} characters long, and it can be at most {max}. Shorten it and run the command again.",
    ),
    msg(
        "operator.error.reason_control",
        "The reason has a character that cannot be shown, such as a line break. Write it as one line of plain text and run the command again.",
    ),
    msg(
        "operator.error.key_shape",
        "The public key must be 64 characters, each one 0-9 or a-f in lower case. Check it and run the command again.",
    ),
    msg(
        "operator.error.key_id_shape",
        "The key id must be ed25519- followed by 16 characters, each one 0-9 or a-f in lower case. Check it and run the command again.",
    ),
    msg(
        "operator.error.key_id_mismatch",
        "The key id {given} does not belong to this public key: prikk derives {derived} from it. Use that id, or check that the public key is the one you mean.",
    ),
    msg(
        "operator.error.running",
        "The server is running. Stop it, run this command again, then start it.",
    ),
    msg(
        "operator.error.lock",
        "The server's lock on its database cannot be taken: {why}. If no server is running, check the file it names.",
    ),
    msg(
        "operator.error.no_database",
        "There is no database at {path}. Set PLANETER_DB to the server's database and run the command again.",
    ),
    msg(
        "operator.error.database",
        "The database cannot be opened: {why}. Nothing was changed.",
    ),
    msg(
        "operator.error.unknown_repo",
        "There is no repository {repo}. Check the owner and the name.",
    ),
    msg(
        "operator.error.needs_recovery",
        "Start the server and let recovery finish first.",
    ),
    msg(
        "operator.error.already_trusted",
        "This key is already trusted.",
    ),
    msg(
        "operator.error.bound",
        "This repository already trusts the most keys planeter supports: {max}. Keys cannot be removed yet, so no more can be added.",
    ),
    msg(
        "operator.error.prikk",
        "prikk could not be run: {why}. Nothing was changed.",
    ),
    msg(
        "operator.error.add",
        "prikk did not add the key: {why}. Check the repository with prikk before you start the server.",
    ),
    msg(
        "operator.error.verify",
        "The key was added, but the repository no longer passes its checks, and a key cannot be taken out again. The repository is marked as needing recovery. Start the server and ask the repository's administrator to look at it.",
    ),
    msg(
        "operator.error.record",
        "The key is trusted but the record of it was not written. Run the same command again to record it.",
    ),
    msg(
        "operator.error.files",
        "A file or a directory the command needs cannot be read: {why}. Nothing was changed.",
    ),
    msg(
        "operator.done",
        "{fingerprint} is now trusted by {repo}. Added by this server's operator on {date}: {reason}",
    ),
    msg(
        "operator.done.recorded",
        "{fingerprint} was already trusted by {repo}; the record of it was missing and is written now. Added by this server's operator on {date}: {reason}",
    ),
    msg("operator.start", "Start the server."),
    msg(
        "operator.token.help.summary",
        "token …        make, list and revoke the access tokens of an account (create, list, revoke); these run beside a running server. Run planeter operator token --help for them.",
    ),
    msg(
        "operator.database.help.summary",
        "database upgrade [--yes]   bring the database up to date when it needs an upgrade that an older planeter cannot undo; without --yes it only says what it would do and changes nothing. Stop the server first.",
    ),
    msg(
        "operator.database.preview",
        "These upgrades are waiting for this database:\n{migrations}\nAn older planeter cannot undo this.\nThe database {path} is {size}; the upgrade needs {needed} of free room in {place}; {found} is free.\nNothing was changed. Take a copy of the database first, then run: planeter operator database upgrade --yes.",
    ),
    msg(
        "operator.database.migration_2",
        "stores the lower-case form of every organization and owner handle, and makes the account log append-only",
    ),
    msg(
        "operator.database.nothing_to_do",
        "The database is already up to date (schema version {version}). There is nothing to do.",
    ),
    msg(
        "operator.token.help.usage",
        "usage: planeter operator token create HANDLE --name TEXT --scope read-only|write|full [--expires-days N] [--repos OWNER/NAME[,OWNER/NAME…]] [--out FILE]\n       planeter operator token list HANDLE\n       planeter operator token revoke HANDLE ID\n       (each also takes [--lang en|ja])\n\ncreate         make a token for an account; it is shown once and only its hash is kept\n--name         what the token is for, 1 to 60 characters, so that its holder can tell their tokens apart\n--scope        read-only: look at repositories and clone them; write: also propose work, but not deliver a branch; full: everything the account can do, including delivering a branch\n--expires-days how many days the token lasts, 1 to 365 (default 90); there is no token without an end\n--repos        limit the token to these repositories, at most 20; without it the token reaches every repository the account can\n--out          write the token to this new file (mode 0600, never overwritten) instead of printing it; give the file to planeter-client --token-file\nlist           the account's tokens, newest first: id, name, scope, repositories, created, last used, expires; never a secret\nrevoke         refuse the token with this id from the next request",
    ),
    msg(
        "operator.token.help.output",
        "the token: by default it is printed on one line of standard output and nothing else goes there (so TOKEN=$(planeter operator token create …) works); what it is and when it ends go to standard error. With --out it is written to the file and not printed.",
    ),
    msg(
        "operator.token.error.usage",
        "This command line is not understood. Run planeter operator token --help to see what it takes.",
    ),
    msg(
        "operator.token.error.account_disabled",
        "{handle} is disabled, so it cannot be given a token. Enable it first.",
    ),
    msg(
        "operator.token.error.name_missing",
        "A name is required: --name TEXT, 1 to {max} characters, so that the token can be told from the others.",
    ),
    msg(
        "operator.token.error.name_long",
        "The name is {length} characters long, and it can be at most {max}. Shorten it and run the command again.",
    ),
    msg(
        "operator.token.error.name_unsafe",
        "The name has a character that cannot be shown, such as a line break. Write it as plain text and run the command again.",
    ),
    msg(
        "operator.token.error.scope_missing",
        "A scope is required: --scope read-only, write or full.",
    ),
    msg(
        "operator.token.error.scope_unknown",
        "The scope must be read-only, write or full.",
    ),
    msg(
        "operator.token.error.days",
        "--expires-days must be a whole number of days from 1 to {max}.",
    ),
    msg(
        "operator.token.error.repos_too_many",
        "A token can be limited to at most {max} repositories.",
    ),
    msg(
        "operator.token.error.repos_empty",
        "--repos needs one or more OWNER/NAME, separated by commas.",
    ),
    msg(
        "operator.token.error.too_many_tokens",
        "{handle} already has {max} tokens that have not expired. Revoke one first with planeter operator token revoke.",
    ),
    msg(
        "operator.token.error.out_exists",
        "{file} already exists, and a token file is never overwritten. Choose a file that does not exist. Nothing was stored.",
    ),
    msg(
        "operator.token.error.out_failed",
        "The token could not be written to {file}: {why}. Nothing was stored.",
    ),
    msg(
        "operator.token.error.no_token",
        "{handle} has no token {id}. Run planeter operator token list {handle} to see its tokens.",
    ),
    msg(
        "operator.token.done.created",
        "A token for {handle} ({name}) was created. Its id is {id}.",
    ),
    msg(
        "operator.token.done.once",
        "This is the only time the token is shown. Keep it somewhere private: it cannot be shown again.",
    ),
    msg("operator.token.done.expires", "It ends on {date}."),
    msg(
        "operator.token.scope.read_only",
        "It is read-only: it can look at repositories and clone them, and nothing else.",
    ),
    msg(
        "operator.token.scope.write",
        "It can read and propose work, but it cannot deliver a branch.",
    ),
    msg(
        "operator.token.scope.full",
        "This token can do everything the account can, including delivering a branch.",
    ),
    msg(
        "operator.token.repos.all",
        "It reaches every repository the account can reach.",
    ),
    msg(
        "operator.token.repos.only",
        "It reaches only these repositories: {repos}.",
    ),
    msg(
        "operator.token.done.out",
        "The token was written to {file} (mode 0600). Give that path to planeter-client --token-file.",
    ),
    msg(
        "operator.token.done.revoked",
        "Token {id} ({name}) of {handle} was revoked. It is refused from the next request.",
    ),
    msg(
        "operator.token.list.header",
        "ID | NAME | SCOPE | REPOSITORIES | CREATED | LAST USED | EXPIRES",
    ),
    msg("operator.token.list.none", "{handle} has no tokens."),
    msg("operator.token.list.never", "never"),
    msg("operator.token.list.all", "all"),
    msg("operator.token.list.read_only", "read-only"),
    msg("operator.token.list.write", "write"),
    msg("operator.token.list.full", "full"),
    msg(
        "operator.account.help.summary",
        "account …      manage accounts and what they may do (create, set-password, disable, enable, link-oidc, unlink-oidc, grant, revoke, list, show); these run beside a running server. Run planeter operator account --help for them.",
    ),
    msg(
        "operator.account.help.usage",
        "usage: planeter operator account create HANDLE --name TEXT [--password-prompt | --password-fd N]\n       planeter operator account set-password HANDLE [--password-fd N]\n       planeter operator account disable HANDLE --reason TEXT\n       planeter operator account enable HANDLE\n       planeter operator account link-oidc HANDLE --issuer URL --subject TEXT\n       planeter operator account unlink-oidc HANDLE --issuer URL --subject TEXT\n       planeter operator account grant OWNER/NAME HANDLE --role read|write|maintain|admin\n       planeter operator account revoke OWNER/NAME HANDLE [--allow-no-admin]\n       planeter operator account list [--check]\n       planeter operator account show HANDLE\n       (each also takes [--lang en|ja])\n\ncreate         make an account; its handle is 1 to 39 lowercase letters, digits, - _ and ., starting with a letter or digit, and is never changed\n--name         the name shown for the account, 1 to 100 characters\nset-password   set the account's password; it is signed out everywhere, its tokens are not touched\ndisable        stop the account at once: it cannot sign in, it is signed out everywhere and its tokens are refused; nothing is deleted; --reason says why, 1 to 200 characters\nenable         undo disable; its tokens work again until they expire, the sign-ins that ended do not return\nlink-oidc      link the account to one identity at the sign-in provider this server is set up for (PLANETER_OIDC_ISSUER); the identity is never moved from another account\ngrant          give the account exactly one role on a repository\nrevoke         take away the role the account has of its own on a repository; the last administrator stays unless --allow-no-admin is given\nlist           the accounts, sorted by handle; with --check, the handles that differ only by case instead\nshow           one account: its state, its roles and its last 50 events",
    ),
    msg(
        "operator.account.help.roles",
        "roles: read: look at the repository and clone it; write: also propose work; maintain: also ask for a delivery and review proposals; admin: also manage who has access",
    ),
    msg(
        "operator.account.help.password",
        "passwords: a password is typed at the terminal without echo, twice (--password-prompt, and always for set-password without --password-fd), or read as one line from an open file descriptor for scripts (--password-fd N: the script opens the file or the pipe on that number first); it is never an argument or an environment variable. If your terminal stops echoing, run stty sane.",
    ),
    msg(
        "operator.token.help.exit_codes",
        "exit codes: 0 done; 1 refused (nothing was changed); 2 the command line; 5 local files or the database (a database that stays busy for more than 5 seconds says so). These commands do not need the server stopped, so 3 is not used; each act is one step, so a change is never left half done and 4 is not used either",
    ),
    msg(
        "operator.account.help.exit_codes",
        "exit codes: 0 done; 1 refused (nothing was changed); 2 the command line, or no terminal for a password; 5 local files or the database (a database that stays busy for more than 5 seconds says so). These commands do not need the server stopped, so 3 is not used; each act is one step, so a change is never left half done and 4 is not used either",
    ),
    msg(
        "operator.account.error.usage",
        "This command line is not understood. Run planeter operator account --help to see what it takes.",
    ),
    msg(
        "operator.account.error.handle_shape",
        "The handle {handle} is not allowed. A handle is 1 to 39 characters: lowercase letters, digits, - _ and ., starting with a letter or digit, with no .. and no . at the end.",
    ),
    msg(
        "operator.account.error.handle_upper",
        "A handle is written in lowercase letters, and {handle} has capitals. Write it in lowercase and run the command again.",
    ),
    msg(
        "operator.account.error.handle_reserved",
        "{handle} is a word this server uses for its own pages. Choose another handle.",
    ),
    msg(
        "operator.account.error.handle_taken",
        "The handle {handle} is already in use (handles are compared without regard to case, and organizations and repository owners count). Choose another.",
    ),
    msg(
        "operator.account.error.name_missing",
        "A display name is required: --name TEXT, 1 to {max} characters.",
    ),
    msg(
        "operator.account.error.name_long",
        "The display name is {length} characters long, and it can be at most {max}. Shorten it and run the command again.",
    ),
    msg(
        "operator.account.error.name_unsafe",
        "The display name has a character that cannot be shown, such as a line break. Write it as plain text and run the command again.",
    ),
    msg(
        "operator.account.error.password_short",
        "The password is too short: use at least {min} characters. Nothing was changed.",
    ),
    msg(
        "operator.account.error.password_long",
        "The password is too long: use at most {max} characters. Nothing was changed.",
    ),
    msg(
        "operator.account.error.password_handle",
        "The password is the same as the handle. Choose another. Nothing was changed.",
    ),
    msg(
        "operator.account.error.password_common",
        "The password is one of the most common passwords. Choose another. Nothing was changed.",
    ),
    msg(
        "operator.account.error.password_differ",
        "The two entries are not the same. Nothing was changed; run the command again.",
    ),
    msg(
        "operator.account.error.password_no_terminal",
        "Standard input is not a terminal, so a password cannot be typed. Run the command in a terminal, or give the password on a file descriptor with --password-fd N.",
    ),
    msg(
        "operator.account.error.password_fd",
        "The file descriptor {fd} cannot be read as one line of password: {why}. Nothing was changed.",
    ),
    msg(
        "operator.account.error.password_echo",
        "The terminal's echo could not be turned off ({why}), so no password was asked for. Use --password-fd N, or run the command where stty works. Nothing was changed.",
    ),
    msg("operator.account.prompt.password", "Password:"),
    msg("operator.account.prompt.again", "Password again:"),
    msg(
        "operator.account.error.no_account",
        "There is no account {handle}. Check the handle.",
    ),
    msg(
        "operator.account.error.reason_missing",
        "A reason is required: say why the account is disabled, in 1 to {max} characters.",
    ),
    msg(
        "operator.account.error.already_disabled",
        "{handle} is already disabled. Nothing was changed.",
    ),
    msg(
        "operator.account.error.not_disabled",
        "{handle} is not disabled. Nothing was changed.",
    ),
    msg(
        "operator.account.error.no_provider",
        "No sign-in provider is set up on this server (PLANETER_OIDC_ISSUER is not set), so there is no identity to link. Set it as the server does and run the command again.",
    ),
    msg(
        "operator.account.error.other_issuer",
        "{issuer} is not the sign-in provider this server is set up for. Use the value of PLANETER_OIDC_ISSUER.",
    ),
    msg(
        "operator.account.error.identity_taken",
        "This identity is already linked to another account, and it is not moved. Unlink it there first.",
    ),
    msg(
        "operator.account.error.not_linked",
        "This identity is not linked to {handle}. Nothing was changed.",
    ),
    msg(
        "operator.account.error.already_linked",
        "This identity is already linked to {handle}. Nothing was changed.",
    ),
    msg(
        "operator.account.error.role",
        "The role must be read, write, maintain or admin.",
    ),
    msg(
        "operator.account.error.account_disabled",
        "{handle} is disabled, so it cannot be given a role. Enable it first.",
    ),
    msg(
        "operator.account.error.last_admin",
        "That would leave {repo} with no administrator. Make another account an administrator first, or add --allow-no-admin to leave it without one.",
    ),
    msg(
        "operator.account.error.no_grant",
        "{handle} has no role of its own on {repo}, so there is nothing to take away.",
    ),
    msg(
        "operator.account.error.already_role",
        "{handle} already has the role {role} on {repo}. Nothing was changed.",
    ),
    msg(
        "operator.account.error.busy",
        "The database stayed busy for more than {seconds} seconds (another process is writing). Nothing was changed. Run the command again.",
    ),
    msg(
        "operator.account.done.has_password",
        "{handle} ({name}) has a password.",
    ),
    msg(
        "operator.account.done.no_password",
        "{handle} ({name}) has no password: it can sign in only through a linked identity.",
    ),
    msg(
        "operator.account.done.sessions_ended",
        "It was signed out everywhere; its tokens are not touched.",
    ),
    msg(
        "operator.account.done.disabled",
        "It was signed out everywhere at once and its tokens are refused. Nothing of the account was deleted: its repositories, proposals and comments stay.",
    ),
    msg(
        "operator.account.done.enabled",
        "Its tokens work again until they expire. The sign-ins that ended do not return.",
    ),
    msg(
        "operator.account.done.linked",
        "{handle} can now sign in through that provider.",
    ),
    msg(
        "operator.account.done.unlinked",
        "{handle} can no longer sign in through that identity.",
    ),
    msg(
        "operator.account.done.granted",
        "{name} ({handle}) was given {role} on {repo}: {means}",
    ),
    msg(
        "operator.account.done.revoked",
        "{name} ({handle}) no longer has the role {role} of its own on {repo}.",
    ),
    msg(
        "operator.account.done.no_admin",
        "{repo} now has no administrator until you grant one.",
    ),
    msg(
        "operator.account.role.read",
        "look at the repository and clone it",
    ),
    msg("operator.account.role.write", "also propose work"),
    msg(
        "operator.account.role.maintain",
        "also ask for a delivery and review proposals",
    ),
    msg("operator.account.role.admin", "also manage who has access"),
    msg(
        "operator.account.warn.sole_admin",
        "These repositories will have no administrator until you grant one: {repos}",
    ),
    msg(
        "operator.account.warn.sole_admin_more",
        "These repositories will have no administrator until you grant one: {repos} and {more} more",
    ),
    msg(
        "operator.account.list.header",
        "HANDLE | NAME | STATE | PASSWORD | IDENTITY | CREATED",
    ),
    msg("operator.account.list.active", "active"),
    msg("operator.account.list.disabled", "disabled"),
    msg("operator.account.list.yes", "yes"),
    msg("operator.account.list.no", "no"),
    msg("operator.account.list.none", "There are no accounts."),
    msg("operator.account.list.more", "and {more} more of {total}"),
    msg(
        "operator.account.check.none",
        "No handles differ only by case.",
    ),
    msg(
        "operator.account.check.explain",
        "These handles differ only by case. They keep working and were not renamed:",
    ),
    msg(
        "operator.account.check.explain_keys",
        "These handles are held by more than one account, organization or repository owner, and are the same when case is ignored. They keep working and were not renamed:",
    ),
    msg("operator.account.check.group", "{key}: {handles}"),
    msg(
        "operator.account.check.more",
        "and {more} more of {total} lines",
    ),
    msg("operator.account.show.handle", "Handle"),
    msg("operator.account.show.name", "Name"),
    msg("operator.account.show.state", "State"),
    msg(
        "operator.account.show.disabled",
        "disabled on {date}: {reason}",
    ),
    msg("operator.account.show.created", "Created"),
    msg("operator.account.show.password", "Password"),
    msg(
        "operator.account.show.password_changed",
        "yes, set on {date}",
    ),
    msg("operator.account.show.identities", "Identities linked"),
    msg("operator.account.show.roles", "Roles"),
    msg("operator.account.show.roles_none", "none of its own"),
    msg(
        "operator.account.show.roles_more",
        "and {more} more of {total}",
    ),
    msg("operator.account.show.owner", "owner"),
    msg("operator.account.show.events", "Last events"),
    msg("operator.account.show.events_none", "none yet"),
    msg("operator.account.show.event_line", "{date}  {sentence}"),
    msg("account.by.self", "you"),
    msg("account.by.operator", "this server's operator"),
    msg("account.by.provider", "the sign-in provider"),
    msg("account.event.created", "The account was created by {by}."),
    msg("account.event.password_set", "A password was set by {by}."),
    msg(
        "account.event.password_changed",
        "The password was changed by {by}.",
    ),
    plural_msg(
        "account.event.sign_ins_ended",
        "{count} sign-in ended.",
        "{count} sign-ins ended.",
    ),
    msg("account.event.then", "{first} {second}"),
    msg(
        "account.event.identity_linked",
        "An identity at {host} was linked to the account by {by}.",
    ),
    msg(
        "account.event.identity_unlinked",
        "An identity at {host} was unlinked from the account by {by}.",
    ),
    msg(
        "account.event.plain.identity_linked",
        "An identity was linked to the account by {by}.",
    ),
    msg(
        "account.event.plain.identity_unlinked",
        "An identity was unlinked from the account by {by}.",
    ),
    msg(
        "account.event.token_created",
        "Access token \"{name}\" ({scope}, {repositories}, until {date}) was created by {by}.",
    ),
    msg(
        "account.event.token_revoked",
        "Access token \"{name}\" was revoked by {by}.",
    ),
    msg(
        "account.event.plain.token_created",
        "An access token was created by {by}.",
    ),
    msg(
        "account.event.plain.token_revoked",
        "An access token was revoked by {by}.",
    ),
    plural_msg(
        "account.event.token_repositories",
        "{count} repository",
        "{count} repositories",
    ),
    msg(
        "account.event.token_repositories_all",
        "all repositories the account can reach",
    ),
    plural_msg(
        "account.event.session_ended",
        "{count} sign-in was ended by {by}.",
        "{count} sign-ins were ended by {by}.",
    ),
    msg(
        "account.event.role_granted",
        "The role \"{role}\" on {repository} was given by {by}.",
    ),
    msg(
        "account.event.role_revoked",
        "The role \"{role}\" on {repository} was taken away by {by}.",
    ),
    msg(
        "account.event.plain.role_granted",
        "A role on a repository was given by {by}.",
    ),
    msg(
        "account.event.plain.role_revoked",
        "A role on a repository was taken away by {by}.",
    ),
    msg("account.event.role.read", "read"),
    msg("account.event.role.write", "write"),
    msg("account.event.role.maintain", "maintain"),
    msg("account.event.role.admin", "admin"),
    msg(
        "account.event.disabled",
        "The account was disabled by {by}: {reason}",
    ),
    msg(
        "account.event.plain.disabled",
        "The account was disabled by {by}.",
    ),
    msg("account.event.enabled", "The account was enabled by {by}."),
    msg(
        "account.event.signed_in_new_method",
        "The account signed in by a method it had not used before.",
    ),
    msg(
        "provider.error.allow_private_value",
        "PLANETER_OIDC_ALLOW_PRIVATE_ISSUER must be on or off, and it is {value}. Set it to on, or remove it.",
    ),
    msg(
        "provider.error.allow_private_no_provider",
        "PLANETER_OIDC_ALLOW_PRIVATE_ISSUER=on needs a sign-in provider. Set PLANETER_OIDC_ISSUER, or remove this setting.",
    ),
    msg(
        "provider.error.issuer_host",
        "PLANETER_OIDC_ISSUER {issuer} has no host that can be allowed. Check the address.",
    ),
    msg(
        "provider.error.session_hours",
        "PLANETER_SESSION_HOURS must be a whole number of hours from {min} to {max}, and it is {value}. Set a number in that range, or remove it.",
    ),
    msg(
        "provider.line.allow_private",
        "The sign-in provider's host {host} is allowed to be on a private address (PLANETER_OIDC_ALLOW_PRIVATE_ISSUER=on). Every other outbound address is checked as before.",
    ),
    plural_msg(
        "provider.line.session_hours",
        "Sign-ins last {count} hour.",
        "Sign-ins last {count} hours.",
    ),
    plural_msg(
        "provider.line.old_sign_ins_ended",
        "{count} sign-in from before this version ended: a sign-in is now kept in a form that cannot be used from the file.",
        "{count} sign-ins from before this version ended: a sign-in is now kept in a form that cannot be used from the file.",
    ),
    msg(
        "provider.line.rewrite_begin",
        "Rewriting the database file once, to remove the old sign-in values from it: it is {size} now. This takes a while for a large file; do not stop the server.",
    ),
    msg(
        "provider.line.rewrite_end",
        "The database file was rewritten in {seconds} s: it was {before} and is {after}.",
    ),
    msg(
        "provider.line.rewrite_unfinished",
        "The database file was rewritten, but its write-ahead log (the -wal file) could not be emptied now, because another program is reading it. The next start finishes it.",
    ),
    msg(
        "provider.line.rewrite_no_room",
        "The first start of this version rewrites the database file once, and that needs {needed} of free room in {place}; {found} is free. Free some room and start again. Nothing was changed.",
    ),
    msg(
        "provider.line.schema_migrated",
        "The database was brought up to date, to schema version {to}, in {seconds} s.",
    ),
    msg(
        "provider.line.schema_too_new",
        "This database was made by planeter {program} (schema version {found}); this planeter knows schema version {known}. Use planeter {program} or a later one, or restore a backup taken before this database was used with it. Nothing was changed.",
    ),
    msg(
        "provider.line.schema_no_room",
        "Bringing the database up to date needs {needed} of free room in {place}; {found} is free. Free some room and try again. Nothing was changed.",
    ),
    msg(
        "provider.line.schema_busy",
        "Another program is bringing this database up to date. Try again in a moment. Nothing was changed.",
    ),
    msg(
        "provider.line.schema_needs_upgrade",
        "This database needs an upgrade that an older planeter cannot undo. Take a copy of it first, then run: planeter operator database upgrade --yes. Nothing was changed.",
    ),
    msg(
        "provider.error.local_passwords_value",
        "PLANETER_LOCAL_PASSWORDS must be on or off, and it is {value}. Set it to on or off, or remove it.",
    ),
    msg(
        "provider.error.local_passwords_no_provider",
        "PLANETER_LOCAL_PASSWORDS=off needs a sign-in provider, or nobody could sign in. Set PLANETER_OIDC_ISSUER, or remove this setting.",
    ),
    msg(
        "provider.line.local_passwords_off",
        "Password sign-in is off (PLANETER_LOCAL_PASSWORDS=off): people sign in through the sign-in provider only. Passwords already set are kept.",
    ),
    msg(
        "operator.account.note.passwords_off",
        "Password sign-in is off on this server (PLANETER_LOCAL_PASSWORDS=off): this password is kept, and cannot be used to sign in until it is turned on.",
    ),
    msg(
        "operator.account.check.reserved",
        "These handles are words of the server (it answers on a path of that name). They keep working and were not renamed: {handles}",
    ),
    msg("layout.account", "Your account"),
    msg("page.account_browser.title", "Not for a token · {product}"),
    msg("page.account_browser.heading", "Not for a token"),
    msg(
        "page.account_browser.body",
        "The pages of an account are for a person signed in with a browser, so a token cannot open them.",
    ),
    msg("account.title", "Your account · {product}"),
    msg("account.heading", "Your account"),
    msg("account.nav", "Your account pages"),
    msg("account.nav.overview", "Overview"),
    msg("account.handle", "Username"),
    msg("account.name", "Name"),
    msg("account.state", "State"),
    msg("account.password", "Password"),
    msg("account.provider", "Sign-in provider linked"),
    msg("account.nav.tokens", "Tokens"),
    msg("tokens.title", "Tokens · {product}"),
    msg("tokens.heading", "Tokens"),
    msg(
        "tokens.intro",
        "A token reaches everything you can reach, narrowed by its scope.",
    ),
    msg("tokens.list.heading", "Your tokens"),
    msg(
        "tokens.list.none",
        "You have no tokens that have not expired.",
    ),
    msg("tokens.col.name", "Name"),
    msg("tokens.col.scope", "Scope"),
    msg("tokens.col.created", "Created"),
    msg("tokens.col.used", "Last used"),
    msg("tokens.col.expires", "Expires"),
    msg("tokens.col.action", "Action"),
    msg("tokens.used", "in the hour from {time}"),
    msg("tokens.never", "never"),
    msg("tokens.revoke", "Revoke"),
    msg("tokens.revoke_named", "Revoke the token {name}"),
    msg("tokens.create.heading", "Make a token"),
    msg("tokens.name", "Name"),
    msg(
        "tokens.name.hint",
        "1 to {max} characters. You tell your tokens apart by it.",
    ),
    msg("tokens.scope", "Scope"),
    msg(
        "tokens.scope.full_deliver",
        "A maintainer's planeter-client deliver needs a token of this scope.",
    ),
    msg("tokens.days", "Days until it ends"),
    msg(
        "tokens.days.hint",
        "A whole number from {min} to {max}. A token always ends.",
    ),
    msg("tokens.create", "Make the token"),
    msg("tokens.error.heading", "The token was not made"),
    msg(
        "tokens.error.name_empty",
        "The name is empty. Type a name of 1 to {max} characters.",
    ),
    msg(
        "tokens.error.name_long",
        "The name is too long. Use at most {max} characters.",
    ),
    msg(
        "tokens.error.name_unsafe",
        "The name has a character that cannot be shown, such as a line break. Use plain characters.",
    ),
    msg(
        "token.error.name_taken",
        "A token with this name already exists. Choose another name.",
    ),
    msg(
        "tokens.error.scope",
        "Choose a scope: read-only, write or full.",
    ),
    msg(
        "tokens.error.days",
        "The days must be a whole number from {min} to {max}. Change the number.",
    ),
    msg(
        "tokens.error.too_many",
        "You already have {max} tokens that have not expired. Revoke one first.",
    ),
    plural_msg(
        "tokens.error.rate",
        "You have started making tokens {max} times in the last hour. Try again in {count} minute.",
        "You have started making tokens {max} times in the last hour. Try again in {count} minutes.",
    ),
    msg("tokens.made.heading", "Your new token"),
    msg("tokens.made.label", "The token (select it and copy it)"),
    msg(
        "tokens.made.once",
        "It cannot be shown again; keep it somewhere private.",
    ),
    msg(
        "tokens.made.summary",
        "The token {name} was made. It ends on {date}.",
    ),
    msg(
        "tokens.recent",
        "To make a token, sign in again. It must be within the last {minutes} minutes of a sign-in.",
    ),
    msg("tokens.recent.link", "Sign in again"),
    msg("tokens.kept", "What you typed:"),
    msg("account.nav.password", "Password"),
    msg("password.title", "Password · {product}"),
    msg("password.heading", "Password"),
    msg(
        "password.intro",
        "Change the password you sign in with. Your other sign-ins end when you do; this one stays.",
    ),
    msg("password.current", "Current password"),
    msg("password.new", "New password"),
    msg(
        "password.new.hint",
        "{min} to {max} characters. Not your username, and not one of the most common passwords.",
    ),
    msg("password.again", "New password again"),
    msg("password.submit", "Change the password"),
    msg("password.error.heading", "The password was not changed"),
    msg(
        "password.error.current",
        "The current password is not right.",
    ),
    msg(
        "password.error.differ",
        "The two new passwords are not the same. Type the new password again, the same way.",
    ),
    msg(
        "password.error.short",
        "The new password is too short. Use at least {min} characters.",
    ),
    msg(
        "password.error.long",
        "The new password is too long. Use at most {max} characters.",
    ),
    msg(
        "password.error.handle",
        "The new password is the same as your username. Choose another.",
    ),
    msg(
        "password.error.common",
        "The new password is one of the most common passwords. Choose another.",
    ),
    plural_msg(
        "password.error.rate",
        "You have used this form {max} times in the last hour. Try again in {count} minute.",
        "You have used this form {max} times in the last hour. Try again in {count} minutes.",
    ),
    msg("password.done.heading", "Your password was changed"),
    plural_msg(
        "password.done",
        "Your password was changed. {count} other sign-in ended. Your tokens are not touched.",
        "Your password was changed. {count} other sign-ins ended. Your tokens are not touched.",
    ),
    msg(
        "password.na.off",
        "This server does not use passwords to sign in.",
    ),
    msg(
        "password.na.none",
        "This account signs in through the sign-in provider, so it has no password to change here. If you need one, ask the person who runs this server.",
    ),
    msg("account.nav.sign_ins", "Sign-ins"),
    msg("signins.title", "Sign-ins · {product}"),
    msg("signins.heading", "Sign-ins"),
    msg(
        "signins.intro",
        "These are the sign-ins of your account that have not ended. A sign-in ends when its time is up, when you sign out, or when you end it here. Nothing else is kept about a sign-in: not the browser, not the address, not the place.",
    ),
    msg("signins.list.heading", "Your sign-ins"),
    msg("signins.col.started", "Started"),
    msg("signins.col.used", "Last used"),
    msg("signins.col.ends", "Ends"),
    msg("signins.col.action", "Action"),
    msg("signins.used", "in the hour from {time}"),
    msg("signins.this", "This is the sign-in you are using now."),
    msg("signins.end", "End"),
    msg("signins.end_named", "End the sign-in that started {time}"),
    msg("signins.end_others", "End all other sign-ins"),
    msg("signins.others.none", "You have no other sign-ins."),
    msg("account.nav.log", "Log"),
    msg("log.title", "Log · {product}"),
    msg("log.heading", "Log"),
    msg(
        "log.intro",
        "What has been done to your account, newest first. The log never holds a password, a token or an address.",
    ),
    msg("log.list.heading", "Your log"),
    msg("log.col.when", "When"),
    msg("log.col.what", "What happened"),
    msg("log.col.who", "Who"),
    msg(
        "log.none",
        "Nothing has been recorded for your account yet.",
    ),
    msg(
        "log.older",
        "Only the newest {max} events are shown. Older events are kept, and the person who runs this server can read them.",
    ),
    // the page a link from another site goes through (RFC 014 Amendment 4)
    msg("hop.title", "One moment"),
    msg("hop.heading", "One moment"),
    msg("hop.sentence", "Taking you to the page you asked for."),
    msg("hop.continue", "Continue to the page"),
];
