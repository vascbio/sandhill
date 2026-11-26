//! Sandhill drawn with the Mac's own views, on nsh (Native Shell): the
//! rewrite of the GPUI app in `app/`, phase 1 of
//! `docs/design/nsh-rewrite-plan.md`. It reaches sandhilld as the GPUI app
//! does, so kernels, saved outputs and projects are the same in both.
//!

pub mod agents;
pub mod cells;
pub mod checks;
pub mod daemon;
pub mod device_menu;
pub mod documents;
pub mod editor;
pub mod glass;
pub mod guide;
pub mod h5ad;
pub mod icons;
pub mod layout;
pub mod locked;
#[allow(
    dead_code,
    reason = "the named values of app/src/look.rs, used as screens are ported"
)]
pub mod look;
pub mod md_images;
pub mod media;
pub mod menus;
pub mod missing_packages;
#[allow(
    dead_code,
    reason = "today's notebook model, carried over whole and used as screens are ported"
)]
pub mod notebook;
pub mod notices;
pub mod other_app;
pub mod panes;
pub mod quick;
pub mod quit;
pub mod screens;
pub mod settings;
pub mod shell;
pub mod tree;
pub mod viewers;
pub mod welcome;
pub mod window;
pub mod workbench;

use std::sync::OnceLock;

use nsh_core::{
    element::{Root, desktop},
    prelude::*,
};
use nsh_platform_macos::{AppOptions, AppSource, Appearance, run_app};
use tracing_subscriber::EnvFilter;

/// The folder named on the command line.
static FOLDER: OnceLock<Option<String>> = OnceLock::new();

/// Without a folder: the projects open at the last quit, when there were
/// some (`docs/decisions/window.md`, Juanjose, 2026-11-12).
static RESTORE: OnceLock<Option<settings::Places>> = OnceLock::new();

/// The app's root when a folder is given: it opens the main window, on that
/// folder (an empty project without one). Since nsh 0.7 the root itself is
/// an invisible host: only windows the app opens show.
#[component]
pub fn App() -> impl IntoElement {
    let folder = FOLDER.get().cloned().flatten();
    // The check aid's reader lives with the root, so it outlasts the
    // windows (inert without SANDHILL_NEXT_CHECKS).
    checks::start_reader();
    glass::follow_setting();
    match RESTORE.get().cloned().flatten() {
        Some(places) if folder.is_none() => {
            desktop::open_window(shell::restore_spec(places));
        }
        _ => {
            desktop::open_window(shell::window_spec(Some((
                sandhill_link::LOCAL.to_string(),
                folder,
            ))));
        }
    }
    desktop::on_reopen(reopen);
    view()
}

/// The app's root when no folder is given: it opens Welcome, as today's app
/// starts (`docs/decisions/window.md`).
#[component]
pub fn WelcomeApp() -> impl IntoElement {
    checks::start_reader();
    glass::follow_setting();
    desktop::open_window(welcome::window_spec());
    desktop::on_reopen(reopen);
    view()
}

/// A click on the Dock icon: the main window comes forward if it is open,
/// else Welcome. nsh 0.6 brought its launch window forward itself; nsh 0.7
/// leaves it to the app.
fn reopen() {
    if !shell::focus_main() {
        welcome::show();
    }
}

/// Makes what every window needs before the first one opens: the tokio
/// runtime of the daemon link.
pub fn init() -> anyhow::Result<()> {
    daemon::init_runtime()
}

/// Runs the app (the program's `main`): `sandhill-next [PROJECT_FOLDER]`.
// `AppOptions` is non-exhaustive: its fields are set after `default()`.
#[allow(clippy::field_reassign_with_default)]
pub fn run() -> std::process::ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_writer(std::io::stderr)
        .init();
    if let Err(err) = init() {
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

    // Without a folder, the projects of the last quit, else Welcome alone.
    let restore = FOLDER
        .get()
        .is_some_and(Option::is_none)
        .then(|| settings::windows().into_iter().find(|w| !w.tabs.is_empty()))
        .flatten();
    let _ = RESTORE.set(restore.clone());
    let starts_on_welcome = FOLDER.get().is_some_and(Option::is_none) && restore.is_none();
    let mut options = AppOptions::default();
    options.app_id = "dev.sandhill.ide.next".into();
    options.title = "Sandhill Next".into();
    options.size = if starts_on_welcome {
        (welcome::WELCOME_WIDTH as i32, welcome::opening_height())
    } else {
        (1200, 800)
    };
    // Glass: the window is see-through and the app's root fills it with the
    // `wall` colour over the blur of the desktop.
    options.transparent = settings::glass();
    options.appearance = match settings::appearance().as_deref() {
        Some("light") => Appearance::Light,
        Some("dark") => Appearance::Dark,
        _ => Appearance::System,
    };
    // The PDF and picture previews (PDFKit), a view of Sandhill's own.
    media::native::register(&options.components);
    screens::register(&options.components);
    sandhill_next_terminal::register_native_terminal(&options.components);
    let root = if starts_on_welcome {
        Root::of::<WelcomeApp>()
    } else {
        Root::of::<App>()
    };
    run_app(AppSource::Rust(root), options)
}
