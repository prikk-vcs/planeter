//! Text the program did not write (a server's, prikk's, a file's, the command line's) and the person's terminal (IS-83): a control
//! character is **made visible, never obeyed** (C0, DEL and C1: `char::is_control`).
//!
//! * A value that is one word or one line is made visible **where it enters**: [`crate::catalog::Msg::with`] does it for every value put
//!   into a message, and the server's fields that are printed without a message are done where the answer is read. The newline is made
//!   visible too, so that such a value cannot write a line of its own.
//! * A value shown as a block (prikk's refusal as a server passes it on, the `--verbose` detail) keeps its newlines, and every line after
//!   its first is indented ([`indented_block`]), so that none of them can pass for a line the program wrote.
//! * What leaves by [`crate::Ctx::say`] and by the report of a failure passes [`visible_block`] once more: whatever was missed above still
//!   moves no cursor and sets no colour.

/// The most of a server's one-word `reason` that is shown.
const WORD_MAX: usize = 64;

fn push_visible(out: &mut String, c: char) {
    if c.is_control() {
        out.push_str(&format!("\\u{{{:x}}}", c as u32));
    } else {
        out.push(c);
    }
}

/// One line: every control character, the newline among them, made visible.
pub fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        push_visible(&mut out, c);
    }
    out
}

/// Several lines: newlines are kept (a `\r\n` is one), every other control character is made visible.
pub fn visible_block(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\n' => out.push('\n'),
            '\r' if chars.peek() == Some(&'\n') => {}
            c => push_visible(&mut out, c),
        }
    }
    out
}

/// A block that follows the program's own words on their line (`…: {reason}`, `(detail) …`): [`visible_block`], without the newlines at
/// its end, and every line after the first indented by two spaces.
pub fn indented_block(text: &str) -> String {
    visible_block(text)
        .trim_end_matches('\n')
        .replace('\n', "\n  ")
}

/// A server's one-word value (a `reason`): visible, and no longer than 64 characters.
pub fn word(text: &str) -> String {
    visible(text).chars().take(WORD_MAX).collect()
}
