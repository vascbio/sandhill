//! A check aid for the phase 1 stop points and their screenshots, inert
//! unless `SANDHILL_CHECKS` names a folder.
//!
//! Then the window reads commands from `<folder>/commands` (one per line,
//! each run once, in order) and appends what it did to `<folder>/log`:
//!
//! - `folder PATH`: open PATH as the project (as File → Open Folder… does
//!   once its dialog answers);
//! - `open REL`: open a file of the project, as a click in the tree does;
//!   `show-tab REL`, `close-tab REL`: a title bar file tab and its close
//!   button; `close-current`: File → Close Tab; `close-answer
//!   save|discard|cancel`: the close card's buttons; `file-tabs`: log the
//!   tabs (the shown one starred), the question and the kernel;
//!   `title-tabs`: log whether the title bar's tabs are folded, the points
//!   they need and their room; `title-tabs-list`: open or close the folded
//!   tab's list;
//! - `toggle REL`: open or close a folder of the tree;
//! - `run N`: run code cell N (from 1), as its Run button does;
//! - `trust`: answer the trust question with Trust Folder; `restricted`:
//!   answer it with Open in Restricted Mode; `ask`: ask it again, as the
//!   title bar's Restricted chip does;
//! - `fold`: the Console's fold button (the Console, Terminal and Jobs
//!   folded to their header, or opened again);
//! - `column left|console|right`: the title bar's sidebar button and its
//!   capsule's Console and right column buttons (`editor`: the middle, as
//!   the ☰ menu's Show editor);
//! - `drag left|right|console BY`: a line dragged BY points (right and
//!   down positive); past half its narrowest a column hides;
//! - `fill left|editor|console|right|none`: that pane fills the window
//!   below the title bar (`none`: the others come back), as a double-click
//!   on its top row does;
//! - `tab NAME`: a pane's tab (files, variables, git, packages on the
//!   left; ai, viewer, help on the right; console, terminal, jobs under
//!   the editor);
//! - `menu`: the title bar's menu, opened or closed; `plus`: the title
//!   bar's `+` (Welcome on the device's page);
//! - `device-menu`: the device capsule's menu, opened or closed;
//!   `device-menu main`: it opened under the ☰ button, as the ☰ menu's
//!   device row does;
//!   `device-menu cpu|mem|gpu|disk`: a resource's details under the
//!   capsule; `device-menu log`: the sandhilld log; `device-menu
//!   disconnect|reconnect`: the menu's Disconnect and Reconnect;
//!   `device-menu resources`: its Manage resources and storage… (Settings
//!   on Resources and Storage, the device ticked) (`crate::device_menu`);
//! - `rendered`: a Markdown document's Rendered view, on or off;
//! - `zoom fit|X`: a preview fitted, or at scale X (1 = actual size);
//!   `page N`: a PDF's page N (from 1); `hand`: the hand tool on or off;
//! - `save`: File → Save; `autosave`: a save Sandhill makes by itself,
//!   as an agent's edit does (a linked data file is not asked about),
//!   logged `autosave: written=true|false` once it has ended;
//!   `agent-edit CODE`: an agent's `add_cell` with CODE in the shown
//!   document, unsaved, logged `agent-edit: added CELL` or
//!   `agent-edit: refused: WHY`;
//!   `agent-delete ID`: an agent's `delete_cell` of cell ID, logged so too;
//! - `pages-loaded`: the web pages in view under a Quarto page's chunks
//!   have loaded, as WebKit says outside tests; `pages-settle`: log how
//!   many of those alive have yet to settle (`quarto_page::live`);
//! - `scroll Y`: scroll the cells to Y points from their top;
//! - `window`: Window → New Window (Welcome); `close`: close the
//!   project (its capsule's ×); `projects`: log the main window's
//!   projects, the one in front starred;
//! - `@N command`: the command in window N (the projects still open, in
//!   the order they opened);
//! - `shot NAME`: save a picture of each of the app's windows as
//!   `<folder>/NAME-<n>.png`, as the window server composites it;
//!   `shot-views NAME`: each window's views drawn by the app itself (a
//!   locked screen included), without their shadows; `shot-layers NAME`:
//!   drawn from their layers (no shadows either);
//! - `wait MS`: wait before the next command; `theme light|dark`: the
//!   windows in Light or Dark at once (not saved); `accent NAME`: a theme
//!   colour of System Settings → Appearance (`multicolor`, `blue`,
//!   `purple`, `pink`, `red`, `orange`, `yellow`, `green`, `graphite`) in
//!   place of the Mac's, or any `#RRGGBB/#RRGGBB` (Light/Dark), `accent
//!   ink` as if the Mac gave none, `accent mac`
//!   the Mac's again, `accent state` logs it; `reduce-motion on|off`:
//!   what Reduce Motion stills stands still, for pictures (views drawn
//!   after it);
//! - `pick PATH|PATH…`: the next file or folder chooser answers with
//!   these paths instead of showing the Mac's open panel;
//! - `latency`: log the daemon-to-screen times measured so far;
//! - `timings`: log the window's stalls since this was last asked (the
//!   engine held for over 50 ms) and where the daemon's latest requests'
//!   time went, stage by stage (`crate::meters`);
//! - `size W H`: make the app's windows W × H points (pictures for
//!   reports are at least 1650 × 962); `frames`: log each visible window's
//!   title, frame and content size in points, as AppKit has them;
//! - `place-main W H [left]`: put the visible check windows on the main display;
//!   `fullscreen`: the project window in or out of full screen;
//! - `copy`: the Edit menu's Copy, sent to the view with the keyboard
//!   (a posted Cmd+C reaches no menu while the screen is locked), and
//!   `select-all`, its Select All; `mouse-click X Y N`: N presses in a
//!   row at one place (three select a text); `click-type X Y KEYS [MS]`: a
//!   press and what is typed after it (`⇥`, `⏎` and `⎋` are Tab, Return and
//!   Escape), at once or with MS between the keys; `selected`: log what
//!   Copy would take now (its length, lines, a sum and its first and last
//!   lines) without putting it on the clipboard, which is the user's;
//!   `compose TEXT`: text an input method has not ended yet, in the view
//!   with the keyboard, logged with where its list of characters opens, and
//!   `compose-end TEXT`, what it ends as;
//! - `press KEYS`: a key pressed in the project window (`mod+z`: a letter,
//!   a digit, `space`, `tab`, `enter`, `escape`, `up`, `down`, `left`, `right`,
//!   `pageup`, `pagedown`, `home`, `end`, `plus` or `minus`, alone or with
//!   `mod`, `shift`,
//!   `alt` or `ctrl`), posted as the system posts
//!   one, so the keymap and the menus see it (the keyboard stays with the
//!   app that has it); `press-view KEYS`: the same keys given straight to
//!   the view with the window's keyboard, as a key window would (a locked
//!   screen gives a posted key to no window; menus don't see these);
//! - `mouse-drag X1 Y1 X2 Y2`: the mouse pressed at (X1, Y1), moved to
//!   (X2, Y2) in steps and let go, in points from the top left of the
//!   project window's content, posted as the system posts them;
//!   `mouse-move X Y`: the pointer resting at (X, Y), without moving the
//!   Mac's own pointer (what is under it shows its hover);
//!   `mouse-down X Y` and `mouse-up X Y`: the left button pressed and let
//!   go there, alone (a press held for a picture of its pressed look,
//!   then let go away from what was pressed, so it does nothing);
//! - `wheel X Y DX DY N`: a mouse's wheel turned N notches of DX and DY
//!   lines each at (X, Y), 80 ms apart (down and right positive; a slow
//!   turn's notch is 0.1); `fingers X Y DX DY N [flick]`: two fingers
//!   moving N times by DX and DY points on a trackpad there, 8 ms apart,
//!   then lifted, or lifted as they move, so that the view glides on. As the
//!   system sends them, to the window alone;
//! - `appearance`: log the theme used to draw and each visible window's
//!   AppKit appearance alongside the application's inherited appearance;
//! - `data-pop-out`: open the active Data Explorer table in its own window;
//! - `data-open SESSION NAME`, `data-save-csv`: show a table and use its
//!   Export → Save as CSV… action; `data-csv-save`: press Save in its chooser;
//! - `project-choose [NAME|replace]`: confirm the server project chooser;
//!   `project-choose-folder NAME`: enter a folder in it;
//! - `data-select R0 C0 R1 C1`: select the active table's cells from row R0,
//!   column C0 to row R1, column C1, as a drag does (rows as shown, columns
//!   counted from the `#` column, 0); `data-copy`: copy the block, as ⌘C
//!   does, and log what was copied or why nothing was (`data-copy names`:
//!   as right-click ▸ Copy with Names);
//! - `data-fold N`: unfold column N's statistics in the active table's
//!   column list; `data-summary N`: log what the list has of column N (its
//!   distinct and missing counts and the values it colours);
//! - `minimize` / `unminimize`: every window of the app into the Dock, or
//!   back;
//! - `front` / `back`: put the app's windows in front of every other app's
//!   (without taking the keyboard), or behind them again;
//! - `key` / `release`: make the app active with its front window the key
//!   window (the active look of materials; send it twice, as the app
//!   becomes active a moment later), or give the keyboard back;
//! - `views`: log the views under each window's content view (the glass
//!   is a `SandhillGlass`), with their layers' filters;
//! - `bottom console|terminal|jobs`, `console-start KERNEL`, `console-run CODE`,
//!   `console-history older|newer`, `console-stop`, `console-type TEXT`
//!   (typed at the input's caret), `console-tab` (Tab there),
//!   `console-enter` (Enter there: finished code runs, unfinished code gets
//!   a `+` line);
//! - `terminal-new`, `terminal-pick N`, `terminal-run COMMAND`, `terminal-keys TEXT`,
//!   `terminal-scroll LINES` (negative goes back), `terminal-screen`,
//!   `terminal-select X1 Y1 X2 Y2` (in grid cells), `terminal-selection`,
//!   `terminal-close` (the shown terminal, as its ×), `terminal-list` (the
//!   folded tabs' list, opened or closed), `terminal-bar` (log how many
//!   terminals there are and whether their tabs show, folded or not);
//! - `job-start COMMAND`, `job-latest`, `quit` (at once);
//! - `project-settings`: Project settings… (the title bar menu's);
//!   `project-settings close`: its Not now or Cancel (called `settings`
//!   until 2026-12-01; `settings` now means `welcome`);
//! - `samples factor NAME SAMPLE=LEVEL,…` (a factor with each sample's
//!   level, the first level the reference),
//!   `samples levels|rename FACTOR`, `samples keep SAMPLE on|off`,
//!   `samples combine`, `samples new`, `samples done`, `samples state`,
//!   `samples select SAMPLE [shift|cmd|shift+cmd]` (a click on its row),
//!   `samples level FACTOR SAMPLE LEVEL|-` (a level from its row's
//!   arrow: every picked row when it is one of them), `samples fill
//!   FACTOR` (Fill from Names…), `samples fill-part N`, `samples
//!   fill-text N TEXT`, `samples fill-level N TEXT`, `samples fill-drop
//!   N`, `samples fill-apply`, `samples rename-level FACTOR N [TEXT]`
//!   (Rename… on a level in Levels…, TEXT typed), `samples drag FROM TO`
//!   (a factor's column held mid-drag over column TO) and `samples drop`
//!   (let go): Your samples' menus and panels
//!   (`quick::samples::view::check`);
//! - `quit-ask`: ⌘Q's question; `quit-answer keep|stop|force|cancel`;
//!   `close-window`: the main window's red button (its projects close
//!   one by one, then Welcome comes back);
//! - `welcome COMMAND`: one of Welcome's (`src/welcome/checks.rs`);
//!   `settings COMMAND` is another name for it (the window was the
//!   Settings window from 2026-12-01 to 2026-12-06);
//! - `agent new|history|models|dismiss|draft|attach|mention|send|status`:
//!   the AI pane in this project window;
//! - `quick ...`: Explore a Table's session and Guide (`crate::quick::checks`);
//! - `guide COMMAND`: the Guide's (`crate::guide::checks`);
//! - `signal COMMAND`: the Signal tab's (`open`, `go`, `groups`,
//!   `every`, `zoom`, `pan`, `hover`, `close`, `state`, `drag`:
//!   `crate::panes::signal::checks`);
//! - `cellmap COMMAND`: the cell map tab's (`made-up`, `open`, `state`,
//!   `fit`, `zoom`, `pan`, `colour`, `hover`, `sweep`...:
//!   `crate::panes::side::cellmap::checks`);
//! - `image COMMAND`: the image view's (`field`, `channel`, `range`,
//!   `auto`, `same`, `z`, `next`, `filter`, `zoom`, `pointer`, `series`,
//!   `make`, `cancel`, `state`...: `crate::images::checks`);
//! - the editor's commands (`crate::editor::checks`): find, replace,
//!   placing the caret and typing in an editor, completion and hover.
//!
//! It exists because the Macs these checks run on may not let a terminal
//! record the screen or send clicks; the app can always picture its own
//! windows.

use std::path::PathBuf;
use std::time::Duration;

use nsh_core::prelude::*;

use crate::workbench::Workbench;

pub fn folder() -> Option<PathBuf> {
    std::env::var_os("SANDHILL_CHECKS").map(PathBuf::from)
}

/// Holds Copy the Tracks between two pieces while the check aid's folder
/// has a `hold-copy` file, so the copy under way can be pictured (at
/// most ten minutes).
pub(crate) async fn hold_copy() {
    let Some(hold) = folder().map(|dir| dir.join("hold-copy")) else {
        return;
    };
    for _ in 0..3000 {
        if !hold.is_file() {
            break;
        }
        timer(Duration::from_millis(200)).await;
    }
}

/// Lets the headless device test inspect a notebook mid-reopen.
pub(crate) async fn hold_notebook_restore() {
    hold("hold-notebook-restore").await;
}

/// Lets a test act between reading a file changed on disk and saying so
/// (`tests/open_file_on_disk.rs`).
pub(crate) async fn hold_disk_change() {
    hold("hold-disk-change").await;
}

/// Lets a test type while a file is renamed (`tests/editors_made_again.rs`).
pub(crate) async fn hold_rename() {
    hold("hold-rename").await;
}

/// Waits here while the checks folder holds the file `name` (10 s at most),
/// and says so in `name.waiting`.
async fn hold(name: &str) {
    let Some(hold) = folder().map(|dir| dir.join(name)) else {
        return;
    };
    if hold.is_file() {
        let _ = std::fs::write(hold.with_extension("waiting"), "");
        for _ in 0..200 {
            timer(Duration::from_millis(50)).await;
            if !hold.is_file() {
                break;
            }
        }
    }
}

/// This account's own home folder, whatever `HOME` says.
pub(crate) fn account_home() -> Option<PathBuf> {
    // SAFETY: getpwuid returns this process's own account entry or null.
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        (!pw.is_null()).then(|| {
            PathBuf::from(
                std::ffi::CStr::from_ptr((*pw).pw_dir)
                    .to_string_lossy()
                    .into_owned(),
            )
        })
    }
    .and_then(|h| h.canonicalize().ok())
}

/// Whether the check aid may press a button that installs or writes
/// outside a project (Set Up, Install…): only in a test home, never in this
/// account's real one, and only for a folder inside that test home.
pub fn may_install(folder: &std::path::Path) -> Result<(), String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .and_then(|h| h.canonicalize().ok())
        .ok_or("HOME isn't set")?;
    let real = account_home().ok_or("couldn't read this account's home")?;
    if home == real || real.starts_with(&home) {
        return Err("the check aid installs only in a test home, not this account's".into());
    }
    let inside = folder
        .ancestors()
        .find(|p| p.exists())
        .and_then(|p| p.canonicalize().ok())
        .is_some_and(|p| p.starts_with(&home));
    if !inside {
        return Err(format!("{} isn't inside the test home", folder.display()));
    }
    Ok(())
}

thread_local! {
    /// The paths the next file or folder chooser answers with (`pick`).
    static PICK: std::cell::RefCell<Option<Vec<PathBuf>>> = const { std::cell::RefCell::new(None) };
}

/// The app's file and folder choosers: the Mac's open panel, or, with
/// checks on, the paths a `pick` command queued for the next one.
pub fn pick_paths(
    dialog: OpenDialog,
) -> impl std::future::Future<Output = Result<Option<Vec<PathBuf>>, String>> + 'static {
    let queued = folder().and_then(|_| PICK.with(|p| p.borrow_mut().take()));
    let shown = queued.is_none().then(|| dialog.show());
    async move {
        match (queued, shown) {
            (Some(paths), _) => Ok(Some(paths)),
            (None, Some(answer)) => answer.await,
            (None, None) => Ok(None),
        }
    }
}

/// The open panel's answer, once it is closed.
type Picked =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<Option<Vec<PathBuf>>, String>>>>;

/// What the Mac's open panel asks for: files, folders or both, one or
/// several.
pub struct OpenDialog {
    dialog: nsh_core::file_dialog::FileDialog,
    folders: bool,
    multiple: bool,
}

impl OpenDialog {
    pub fn files() -> Self {
        Self {
            dialog: nsh_core::prelude::file_dialog(),
            folders: false,
            multiple: false,
        }
    }

    pub fn folders() -> Self {
        Self {
            folders: true,
            ..Self::files()
        }
    }

    /// A file or a folder, in one panel.
    pub fn files_and_folders() -> Self {
        Self::files().filter(nsh_platform_macos::folders_too())
    }

    pub fn multiple(mut self, multiple: bool) -> Self {
        self.multiple = multiple;
        self
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.dialog = self.dialog.title(title);
        self
    }

    pub fn button_label(mut self, label: impl Into<String>) -> Self {
        self.dialog = self.dialog.button_label(label);
        self
    }

    /// The folder it starts in.
    pub fn directory(mut self, folder: impl Into<PathBuf>) -> Self {
        self.dialog = self.dialog.directory(folder);
        self
    }

    pub fn filter(mut self, filter: nsh_core::file_dialog::FileFilter) -> Self {
        self.dialog = self.dialog.filter(filter);
        self
    }

    /// The paths picked; none when cancelled.
    fn show(self) -> Picked {
        let dialog = self.dialog;
        if self.multiple {
            let picked = if self.folders {
                dialog.open_folders()
            } else {
                dialog.open_files()
            };
            return Box::pin(
                async move { Ok(Some(picked.await?).filter(|paths| !paths.is_empty())) },
            );
        }
        let picked = if self.folders {
            dialog.open_folder()
        } else {
            dialog.open_file()
        };
        Box::pin(async move { Ok(picked.await?.map(|path| vec![path])) })
    }
}

fn log(dir: &std::path::Path, line: &str) {
    use std::io::Write;
    tracing::info!(target: "sandhill::checks", "{line}");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("log"))
    {
        let _ = writeln!(f, "{line}");
    }
}

thread_local! {
    /// Every project window's workbench, in the order they opened: `@N`
    /// before a command sends it to window N.
    static WINDOWS: std::cell::RefCell<Vec<Workbench>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Starts reading commands for `wb`'s window, when checks are on. One
/// reader serves every window, so a `window` command does not run twice.
pub fn start(wb: &Workbench) {
    if folder().is_none() {
        return;
    }
    WINDOWS.with(|w| w.borrow_mut().push(wb.clone()));
    start_reader();
}

thread_local! {
    static READING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Starts the command reader once, from the first window that opens: a
/// project window or Welcome.
pub fn start_reader() {
    let Some(dir) = folder() else {
        return;
    };
    if READING.with(|r| r.replace(true)) {
        return;
    }
    crate::meters::start();
    let done = std::rc::Rc::new(std::cell::Cell::new(0usize));
    log(&dir, "checks: reading commands");
    let busy = std::rc::Rc::new(std::cell::Cell::new(false));
    set_interval(Duration::from_millis(250), move || {
        if busy.get() {
            return;
        }
        let text = std::fs::read_to_string(dir.join("commands")).unwrap_or_default();
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        if lines.len() <= done.get() {
            return;
        }
        let line = lines[done.get()].trim().to_string();
        done.set(done.get() + 1);
        busy.set(true);
        let (dir, busy) = (dir.clone(), busy.clone());
        spawn(async move {
            run(&dir, &line).await;
            busy.set(false);
        });
    });
}

async fn run(dir: &std::path::Path, line: &str) {
    // `@N command`: project window N (from 1).
    let (n, line): (usize, &str) = match line.strip_prefix('@').and_then(|l| l.split_once(' ')) {
        Some((n, rest)) => (n.parse().unwrap_or(1), rest),
        None => (1, line),
    };
    let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
    let arg = arg.trim().to_string();
    // Welcome's own commands (`welcome page general`...); `settings` is
    // another name for them, as from 2026-12-01 to 2026-12-06.
    if cmd == "settings" || cmd == "welcome" {
        match crate::welcome::checks::run(&arg).await {
            Ok(said) => log(dir, &format!("did: {line}{said}")),
            Err(err) => log(dir, &format!("{line}: {err}")),
        }
        return;
    }
    let needs_window = matches!(
        cmd,
        "folder"
            | "open"
            | "data-open"
            | "data-save-csv"
            | "data-csv-save"
            | "project-choose"
            | "project-choose-folder"
            | "show-tab"
            | "close-tab"
            | "close-current"
            | "close-answer"
            | "file-tabs"
            | "title-tabs"
            | "title-tabs-list"
            | "toggle"
            | "trust"
            | "restricted"
            | "ask"
            | "menu"
            | "project-settings"
            | "agent"
            | "quick"
            | "guide"
            | "pane"
            | "column"
            | "drag"
            | "tab"
            | "rendered"
            | "zoom"
            | "page"
            | "hand"
            | "save"
            | "document"
            | "autosave"
            | "agent-edit"
            | "agent-delete"
            | "run"
            | "scroll"
            | "close"
            | "latency"
            | "timings"
            | "samples"
            | "device-menu"
            | "plus"
            | "image"
    );
    // Window N among the projects still open: a closed project's
    // workbench is gone, and a command sent to it would never finish.
    let found = WINDOWS.with(|w| {
        let shell = crate::shell::Shell::current_shell();
        w.borrow()
            .iter()
            .filter(|wb| shell.as_ref().is_some_and(|s| s.id_of(wb).is_some()))
            .nth(n.saturating_sub(1))
            .cloned()
    });
    if found.is_none() && needs_window {
        log(dir, &format!("{line}: there is no project window {n}"));
        return;
    }
    // Commands for the app, not a window, need none.
    let wb = || found.clone().expect("a project window");
    match cmd {
        "" => return,
        "pick" => {
            let paths: Vec<PathBuf> = arg.split('|').map(PathBuf::from).collect();
            PICK.with(|p| *p.borrow_mut() = Some(paths));
        }
        "wait" => {
            let ms: u64 = arg.parse().unwrap_or(1000);
            timer(Duration::from_millis(ms)).await;
        }
        // Light or Dark at once, not saved: each state pictured in both.
        "reduce-motion" => crate::look::motion::CHECK_STILL
            .store(arg == "on", std::sync::atomic::Ordering::Relaxed),
        // A theme colour of System Settings → Appearance in place of the
        // Mac's, as AppKit gives it (`look::MAC_ACCENTS`); `ink` as if the
        // Mac gave none; `mac` the Mac's again; `state` logs what shows.
        "accent" => {
            use crate::look::{self, rgb_hex};
            let shown = match arg.as_str() {
                "state" => {
                    let shade = |c: AdaptiveColor| {
                        format!("#{:06X}/#{:06X}", rgb_hex(c.light), rgb_hex(c.dark))
                    };
                    let mac = look::system_accent().map_or("none".to_owned(), shade);
                    log(
                        dir,
                        &format!(
                            "accent: mac {mac} drawn {} words {} mark {}",
                            shade(look::accent()),
                            shade(look::on_accent()),
                            shade(look::accent_mark())
                        ),
                    );
                    return;
                }
                "mac" => None,
                "ink" => Some(None),
                name => {
                    // A pair of shades, `#RRGGBB/#RRGGBB` (Light/Dark), or
                    // a theme colour's name.
                    let pair = name.split_once('/').and_then(|(l, d)| {
                        let shade = |s: &str| u32::from_str_radix(s.strip_prefix('#')?, 16).ok();
                        Some((shade(l)?, shade(d)?))
                    });
                    let named = look::MAC_ACCENTS
                        .iter()
                        .find(|(n, ..)| *n == name)
                        .map(|(_, light, dark)| (*light, *dark));
                    match pair.or(named) {
                        Some((light, dark)) => Some(Some(look::both(light, dark))),
                        None => {
                            log(dir, &format!("{line}: no theme colour {name}"));
                            return;
                        }
                    }
                }
            };
            look::show_accent(shown);
        }
        "theme" => set_color_scheme(match arg.as_str() {
            "dark" => Appearance::Dark,
            "light" => Appearance::Light,
            _ => Appearance::System,
        }),
        "folder" => wb().open_project(arg.clone()),
        "open" => wb().open_file(arg.clone()),
        "data-open" => {
            if let Some((session, name)) = arg.split_once(' ') {
                let wb = wb();
                wb.side.data.open(&wb, session.into(), vec![name.into()]);
            }
        }
        "data-save-csv" => crate::panes::side::data::check_save_csv(&wb()),
        "data-csv-save" => {
            if let Some(dialog) = wb().project_chooser.get_untracked() {
                dialog.choose();
            }
        }
        "project-choose" | "project-choose-folder" => {
            if let Some(dialog) = wb().project_chooser.get_untracked() {
                if cmd == "project-choose-folder" {
                    dialog.click(&arg);
                } else {
                    dialog.check_save(&arg);
                }
            }
        }
        "show-tab" => wb().open_file(arg.clone()),
        "close-tab" => wb().close_tab(arg.clone()),
        "close-current" => wb().close_file(),
        "close-answer" => wb().answer_save(match arg.as_str() {
            "save" => crate::workbench::SaveAnswer::Save,
            "discard" | "close" => crate::workbench::SaveAnswer::Discard,
            _ => crate::workbench::SaveAnswer::Cancel,
        }),
        "file-tabs" => {
            let wb = wb();
            let shown = wb.open_file.get_untracked();
            let dirty = wb.unsaved_tabs();
            let tabs: Vec<String> = wb
                .tabs
                .get_untracked()
                .into_iter()
                .map(|t| {
                    format!(
                        "{}{}{}",
                        if shown.as_deref() == Some(t.as_str()) {
                            "*"
                        } else {
                            ""
                        },
                        t,
                        if dirty.contains(&t) { " (unsaved)" } else { "" }
                    )
                })
                .collect();
            log(
                dir,
                &format!(
                    "file-tabs: {} · asking={:?} · session={:?} · console={:?} · linked={:?}",
                    tabs.join(" | "),
                    wb.asking_save.get_untracked(),
                    wb.session.get_untracked(),
                    wb.bottom.console.kernel().map(|(id, _)| id),
                    wb.linked
                        .shown
                        .get_untracked()
                        .map(|(_, original)| original)
                ),
            );
        }
        // The title bar's tabs: folded or not, what they need and their
        // room (`title_tabs`); and the folded tab's list, opened or closed.
        "title-tabs" => {
            let wb = wb();
            log(dir, &wb.title_tabs.check(&wb));
            return;
        }
        "title-tabs-list" => wb().title_tabs.list.update(|l| *l = !*l),
        "toggle" => wb().toggle_folder(&arg),
        "trust" => wb().trust(),
        "restricted" => wb().asking_trust.set(false),
        "ask" => wb().asking_trust.set(true),
        "menu" => wb().main_menu.update(|m| *m = !*m),
        "plus" => crate::shell::plus_pressed(&wb().host),
        "device-menu" => {
            if let Err(err) = crate::device_menu::check(&wb(), &arg) {
                log(dir, &format!("{line}: {err}"));
                return;
            }
        }
        "project-settings" if arg == "close" => crate::welcome::project_settings::close(&wb()),
        "project-settings" => crate::welcome::project_settings::show(&wb()),
        "quick" => match crate::quick::checks::run(&wb(), &arg) {
            Ok(said) => log(dir, &format!("did: {line}{said}")),
            Err(err) => log(dir, &format!("{line}: {err}")),
        },
        "samples" => match crate::quick::samples::view::check(&wb(), &arg) {
            Ok(said) => log(dir, &format!("did: {line}{said}")),
            Err(err) => log(dir, &format!("{line}: {err}")),
        },
        "signal" => match crate::panes::signal::checks::run(&wb(), &arg).await {
            Ok(said) => log(dir, &format!("did: {line}: {said}")),
            Err(err) => log(dir, &format!("{line}: {err}")),
        },
        "cellmap" => match crate::panes::side::cellmap::checks::run(&wb(), &arg).await {
            Ok(said) => log(dir, &format!("did: {line}{said}")),
            Err(err) => log(dir, &format!("{line}: {err}")),
        },
        "image" => match crate::images::checks::run(&wb(), &arg) {
            Ok(said) => log(dir, &format!("did: {line}{said}")),
            Err(err) => log(dir, &format!("{line}: {err}")),
        },
        "agent" => match crate::agents::checks::run(&wb(), &arg) {
            Ok(Some(message)) => log(dir, &message),
            Ok(None) => {}
            Err(err) => {
                log(dir, &format!("agent: {err}"));
                return;
            }
        },
        "guide" => match crate::guide::checks::run(&wb(), &arg) {
            Ok(Some(message)) => log(dir, &message),
            Ok(None) => {}
            Err(err) => {
                log(dir, &format!("guide: {err}"));
                return;
            }
        },
        "rendered" => wb().markdown_rendered.update(|r| *r = !*r),
        "zoom" => wb().preview.zoom.set(arg.parse::<f64>().ok()),
        "page" => wb()
            .preview
            .page
            .set(arg.parse::<usize>().unwrap_or(1).saturating_sub(1)),
        "hand" => wb().preview.hand.update(|h| *h = !*h),
        "save" => wb().save(),
        // The shown script's editor: its caret, scroll, whether ⌘Z has
        // something to take back, whether it is unsaved, and its text
        // (`crate::on_disk`).
        "document" => {
            let wb = wb();
            let said = match wb.find.editor(0) {
                Some((api, _)) => {
                    let caret = api
                        .selections()
                        .last()
                        .map(|s| format!("{}:{}", s.head.line, s.head.column))
                        .unwrap_or_default();
                    format!(
                        "document: caret={caret} scroll={:.0} undo={} dirty={} keyboard={} text={:?}",
                        api.scroll_offset().y.0,
                        api.can_undo(),
                        wb.dirty.get_untracked(),
                        wb.find.focused_order() == Some(0),
                        api.value(),
                    )
                }
                None => "document: none".to_string(),
            };
            log(dir, &said);
            return;
        }
        // A test's driver runs no WebKit to say that a page loaded.
        "pages-loaded" => wb().page.pages_loaded(),
        "pages-settle" => {
            let left = wb().page.pages_to_settle();
            log(dir, &format!("pages-settle: {left} left"));
            return;
        }
        "autosave" => {
            let (tx, rx) = tokio::sync::oneshot::channel();
            wb().autosave_then(move |written| {
                let _ = tx.send(written);
            });
            let written = rx.await.unwrap_or(false);
            log(dir, &format!("autosave: written={written}"));
        }
        "agent-edit" | "agent-delete" => {
            let wb = wb();
            let file = wb
                .notebook
                .get_untracked()
                .map(|nb| nb.path)
                .unwrap_or_default();
            let mut params = serde_json::json!({"file": file, "by": "Codex"});
            let (method, field, did) = match cmd {
                "agent-edit" => ("add_cell", "code", "added"),
                _ => ("delete_cell", "cell_id", "deleted"),
            };
            params[field] = arg.clone().into();
            let said = match crate::agents::make_edit(&wb, method, &params) {
                Ok((cell, _)) => format!("{did} {cell}"),
                Err(err) => format!("refused: {err:#}"),
            };
            log(dir, &format!("agent-edit: {said}"));
        }
        "fold" => wb().layout.fold_console(),
        "column" => {
            use crate::layout::Panel;
            let l = wb().layout;
            match arg.as_str() {
                "files" | "left" => l.toggle_column(Panel::Left),
                "editor" => l.toggle_column(Panel::Editor),
                "console" => crate::window::toggle_console(l),
                _ => l.toggle_column(Panel::Right),
            }
        }
        "fill" => {
            use crate::layout::Panel;
            let l = wb().layout;
            match arg.as_str() {
                "left" | "files" => l.fill(Panel::Left),
                "editor" => l.fill(Panel::Editor),
                "console" => l.fill(Panel::Console),
                "right" | "agents" => l.fill(Panel::Right),
                _ => l.unfill(),
            }
        }
        "drag" => {
            use crate::layout::Split;
            let mut parts = arg.split_whitespace();
            let split = match parts.next().unwrap_or("") {
                "left" | "files" => Split::Left,
                "right" | "agents" => Split::Right,
                _ => Split::Console,
            };
            let by: f32 = parts.next().and_then(|b| b.parse().ok()).unwrap_or(0.0);
            wb().layout.drag_start(split);
            wb().layout.drag_move(split, by);
            wb().layout.drag_end();
        }
        "tab" => {
            use crate::layout::{ConsoleTab, LeftTab, RightTab};
            let l = wb().layout;
            match arg.as_str() {
                "files" => l.pick(LeftTab::Files),
                "variables" => l.pick(LeftTab::Variables),
                "git" => l.pick(LeftTab::Git),
                "packages" => l.pick(LeftTab::Packages),
                "ai" => l.pick(RightTab::Ai),
                "viewer" => l.pick(RightTab::Viewer),
                "help" => l.pick(RightTab::Help),
                "console" => l.console_tab.set(ConsoleTab::Console),
                "terminal" => l.console_tab.set(ConsoleTab::Terminal),
                _ => l.console_tab.set(ConsoleTab::Jobs),
            }
        }
        "run" => {
            let n: usize = arg.parse().unwrap_or(1);
            let wb = wb();
            let id = wb.notebook.with_untracked(|nb| {
                nb.as_ref().and_then(|nb| {
                    nb.cells
                        .iter()
                        .filter(|c| c.kind == crate::notebook::CellKind::Code)
                        .nth(n.saturating_sub(1))
                        .map(|c| c.id.clone())
                })
            });
            match id {
                Some(id) => wb.run_cell(id),
                None => log(dir, &format!("run {n}: no such code cell")),
            }
        }
        "scroll" => {
            let y: f32 = arg.parse().unwrap_or(0.0);
            // From its top, which stands under the strip.
            let over = untracked(|| crate::cells::strip_over(&wb()));
            wb().cells_scroll
                .scroll_to(point(px(0.0), px(y - over)), false);
        }
        "window" => crate::menus::new_window(),
        // Closes window N's project (its capsule's ×).
        "close" => {
            crate::shell::close_project(&wb());
        }
        "projects" => {
            let listed = crate::shell::Shell::current_shell()
                .map(|s| {
                    let current = s.current.get_untracked();
                    s.entries
                        .get_untracked()
                        .iter()
                        .map(|e| {
                            let mark = if Some(e.id) == current { "*" } else { "" };
                            let path = s
                                .workbench(e.id)
                                .and_then(|w| w.project_path())
                                .unwrap_or_else(|| e.folder.clone());
                            format!("{mark}{}:{path}", e.host)
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_else(|| "no main window".into());
            log(dir, &format!("projects: {listed}"));
            return;
        }
        "windows" => {
            let n = WINDOWS.with(|w| w.borrow().len());
            log(dir, &format!("windows: {n} opened"));
        }
        "latency" => log(
            dir,
            &format!(
                "latency: {}",
                wb().latency().unwrap_or_else(|| "no events yet".into())
            ),
        ),
        "timings" => {
            thread_local! {
                /// The last of the daemon's records already logged.
                static SEEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
            }
            log(dir, &format!("timings: {}", crate::meters::stalls()));
            let Some(daemon) = wb().daemon() else {
                log(dir, "timings: not connected");
                return;
            };
            let after = SEEN.with(std::cell::Cell::get);
            match daemon
                .call::<Vec<sandhill_proto::Timing>>(sandhill_proto::Call::Timings { after })
                .await
            {
                Ok(timings) => {
                    if let Some(last) = timings.last() {
                        SEEN.with(|seen| seen.set(last.seq));
                    }
                    for timing in &timings {
                        log(dir, &format!("timings: {}", crate::meters::line(timing)));
                    }
                }
                Err(err) => log(dir, &format!("timings: {err:#}")),
            }
        }
        "shot" => {
            let out = dir.to_path_buf();
            let name = arg.clone();
            let saved = run_on_main_thread(move || shoot(&out, &name)).await;
            match saved {
                Ok(Ok(files)) => log(dir, &format!("shot: {}", files.join(", "))),
                Ok(Err(err)) => log(dir, &format!("shot {arg}: {err}")),
                Err(err) => log(dir, &format!("shot {arg}: {err:?}")),
            }
            return;
        }
        "shot-views" => {
            let out = dir.to_path_buf();
            let name = arg.clone();
            let saved = run_on_main_thread(move || shoot_views(&out, &name)).await;
            match saved {
                Ok(Ok(files)) => log(dir, &format!("shot: {}", files.join(", "))),
                Ok(Err(err)) => log(dir, &format!("shot-views {arg}: {err}")),
                Err(err) => log(dir, &format!("shot-views {arg}: {err:?}")),
            }
            return;
        }
        "shot-layers" => {
            let out = dir.to_path_buf();
            let name = arg.clone();
            let saved = run_on_main_thread(move || shoot_layers(&out, &name)).await;
            match saved {
                Ok(Ok(files)) => log(dir, &format!("shot: {}", files.join(", "))),
                Ok(Err(err)) => log(dir, &format!("shot-layers {arg}: {err}")),
                Err(err) => log(dir, &format!("shot-layers {arg}: {err:?}")),
            }
            return;
        }
        "place-main" => {
            let mut wh = arg.split_whitespace().filter_map(|v| v.parse::<f64>().ok());
            let (w, h) = (wh.next().unwrap_or(1650.0), wh.next().unwrap_or(962.0));
            let left = arg.split_whitespace().last() == Some("left");
            let moved = run_on_main_thread(move || place_on_main(w, h, left)).await;
            match moved {
                Ok(Ok(())) => {}
                Ok(Err(err)) => {
                    log(dir, &err);
                    return;
                }
                Err(err) => {
                    log(dir, &format!("{err:?}"));
                    return;
                }
            }
        }
        "fullscreen" => {
            let toggled = run_on_main_thread(full_screen).await;
            match toggled {
                Ok(Ok(())) => {}
                Ok(Err(err)) => {
                    log(dir, &err);
                    return;
                }
                Err(err) => {
                    log(dir, &format!("{err:?}"));
                    return;
                }
            }
        }
        "press" | "press-view" => {
            let keys = arg.clone();
            let direct = cmd == "press-view";
            match run_on_main_thread(move || press(&keys, direct)).await {
                Ok(Ok(())) => {}
                Ok(Err(err)) => {
                    log(dir, &err);
                    return;
                }
                Err(err) => {
                    log(dir, &format!("{err:?}"));
                    return;
                }
            }
        }
        "compose" | "compose-end" => {
            let (text, end) = (arg.clone(), cmd == "compose-end");
            match run_on_main_thread(move || compose(&text, end)).await {
                Ok(Err(err)) => {
                    log(dir, &err);
                    return;
                }
                Ok(Ok(Some((x, y)))) => {
                    log(dir, &format!("compose: the list opens at {x:.0},{y:.0}"));
                }
                _ => {}
            }
        }
        "mouse-move" | "mouse-down" | "mouse-up" => {
            let v: Vec<f64> = arg
                .split_whitespace()
                .filter_map(|v| v.parse().ok())
                .collect();
            let [x, y] = v[..] else {
                log(dir, &format!("{cmd} needs X Y"));
                return;
            };
            let kind = match cmd {
                "mouse-move" => Mouse::Move,
                "mouse-down" => Mouse::Down,
                _ => Mouse::Up,
            };
            if let Ok(Err(err)) = run_on_main_thread(move || mouse(kind, x, y)).await {
                log(dir, &err);
                return;
            }
        }
        // N presses in a row at one place (2: a word, 3: a text).
        "mouse-click" => {
            let v: Vec<f64> = arg
                .split_whitespace()
                .filter_map(|v| v.parse().ok())
                .collect();
            let [x, y, n] = v[..] else {
                log(dir, "mouse-click needs X Y N");
                return;
            };
            for click in 1..=n as isize {
                for kind in [Mouse::Down, Mouse::Up] {
                    if let Ok(Err(err)) =
                        run_on_main_thread(move || mouse_click(kind, x, y, click)).await
                    {
                        log(dir, &err);
                        return;
                    }
                    timer(Duration::from_millis(30)).await;
                }
            }
        }
        // A press and what is typed after it, in the event queue at once: a
        // key that comes before the app has answered the press.
        "click-type" => {
            let v: Vec<&str> = arg.split_whitespace().collect();
            let (Some(x), Some(y), Some(keys)) = (
                v.first().and_then(|v| v.parse().ok()),
                v.get(1).and_then(|v| v.parse().ok()),
                v.get(2),
            ) else {
                log(dir, "click-type needs X Y KEYS [MS]");
                return;
            };
            let mut keys: Vec<String> = keys
                .chars()
                .map(|c| match c {
                    '⇥' => "tab".into(),
                    '⏎' => "enter".into(),
                    '⎋' => "escape".into(),
                    c => c.to_string(),
                })
                .collect();
            let gap = v.get(3).and_then(|v| v.parse().ok());
            let later = keys.split_off(if gap.is_some() { 1 } else { keys.len() });
            let mut typed = run_on_main_thread(move || {
                mouse_click(Mouse::Down, x, y, 1)?;
                mouse_click(Mouse::Up, x, y, 1)?;
                keys.iter().try_for_each(|k| press(k, false))
            })
            .await;
            for k in later {
                timer(Duration::from_millis(gap.unwrap_or(0))).await;
                if matches!(typed, Ok(Ok(()))) {
                    typed = run_on_main_thread(move || press(&k, false)).await;
                }
            }
            if let Ok(Err(err)) = typed {
                log(dir, &err);
                return;
            }
        }
        "mouse-drag" => {
            let v: Vec<f64> = arg
                .split_whitespace()
                .filter_map(|v| v.parse().ok())
                .collect();
            let [x1, y1, x2, y2] = v[..] else {
                log(dir, "mouse-drag needs X1 Y1 X2 Y2");
                return;
            };
            const STEPS: u32 = 8;
            for i in 0..=STEPS + 1 {
                let (kind, t) = match i {
                    0 => (Mouse::Down, 0.0),
                    i if i <= STEPS => (Mouse::Drag, f64::from(i) / f64::from(STEPS)),
                    _ => (Mouse::Up, 1.0),
                };
                let (x, y) = (x1 + (x2 - x1) * t, y1 + (y2 - y1) * t);
                if let Ok(Err(err)) = run_on_main_thread(move || mouse(kind, x, y)).await {
                    log(dir, &err);
                    return;
                }
                timer(Duration::from_millis(30)).await;
            }
        }
        "wheel" | "fingers" => {
            let v: Vec<&str> = arg.split_whitespace().collect();
            let n: Vec<f64> = v.iter().filter_map(|v| v.parse().ok()).collect();
            let [x, y, dx, dy, times] = n[..] else {
                log(dir, &format!("{cmd} needs X Y DX DY N"));
                return;
            };
            let times = times as usize;
            // Each event's phase, the system's momentum after it, and how
            // long the next one waits.
            let mut events = vec![(None, 0, 80); times];
            if cmd == "fingers" {
                events = vec![(Some(2), 0, 8); times];
                events[0].0 = Some(1);
                events.push((Some(4), 0, 8));
                if v.last() == Some(&"flick") {
                    events.push((None, 1, 8));
                    events.extend(vec![(None, 2, 8); 240]);
                    events.push((None, 3, 8));
                }
            }
            for (phase, momentum, ms) in events {
                // Lifted fingers move nothing.
                let still = phase == Some(4) || momentum == 3;
                let (dx, dy) = if still { (0.0, 0.0) } else { (dx, dy) };
                let sent = run_on_main_thread(move || scroll((x, y), (dx, dy), phase, momentum));
                if let Ok(Err(err)) = sent.await {
                    log(dir, &err);
                    return;
                }
                timer(Duration::from_millis(ms)).await;
            }
        }
        "size" => {
            let mut wh = arg.split_whitespace().filter_map(|v| v.parse::<f64>().ok());
            let (w, h) = (wh.next().unwrap_or(1680.0), wh.next().unwrap_or(1000.0));
            let _ = run_on_main_thread(move || resize(w, h)).await;
        }
        "minimize" | "unminimize" => {
            let down = cmd == "minimize";
            let _ = run_on_main_thread(move || minimize_all(down)).await;
        }
        "front" | "back" => {
            let front = cmd == "front";
            let _ = run_on_main_thread(move || order(front)).await;
        }
        "key" | "release" => {
            let key = cmd == "key";
            let _ = run_on_main_thread(move || keyboard(key)).await;
        }
        "copy" => {
            let sent = run_on_main_thread(|| edit_action(false)).await;
            if !sent.unwrap_or(false) {
                log(dir, "copy: nothing in the app took it");
                return;
            }
        }
        // Edit ▸ Select All, as the menu item sends it.
        "select-all" => {
            let sent = run_on_main_thread(|| edit_action(true)).await;
            if !sent.unwrap_or(false) {
                log(dir, "select-all: nothing in the app took it");
                return;
            }
        }
        // What Copy would put on the clipboard now, read through a
        // pasteboard of its own: the clipboard is the user's.
        "selected" => {
            let said = match run_on_main_thread(selected).await {
                Ok(Some(text)) => {
                    let lines = text.lines().count();
                    // FNV-1a, to compare long texts by one number.
                    let sum = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |sum, b| {
                        (sum ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
                    });
                    let first: String =
                        text.lines().next().unwrap_or("").chars().take(40).collect();
                    let last: String = text.lines().last().unwrap_or("").chars().take(40).collect();
                    format!(
                        "selected: {} characters, {lines} lines, sum {sum:016x}, first {first:?}, last {last:?}",
                        text.chars().count(),
                    )
                }
                _ => "selected: nothing".to_string(),
            };
            log(dir, &said);
            return;
        }
        "frames" => {
            let listed = run_on_main_thread(frames).await;
            log(dir, &format!("frames: {}", listed.unwrap_or_default()));
            return;
        }
        "appearance" => {
            let theme = if dark() { "dark" } else { "light" };
            match run_on_main_thread(native_appearance).await {
                Ok(native) => log(dir, &format!("appearance: nsh={theme} | {native}")),
                Err(err) => log(dir, &format!("appearance: {err:?}")),
            }
            return;
        }
        "views" => {
            let listed = run_on_main_thread(crate::glass::describe).await;
            log(dir, &format!("views: {}", listed.unwrap_or_default()));
            return;
        }
        "quit" => nsh_core::element::desktop::quit(),
        // ⌘Q's question, and its answers.
        "quit-ask" => crate::quit::request(),
        "close-window" => crate::shell::close_pressed(),
        "quit-answer" => crate::quit::answer(match arg.as_str() {
            "keep" => crate::quit::Answer::Keep,
            "stop" => crate::quit::Answer::Stop,
            "force" => crate::quit::Answer::Force,
            _ => crate::quit::Answer::Cancel,
        }),
        // The Console's, Terminal's and Jobs' commands, then the editor's,
        // in a project window.
        other => {
            let Some(wb) = found.clone() else {
                log(dir, &format!("{line}: there is no project window {n}"));
                return;
            };
            match crate::panes::checks(&wb, other, &arg) {
                Some(Ok(Some(message))) => log(dir, &message),
                Some(Ok(None)) => {}
                Some(Err(err)) => log(dir, &format!("{other}: {err}")),
                None => match crate::editor::checks::run(&wb, other, &arg) {
                    Some(Ok(())) => {}
                    Some(Err(err)) => {
                        log(dir, &format!("{line}: {err}"));
                        return;
                    }
                    None => {
                        log(dir, &format!("unknown command {other:?}"));
                        return;
                    }
                },
            }
        }
    }
    log(dir, &format!("did: {line}"));
}

/// Makes the app's visible windows `w` × `h` points, keeping their top left.
fn resize(w: f64, h: f64) {
    use nsh_platform_macos::objc2::MainThreadMarker;
    use nsh_platform_macos::objc2_app_kit::NSApplication;
    use nsh_platform_macos::objc2_foundation::{NSRect, NSSize};
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    for window in NSApplication::sharedApplication(mtm).windows().iter() {
        if window.isVisible() {
            let f = window.frame();
            let top = f.origin.y + f.size.height;
            let frame = NSRect::new(
                nsh_platform_macos::objc2_foundation::NSPoint::new(f.origin.x, top - h),
                NSSize::new(w, h),
            );
            window.setFrame_display(frame, true);
        }
    }
}

/// Each visible window's title, frame (origin and size) and content size.
fn frames() -> String {
    use nsh_platform_macos::objc2::MainThreadMarker;
    use nsh_platform_macos::objc2_app_kit::NSApplication;
    let Some(mtm) = MainThreadMarker::new() else {
        return "not on the main thread".into();
    };
    NSApplication::sharedApplication(mtm)
        .windows()
        .iter()
        .filter(|w| w.isVisible())
        .map(|w| {
            let f = w.frame();
            let c = w.contentLayoutRect();
            format!(
                "{:?} at {},{} frame {}x{} content {}x{}",
                w.title().to_string(),
                f.origin.x,
                f.origin.y,
                f.size.width,
                f.size.height,
                c.size.width,
                c.size.height
            )
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn native_appearance() -> String {
    use nsh_platform_macos::objc2::MainThreadMarker;
    use nsh_platform_macos::objc2_app_kit::{NSAppearanceCustomization, NSApplication};
    let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
    let mut report = vec![format!("AppKit app={}", app.effectiveAppearance().name())];
    report.extend(app.windows().iter().filter(|w| w.isVisible()).map(|w| {
        format!(
            "{:?}={}",
            w.title().to_string(),
            w.effectiveAppearance().name()
        )
    }));
    report.join(" | ")
}

/// Places only this check process’s visible windows on the first display.
fn place_on_main(width: f64, height: f64, left: bool) -> Result<(), String> {
    use nsh_platform_macos::objc2::MainThreadMarker;
    use nsh_platform_macos::objc2_app_kit::{NSApplication, NSScreen};
    use nsh_platform_macos::objc2_foundation::{NSPoint, NSRect, NSSize};
    let mtm = MainThreadMarker::new().ok_or("Not on the main thread")?;
    let screen = NSScreen::screens(mtm)
        .firstObject()
        .ok_or("No main display")?;
    let screen_frame = screen.frame();
    if screen_frame.origin != NSPoint::new(0.0, 0.0)
        || screen_frame.size != NSSize::new(2560.0, 1440.0)
        || !screen.localizedName().to_string().starts_with("U28H75")
    {
        return Err(format!(
            "The main display is {}, {:?}. Expected the U28H75x.",
            screen.localizedName(),
            screen_frame
        ));
    }
    let area = screen.visibleFrame();
    let width = width.clamp(800.0, area.size.width);
    let height = height.clamp(600.0, area.size.height);
    let horizontal_space = if left {
        0.0
    } else {
        (area.size.width - width) / 2.0
    };
    let origin = NSPoint::new(
        area.origin.x + horizontal_space,
        area.origin.y + (area.size.height - height) / 2.0,
    );
    let frame = NSRect::new(origin, NSSize::new(width, height));
    for win in NSApplication::sharedApplication(mtm)
        .windows()
        .iter()
        .filter(|win| win.isVisible())
    {
        win.setFrame_display(frame, true);
    }
    Ok(())
}

/// The project window in or out of macOS full screen (View → Enter Full
/// Screen), for the full-screen pictures: a window in full screen leaves
/// it; otherwise the main window enters it.
fn full_screen() -> Result<(), String> {
    use nsh_platform_macos::objc2::MainThreadMarker;
    use nsh_platform_macos::objc2_app_kit::{NSApplication, NSWindowStyleMask};
    let mtm = MainThreadMarker::new().ok_or("Not on the main thread")?;
    let app = NSApplication::sharedApplication(mtm);
    let window = app
        .windows()
        .iter()
        .find(|w| w.isVisible() && w.styleMask().contains(NSWindowStyleMask::FullScreen))
        .or_else(|| app.mainWindow())
        .or_else(|| app.windows().iter().find(|w| w.isVisible()))
        .ok_or("No window is shown")?;
    window.toggleFullScreen(None);
    Ok(())
}

/// `keys` (`mod+z`) pressed and let go in the project window: posted to
/// the app as the system posts a key, so the keymap's monitor and the
/// menus' key equivalents see it, without taking the keyboard.
/// `keys` pressed and let go in the front window: posted as the system
/// posts them, or (`direct`) given to the view with its keyboard.
fn press(keys: &str, direct: bool) -> Result<(), String> {
    use nsh_platform_macos::objc2::MainThreadMarker;
    use nsh_platform_macos::objc2_app_kit::{
        NSApplication, NSEvent, NSEventModifierFlags, NSEventType,
    };
    use nsh_platform_macos::objc2_foundation::{NSPoint, NSProcessInfo, NSString};
    // The US layout's key codes of the letters, a to z.
    const CODES: [u16; 26] = [
        0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16,
        6,
    ];
    let mut flags = NSEventModifierFlags::empty();
    let mut parts: Vec<&str> = keys.split('+').collect();
    let letter = parts.pop().unwrap_or_default();
    for m in parts {
        flags |= match m {
            "mod" | "cmd" => NSEventModifierFlags::Command,
            "shift" => NSEventModifierFlags::Shift,
            "alt" => NSEventModifierFlags::Option,
            "ctrl" => NSEventModifierFlags::Control,
            other => return Err(format!("press: {other} is not a modifier")),
        };
    }
    // And of the digits, 0 to 9.
    const DIGITS: [u16; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
    let (code, letter) = match letter.as_bytes() {
        [c @ b'a'..=b'z'] => (CODES[usize::from(c - b'a')], letter),
        [c @ b'0'..=b'9'] => (DIGITS[usize::from(c - b'0')], letter),
        b"space" => (49, " "),
        b"tab" => (48, "\t"),
        b"enter" => (36, "\r"),
        b"escape" => (53, "\u{1b}"),
        b"up" => (126, "\u{f700}"),
        b"down" => (125, "\u{f701}"),
        b"left" => (123, "\u{f702}"),
        b"right" => (124, "\u{f703}"),
        b"pageup" => (116, "\u{f72c}"),
        b"pagedown" => (121, "\u{f72d}"),
        b"home" => (115, "\u{f729}"),
        b"end" => (119, "\u{f72b}"),
        // As nsh names them: the = key, and the - key.
        b"plus" => (24, "="),
        b"minus" => (27, "-"),
        _ => {
            return Err(format!(
                "press: {letter} is not a letter from a to z, a digit, space, tab, enter, \
                 escape, an arrow, page up or down, home, end, plus or minus"
            ));
        }
    };
    let mtm = MainThreadMarker::new().ok_or("Not on the main thread")?;
    let app = NSApplication::sharedApplication(mtm);
    let window = app
        .mainWindow()
        .or_else(|| app.windows().iter().find(|w| w.isVisible()))
        .ok_or("No window is shown")?;
    let chars = NSString::from_str(letter);
    for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
        let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            kind,
            NSPoint::new(0.0, 0.0),
            flags,
            NSProcessInfo::processInfo().systemUptime(),
            window.windowNumber(),
            None,
            &chars,
            &chars,
            false,
            code,
        )
        .ok_or("press: AppKit made no key event")?;
        if direct {
            let view = window
                .firstResponder()
                .or_else(|| window.contentView().map(|v| v.into_super()))
                .ok_or("press-view: the window has no view")?;
            // SAFETY: NSResponder's own messages, on the main thread, with
            // the events AppKit made for this window.
            unsafe {
                if kind == NSEventType::KeyDown {
                    let _: () = nsh_platform_macos::objc2::msg_send![&*view, keyDown: &*event];
                } else {
                    let _: () = nsh_platform_macos::objc2::msg_send![&*view, keyUp: &*event];
                }
            }
        } else {
            app.postEvent_atStart(&event, false);
        }
    }
    Ok(())
}

/// Text an input method composes in the view with the keyboard, not ended
/// yet, or with `end` the text it ends as. Gives where the input method's
/// list of characters opens then: the bottom left of the text not ended yet,
/// in points from the top left of the window's content.
fn compose(text: &str, end: bool) -> Result<Option<(f64, f64)>, String> {
    use nsh_platform_macos::objc2::{MainThreadMarker, msg_send};
    use nsh_platform_macos::objc2_app_kit::NSApplication;
    use nsh_platform_macos::objc2_foundation::{NSNotFound, NSRange, NSRect, NSString};
    let mtm = MainThreadMarker::new().ok_or("Not on the main thread")?;
    let app = NSApplication::sharedApplication(mtm);
    let window = app
        .mainWindow()
        .or_else(|| app.windows().iter().find(|w| w.isVisible()))
        .ok_or("compose: no window is shown")?;
    let view = window
        .firstResponder()
        .ok_or("compose: no view has the keyboard")?;
    let (text, all) = (
        NSString::from_str(text),
        NSRange::new(NSNotFound as usize, 0),
    );
    let caret = NSRange::new(text.length(), 0);
    // SAFETY: NSTextInputClient's own messages, on the main thread, to a
    // view that answers them.
    unsafe {
        let takes: bool = msg_send![
            &*view,
            respondsToSelector: nsh_platform_macos::objc2::sel!(setMarkedText:selectedRange:replacementRange:)
        ];
        if !takes {
            return Err("compose: the view with the keyboard takes no text".into());
        }
        if end {
            let _: () = msg_send![&*view, insertText: &*text, replacementRange: all];
            return Ok(None);
        }
        let _: () = msg_send![
            &*view,
            setMarkedText: &*text,
            selectedRange: caret,
            replacementRange: all
        ];
        let marked: NSRange = msg_send![&*view, markedRange];
        let place: NSRect = msg_send![
            &*view,
            firstRectForCharacterRange: marked,
            actualRange: std::ptr::null_mut::<NSRange>()
        ];
        let height = window.contentView().map_or(0.0, |v| v.frame().size.height);
        let place = window.convertRectFromScreen(place).origin;
        Ok(Some((place.x, height - place.y)))
    }
}

/// A mouse event `mouse-drag`, `mouse-move`, `mouse-down` and `mouse-up`
/// post.
#[derive(Clone, Copy)]
pub(crate) enum Mouse {
    /// The pointer moved, no button down: given straight to the view under
    /// it, as its tracking area would (a posted move reaches no view).
    Move,
    Down,
    Drag,
    Up,
}

/// The left button's `kind` at (`x`, `y`), points from the top left of the
/// project window's content, posted to the app as the system posts it.
pub(crate) fn mouse(kind: Mouse, x: f64, y: f64) -> Result<(), String> {
    mouse_click(kind, x, y, 1)
}

/// [`mouse`] as the `clicks`th click in a row (two select a word, three a
/// text).
fn mouse_click(kind: Mouse, x: f64, y: f64, clicks: isize) -> Result<(), String> {
    use nsh_platform_macos::objc2::MainThreadMarker;
    use nsh_platform_macos::objc2_app_kit::{
        NSApplication, NSEvent, NSEventModifierFlags, NSEventType,
    };
    use nsh_platform_macos::objc2_foundation::{NSPoint, NSProcessInfo};
    let mtm = MainThreadMarker::new().ok_or("Not on the main thread")?;
    let app = NSApplication::sharedApplication(mtm);
    let window = app
        .mainWindow()
        .or_else(|| app.windows().iter().find(|w| w.isVisible()))
        .ok_or("No window is shown")?;
    let height = window.contentView().map_or(0.0, |v| v.frame().size.height);
    let moved = matches!(kind, Mouse::Move);
    let kind = match kind {
        Mouse::Move => NSEventType::MouseMoved,
        Mouse::Down => NSEventType::LeftMouseDown,
        Mouse::Drag => NSEventType::LeftMouseDragged,
        Mouse::Up => NSEventType::LeftMouseUp,
    };
    let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        kind,
        NSPoint::new(x, height - y),
        NSEventModifierFlags::empty(),
        NSProcessInfo::processInfo().systemUptime(),
        window.windowNumber(),
        None,
        0,
        clicks,
        if matches!(kind, NSEventType::LeftMouseUp | NSEventType::MouseMoved) {
            0.0
        } else {
            1.0
        },
    )
    .ok_or("mouse-drag: AppKit made no mouse event")?;
    if moved {
        let content = window
            .contentView()
            .ok_or("The window has no content view")?;
        // `hitTest:` takes the point in the content view's superview,
        // where its frame is.
        let at = content.frame().origin;
        let point = NSPoint::new(at.x + x, at.y + height - y);
        let view = content.hitTest(point).unwrap_or(content);
        // SAFETY: NSResponder's own message, on the main thread, with the
        // event AppKit made for this window.
        let _: () = unsafe { nsh_platform_macos::objc2::msg_send![&*view, mouseMoved: &*event] };
    } else {
        app.postEvent_atStart(&event, false);
    }
    Ok(())
}

/// A scroll by `delta` (down and right positive) at `at`, points from the
/// top left of the project window's content: lines of a mouse's wheel (a
/// slow turn's notch is a tenth of one), or with a `phase` (a
/// `CGScrollPhase`) or a `momentum` (a `CGMomentumScrollPhase`) points of a
/// trackpad.
fn scroll(
    at: (f64, f64),
    delta: (f64, f64),
    phase: Option<i64>,
    momentum: i64,
) -> Result<(), String> {
    use nsh_platform_macos::objc2::MainThreadMarker;
    use nsh_platform_macos::objc2_app_kit::{NSApplication, NSEvent, NSScreen};
    use nsh_platform_macos::objc2_foundation::{NSObjectProtocol, NSPoint};
    use objc2_core_graphics::{CGEvent, CGEventField, CGScrollEventUnit};
    let mtm = MainThreadMarker::new().ok_or("Not on the main thread")?;
    let app = NSApplication::sharedApplication(mtm);
    let window = app
        .mainWindow()
        .or_else(|| app.windows().iter().find(|w| w.isVisible()))
        .ok_or("No window is shown")?;
    let content = window
        .contentView()
        .ok_or("The window has no content view")?;
    let trackpad = phase.is_some() || momentum != 0;
    let unit = if trackpad {
        CGScrollEventUnit::Pixel
    } else {
        CGScrollEventUnit::Line
    };
    // What is shown follows the fingers: down is a negative delta. Whole
    // lines here, a part of one counted as one, as the system sends it.
    let whole = |v: f64| -v.signum() as i32 * v.abs().ceil() as i32;
    let event = CGEvent::new_scroll_wheel_event2(None, unit, 2, whole(delta.1), whole(delta.0), 0)
        .ok_or("The system made no scroll event")?;
    let event = Some(&*event);
    if !trackpad {
        for (field, lines) in [
            (CGEventField::ScrollWheelEventFixedPtDeltaAxis1, delta.1),
            (CGEventField::ScrollWheelEventFixedPtDeltaAxis2, delta.0),
        ] {
            CGEvent::set_double_value_field(event, field, -lines);
        }
    }
    // An event with no window has a place on the screen, which the window
    // reads as a place in itself.
    let place = NSPoint::new(at.0, content.frame().size.height - at.1);
    let screen = NSScreen::screens(mtm)
        .firstObject()
        .map_or(0.0, |s| s.frame().size.height);
    CGEvent::set_location(event, NSPoint::new(place.x, screen - place.y));
    let fields = [
        (
            CGEventField::ScrollWheelEventScrollPhase,
            phase.unwrap_or(0),
        ),
        (CGEventField::ScrollWheelEventMomentumPhase, momentum),
    ];
    for (field, value) in fields {
        if value != 0 {
            CGEvent::set_integer_value_field(event, field, value);
        }
    }
    let event = event
        .and_then(NSEvent::eventWithCGEvent)
        .ok_or("AppKit made no scroll event")?;
    // The views under the pointer look at the app's current event: a web
    // result lets a scroll go by that the notebook has already. Sending one
    // doesn't make it current; WebKit's own tests do it this way.
    let current = |event: Option<&NSEvent>| {
        // SAFETY: NSApplication's own message, on the main thread, asked for
        // first below.
        let _: () = unsafe { nsh_platform_macos::objc2::msg_send![&*app, _setCurrentEvent: event] };
    };
    if !app.respondsToSelector(nsh_platform_macos::objc2::sel!(_setCurrentEvent:)) {
        return Err("AppKit has no way to make a scroll the current event".into());
    }
    current(Some(&event));
    if momentum == 0 {
        window.sendEvent(&event);
    } else {
        // A window drops momentum it did not see begin: straight to the view
        // under the pointer.
        let origin = content.frame().origin;
        let point = NSPoint::new(origin.x + place.x, origin.y + place.y);
        let view = content.hitTest(point).unwrap_or(content);
        view.scrollWheel(&event);
    }
    current(None);
    Ok(())
}

/// The Edit menu's Copy (or Select All) as its item sends it: `copy:` to
/// the responder chain, from the view with the window's keyboard (with the screen
/// locked no window is key, and an action with no target finds none).
/// Whether something in the app took it.
fn edit_action(select_all: bool) -> bool {
    use nsh_platform_macos::objc2::{MainThreadMarker, sel};
    use nsh_platform_macos::objc2_app_kit::NSApplication;
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let app = NSApplication::sharedApplication(mtm);
    let Some(window) = app
        .mainWindow()
        .or_else(|| app.windows().iter().find(|w| w.isVisible()))
    else {
        return false;
    };
    let Some(responder) = window.firstResponder() else {
        return false;
    };
    // SAFETY: AppKit's own action, with no sender, on the main thread, as
    // the menu item sends it.
    let action = if select_all {
        sel!(selectAll:)
    } else {
        sel!(copy:)
    };
    unsafe { app.sendAction_to_from(action, Some(&responder), None) }
}

/// The text Copy would take from the view with the window's keyboard, or
/// the views above it, asked as a service asks for the selection: written
/// to a pasteboard made for this and read back, never the clipboard.
fn selected() -> Option<String> {
    use nsh_platform_macos::objc2::runtime::AnyObject;
    use nsh_platform_macos::objc2::{MainThreadMarker, msg_send, sel};
    use nsh_platform_macos::objc2_app_kit::{NSApplication, NSPasteboard, NSPasteboardTypeString};
    use nsh_platform_macos::objc2_foundation::NSArray;
    let mtm = MainThreadMarker::new()?;
    let app = NSApplication::sharedApplication(mtm);
    let window = app
        .mainWindow()
        .or_else(|| app.windows().iter().find(|w| w.isVisible()))?;
    let board = NSPasteboard::pasteboardWithUniqueName();
    // SAFETY: an immutable AppKit constant.
    let kind = unsafe { NSPasteboardTypeString };
    let types = NSArray::from_slice(&[kind]);
    let mut responder = window.firstResponder();
    let mut text = None;
    while let Some(r) = responder {
        let takes: bool =
            unsafe { msg_send![&*r, respondsToSelector: sel!(writeSelectionToPasteboard:types:)] };
        // SAFETY: AppKit's own service method, on the main thread, with a
        // pasteboard and types that live through the call.
        let wrote: bool = takes
            && unsafe {
                let r: &AnyObject = &r;
                msg_send![r, writeSelectionToPasteboard: &*board, types: &*types]
            };
        if wrote {
            text = board.stringForType(kind).map(|s| s.to_string());
            break;
        }
        // SAFETY: AppKit's responder chain, read on the main thread.
        responder = unsafe { r.nextResponder() };
    }
    // SAFETY: AppKit's own method, on the main thread; the pasteboard was
    // made here and nothing else knows its name.
    let _: () = unsafe { msg_send![&*board, releaseGlobally] };
    text
}

/// Puts the app's windows in front of other apps' (not taking the keyboard)
/// or behind them.
fn order(front: bool) {
    use nsh_platform_macos::objc2::MainThreadMarker;
    use nsh_platform_macos::objc2_app_kit::NSApplication;
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    // Only the windows on show: nsh 0.7's root window is hidden, and
    // ordering it front would show it.
    for window in NSApplication::sharedApplication(mtm).windows().iter() {
        if window.isVisible() {
            if front {
                window.orderFrontRegardless();
            } else {
                window.orderBack(None);
            }
        }
    }
}

/// Every window of the app on show minimized into the Dock (`down`), or
/// back from it: for checks of what stops while no window is seen.
fn minimize_all(down: bool) {
    use nsh_platform_macos::objc2::MainThreadMarker;
    use nsh_platform_macos::objc2_app_kit::NSApplication;
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    for window in NSApplication::sharedApplication(mtm).windows().iter() {
        if down && window.isVisible() {
            window.miniaturize(None);
        } else if !down && window.isMiniaturized() {
            window.deminiaturize(None);
        }
    }
}

/// Makes the app active with its front visible window the key window, as a
/// click in it would (`key`: materials that follow the window's active
/// state show their active look), or gives the keyboard back to the app
/// used before (`release`).
fn keyboard(key: bool) {
    use nsh_platform_macos::objc2::MainThreadMarker;
    use nsh_platform_macos::objc2_app_kit::NSApplication;
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    if !key {
        app.deactivate();
        return;
    }
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
    if let Some(window) = app.windows().iter().find(|w| w.isVisible()) {
        window.makeKeyAndOrderFront(None);
    }
}

/// Pictures each of the app's windows, as the window server composites them
/// (glass included), into `<dir>/<name>-<n>.png`.
/// Pictures of each visible window's views as they draw themselves, for
/// when the window server has no picture (the screen locked): without the
/// glass behind them.
fn shoot_views(dir: &std::path::Path, name: &str) -> Result<Vec<String>, String> {
    use nsh_platform_macos::objc2::MainThreadMarker;
    use nsh_platform_macos::objc2_app_kit::{NSApplication, NSBitmapImageFileType};
    use nsh_platform_macos::objc2_foundation::NSDictionary;
    let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
    let app = NSApplication::sharedApplication(mtm);
    let mut files = Vec::new();
    for (n, window) in app.windows().iter().enumerate() {
        if !window.isVisible() {
            continue;
        }
        let Some(view) = window.contentView() else {
            continue;
        };
        let bounds = view.bounds();
        let Some(rep) = view.bitmapImageRepForCachingDisplayInRect(bounds) else {
            continue;
        };
        view.cacheDisplayInRect_toBitmapImageRep(bounds, &rep);
        // SAFETY: an empty properties dictionary.
        let png = unsafe {
            rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
        }
        .ok_or("could not make a PNG")?;
        let path = dir.join(format!("{name}-{}.png", n + 1));
        std::fs::write(&path, png.to_vec()).map_err(|e| e.to_string())?;
        files.push(path.display().to_string());
    }
    if files.is_empty() {
        return Err("no window drew itself".into());
    }
    Ok(files)
}

/// Each window drawn from its layers (`renderInContext:`), as
/// `<dir>/NAME-<n>.png`: like `shot-views` it needs no screen (a locked one
/// included); neither draws the layers' shadows.
fn shoot_layers(dir: &std::path::Path, name: &str) -> Result<Vec<String>, String> {
    use nsh_platform_macos::objc2::rc::Retained;
    use nsh_platform_macos::objc2::runtime::AnyObject;
    use nsh_platform_macos::objc2::{AnyThread, MainThreadMarker, msg_send};
    use nsh_platform_macos::objc2_app_kit::{
        NSApplication, NSBitmapImageFileType, NSBitmapImageRep,
    };
    use nsh_platform_macos::objc2_foundation::NSDictionary;
    use objc2_core_graphics::{
        CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext,
        CGImageAlphaInfo,
    };
    let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
    let app = NSApplication::sharedApplication(mtm);
    let mut files = Vec::new();
    for (n, window) in app.windows().iter().enumerate() {
        if !window.isVisible() {
            continue;
        }
        let Some(view) = window.contentView() else {
            continue;
        };
        // SAFETY: NSView's own `layer`, on the main thread.
        let layer: Option<Retained<AnyObject>> = unsafe { msg_send![&*view, layer] };
        let Some(layer) = layer else {
            continue;
        };
        let scale = window.backingScaleFactor();
        let size = view.bounds().size;
        let (w, h) = (
            (size.width * scale).round() as usize,
            (size.height * scale).round() as usize,
        );
        let space = CGColorSpace::new_device_rgb();
        // SAFETY: a context of its own memory (null data), RGBA with the
        // alpha premultiplied, a layout Core Graphics takes.
        let ctx = unsafe {
            CGBitmapContextCreate(
                std::ptr::null_mut(),
                w,
                h,
                8,
                0,
                space.as_deref(),
                CGImageAlphaInfo::PremultipliedLast.0,
            )
        }
        .ok_or("could not make a bitmap")?;
        // In points, as the layers are laid out.
        CGContext::scale_ctm(Some(&ctx), scale, scale);
        // SAFETY: CALayer's own message, on the main thread, into a
        // context that outlives it.
        let _: () = unsafe { msg_send![&*layer, renderInContext: &*ctx] };
        let image = CGBitmapContextCreateImage(Some(&ctx)).ok_or("could not make an image")?;
        let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &image);
        // SAFETY: an empty properties dictionary.
        let png = unsafe {
            rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
        }
        .ok_or("could not make a PNG")?;
        let path = dir.join(format!("{name}-{}.png", n + 1));
        std::fs::write(&path, png.to_vec()).map_err(|e| e.to_string())?;
        files.push(path.display().to_string());
    }
    if files.is_empty() {
        return Err("no window drew itself".into());
    }
    Ok(files)
}

fn shoot(dir: &std::path::Path, name: &str) -> Result<Vec<String>, String> {
    use nsh_platform_macos::objc2::AnyThread;
    use nsh_platform_macos::objc2::MainThreadMarker;
    use nsh_platform_macos::objc2_app_kit::{
        NSApplication, NSBitmapImageFileType, NSBitmapImageRep,
    };
    use nsh_platform_macos::objc2_foundation::NSDictionary;
    use nsh_platform_macos::objc2_foundation::NSRect as CGRect;
    #[allow(
        deprecated,
        reason = "the one call that pictures a window without asking to record the screen"
    )]
    use objc2_core_graphics::CGWindowListCreateImage;
    use objc2_core_graphics::{CGWindowImageOption, CGWindowListOption};
    let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
    let app = NSApplication::sharedApplication(mtm);
    let mut files = Vec::new();
    for (n, window) in app.windows().iter().enumerate() {
        if !window.isVisible() {
            continue;
        }
        let number = window.windowNumber() as u32;
        // Windows the server has no picture of (helpers off screen) are
        // left out.
        #[allow(deprecated)]
        let Some(image) = CGWindowListCreateImage(
            CGRect::new(
                nsh_platform_macos::objc2_foundation::NSPoint::new(f64::INFINITY, f64::INFINITY),
                nsh_platform_macos::objc2_foundation::NSSize::new(0.0, 0.0),
            ),
            CGWindowListOption::OptionIncludingWindow,
            number,
            CGWindowImageOption::BestResolution,
        ) else {
            continue;
        };
        let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &image);
        // SAFETY: an empty properties dictionary.
        let png = unsafe {
            rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
        }
        .ok_or("could not make a PNG")?;
        let path = dir.join(format!("{name}-{}.png", n + 1));
        std::fs::write(&path, png.to_vec()).map_err(|e| e.to_string())?;
        files.push(path.display().to_string());
    }
    if files.is_empty() {
        return Err("the window server gave no picture of any window".into());
    }
    Ok(files)
}
