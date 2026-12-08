//! How much room a filesystem has (IS-111): the one place in the workspace that asks the operating system, for the one question the first
//! start of 0.12 needs answered **before** it drops the old session table and rewrites the whole database file (`VACUUM` needs up to twice
//! the file in free room). One small function; everything else here is `std`. **This is the one place in the workspace with `unsafe`**, one
//! block, and `tests/unsafe_scan.rs` keeps it one.

use std::io;
use std::path::Path;

/// The bytes a program that is not the superuser can still write on the filesystem that holds `path` (which must exist).
#[cfg(unix)]
#[allow(unsafe_code)] // the one allow, on the one function; the crate root denies `unsafe_code`
pub fn free_bytes(path: &Path) -> io::Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    // SAFETY: `c` is a NUL-terminated path that lives through the call; `found` is a `statvfs`, which is plain data (integers only), so the
    // all-zero value is a valid one, and the call gets a pointer to it that is valid and writable for the call. `found` is read only after the
    // call returned 0 (it then holds what the filesystem said).
    let (rc, found) = unsafe {
        let mut found: libc::statvfs = std::mem::zeroed();
        let rc = libc::statvfs(c.as_ptr(), &mut found);
        (rc, found)
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    #[allow(clippy::unnecessary_cast)] // the field types differ between platforms
    Ok((found.f_bavail as u64).saturating_mul(found.f_frsize as u64))
}

/// This platform does not say: the caller goes on without the check.
#[cfg(not(unix))]
pub fn free_bytes(_path: &Path) -> io::Result<u64> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

/// Whether two existing paths are on the same filesystem.
#[cfg(unix)]
pub fn same_filesystem(a: &Path, b: &Path) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    Ok(std::fs::metadata(a)?.dev() == std::fs::metadata(b)?.dev())
}

/// This platform does not say: the paths are taken to be one filesystem (the stricter reading).
#[cfg(not(unix))]
pub fn same_filesystem(_a: &Path, _b: &Path) -> io::Result<bool> {
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_directory_that_exists_has_room_and_is_on_its_own_filesystem() {
        let here = std::env::temp_dir();
        assert!(free_bytes(&here).unwrap() > 0);
        assert!(same_filesystem(&here, &here).unwrap());
        assert!(free_bytes(&here.join("no-such-directory-0f3a")).is_err());
    }
}
