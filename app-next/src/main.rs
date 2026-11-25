//! Sandhill drawn with the Mac's own views, on nsh (Native Shell): the
//! rewrite of the GPUI app in `app/`, phase 1 of
//! `docs/design/nsh-rewrite-plan.md`. It reaches sandhilld as the GPUI app
//! does, so kernels, saved outputs and projects are the same in both.
//!
//! Usage: `sandhill-next [PROJECT_FOLDER]`.

mod cells;
mod checks;
mod daemon;
mod icons;
#[allow(
    dead_code,
    reason = "the named values of app/src/look.rs, used as screens are ported"
)]
mod look;
mod menus;
mod notebook;
mod settings;
mod tree;
mod window;
mod workbench;

use std::sync::OnceLock;

use nsh_core::{element::Root, prelude::*};
use nsh_platform_macos::{AppOptions, AppSource, Appearance, run_app};
use tracing_subscriber::EnvFilter;

/// The folder named on the command line.
static FOLDER: OnceLock<Option<String>> = OnceLock::new();

#[component]
fn App() -> impl IntoElement {
    let folder = FOLDER.get().cloned().flatten();
    window::project_window(window::Start { folder })
}

// `AppOptions` is non-exhaustive: its fields are set after `default()`.
#[allow(clippy::field_reassign_with_default)]
fn main() -> std::process::ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_writer(std::io::stderr)
        .init();
    if let Err(err) = daemon::init_runtime() {
        eprintln!("sandhill-next: {err:#}");
        return std::process::ExitCode::FAILURE;
    }
    // A folder on this Mac can be given relative to here.
    let folder = std::env::args().nth(1).map(|p| {
        std::fs::canonicalize(&p)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or(p)
    });
    let _ = FOLDER.set(folder);

    let mut options = AppOptions::default();
    options.app_id = "dev.sandhill.ide.next".into();
    options.title = "Sandhill Next".into();
    options.size = (1200, 800);
    // Glass: the window is see-through and the app's root fills it with the
    // `wall` colour over the blur of the desktop.
    options.transparent = settings::glass();
    options.appearance = match settings::appearance().as_deref() {
        Some("light") => Appearance::Light,
        Some("dark") => Appearance::Dark,
        _ => Appearance::System,
    };
    run_app(AppSource::Rust(Root::of::<App>()), options)
}
