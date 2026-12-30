//! The two settings that are about the sign-in provider and how long a sign-in lasts (RFC 014 D-11, D-13), read once at start-up and judged
//! **before anything is opened**: `PLANETER_OIDC_ALLOW_PRIVATE_ISSUER` and `PLANETER_SESSION_HOURS`. A wrong value refuses the start with a
//! sentence (never clamped, never ignored); a right one gives the start-up lines (counts, a host and a number: no secret).

use planeter_web::catalog::{Key, T};

/// What the environment asked for.
#[derive(Debug, PartialEq, Eq)]
pub struct ProviderSettings {
    /// The one authority (host and port) that may be on a private address: the issuer's, when the operator said so.
    pub private_authority: Option<planeter_core::Authority>,
    /// The lifetime of a new sign-in, in hours.
    pub session_hours: u64,
    /// Whether a person may sign in with a local password (`PLANETER_LOCAL_PASSWORDS`, RFC 014 D-5): `on` is the default; `off` (only with a
    /// provider configured) leaves the provider as the one way in, and no password hash is touched.
    pub local_passwords: bool,
}

/// Read the settings from `env` (a lookup of variables). `Err` is the sentence to print before refusing to start.
pub fn read(env: &dyn Fn(&str) -> Option<String>, t: &T) -> Result<ProviderSettings, String> {
    let issuer = env("PLANETER_OIDC_ISSUER").filter(|v| !v.is_empty());
    let allow = match env("PLANETER_OIDC_ALLOW_PRIVATE_ISSUER")
        .as_deref()
        .map(str::trim)
    {
        None | Some("") | Some("off") => false,
        Some("on") => true,
        Some(other) => {
            return Err(t
                .msg(Key::ProviderErrorAllowPrivateValue)
                .with("value", other)
                .text());
        }
    };
    let private_authority = if allow {
        let Some(issuer) = issuer else {
            return Err(t.get(Key::ProviderErrorAllowPrivateNoProvider));
        };
        match planeter_core::url_authority(&issuer) {
            Some((scheme, a)) if scheme == "https" && !a.host.is_empty() => Some(a),
            _ => {
                return Err(t
                    .msg(Key::ProviderErrorIssuerHost)
                    .with("issuer", issuer)
                    .text());
            }
        }
    } else {
        None
    };
    let local_passwords = match env("PLANETER_LOCAL_PASSWORDS").as_deref().map(str::trim) {
        None | Some("") | Some("on") => true,
        Some("off") => {
            if env("PLANETER_OIDC_ISSUER").is_none_or(|v| v.is_empty()) {
                return Err(t.get(Key::ProviderErrorLocalPasswordsNoProvider));
            }
            false
        }
        Some(other) => {
            return Err(t
                .msg(Key::ProviderErrorLocalPasswordsValue)
                .with("value", other)
                .text());
        }
    };
    let session_hours = planeter_auth::session_hours_from(env("PLANETER_SESSION_HOURS").as_deref())
        .map_err(|got| {
            t.msg(Key::ProviderErrorSessionHours)
                .with("min", planeter_auth::SESSION_HOURS_MIN)
                .with("max", planeter_auth::SESSION_HOURS_MAX)
                .with("value", got)
                .text()
        })?;
    Ok(ProviderSettings {
        private_authority,
        session_hours,
        local_passwords,
    })
}

/// **The egress guard of the sign-in provider, and of nothing else**: its own instance, so that no other outbound path inherits the
/// allowance (a caller builds its own guard; this one is handed to the provider's fetcher only). With the operator's `on`, the issuer's
/// **host and port** (and only that authority) may be on a private address; every other host, **the same host on another port**, and the
/// scheme (`https` only), are judged as for any caller.
pub fn provider_guard(s: &ProviderSettings) -> planeter_core::StdEgressGuard {
    planeter_core::StdEgressGuard::new(planeter_core::EgressPolicy {
        allow_private_for_authority: s.private_authority.clone(),
        ..Default::default()
    })
}

/// The start-up lines for these settings (the allowance names its host, and `:port` when the port is not 443; the lifetime its hours).
pub fn lines(s: &ProviderSettings, t: &T) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(authority) = &s.private_authority {
        out.push(
            t.msg(Key::ProviderLineAllowPrivate)
                .with("host", authority.shown())
                .text(),
        );
    }
    out.push(
        t.msg(Key::ProviderLineSessionHours)
            .n(s.session_hours)
            .text(),
    );
    if !s.local_passwords {
        out.push(t.get(Key::ProviderLineLocalPasswordsOff));
    }
    out
}

/// The start-up line that says the sign-ins of the old table ended (RFC 014 Amendment 2, A): **a count**, and nothing that names a person or
/// a cookie. `None` when there were none (a new file, or a second start): the line is said once.
pub fn old_sign_ins_line(removed: usize, t: &T) -> Option<String> {
    (removed > 0).then(|| {
        t.msg(Key::ProviderLineOldSignInsEnded)
            .n(u64::try_from(removed).unwrap_or(u64::MAX))
            .text()
    })
}

/// A size for the operator, in whole MiB or GiB (`round_up`: the room a rewrite needs is never said smaller than it is, and the room found
/// is never said larger).
pub(crate) fn room(bytes: u64, round_up: bool) -> String {
    const MIB: u64 = 1 << 20;
    const GIB: u64 = 1 << 30;
    let whole = |unit: u64| {
        if round_up {
            bytes.div_ceil(unit)
        } else {
            bytes / unit
        }
    };
    if bytes >= GIB {
        format!("{} GiB", whole(GIB))
    } else {
        format!("{} MiB", whole(MIB))
    }
}

/// The start-up lines for one step of the one-time rewrite of the database file (IS-111): one for the begin, one for the end, and a second
/// at the end when the log could not be emptied.
pub fn rewrite_line(event: &planeter_store_sqlite::RewriteEvent, t: &T) -> Vec<String> {
    use planeter_store_sqlite::RewriteEvent::{Begin, End};
    match event {
        Begin {
            database_bytes,
            log_bytes,
        } => vec![
            t.msg(Key::ProviderLineRewriteBegin)
                .with("size", room(database_bytes + log_bytes, true))
                .text(),
        ],
        End {
            before_bytes,
            after_bytes,
            seconds,
            finished,
        } => {
            let mut lines = vec![
                t.msg(Key::ProviderLineRewriteEnd)
                    .with("seconds", *seconds)
                    .with("before", room(*before_bytes, true))
                    .with("after", room(*after_bytes, true))
                    .text(),
            ];
            if !finished {
                lines.push(t.msg(Key::ProviderLineRewriteUnfinished).text());
            }
            lines
        }
    }
}

/// The sentence that refuses the start when the disk has no room for the rewrite: what is needed and what is free, in whole MiB or GiB, and
/// where. Nothing was changed.
pub fn no_room_sentence(needed: u64, found: u64, place: &str, t: &T) -> String {
    t.msg(Key::ProviderLineRewriteNoRoom)
        .with("needed", room(needed, true))
        .with("found", room(found, false))
        .with("place", place)
        .text()
}

/// The sentence that says the database was brought up to date by this open (RFC 016 Amendment 2 §6): the schema version it is at and the seconds it
/// took. Said once, by the server and by every operator command, **only** when the open ran a migration on a file that had tables.
pub fn schema_migrated_line(m: &planeter_store_sqlite::Migrated, t: &T) -> String {
    t.msg(Key::ProviderLineSchemaMigrated)
        .with("to", m.to)
        .with("seconds", m.seconds)
        .text()
}

/// The catalog's sentence for the four refusals of the schema version that have one: the file is **too new** for this program (the engine has
/// validated `applied_by`, so it is printed as it is), **no room** to bring it up to date, **another program is doing it** (RFC 016 Amendment 2 §6), or
/// it **needs the upgrade** that only the operator's act runs (Amendment 3, S-4).
/// `None` for every other `OpenError`: those use the generic "cannot open the database" line with the engine's own `Display`.
pub fn schema_refusal(e: &planeter_store_sqlite::OpenError, t: &T) -> Option<String> {
    use planeter_store_sqlite::OpenError;
    match e {
        OpenError::TooNew {
            found,
            known,
            applied_by,
        } => Some(
            t.msg(Key::ProviderLineSchemaTooNew)
                .with("program", applied_by)
                .with("found", *found)
                .with("known", *known)
                .text(),
        ),
        OpenError::NoRoom {
            needed,
            free,
            place,
        } => Some(
            t.msg(Key::ProviderLineSchemaNoRoom)
                .with("needed", room(*needed, true))
                .with("found", room(*free, false))
                .with("place", place)
                .text(),
        ),
        OpenError::Busy => Some(t.msg(Key::ProviderLineSchemaBusy).text()),
        // A pending migration that an older planeter could not undo (RFC 016 Amendment 3, S-4): no program's open runs it; the act does.
        OpenError::NeedsUpgrade { .. } => Some(t.msg(Key::ProviderLineSchemaNeedsUpgrade).text()),
        _ => None,
    }
}

/// Whether `PLANETER_LOCAL_PASSWORDS` says `off`: what the account commands read, to say that a password they set cannot be used to sign in
/// on this server. (The server judges the whole setting at start-up and refuses a wrong one; a command only asks whether it is `off`.)
pub fn passwords_are_off(env: &dyn Fn(&str) -> Option<String>) -> bool {
    env("PLANETER_LOCAL_PASSWORDS").is_some_and(|v| v.trim() == "off")
}

#[cfg(test)]
mod tests {
    use super::*;
    use planeter_web::catalog::{EN, Lang};

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| (*v).to_owned())
        }
    }

    fn en() -> T {
        T::new(EN)
    }

    #[test]
    fn the_line_about_the_old_sign_ins_is_a_count_in_both_languages_and_is_said_once() {
        assert_eq!(
            old_sign_ins_line(0, &en()),
            None,
            "nothing ended: nothing said"
        );
        let one = old_sign_ins_line(1, &en()).unwrap();
        let many = old_sign_ins_line(42, &en()).unwrap();
        assert_eq!(
            one,
            "1 sign-in from before this version ended: a sign-in is now kept in a form that cannot be used from the file."
        );
        assert!(
            many.starts_with("42 sign-ins from before this version ended"),
            "{many}"
        );
        let ja = old_sign_ins_line(42, &ja()).unwrap();
        assert!(ja.contains("42") && ja.contains("ログイン"), "{ja}");
    }

    fn ja() -> T {
        T::new(Lang::from_tag("ja").unwrap())
    }

    // RFC 016 Amendment 2 §6: the four sentences of the schema version, one test per key, English (the words the Amendment fixes) and Japanese.

    fn migrated() -> planeter_store_sqlite::Migrated {
        planeter_store_sqlite::Migrated { to: 1, seconds: 7 }
    }

    #[test]
    fn schema_migrated_says_the_version_and_the_seconds_in_both_languages() {
        assert_eq!(
            schema_migrated_line(&migrated(), &en()),
            "The database was brought up to date, to schema version 1, in 7 s."
        );
        assert_eq!(
            schema_migrated_line(&migrated(), &ja()),
            "データベースを最新の状態にしました。スキーマのバージョンは 1 で、7 秒かかりました。"
        );
    }

    #[test]
    fn schema_too_new_names_the_program_the_found_and_the_known_version_in_both_languages() {
        let e = planeter_store_sqlite::OpenError::TooNew {
            found: 2,
            known: 1,
            applied_by: "0.16.0".to_owned(),
        };
        assert_eq!(
            schema_refusal(&e, &en()).unwrap(),
            "This database was made by planeter 0.16.0 (schema version 2); this planeter knows schema version 1. Use planeter 0.16.0 or a later one, or restore a backup taken before this database was used with it. Nothing was changed."
        );
        assert_eq!(
            schema_refusal(&e, &ja()).unwrap(),
            "このデータベースは planeter 0.16.0（スキーマのバージョン 2）で作られたもので、この planeter が扱えるのはスキーマのバージョン 1 までです。planeter 0.16.0 かそれより新しいバージョンを使うか、このデータベースを planeter 0.16.0 で使う前に取ったバックアップに戻してください。何も変えていません。"
        );
        let ja = schema_refusal(&e, &ja()).unwrap();
        for part in [
            "planeter 0.16.0",
            "バージョン 2",
            "バージョン 1",
            "何も変えていません。",
        ] {
            assert!(ja.contains(part), "{part}: {ja}");
        }
    }

    #[test]
    fn schema_no_room_says_what_is_needed_what_is_free_and_where_in_both_languages() {
        let e = planeter_store_sqlite::OpenError::NoRoom {
            needed: 3 * (1 << 20) + 1,
            free: 2 * (1 << 20) + 5,
            place: "/srv/planeter".to_owned(),
        };
        // needed is said rounded up, free rounded down (never more room than there is)
        assert_eq!(
            schema_refusal(&e, &en()).unwrap(),
            "Bringing the database up to date needs 4 MiB of free room in /srv/planeter; 2 MiB is free. Free some room and try again. Nothing was changed."
        );
        let ja = schema_refusal(&e, &ja()).unwrap();
        for part in [
            "/srv/planeter",
            "4 MiB",
            "2 MiB",
            "空き容量",
            "何も変えていません。",
        ] {
            assert!(ja.contains(part), "{part}: {ja}");
        }
    }

    #[test]
    fn schema_busy_says_to_try_again_in_both_languages_and_the_other_refusals_have_no_catalog_sentence()
     {
        let e = planeter_store_sqlite::OpenError::Busy;
        assert_eq!(
            schema_refusal(&e, &en()).unwrap(),
            "Another program is bringing this database up to date. Try again in a moment. Nothing was changed."
        );
        let ja = schema_refusal(&e, &ja()).unwrap();
        assert!(
            ja.contains("別のプログラム") && ja.contains("何も変えていません。"),
            "{ja}"
        );
        // No fifth message: a damaged record and a failed migration use the generic line with the engine's own words.
        assert!(schema_refusal(&planeter_store_sqlite::OpenError::Damaged, &en()).is_none());
        let failed = planeter_store_sqlite::OpenError::MigrationFailed {
            version: 1,
            name: "baseline",
            detail: "x".to_owned(),
        };
        assert!(schema_refusal(&failed, &en()).is_none());
    }

    #[test]
    fn the_provider_guard_admits_the_one_host_and_nothing_else_and_is_not_shared() {
        use planeter_core::{EgressError, EgressGuard};
        let on = ProviderSettings {
            private_authority: Some(planeter_core::Authority::new("127.0.0.1", 8443)),
            session_hours: 168,
            local_passwords: true,
        };
        let g = provider_guard(&on);
        assert!(
            g.check("https://127.0.0.1:8443/x").is_ok(),
            "the issuer's own host"
        );
        // The same host on another port is another service.
        for other_port in [
            "https://127.0.0.1:6379/x",
            "https://127.0.0.1/x",
            "https://127.0.0.1:8444/x",
        ] {
            assert!(
                matches!(g.check(other_port), Err(EgressError::BlockedAddress(_))),
                "{other_port}"
            );
        }
        for refused in [
            "https://127.0.0.2/x",
            "https://10.0.0.5/x",
            "https://169.254.169.254/x",
            "https://[::1]/x",
            "https://100.64.0.1/x",
        ] {
            assert!(
                matches!(g.check(refused), Err(EgressError::BlockedAddress(_))),
                "{refused}"
            );
        }
        assert!(
            matches!(
                g.check("http://127.0.0.1/x"),
                Err(EgressError::DisallowedScheme(_))
            ),
            "https only"
        );
        assert!(matches!(
            g.check("https://user:pw@127.0.0.1/x"),
            Err(EgressError::Unparsable(_))
        ));
        // With the allowance off, even the issuer's authority is judged like any other.
        let off = ProviderSettings {
            private_authority: None,
            session_hours: 168,
            local_passwords: true,
        };
        assert!(matches!(
            provider_guard(&off).check("https://127.0.0.1/x"),
            Err(EgressError::BlockedAddress(_))
        ));
        // A guard any other caller builds is not touched by it.
        assert!(matches!(
            planeter_core::StdEgressGuard::default().check("https://127.0.0.1:8443/x"),
            Err(EgressError::BlockedAddress(_))
        ));
    }

    #[test]
    fn the_defaults_are_off_and_seven_days() {
        let s = read(&env(&[]), &en()).unwrap();
        assert_eq!(
            s,
            ProviderSettings {
                private_authority: None,
                session_hours: 168,
                local_passwords: true
            }
        );
        assert_eq!(lines(&s, &en()), vec!["Sign-ins last 168 hours."]);
        assert_eq!(
            lines(&s, &ja()),
            vec!["ログイン中の状態は 168 時間続きます。"]
        );
    }

    #[test]
    fn on_names_the_issuers_host_and_says_so() {
        let e = env(&[
            (
                "PLANETER_OIDC_ISSUER",
                "https://IDP.internal.example:8443/realm",
            ),
            ("PLANETER_OIDC_ALLOW_PRIVATE_ISSUER", "on"),
            ("PLANETER_SESSION_HOURS", "24"),
        ]);
        let s = read(&e, &en()).unwrap();
        assert_eq!(
            s.private_authority,
            Some(planeter_core::Authority::new("idp.internal.example", 8443))
        );
        assert_eq!(s.session_hours, 24);
        let l = lines(&s, &en());
        assert!(
            l[0].contains("idp.internal.example") && l[0].contains("private address"),
            "{l:?}"
        );
        assert_eq!(l[1], "Sign-ins last 24 hours.");
        // The line names the authority: `host:port` when the port is not 443, the bare host when it is.
        assert!(
            l[0].contains("host idp.internal.example:8443 is allowed"),
            "{l:?}"
        );
        let default_port = ProviderSettings {
            private_authority: Some(planeter_core::Authority::new("idp.internal.example", 443)),
            session_hours: 168,
            local_passwords: true,
        };
        assert!(lines(&default_port, &en())[0].contains("host idp.internal.example is allowed"));
        let v6 = ProviderSettings {
            private_authority: Some(planeter_core::Authority::new("[::1]", 8443)),
            session_hours: 168,
            local_passwords: true,
        };
        assert!(lines(&v6, &en())[0].contains("host [::1]:8443 is allowed"));
        assert_eq!(
            lines(
                &ProviderSettings {
                    private_authority: None,
                    session_hours: 1,
                    local_passwords: true
                },
                &en()
            ),
            vec!["Sign-ins last 1 hour."]
        );
    }

    #[test]
    fn a_wrong_value_is_refused_with_a_sentence_in_both_languages() {
        let bad_flag = env(&[
            ("PLANETER_OIDC_ISSUER", "https://idp.example"),
            ("PLANETER_OIDC_ALLOW_PRIVATE_ISSUER", "yes"),
        ]);
        assert!(
            read(&bad_flag, &en())
                .unwrap_err()
                .contains("must be on or off, and it is yes")
        );
        assert!(
            read(&bad_flag, &ja())
                .unwrap_err()
                .contains("今の値は yes です")
        );
        let none = env(&[("PLANETER_OIDC_ALLOW_PRIVATE_ISSUER", "on")]);
        assert!(
            read(&none, &en())
                .unwrap_err()
                .contains("needs a sign-in provider")
        );
        assert!(
            read(&none, &ja())
                .unwrap_err()
                .contains("プロバイダーが必要です")
        );
        let nohost = env(&[
            ("PLANETER_OIDC_ISSUER", "not a url"),
            ("PLANETER_OIDC_ALLOW_PRIVATE_ISSUER", "on"),
        ]);
        assert!(
            read(&nohost, &en())
                .unwrap_err()
                .contains("has no host that can be allowed")
        );
        for v in ["0", "721", "x", "1.5", "-1"] {
            let e = move |k: &str| (k == "PLANETER_SESSION_HOURS").then(|| v.to_owned());
            let err = read(&e, &en()).unwrap_err();
            assert!(
                err.contains("from 1 to 720") && err.contains(&format!("it is {v}")),
                "{err}"
            );
            assert!(read(&e, &ja()).unwrap_err().contains("1 から 720 まで"));
        }
    }

    #[test]
    fn local_passwords_default_to_on_and_off_needs_a_provider() {
        // The default, and `on`, are today's behaviour; no line is printed for them.
        for e in [
            env(&[]),
            env(&[("PLANETER_LOCAL_PASSWORDS", "on")]),
            env(&[("PLANETER_LOCAL_PASSWORDS", "")]),
        ] {
            let s = read(&e, &en()).unwrap();
            assert!(s.local_passwords);
            assert_eq!(lines(&s, &en()), vec!["Sign-ins last 168 hours."]);
        }
        // `off` with a provider: off, and one line says so, in both languages (after the length of a sign-in).
        let e = env(&[
            ("PLANETER_OIDC_ISSUER", "https://idp.example"),
            ("PLANETER_LOCAL_PASSWORDS", "off"),
        ]);
        let s = read(&e, &en()).unwrap();
        assert!(!s.local_passwords);
        let l = lines(&s, &en());
        assert_eq!(l.len(), 2, "{l:?}");
        assert_eq!(
            l[1],
            "Password sign-in is off (PLANETER_LOCAL_PASSWORDS=off): people sign in through the sign-in provider only. Passwords already set are kept."
        );
        assert!(lines(&s, &ja())[1].contains("パスワードでのログインはオフです"));
        // `off` with no provider would leave nobody able to sign in: the start is refused.
        let none = env(&[("PLANETER_LOCAL_PASSWORDS", "off")]);
        let err = read(&none, &en()).unwrap_err();
        assert!(
            err.contains("needs a sign-in provider, or nobody could sign in"),
            "{err}"
        );
        assert!(
            read(&none, &ja())
                .unwrap_err()
                .contains("プロバイダーが必要です")
        );
        let empty = env(&[
            ("PLANETER_OIDC_ISSUER", ""),
            ("PLANETER_LOCAL_PASSWORDS", "off"),
        ]);
        assert!(
            read(&empty, &en()).is_err(),
            "an empty issuer is no provider"
        );
        // Anything else is refused, never read as on or off.
        for v in ["OFF", "false", "0", "no", "yes"] {
            let e = move |k: &str| match k {
                "PLANETER_OIDC_ISSUER" => Some("https://idp.example".to_owned()),
                "PLANETER_LOCAL_PASSWORDS" => Some(v.to_owned()),
                _ => None,
            };
            let err = read(&e, &en()).unwrap_err();
            assert!(
                err.contains("must be on or off") && err.contains(&format!("it is {v}")),
                "{err}"
            );
            assert!(read(&e, &ja()).unwrap_err().contains("今の値は"));
        }
    }

    #[test]
    fn the_account_commands_only_ask_whether_it_is_off() {
        let e = |v: &'static str| {
            move |k: &str| (k == "PLANETER_LOCAL_PASSWORDS").then(|| v.to_owned())
        };
        assert!(passwords_are_off(&e("off")));
        assert!(passwords_are_off(&e(" off ")));
        for v in ["on", "", "OFF", "yes"] {
            assert!(!passwords_are_off(&e(v)), "{v:?}");
        }
        assert!(!passwords_are_off(&|_| None));
    }
}
