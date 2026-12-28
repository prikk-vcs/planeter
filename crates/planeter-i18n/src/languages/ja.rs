//! Japanese: signed off (RFC 012 D-3f). The record is data on the language; `locales/ja.signed` of each program lists the messages as
//! they were signed.

use crate::{Dir, Language, SignOff, Status, plural};

pub static JA: Language = Language {
    tag: "ja",
    endonym: "日本語",
    dir: Dir::Ltr,
    categories: plural::OTHER_ONLY,
    plural: plural::ja,
    group_separator: ',',
    decimal_separator: '.',
    status: Status::SignedOff(SignOff {
        reviewers: &[
            "the architect of the project (an AI assistant, Claude), reading on the owner's delegation",
        ],
        date: "2026-12-28",
        commit: "1c93c8dd3caab81419cdcc8d37d58a6b9adc15e4",
        sheet_fingerprint: "ee880a28a011a10b",
        note: "The twelfth reading, made on 2026-12-28 on the owner's delegation of 2026-11-28. The 4 messages that were newer than the sign-off of \
               2026-12-20 (all of the server's: 0 changed and 4 new) were read in full against the glossary by the architect (the same reader, the \
               same delegation): the four start-up sentences of the schema version of the database file (provider.line.schema_migrated, \
               provider.line.schema_too_new, provider.line.schema_no_room and provider.line.schema_busy). They were drafted by the dev team and \
               accepted as they stood, except that the sentence for a file made by a newer planeter was changed by the architect so that it says \
               before what the backup must have been taken (このデータベースを planeter {program} で使う前に取ったバックアップ), and the English the same. The katakana word for \
               schema was kept as the word the operator reads in the database tool and in the documents, and the sentences say that the database was \
               brought to its latest state (最新の状態), not updated (更新), which the catalog uses for edits of data. The \
               reader is not a native speaker of Japanese and says so: a reader of Japanese who finds a sentence unnatural should say so, and \
               it is a one-line fix (a catalog edit, a regenerated sheet, a new line of this record). The eleven earlier readings stand: the \
               owner's six and the architect's seventh to eleventh. This record replaces the one of 2026-12-20 (commit \
               0046355f91aa3e48a5f55fa20289710550eb1fbc, sheet fingerprint 3644428107ee579a: the architect then read the 7 messages of the \
               history set aside and of tags), the one of 2026-12-08 (commit \
               bb6ea6500808aa05fa548de3bbffaf852da3d6a4, sheet fingerprint b52dd33961630a42: the architect then read the 18 messages of 0.12.1), \
               the one of 2026-12-06 (commit 31e8437d8857613288127bc9740d1b21e614d8fd, sheet fingerprint a4c5a57ee401aad6: the architect then \
               read the 131 messages of the account pages), the one of 2026-12-02 (commit \
               5aab6a0acfbca7aa431f9294353bbc716b3b1d0c, sheet fingerprint 1f3660168392cce8: the architect then read the 3 messages of the \
               received-history heading, note and stage sentence), the one of 2026-11-28 (commit 860f3acc2e89312095d4d3d995cf45a300b841b8, \
               sheet fingerprint 7193ee88069104ca: the architect then read the 160 messages of the accounts and the sign-in provider), the one \
               of 2026-11-25 (commit 71e1e9271290f8a24488e514fdd60aa00d90b74f, sheet fingerprint d1d0dc0468d880ad: the owner then read the 37 \
               messages of the maintainer keys), the one of 2026-11-21 (commit 17e7aae027de30e5662bd32c6e7de0671721dfdf, sheet fingerprint \
               7fab73d0fe483542: the owner then read the 107 messages of delivery and the landed view), the one of 2026-11-17 (commit \
               1392a1ec2d3a97159bfcd1525cc51d7575e4c53c, sheet fingerprint efb56f1b6f72541a), the one made at 5c724f4 for that date (sheet \
               fingerprint 57d77f1fb0d3689e at commit c5dd85c04a0a94c460025543796f43d1698ae4e3), the one of 2026-11-14 (commit \
               4c53f2ab6d796400245bd8f69eeedf150324dcb3, sheet fingerprint a917d86974a31464) and the first of 2026-10-31 (commit \
               37a6c42aff4f3bfdd83b8dd8e45a6a4281dd24c7, sheet fingerprint 54ebae05ad914ab6). The sheet of the commit above has 1201 \
               messages, none newer than this sign-off.",
    }),
};
