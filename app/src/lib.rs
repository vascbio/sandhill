//! Sandhill, drawn with the Mac's own views through nsh (Native Shell).
//! Its background program, sandhilld, owns kernels, saved outputs and projects.

pub mod agents;
pub mod cells;
pub mod checks;
pub mod daemon;
pub mod device_menu;
pub mod devices;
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
pub mod panes;
mod plot_image;
pub mod quick;
pub mod quit;
pub mod screens;
pub mod settings;
pub mod shell;
pub mod tasks;
pub mod tree;
pub mod units;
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

/// The projects open at the last quit, read once as Sandhill starts,
/// before the main window saves its own: reopened (`App`), and first in
/// Recent throughout this launch.
static LAST_OPEN: OnceLock<settings::Places> = OnceLock::new();

fn last_open() -> &'static settings::Places {
    LAST_OPEN.get_or_init(settings::last_open_places)
}

pub(crate) fn last_open_projects() -> &'static [settings::Place] {
    &last_open().tabs
}

/// The app's root: it opens the main window (stage 4 of
/// `docs/design/welcome-to-main-window-plan.md`), reopening the projects
/// open at the last quit with the folder named on the command line in
/// front, or on the Start page when there are none. Welcome opens only when
/// asked. Since nsh 0.7 the root itself is an invisible host: only windows
/// the app opens show.
#[component]
pub fn App() -> impl IntoElement {
    let folder = FOLDER.get().cloned().flatten();
    // The check aid's reader lives with the root, so it outlasts the
    // windows (inert without SANDHILL_CHECKS).
    checks::start_reader();
    glass::follow_setting();
    let (tabs, front) = shell::at_start(last_open(), folder.as_deref());
    desktop::open_window(shell::window_spec(tabs, front));
    desktop::on_reopen(reopen);
    view()
}

/// Welcome alone, as Sandhill started before stage 4: kept as the root of
/// the tests of Welcome's own pages until Welcome becomes the Settings
/// window (stage 5).
#[component]
pub fn WelcomeApp() -> impl IntoElement {
    checks::start_reader();
    glass::follow_setting();
    desktop::open_window(welcome::window_spec());
    desktop::on_reopen(reopen);
    view()
}

/// A click on the Dock icon: the main window comes forward, un-minimized.
/// It is always open (closing it quits), but if it isn't, it opens on the
/// Start page. nsh 0.6 brought its launch window forward itself; nsh 0.7
/// leaves it to the app.
fn reopen() {
    if !shell::focus_main() {
        desktop::open_window(shell::window_spec(Vec::new(), 0));
    }
}

/// Makes what every window needs before the first one opens: the tokio
/// runtime of the daemon link.
pub fn init() -> anyhow::Result<()> {
    // Before any window reads the sizes.
    settings::move_old_default_sizes();
    daemon::init_runtime()
}

/// Runs the app (the program's `main`): `sandhill [PROJECT_FOLDER]`.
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
        eprintln!("sandhill: {err:#}");
        return std::process::ExitCode::FAILURE;
    }
    // A folder on this Mac can be given relative to here.
    let folder = std::env::args().nth(1).map(|p| {
        std::fs::canonicalize(&p)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or(p)
    });
    let _ = FOLDER.set(folder);
    // Read before the main window saves its own list.
    let _ = last_open();
    let mut options = AppOptions::default();
    options.app_id = "dev.sandhill.ide".into();
    options.title = "Sandhill".into();
    // The main window sizes itself (`shell::window_spec`).
    options.size = (1200, 800);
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
    sandhill_terminal::register_native_terminal(&options.components);
    run_app(AppSource::Rust(Root::of::<App>()), options)
}
