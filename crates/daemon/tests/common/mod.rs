//! Shared setup for tests that can start the daemon or its kernels.
#![allow(dead_code)]

pub mod daemon;
mod kernels;
mod processes;
pub mod steps;
pub mod subprocess;

use std::io;
use std::path::Path;

#[allow(unused_imports)]
pub use kernels::{any_kernel, has_kernel, have_kernel, installed, went_without};
pub use processes::TempDir;
#[allow(unused_imports)]
pub use sandhill_daemon::test_runtime::{
    daemon_env, figure_rscript, find_kernel, find_pinned_python, find_python,
    find_python_with_ipykernel, find_real_agent, lacks_agent, list_kernels, pin_env, pinned_python,
    python, python_command, python_has, python_with_ipykernel, r_has, r_lacks, r_said_missing,
    real_agent, test_rscript, write_python_script,
};

pub fn tempdir() -> io::Result<TempDir> {
    sandhill_daemon::test_runtime::enable();
    processes::tempdir()
}

pub fn tempdir_in(base: &Path) -> io::Result<TempDir> {
    sandhill_daemon::test_runtime::enable();
    processes::tempdir_in(base)
}
