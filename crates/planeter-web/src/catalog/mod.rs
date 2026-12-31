//! The message catalog (RFC 012 D-3): every sentence the UI and the API's error bodies say, keyed by a
//! stable identifier, one compiled-in table per language, whole sentences with **named placeholders**.
//!
//! * **Keys** are an enum ([`Key`]): a template or handler that names a key that does not exist does not
//!   compile; the identifier string (`"login.failed"`) is what the catalogs and the tests use.
//! * **Languages** are [`LangDef`] values (tag, direction, plural rule, number format, table). English is
//!   [`EN`]; adding a language is a new table, a new `LangDef`, and a line in [`shipped`].
//! * **Placeholders** are `{name}`. A sentence that contains a link or emphasis takes a typed [`Slot`]:
//!   text parts are HTML-escaped, a link slot is built from an escaped label and an `href` the **code**
//!   supplies (never the catalog), and the result ([`Rich`]) is a type askama renders without a second
//!   escape. A catalog entry cannot introduce a tag, an attribute or a URL by itself: its own text is
//!   escaped like any other, and the tests refuse markup in it.
//! * **Plurals** follow the language's rule ([`planeter_i18n::Category`], chosen by the rule of the registry row); a message with a count has a singular and an
//!   other form and takes `{count}`.
//! * **No concatenation**: a sentence is one message. Two sentences next to each other are two messages.
//! * A missing key is never a crash and never a silent English fallback: at run time it renders as a
//!   visible marker and is logged; the tests fail first for every shipped language.

use std::fmt;
use std::sync::{Mutex, OnceLock};

use askama::filters::HtmlSafe;

pub mod en;
pub mod ja;

/// The product name: the same in every language, so it is a value, not a message.
pub const PRODUCT: &str = "planeter";

pub use planeter_i18n::plural::{
    Category, ONE_OTHER as ONE_OTHER_CATEGORIES, OTHER_ONLY as OTHER_ONLY_CATEGORIES,
};
pub use planeter_i18n::{
    Dir, Entry, LangDef, Language, Problem, SignOff, Status, msg, placeholders, plural_msg,
};

/// English, the source language and the fallback of negotiation.
pub use en::DEF as EN_DEF;

/// This program's catalog of every language in the registry (`planeter_i18n::languages::LANGUAGES`), in the registry's order. A test
/// fails if a registered language has no catalog here or the other way round.
pub static CATALOGS: [&LangDef; 2] = [&en::DEF, &ja::DEF];

/// A language handle: cheap to copy, carried by every page.
#[derive(Clone, Copy)]
pub struct Lang(&'static LangDef);

impl fmt::Debug for Lang {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Lang({})", self.0.tag)
    }
}
impl PartialEq for Lang {
    fn eq(&self, other: &Self) -> bool {
        self.0.tag == other.0.tag
    }
}
impl Eq for Lang {}

/// English.
pub const EN: Lang = Lang(&EN_DEF);

/// The messages of the signed-off language as they were signed (`locales/<tag>.signed`: `key<TAB>hash`), for the review baseline.
pub fn baseline_text(tag: &str) -> Option<&'static str> {
    match tag {
        "ja" => Some(include_str!("../../locales/ja.signed")),
        _ => None,
    }
}

/// How many messages of `tag` are changed or new since its sign-off (`None` for a language that is not signed off, or has no
/// baseline). The server logs it once at start.
pub fn unreviewed_count(tag: &str) -> Option<usize> {
    let def = CATALOGS
        .iter()
        .find(|d| d.tag == tag && d.sign_off().is_some())?;
    let baseline = planeter_i18n::baseline::parse(baseline_text(tag)?).ok()?;
    Some(planeter_i18n::baseline::unreviewed_count(
        def.entries,
        &baseline,
    ))
}

/// Messages that are **English in every language** (handoff `japanese-consolidated-sheet-handoff-v1`, T3): a key listed here is looked up
/// in the English table whatever the caller's language, the other tables do not hold it, and the completeness checks ([`audit`]) expect
/// exactly that (a listed key that English lacks, or that another table also holds, is a problem). **Empty: every message is translated.**
/// Turning a group off (for instance the developer- and operator-facing `error.*` texts) is naming its keys here, which is the
/// architect's one-line change once the owner has decided it; the review sheet then no longer lists them.
pub const ENGLISH_ONLY_KEYS: &[&str] = &[];

static ENGLISH_ONLY_OVERRIDE: Mutex<Option<&'static [&'static str]>> = Mutex::new(None);

/// The keys that are English in every language: [`ENGLISH_ONLY_KEYS`], unless a test has planted another list.
pub fn english_only_keys() -> &'static [&'static str] {
    ENGLISH_ONLY_OVERRIDE
        .lock()
        .unwrap()
        .unwrap_or(ENGLISH_ONLY_KEYS)
}

/// A test seam: plant another list of English-only keys for this process. Nothing in the server calls it; a test that plants a list
/// does it first, in a test binary of its own (the list is process-wide).
#[doc(hidden)]
pub fn set_english_only_for_test(list: &'static [&'static str]) {
    *ENGLISH_ONLY_OVERRIDE.lock().unwrap() = Some(list);
}

/// This program's catalog of the language with this tag (exact, case-insensitive), shipped or not.
pub fn catalog_of(tag: &str) -> Option<&'static LangDef> {
    CATALOGS
        .iter()
        .copied()
        .find(|d| d.tag.eq_ignore_ascii_case(tag))
}

/// The languages this build ships without any operator setting: the source language and the signed-off ones, in the registry's order.
pub fn shipped() -> &'static [&'static LangDef] {
    static SHIPPED: OnceLock<Vec<&'static LangDef>> = OnceLock::new();
    SHIPPED.get_or_init(|| {
        CATALOGS
            .iter()
            .copied()
            .filter(|d| d.is_shipped())
            .collect()
    })
}

/// The languages that exist as drafts and can be previewed by the operator (`PLANETER_PREVIEW_LANGUAGES`): compiled in, checked,
/// but not signed off. **None at present**; the mechanism stays for the next draft.
pub fn previewable() -> &'static [&'static LangDef] {
    static DRAFTS: OnceLock<Vec<&'static LangDef>> = OnceLock::new();
    DRAFTS.get_or_init(|| CATALOGS.iter().copied().filter(|d| d.is_draft()).collect())
}

/// Turn on the preview of draft languages for this process: `spec` is a comma-separated list of language codes; an empty value
/// changes nothing. Returns the codes now on. A code that is already shipped (`ja` since the sign-off, or `en`) is accepted and
/// changes nothing, so that an operator's earlier setting keeps working. An unknown code is an error that names the ones that
/// can be previewed, so a typo does not silently do nothing.
pub fn enable_preview_languages(spec: &str) -> Result<Vec<&'static str>, String> {
    let mut enabled = Vec::new();
    for tag in spec.split(',').map(str::trim).filter(|t| !t.is_empty()) {
        if let Some(def) = shipped().iter().find(|d| d.tag.eq_ignore_ascii_case(tag)) {
            enabled.push(def.tag);
            continue;
        }
        match previewable()
            .iter()
            .find(|d| d.tag.eq_ignore_ascii_case(tag))
        {
            Some(def) => {
                register_test_language(def);
                enabled.push(def.tag);
            }
            None => {
                let known: Vec<&str> = previewable().iter().map(|d| d.tag).collect();
                let known = if known.is_empty() {
                    "none at present".to_owned()
                } else {
                    known.join(", ")
                };
                return Err(format!(
                    "unknown language {tag:?}; the languages that can be previewed are: {known}"
                ));
            }
        }
    }
    Ok(enabled)
}

/// A test seam: a language row with these fields and a catalog of the test's own, as a draft (never shipped). Leaks it.
#[doc(hidden)]
#[allow(clippy::too_many_arguments)]
pub fn planted_language(
    tag: &'static str,
    endonym: &'static str,
    dir: Dir,
    categories: &'static [Category],
    plural: fn(u64) -> Category,
    group_separator: char,
    decimal_separator: char,
    entries: &'static [Entry],
) -> &'static LangDef {
    let lang: &'static Language = Box::leak(Box::new(Language {
        tag,
        endonym,
        dir,
        categories,
        plural,
        group_separator,
        decimal_separator,
        status: Status::Draft,
    }));
    Box::leak(Box::new(LangDef::new(lang, entries)))
}

static EXTRA: OnceLock<Mutex<Vec<&'static LangDef>>> = OnceLock::new();

/// A test seam: make one more language negotiable in this process. Nothing in the server calls it; the
/// tests register a second catalog to prove negotiation, the cookie, `lang`/`dir`, `Vary`, plurals and
/// placeholders without shipping a second language. Registered languages are **not** "shipped": the
/// completeness checks do not see them.
#[doc(hidden)]
pub fn register_test_language(def: &'static LangDef) {
    let mut v = EXTRA.get_or_init(Default::default).lock().unwrap();
    if !v.iter().any(|d| d.tag == def.tag) {
        v.push(def);
    }
}

fn available() -> Vec<&'static LangDef> {
    let mut v: Vec<&'static LangDef> = shipped().to_vec();
    if let Some(extra) = EXTRA.get() {
        v.extend(extra.lock().unwrap().iter());
    }
    v
}

/// One entry of the language switcher: the code, the language's name in itself, and whether it is the page's.
#[derive(Clone, Debug)]
pub struct LangChoice {
    pub tag: &'static str,
    pub endonym: &'static str,
    pub current: bool,
}

impl Lang {
    pub fn def(self) -> &'static LangDef {
        self.0
    }
    pub fn tag(self) -> &'static str {
        self.0.tag
    }
    pub fn dir(self) -> &'static str {
        match self.0.dir {
            Dir::Ltr => "ltr",
            Dir::Rtl => "rtl",
        }
    }
    pub fn from_def(def: &'static LangDef) -> Lang {
        Lang(def)
    }

    /// The language for a language code (`ja`, `ja-JP`, `zh-TW`): BCP 47 matching (`planeter_i18n::tag`): exact, then the same
    /// language and script, then the same language (the first registered).
    pub fn from_tag(tag: &str) -> Option<Lang> {
        let defs = available();
        let langs: Vec<&'static Language> = defs.iter().map(|d| d.lang).collect();
        let found = planeter_i18n::tag::matching(tag, &langs)?;
        defs.into_iter()
            .find(|d| std::ptr::eq(d.lang, found))
            .map(Lang)
    }

    /// The language a POSIX locale names (`LC_ALL`, `LC_MESSAGES`, `LANG`, the first that is set and not empty), among the available
    /// languages; English otherwise. For a command line (`planeter operator`), which has no `Accept-Language`.
    pub fn from_environment(var: impl Fn(&str) -> Option<String>) -> Lang {
        let defs = available();
        let langs: Vec<&'static Language> = defs.iter().map(|d| d.lang).collect();
        planeter_i18n::tag::from_environment(var, &langs)
            .and_then(|found| defs.into_iter().find(|d| std::ptr::eq(d.lang, found)))
            .map_or(EN, Lang)
    }

    /// Negotiate the page language (RFC 012 D-3b): the `lang` cookie when it names an available language, else the best
    /// `Accept-Language` entry (q-values, `q=0` refused), else English.
    pub fn negotiate(accept_language: Option<&str>, cookie: Option<&str>) -> Lang {
        let defs = available();
        let langs: Vec<&'static Language> = defs.iter().map(|d| d.lang).collect();
        planeter_i18n::tag::negotiate(accept_language, cookie, &langs)
            .and_then(|found| defs.into_iter().find(|d| std::ptr::eq(d.lang, found)))
            .map_or(EN, Lang)
    }

    /// The language whose table holds `key` for this caller: the caller's own, or English for a key that is English in every language.
    fn source(self, key: Key) -> &'static LangDef {
        if self.0.tag != EN_DEF.tag && english_only_keys().contains(&key.id()) {
            &EN_DEF
        } else {
            self.0
        }
    }

    fn entry(self, key: Key) -> Option<&'static Entry> {
        self.source(key).entries.iter().find(|e| e.key == key.id())
    }

    /// A number with the language's digit grouping.
    pub fn number(self, n: u64) -> String {
        let s = n.to_string();
        let mut out = String::with_capacity(s.len() + s.len() / 3);
        for (i, c) in s.chars().enumerate() {
            if i > 0 && (s.len() - i).is_multiple_of(3) {
                out.push(self.0.group_separator);
            }
            out.push(c);
        }
        out
    }
}

macro_rules! keys {
    ($($variant:ident => $id:literal,)*) => {
        /// A message key. The enum is the compile-time check: naming a key that does not exist does not
        /// compile; the identifier is what the catalogs and the tests use.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Key { $($variant),* }
        impl Key {
            /// Every key, in declaration order.
            pub const ALL: &'static [Key] = &[$(Key::$variant),*];
            /// The stable identifier.
            pub fn id(self) -> &'static str { match self { $(Key::$variant => $id),* } }
            /// The variant's name, as written in templates and Rust (`Key::LoginFailed` → `LoginFailed`).
            pub fn variant(self) -> &'static str { match self { $(Key::$variant => stringify!($variant)),* } }
        }
    };
}

keys! {
    // layout and navigation
    LayoutSignIn => "layout.sign_in",
    LayoutSignOut => "layout.sign_out",
    LayoutSkip => "layout.skip",
    LayoutNavRepository => "layout.nav_repository",
    LayoutFooter => "layout.footer",
    LayoutLanguage => "layout.language",
    NavCode => "nav.code",
    NavHistory => "nav.history",
    NavRefs => "nav.refs",
    NavVerify => "nav.verify",
    // page titles (one pattern: page · context · product)
    TitleHome => "title.home",
    TitleHomeError => "title.home_error",
    TitleBusy => "title.busy",
    TitleLogin => "title.login",
    TitleLoginFailed => "title.login_failed",
    TitleLoginLocked => "title.login_locked",
    TitleNotFound => "title.not_found",
    TitleUnavailable => "title.unavailable",
    TitleTooLarge => "title.too_large",
    TitleRepo => "title.repo",
    TitleTree => "title.tree",
    TitleFile => "title.file",
    TitleHistory => "title.history",
    TitleChange => "title.change",
    TitleRefs => "title.refs",
    TitleVerify => "title.verify",
    // home
    HomeIntro => "home.intro",
    HomeAddressExample => "home.address_example",
    HomeAddressLabel => "home.address_label",
    HomeAddressError => "home.address_error",
    HomeOpen => "home.open",
    // sign-in
    LoginHeading => "login.heading",
    LoginFailed => "login.failed",
    LoginSso => "login.sso",
    LoginUser => "login.user",
    LoginPassword => "login.password",
    LoginSubmit => "login.submit",
    LoginLocked => "login.locked",
    // the plain pages
    NotFoundHeading => "not_found.heading",
    NotFoundBody => "not_found.body",
    UnavailableHeading => "unavailable.heading",
    UnavailableBody => "unavailable.body",
    BusyHeading => "busy.heading",
    BusyBody => "busy.body",
    TooLargeHeading => "too_large.heading",
    TooLargeBody => "too_large.body",
    NoSuchPathBody => "no_such_path.body",
    NoSuchPathLink => "no_such_path.link",
    // repository, tree, file
    RepoLocation => "repo.location",
    RepoLocationBranch => "repo.location_branch",
    TreeAt => "tree.at",
    SizeAndEncoding => "listing.size_and_encoding",
    ListingCaption => "listing.caption",
    ListingName => "listing.name",
    ListingDetails => "listing.details",
    ListingFolder => "listing.folder",
    FileBinary => "file.binary",
    FileDownloadNamed => "file.download_named",
    // sizes
    SizeBytes => "size.bytes",
    SizeKib => "size.kib",
    SizeMib => "size.mib",
    SizeGib => "size.gib",
    // assurance labels (trust-bearing)
    AssuranceVerified => "assurance.verified",
    AssuranceSealed => "assurance.sealed",
    AssuranceQueued => "assurance.queued",
    AssuranceUnverified => "assurance.unverified",
    AssuranceVerifyUnavailable => "assurance.verify_unavailable",
    // in-place explanations of the labels above and of two terms (RFC 012 D-4)
    ExplainSummary => "explain.summary",
    ExplainVerified => "explain.verified",
    ExplainSigned => "explain.signed",
    ExplainQueued => "explain.queued",
    ExplainFailed => "explain.failed",
    ExplainFailedHere => "explain.failed_here",
    ExplainUnavailable => "explain.unavailable",
    ExplainPatch => "explain.patch",
    ExplainRollback => "explain.rollback",
    // history, change, refs, verify
    HistoryHeading => "history.heading",
    HistoryRollback => "history.rollback",
    HistoryPatchCount => "history.patch_count",
    HistoryEmpty => "history.empty",
    HistoryColChange => "history.col.change",
    HistoryColKind => "history.col.kind",
    HistoryColPatches => "history.col.patches",
    HistoryChangeFallback => "history.change_fallback",
    ChangeHeading => "change.heading",
    ChangePatch => "change.patch",
    ChangeColOperation => "change.col.operation",
    ChangeColPaths => "change.col.paths",
    RefsBranches => "refs.branches",
    RefsTags => "refs.tags",
    RefsCurrent => "refs.current",
    RefsClosed => "refs.closed",
    RefsNoTags => "refs.no_tags",
    RefsHeading => "refs.heading",
    RefsColBranch => "refs.col.branch",
    RefsColTag => "refs.col.tag",
    RefsColState => "refs.col.state",
    RefsColTarget => "refs.col.target",
    VerifyHeading => "verify.heading",
    VerifyIntro => "verify.intro",
    VerifyFindings => "verify.findings",
    VerifyReceivedUnadoptedHeading => "verify.received_unadopted.heading",
    VerifyReceivedUnadoptedNote => "verify.received_unadopted.note",
    VerifySetAsideHeading => "verify.set_aside.heading",
    VerifySetAsideNote => "verify.set_aside.note",
    VerifyStatusEvaluated => "verify.status.evaluated",
    VerifyStatusFailed => "verify.status.failed",
    VerifyStatusNotEvaluated => "verify.status.not_evaluated",
    VerifyStatusNotRun => "verify.status.not_run",
    VerifyStatusHalted => "verify.status.halted",
    VerifyStatusHaltedAfter => "verify.status.halted_after",
    VerifyColStage => "verify.col.stage",
    VerifyColStatus => "verify.col.status",
    VerifyColDetail => "verify.col.detail",
    // the API's error messages and hints (one message and one hint per code; the raw route's own hint)
    ErrNotFoundMessage => "error.not_found.message",
    ErrNotFoundHint => "error.not_found.hint",
    ErrUnavailableMessage => "error.unavailable.message",
    ErrUnavailableHint => "error.unavailable.hint",
    ErrBusyMessage => "error.busy.message",
    ErrBusyHint => "error.busy.hint",
    ErrInvalidRequestMessage => "error.invalid_request.message",
    ErrInvalidRequestHint => "error.invalid_request.hint",
    ErrMethodNotAllowedMessage => "error.method_not_allowed.message",
    ErrMethodNotAllowedHint => "error.method_not_allowed.hint",
    ErrRawElsewhereMessage => "error.raw_elsewhere.message",
    ErrRawElsewhereHint => "error.raw_elsewhere.hint",
    ErrTooLargeMessage => "error.too_large.message",
    ErrTooLargeHint => "error.too_large.hint",
    ErrTooLargeRawHint => "error.too_large.raw_hint",
    ErrInternalMessage => "error.internal.message",
    ErrInternalHint => "error.internal.hint",
    ErrTransportOffMessage => "error.transport_off.message",
    ErrTransportOffHint => "error.transport_off.hint",
    ErrUnknownRefMessage => "error.unknown_ref.message",
    ErrUnknownRefHint => "error.unknown_ref.hint",
    ErrUnknownKindMessage => "error.unknown_kind.message",
    ErrUnknownKindHint => "error.unknown_kind.hint",
    ErrBundleOfReceivedMessage => "error.bundle_of_received_ref.message",
    ErrBundleOfReceivedHint => "error.bundle_of_received_ref.hint",
    ErrNoHaveListMessage => "error.no_have_list.message",
    ErrNoHaveListHint => "error.no_have_list.hint",
    ErrNotVerifiedMessage => "error.not_verified.message",
    ErrNotVerifiedHint => "error.not_verified.hint",
    ErrExportFailedMessage => "error.export_failed.message",
    ErrExportFailedHint => "error.export_failed.hint",
    ErrExportDeadlineHint => "error.export_failed.deadline_hint",
    ErrExportCeilingHint => "error.export_failed.ceiling_hint",
    ErrSpoolTooSmallHint => "error.export_failed.spool_hint",
    ErrRateLimitedMessage => "error.rate_limited.message",
    ErrRateLimitedHint => "error.rate_limited.hint",
    ErrRangeMessage => "error.range_not_satisfiable.message",
    ErrRangeHint => "error.range_not_satisfiable.hint",
    ErrRefRequiredHint => "error.invalid_request.ref_hint",
    // quota refusals of a proposal (RFC 005 D-9)
    QuotaOpenProposalsMessage => "quota.open_proposals.message",
    QuotaOpenProposalsHint => "quota.open_proposals.hint",
    QuotaAcceptedBytesMessage => "quota.accepted_bytes.message",
    QuotaAcceptedBytesHint => "quota.accepted_bytes.hint",
    QuotaRevisionsMessage => "quota.revisions.message",
    QuotaRevisionsHint => "quota.revisions.hint",
    QuotaCapacityMessage => "quota.capacity.message",
    QuotaCapacityHint => "quota.capacity.hint",
    // making a proposal (RFC 004 part 3b)
    ErrForbiddenMessage => "error.forbidden.message",
    ErrForbiddenHint => "error.forbidden.hint",
    ErrLengthRequiredMessage => "error.length_required.message",
    ErrLengthRequiredHint => "error.length_required.hint",
    ErrPayloadTooLargeMessage => "error.payload_too_large.message",
    ErrPayloadTooLargeHint => "error.payload_too_large.hint",
    ErrNeedsRecoveryMessage => "error.needs_recovery.message",
    ErrNeedsRecoveryHint => "error.needs_recovery.hint",
    ErrQuotaExceededMessage => "error.quota_exceeded.message",
    ErrQuotaExceededHint => "error.quota_exceeded.hint",
    ErrBaseUnknownMessage => "error.base_unknown.message",
    ErrBaseUnknownHint => "error.base_unknown.hint",
    ErrDeclarationMissesAddedMessage => "error.declaration_misses_added.message",
    ErrDeclarationMissesAddedHint => "error.declaration_misses_added.hint",
    ErrDeclaredNotHeldMessage => "error.declared_not_held.message",
    ErrDeclaredNotHeldHint => "error.declared_not_held.hint",
    ErrNoNewContentMessage => "error.no_new_content.message",
    ErrNoNewContentHint => "error.no_new_content.hint",
    ErrUnknownProposalMessage => "error.unknown_proposal.message",
    ErrUnknownProposalHint => "error.unknown_proposal.hint",
    ErrProposalNotOpenMessage => "error.proposal_not_open.message",
    ErrProposalNotOpenHint => "error.proposal_not_open.hint",
    ErrNotYourProposalMessage => "error.not_your_proposal.message",
    ErrNotYourProposalHint => "error.not_your_proposal.hint",
    ErrAcceptRefusedMessage => "error.accept_refused.message",
    ErrAcceptRefusedHint => "error.accept_refused.hint",
    ErrIntentPendingMessage => "error.intent_pending.message",
    ErrIntentPendingHint => "error.intent_pending.hint",
    ErrIncompleteMessage => "error.incomplete.message",
    ErrIncompleteHint => "error.incomplete.hint",
    ErrFramingHint => "error.invalid_request.framing_hint",
    ErrMetadataHint => "error.invalid_request.metadata_hint",
    ErrForbiddenAdminMessage => "error.forbidden_admin.message",
    ErrForbiddenAdminHint => "error.forbidden_admin.hint",
    ErrProposeOffMessage => "error.propose_off.message",
    ErrProposeOffHint => "error.propose_off.hint",
    ProposeHeld => "propose.held",
    ProposeAlreadyRecorded => "propose.already_recorded",
    // recovery (RFC 004 part 4)
    RecoveryCauseAcceptDeadline => "recovery.cause.accept_deadline",
    RecoveryCauseAcceptCeiling => "recovery.cause.accept_ceiling",
    RecoveryCauseAcceptFailed => "recovery.cause.accept_failed",
    RecoveryCauseAcceptUnreadable => "recovery.cause.accept_unreadable",
    RecoveryCauseAcceptNotRecorded => "recovery.cause.accept_not_recorded",
    RecoveryCauseServerStopped => "recovery.cause.server_stopped",
    RecoveryCauseDeliveryUnfinished => "recovery.cause.delivery_unfinished",
    RecoveryCauseOther => "recovery.cause.other",
    RecoveryBlockerCauseNotOurs => "recovery.blocker.cause_not_ours",
    RecoveryBlockerLeaseHeld => "recovery.blocker.lease_held",
    RecoveryBlockerForeignProcess => "recovery.blocker.foreign_process",
    RecoveryBlockerDoctorProblems => "recovery.blocker.doctor_problems",
    RecoveryBlockerOutputUnreadable => "recovery.blocker.output_unreadable",
    RecoveryBlockerUnexpectedLock => "recovery.blocker.unexpected_lock",
    RecoveryBlockerTooManyOpenIntents => "recovery.blocker.too_many_open_intents",
    RecoveryBlockerProcessesUninspected => "recovery.blocker.processes_uninspected",
    RecoveryNoteUnreachedObjects => "recovery.note.unreached_objects",
    RecoveryOutcomeRecovered => "recovery.outcome.recovered",
    RecoveryOutcomeStopped => "recovery.outcome.stopped",
    RecoveryOutcomeNotNow => "recovery.outcome.not_now",
    RecoveryOutcomeNothingToDo => "recovery.outcome.nothing_to_do",
    ErrUnknownIntentMessage => "error.unknown_intent.message",
    ErrUnknownIntentHint => "error.unknown_intent.hint",
    // pages that used to be bare strings (RFC 012 T7)
    PageLinkSignIn => "page.link.sign_in",
    PageLinkHome => "page.link.home",
    PageTemplateError => "page.template_error",
    PageCsrfTitle => "page.csrf.title",
    PageCsrfHeading => "page.csrf.heading",
    PageCsrfBody => "page.csrf.body",
    PageFormTitle => "page.form_incomplete.title",
    PageFormHeading => "page.form_incomplete.heading",
    PageFormBody => "page.form_incomplete.body",
    PageSsoOffTitle => "page.sso_off.title",
    PageSsoOffHeading => "page.sso_off.heading",
    PageSsoOffBody => "page.sso_off.body",
    PageSsoDownTitle => "page.sso_down.title",
    PageSsoDownHeading => "page.sso_down.heading",
    PageSsoDownBody => "page.sso_down.body",
    PageSsoIncompleteTitle => "page.sso_incomplete.title",
    PageSsoIncompleteHeading => "page.sso_incomplete.heading",
    PageSsoIncompleteBody => "page.sso_incomplete.body",
    PageSsoMismatchTitle => "page.sso_mismatch.title",
    PageSsoMismatchHeading => "page.sso_mismatch.heading",
    PageSsoMismatchBody => "page.sso_mismatch.body",
    PageSsoExpiredTitle => "page.sso_expired.title",
    PageSsoExpiredHeading => "page.sso_expired.heading",
    PageSsoExpiredBody => "page.sso_expired.body",
    PageSsoRefusedTitle => "page.sso_refused.title",
    PageSsoRefusedHeading => "page.sso_refused.heading",
    PageSsoRefusedBody => "page.sso_refused.body",
    PageSsoUnlinkedTitle => "page.sso_unlinked.title",
    PageSsoUnlinkedHeading => "page.sso_unlinked.heading",
    PageSsoUnlinkedBody => "page.sso_unlinked.body",
    PageSignedInTitle => "page.signed_in.title",
    PageSignedInHeading => "page.signed_in.heading",
    PageSignedInBody => "page.signed_in.body",
    PageSignedInContinue => "page.signed_in.continue",
    PageSsoDisabledTitle => "page.sso_disabled.title",
    PageSsoDisabledHeading => "page.sso_disabled.heading",
    PageSsoDisabledBody => "page.sso_disabled.body",
    PageServerErrorTitle => "page.server_error.title",
    PageServerErrorHeading => "page.server_error.heading",
    PageServerErrorBody => "page.server_error.body",
    // proposals you can see (RFC 005 part 5)
    ErrReasonRequiredMessage => "error.reason_required.message",
    ErrReasonRequiredHint => "error.reason_required.hint",
    ErrProposalFinalMessage => "error.proposal_final.message",
    ErrProposalFinalHint => "error.proposal_final.hint",
    ErrArtifactRemovedMessage => "error.artifact_removed.message",
    ErrArtifactRemovedHint => "error.artifact_removed.hint",
    ErrChangesClaimNotHeldMessage => "error.changes_unavailable.claim_not_held.message",
    ErrChangesClaimNotHeldHint => "error.changes_unavailable.claim_not_held.hint",
    ErrChangesPartlyLandedMessage => "error.changes_unavailable.partly_landed.message",
    ErrChangesPartlyLandedHint => "error.changes_unavailable.partly_landed.hint",
    ErrChangesNotOneChangeMessage => "error.changes_unavailable.not_one_change.message",
    ErrChangesNotOneChangeHint => "error.changes_unavailable.not_one_change.hint",
    ErrChangesTreeTooLargeMessage => "error.changes_unavailable.tree_too_large.message",
    ErrChangesTreeTooLargeHint => "error.changes_unavailable.tree_too_large.hint",
    ErrChangesBusyMessage => "error.changes_unavailable.busy.message",
    ErrChangesBusyHint => "error.changes_unavailable.busy.hint",
    ErrChangesTimedOutMessage => "error.changes_unavailable.timed_out.message",
    ErrChangesTimedOutHint => "error.changes_unavailable.timed_out.hint",
    ErrChangesFailedMessage => "error.changes_unavailable.failed.message",
    ErrChangesFailedHint => "error.changes_unavailable.failed.hint",
    ErrForbiddenReviewMessage => "error.forbidden_review.message",
    ErrForbiddenReviewHint => "error.forbidden_review.hint",
    ErrForbiddenCloseMessage => "error.forbidden_close.message",
    ErrForbiddenCloseHint => "error.forbidden_close.hint",
    NavProposals => "nav.proposals",
    TitleProposals => "title.proposals",
    TitleProposal => "title.proposal",
    ProposalsHeading => "proposals.heading",
    ProposalsIntro => "proposals.intro",
    ProposalsNoMerge => "proposals.no_merge",
    ProposalsFilterLabel => "proposals.filter.label",
    ProposalsFilterAll => "proposals.filter.all",
    ProposalsEmpty => "proposals.empty",
    ProposalsColProposal => "proposals.col.proposal",
    ProposalsColBy => "proposals.col.by",
    ProposalsColState => "proposals.col.state",
    ProposalsColUpdated => "proposals.col.updated",
    ProposalsColSummary => "proposals.col.summary",
    ProposalsMore => "proposals.more",
    ProposalStateOpen => "proposal.state.open",
    ProposalStateLanded => "proposal.state.landed",
    ProposalStateClosed => "proposal.state.closed",
    ProposalWhatOpen => "proposal.what.open",
    ProposalWhatLanded => "proposal.what.landed",
    ProposalWhatClosed => "proposal.what.closed",
    ProposalSummary => "proposal.summary",
    ProposalRevisionsCount => "proposal.revisions_count",
    ProposalBy => "proposal.by",
    ProposalWhen => "proposal.when",
    ProposalClosedReason => "proposal.closed_reason",
    ProposalDetails => "proposal.details",
    ProposalDescription => "proposal.description",
    ProposalNoDescription => "proposal.no_description",
    ChangesLink => "changes.link",
    TitleChanges => "title.changes",
    ChangesHeading => "changes.heading",
    ChangesStatementRebuilt => "changes.statement.rebuilt",
    ChangesStatementLanded => "changes.statement.landed",
    ChangesStatementProvisional => "changes.statement.provisional",
    ChangesStatementBaseDiffers => "changes.statement.base_differs",
    ChangesStatementBaseDiffersNone => "changes.statement.base_differs_none",
    ChangesStatementStarts => "changes.statement.starts",
    ChangesStatementCompared => "changes.statement.compared",
    ChangesIdsSummary => "changes.ids.summary",
    ChangesIdsBefore => "changes.ids.before",
    ChangesIdsAfter => "changes.ids.after",
    ChangesSummaryFiles => "changes.summary.files",
    ChangesSummaryAdded => "changes.summary.added",
    ChangesSummaryRemoved => "changes.summary.removed",
    ChangesSummary => "changes.summary",
    ChangesSummaryUnshown => "changes.summary.unshown",
    ChangesNone => "changes.none",
    ChangesTableCaption => "changes.table.caption",
    ChangesColFile => "changes.col.file",
    ChangesColChange => "changes.col.change",
    ChangesColLines => "changes.col.lines",
    ChangesColNotes => "changes.col.notes",
    ChangesStatusAdded => "changes.status.added",
    ChangesStatusModified => "changes.status.modified",
    ChangesStatusDeleted => "changes.status.deleted",
    ChangesStatusTypeChanged => "changes.status.type_changed",
    ChangesRowLines => "changes.row.lines",
    ChangesRowLinesNone => "changes.row.lines_none",
    ChangesNoteTooLarge => "changes.note.too_large",
    ChangesNoteNotUtf8 => "changes.note.not_utf8",
    ChangesNoteBinary => "changes.note.binary",
    ChangesNoteSymlink => "changes.note.symlink",
    ChangesNoteDirectory => "changes.note.directory",
    ChangesNoteUnreadable => "changes.note.unreadable",
    ChangesNoteLink => "changes.note.link",
    ChangesEarlier => "changes.earlier",
    ChangesMore => "changes.more",
    TitleChangesFile => "title.changes_file",
    ChangesFileEscaped => "changes.file.escaped",
    ChangesFileStatus => "changes.file.status",
    ChangesFileCaption => "changes.file.caption",
    ChangesDiffColOld => "changes.diff.col.old",
    ChangesDiffColNew => "changes.diff.col.new",
    ChangesDiffColText => "changes.diff.col.text",
    ChangesHunk => "changes.hunk",
    ChangesHunkBeforeOne => "changes.hunk.before_one",
    ChangesHunkBeforeMany => "changes.hunk.before_many",
    ChangesHunkBeforeNone => "changes.hunk.before_none",
    ChangesHunkAfterOne => "changes.hunk.after_one",
    ChangesHunkAfterMany => "changes.hunk.after_many",
    ChangesHunkAfterNone => "changes.hunk.after_none",
    ChangesRowAdded => "changes.row.added",
    ChangesRowRemoved => "changes.row.removed",
    ChangesRowSame => "changes.row.same",
    ChangesFileTruncated => "changes.file.truncated",
    ChangesFileApproximate => "changes.file.approximate",
    ChangesFileCutLines => "changes.file.cut_lines",
    ChangesCutChars => "changes.cut.chars",
    ChangesCutBytes => "changes.cut.bytes",
    ChangesFileEmpty => "changes.file.empty",
    ChangesLinkAdded => "changes.link.added",
    ChangesLinkDeleted => "changes.link.deleted",
    ChangesLinkModified => "changes.link.modified",
    ChangesFileDownload => "changes.file.download",
    ChangesFileBack => "changes.file.back",
    ChangesFilePrev => "changes.file.prev",
    ChangesFileNext => "changes.file.next",
    TitleChangesUnavailable => "title.changes_unavailable",
    ChangesUnavailableClaimNotHeldHeading => "changes.unavailable.claim_not_held.heading",
    ChangesUnavailableClaimNotHeldBody => "changes.unavailable.claim_not_held.body",
    ChangesUnavailablePartlyLandedHeading => "changes.unavailable.partly_landed.heading",
    ChangesUnavailablePartlyLandedBody => "changes.unavailable.partly_landed.body",
    ChangesUnavailableNotOneChangeHeading => "changes.unavailable.not_one_change.heading",
    ChangesUnavailableNotOneChangeBody => "changes.unavailable.not_one_change.body",
    ChangesUnavailableTreeTooLargeHeading => "changes.unavailable.tree_too_large.heading",
    ChangesUnavailableTreeTooLargeBody => "changes.unavailable.tree_too_large.body",
    ChangesUnavailableBusyHeading => "changes.unavailable.busy.heading",
    ChangesUnavailableBusyBody => "changes.unavailable.busy.body",
    ChangesUnavailableTimedOutHeading => "changes.unavailable.timed_out.heading",
    ChangesUnavailableTimedOutBody => "changes.unavailable.timed_out.body",
    ChangesUnavailableFailedHeading => "changes.unavailable.failed.heading",
    ChangesUnavailableFailedBody => "changes.unavailable.failed.body",
    ProposalRevisionsHeading => "proposal.revisions.heading",
    ProposalRevColRevision => "proposal.revisions.col.revision",
    ProposalRevColBy => "proposal.revisions.col.by",
    ProposalRevColSent => "proposal.revisions.col.sent",
    ProposalRevColAdded => "proposal.revisions.col.added",
    ProposalRevColBuiltOn => "proposal.revisions.col.built_on",
    ProposalRevColDeclared => "proposal.revisions.col.declared",
    ProposalRevColFiles => "proposal.revisions.col.files",
    ProposalRevDeclared => "proposal.revision.declared",
    ProposalRevUndeclared => "proposal.revision.undeclared",
    ProposalRevNoBase => "proposal.revision.no_base",
    ProposalRevClaims => "proposal.revision.claims",
    ProposalRevKeys => "proposal.revision.keys",
    ProposalRevDownload => "proposal.revision.download",
    ProposalRevRemoved => "proposal.revision.removed",
    ProposalPatchesHeading => "proposal.patches.heading",
    ProposalPatchesPending => "proposal.patches.pending",
    ProposalPatchesTruncated => "proposal.patches.truncated",
    ProposalPatchColPatch => "proposal.patches.col.patch",
    ProposalPatchColStatus => "proposal.patches.col.status",
    ProposalPatchNotListed => "proposal.patch.not_listed",
    ProposalPatchNotListedExplain => "proposal.patch.not_listed_explain",
    ProposalPatchUnknown => "proposal.patch.unknown",
    ProposalPatchUnknownExplain => "proposal.patch.unknown_explain",
    ProposalRetentionKept => "proposal.retention.kept",
    ProposalRetentionPartly => "proposal.retention.partly",
    ProposalRetentionRemoved => "proposal.retention.removed",
    ProposalCloseHeading => "proposal.close.heading",
    ProposalCloseReason => "proposal.close.reason",
    ProposalCloseButton => "proposal.close.button",
    ProposalCloseConsequence => "proposal.close.consequence",
    ProposalDownloadLink => "proposal.download",
    RepoOpenProposals => "repo.open_proposals",
    ProposalBack => "proposal.back",
    ProposalCloseTooLong => "proposal.close.too_long",
    ProposalClosedLine => "proposal.closed_line",
    ProposalSighting => "proposal.sighting",
    ProposalSightingExplain => "proposal.sighting_explain",
    ErrCommentsClosedMessage => "error.comments_closed.message",
    ErrCommentsClosedHint => "error.comments_closed.hint",
    ErrDecisionsClosedMessage => "error.decisions_closed.message",
    ErrDecisionsClosedHint => "error.decisions_closed.hint",
    ErrRevisionNotCurrentMessage => "error.revision_not_current.message",
    ErrRevisionNotCurrentHint => "error.revision_not_current.hint",
    ErrSelfApprovalMessage => "error.self_approval.message",
    ErrSelfApprovalHint => "error.self_approval.hint",
    ErrCommentStateMessage => "error.comment_state.message",
    ErrCommentStateHint => "error.comment_state.hint",
    ErrForbiddenCommentMessage => "error.forbidden_comment.message",
    ErrForbiddenCommentHint => "error.forbidden_comment.hint",
    ErrForbiddenDecisionMessage => "error.forbidden_decision.message",
    ErrForbiddenDecisionHint => "error.forbidden_decision.hint",
    ErrForbiddenHideMessage => "error.forbidden_hide.message",
    ErrForbiddenHideHint => "error.forbidden_hide.hint",
    ErrRateCommentsMessage => "error.rate_comments.message",
    ErrRateCommentsHint => "error.rate_comments.hint",
    ErrRateDecisionsMessage => "error.rate_decisions.message",
    ErrRateDecisionsHint => "error.rate_decisions.hint",
    ErrCommentHint => "error.invalid_request.comment_hint",
    ErrDecisionHint => "error.invalid_request.decision_hint",
    ErrHideHint => "error.invalid_request.hide_hint",
    ReviewLineAwaiting => "review.line.awaiting",
    ReviewLineApproved => "review.line.approved",
    ReviewLineChanges => "review.line.changes",
    ReviewMeansAwaiting => "review.means.awaiting",
    ReviewMeansApproved => "review.means.approved",
    ReviewMeansChanges => "review.means.changes",
    ReviewEarlierNote => "review.earlier_note",
    ReviewWordApproved => "review.word.approved",
    ReviewWordChanges => "review.word.changes",
    ReviewHeading => "review.heading",
    ReviewDecisionsHeading => "review.decisions.heading",
    ReviewDecisionsNone => "review.decisions.none",
    ReviewDecisionApprove => "review.decision.approve",
    ReviewDecisionRequest => "review.decision.request_changes",
    ReviewDecisionNote => "review.decision.note",
    ReviewEarlierHeading => "review.earlier.heading",
    ReviewEarlierExplain => "review.earlier.explain",
    CommentsHeading => "comments.heading",
    CommentsNone => "comments.none",
    CommentsMore => "comments.more",
    CommentsCount => "comments.count",
    CommentMeta => "comment.meta",
    CommentAnchorPatch => "comment.anchor.patch",
    CommentAnchorPath => "comment.anchor.path",
    CommentAnchorLines => "comment.anchor.lines",
    CommentAnchorLine => "comment.anchor.line",
    CommentHidden => "comment.hidden",
    CommentHiddenAdmin => "comment.hidden_admin",
    CommentReplyLabel => "comment.reply.label",
    CommentReplyButton => "comment.reply.button",
    CommentFormHeading => "comment.form.heading",
    CommentFormBody => "comment.form.body",
    CommentFormPatch => "comment.form.patch",
    CommentFormPath => "comment.form.path",
    CommentFormFrom => "comment.form.from",
    CommentFormTo => "comment.form.to",
    CommentFormButton => "comment.form.button",
    CommentFormConsequence => "comment.form.consequence",
    CommentRefusedHeading => "comment.refused.heading",
    CommentRefusalBodyEmpty => "comment.refusal.body_empty",
    CommentRefusalBodyTooLong => "comment.refusal.body_too_long",
    CommentRefusalPatch => "comment.refusal.patch",
    CommentRefusalPath => "comment.refusal.path",
    CommentRefusalLinesNeedPath => "comment.refusal.lines_need_a_path",
    CommentRefusalLinesIncomplete => "comment.refusal.lines_incomplete",
    CommentRefusalLineZero => "comment.refusal.line_zero",
    CommentRefusalLineOrder => "comment.refusal.line_order",
    CommentRefusalParent => "comment.refusal.parent",
    DecisionFormHeading => "decision.form.heading",
    DecisionFormApprove => "decision.form.approve",
    DecisionFormRequest => "decision.form.request_changes",
    DecisionFormNote => "decision.form.note",
    DecisionFormButton => "decision.form.button",
    DecisionFormConsequence => "decision.form.consequence",
    DecisionFormSelf => "decision.form.self",
    DecisionRefusedHeading => "decision.refused.heading",
    DecisionRefusalNoteTooLong => "decision.refusal.note_too_long",
    HideFormReason => "hide.form.reason",
    HideFormButton => "hide.form.button",
    HideFormConsequence => "hide.form.consequence",
    UnhideFormButton => "unhide.form.button",
    UnhideFormConsequence => "unhide.form.consequence",
    HideRefusedHeading => "hide.refused.heading",
    HideRefusalReason => "hide.refusal.reason",
    ProposalsColReview => "proposals.col.review",
    // repository creation (RFC 004 part 7)
    NewSignin => "new.signin",
    NewNav => "new.nav",
    StagePrikk => "stage.prikk",
    StageErrorBoth => "stage.error.both",
    StageErrorVerify => "stage.error.verify",
    StageGone => "stage.gone",
    StageGoneLink => "stage.gone.link",
    // repository creation (RFC 004 part 7)
    ErrRepositoryQuotaMessage => "error.repository_quota.message",
    ErrRepositoryQuotaHint => "error.repository_quota.hint",
    ErrNameTakenMessage => "error.name_taken.message",
    ErrNameTakenHint => "error.name_taken.hint",
    ErrStageLimitMessage => "error.stage_limit.message",
    ErrStageLimitHint => "error.stage_limit.hint",
    ErrStageBudgetMessage => "error.stage_budget.message",
    ErrStageBudgetHint => "error.stage_budget.hint",
    ErrArchiveRefusedMessage => "error.archive_refused.message",
    ErrArchiveRefusedHint => "error.archive_refused.hint",
    ErrArchiveKeysMessage => "error.archive_keys.message",
    ErrArchiveKeysHint => "error.archive_keys.hint",
    ErrStageExpiredMessage => "error.stage_expired.message",
    ErrStageExpiredHint => "error.stage_expired.hint",
    ErrStageInUseMessage => "error.stage_in_use.message",
    ErrStageInUseHint => "error.stage_in_use.hint",
    ErrAdoptMismatchMessage => "error.adopt_mismatch.message",
    ErrAdoptMismatchHint => "error.adopt_mismatch.hint",
    ErrAdoptMalformedMessage => "error.adopt_malformed.message",
    ErrAdoptMalformedHint => "error.adopt_malformed.hint",
    ErrAdoptUnaddressedMessage => "error.adopt_unaddressed.message",
    ErrAdoptUnaddressedHint => "error.adopt_unaddressed.hint",
    ErrAdoptOtherMessage => "error.adopt_other.message",
    ErrAdoptOtherHint => "error.adopt_other.hint",
    ErrCreationVerifyMessage => "error.creation_verify.message",
    ErrCreationVerifyHint => "error.creation_verify.hint",
    ErrForbiddenCreateMessage => "error.forbidden_create.message",
    ErrForbiddenCreateHint => "error.forbidden_create.hint",
    ErrForbiddenCreateSigninMessage => "error.forbidden_create_signin.message",
    ErrForbiddenCreateSigninHint => "error.forbidden_create_signin.hint",
    ErrInvalidRequestNameHint => "error.invalid_request.name_hint",
    ErrImportOffMessage => "error.import_off.message",
    ErrImportOffHint => "error.import_off.hint",
    ErrRateCreationsMessage => "error.rate_creations.message",
    ErrRateCreationsHint => "error.rate_creations.hint",
    ErrCreateTimedOutMessage => "error.create_timed_out.message",
    ErrCreateTimedOutHint => "error.create_timed_out.hint",
    ErrCreateTooBigMessage => "error.create_too_big.message",
    ErrCreateTooBigHint => "error.create_too_big.hint",
    ErrImportTooLargeMessage => "error.import_too_large.message",
    ErrImportTooLargeHint => "error.import_too_large.hint",
    ErrDeliveryTooLargeMessage => "error.delivery_too_large.message",
    ErrDeliveryTooLargeHint => "error.delivery_too_large.hint",
    ErrImportLengthMessage => "error.import_length.message",
    ErrImportLengthHint => "error.import_length.hint",
    ErrInvalidRequestImportFramingHint => "error.invalid_request.import_framing_hint",
    TitleNew => "title.new",
    NewHeading => "new.heading",
    NewIntro => "new.intro",
    NewOwner => "new.owner",
    NewOwnerHint => "new.owner_hint",
    NewName => "new.name",
    NewNameHint => "new.name_hint",
    NewVisibility => "new.visibility",
    NewVisibilityPublic => "new.visibility.public",
    NewVisibilityInternal => "new.visibility.internal",
    NewVisibilityPrivate => "new.visibility.private",
    NewProposals => "new.proposals",
    NewProposalsMembers => "new.proposals.members",
    NewProposalsAny => "new.proposals.any",
    NewProposalsAnyExplain => "new.proposals.any_explain",
    NewEmptyHeading => "new.empty.heading",
    NewEmptyExplain => "new.empty.explain",
    NewEmptyButton => "new.empty.button",
    NewEmptyConsequence => "new.empty.consequence",
    NewImportHeading => "new.import.heading",
    NewImportExplain => "new.import.explain",
    NewImportFile => "new.import.file",
    NewImportMax => "new.import.max",
    NewImportButton => "new.import.button",
    NewImportConsequence => "new.import.consequence",
    NewImportOff => "new.import.off",
    NewRefusedHeading => "new.refused.heading",
    NewErrorOwner => "new.error.owner",
    NewErrorNameEmpty => "new.error.name.empty",
    NewErrorNameTooLong => "new.error.name.too_long",
    NewErrorNameUppercase => "new.error.name.uppercase",
    NewErrorNameBadCharacter => "new.error.name.bad_character",
    NewErrorNameBadStart => "new.error.name.bad_start",
    NewErrorNameDotted => "new.error.name.dotted",
    NewErrorNameReserved => "new.error.name.reserved",
    NewErrorVisibility => "new.error.visibility",
    NewErrorProposals => "new.error.proposals",
    NewErrorFile => "new.error.file",
    NewErrorUpload => "new.error.upload",
    TitleStage => "title.stage",
    StageHeading => "stage.heading",
    StageIntro => "stage.intro",
    StageSize => "stage.size",
    StageDigest => "stage.digest",
    StageExpires => "stage.expires",
    StageObjects => "stage.objects",
    StageRefsHeading => "stage.refs.heading",
    StageRefPublished => "stage.ref.published",
    StageRefKept => "stage.ref.kept",
    StageRefReceived => "stage.ref.received",
    StageRefMore => "stage.ref.more",
    StageRefsHeadingWithTags => "stage.refs.heading_with_tags",
    StageTagPublished => "stage.tag.published",
    StageTagKept => "stage.tag.kept",
    StageRefMoreMixed => "stage.ref.more_mixed",
    StageVerifiesYes => "stage.verifies.yes",
    StageVerifiesNo => "stage.verifies.no",
    StageVerifiesReceived => "stage.verifies.received",
    StageKeysHeading => "stage.keys.heading",
    StageKeysExplain => "stage.keys.explain",
    StageKeysNone => "stage.keys.none",
    StageKeyId => "stage.key.id",
    StageKeyFingerprint => "stage.key.fingerprint",
    StageKeyInput => "stage.key.input",
    StageKeySkip => "stage.key.skip",
    StageConfirmButton => "stage.confirm.button",
    StageConfirmConsequence => "stage.confirm.consequence",
    StageNoneButton => "stage.none.button",
    StageNoneConsequence => "stage.none.consequence",
    StageBack => "stage.back",
    StageRefusedHeading => "stage.refused.heading",
    TitleCreated => "title.created",
    CreatedHeading => "created.heading",
    CreatedBranchPublished => "created.branch.published",
    CreatedTagPublished => "created.tag.published",
    CreatedBranchKept => "created.branch.kept",
    CreatedBranchKeptPlain => "created.branch.kept_plain",
    CreatedVerified => "created.verified",
    CreatedUnverified => "created.unverified",
    CreatedTrusted => "created.trusted",
    CreatedNoneTrusted => "created.none_trusted",
    CreatedOpen => "created.open",
    CreatedNext => "created.next",
    // what no route handles, and a request that is too large
    ErrPayloadTooLargeRequestMessage => "error.payload_too_large.request_message",
    ErrPayloadTooLargeRequestHint => "error.payload_too_large.request_hint",
    PageMethodTitle => "page.method_not_allowed.title",
    PageMethodHeading => "page.method_not_allowed.heading",
    PageMethodBody => "page.method_not_allowed.body",
    PagePayloadTitle => "page.payload_too_large.title",
    PagePayloadHeading => "page.payload_too_large.heading",
    PagePayloadBody => "page.payload_too_large.body",
    // landing by delivery (RFC 008, handoff 2)
    ErrDeliveryBusyMessage => "error.delivery_busy.message",
    ErrDeliveryBusyHint => "error.delivery_busy.hint",
    ErrDeliveryNotConfirmableMessage => "error.delivery_not_confirmable.message",
    ErrDeliveryNotConfirmableHint => "error.delivery_not_confirmable.hint",
    ErrForbiddenDeliverMessage => "error.forbidden_deliver.message",
    ErrForbiddenDeliverHint => "error.forbidden_deliver.hint",
    DeliveryStateStagedMessage => "delivery.state.staged.message",
    DeliveryStateStagedHint => "delivery.state.staged.hint",
    DeliveryAcceptedMessage => "delivery.accepted.message",
    DeliveryAcceptedHint => "delivery.accepted.hint",
    DeliveryStateConfirmedMessage => "delivery.state.confirmed.message",
    DeliveryStateConfirmedHint => "delivery.state.confirmed.hint",
    DeliveryStateExchangedMessage => "delivery.state.exchanged.message",
    DeliveryStateExchangedHint => "delivery.state.exchanged.hint",
    DeliveryStateReacceptingMessage => "delivery.state.reaccepting.message",
    DeliveryStateReacceptingHint => "delivery.state.reaccepting.hint",
    DeliveryStateDoneMessage => "delivery.state.done.message",
    DeliveryStateDoneHint => "delivery.state.done.hint",
    DeliveryStateFailedMessage => "delivery.state.failed.message",
    DeliveryStateFailedHint => "delivery.state.failed.hint",
    DeliveryStateAbandonedMessage => "delivery.state.abandoned.message",
    DeliveryStateAbandonedHint => "delivery.state.abandoned.hint",
    DeliveryStateExpiredMessage => "delivery.state.expired.message",
    DeliveryStateExpiredHint => "delivery.state.expired.hint",
    DeliveryNeedsRecoveryMessage => "delivery.needs_recovery.message",
    DeliveryNeedsRecoveryHint => "delivery.needs_recovery.hint",
    DeliveryReasonNoMainMessage => "delivery.reason.no_main.message",
    DeliveryReasonNoMainHint => "delivery.reason.no_main.hint",
    DeliveryReasonUnadoptedKeyMessage => "delivery.reason.unadopted_key.message",
    DeliveryReasonUnadoptedKeyHint => "delivery.reason.unadopted_key.hint",
    DeliveryReasonNotASuccessorMessage => "delivery.reason.not_a_successor.message",
    DeliveryReasonNotASuccessorHint => "delivery.reason.not_a_successor.hint",
    DeliveryReasonOlderOrDivergedMessage => "delivery.reason.older_or_diverged.message",
    DeliveryReasonOlderOrDivergedHint => "delivery.reason.older_or_diverged.hint",
    DeliveryReasonUnrelatedMessage => "delivery.reason.unrelated.message",
    DeliveryReasonUnrelatedHint => "delivery.reason.unrelated.hint",
    DeliveryReasonBranchMissingMessage => "delivery.reason.branch_missing.message",
    DeliveryReasonBranchMissingHint => "delivery.reason.branch_missing.hint",
    DeliveryReasonNothingToDeliverMessage => "delivery.reason.nothing_to_deliver.message",
    DeliveryReasonNothingToDeliverHint => "delivery.reason.nothing_to_deliver.hint",
    DeliveryReasonDamagedArchiveMessage => "delivery.reason.damaged_archive.message",
    DeliveryReasonDamagedArchiveHint => "delivery.reason.damaged_archive.hint",
    DeliveryReasonUnknownFormatMessage => "delivery.reason.unknown_format.message",
    DeliveryReasonUnknownFormatHint => "delivery.reason.unknown_format.hint",
    DeliveryReasonFormatDiffersMessage => "delivery.reason.format_differs.message",
    DeliveryReasonFormatDiffersHint => "delivery.reason.format_differs.hint",
    DeliveryReasonMovedMessage => "delivery.reason.moved.message",
    DeliveryReasonMovedHint => "delivery.reason.moved.hint",
    DeliveryReasonExchangeFailedMessage => "delivery.reason.exchange_failed.message",
    DeliveryReasonExchangeFailedHint => "delivery.reason.exchange_failed.hint",
    DeliveryReasonVerifyFailedMessage => "delivery.reason.verify_failed.message",
    DeliveryReasonVerifyFailedHint => "delivery.reason.verify_failed.hint",
    DeliveryReasonPublicationTrustMessage => "delivery.reason.publication_trust.message",
    DeliveryReasonPublicationTrustHint => "delivery.reason.publication_trust.hint",
    DeliveryReasonTimedOutMessage => "delivery.reason.timed_out.message",
    DeliveryReasonTimedOutHint => "delivery.reason.timed_out.hint",
    DeliveryReasonCeilingMessage => "delivery.reason.ceiling.message",
    DeliveryReasonCeilingHint => "delivery.reason.ceiling.hint",
    DeliveryReasonUnavailableMessage => "delivery.reason.unavailable.message",
    DeliveryReasonUnavailableHint => "delivery.reason.unavailable.hint",
    DeliveryReasonRepositoryGoneMessage => "delivery.reason.repository_gone.message",
    DeliveryReasonRepositoryGoneHint => "delivery.reason.repository_gone.hint",
    RepoDeliveredBy => "repo.delivered_by",
    RepoProjectBranch => "repo.project_branch",
    RepoTrustedKeys => "repo.trusted_keys",
    RepoKeysCount => "repo.keys.count",
    RepoKeysNone => "repo.keys.none",
    RepoKeysUnavailable => "repo.keys.unavailable",
    RepoKeysSourceCreation => "repo.keys.source.creation",
    RepoKeysSourceCreationRecorded => "repo.keys.source.creation_recorded",
    RepoKeysSourceOperator => "repo.keys.source.operator",
    RepoKeysSourceDelivery => "repo.keys.source.delivery",
    RepoKeysSourceNotRecorded => "repo.keys.source.not_recorded",
    StageKeySlots => "stage.key.slots",
    StageKeySlotsOne => "stage.key.slots_one",
    OperatorHelpPurpose => "operator.help.purpose",
    OperatorHelpUsage => "operator.help.usage",
    OperatorHelpExitCodes => "operator.help.exit_codes",
    OperatorErrorUsage => "operator.error.usage",
    OperatorErrorRepoForm => "operator.error.repo_form",
    OperatorErrorReasonMissing => "operator.error.reason_missing",
    OperatorErrorReasonLong => "operator.error.reason_long",
    OperatorErrorReasonControl => "operator.error.reason_control",
    OperatorErrorKeyShape => "operator.error.key_shape",
    OperatorErrorKeyIdShape => "operator.error.key_id_shape",
    OperatorErrorKeyIdMismatch => "operator.error.key_id_mismatch",
    OperatorErrorRunning => "operator.error.running",
    OperatorErrorLock => "operator.error.lock",
    OperatorErrorNoDatabase => "operator.error.no_database",
    OperatorErrorDatabase => "operator.error.database",
    OperatorErrorUnknownRepo => "operator.error.unknown_repo",
    OperatorErrorNeedsRecovery => "operator.error.needs_recovery",
    OperatorErrorAlreadyTrusted => "operator.error.already_trusted",
    OperatorErrorBound => "operator.error.bound",
    OperatorErrorPrikk => "operator.error.prikk",
    OperatorErrorAdd => "operator.error.add",
    OperatorErrorVerify => "operator.error.verify",
    OperatorErrorRecord => "operator.error.record",
    OperatorErrorFiles => "operator.error.files",
    OperatorDone => "operator.done",
    OperatorDoneRecorded => "operator.done.recorded",
    OperatorStart => "operator.start",
    OperatorTokenHelpSummary => "operator.token.help.summary",
    OperatorDatabaseHelpSummary => "operator.database.help.summary",
    OperatorDatabasePreview => "operator.database.preview",
    OperatorDatabaseNothingToDo => "operator.database.nothing_to_do",
    OperatorDatabaseMigration2 => "operator.database.migration_2",
    OperatorTokenHelpUsage => "operator.token.help.usage",
    OperatorTokenHelpOutput => "operator.token.help.output",
    OperatorTokenErrorUsage => "operator.token.error.usage",
    OperatorTokenErrorAccountDisabled => "operator.token.error.account_disabled",
    OperatorTokenErrorNameMissing => "operator.token.error.name_missing",
    OperatorTokenErrorNameLong => "operator.token.error.name_long",
    OperatorTokenErrorNameUnsafe => "operator.token.error.name_unsafe",
    OperatorTokenErrorScopeMissing => "operator.token.error.scope_missing",
    OperatorTokenErrorScopeUnknown => "operator.token.error.scope_unknown",
    OperatorTokenErrorDays => "operator.token.error.days",
    OperatorTokenErrorReposTooMany => "operator.token.error.repos_too_many",
    OperatorTokenErrorReposEmpty => "operator.token.error.repos_empty",
    OperatorTokenErrorTooManyTokens => "operator.token.error.too_many_tokens",
    OperatorTokenErrorOutExists => "operator.token.error.out_exists",
    OperatorTokenErrorOutFailed => "operator.token.error.out_failed",
    OperatorTokenErrorNoToken => "operator.token.error.no_token",
    OperatorTokenDoneCreated => "operator.token.done.created",
    OperatorTokenDoneOnce => "operator.token.done.once",
    OperatorTokenDoneExpires => "operator.token.done.expires",
    OperatorTokenScopeReadOnly => "operator.token.scope.read_only",
    OperatorTokenScopeWrite => "operator.token.scope.write",
    OperatorTokenScopeFull => "operator.token.scope.full",
    OperatorTokenReposAll => "operator.token.repos.all",
    OperatorTokenReposOnly => "operator.token.repos.only",
    OperatorTokenDoneOut => "operator.token.done.out",
    OperatorTokenDoneRevoked => "operator.token.done.revoked",
    OperatorTokenListHeader => "operator.token.list.header",
    OperatorTokenListNone => "operator.token.list.none",
    OperatorTokenListNever => "operator.token.list.never",
    OperatorTokenListAll => "operator.token.list.all",
    OperatorTokenListReadOnly => "operator.token.list.read_only",
    OperatorTokenListWrite => "operator.token.list.write",
    OperatorTokenListFull => "operator.token.list.full",
    OperatorAccountHelpSummary => "operator.account.help.summary",
    OperatorAccountHelpUsage => "operator.account.help.usage",
    OperatorAccountHelpRoles => "operator.account.help.roles",
    OperatorAccountHelpPassword => "operator.account.help.password",
    OperatorTokenHelpExitCodes => "operator.token.help.exit_codes",
    OperatorAccountHelpExitCodes => "operator.account.help.exit_codes",
    OperatorAccountErrorUsage => "operator.account.error.usage",
    OperatorAccountErrorHandleShape => "operator.account.error.handle_shape",
    OperatorAccountErrorHandleUpper => "operator.account.error.handle_upper",
    OperatorAccountErrorHandleReserved => "operator.account.error.handle_reserved",
    OperatorAccountErrorHandleTaken => "operator.account.error.handle_taken",
    OperatorAccountErrorNameMissing => "operator.account.error.name_missing",
    OperatorAccountErrorNameLong => "operator.account.error.name_long",
    OperatorAccountErrorNameUnsafe => "operator.account.error.name_unsafe",
    OperatorAccountErrorPasswordShort => "operator.account.error.password_short",
    OperatorAccountErrorPasswordLong => "operator.account.error.password_long",
    OperatorAccountErrorPasswordHandle => "operator.account.error.password_handle",
    OperatorAccountErrorPasswordCommon => "operator.account.error.password_common",
    OperatorAccountErrorPasswordDiffer => "operator.account.error.password_differ",
    OperatorAccountErrorPasswordNoTerminal => "operator.account.error.password_no_terminal",
    OperatorAccountErrorPasswordFd => "operator.account.error.password_fd",
    OperatorAccountErrorPasswordEcho => "operator.account.error.password_echo",
    OperatorAccountPromptPassword => "operator.account.prompt.password",
    OperatorAccountPromptAgain => "operator.account.prompt.again",
    OperatorAccountErrorNoAccount => "operator.account.error.no_account",
    OperatorAccountErrorReasonMissing => "operator.account.error.reason_missing",
    OperatorAccountErrorAlreadyDisabled => "operator.account.error.already_disabled",
    OperatorAccountErrorNotDisabled => "operator.account.error.not_disabled",
    OperatorAccountErrorNoProvider => "operator.account.error.no_provider",
    OperatorAccountErrorOtherIssuer => "operator.account.error.other_issuer",
    OperatorAccountErrorIdentityTaken => "operator.account.error.identity_taken",
    OperatorAccountErrorNotLinked => "operator.account.error.not_linked",
    OperatorAccountErrorAlreadyLinked => "operator.account.error.already_linked",
    OperatorAccountErrorRole => "operator.account.error.role",
    OperatorAccountErrorAccountDisabled => "operator.account.error.account_disabled",
    OperatorAccountErrorLastAdmin => "operator.account.error.last_admin",
    OperatorAccountErrorNoGrant => "operator.account.error.no_grant",
    OperatorAccountErrorAlreadyRole => "operator.account.error.already_role",
    OperatorAccountErrorBusy => "operator.account.error.busy",
    OperatorAccountDoneHasPassword => "operator.account.done.has_password",
    OperatorAccountDoneNoPassword => "operator.account.done.no_password",
    OperatorAccountDoneSessionsEnded => "operator.account.done.sessions_ended",
    OperatorAccountDoneDisabled => "operator.account.done.disabled",
    OperatorAccountDoneEnabled => "operator.account.done.enabled",
    OperatorAccountDoneLinked => "operator.account.done.linked",
    OperatorAccountDoneUnlinked => "operator.account.done.unlinked",
    OperatorAccountDoneGranted => "operator.account.done.granted",
    OperatorAccountDoneRevoked => "operator.account.done.revoked",
    OperatorAccountDoneNoAdmin => "operator.account.done.no_admin",
    OperatorAccountRoleRead => "operator.account.role.read",
    OperatorAccountRoleWrite => "operator.account.role.write",
    OperatorAccountRoleMaintain => "operator.account.role.maintain",
    OperatorAccountRoleAdmin => "operator.account.role.admin",
    OperatorAccountWarnSoleAdmin => "operator.account.warn.sole_admin",
    OperatorAccountWarnSoleAdminMore => "operator.account.warn.sole_admin_more",
    OperatorAccountListHeader => "operator.account.list.header",
    OperatorAccountListActive => "operator.account.list.active",
    OperatorAccountListDisabled => "operator.account.list.disabled",
    OperatorAccountListYes => "operator.account.list.yes",
    OperatorAccountListNo => "operator.account.list.no",
    OperatorAccountListNone => "operator.account.list.none",
    OperatorAccountListMore => "operator.account.list.more",
    OperatorAccountCheckNone => "operator.account.check.none",
    OperatorAccountCheckExplain => "operator.account.check.explain",
    OperatorAccountCheckExplainKeys => "operator.account.check.explain_keys",
    OperatorAccountCheckGroup => "operator.account.check.group",
    OperatorAccountCheckMore => "operator.account.check.more",
    OperatorAccountShowHandle => "operator.account.show.handle",
    OperatorAccountShowName => "operator.account.show.name",
    OperatorAccountShowState => "operator.account.show.state",
    OperatorAccountShowDisabled => "operator.account.show.disabled",
    OperatorAccountShowCreated => "operator.account.show.created",
    OperatorAccountShowPassword => "operator.account.show.password",
    OperatorAccountShowPasswordChanged => "operator.account.show.password_changed",
    OperatorAccountShowIdentities => "operator.account.show.identities",
    OperatorAccountShowRoles => "operator.account.show.roles",
    OperatorAccountShowRolesNone => "operator.account.show.roles_none",
    OperatorAccountShowRolesMore => "operator.account.show.roles_more",
    OperatorAccountShowOwner => "operator.account.show.owner",
    OperatorAccountShowEvents => "operator.account.show.events",
    OperatorAccountShowEventsNone => "operator.account.show.events_none",
    OperatorAccountShowEventLine => "operator.account.show.event_line",
    AccountBySelf => "account.by.self",
    AccountByOperator => "account.by.operator",
    AccountByProvider => "account.by.provider",
    AccountEventCreated => "account.event.created",
    AccountEventPasswordSet => "account.event.password_set",
    AccountEventPasswordChanged => "account.event.password_changed",
    AccountEventSignInsEnded => "account.event.sign_ins_ended",
    AccountEventThen => "account.event.then",
    AccountEventIdentityLinked => "account.event.identity_linked",
    AccountEventIdentityUnlinked => "account.event.identity_unlinked",
    AccountEventPlainIdentityLinked => "account.event.plain.identity_linked",
    AccountEventPlainIdentityUnlinked => "account.event.plain.identity_unlinked",
    AccountEventTokenCreated => "account.event.token_created",
    AccountEventTokenRevoked => "account.event.token_revoked",
    AccountEventPlainTokenCreated => "account.event.plain.token_created",
    AccountEventPlainTokenRevoked => "account.event.plain.token_revoked",
    AccountEventTokenRepositories => "account.event.token_repositories",
    AccountEventTokenRepositoriesAll => "account.event.token_repositories_all",
    AccountEventSessionEnded => "account.event.session_ended",
    AccountEventRoleGranted => "account.event.role_granted",
    AccountEventRoleRevoked => "account.event.role_revoked",
    AccountEventPlainRoleGranted => "account.event.plain.role_granted",
    AccountEventPlainRoleRevoked => "account.event.plain.role_revoked",
    AccountEventRoleRead => "account.event.role.read",
    AccountEventRoleWrite => "account.event.role.write",
    AccountEventRoleMaintain => "account.event.role.maintain",
    AccountEventRoleAdmin => "account.event.role.admin",
    AccountEventDisabled => "account.event.disabled",
    AccountEventPlainDisabled => "account.event.plain.disabled",
    AccountEventEnabled => "account.event.enabled",
    AccountEventSignedInNewMethod => "account.event.signed_in_new_method",
    ProviderErrorAllowPrivateValue => "provider.error.allow_private_value",
    ProviderErrorAllowPrivateNoProvider => "provider.error.allow_private_no_provider",
    ProviderErrorIssuerHost => "provider.error.issuer_host",
    ProviderErrorSessionHours => "provider.error.session_hours",
    ProviderLineAllowPrivate => "provider.line.allow_private",
    ProviderLineSessionHours => "provider.line.session_hours",
    ProviderLineOldSignInsEnded => "provider.line.old_sign_ins_ended",
    ProviderLineRewriteBegin => "provider.line.rewrite_begin",
    ProviderLineRewriteEnd => "provider.line.rewrite_end",
    ProviderLineRewriteUnfinished => "provider.line.rewrite_unfinished",
    ProviderLineRewriteNoRoom => "provider.line.rewrite_no_room",
    ProviderLineSchemaMigrated => "provider.line.schema_migrated",
    ProviderLineSchemaTooNew => "provider.line.schema_too_new",
    ProviderLineSchemaNoRoom => "provider.line.schema_no_room",
    ProviderLineSchemaBusy => "provider.line.schema_busy",
    ProviderLineSchemaNeedsUpgrade => "provider.line.schema_needs_upgrade",
    ProviderLineLocalPasswordsOff => "provider.line.local_passwords_off",
    ProviderErrorLocalPasswordsValue => "provider.error.local_passwords_value",
    ProviderErrorLocalPasswordsNoProvider => "provider.error.local_passwords_no_provider",
    LoginPasswordsOff => "login.passwords_off",
    OperatorAccountNotePasswordsOff => "operator.account.note.passwords_off",
    OperatorAccountCheckReserved => "operator.account.check.reserved",
    LayoutAccount => "layout.account",
    PageAccountBrowserTitle => "page.account_browser.title",
    PageAccountBrowserHeading => "page.account_browser.heading",
    PageAccountBrowserBody => "page.account_browser.body",
    AccountTitle => "account.title",
    AccountHeading => "account.heading",
    AccountNav => "account.nav",
    AccountNavOverview => "account.nav.overview",
    AccountHandle => "account.handle",
    AccountName => "account.name",
    AccountState => "account.state",
    AccountPassword => "account.password",
    AccountProvider => "account.provider",
    AccountNavTokens => "account.nav.tokens",
    TokensTitle => "tokens.title",
    TokensHeading => "tokens.heading",
    TokensIntro => "tokens.intro",
    TokensListHeading => "tokens.list.heading",
    TokensListNone => "tokens.list.none",
    TokensColName => "tokens.col.name",
    TokensColScope => "tokens.col.scope",
    TokensColCreated => "tokens.col.created",
    TokensColUsed => "tokens.col.used",
    TokensColExpires => "tokens.col.expires",
    TokensColAction => "tokens.col.action",
    TokensUsedAbout => "tokens.used",
    TokensNever => "tokens.never",
    TokensRevoke => "tokens.revoke",
    TokensRevokeNamed => "tokens.revoke_named",
    TokensCreateHeading => "tokens.create.heading",
    TokensName => "tokens.name",
    TokensNameHint => "tokens.name.hint",
    TokensScope => "tokens.scope",
    TokensScopeFullDeliver => "tokens.scope.full_deliver",
    TokensDays => "tokens.days",
    TokensDaysHint => "tokens.days.hint",
    TokensCreate => "tokens.create",
    TokensErrorHeading => "tokens.error.heading",
    TokensErrorNameEmpty => "tokens.error.name_empty",
    TokensErrorNameLong => "tokens.error.name_long",
    TokensErrorNameUnsafe => "tokens.error.name_unsafe",
    TokenErrorNameTaken => "token.error.name_taken",
    TokensErrorScope => "tokens.error.scope",
    TokensErrorDays => "tokens.error.days",
    TokensErrorTooMany => "tokens.error.too_many",
    TokensErrorRate => "tokens.error.rate",
    TokensMadeHeading => "tokens.made.heading",
    TokensMadeLabel => "tokens.made.label",
    TokensMadeOnce => "tokens.made.once",
    TokensMadeSummary => "tokens.made.summary",
    TokensRecent => "tokens.recent",
    TokensRecentLink => "tokens.recent.link",
    TokensKept => "tokens.kept",
    AccountNavPassword => "account.nav.password",
    PasswordTitle => "password.title",
    PasswordHeading => "password.heading",
    PasswordIntro => "password.intro",
    PasswordCurrent => "password.current",
    PasswordNew => "password.new",
    PasswordNewHint => "password.new.hint",
    PasswordAgain => "password.again",
    PasswordSubmit => "password.submit",
    PasswordErrorHeading => "password.error.heading",
    PasswordErrorCurrent => "password.error.current",
    PasswordErrorDiffer => "password.error.differ",
    PasswordErrorShort => "password.error.short",
    PasswordErrorLong => "password.error.long",
    PasswordErrorHandle => "password.error.handle",
    PasswordErrorCommon => "password.error.common",
    PasswordErrorRate => "password.error.rate",
    PasswordDoneHeading => "password.done.heading",
    PasswordDone => "password.done",
    PasswordNaOff => "password.na.off",
    PasswordNaNone => "password.na.none",
    AccountNavSignIns => "account.nav.sign_ins",
    SigninsTitle => "signins.title",
    SigninsHeading => "signins.heading",
    SigninsIntro => "signins.intro",
    SigninsListHeading => "signins.list.heading",
    SigninsColStarted => "signins.col.started",
    SigninsColUsed => "signins.col.used",
    SigninsColEnds => "signins.col.ends",
    SigninsColAction => "signins.col.action",
    SigninsUsed => "signins.used",
    SigninsThis => "signins.this",
    SigninsEnd => "signins.end",
    SigninsEndNamed => "signins.end_named",
    SigninsEndOthers => "signins.end_others",
    SigninsOthersNone => "signins.others.none",
    AccountNavLog => "account.nav.log",
    LogTitle => "log.title",
    LogHeading => "log.heading",
    LogIntro => "log.intro",
    LogListHeading => "log.list.heading",
    LogColWhen => "log.col.when",
    LogColWhat => "log.col.what",
    LogColWho => "log.col.who",
    LogNone => "log.none",
    LogOlder => "log.older",
    HopTitle => "hop.title",
    HopHeading => "hop.heading",
    HopSentence => "hop.sentence",
    HopContinue => "hop.continue",
}

/// Marks a response whose text depends on the caller's language, so that the response-policy layer adds
/// `Vary: Accept-Language` and `Content-Language` (a response extension).
#[derive(Clone, Copy, Debug)]
pub struct LanguageVaries;

/// The cookie that carries the visitor's language code (and nothing else): `SameSite=Lax`, not `HttpOnly`
/// (nothing secret), a year long. The footer switcher (`POST /lang`) sets it.
pub const LANG_COOKIE: &str = "planeter_lang";

/// A `Set-Cookie` value for the language cookie.
pub fn lang_cookie(tag: &str) -> String {
    format!("{LANG_COOKIE}={tag}; Path=/; Max-Age=31536000; Secure; SameSite=Lax")
}

/// The page language for a request: the language cookie, else `Accept-Language`, else English.
pub fn negotiate_from_headers(headers: &axum::http::HeaderMap) -> Lang {
    let accept = headers
        .get(axum::http::header::ACCEPT_LANGUAGE)
        .and_then(|v| v.to_str().ok());
    let cookie = crate::cookies::get_cookie(headers, LANG_COOKIE);
    Lang::negotiate(accept, cookie.as_deref())
}

/// A typed value for a placeholder. Text, code and muted slots are HTML-escaped; a link is an escaped label
/// plus an `href` the **code** supplies (a path starting `/`, or an `http(s)` URL; anything else renders as
/// the label alone). There is no way to hand the catalog's output raw markup.
#[derive(Clone, Debug)]
pub enum Slot {
    Text(String),
    Code(String),
    Muted(String),
    Link { label: String, href: String },
}

fn escape_into(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
}

fn href_ok(href: &str) -> bool {
    let local = href.starts_with('/') && !href.starts_with("//") && !href.starts_with("/\\");
    let remote = href.starts_with("https://") || href.starts_with("http://");
    (local || remote) && !href.chars().any(|c| c.is_control() || c.is_whitespace())
}

impl Slot {
    fn plain(&self) -> &str {
        match self {
            Slot::Text(s) | Slot::Code(s) | Slot::Muted(s) => s,
            Slot::Link { label, .. } => label,
        }
    }
    fn html_into(&self, out: &mut String) {
        match self {
            Slot::Text(s) => escape_into(out, s),
            Slot::Code(s) => {
                out.push_str("<code>");
                escape_into(out, s);
                out.push_str("</code>");
            }
            Slot::Muted(s) => {
                out.push_str("<span class=\"muted\">");
                escape_into(out, s);
                out.push_str("</span>");
            }
            Slot::Link { label, href } if href_ok(href) => {
                out.push_str("<a href=\"");
                escape_into(out, href);
                out.push_str("\">");
                escape_into(out, label);
                out.push_str("</a>");
            }
            Slot::Link { label, .. } => escape_into(out, label),
        }
    }
}

/// Markup this module built from escaped parts: askama renders it as is. Only [`Msg::html`] makes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rich(String);

impl Rich {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl fmt::Display for Rich {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl HtmlSafe for Rich {}

/// A message being filled in.
#[derive(Clone, Debug)]
pub struct Msg {
    lang: Lang,
    key: Key,
    args: Vec<(&'static str, Slot)>,
    count: Option<u64>,
}

impl Msg {
    /// A plain-text placeholder.
    #[must_use]
    pub fn with(mut self, name: &'static str, value: impl ToString) -> Msg {
        self.args.push((name, Slot::Text(value.to_string())));
        self
    }
    /// A placeholder shown as code.
    #[must_use]
    pub fn code(mut self, name: &'static str, value: impl ToString) -> Msg {
        self.args.push((name, Slot::Code(value.to_string())));
        self
    }
    /// A placeholder shown in the muted style.
    #[must_use]
    pub fn muted(mut self, name: &'static str, value: impl ToString) -> Msg {
        self.args.push((name, Slot::Muted(value.to_string())));
        self
    }
    /// A placeholder that is a link: the label is text, the `href` comes from code.
    #[must_use]
    pub fn link(mut self, name: &'static str, label: impl ToString, href: impl ToString) -> Msg {
        self.args.push((
            name,
            Slot::Link {
                label: label.to_string(),
                href: href.to_string(),
            },
        ));
        self
    }
    /// The product name as `{product}`.
    #[must_use]
    pub fn product(self) -> Msg {
        self.with("product", PRODUCT)
    }
    /// A count: picks the plural form for the language and fills `{count}` with the grouped number.
    #[must_use]
    pub fn n(mut self, n: u64) -> Msg {
        self.count = Some(n);
        self.args.push(("count", Slot::Text(self.lang.number(n))));
        self
    }

    fn template(&self) -> String {
        match self.lang.entry(self.key) {
            Some(e) => match self.count.map(|n| (self.lang.source(self.key).plural)(n)) {
                Some(category) => e.text_for(category).to_owned(),
                None => e.other().to_owned(),
            },
            None => {
                // Never a crash, never a silent fallback to another language: a visible marker, logged.
                eprintln!(
                    "planeter: the message {} is missing in the {} catalog",
                    self.key.id(),
                    self.lang.tag()
                );
                format!("[{}]", self.key.id())
            }
        }
    }

    fn render(&self, html: bool) -> String {
        let text = self.template();
        let mut out = String::with_capacity(text.len() + 16);
        let mut rest = text.as_str();
        let literal = |out: &mut String, s: &str| {
            if html {
                escape_into(out, s)
            } else {
                out.push_str(s)
            }
        };
        while let Some(i) = rest.find('{') {
            literal(&mut out, &rest[..i]);
            let Some(j) = rest[i..].find('}') else {
                literal(&mut out, &rest[i..]);
                rest = "";
                break;
            };
            let name = &rest[i + 1..i + j];
            match self.args.iter().find(|(k, _)| *k == name) {
                Some((_, slot)) if html => slot.html_into(&mut out),
                Some((_, slot)) => out.push_str(slot.plain()),
                // An unfilled placeholder stays visible (and the tests catch it).
                None => literal(&mut out, &rest[i..=i + j]),
            }
            rest = &rest[i + j + 1..];
        }
        literal(&mut out, rest);
        out
    }

    /// The message as plain text (API bodies, `<title>`, attributes).
    pub fn text(&self) -> String {
        self.render(false)
    }

    /// The message as HTML made of escaped parts and the typed slots.
    pub fn html(&self) -> Rich {
        Rich(self.render(true))
    }
}

impl fmt::Display for Msg {
    /// Plain text: askama escapes it on output.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text())
    }
}

/// What a page holds: its language, and a builder per message.
#[derive(Clone, Copy, Debug)]
pub struct T {
    pub lang: Lang,
}

impl T {
    pub fn new(lang: Lang) -> T {
        T { lang }
    }
    /// The message `key` being filled in.
    pub fn msg(&self, key: Key) -> Msg {
        Msg {
            lang: self.lang,
            key,
            args: Vec::new(),
            count: None,
        }
    }
    /// A message with no placeholders, as plain text.
    pub fn get(&self, key: Key) -> String {
        self.msg(key).text()
    }
    /// A title: the message with `{product}` filled and extra named values.
    pub fn title(&self, key: Key, values: &[(&'static str, &str)]) -> String {
        let mut m = self.msg(key).product();
        for (k, v) in values {
            m = m.with(k, v);
        }
        m.text()
    }
    pub fn lang_tag(&self) -> &'static str {
        self.lang.tag()
    }
    /// Whether the switcher is a menu: with four languages or more the buttons would not fit a line of the footer, so they sit in one
    /// `<details>` "Language"; with up to three they are inline buttons.
    pub fn language_menu(&self) -> bool {
        self.languages().len() > 3
    }

    /// The languages the switcher offers (every language this process can serve), the page's marked current.
    pub fn languages(&self) -> Vec<LangChoice> {
        available()
            .into_iter()
            .map(|d| LangChoice {
                tag: d.tag,
                endonym: d.endonym,
                current: d.tag == self.lang.tag(),
            })
            .collect()
    }
    /// Where the switcher sends the visitor back to: the path of the page being rendered (see
    /// [`crate::lang_switch`]), `/` when there is none.
    pub fn switch_back(&self) -> String {
        crate::lang_switch::back()
    }
    pub fn dir(&self) -> &'static str {
        self.lang.dir()
    }
    pub fn product(&self) -> &'static str {
        PRODUCT
    }
    /// The running version, for the page footer: a number, not a translatable word.
    pub fn version(&self) -> &'static str {
        env!("CARGO_PKG_VERSION")
    }
    /// A size with the unit from the catalog (`223 B`, `2.0 KiB`, `5.0 MiB`).
    pub fn size(&self, bytes: u64) -> String {
        const KIB: u64 = 1024;
        let (key, divisor) = match bytes {
            0..KIB => {
                return self
                    .msg(Key::SizeBytes)
                    .with("value", self.lang.number(bytes))
                    .text();
            }
            b if b < KIB * KIB => (Key::SizeKib, KIB),
            b if b < KIB * KIB * KIB => (Key::SizeMib, KIB * KIB),
            _ => (Key::SizeGib, KIB * KIB * KIB),
        };
        let tenths = (bytes as u128 * 10 + divisor as u128 / 2) / divisor as u128;
        let value = format!(
            "{}{}{}",
            self.lang.number((tenths / 10) as u64),
            self.lang.0.decimal_separator,
            tenths % 10
        );
        self.msg(key).with("value", value).text()
    }
}

/// The completeness and consistency checks of RFC 012 D-5 over `langs` (English first; the other languages are compared with it):
/// every key in every language, no key a catalog has and the enum does not, no duplicates, the same placeholder names everywhere,
/// exactly the plural forms each language declares, no markup, entity or URL in any message, and the English-only list.
pub fn audit(langs: &[&'static LangDef]) -> Vec<Problem> {
    let catalogs: Vec<planeter_i18n::Catalog<'_>> = langs
        .iter()
        .map(|d| planeter_i18n::Catalog {
            lang: d.lang,
            entries: d.entries,
        })
        .collect();
    let keys: Vec<&'static str> = Key::ALL.iter().map(|k| k.id()).collect();
    planeter_i18n::audit(&catalogs, &keys, english_only_keys())
}
