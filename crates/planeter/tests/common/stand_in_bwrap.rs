//! A stand-in `bwrap` for the server tests **whose subject is not the sandbox** and that run a stand-in `prikk` (a script that
//! answers `--version`). Since the server proves its sandbox before it listens (RFC 010 Amendment 3, B), such a start needs a `bwrap`
//! on its `PATH`; these tests ran without one, on every machine, and still must (the release workflow's test job has none).
//!
//! It **confines nothing**: it goes to the `--chdir` directory and runs what follows `--`. It is a program a test puts first on the
//! `PATH` of the server it starts; the server has no setting that turns its check off.

use std::path::Path;

const SCRIPT: &str = "#!/bin/sh
while [ \"$#\" -gt 0 ]; do
  case \"$1\" in
    --chdir) cd \"$2\" || exit 1; shift 2 ;;
    --) shift; exec \"$@\" ;;
    *) shift ;;
  esac
done
exit 1
";

/// Write the stand-in into `bin_dir`, which the caller puts first on the server's `PATH`.
pub fn put_in(bin_dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(bin_dir).unwrap();
    let script = bin_dir.join("bwrap");
    std::fs::write(&script, SCRIPT).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    // A parallel test thread's fork can hold the file open for writing for a moment (ETXTBSY): wait until it runs.
    for _ in 0..200 {
        match std::process::Command::new(&script).output() {
            Err(e) if e.raw_os_error() == Some(26) => {
                std::thread::sleep(std::time::Duration::from_millis(10))
            }
            Err(e) => panic!("{}: {e}", script.display()),
            Ok(_) => break,
        }
    }
}
