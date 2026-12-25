//! Shared setup for tests that can start the daemon or its kernels.

pub mod daemon;
mod kernels;
mod processes;
pub mod steps;
pub mod subprocess;

use std::cell::Cell;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

pub use kernels::{any_kernel, have_kernel, installed, went_without};
pub use processes::TempDir;
pub use sandhill_daemon::test_runtime::{
    daemon_env, figure_rscript, find_kernel, find_real_agent, lacks_agent, list_kernels, pin_env,
    pinned_python, python, python_command, python_has, python_with_ipykernel, r_has, r_lacks,
    r_said_missing, real_agent, test_rscript, write_python_script,
};

pub fn tempdir() -> io::Result<TempDir> {
    sandhill_daemon::test_runtime::enable();
    processes::tempdir()
}

pub fn tempdir_in(base: &Path) -> io::Result<TempDir> {
    sandhill_daemon::test_runtime::enable();
    processes::tempdir_in(base)
}

/// Whether the test that calls this has now run, in a process of its own that
/// this started, and so has nothing left to do. In that process, and in the one
/// that `tools/test.sh` gives each test, the answer is no: the environment is
/// this test's alone.
pub fn ran_apart() -> bool {
    thread_local!(static RAN: Cell<bool> = const { Cell::new(false) });
    let thread = std::thread::current();
    let test = thread.name().expect("called on the test's own thread");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let named = args.iter().filter(|arg| !arg.starts_with('-'));
    if args.iter().any(|arg| arg == "--exact") && named.eq([test]) {
        return false;
    }
    if !RAN.replace(true) {
        let run = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--include-ignored", test])
            .args(args.iter().filter(|arg| *arg == "--nocapture"))
            .stdin(Stdio::null())
            .stderr(Stdio::inherit())
            .output()
            .unwrap();
        print!("{}", String::from_utf8_lossy(&run.stdout));
        assert!(run.status.success(), "it failed in a process of its own");
    }
    true
}

/// Fails for a file of `tests` that its `all.rs` doesn't name: its tests would
/// never run.
pub fn every_file_is_named(all: &str, package: &str) {
    for file in std::fs::read_dir(Path::new(package).join("tests")).unwrap() {
        let file = file.unwrap().file_name().into_string().unwrap();
        if let Some(name) = file.strip_suffix(".rs").filter(|name| *name != "all") {
            let line = format!("mod {name};");
            assert!(all.lines().any(|l| l == line), "tests/all.rs lacks {line}");
        }
    }
}
