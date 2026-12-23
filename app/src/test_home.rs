//! The unit tests' own home folder.
//!
//! The app keeps its files under `HOME` (`~/.sandhill`), and some unit
//! tests use the preview cache there. So this test program starts with
//! `HOME` at an empty temporary folder, whatever `HOME` it was given, and
//! deletes that folder when it ends. The screen tests (`tests/`) each set
//! their own. The workflows check that none wrote into the real one.

use std::path::PathBuf;
use std::sync::OnceLock;

static HOME: OnceLock<PathBuf> = OnceLock::new();

/// Run by macOS before `main`: the tests run on several threads at once,
/// and `HOME` must be set before the first of them reads it.
#[used]
#[unsafe(link_section = "__DATA,__mod_init_func")]
static BEFORE_MAIN: extern "C" fn() = use_a_temporary_home;

extern "C" fn use_a_temporary_home() {
    let home = tempfile::Builder::new()
        .prefix("sandhill-app-tests-")
        .tempdir()
        .and_then(|dir| dir.keep().canonicalize())
        .expect("a temporary home folder for the tests");
    // SAFETY: no other thread runs yet, and `delete_home` is a plain
    // function that stays loaded until the program ends.
    unsafe {
        std::env::set_var("HOME", &home);
        libc::atexit(delete_home);
    }
    let _ = HOME.set(home);
}

extern "C" fn delete_home() {
    if let Some(home) = HOME.get() {
        let _ = std::fs::remove_dir_all(home);
    }
}

/// Only looks at the paths, so a failure writes nothing there either.
#[test]
fn the_unit_tests_never_use_this_accounts_home() {
    let home = crate::settings::home().expect("the tests have a home folder");
    let home = home.canonicalize().unwrap_or(home);
    let real = crate::checks::account_home().expect("this account has a home folder");
    assert_ne!(home, real, "a test could write into the real ~/.sandhill");
}
