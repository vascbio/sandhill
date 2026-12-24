//! Shared setup for tests that can start the daemon or its kernels.
#![allow(dead_code)]

pub mod daemon;
mod processes;
pub mod steps;
pub mod subprocess;

use std::io;
use std::path::Path;

pub use processes::TempDir;
#[allow(unused_imports)]
pub use sandhill_daemon::test_runtime::{
    daemon_env, find_kernel, list_kernels, pin_env, pinned_python, python, python_command,
    python_with_ipykernel, real_agent, write_python_script,
};

pub fn tempdir() -> io::Result<TempDir> {
    sandhill_daemon::test_runtime::enable();
    processes::tempdir()
}

pub fn tempdir_in(base: &Path) -> io::Result<TempDir> {
    sandhill_daemon::test_runtime::enable();
    processes::tempdir_in(base)
}
