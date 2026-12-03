//! The system directories a sandbox needs besides `/usr`, **read from the host and never assumed** (RFC 010 Amendment 3, A; IS-87).
//!
//! A program is started through the loader its file names (on x86_64 `/lib64/ld-linux-x86-64.so.2`) and finds its libraries through
//! `/lib`. Which directory of `/usr` those lead to differs between systems: an Arch-like system keeps the loader under `usr/lib`, Debian
//! and Ubuntu only under `usr/lib64`. Until 0.11.0 both sandboxes linked `/lib64` to `usr/lib`, so on Debian and Ubuntu `bwrap` could
//! start neither `prikk` nor `curl`. Both sandboxes call [`system_layout`] now, and nothing else in the program names these paths.

use std::ffi::OsString;
use std::path::{Component, Path};

/// The four names looked at, under the root. No other path is added: these are the system's own libraries and programs, the same
/// class as `/usr`, which is bound read-only beside them.
const NAMES: [&str; 4] = ["lib", "lib64", "bin", "sbin"];

/// The `bwrap` arguments that give a sandbox the host's `/lib`, `/lib64`, `/bin` and `/sbin` **as the host whose root is `root` has
/// them** (production passes `/`; the tests pass fixture directories). For each name:
///
/// * a symbolic link into `/usr` (`usr/…` or `/usr/…`) is recreated with the host's own text (`--symlink TEXT /name`);
/// * a real directory (a system without a merged `/usr`) is bound read-only at the same name (`--ro-bind ROOT/name /name`);
/// * a link that leads anywhere else, a file, or nothing at all, adds nothing.
#[must_use]
pub fn system_layout(root: &Path) -> Vec<OsString> {
    let mut args = Vec::new();
    for name in NAMES {
        let host = root.join(name);
        let Ok(found) = std::fs::symlink_metadata(&host) else {
            continue;
        };
        let inside = OsString::from(format!("/{name}"));
        if found.file_type().is_symlink() {
            let Ok(target) = std::fs::read_link(&host) else {
                continue;
            };
            if leads_into_usr(&target) {
                args.extend([OsString::from("--symlink"), target.into_os_string(), inside]);
            }
        } else if found.is_dir() {
            args.extend([OsString::from("--ro-bind"), host.into_os_string(), inside]);
        }
    }
    args
}

/// Is the text of a link at the root a way into `/usr`? Relative (`usr/lib64`) or absolute (`/usr/lib64`), something below `usr`,
/// and no `..` anywhere in it.
fn leads_into_usr(target: &Path) -> bool {
    let mut parts = target.components().peekable();
    if parts.peek() == Some(&Component::RootDir) {
        parts.next();
    }
    parts.next() == Some(Component::Normal("usr".as_ref()))
        && parts.peek().is_some()
        && parts.all(|c| matches!(c, Component::Normal(_)))
}
