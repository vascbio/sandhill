//! An Explore session saved as one file to send, and such a file opened
//! (Juanjose, Q1217, Q1220-Q1225; the daemon's `quick::session_file`).
//! Save as One File… sits beside Save Session… and Export…; a double-click
//! in Finder, a drop on any Sandhill window, or Choose a File… on Explore a
//! Table opens a file, as a copy in Sandhill's own storage; the same file
//! opened again goes back to that copy, asking when it changed since.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use nsh_core::prelude::*;
use sandhill_link::LOCAL;
use sandhill_proto::{Call, QuickAgain, QuickPackSize, QuickUnpacked, SESSION_FILE_EXTENSION};

use crate::workbench::Workbench;

pub use sandhill_proto::is_session_file;

/// Save as One File…'s card, showing (Q1220, Q1221).
#[derive(Clone, Debug, PartialEq)]
pub struct Saving {
    /// The folder the file goes in: the Desktop at first.
    pub parent: String,
    /// What goes in, once measured.
    pub size: Option<QuickPackSize>,
    pub busy: bool,
    pub error: Option<String>,
}

/// The same file opened again while its copy changed since (Q1223): the
/// card asking which to open.
#[derive(Clone, Debug, PartialEq)]
pub struct Again {
    pub file: String,
    pub opened_on: String,
    /// What changed: "the tables", "What we know", "the results".
    pub changed: Vec<String>,
    /// The name a fresh copy beside it takes: "PSA ELISA 2".
    pub fresh: String,
    pub busy: bool,
    pub error: Option<String>,
}

thread_local! {
    /// Files opened before this Mac's daemon was connected (the file that
    /// launched Sandhill): opened once it is.
    static WAITING: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static WATCHING: Cell<bool> = const { Cell::new(false) };
    /// The question for a copy whose project is still opening: its folder →
    /// the question.
    static PENDING_AGAIN: RefCell<HashMap<String, Again>> = RefCell::new(HashMap::new());
}

/// The name Save as One File… suggests: the session's, without the
/// " (Sandhill)" a kept folder's name ends with.
pub fn suggested_name(session: &str) -> String {
    let name = session.trim();
    let name = name.strip_suffix(" (Sandhill)").unwrap_or(name).trim();
    if name.is_empty() {
        "Session".to_string()
    } else {
        name.to_string()
    }
}

/// The file's name for a name typed: `name.sandhill-session`, or why it
/// can't be one.
pub fn file_name(typed: &str) -> Result<String, String> {
    let name = typed.trim();
    let name = name
        .rsplit_once('.')
        .filter(|(_, ext)| ext.eq_ignore_ascii_case(SESSION_FILE_EXTENSION))
        .map_or(name, |(stem, _)| stem.trim());
    if name.is_empty() || name.starts_with('.') || name.contains(['/', ':', '\0']) {
        return Err("Choose a name without / or : that doesn't start with a dot.".into());
    }
    Ok(format!("{name}.{SESSION_FILE_EXTENSION}"))
}

/// A file's size as the card says it: "1.8 MB", "640 KB".
pub fn size_words(bytes: u64) -> String {
    let kb = bytes as f64 / 1000.0;
    if kb < 1000.0 {
        format!("{} KB", kb.ceil().max(1.0) as u64)
    } else if kb < 10_000.0 {
        format!("{:.1} MB", kb / 1000.0)
    } else {
        format!("{} MB", (kb / 1000.0).round() as u64)
    }
}

/// Where the file goes at first: the Desktop, else the home folder.
fn desktop() -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    let desktop = std::path::Path::new(&home).join("Desktop");
    if desktop.is_dir() {
        desktop.to_string_lossy().into_owned()
    } else {
        home
    }
}

impl Workbench {
    /// Save as One File…: the card, with the session's name and what goes
    /// in once measured.
    pub fn one_file_ask(&self) {
        let name = suggested_name(&self.quick_name());
        if self.host != LOCAL {
            let Some(project) = self.project_path() else {
                return;
            };
            crate::welcome::folder_dialog::save_project_file(
                self,
                self.project_chooser,
                "Save as One File",
                self.quick_server_save_start(),
                format!("{name}.{SESSION_FILE_EXTENSION}"),
                Some(file_name),
                move |path, replace_mtime_ms| Call::QuickSaveFile {
                    project: project.clone(),
                    path,
                    replace_mtime_ms,
                },
            );
            return;
        }
        if let Some(Some(inputs)) = self.with_quick_untracked(|q| q.inputs) {
            inputs.one_file_name.set(name);
        }
        let parent = desktop();
        self.update_quick(|q| {
            q.one_file = Some(Saving {
                parent,
                size: None,
                busy: false,
                error: None,
            });
            q.saved_as = None;
        });
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let size = daemon.call::<QuickPackSize>(Call::QuickPackSize { project });
        let wb = self.clone();
        self.task(async move {
            let size = size.await;
            wb.update_quick(|q| {
                if let Some(saving) = &mut q.one_file {
                    match size {
                        Ok(size) => saving.size = Some(size),
                        Err(err) => saving.error = Some(super::plain_error(&err)),
                    }
                }
            });
        });
    }

    /// Change… beside the folder the file goes in.
    pub fn one_file_change_folder(&self) {
        let wb = self.clone();
        self.task(async move {
            let dialog = nsh_core::file_dialog::OpenDialog::folders().button_label("Save Here");
            let Ok(Some(paths)) = crate::checks::pick_paths(dialog).await else {
                return;
            };
            let Some(folder) = paths.into_iter().next() else {
                return;
            };
            wb.update_quick(|q| {
                if let Some(saving) = &mut q.one_file {
                    saving.parent = folder.to_string_lossy().into_owned();
                    saving.error = None;
                }
            });
        });
    }

    /// Save: the session packed into `parent/name.sandhill-session`.
    pub fn one_file_save(&self) {
        let typed = self.quick_input(|i| i.one_file_name);
        let Some(Some(parent)) = self.with_quick_untracked(|q| {
            q.one_file
                .as_ref()
                .filter(|s| !s.busy)
                .map(|s| s.parent.clone())
        }) else {
            return;
        };
        let file = match file_name(&typed) {
            Ok(file) => file,
            Err(err) => {
                self.update_quick(|q| {
                    if let Some(saving) = &mut q.one_file {
                        saving.error = Some(err);
                    }
                });
                return;
            }
        };
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let path = std::path::Path::new(&parent)
            .join(&file)
            .to_string_lossy()
            .into_owned();
        self.update_quick(|q| {
            if let Some(saving) = &mut q.one_file {
                saving.busy = true;
                saving.error = None;
            }
        });
        let packed = daemon.call::<QuickPackSize>(Call::QuickPack {
            project,
            path: path.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let packed = packed.await;
            wb.update_quick(|q| match packed {
                Ok(_) => {
                    q.one_file = None;
                    q.saved_as = Some(path);
                }
                Err(err) => {
                    if let Some(saving) = &mut q.one_file {
                        saving.busy = false;
                        saving.error = Some(super::plain_error(&err));
                    }
                }
            });
        });
    }

    pub fn one_file_cancel(&self) {
        self.update_quick(|q| {
            if q.one_file.as_ref().is_some_and(|s| !s.busy) {
                q.one_file = None;
            }
        });
    }

    /// Go to the Copy: the copy as it is, the file not read again.
    pub fn again_go(&self) {
        self.update_quick(|q| {
            if q.again.as_ref().is_some_and(|a| !a.busy) {
                q.again = None;
            }
        });
    }

    /// Open the File Again: a fresh copy of the file as it was sent, beside
    /// the one changed (named "PSA ELISA 2").
    pub fn again_open_fresh(&self) {
        let Some(Some(file)) = self
            .with_quick_untracked(|q| q.again.as_ref().filter(|a| !a.busy).map(|a| a.file.clone()))
        else {
            return;
        };
        self.update_quick(|q| q.again = None);
        open_file(file, true);
    }
}

/// Listens, for as long as Sandhill runs, for the files the Mac opens it
/// with: a double-click in Finder, Open With, a drop on its Dock icon (the
/// bundle declares `.sandhill-session`, Q1220). One listener only: a newer
/// call would take the files from it.
pub fn listen() {
    crate::tasks::lasting(async {
        loop {
            let files = nsh_core::element::next_open_files().await;
            let files: Vec<String> = files
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            let _ = take_session_files(files);
        }
    });
}

/// Opens each session file among `paths` (chosen, dropped, or opened by
/// the Mac); returns the others.
pub fn take_session_files(paths: Vec<String>) -> Vec<String> {
    let (files, rest): (Vec<String>, Vec<String>) =
        paths.into_iter().partition(|p| is_session_file(p));
    for file in files {
        open_file(file, false);
    }
    rest
}

/// Opens the session file `file` (Q1222-Q1224): its copy opened before,
/// unless `fresh`, else a new copy in Sandhill's own storage, in the main
/// window. Waits for this Mac's daemon when it isn't connected yet.
pub fn open_file(file: String, fresh: bool) {
    let Some(daemon) = crate::devices::devices().daemon(LOCAL) else {
        WAITING.with(|w| w.borrow_mut().push(file));
        watch_connection();
        return;
    };
    let kept = crate::settings::quick_sessions();
    let opened = daemon.call::<QuickUnpacked>(Call::QuickUnpack {
        path: file.clone(),
        fresh,
        kept,
    });
    crate::tasks::lasting(async move {
        match opened.await {
            Ok(opened) => show_opened(file, opened),
            Err(err) => {
                let name = crate::panes::files::names::base_name(&file).to_string();
                crate::welcome::explore_problem(format!(
                    "{name} couldn't be opened: {}",
                    super::plain_error(&err)
                ));
            }
        }
    });
}

/// Opens the files waiting once this Mac's daemon is connected.
fn watch_connection() {
    if WATCHING.with(|w| w.replace(true)) {
        return;
    }
    Owner::detached().run(|| {
        effect(move || {
            let ready = crate::devices::devices()
                .machine(LOCAL)
                .is_some_and(|m| m.ready());
            if ready {
                let waiting = WAITING.with(|w| std::mem::take(&mut *w.borrow_mut()));
                for file in waiting {
                    open_file(file, false);
                }
            }
        });
    });
}

/// The copy opened, in the main window; with the question when it changed
/// since the file was opened before.
fn show_opened(file: String, opened: QuickUnpacked) {
    let folder = std::fs::canonicalize(&opened.folder)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or(opened.folder);
    if let Some(QuickAgain::Changed {
        opened_on,
        changed,
        fresh,
    }) = opened.again
    {
        let again = Again {
            file,
            opened_on,
            changed,
            fresh,
            busy: false,
            error: None,
        };
        match open_workbench(&folder) {
            Some(wb) => wb.update_quick(|q| q.again = Some(again)),
            None => PENDING_AGAIN.with(|p| {
                p.borrow_mut().insert(folder.clone(), again);
            }),
        }
    }
    crate::quick::welcome::open_quick(folder, None);
}

/// The open project of `folder`, when its session is open already.
fn open_workbench(folder: &str) -> Option<Workbench> {
    let shell = crate::shell::Shell::current_shell()?;
    let ids: Vec<u64> = shell
        .entries
        .with_untracked(|e| e.iter().map(|e| e.id).collect());
    ids.into_iter()
        .filter_map(|id| shell.workbench(id))
        .find(|wb| wb.project_path().as_deref() == Some(folder) && wb.has_quick())
}

/// The question waiting for `folder`'s session, taken once its project
/// has opened.
pub fn take_again(folder: &str) -> Option<Again> {
    PENDING_AGAIN.with(|p| p.borrow_mut().remove(folder))
}

/// The line under the session's actions for a copy opened from a file
/// (Q1222, Q1224): where it came from and, for a newer Sandhill's file,
/// what was left out.
pub fn opened_line(from: &sandhill_proto::OpenedFrom, kept: bool) -> String {
    let file = crate::panes::files::names::base_name(&from.file);
    let made = match (from.made_on.as_str(), from.made_with.as_str()) {
        ("", "") => String::new(),
        (day, "") => format!(", made on {}", day_words(day)),
        ("", with) => format!(", made with Sandhill {with}"),
        (day, with) => format!(", made on {} with Sandhill {with}", day_words(day)),
    };
    let mut line = if from.newer {
        format!(
            "Opened from {file}, made with Sandhill {}, newer than this one ({}).",
            from.made_with,
            env!("CARGO_PKG_VERSION")
        )
    } else {
        format!("Opened from {file}{made}.")
    };
    if !from.left_out.is_empty() {
        line.push_str(&format!(
            " The tables, the answers and the results this Sandhill reads opened; left out: {}.",
            and_list(&from.left_out)
        ));
        if from.newer {
            line.push_str(" A newer Sandhill opens it all.");
        }
    } else if !kept {
        line.push_str(
            " This is a copy in Sandhill’s own storage: Save Session… keeps it where you choose. The file is left as it is.",
        );
    }
    line
}

/// "10 December 2026" of "2026-12-10".
pub fn day_words(day: &str) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let mut parts = day.splitn(3, '-');
    let (Some(year), Some(month), Some(date)) = (parts.next(), parts.next(), parts.next()) else {
        return day.to_string();
    };
    match (month.parse::<usize>(), date.parse::<u32>()) {
        (Ok(m @ 1..=12), Ok(d)) => format!("{d} {} {year}", MONTHS[m - 1]),
        _ => day.to_string(),
    }
}

/// "a, b and c".
pub fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A card as this Sandhill writes it, with phase 5's measured tables
    /// and a figure page, is read back from a file with nothing left out
    /// (Q1224's line never shows for a file of this Sandhill's own).
    #[test]
    fn a_card_this_sandhill_writes_reads_back_with_nothing_left_out() {
        let mut page = sandhill_proto::FigurePage::new("Figure 2".into());
        page.letters = sandhill_proto::PageLetters::Upper;
        let card = sandhill_proto::QuickCard {
            tables: crate::quick::measure::made_up::page_tables(),
            pages: vec![page],
            scratch: true,
            ..Default::default()
        };
        assert!(card.tables.iter().all(|t| t.measure.is_some()));
        let (read, left_out) =
            sandhill_daemon::quick::session_file::lenient(serde_json::to_value(&card).unwrap())
                .unwrap();
        assert!(left_out.is_empty(), "{left_out:?}");
        assert_eq!(read, card);
    }

    /// The bundle's Info.plist, written by `app/bundle-mac.sh` and by the
    /// Mac app workflow, declares the session file alike in both, with its
    /// icon copied in by both (Q1225).
    #[test]
    fn both_bundles_declare_the_session_file_alike() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
        let script = std::fs::read_to_string(format!("{root}/app/bundle-mac.sh")).unwrap();
        let workflow =
            std::fs::read_to_string(format!("{root}/.github/workflows/mac-app.yml")).unwrap();
        // From the note before the file type to the end of the list, its
        // note (which names the other place) left out.
        let block = |text: &str| -> Vec<String> {
            let lines: Vec<&str> = text.lines().map(str::trim).collect();
            let start = lines
                .iter()
                .position(|l| l.starts_with("<!-- A session saved as one file"))
                .expect("the session file's type");
            let end = start
                + lines[start..]
                    .iter()
                    .position(|l| *l == "</plist>")
                    .expect("the list's end");
            let body = start
                + lines[start..]
                    .iter()
                    .position(|l| l.ends_with("-->"))
                    .unwrap()
                + 1;
            lines[body..end].iter().map(|l| l.to_string()).collect()
        };
        let declared = block(&script);
        assert_eq!(declared, block(&workflow));
        let text = declared.join("\n");
        for needed in [
            format!("<string>{SESSION_FILE_EXTENSION}</string>"),
            "<key>CFBundleDocumentTypes</key>".to_string(),
            "<key>UTExportedTypeDeclarations</key>".to_string(),
            "<string>SandhillSession</string>".to_string(),
            "<string>Owner</string>".to_string(),
        ] {
            assert!(text.contains(&needed), "{needed} in {text}");
        }
        for writer in [&script, &workflow] {
            assert!(writer.contains(
                "cp app/assets/icon/session.icns \"$app/Contents/Resources/SandhillSession.icns\""
            ));
        }
        assert!(std::path::Path::new(&format!("{root}/app/assets/icon/session.icns")).is_file());
    }

    #[test]
    fn a_session_file_is_known_by_its_whole_ending() {
        assert!(is_session_file(
            "/Users/x/Desktop/PSA ELISA.sandhill-session"
        ));
        assert!(is_session_file("PSA.SANDHILL-SESSION"));
        assert!(!is_session_file("/tmp/.sandhill-session"));
        assert!(!is_session_file("/tmp/PSA.sandhill"));
        assert!(!is_session_file("/tmp/PSA.sandhill-session.zip"));
        assert!(!is_session_file("/tmp/sandhill-session"));
    }

    #[test]
    fn the_file_is_named_from_the_session_and_what_is_typed() {
        assert_eq!(suggested_name("PSA ELISA (Sandhill)"), "PSA ELISA");
        assert_eq!(suggested_name("  "), "Session");
        assert_eq!(
            file_name("PSA ELISA").unwrap(),
            "PSA ELISA.sandhill-session"
        );
        assert_eq!(
            file_name("PSA ELISA.sandhill-session").unwrap(),
            "PSA ELISA.sandhill-session"
        );
        assert!(file_name("a/b").is_err() && file_name(".hidden").is_err());
        assert_eq!(size_words(1_812_345), "1.8 MB");
        assert_eq!(size_words(640_100), "641 KB");
        assert_eq!(size_words(12), "1 KB");
        assert_eq!(size_words(25_400_000), "25 MB");
    }

    #[test]
    fn the_line_says_where_the_copy_came_from_and_what_a_newer_file_left_out() {
        let mut from = sandhill_proto::OpenedFrom {
            file: "/Users/x/Downloads/PSA ELISA.sandhill-session".into(),
            made_on: "2026-12-10".into(),
            made_with: env!("CARGO_PKG_VERSION").into(),
            ..Default::default()
        };
        assert_eq!(
            opened_line(&from, false),
            format!(
                "Opened from PSA ELISA.sandhill-session, made on 10 December 2026 with Sandhill {}. This is a copy in Sandhill’s own storage: Save Session… keeps it where you choose. The file is left as it is.",
                env!("CARGO_PKG_VERSION")
            )
        );
        from.made_with = "0.3.0".into();
        from.newer = true;
        from.left_out = vec![
            "1 setting of Figure 1".into(),
            "1 setting of the session".into(),
        ];
        let line = opened_line(&from, false);
        assert!(
            line.starts_with("Opened from PSA ELISA.sandhill-session, made with Sandhill 0.3.0, newer than this one"),
            "{line}"
        );
        assert!(
            line.ends_with("left out: 1 setting of Figure 1 and 1 setting of the session. A newer Sandhill opens it all."),
            "{line}"
        );
    }
}
