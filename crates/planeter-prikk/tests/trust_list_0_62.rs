//! prikk 0.62.0's `trust maintainer list --format json` (PK-98) carries four things 0.60.0's did not: `trust_tip`, `chain[]`, `for_a_statement` and, on
//! each key, `defect` and `defect_message`. **The driver's reader ignores them** (no prikk type of this crate denies unknown fields; `unknown_fields.rs`
//! shows it for every document at 0.58.0's shapes): this test is the real document of 0.62.0 (`fixtures/real-0.62.0/`, one maintainer key added to a
//! fresh repository), read through the driver. The keys read are the same as without the new fields.

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use planeter_prikk::cli::CliPrikkRepo;
use planeter_prikk::{PrikkRepo, Sandbox};

fn stand_in(name: &str, document: &str) -> CliPrikkRepo {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("trust-list-062-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("repo")).unwrap();
    let doc = dir.join("doc.json");
    std::fs::write(&doc, document).unwrap();
    let bin = dir.join("prikk");
    std::fs::write(
        &bin,
        format!(
            "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'prikk 0.62.0'; exit 0; fi\ncat {}\n",
            doc.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    for _ in 0..200 {
        match std::process::Command::new(&bin).arg("--version").output() {
            Err(e) if e.raw_os_error() == Some(26) => {
                std::thread::sleep(std::time::Duration::from_millis(10))
            }
            _ => break,
        }
    }
    CliPrikkRepo::with_binary(dir.join("repo"), bin).with_sandbox(Sandbox::Unconfined)
}

const REAL: &str = include_str!("fixtures/real-0.62.0/trust-maintainer-list.json");

#[test]
fn the_trust_list_of_0_62_0_reads_with_its_new_fields_ignored() {
    let list = stand_in("real", REAL).trust_list().unwrap();
    assert_eq!(list.schema_version, "trust-list-v1");
    assert_eq!(list.keys.len(), 1);
    assert_eq!(list.keys[0].key_id, "ed25519-01add43ac072d58f");
    assert_eq!(
        list.keys[0].public_key,
        "01add43ac072d58f172c547d451474bf226431e2c23d1c593aa5d9ed488af64e"
    );
}

#[test]
fn a_trust_list_of_another_schema_is_still_refused() {
    let v2 = REAL.replace("trust-list-v1", "trust-list-v2");
    assert!(stand_in("v2", &v2).trust_list().is_err());
}
