//! The messages of `planeter-client`, over **every language of the registry** (RFC 004 part 9 T4; handoff `language-registry-handoff-v1`
//! T6, T9): each registered language has a catalog here, the catalogs hold exactly the keys the program names with the same
//! placeholders, the language's own rules (`crates/planeter-web/tests/i18n/<tag>.rules`: the retired words, the forbidden terms, the
//! style conventions, the wording that must stay — one set of rules for both programs) hold for the program's sentences, no markup or
//! colour is in a sentence, and the language choice follows `--lang`, then `LC_ALL`, `LC_MESSAGES`, `LANG`.

use std::collections::BTreeSet;
use std::path::PathBuf;

use planeter_client::catalog::{
    CATALOGS, Key, Lang, baseline_text, placeholders, raw, size, t, unreviewed_count,
};
use planeter_i18n::languages::{LANGUAGES, check_registry};
use planeter_i18n::rules::{self, Program};

fn rules_text(tag: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planeter-web/tests/i18n")
        .join(format!("{tag}.rules"));
    std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!("the language `{tag}` has no rules file: add {} — docs/messages-and-languages.md, \"Adding a language\"", path.display())
    })
}

fn rules_for(tag: &str) -> Vec<rules::Rule> {
    let source = planeter_i18n::languages::source().tag;
    let mut all = Vec::new();
    for t in if tag == source {
        vec![tag]
    } else {
        vec![source, tag]
    } {
        all.extend(rules::parse(&rules_text(t)).unwrap_or_else(|e| panic!("{t}.rules: {e}")));
    }
    all
}

fn other() -> Lang {
    Lang::shipped()
        .into_iter()
        .find(|l| *l != Lang::SOURCE)
        .expect("a language besides the source ships")
}

#[test]
fn the_registry_and_this_programs_catalogs_are_the_same_list() {
    let registry: Vec<&str> = LANGUAGES.iter().map(|l| l.tag).collect();
    let catalogs: Vec<&str> = CATALOGS.iter().map(|d| d.tag).collect();
    assert_eq!(catalogs, registry);
    for (def, lang) in CATALOGS.iter().zip(LANGUAGES) {
        assert!(std::ptr::eq(def.lang, *lang), "{}", def.tag);
    }
    assert_eq!(check_registry(LANGUAGES), Vec::<String>::new());
}

#[test]
fn every_key_has_a_message_in_every_language_with_the_same_placeholders_and_no_stray_one() {
    let want: Vec<&'static str> = Key::ALL.iter().map(|k| k.id()).collect();
    let catalogs: Vec<planeter_i18n::Catalog<'_>> = CATALOGS.iter().map(|d| d.catalog()).collect();
    assert_eq!(
        planeter_i18n::audit_with(
            &catalogs,
            &want,
            &[],
            // A counted message (`{count}`) has exactly the forms its language declares, and `{count}` in each; any other has `other` only.
            planeter_i18n::Options {
                forbid_markup: false,
                plurals: true
            }
        ),
        vec![]
    );
    let set: BTreeSet<&str> = want.iter().copied().collect();
    for lang in Lang::all() {
        let ids: Vec<&str> = lang.entries().iter().map(|e| e.key).collect();
        assert_eq!(
            ids.len(),
            ids.iter().copied().collect::<BTreeSet<_>>().len(),
            "{}: a key is listed twice",
            lang.tag()
        );
        assert_eq!(
            ids.iter().copied().collect::<BTreeSet<_>>(),
            set,
            "{}: the table and the keys differ",
            lang.tag()
        );
    }
    for key in Key::ALL {
        let mut a = placeholders(raw(Lang::SOURCE, *key).unwrap());
        for lang in Lang::all() {
            let mut b = placeholders(raw(lang, *key).unwrap());
            let mut a2 = a.clone();
            a2.sort_unstable();
            a2.dedup();
            b.sort_unstable();
            b.dedup();
            assert_eq!(a2, b, "`{}` in {}", key.id(), lang.tag());
        }
        a.clear();
    }
}

#[test]
fn the_rules_of_each_language_hold_for_the_programs_sentences_and_are_shown_able_to_fail() {
    for def in CATALOGS.iter().copied() {
        let rules = rules_for(def.tag);
        let report = rules::check(&rules, Program::Client, def.tag, def.entries, &[]);
        assert_eq!(report.problems, Vec::<String>::new(), "{}", def.tag);
        // The wording that must stay names keys that exist in this program.
        if !def.is_source() {
            for key in rules::required_keys(&rules, Program::Client) {
                assert!(
                    def.entries.iter().any(|e| e.key == key),
                    "{}: the rules name `{key}`, which the catalog lacks",
                    def.tag
                );
            }
        }
    }
    // A planted retired word is found in the source language and in another one.
    for def in CATALOGS.iter().copied() {
        let mut entries = def.entries.to_vec();
        entries.push(planeter_i18n::msg(
            "planted.key",
            "The work was sealed in the history.",
        ));
        let report = rules::check(&rules_for(def.tag), Program::Client, def.tag, &entries, &[]);
        assert!(
            report
                .problems
                .iter()
                .any(|p| p.contains("`planted.key`") && p.contains("sealed")),
            "{}: {:?}",
            def.tag,
            report.problems
        );
    }
    // ... and the flag `--no-adopt` is let through.
    let mut entries = Lang::SOURCE.entries().to_vec();
    entries.push(planeter_i18n::msg(
        "planted.key",
        "Use --no-adopt to trust nothing.",
    ));
    assert_eq!(
        rules::check(&rules_for("en"), Program::Client, "en", &entries, &[]).problems,
        Vec::<String>::new()
    );
}

#[test]
fn no_message_carries_markup_or_colour() {
    for lang in Lang::all() {
        for e in lang.entries() {
            let text = e.other();
            assert!(
                !text.contains('\u{1b}'),
                "{} `{}`: an escape sequence",
                lang.tag(),
                e.key
            );
            assert!(
                !text.contains("<b>") && !text.contains("</") && !text.contains("<a "),
                "{} `{}`: markup",
                lang.tag(),
                e.key
            );
        }
    }
}

#[test]
fn a_sentence_the_person_reads_ends_like_a_sentence() {
    // Help texts, progress lines, the key prompts and the delivery prompt are not single sentences; every other English message ends with a full stop,
    // a question mark, a colon or an ellipsis.
    let exempt = |id: &str| {
        id.starts_with("help.")
            || id.starts_with("progress.")
            || id == "version.line"
            // the question `Deliver it? [y/N] ` is a prompt, like the key prompts
            || id == "deliver.prompt"
    };
    for e in Lang::SOURCE.entries().iter().filter(|e| !exempt(e.key)) {
        let last = e.other().trim_end().chars().last().unwrap();
        assert!(
            matches!(last, '.' | '…' | ':' | '?' | '}'),
            "`{}` ends with {last:?}: {}",
            e.key,
            e.other()
        );
    }
}

#[test]
fn a_filled_message_has_no_placeholder_left_and_a_missing_key_is_a_visible_marker() {
    let line = t(Lang::SOURCE, Key::ProposeDoneNew)
        .with("id", "c-123")
        .with("revision", 1)
        .with("url", "https://forge.example/alice/app/proposals/c-123")
        .text();
    assert!(!line.contains('{'), "{line}");
    assert!(
        line.contains("held for review") && line.contains("no branch has changed"),
        "{line}"
    );
    // An unfilled placeholder stays visible (it is the caller's bug, not a silent blank).
    assert!(t(Lang::SOURCE, Key::ProposeDoneNew).text().contains("{id}"));
}

#[test]
fn the_language_is_the_flag_then_the_environment_and_the_source_language_when_neither_names_a_shipped_one()
 {
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |name: &str| {
            pairs
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| (*v).to_owned())
        }
    };
    let other = other();
    let tag: &'static str = other.tag();
    let locale =
        |name: &'static str, region: &'static str| -> &'static [(&'static str, &'static str)] {
            Box::leak(
                vec![(
                    name,
                    Box::leak(format!("{tag}_{region}.UTF-8").into_boxed_str()) as &'static str,
                )]
                .into_boxed_slice(),
            )
        };
    assert_eq!(Lang::from_environment(env(&[])), Lang::SOURCE);
    // A shipped language is chosen from any of the three variables, the first one set deciding.
    for name in ["LANG", "LC_MESSAGES", "LC_ALL"] {
        assert_eq!(
            Lang::from_environment(env(locale(name, "XX"))),
            other,
            "{name}"
        );
    }
    let both: &'static [(&'static str, &'static str)] = Box::leak(
        vec![
            (
                "LC_ALL",
                Box::leak(format!("{tag}_XX").into_boxed_str()) as &'static str,
            ),
            ("LANG", "en_US.UTF-8"),
        ]
        .into_boxed_slice(),
    );
    assert_eq!(Lang::from_environment(env(both)), other);
    let swapped: &'static [(&'static str, &'static str)] = Box::leak(
        vec![
            ("LC_ALL", "en_US.UTF-8"),
            (
                "LANG",
                Box::leak(format!("{tag}_XX").into_boxed_str()) as &'static str,
            ),
        ]
        .into_boxed_slice(),
    );
    assert_eq!(Lang::from_environment(env(swapped)), Lang::SOURCE);
    let skipped: &'static [(&'static str, &'static str)] = Box::leak(
        vec![
            ("LC_ALL", ""),
            (
                "LANG",
                Box::leak(format!("{tag}_XX").into_boxed_str()) as &'static str,
            ),
        ]
        .into_boxed_slice(),
    );
    assert_eq!(
        Lang::from_environment(env(skipped)),
        other,
        "an empty variable is skipped"
    );
    // Anything else is the source language: another language, the C locale, a name that only starts like a tag.
    for none in ["C", "POSIX", "fr_FR.UTF-8", "jam_XX", "de"] {
        let pairs: &'static [(&'static str, &'static str)] =
            Box::leak(vec![("LANG", none)].into_boxed_slice());
        assert_eq!(Lang::from_environment(env(pairs)), Lang::SOURCE, "{none}");
    }
    // --lang is the flag's own function; it matches a shipped tag as a BCP 47 tag and always wins over the environment.
    assert_eq!(Lang::from_flag(tag), Some(other));
    assert_eq!(Lang::from_flag(&format!("{tag}-XX")), Some(other));
    assert_eq!(
        Lang::from_flag(&Lang::SOURCE.tag().to_uppercase()),
        Some(Lang::SOURCE)
    );
    assert_eq!(Lang::from_flag("zz"), None);
}

#[test]
fn sizes_are_written_for_a_person() {
    assert_eq!(size(12), "12 B");
    assert_eq!(size(1536), "1.5 KiB");
    assert_eq!(size(5 << 20), "5.0 MiB");
    assert_eq!(size(3 << 30), "3.0 GiB");
}

#[test]
fn the_help_and_the_refusal_of_a_wrong_language_name_the_shipped_languages_from_the_registry() {
    let tags = Lang::shipped_tags("|");
    assert!(
        tags.split('|').count() >= 2 && tags.split('|').next() == Some(Lang::SOURCE.tag()),
        "{tags}"
    );
    for lang in Lang::shipped() {
        let help = t(lang, Key::HelpMain).with("languages", &tags).text();
        assert!(
            help.contains(&format!("--lang {tags}")),
            "{}: {help}",
            lang.tag()
        );
        assert!(!help.contains('{'), "{}: {help}", lang.tag());
        let bad = t(lang, Key::UsageBadLang)
            .with("value", "zz")
            .with("languages", Lang::shipped_tags(", "))
            .text();
        for tag in Lang::shipped().iter().map(|l| l.tag()) {
            assert!(bad.contains(tag), "{}: {bad}", lang.tag());
        }
    }
}

#[test]
fn a_signed_off_language_has_the_messages_as_signed_and_the_program_counts_what_is_newer() {
    for def in CATALOGS.iter().copied().filter(|d| d.sign_off().is_some()) {
        let text = baseline_text(def.tag).unwrap_or_else(|| {
            panic!(
                "{}: signed off without a baseline file (locales/{}.signed)",
                def.tag, def.tag
            )
        });
        let baseline = planeter_i18n::baseline::parse(text).unwrap();
        assert!(!baseline.is_empty());
        let n = unreviewed_count(def.tag).expect("a count");
        assert_eq!(
            n,
            planeter_i18n::baseline::unreviewed_count(def.entries, &baseline)
        );
    }
    assert!(unreviewed_count("en").is_none());
}

/// The names a count goes by.
const COUNT_NAMES: [&str; 3] = ["count", "seconds", "minutes"];

/// Every message of the client that carries a count (found by its `{count}`, `{seconds}` or `{minutes}` placeholder, never listed by hand for the search), with
/// its English singular and plural. A new counted message is a failure of this test until it is listed, with its forms.
const COUNTED: [(&str, &str, &str); 16] = [
    (
        "server.rate_limited",
        "The server is asked too often from here. Wait {seconds} second, then try again.",
        "The server is asked too often from here. Wait {seconds} seconds, then try again.",
    ),
    (
        "server.busy",
        "The server is busy. Wait {seconds} second, then run the same command again.",
        "The server is busy. Wait {seconds} seconds, then run the same command again.",
    ),
    (
        "deliver.still_working",
        "Still working… {seconds} second so far.",
        "Still working… {seconds} seconds so far.",
    ),
    (
        "deliver.wait_over",
        "The delivery is still going after {minutes} minute. It continues on the server; look at it here: {url}",
        "The delivery is still going after {minutes} minutes. It continues on the server; look at it here: {url}",
    ),
    (
        "propose.step.declare",
        "{count} patch is new, on top of {base}.",
        "{count} patches are new, on top of {base}.",
    ),
    (
        "propose.dry_run",
        "Dry run: nothing was sent. This would propose {count} patch ({size}) on top of {base} to {url}.",
        "Dry run: nothing was sent. This would propose {count} patches ({size}) on top of {base} to {url}.",
    ),
    (
        "propose.quota.open_proposals",
        "You have {count} open proposal in this repository, and this server allows {limit}.",
        "You have {count} open proposals in this repository, and this server allows {limit}.",
    ),
    (
        "propose.quota.revisions",
        "This proposal has {count} revision, and one proposal can hold {limit}.",
        "This proposal has {count} revisions, and one proposal can hold {limit}.",
    ),
    (
        "propose.too_many_objects",
        "Your work has {count} new patch, and this server takes at most {limit} at once. Send it in smaller pieces, or ask the person who runs the server to raise the limit.",
        "Your work has {count} new patches, and this server takes at most {limit} at once. Send it in smaller pieces, or ask the person who runs the server to raise the limit.",
    ),
    (
        "clone.keys.header",
        "This repository carries {count} maintainer key. Only a key you type here is trusted; a key you skip trusts nobody.",
        "This repository carries {count} maintainer keys. Only the keys you type here are trusted; a key you skip trusts nobody.",
    ),
    // No wording varies with the count: both forms are the same text.
    (
        "clone.key.show",
        "Key {number} of {count}:\n  {key}",
        "Key {number} of {count}:\n  {key}",
    ),
    (
        "clone.done",
        "Cloned {name} into {dir}. {trusted} of {count} key is trusted.",
        "Cloned {name} into {dir}. {trusted} of {count} keys are trusted.",
    ),
    (
        "deliver.report.adds",
        "Your delivery adds {count} change to this repository's history.",
        "Your delivery adds {count} changes to this repository's history.",
    ),
    (
        "deliver.report.stay",
        "Open proposal that stays as it is: {count} ({list}).",
        "Open proposals that stay as they are: {count} ({list}).",
    ),
    (
        "deliver.report.land",
        "Proposal whose work is already in your branch, so it will show as landed: {count} ({list}).",
        "Proposals whose work is already in your branch, so they will show as landed: {count} ({list}).",
    ),
    (
        "deliver.report.cannot_keep",
        "Proposal that cannot be kept, because its files were removed: {count} ({list}).",
        "Proposals that cannot be kept, because their files were removed: {count} ({list}).",
    ),
];

fn key_of(id: &str) -> Key {
    *Key::ALL
        .iter()
        .find(|k| k.id() == id)
        .unwrap_or_else(|| panic!("no key `{id}`"))
}

/// Fill every placeholder of a message with a plain word, so that the sentence can be compared whole.
fn filled(lang: Lang, id: &str, n: usize) -> String {
    let mut m = t(lang, key_of(id)).n(n);
    for name in placeholders(raw(Lang::SOURCE, key_of(id)).unwrap()) {
        if COUNT_NAMES[1..].contains(&name) {
            m = m.with(Box::leak(name.to_owned().into_boxed_str()), n);
        } else if name != "count" {
            m = m.with(
                Box::leak(name.to_owned().into_boxed_str()),
                format!("<{name}>"),
            );
        }
    }
    m.text()
}

#[test]
fn the_counted_messages_are_exactly_the_ones_with_a_count_and_each_has_its_forms() {
    let found: BTreeSet<&str> = Lang::SOURCE
        .entries()
        .iter()
        .filter(|e| {
            e.forms()
                .any(|(_, text)| placeholders(text).iter().any(|p| COUNT_NAMES.contains(p)))
        })
        .map(|e| e.key)
        .collect();
    let listed: BTreeSet<&str> = COUNTED.iter().map(|(k, _, _)| *k).collect();
    assert_eq!(
        found, listed,
        "the counted messages and this test's list differ"
    );
    for (id, one, other) in COUNTED {
        let entry = Lang::SOURCE.entries().iter().find(|e| e.key == id).unwrap();
        assert_eq!(
            entry.form(planeter_i18n::plural::Category::One),
            Some(one),
            "{id}"
        );
        assert_eq!(entry.other(), other, "{id}");
        // Japanese has one form for every count.
        let ja = other_language_entry(id);
        assert_eq!(ja.forms().count(), 1, "{id} in Japanese");
    }
}

fn other_language_entry(id: &str) -> planeter_i18n::Entry {
    *other().entries().iter().find(|e| e.key == id).unwrap()
}

#[test]
fn a_counted_message_reads_right_at_0_1_2_and_a_large_number_in_english_and_at_1_and_2_in_japanese()
{
    for (id, one, other_form) in COUNTED {
        let fill = |template: &str, n: usize| {
            let mut s = template.to_owned();
            for name in COUNT_NAMES {
                s = s.replace(&format!("{{{name}}}"), &n.to_string());
            }
            for name in placeholders(template) {
                s = s.replace(&format!("{{{name}}}"), &format!("<{name}>"));
            }
            s
        };
        // English: one for exactly 1; every other count, 0 included, takes the other form.
        assert_eq!(filled(Lang::SOURCE, id, 1), fill(one, 1), "{id} at 1");
        for n in [0, 2, 7, 1_000_000] {
            assert_eq!(
                filled(Lang::SOURCE, id, n),
                fill(other_form, n),
                "{id} at {n}"
            );
        }
        // Japanese: the one text, for 1 and for 2 alike, with the count filled in and nothing left over.
        let ja_text = other_language_entry(id).other();
        for n in [1, 2] {
            let line = filled(other(), id, n);
            let want = fill(ja_text, n);
            assert_eq!(line, want, "{id} at {n} in Japanese");
            assert!(!line.contains("{count}"), "{line}");
        }
    }
}

#[test]
fn the_headline_of_a_delivery_of_one_change_says_one_change() {
    let line = t(Lang::SOURCE, Key::DeliverReportAdds).n(1).text();
    assert_eq!(
        line,
        "Your delivery adds 1 change to this repository's history."
    );
    let line = t(Lang::SOURCE, Key::DeliverReportAdds).n(5).text();
    assert_eq!(
        line,
        "Your delivery adds 5 changes to this repository's history."
    );
}

/// IS-65: the sentence for an archive the server will not take says that the limit was passed and who can change it; it does not tell a
/// person to deliver "a smaller repository".
#[test]
fn the_sentence_for_an_archive_over_the_limit_names_who_can_raise_it_and_never_says_send_less() {
    for lang in Lang::all() {
        let text = t(lang, Key::DeliverTooLarge)
            .with("size", "12.0 MiB")
            .text();
        for bad in ["smaller", "小さい", "小さな", "less", "split", "分け"] {
            assert!(!text.contains(bad), "{} says {bad:?}: {text}", lang.tag());
        }
        let operator = if lang.tag() == "ja" {
            "このサーバーを運用している人"
        } else {
            "the person who runs the server"
        };
        assert!(text.contains(operator), "{}: {text}", lang.tag());
        assert!(text.contains("12.0 MiB"), "{}: {text}", lang.tag());
    }
}

/// IS-83: what is put into a message is made visible there (the newline too), a block keeps its lines, and a server's one word is cut at 64.
#[test]
fn a_value_put_into_a_message_carries_no_control_character_and_only_a_block_keeps_its_lines() {
    use planeter_client::text::{indented_block, visible, visible_block, word};
    let hostile = "a\u{1b}\u{7f}\u{9b}\t\r\nb";
    for lang in Lang::all() {
        let line = t(lang, Key::ProposeAcceptRefused)
            .with("reason", hostile)
            .text();
        assert!(!line.chars().any(char::is_control), "{line:?}");
        let block = t(lang, Key::ProposeAcceptRefused)
            .block("reason", hostile)
            .text();
        assert!(
            block.chars().filter(|c| c.is_control()).eq(['\n']),
            "{block:?}"
        );
    }
    assert_eq!(visible("x\n\u{1b}é"), "x\\u{a}\\u{1b}é");
    assert_eq!(visible_block("x\r\ny\rz\n"), "x\ny\\u{d}z\n");
    // a block follows words of the program on their line: no later line of it starts where a line of the program's starts
    assert_eq!(
        indented_block("x\r\ny\n\nz\u{7}\n\n"),
        "x\n  y\n  \n  z\\u{7}"
    );
    assert_eq!(indented_block("one line"), "one line");
    assert_eq!(visible(&visible(hostile)), visible(hostile));
    assert_eq!(word(&"é".repeat(70)).chars().count(), 64);
}

/// The most patches one proposal's request can declare is a constant of the server, and a client cannot know which quota a maintainer
/// could raise (none): neither sentence sends a person to ask for it.
#[test]
fn the_client_asks_nobody_to_raise_what_cannot_be_raised() {
    for lang in Lang::all() {
        let patches = t(lang, Key::ProposeReasonTooManyPatches).text();
        for bad in ["Ask", "依頼"] {
            assert!(!patches.contains(bad), "{}: {patches}", lang.tag());
        }
        for key in [
            Key::ProposeQuotaRemedyOpenProposals,
            Key::ProposeQuotaRemedyRevisions,
            Key::ProposeQuotaRemedyStored,
            Key::ProposeQuotaRemedyUnknown,
        ] {
            let remedy = t(lang, key).text();
            for bad in ["maintainer", "メンテナー"] {
                assert!(!remedy.contains(bad), "{}: {remedy}", lang.tag());
            }
        }
    }
}

/// IS-86: one sentence per quota, chosen by the server's `quota`; a name this program does not know gets the sentence that names no remedy.
#[test]
fn each_quota_gets_its_own_remedy_and_an_unknown_one_names_none() {
    use planeter_client::commands::propose::quota_remedy_key;
    assert!(matches!(
        quota_remedy_key("open_proposals"),
        Key::ProposeQuotaRemedyOpenProposals
    ));
    assert!(matches!(
        quota_remedy_key("revisions_per_proposal"),
        Key::ProposeQuotaRemedyRevisions
    ));
    assert!(matches!(
        quota_remedy_key("accepted_bytes"),
        Key::ProposeQuotaRemedyStored
    ));
    assert!(matches!(
        quota_remedy_key("repository_capacity"),
        Key::ProposeQuotaRemedyStored
    ));
    for unknown in ["", "?", "a_new_quota", "OPEN_PROPOSALS"] {
        assert!(
            matches!(quota_remedy_key(unknown), Key::ProposeQuotaRemedyUnknown),
            "{unknown}"
        );
    }
    for lang in Lang::all() {
        let said = t(lang, Key::ProposeQuotaRemedyUnknown).text();
        // it names no one to ask and nothing to close
        for bad in ["Ask", "Close", "Open a", "依頼", "閉じ", "開いて"] {
            assert!(!said.contains(bad), "{}: {said}", lang.tag());
        }
    }
}

/// IS-86: the first sentence of a quota refusal says what is counted in words and shows no wire word (`open_proposals`) and no unit word
/// (`count`, `bytes`), in every language; a quota this program does not know, or an answer without its figures, gets the general sentence.
#[test]
fn a_known_quota_is_said_in_words_and_an_unknown_one_in_the_general_sentence() {
    use planeter_client::commands::propose::quota_sentence;
    let answer = |quota: &str, limit: u64, used: u64, unit: &str| serde_json::json!({"quota": quota, "limit": limit, "used": used, "unit": unit});
    for lang in Lang::all() {
        for (quota, unit, figures) in [
            ("open_proposals", "count", ["5", "5"]),
            ("revisions_per_proposal", "count", ["20", "19"]),
            ("accepted_bytes", "bytes", ["100.0 MiB", "99.0 MiB"]),
            ("repository_capacity", "bytes", ["1.0 GiB", "512.0 MiB"]),
        ] {
            let (limit, used) = match quota {
                "open_proposals" => (5, 5),
                "revisions_per_proposal" => (20, 19),
                "accepted_bytes" => (100 << 20, 99 << 20),
                _ => (1 << 30, 512 << 20),
            };
            let said = quota_sentence(lang, &answer(quota, limit, used, unit));
            for wire in [quota, " count", " bytes"] {
                assert!(
                    !said.contains(wire),
                    "{} {quota}: {wire:?} in {said}",
                    lang.tag()
                );
            }
            for figure in figures {
                assert!(
                    said.contains(figure),
                    "{} {quota}: {figure} not in {said}",
                    lang.tag()
                );
            }
        }
        // the general sentence: a name not known here, or no figures
        let unknown = quota_sentence(lang, &answer("a_new_quota", 3, 3, "count"));
        assert!(unknown.contains("a_new_quota"), "{unknown}");
        let bare = quota_sentence(lang, &serde_json::json!({"quota": "open_proposals"}));
        assert!(bare.contains("open_proposals"), "{bare}");
    }
}
