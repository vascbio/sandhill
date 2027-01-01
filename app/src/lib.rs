//! Sandhill, drawn with the Mac's own views through nsh (Native Shell).
//! Its background program, sandhilld, owns kernels, saved outputs and projects.

pub mod agents;
mod arrivals;
pub mod cells;
pub mod checks;
pub mod daemon;
pub mod device_menu;
pub mod devices;
mod doc_links;
pub mod documents;
pub mod editor;
pub mod glass;
pub mod guide;
pub mod h5ad;
mod heading_ids;
pub mod icons;
// The image view: microscope files and an immunofluorescence analysis's
// fields (`images/mod.rs`).
pub mod images;
pub mod layout;
pub mod linked_save;
mod live_look;
pub mod locked;
pub mod long_output;
#[allow(
    dead_code,
    reason = "the named values of app/src/look.rs, used as screens are ported"
)]
// In a build for tuning it, made from it (`live_look`).
#[cfg_attr(feature = "live-look", path = "../target/live-look/built/mod.rs")]
pub mod look;
pub mod md_images;
mod md_links;
pub mod media;
pub mod menus;
pub mod meters;
pub mod missing_packages;
#[allow(
    dead_code,
    reason = "today's notebook model, carried over whole and used as screens are ported"
)]
pub mod notebook;
pub mod notices;
pub mod notifications;
pub mod on_disk;
pub mod panes;
mod plot_image;
pub mod plot_window;
pub mod quarto_page;
pub mod quick;
pub mod quit;
pub mod screens;
pub mod settings;
pub mod shell;
pub mod step_news;
pub mod tasks;
#[cfg(test)]
mod test_home;
pub mod title_tabs;
pub mod tree;
pub mod units;
pub mod viewers;
mod web_result;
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
/// A session file named on the command line instead (Q1217).
static OPEN_FILE: OnceLock<Option<String>> = OnceLock::new();

/// The projects open at the last quit, read once as Sandhill starts,
/// before the main window saves its own: first in Recent throughout this
/// launch, one click away. Nothing reopens by itself (stage 2 of
/// `docs/design/done/welcome-back-plan.md`; they reopened from 2026-12-01 to
/// 2026-12-06).
static LAST_OPEN: OnceLock<settings::Places> = OnceLock::new();

fn last_open() -> &'static settings::Places {
    LAST_OPEN.get_or_init(settings::last_open_places)
}

pub(crate) fn last_open_projects() -> &'static [settings::Place] {
    &last_open().tabs
}

/// The app's root: Welcome alone, on Recent (stage 2 of
/// `docs/design/done/welcome-back-plan.md`, as before 2026-12-01), or the main
/// window on the folder named on the command line. The projects open at
/// the last quit are first in Recent; none reopens by itself. Since nsh 0.7
/// the root itself is an invisible host: only windows the app opens show.
#[component]
pub fn App() -> impl IntoElement {
    let folder = FOLDER.get().cloned().flatten();
    #[cfg(feature = "live-look")]
    live_look::start();
    // The check aid's reader lives with the root, so it outlasts the
    // windows (inert without SANDHILL_CHECKS).
    checks::start_reader();
    glass::follow_setting();
    // Last time's projects on a server left alone stay saved (question
    // 445).
    shell::keep_left_out(last_open());
    let _ = match folder {
        Some(folder) => desktop::open_window(shell::window_spec(
            vec![shell::Opening {
                host: sandhill_link::LOCAL.to_string(),
                folder,
            }],
            0,
        )),
        None => desktop::open_window(welcome::window_spec()),
    };
    desktop::on_reopen(reopen);
    // Session files opened by a double-click in Finder (Q1217).
    quick::one_file::listen();
    if let Some(file) = OPEN_FILE.get().cloned().flatten() {
        quick::one_file::open_file(file, false);
    }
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
    // Before any window reads the sizes.
    settings::move_old_default_sizes();
    daemon::init_runtime()
}

/// Runs the app (the program's `main`): `sandhill [PROJECT_FOLDER | SESSION_FILE]`.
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
    notifications::post_for_real();
    look::liquid::ask_the_mac();
    // This Mac's sandhilld is connected to while the window is built.
    daemon::Daemon::connect_early();
    // A folder on this Mac can be given relative to here.
    let folder = std::env::args().nth(1).map(|p| {
        std::fs::canonicalize(&p)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or(p)
    });
    // A session saved as one file opens as a session, not a project.
    let (file, folder) = match folder {
        Some(path) if quick::one_file::is_session_file(&path) => (Some(path), None),
        other => (None, other),
    };
    let _ = OPEN_FILE.set(file);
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
    // With the theme colour Multicolor the Mac gives each app the colour it
    // names: Sandhill's is the crane's navy (Juanjose, 2026-12-20, Q1536),
    // given before the first window so none shows blue.
    nsh_platform_macos::set_app_accent_color(Some(look::both(
        look::MULTICOLOR_ACCENT.0,
        look::MULTICOLOR_ACCENT.1,
    )));
    // The files of the types the bundle declares (`.sandhill-session`)
    // come as `file:` links (`next_open_files`).
    run_app(
        AppSource::Rust(Root::of::<App>().url_schemes([nsh_core::file_type::FILE_SCHEME])),
        options,
    )
}
