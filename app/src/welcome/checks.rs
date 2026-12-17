//! Welcome's commands for the check aid (`src/checks.rs`), each doing what
//! a click or a typed line does: `welcome page general`, `welcome device
//! lab`, `welcome rename local Desk`... (`settings …` is another name for
//! them: the window was the Settings window from 2026-12-01 to 2026-12-06).
//! It is found by its title, "Welcome to Sandhill".
//!
//! - `press-close`: its close button, as AppKit presses it (it hides
//!   while the main window is open, else asks to quit);
//! - `show`: brings it up (the ☰ menu's Welcome);
//! - `page NAME`: a sidebar row (`recent`, `analysis`, `ready`,
//!   `general`, `agents`, `resources`, `trusted`), one of Agents' tabs
//!   (`skills`, `connectors`, `usage`), or a page opened from another
//!   (`explore`, `footprint`: Sandhill's Files);
//! - `scroll Y`: the page scrolled to Y points down;
//! - `device HOST`: a device's row; `menu device HOST`: its right-click
//!   menu; `menu project HOST PATH`: a project row's ⋯ menu;
//! - `rename HOST NAME`: Rename… with NAME typed, then Rename;
//! - `server NAME`: Connect to Server… with NAME typed, then Connect;
//!   `server-dialog`: only opens it;
//! - `pin HOST PATH`, `forget HOST PATH`, `delete-ask HOST PATH`,
//!   `delete HOST PATH`, `icon HOST PATH ICON`, `icon-dialog HOST PATH`;
//! - `open HOST PATH`: a project row's click (also while Welcome isn't
//!   open);
//! - `chooser HOST`: Sandhill's folder chooser on HOST (servers' Open
//!   Folder…); `chooser-go PATH`, `chooser-pick`, `chooser-cancel`,
//!   `chooser-hidden`, `chooser-new NAME`: its path field, Open, Cancel,
//!   the hidden-names toggle and New Folder; `chooser-files EXT`: the open
//!   chooser in its file mode (files ending in EXT); `chooser-select NAME`:
//!   an entry clicked once; `chooser-state`: logs the folder, the picked
//!   entry and what Open would hand back;
//! - `untrust HOST PATH`: a trusted folder's ×;
//! - `theme light|dark|system`: General's theme (whether Welcome is
//!   open or not); `toggle-theme`: the title strip's button;
//! - `flag KEY on|off`: one of General's switches;
//! - `fonts`: General's code font list; `glass on|off`; `see-through N`:
//!   General's See-through slider at N (0 solid, 50 Finder's, 100 the most
//!   see-through); `sizes UI CODE`: General's interface and code sizes;
//! - `code-font NAME|system`: General's code font; `italic on|off`,
//!   `ligatures on|off`: its Italic in syntax highlighting and Ligatures;
//! - `pipe native|magrittr`: General's Pipe typed by ⇧⌘M, `|>` or `%>%`;
//! - `resources-host HOST`, `resources-select CATEGORY`,
//!   `resources-ask ACTION`, `resources-cancel`: Resources and Storage
//!   (never `resources-run`: it would act on this Mac's real daemon);
//! - `footprint-review`: Sandhill's Files' Review… (planning only; the
//!   check aid never presses Uninstall);
//! - `footprint-read HOST`: its Read Again; `footprint-gene-ask HOST
//!   FOLDER`, `footprint-gene-remove HOST FOLDER`, `footprint-gene-cancel
//!   HOST`: a gene file's Remove… asked in its row, its red Remove and
//!   Cancel;
//! - `install-sample`: the install confirmation with a made-up plan;
//! - `agents …`: Settings → Agents (`agent_pages::check`): `agents state`
//!   logs whether it is checking, the accounts and the sign-in shown;
//!   `agents sign-in ID` an account's Sign In… (Sandhill's first page);
//!   `agents start` its Start or Continue in Browser, only in a test home;
//!   `agents close` the sheet's Cancel or Done; `agents install-ask KIND`,
//!   `agents add-ask KIND` and `agents cancel` the page's own questions;
//!   `agents add KIND NAME` its Add Account with NAME typed, only in a
//!   test home.
//!   It never presses Copy Link or Copy Code (the clipboard is this Mac's);
//! - R and Python (`ready/mod.rs`, `command`): `ready-state` logs the
//!   device, the check, the cards and what is open; `ready-host HOST`;
//!   `ready-card N` opens or closes card N (from 0); `ready-panel
//!   add|updates|check|kits|none`; `ready-search TEXT` types a search in
//!   Add Packages; `ready-pick N` ticks result N; `ready-install-picked`
//!   (its review only); `ready-details`; `ready-for ID` opens a "Ready for"
//!   row; `ready-add ID` (its review only); `ready-more` (More's menu);
//!   `ready-new`; `ready-python-form`, `ready-python-name NAME`;
//!   `ready-runtime cran|brew|miniforge` (its review only);
//!   `ready-omicverse-make`: sandhill-omicverse's Make… (its review only);
//!   `ready-omicverse-repair`: its Repair…, on its card's Check and Repair
//!   or under its row (the review only); `ready-cancel`: a review's Cancel;
//!   `ready-advanced`; `ready-record`; `ready-change`; `ready-setup`,
//!   `ready-setup-mode own|existing`, `ready-setup-continue` (never past
//!   the review), `ready-setup-back`, `ready-later`;
//!   `ready-setup-kit ID on|off` and `ready-setup-lang r|python on|off`
//!   tick the set-up's kits and languages; `ready-setup-run` presses Set Up
//!   at the review, but only in a test home (`checks::may_install`);
//!   `ready-review-run` presses a package review's Install, only for
//!   Sandhill's own R and Python in a test home.
//!   Otherwise none presses Install,
//!   Run, Remove, Finish It, Undo It or Open Terminal Here;
//! - `explore-choose`: Explore a Table's Choose Tables… (after `pick`);
//! - `open-file PATH`: a session file opened as a double-click in Finder
//!   opens it (Q1217);
//! - `explore-new-table`: Explore a Table's New Table… (statistics phase 1);
//! - `analysis-…`: Start an Analysis's choices (`start_analysis::check`),
//!   with "Work in R or Python?" (`analysis-language r|python`,
//!   `analysis-compare`) and `analysis-state`;
//! - `geo-…`: its GEO stages (`start_analysis::geo::checks`), with a
//!   single-cell study's Work in row (`geo-language r|python`);
//! - `close`: closes the dialog or menu over Welcome;
//! - `state`: logs the page, the device chosen in Welcome, the devices'
//!   links and the open projects.

use super::{Dialog, Link, Menu, Page, Welcome, prefs};
use nsh_core::prelude::*;

pub fn start(_w: &Welcome) {
    crate::checks::start_reader();
}

fn two(arg: &str) -> Result<(String, String), String> {
    let (a, b) = arg
        .split_once(' ')
        .ok_or_else(|| format!("expected two words: {arg:?}"))?;
    Ok((a.to_string(), b.trim().to_string()))
}

/// Runs one command; the text it returns follows `did: …` in the log.
pub async fn run(line: &str) -> Result<String, String> {
    let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
    let arg = arg.trim();
    // These work whether Welcome was ever open: since stage 4 of
    // `docs/design/done/welcome-to-main-window-plan.md` Sandhill starts on the
    // main window, and Welcome opens only when asked.
    match cmd {
        // The house button's.
        "show" => {
            super::show();
            return Ok(String::new());
        }
        "theme" => {
            Welcome::shared().choose_appearance(match arg {
                "light" => Some("light"),
                "dark" => Some("dark"),
                _ => None,
            });
            return Ok(String::new());
        }
        // `see-through N`: General's See-through slider at N (0 to 100),
        // applying in every window; General shows it when open.
        "see-through" => {
            let level: u8 = arg
                .parse()
                .map_err(|_| format!("see-through {arg}: give 0 to 100"))?;
            prefs::save_see_through(level);
            if let Some(w) = Welcome::current() {
                w.bump();
            }
            return Ok(String::new());
        }
        // Without Welcome's window, as its Recent row opens it.
        "open" if Welcome::current().is_none() => {
            let (host, path) = two(arg)?;
            Welcome::shared().open_projects_at(host, vec![path]);
            return Ok(String::new());
        }
        _ => {}
    }
    let w = Welcome::current().ok_or("Welcome is not open")?;
    match cmd {
        "show" => super::show(),
        "press-close" => {
            let _ = run_on_main_thread(press_close).await;
        }
        "page" => w.show_page(Page::from_name(arg).ok_or(format!("no page {arg:?}"))?),
        "scroll" => {
            let y: f32 = arg.parse().map_err(|_| format!("{arg:?} isn't a number"))?;
            w.scroll_page_to(y);
        }
        "device" => w.show_device(arg),
        "menu" => {
            let (kind, rest) = two(arg)?;
            let at = point(px(420.0), px(220.0));
            match kind.as_str() {
                "device" => w.menu.set(Some(Menu::Device(rest, at))),
                "project" => {
                    let (host, path) = two(&rest)?;
                    w.show_project_menu(host, path, at);
                }
                other => return Err(format!("no menu {other:?}")),
            }
        }
        "rename" => {
            let (host, name) = two(arg).unwrap_or((arg.to_string(), String::new()));
            w.ask_rename(host);
            timer(std::time::Duration::from_millis(300)).await;
            w.rename_text.set(name);
            timer(std::time::Duration::from_millis(300)).await;
            w.save_rename();
        }
        "server-dialog" => w.ask_server(),
        // Sandhill's Files' Review… (it only plans; nothing is removed).
        "footprint-review" => w.footprint_review(),
        // A gene file's row in Sandhill's Files (Remove… asked, the red
        // Remove, Cancel) and Read Again.
        "footprint-gene-ask" | "footprint-gene-remove" | "footprint-gene-cancel" => {
            let (host, folder) = arg.split_once(' ').unwrap_or((arg, ""));
            let what = cmd.trim_start_matches("footprint-gene-");
            w.footprint.check_gene_file(what, host, folder);
        }
        "footprint-read" => w.footprint.refresh_footprint(arg),
        "install-sample" => w.dialog.set(Some(Dialog::InstallSample)),
        cmd if cmd.starts_with("analysis-") => {
            return super::start_analysis::check(&w, cmd, arg);
        }
        cmd if cmd.starts_with("geo-") => {
            return super::start_analysis::geo::checks::run(&w, cmd, arg);
        }
        "server" => {
            w.ask_server();
            timer(std::time::Duration::from_millis(300)).await;
            w.server_text.set(arg.to_string());
            timer(std::time::Duration::from_millis(300)).await;
            w.add_server(arg.to_string());
        }
        "pin" => {
            let (host, path) = two(arg)?;
            let on = !w
                .pinned
                .get_untracked()
                .get(&host)
                .is_some_and(|p| p.contains(&path));
            w.set_pin(&host, &path, on);
        }
        "forget" => {
            let (host, path) = two(arg)?;
            w.ask_forget_project(host, path);
        }
        "delete-ask" => {
            let (host, path) = two(arg)?;
            w.deleting.set(Some((host, path)));
        }
        "delete" => {
            let (host, path) = two(arg)?;
            w.delete_project(host, path);
        }
        "icon-dialog" => {
            let (host, path) = two(arg)?;
            w.dialog.set(Some(Dialog::Icon(host, path)));
        }
        "icon" => {
            let (host, rest) = two(arg)?;
            let (path, icon) = two(&rest)?;
            prefs::save_project_icon(&host, &path, Some(&icon));
            w.bump();
        }
        "open" => {
            let (host, path) = two(arg)?;
            w.open_projects_at(host, vec![path]);
        }
        "chooser" => {
            w.selected_host.set(arg.to_string());
            w.open_server_chooser(arg.to_string());
        }
        "chooser-go" | "chooser-pick" | "chooser-cancel" | "chooser-hidden" | "chooser-new"
        | "chooser-select" | "chooser-files" | "chooser-state" => {
            let dialog = w
                .folder
                .get_untracked()
                .ok_or("no folder chooser is open")?;
            match cmd {
                "chooser-go" => dialog.go_typed(arg),
                "chooser-pick" => dialog.choose(),
                "chooser-cancel" => dialog.cancel(),
                "chooser-hidden" => dialog.toggle_hidden(),
                // An entry clicked once (a folder is entered, a file picked).
                "chooser-select" => dialog.click(arg),
                // The open chooser in its file mode: files ending in ARG
                // (any file without one), the folder no answer.
                "chooser-files" => {
                    let ext = arg.to_string();
                    let files =
                        dialog.files(move |name| ext.is_empty() || name.ends_with(&ext), false);
                    // A chooser equals its file-mode copy: cleared first so
                    // the new one shows.
                    w.folder.set(None);
                    w.folder.set(Some(files));
                }
                "chooser-state" => return Ok(format!(": {}", dialog.state())),
                _ => dialog.make_folder(arg.to_string()),
            }
        }
        "untrust" => {
            let (host, path) = two(arg)?;
            w.untrust_folder(host, path);
        }
        "theme" => w.choose_appearance(match arg {
            "light" => Some("light"),
            "dark" => Some("dark"),
            _ => None,
        }),
        "toggle-theme" => w.toggle_theme(),
        "fonts" => {
            w.show_page(Page::General);
            w.general.font_menu.set(true);
            w.list_mono_fonts_now();
        }
        "glass" => {
            prefs::save_glass(arg == "on");
            w.bump();
        }
        // `flag KEY on|off`: one of General's switches (`ghostCells`,
        // `notebookConsole`...), as its row sets it.
        "flag" => {
            let (key, on) = two(arg)?;
            prefs::save_flag(&key, on == "on");
            w.bump();
        }
        // `sizes UI CODE`: General's interface and code sizes, as its
        // steppers set them.
        "sizes" => {
            let mut n = arg.split_whitespace().filter_map(|v| v.parse::<f32>().ok());
            let (ui, code) = (
                n.next().ok_or("sizes UI CODE")?,
                n.next().ok_or("sizes UI CODE")?,
            );
            let mut t = prefs::typography();
            t.ui_size = ui.clamp(*prefs::UI_SIZES.start(), *prefs::UI_SIZES.end());
            t.code_size = code.clamp(*prefs::CODE_SIZES.start(), *prefs::CODE_SIZES.end());
            prefs::save_typography(&t);
            w.bump();
        }
        // `code-font NAME|system`, `italic on|off`, `ligatures on|off`: the
        // rest of General's Fonts, as its list and switches set them.
        "code-font" => {
            let mut t = prefs::typography();
            t.code_font = (arg != "system" && !arg.is_empty()).then(|| arg.to_string());
            prefs::save_typography(&t);
            w.bump();
        }
        "italic" | "ligatures" => {
            let mut t = prefs::typography();
            let on = match arg {
                "on" => true,
                "off" => false,
                _ => return Err(format!("{cmd} on|off")),
            };
            if cmd == "italic" {
                t.italic = on;
            } else {
                t.ligatures = on;
            }
            prefs::save_typography(&t);
            w.bump();
        }
        "pipe" => {
            let pipe = match arg {
                "native" => "|>",
                "magrittr" => "%>%",
                _ => return Err("pipe native|magrittr".into()),
            };
            prefs::save_r_pipe(pipe);
            w.bump();
        }
        "resources-host" => w.resources.toggle_host(&w, arg),
        "resources-select" => w.resources.toggle_category(arg),
        "resources-ask" => w.resources.ask(&w, arg)?,
        "resources-cancel" => w.resources.cancel_question(),
        "explore-new-table" => {
            w.show_page(Page::from_name("explore").ok_or("no Explore a Table page")?);
            crate::quick::welcome::new_table(&w);
        }
        "explore-choose" => {
            w.show_page(Page::from_name("explore").ok_or("no Explore a Table page")?);
            crate::quick::welcome::choose_tables(&w);
        }
        // A session file opened as a double-click in Finder opens it.
        "open-file" => {
            if !crate::quick::one_file::take_session_files(vec![arg.to_string()]).is_empty() {
                return Err(format!("{arg} isn't a session file"));
            }
        }
        "agents" => return super::agent_pages::check(arg),
        "ready-state" => return Ok(super::ready::state_line(&w)),
        cmd if cmd.starts_with("ready-") => super::ready::command(&w, cmd, arg)?,
        "close" => {
            w.close_dialog();
            w.menu.set(None);
            w.folder.set(None);
        }
        "state" => {
            let links: Vec<String> = w.machines.with_untracked(|m| {
                let mut v: Vec<String> = m
                    .iter()
                    .map(|(h, m)| {
                        format!(
                            "{h}={}",
                            match &m.link {
                                Link::Ready => "ready".to_string(),
                                Link::Connecting => "connecting".into(),
                                Link::Disconnected => "disconnected".into(),
                                Link::Failed(e) => format!("failed({e})"),
                            }
                        )
                    })
                    .collect();
                v.sort();
                v
            });
            return Ok(format!(
                ": page {:?}, chosen device {}, devices {}, open {:?}, servers {:?}",
                w.page.get_untracked(),
                w.selected_host.get_untracked(),
                links.join(" "),
                w.open.get_untracked(),
                w.servers.get_untracked()
            ));
        }
        other => return Err(format!("unknown Welcome command {other:?}")),
    }
    Ok(String::new())
}

/// Presses Welcome's close button through AppKit (`performClose:`), the way
/// the red button and Close Window (⇧⌘W) do.
fn press_close() {
    use nsh_platform_macos::objc2::MainThreadMarker;
    use nsh_platform_macos::objc2_app_kit::NSApplication;
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    for window in NSApplication::sharedApplication(mtm).windows().iter() {
        if window.title().to_string() == super::WELCOME_TITLE {
            window.performClose(None);
        }
    }
}
