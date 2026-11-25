#![cfg(target_os = "macos")]
//! Sandhill's Ghostty-backed terminal for nsh on macOS.

mod emulator;
mod grid_input;
mod keys;
mod native;
mod view;

pub use emulator::GhosttyEmulator;
pub use native::register_native_terminal;
pub use view::*;

type VtResult<T> = Result<T, ghostty_vt::Error>;
