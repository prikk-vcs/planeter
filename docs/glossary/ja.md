# Glossary — Japanese (`ja`)

The Japanese column of [`../glossary.md`](../glossary.md): the terms the interface uses, the messages that carry a term or a trust label, and the rules the wording follows. One file per language (`docs/glossary/<tag>.md`; `docs/messages-and-languages.md`, "Adding a language"); the English concept table stays in `glossary.md`.

## Status

**Status.** **Signed off** by its reviewers, the owner and a colleague, on 2026-10-31 (read again by the owner on five later dates, and on 2026-11-28 and 2026-12-02 by the project's architect, an AI assistant that is not a native speaker of Japanese, on the owner's delegation: the seventh and the eighth records, `docs/messages-and-languages.md`) (the status and its record are data on the language, `crates/planeter-i18n/src/languages/ja.rs`, with the baselines `crates/*/locales/ja.signed`); shipped like English and offered without any operator setting. The reviewed sheet is generated from the catalogs
(`cargo run -p planeter-i18n-sheet -- --lang ja`, `docs/messages-and-languages.md`). **The English meaning of every trust label is fixed; the Japanese
keeps it exactly.** A later correction is an edit of this section and of `ja.rs` together, then a regenerated sheet.
The style is the polite form (です・ます); headings and badges are noun phrases; Japanese has no plural, so a counted message
says the same for every count; numbers group with commas (`1,200`).

## Terms

*Shown* says whether the interface uses the term. **Hard term** = a term the reviewers decide (decided at the sign-off, 2026-10-31; the column keeps the classification the generated review sheet is built from).

| English term | Japanese term used | Shown | Why, and alternatives | Status |
|---|---|---|---|---|
| repository | リポジトリ | yes | The usual loan word; on every page (`home.*`, `layout.nav_repository`, the not-found sentences). | Hard term — reviewers decide |
| branch | ブランチ | yes | The usual loan word (`nav.refs`, `refs.*`, `history.empty`). Alternative: 枝 is not used in software. | Hard term — reviewers decide |
| tag | タグ | yes | The usual loan word. | Proposed |
| account (a person's own) | アカウント | yes | The person's own pages and the words around them (`account.*`, `layout.account`: あなたのアカウント). The username is ユーザー名 and the name is 表示名, as in the operator's `account show`. The wording is unread: it waits for the release reading. | Proposed |
| patch | パッチ | yes | prikk's own word is *patch*; the interface explains it (`explain.patch`: 記録された編集 1 件). Alternative: 編集 would drop prikk's word. | Hard term — reviewers decide |
| change | 変更 | yes | The one word for a recorded unit of history (prikk: *block*), as in English. Counted with 件 (`history.patch_count`). | Hard term — reviewers decide |
| history | 履歴 | yes | The usual word for a repository's history. | Proposed |
| proposal | 提案 | yes | What a person puts forward for review (RFC 005 part 5, D-38): the page headings, the state names and the API messages (`proposals.*`, `proposal.*`, `error.*_proposal.*`). The draft's word for *propose* already; *change* (変更) stays for the recorded unit of history. Counted with 件. | Hard term — reviewers decide |
| revision (of a proposal) | リビジョン | yes | One version of a proposal, a re-sent artifact (`proposal.revisions.*`). Alternative: 版. | Hard term — reviewers decide |
| landed (state) | 反映済み | yes | The state of a proposal whose patches are all in the project's history (`proposal.state.landed`, `error.proposal_not_open`). Alternatives: 取り込み済み (but 取り込み is the server's *accept*, below). | Hard term — reviewers decide |
| held for review | レビュー待ちで保持中 | yes | The one sentence of an open proposal (`proposal.what.open`): the work is on this server and not yet in the history. | Hard term — reviewers decide |
| built on | 土台とした履歴 | yes | The history a revision says it was made from (`proposal.revisions.col.built_on`). | Proposed |
| close (a proposal) | 閉じる | yes | The action and the state 閉じている (`proposal.close.*`, `proposal.state.closed`). | Proposed |
| comment | コメント | yes | What a person writes about a proposal (`comment.*`, `comments.*`); a reply is 返信. Counted with 件. | Hard term — reviewers decide |
| review / decision | レビュー / 判断 | yes | The proposal's *review* is レビュー (`review.*`); what one reviewer says is a *decision*, 判断 (`decision.*`, `review.decision.*`). | Hard term — reviewers decide |
| approve | 承認する | yes | A reviewer's decision about one revision (`decision.form.approve`, `review.line.approved`). Used for nothing else about a proposal (`tests/retired_words.rs`). Alternative: 了承する. | Hard term — reviewers decide |
| request changes | 変更を依頼する | yes | The other decision (`decision.form.request_changes`). Here 変更 is the ordinary word for *a change to the work*, not the glossary's *change* (a recorded unit of history). Alternative: 修正を依頼する. | Hard term — reviewers decide |
| hide (a comment) | 非表示にする | yes | `hide.*`, `comment.hidden`; the opposite is 再表示する (`unhide.*`). | Proposed |
| archive | アーカイブ | yes | The usual loan word for one file that holds a whole repository (`new.import.*`, `stage.*`). | Hard term — reviewers decide |
| deliver / delivery (an archive of a maintainer's repository, to replace the project's branch) | 引き渡す / 引き渡し | yes | What a maintainer does with the archive of their repository when it continues the project's branch (RFC 008; `delivery.*`, `error.delivery_*`, `repo.delivered_by`). The plain word for handing something over; *landing* is not used (it is the proposals' 反映済み) and neither are 配信 (publishing) nor 納品. Alternatives: 送付, 提出. Counted with 回 where counted. | Hard term — reviewers decide |
| maintainer key | メンテナーの鍵 | yes | `stage.keys.*`; メンテナー as in the existing sentences. | Proposed |
| fingerprint | フィンガープリント | yes | The usual loan word for what is compared to know a key (`stage.key.*`). Alternative: 指紋 (unusual in software). | Hard term — reviewers decide |
| trust (a key) | 鍵を信頼する | yes | Plain: 信頼する / 信頼しない (`stage.key.skip`, `created.trusted`). prikk's *adopt* is not shown. | Hard term — reviewers decide |
| received copy | 受信したコピー | yes | A branch kept but not published (`created.branch.kept`, `stage.ref.kept`); the English *received copy* made plain. | Proposed |
| rollback | ロールバック | yes | The usual loan word; explained in place (`explain.rollback`: 以前の変更を取り消す変更). | Hard term — reviewers decide |
| verify / verification | 検証 | yes | The page and the navigation say 検証 (also "prikk の検証に通ります"; 検査 is no longer used, D-50); the checks are チェック (`verify.col.stage`, `stage.error.verify`), so a *check* and the *verification* stay two words, as in English. Alternative: 確認 (used for *could not be checked*, 現在は確認できません). | Hard term — reviewers decide |
| Verified (badge) | 検証済み | yes | A trust label. English: prikk ran all its checks just now and found no problems. 検証済み says *has been verified*; the explanation (`explain.verified`) says *just now*. The reviewers confirm the label does not read as a lasting guarantee. | Hard term — trust label, reviewers decide |
| Signed into the history (badge) | 署名して履歴に記録済み | yes | A trust label. English: a maintainer signed this patch into the project's history. The draft says both parts, *signed* and *recorded in the history*. Alternatives: 履歴に署名済み, 署名済み. It must not read as *verified* (it is not). | Hard term — trust label, reviewers decide |
| Held here, not signed in (badge) | ここで保持中・未署名 | yes | A trust label. English: held on this server, not signed by a maintainer, so not part of the verified record. Reworded 2026-10-29 (D-50; was 承認済み・署名待ち, which said *approved*); approved at the sign-off, 2026-10-31. 未署名 keeps *not signed*. | Hard term — trust label, reviewers decide |
| Verification failed (badge) | 検証に失敗 | yes | A trust label. prikk checked and found problems (not *was not checked*). | Hard term — trust label, reviewers decide |
| Could not be checked now (badge) | 現在は確認できません | yes | A trust label. The check could not run (not *failed*). 確認 rather than 検証 so that it does not claim a verification happened. | Hard term — trust label, reviewers decide |
| seal / sealed / unsealed | (not used) | no | The interface never says *seal* (the plain-words work retired it; the English reader sees *signed into the history*). **prikk documents no Japanese, so there is no usage to follow.** If a document ever needs the word, the draft would propose 封印 / 封印済み / 未封印 or the loan word シール; both are on the forbidden list for the messages (`tests/retired_words.rs`). | Hard term — reviewers decide (not shown to the reader) |
| single sign-on | シングルサインオン | yes | The usual katakana form; the abbreviation SSO is retired (`login.sso`, `page.sso_*`). | Hard term — reviewers decide |
| sign in / sign out | ログイン / ログアウト | yes | The usual words. Alternative: サインイン / サインアウト. | Proposed |
| username | ユーザー名 | yes | `login.user`. | Proposed |
| maintainer | メンテナー | yes | The usual loan word (`explain.signed`, `explain.queued`). | Proposed |
| check (a verification stage) | チェック | yes | `verify.col.stage`; the statuses are 完了 / 問題あり / 未実行 / 途中で停止. | Proposed |
| received history (history this repository received under a key it has not trusted; kept apart from its branches and not verified) | 受け取った履歴 | yes | `verify.received_unadopted.heading`, `verify.received_unadopted.note`, `stage.verifies.received`. 受け取った = received (from another repository), as in the signed text; never 検証済み: the note says 検証されていません, as the other messages do. Added 2026-12-02 (release 0.11.0, the architect's reading). | Proposed |
| the person who runs this server | このサーバーを運用している人 | yes | `unavailable.body`, `too_large.body`, `error.too_large.raw_hint` and the other operator-facing messages. Reversed 2026-10-29 (D-50, the architect's consistency change; the reviewers may overrule): the draft said このサーバーの管理者, which is also what a repository's administrator would be called. | Hard term — reviewers decide |
| operator (in API hints for developers) | 運用者 | yes | The same person, in the short form the API hints use, as the English hints say *operator*. | Hard term — reviewers decide |
| an administrator of a repository | リポジトリの管理者 | yes | Always with the qualifier, never 管理者 alone (`error.forbidden_hide.message`, `review.hidden.*`, `new.empty.consequence`). Not the person who runs the server. Added 2026-10-29 (D-50). | Hard term — reviewers decide |
| the repository check that prikk's `doctor` does | 点検 | yes | `recovery.blocker.doctor_problems`, `recovery.note.unreached_objects`. Only for `doctor`; it is a different operation from the verification, as the English keeps *repository check* and *verification* apart. 検査 is not used. Added 2026-10-29 (D-50). | Hard term — reviewers decide |
| merge | マージ | yes | The usual loan word in software (`proposal.*`, `review.*`: "何もマージしません"). Added 2026-10-29 (D-50). | Proposed |
| link / unlink (an identity at the provider to an account) | 連携する / 連携を解除 | yes | One word for one thing (D-150): the signed text already says 連携されていません (`page.sso_unlinked.*`), so the operator's commands and the account log say 連携 too (`operator.account.*`, `account.event.identity_*`); 結び付ける is not used. Added 2026-11-28. | Proposed |
| a role given to the account directly (not through ownership or an organization) | 直接与えられた権限 | yes | `operator.account.show.roles_none`, `operator.account.show.*`: the roles the account has of its own; the owner and an organization's administrators count separately (`docs/accounts.md`). A role is always written 権限「{role}」. Revoked is 取り消す (the word the token messages use), never 取り上げる. Added 2026-11-28. | Proposed |

## Messages that carry a term or a trust label

The Japanese cell is the catalog text, character for character (`tests/glossary_lang.rs` compares it, and the English cell, with
the two catalogs). A reviewer's correction changes this cell and `ja.rs` together.

| Message | English | Japanese |
|---|---|---|
| `nav.code` | "Files" | "ファイル" |
| `nav.history` | "History" | "履歴" |
| `nav.refs` | "Branches and tags" | "ブランチとタグ" |
| `nav.verify` | "Verification" | "検証" |
| `layout.sign_in` | "Sign in" | "ログイン" |
| `layout.sign_out` | "Sign out" | "ログアウト" |
| `layout.account` | "Your account" | "あなたのアカウント" |
| `account.nav.tokens` | "Tokens" | "トークン" |
| `tokens.title` | "Tokens · {product}" | "トークン · {product}" |
| `tokens.heading` | "Tokens" | "トークン" |
| `tokens.intro` | "A token reaches everything you can reach, narrowed by its scope." | "トークンでできるのは、あなたにできることのうち、スコープで絞った範囲です。" |
| `tokens.list.heading` | "Your tokens" | "あなたのトークン" |
| `tokens.list.none` | "You have no tokens that have not expired." | "期限が切れていないトークンはありません。" |
| `tokens.col.name` | "Name" | "名前" |
| `tokens.col.scope` | "Scope" | "スコープ" |
| `tokens.col.created` | "Created" | "作成日" |
| `tokens.col.used` | "Last used" | "最後に使った日時" |
| `tokens.col.expires` | "Expires" | "期限" |
| `tokens.col.action` | "Action" | "操作" |
| `tokens.used` | "in the hour from {time}" | "{time} からの 1 時間以内" |
| `tokens.never` | "never" | "使われていません" |
| `tokens.revoke` | "Revoke" | "取り消す" |
| `tokens.revoke_named` | "Revoke the token {name}" | "トークン {name} を取り消す" |
| `tokens.create.heading` | "Make a token" | "トークンを作る" |
| `tokens.name` | "Name" | "名前" |
| `tokens.name.hint` | "1 to {max} characters. You tell your tokens apart by it." | "1〜{max} 文字。トークンを見分けるための名前です。" |
| `tokens.scope` | "Scope" | "スコープ" |
| `tokens.scope.full_deliver` | "A maintainer's planeter-client deliver needs a token of this scope." | "メンテナーが planeter-client deliver を使うには、このスコープのトークンが必要です。" |
| `tokens.days` | "Days until it ends" | "期限までの日数" |
| `tokens.days.hint` | "A whole number from {min} to {max}. A token always ends." | "{min}〜{max} の整数。トークンには必ず期限があります。" |
| `tokens.create` | "Make the token" | "トークンを作る" |
| `tokens.error.heading` | "The token was not made" | "トークンは作られませんでした" |
| `tokens.error.name_empty` | "The name is empty. Type a name of 1 to {max} characters." | "名前が空です。1〜{max} 文字の名前を入力してください。" |
| `tokens.error.name_long` | "The name is too long. Use at most {max} characters." | "名前が長すぎます。{max} 文字以内にしてください。" |
| `tokens.error.name_unsafe` | "The name has a character that cannot be shown, such as a line break. Use plain characters." | "名前に、改行など、表示できない文字が含まれています。ふつうの文字だけにしてください。" |
| `token.error.name_taken` | "A token with this name already exists. Choose another name." | "この名前のトークンはすでにあります。別の名前にしてください。" |
| `tokens.error.scope` | "Choose a scope: read-only, write or full." | "スコープを選んでください: read-only、write、full のどれかです。" |
| `tokens.error.days` | "The days must be a whole number from {min} to {max}. Change the number." | "日数は {min}〜{max} の整数にしてください。数を直してください。" |
| `tokens.error.too_many` | "You already have {max} tokens that have not expired. Revoke one first." | "期限が切れていないトークンがすでに {max} 個あります。先に 1 つ取り消してください。" |
| `tokens.made.heading` | "Your new token" | "新しいトークン" |
| `tokens.made.label` | "The token (select it and copy it)" | "トークン（選択してコピーしてください）" |
| `tokens.made.once` | "It cannot be shown again; keep it somewhere private." | "もう一度は表示できません。ほかの人に見えない場所に保管してください。" |
| `tokens.made.summary` | "The token {name} was made. It ends on {date}." | "トークン {name} を作りました。期限は {date} です。" |
| `tokens.recent` | "To make a token, sign in again. It must be within the last {minutes} minutes of a sign-in." | "トークンを作るには、直近 {minutes} 分以内のログインが必要です。もう一度ログインしてください。" |
| `tokens.recent.link` | "Sign in again" | "もう一度ログインする" |
| `tokens.kept` | "What you typed:" | "入力した内容:" |
| `tokens.error.rate` | "You have started making tokens {max} times in the last hour. Try again in {count} minute." / "You have started making tokens {max} times in the last hour. Try again in {count} minutes." | "この 1 時間にトークンを作ろうとした回数が {max} 回になりました。{count} 分後にもう一度お試しください。" |
| `account.nav.password` | "Password" | "パスワード" |
| `password.title` | "Password · {product}" | "パスワード · {product}" |
| `password.heading` | "Password" | "パスワード" |
| `password.intro` | "Change the password you sign in with. Your other sign-ins end when you do; this one stays." | "ログインに使うパスワードを変更します。変更すると、ほかのログイン中の状態は終わり、今のこの状態は続きます。" |
| `password.current` | "Current password" | "現在のパスワード" |
| `password.new` | "New password" | "新しいパスワード" |
| `password.new.hint` | "{min} to {max} characters. Not your username, and not one of the most common passwords." | "{min}〜{max} 文字。ユーザー名と同じもの、よく使われるパスワードは使えません。" |
| `password.again` | "New password again" | "新しいパスワード（もう一度）" |
| `password.submit` | "Change the password" | "パスワードを変更する" |
| `password.error.heading` | "The password was not changed" | "パスワードは変更されませんでした" |
| `password.error.current` | "The current password is not right." | "現在のパスワードが違います。" |
| `password.error.differ` | "The two new passwords are not the same. Type the new password again, the same way." | "2 回入力した新しいパスワードが一致しません。同じものをもう一度入力してください。" |
| `password.error.short` | "The new password is too short. Use at least {min} characters." | "新しいパスワードが短すぎます。{min} 文字以上にしてください。" |
| `password.error.long` | "The new password is too long. Use at most {max} characters." | "新しいパスワードが長すぎます。{max} 文字以内にしてください。" |
| `password.error.handle` | "The new password is the same as your username. Choose another." | "新しいパスワードがユーザー名と同じです。別のものにしてください。" |
| `password.error.common` | "The new password is one of the most common passwords. Choose another." | "新しいパスワードは、よく使われるパスワードの 1 つです。別のものにしてください。" |
| `password.error.rate` | "You have used this form {max} times in the last hour. Try again in {count} minute." / "You have used this form {max} times in the last hour. Try again in {count} minutes." | "この 1 時間にこのフォームを使った回数が {max} 回になりました。{count} 分後にもう一度お試しください。" |
| `password.done.heading` | "Your password was changed" | "パスワードを変更しました" |
| `password.done` | "Your password was changed. {count} other sign-in ended. Your tokens are not touched." / "Your password was changed. {count} other sign-ins ended. Your tokens are not touched." | "パスワードを変更しました。ほかのログイン中の状態 {count} 件が終わりました。トークンには手を加えていません。" |
| `password.na.off` | "This server does not use passwords to sign in." | "このサーバーは、ログインにパスワードを使っていません。" |
| `password.na.none` | "This account signs in through the sign-in provider, so it has no password to change here. If you need one, ask the person who runs this server." | "このアカウントはログインのプロバイダー経由でログインするため、ここで変更するパスワードはありません。必要な場合は、このサーバーを運用している人に頼んでください。" |
| `account.nav.sign_ins` | "Sign-ins" | "ログイン中の状態" |
| `signins.title` | "Sign-ins · {product}" | "ログイン中の状態 · {product}" |
| `signins.heading` | "Sign-ins" | "ログイン中の状態" |
| `signins.intro` | "These are the sign-ins of your account that have not ended. A sign-in ends when its time is up, when you sign out, or when you end it here. Nothing else is kept about a sign-in: not the browser, not the address, not the place." | "あなたのアカウントで、まだ終わっていないログイン中の状態の一覧です。時間が来たとき、ログアウトしたとき、ここで終わらせたときに、ログイン中の状態は終わります。ブラウザー、アドレス、場所は記録していません。" |
| `signins.list.heading` | "Your sign-ins" | "あなたのログイン中の状態" |
| `signins.col.started` | "Started" | "始まった日時" |
| `signins.col.used` | "Last used" | "最後に使った日時" |
| `signins.col.ends` | "Ends" | "終わる日時" |
| `signins.col.action` | "Action" | "操作" |
| `signins.used` | "in the hour from {time}" | "{time} からの 1 時間以内" |
| `signins.this` | "This is the sign-in you are using now." | "今使っているログイン中の状態です。" |
| `signins.end` | "End" | "終わらせる" |
| `signins.end_named` | "End the sign-in that started {time}" | "{time} に始まったログイン中の状態を終わらせる" |
| `signins.end_others` | "End all other sign-ins" | "ほかのログイン中の状態をすべて終わらせる" |
| `signins.others.none` | "You have no other sign-ins." | "ほかのログイン中の状態はありません。" |
| `account.nav.log` | "Log" | "記録" |
| `log.title` | "Log · {product}" | "記録 · {product}" |
| `log.heading` | "Log" | "記録" |
| `log.intro` | "What has been done to your account, newest first. The log never holds a password, a token or an address." | "あなたのアカウントに対して行われたことを、新しいものから順に示します。記録には、パスワード、トークン、アドレスは含まれません。" |
| `log.list.heading` | "Your log" | "あなたの記録" |
| `log.col.when` | "When" | "日時" |
| `log.col.what` | "What happened" | "出来事" |
| `log.col.who` | "Who" | "行った人" |
| `log.none` | "Nothing has been recorded for your account yet." | "あなたのアカウントについて、まだ記録はありません。" |
| `log.older` | "Only the newest {max} events are shown. Older events are kept, and the person who runs this server can read them." | "表示しているのは新しい {max} 件だけです。それより前の記録は残してあり、このサーバーを運用している人が読めます。" |
| `layout.language` | "Language" | "言語" |
| `login.sso` | "Sign in with single sign-on" | "シングルサインオンでログイン" |
| `login.user` | "Username" | "ユーザー名" |
| `login.password` | "Password" | "パスワード" |
| `assurance.verified` | "Verified" | "検証済み" |
| `assurance.sealed` | "Signed into the history" | "署名して履歴に記録済み" |
| `assurance.queued` | "Held here, not signed in" | "ここで保持中・未署名" |
| `assurance.unverified` | "Verification failed" | "検証に失敗" |
| `assurance.verify_unavailable` | "Could not be checked now" | "現在は確認できません" |
| `explain.summary` | "What does this mean?" | "これはどういう意味ですか？" |
| `explain.verified` | "prikk ran all of its checks on this repository just now, and they found no problems." | "prikk がこのリポジトリに対してすべてのチェックをたった今実行し、問題は見つかりませんでした。" |
| `explain.signed` | "A maintainer signed this patch into the project's history. The Verification page shows whether the whole repository checks out." | "メンテナーがこのパッチをプロジェクトの履歴に署名して記録しました。リポジトリ全体に問題がないかどうかは、「検証」ページで確認できます。" |
| `explain.queued` | "This patch is held on this server. A maintainer has not signed it into the project's history, so it is not part of the verified record." | "このパッチは、このサーバーで保持されています。メンテナーがプロジェクトの履歴に署名していないため、検証済みの記録には含まれていません。" |
| `explain.failed` | "prikk checked this repository and found problems. The Verification page lists what was found." | "prikk がこのリポジトリをチェックしたところ、問題が見つかりました。見つかった内容は「検証」ページに一覧があります。" |
| `explain.failed_here` | "prikk checked this repository and found problems. They are listed below." | "prikk がこのリポジトリをチェックしたところ、問題が見つかりました。内容は下に一覧で示します。" |
| `explain.unavailable` | "Try again in a little while." | "しばらくしてから、もう一度お試しください。" |
| `explain.patch` | "A patch is one recorded edit." | "パッチとは、記録された編集 1 件のことです。" |
| `explain.rollback` | "A rollback is a change that undoes an earlier change." | "ロールバックとは、以前の変更を取り消す変更のことです。" |
| `history.rollback` | "rollback" | "ロールバック" |
| `history.patch_count` | "{count} patch" / "{count} patches" | "パッチ {count} 件" |
| `history.empty` | "There are no signed changes on this branch yet." | "このブランチには、署名済みの変更がまだありません。" |
| `refs.branches` | "Branches" | "ブランチ" |
| `refs.tags` | "Tags" | "タグ" |
| `refs.current` | "current" | "現在" |
| `refs.closed` | "closed" | "閉じている" |
| `verify.heading` | "Verification" | "検証" |
| `verify.findings` | "What was found" | "見つかった内容" |
| `verify.status.evaluated` | "completed" | "完了" |
| `verify.status.failed` | "problem found" | "問題あり" |
| `verify.status.not_evaluated` | "not run (blocked by {check})" | "未実行（{check} が原因）" |
| `verify.status.not_run` | "not run" | "未実行" |
| `verify.status.halted` | "stopped early" | "途中で停止" |
| `verify.status.halted_after` | "stopped early (after {check})" | "途中で停止（{check} の後）" |
| `verify.col.stage` | "Check" | "チェック" |
| `home.open` | "Open repository" | "リポジトリを開く" |
| `home.address_label` | "Repository address" | "リポジトリのアドレス" |
| `unavailable.body` | "This repository could not be read right now. Try again in a little while. If it keeps happening, tell the person who runs this server." | "今はこのリポジトリを読み込めません。しばらくしてから、もう一度お試しください。それでも解決しない場合は、このサーバーを運用している人にお知らせください。" |
| `not_found.body` | "There is no repository at this address, or you do not have access to it. Check the address, or sign in if the repository is private." | "このアドレスにはリポジトリがないか、アクセスする権限がありません。アドレスを確認してください。非公開のリポジトリの場合は、ログインしてください。" |

## One wording, one standard (the final check, 2026-10-31)

Rules the Japanese catalogs follow, each enforced by `crates/planeter-web/tests/i18n/ja.rules` (planted cases both ways, `tests/language_rules.rs`) where it can be: the **verb** *change*
is 変わる / 変える (「どのブランチも変わっていません」); **変更** is the noun *change* only (and the fixed pair 変更を依頼する / 変更依頼あり, which the
reviewers approved). *Sign in* is ログイン everywhere (シングルサインオン keeps its own name). *Refused* is 拒否 (not 断る / 断られた). *Closed* is
閉じている (a proposal and a branch alike; 締め切られました for "comments closed on {date}" is a deadline, a different sense). *Confirm* is 確定.
The person who runs the server is このサーバーを運用している人 in every sentence for people (the operator's commands, the account log, the repository's key list: D-150 changed the three signed sentences that said このサーバーの運用者); 運用者 stays in the two API hints for developers. *Linked* is 連携 (結び付ける is not used for an identity), a role is *revoked* with 取り消す (取り上げる reads as a punishment), and no idiom stands for what happens (手を付けません → 影響しません): each is a rule of `ja.rules`. A space stands between a numeral or placeholder and its counter (`{used} 件`, `1 時間`). Brackets are full-width （ ）. `explain.queued` does **not**
promise a signature (no まだ): the English has no "yet" by decision D-50, because a keyless forge cannot promise that anyone will sign.

Words with one family and more than one audience or sense, **deliberately left as they are**: 取り込み = take into the repository (the server's
*accept* and an *import*); 保持 = held (pending) or kept as a received copy; 保管 = kept until a date; 保存 = saved; 確認 = a person checks or confirms
(and "could not be checked now", on purpose); 検証 = verify; チェック = one stage of a verification; 点検 = what `doctor` does. Dates and times are
ISO 8601 in UTC in every language (`2026-10-31 14:05 UTC`); sizes use KiB / MiB / GiB; the identifiers `ref`, `field`, `reason`, `Retry-After` and
`Content-Length` stay in Latin letters in developer texts.
