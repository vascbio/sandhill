//! The account that the daemon runs as, from the system's list of users.

use std::ffi::{CStr, OsStr};
use std::os::unix::ffi::OsStrExt as _;
use std::path::PathBuf;

/// Room for one user's line. The longest names and paths are far shorter.
const LINE: usize = 64 * 1024;

pub(crate) struct Login {
    pub name: String,
    /// Its home folder there, whatever `HOME` says.
    pub home: Option<PathBuf>,
}

/// `None` for a user that the system doesn't know.
///
/// Into memory of our own: `getpwuid` has one place for every thread's
/// answer. The servers' daemon has musl's, which also frees that place while
/// another thread still reads it, so that two daemons opened at once in one
/// test program broke its memory (2026-12-24).
pub(crate) fn login() -> Option<Login> {
    let mut line = vec![0u8; LINE];
    let mut entry = std::mem::MaybeUninit::<libc::passwd>::uninit();
    let mut found = std::ptr::null_mut();
    // SAFETY: every pointer is to writable memory of the size given, and
    // what `found` points to is `entry`, whose texts are in `line`. Both
    // outlive the copies made here.
    unsafe {
        let failed = libc::getpwuid_r(
            libc::getuid(),
            entry.as_mut_ptr(),
            line.as_mut_ptr().cast(),
            line.len(),
            &mut found,
        );
        if failed != 0 || found.is_null() {
            return None;
        }
        let text = |text: *const libc::c_char| {
            (!text.is_null()).then(|| CStr::from_ptr(text).to_bytes().to_vec())
        };
        Some(Login {
            name: String::from_utf8_lossy(&text((*found).pw_name)?).into_owned(),
            home: text((*found).pw_dir).map(|home| OsStr::from_bytes(&home).into()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Daemons that open side by side each ask for it.
    #[test]
    fn many_threads_ask_for_the_login_at_once() {
        let there = || login().map(|login| (login.name, login.home));
        let expected = there();
        std::thread::scope(|scope| {
            for _ in 0..16 {
                scope.spawn(|| {
                    for _ in 0..200 {
                        assert_eq!(there(), expected);
                    }
                });
            }
        });
    }
}
