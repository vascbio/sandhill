//! A guided project opens with the Guide tab available, with the left column
//! hidden, the Console minimized and the right column on the AI, which
//! says how to sign in while no agent is (Juanjose, 2026-12-07, question
//! 821). The full layout opens every pane. Switching never changes
//! widths. Each project's panes are remembered on this Mac, in the app's
//! settings file, except that every window opens with the Console
//! minimized (Juanjose, 2026-11-29); records from before the window's
//! design are read once into its places, guided ones the old rule left
//! with the right column hidden open once on the AI, and one saved on
//! Plots, which went on 2026-12-07, opens on the AI with the rest as saved.

use nsh_core::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::layout::{
    CONSOLE_SHARE, ConsoleTab, LEFT_SHARE, Layout, LeftTab, RIGHT_SHARE, RightTab, Vertical,
};
use crate::quick::GuideRecord;
use crate::workbench::Workbench;

/// The panes' record since Juanjose's design for the window (2026-11-28):
/// one tab per side column. Records without it are read once into the new
/// places ([`Panes::read_once`]).
const DESIGN_VERSION: u32 = 2;

/// The panes' record since a guided analysis's right column opens with no
/// agent signed in (Juanjose, 2026-11-29, question 390). Guided records
/// from before it with the column hidden open once on the AI
/// ([`Panes::ai_once`]; on Plots until 2026-12-07).
pub const PANES_VERSION: u32 = 3;

/// A project's panes as remembered: the layout, what is open and how wide.
/// Maximizing a pane and hiding the middle column stay session-only.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Panes {
    /// Missing in records written before the design: those are read once.
    #[serde(default = "older_record")]
    pub version: u32,
    pub guided: bool,
    /// Legacy `guideClosed` could come from Close Tab or the Guide's ×, so
    /// it is not read into this menu-only preference.
    pub guide_hidden_by_user: bool,
    /// The left column shows (written as before, when it held the files).
    #[serde(rename = "files")]
    pub show_left: bool,
    /// The right column shows (written as before, when it was the AI pane).
    #[serde(rename = "agents")]
    pub show_right: bool,
    pub console: bool,
    pub middle: Vertical,
    pub left_tab: LeftTab,
    pub right_tab: RightTab,
    pub console_tab: ConsoleTab,
    pub left_share: f32,
    pub right_share: f32,
    pub console_share: f32,
}

fn older_record() -> u32 {
    1
}

/// A project's panes before anything is changed: the window's own.
impl Default for Panes {
    fn default() -> Self {
        Self {
            version: PANES_VERSION,
            guided: false,
            guide_hidden_by_user: false,
            show_left: true,
            show_right: true,
            console: true,
            middle: Vertical::Split,
            left_tab: LeftTab::Files,
            right_tab: RightTab::Ai,
            console_tab: ConsoleTab::Console,
            left_share: LEFT_SHARE,
            right_share: RIGHT_SHARE,
            console_share: CONSOLE_SHARE,
        }
    }
}

impl Panes {
    /// What a project opens with the first time on this Mac.
    pub fn first(guided: bool) -> Self {
        if guided {
            Self::default().guided()
        } else {
            Self::default()
        }
    }

    /// The guided layout hides the left column with Variables ready when
    /// shown, collapses the Console to its title row and opens the right
    /// column on the AI, whether or not an agent is signed in: with none,
    /// the AI tab says how to sign in (Juanjose, 2026-11-29, question 390;
    /// on the AI since 2026-12-07, question 821, when Plots went).
    pub fn guided(self) -> Self {
        Self {
            guided: true,
            show_left: false,
            show_right: true,
            console: true,
            middle: Vertical::Top,
            left_tab: LeftTab::Variables,
            right_tab: RightTab::Ai,
            console_tab: ConsoleTab::Console,
            ..self
        }
    }

    /// The full layout: every pane open, the tabs as they were.
    pub fn full(self) -> Self {
        Self {
            guided: false,
            show_left: true,
            show_right: true,
            console: true,
            middle: Vertical::Split,
            ..self
        }
    }

    /// A record written before Juanjose's design for the window, read once
    /// into its places (`old` is the record as written). The left column
    /// keeps the files or Git when its lower pane showed them, else
    /// Variables or Packages from its upper pane, else the files (Kernels
    /// too, since they moved to the device menu on 2026-11-29);
    /// Help, Plots and the Viewer moved right, where the AI, always on
    /// screen before, keeps the tab. The widths start again at 2 : 5 : 3;
    /// the rest (what was hidden, the Console's height) is kept.
    pub fn read_once(self, old: &Value) -> Self {
        let text = |key: &str| old.get(key).and_then(Value::as_str).unwrap_or_default();
        let left_tab = match (text("bottom"), text("top")) {
            ("git", _) => LeftTab::Git,
            ("files", _) => LeftTab::Files,
            (_, "packages") => LeftTab::Packages,
            (_, "variables" | "guide") => LeftTab::Variables,
            _ => LeftTab::Files,
        };
        Self {
            version: DESIGN_VERSION,
            left_tab,
            right_tab: RightTab::Ai,
            left_share: LEFT_SHARE,
            right_share: RIGHT_SHARE,
            ..self
        }
    }

    /// A guided record from before question 390 with the right column
    /// hidden opens once on the AI (Juanjose, 2026-11-29, question 396; on
    /// Plots until it went, 2026-12-07): the 2026-11-23 rule hid it with no
    /// agent signed in, as Continue Without AI did before question 393, and
    /// the record can't tell those from the user hiding it. Written again,
    /// the user's choice is kept. The rest stays as it was.
    pub fn ai_once(self) -> Self {
        let panes = Self {
            version: PANES_VERSION,
            ..self
        };
        if self.guided && !self.show_right {
            Self {
                show_right: true,
                right_tab: RightTab::Ai,
                ..panes
            }
        } else {
            panes
        }
    }

    /// The panes as the window has them now (tracked).
    pub fn of(l: &Layout, guide: &super::Guide) -> Self {
        Panes {
            version: PANES_VERSION,
            guided: guide.guided.get(),
            guide_hidden_by_user: guide.hidden_by_user.get(),
            show_left: l.show_left.get(),
            show_right: l.show_right.get(),
            console: l.show_console.get(),
            middle: l.middle_vertical.get(),
            left_tab: l.left_tab.get(),
            right_tab: l.right_tab.get(),
            console_tab: l.console_tab.get(),
            left_share: l.left_share.get(),
            right_share: l.right_share.get(),
            console_share: l.console_share.get(),
        }
    }

    /// Puts these panes in the window.
    pub fn apply(self, l: &Layout, guide: &super::Guide) {
        batch(|| {
            guide.guided.set(self.guided);
            guide.hidden_by_user.set(self.guide_hidden_by_user);
            l.show_left.set(self.show_left);
            l.show_right.set(self.show_right);
            l.show_console.set(self.console);
            l.middle_vertical.set(self.middle);
            l.left_tab.set(self.left_tab);
            l.right_tab.set(self.right_tab);
            l.console_tab.set(self.console_tab);
            l.left_share.set(self.left_share);
            l.right_share.set(self.right_share);
            l.console_share.set(self.console_share);
        });
    }
}

/// A record as saved, read into today's panes: as it is, or once into the
/// new places when it was written before them, and a guided one hidden by
/// the old rule once on the AI. A right tab saved as Plots reads as the AI
/// ([`RightTab`]).
fn read(saved: Value) -> Option<Panes> {
    let mut panes: Panes = serde_json::from_value(saved.clone()).ok()?;
    if panes.version < DESIGN_VERSION {
        panes = panes.read_once(&saved);
    }
    if panes.version < PANES_VERSION {
        panes = panes.ai_once();
    }
    // The editor folded came from the old size buttons, which went with
    // the design: the split, with the Console's fold button to fold it.
    if panes.middle == Vertical::Bottom {
        panes.middle = Vertical::Split;
    }
    Some(panes)
}

/// A project's saved panes, if this Mac has them.
fn saved(host: &str, path: &str) -> Option<Panes> {
    read(crate::settings::project_panes(host, path))
}

impl Workbench {
    /// Opens the project's saved or default panes, and selects the Guide
    /// when the editor is empty. Called when the daemon has opened the
    /// folder, with what the folder's record says.
    pub fn open_panes(&self, path: &str, record: Option<GuideRecord>) {
        let guide = &self.guide;
        let had_guide = self.has_quick();
        self.quick_set_record(record);
        if record.is_none() {
            guide.selected.set(false);
        }
        let guided = record.is_some();
        if guide.panes_saved.get_untracked().is_some() && had_guide == guided {
            return;
        }
        let saved = saved(&self.host, path);
        let mut panes = saved.unwrap_or_else(|| Panes::first(guided));
        // Every project window opens with the Console minimized, whatever
        // was saved (Juanjose, 2026-11-29: "Default to minimize the console
        // pane when starting sandhill."); later in the session, as when the
        // project turns guided, the window keeps what the user did.
        panes.middle = if guide.panes_saved.get_untracked().is_none() {
            Vertical::Top
        } else {
            self.layout.middle_vertical.get_untracked()
        };
        if panes.middle == Vertical::Top {
            panes.console_tab = ConsoleTab::Console;
        }
        panes.apply(&self.layout, guide);
        guide.panes_saved.set(Some(panes));
        // The saved file can come back before or after the Guide record.
        if self.guide_tab_visible_untracked() && self.open_file.with_untracked(Option::is_none) {
            self.select_guide();
        }
    }

    /// Remembers the panes for this project when they change: not while a
    /// gap is dragged, or for an explored table not kept, whose folder goes
    /// when it closes. Set up once, when the window is made.
    pub fn remember_panes(&self) {
        let wb = self.clone();
        effect(move || {
            let l = wb.layout;
            let panes = Panes::of(&l, &wb.guide);
            if l.dragging.get().is_some() {
                return;
            }
            let Some(path) = wb.project.with(|p| p.as_ref().map(|p| p.path.clone())) else {
                return;
            };
            // Still only in Sandhill's storage (an explored table not kept).
            let unkept = wb
                .with_quick_untracked(|q| q.card.scratch && q.card.kept.is_none())
                .unwrap_or(false);
            if unkept
                || wb.guide.panes_saved.get_untracked().is_none()
                || wb.guide.panes_saved.get_untracked() == Some(panes)
            {
                return;
            }
            if let Ok(value) = serde_json::to_value(panes) {
                crate::settings::save_project_panes(&wb.host, &path, value);
            }
            wb.guide.panes_saved.set(Some(panes));
        });
    }

    /// View → Guided Layout and Full Layout: which panes are open changes,
    /// never the widths. Only guided projects have the guided layout.
    pub fn use_guided_layout(&self, guided: bool) {
        if self.with_quick_untracked(|_| ()).is_none() {
            return;
        }
        let l = self.layout;
        let panes = Panes::of_untracked(&l, &self.guide);
        let panes = if guided { panes.guided() } else { panes.full() };
        panes.apply(&l, &self.guide);
        if guided {
            l.show_middle.set(true);
        }
    }
}

impl Panes {
    fn of_untracked(l: &Layout, guide: &super::Guide) -> Self {
        untracked(|| Self::of(l, guide))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn a_late_guide_keeps_the_restored_document_in_front() {
        #[component]
        fn LateGuide() -> impl IntoElement {
            let wb = Workbench::new("local".into());
            wb.open_file.set(Some("analysis.json".into()));
            wb.open_panes("/fixture/guided-reopen", Some(GuideRecord::Analysis));
            let visible = wb.guide_tab_visible() && !wb.guide_active();
            view().size_full().child(text(if visible {
                "File in front"
            } else {
                "Unexpected selection"
            }))
        }

        let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<LateGuide>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(400.0), px(300.0));
        let mut app = nsh_testing::Headless::start(config).unwrap();
        app.wait_for_within("text:File in front", std::time::Duration::from_secs(5))
            .unwrap();
    }

    #[test]
    fn guided_panes_hide_the_left_column_open_the_ai_and_collapse_the_console() {
        let panes = Panes::first(true);
        assert!(panes.guided);
        assert!(!panes.show_left);
        assert!(panes.show_right);
        assert_eq!(
            (panes.left_tab, panes.right_tab),
            (LeftTab::Variables, RightTab::Ai)
        );
        assert_eq!(panes.middle, Vertical::Top);
        assert!(panes.console, "collapsed to its title row, not hidden");
        assert_eq!(panes.left_share, LEFT_SHARE);
        assert_eq!(panes.right_share, RIGHT_SHARE);
        assert_eq!(Panes::first(false), Panes::default());
    }

    #[test]
    fn the_guided_layout_opens_the_right_column_on_the_ai_signed_in_or_not() {
        // With no agent signed in the AI tab says how to sign in (question
        // 821); the layout itself is the same either way.
        let panes = Panes::first(true);
        assert!(panes.show_right, "opens anyway (question 390)");
        assert_eq!(panes.right_tab, RightTab::Ai);
        // Hidden by hand, then Guided Layout again: open, on the AI.
        let hidden = Panes {
            show_right: false,
            right_tab: RightTab::Help,
            ..panes.full()
        };
        let back = hidden.guided();
        assert!(back.show_right);
        assert_eq!(back.right_tab, RightTab::Ai);
    }

    #[test]
    fn switching_layouts_changes_panes_never_widths() {
        let dragged = Panes {
            left_share: 0.25,
            right_share: 0.27,
            console_share: 0.3,
            ..Panes::first(true)
        };
        let full = dragged.full();
        assert!(!full.guided);
        assert!(full.show_left && full.show_right);
        assert_eq!(full.middle, Vertical::Split);
        let back = full.guided();
        assert!(!back.show_left);
        for panes in [full, back] {
            assert_eq!(
                (panes.left_share, panes.right_share, panes.console_share),
                (0.25, 0.27, 0.3)
            );
        }
        assert_eq!(back.middle, Vertical::Top);
    }

    #[test]
    fn a_guide_hidden_by_the_user_stays_hidden_in_the_guided_layout() {
        let panes = Panes {
            guide_hidden_by_user: true,
            left_tab: LeftTab::Packages,
            right_tab: RightTab::Help,
            ..Panes::default()
        }
        .guided();
        assert_eq!(
            (panes.left_tab, panes.right_tab),
            (LeftTab::Variables, RightTab::Ai)
        );
        assert!(panes.guide_hidden_by_user);
    }

    #[test]
    fn records_from_before_the_design_are_read_once_into_its_places() {
        // Today's window before the design: Variables over Files on the
        // left, the AI pane on the right, columns 1 : 2 : 1.
        let old = |top: &str, bottom: &str| {
            read(serde_json::json!({
                "guided": false, "files": true, "agents": false, "console": true,
                "left": "top", "middle": "bottom", "top": top, "bottom": bottom,
                "consoleTab": "jobs", "leftShare": 0.31, "agentsShare": 0.22,
                "variablesShare": 0.6, "consoleShare": 0.42
            }))
            .unwrap()
        };
        // The files and Git keep the left; else its upper pane's tab; Help,
        // Plots and the Viewer went right, where the AI keeps the tab.
        assert_eq!(old("kernels", "files").left_tab, LeftTab::Files);
        assert_eq!(old("packages", "git").left_tab, LeftTab::Git);
        assert_eq!(old("kernels", "plots").left_tab, LeftTab::Files);
        assert_eq!(old("packages", "viewer").left_tab, LeftTab::Packages);
        assert_eq!(old("variables", "plots").left_tab, LeftTab::Variables);
        assert_eq!(old("help", "viewer").left_tab, LeftTab::Files);
        let panes = old("help", "plots");
        assert_eq!(panes.right_tab, RightTab::Ai);
        assert_eq!(panes.version, PANES_VERSION);
        // The widths start again at 2 : 5 : 3; the rest is kept.
        assert_eq!(
            (panes.left_share, panes.right_share),
            (LEFT_SHARE, RIGHT_SHARE)
        );
        assert_eq!(panes.console_share, 0.42);
        assert!(panes.show_left && !panes.show_right && panes.console);
        // The editor folded by the old size buttons reads as the split.
        assert_eq!(panes.middle, Vertical::Split);
        assert_eq!(panes.console_tab, ConsoleTab::Jobs);
        // Read once: written again, it reads as it is, the shares kept.
        let again = read(
            serde_json::to_value(Panes {
                left_share: 0.25,
                ..panes
            })
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            again,
            Panes {
                left_share: 0.25,
                ..panes
            }
        );
    }

    #[test]
    fn a_project_saved_on_the_kernels_tab_opens_on_files_keeping_the_rest() {
        // Kernels moved to the device menu (Juanjose, 2026-11-29): a record
        // written while it was the left column's tab still reads, on Files,
        // its widths and the rest as they were.
        let mut saved = serde_json::to_value(Panes {
            left_share: 0.26,
            right_share: 0.24,
            console_share: 0.4,
            right_tab: RightTab::Help,
            ..Panes::default()
        })
        .unwrap();
        saved["leftTab"] = serde_json::json!("kernels");
        let panes = read(saved).unwrap();
        assert_eq!(panes.left_tab, LeftTab::Files);
        assert_eq!(panes.right_tab, RightTab::Help);
        assert_eq!(
            (panes.left_share, panes.right_share, panes.console_share),
            (0.26, 0.24, 0.4)
        );
        // Written again, it says Files.
        assert_eq!(
            serde_json::to_value(panes).unwrap()["leftTab"],
            serde_json::json!("files")
        );
    }

    #[test]
    fn a_project_saved_on_plots_opens_on_the_ai_keeping_the_rest() {
        // Plots went (Juanjose, 2026-12-07, question 847): a record saved
        // while it was the right column's tab still reads whole, on the
        // AI, its widths and the rest as they were.
        let kept = Panes {
            show_left: false,
            console: false,
            left_tab: LeftTab::Git,
            console_tab: ConsoleTab::Jobs,
            left_share: 0.26,
            right_share: 0.24,
            console_share: 0.4,
            ..Panes::default()
        };
        let mut saved = serde_json::to_value(kept).unwrap();
        saved["rightTab"] = serde_json::json!("plots");
        assert_eq!(read(saved).unwrap(), kept);
        // A guided one too, shown or hidden.
        for show_right in [true, false] {
            let guided = Panes {
                show_right,
                right_share: 0.33,
                ..Panes::first(true)
            };
            let mut saved = serde_json::to_value(guided).unwrap();
            saved["rightTab"] = serde_json::json!("plots");
            assert_eq!(read(saved).unwrap(), guided);
        }
        // Written again, it says the AI.
        assert_eq!(
            serde_json::to_value(kept).unwrap()["rightTab"],
            serde_json::json!("ai")
        );
    }

    #[test]
    fn guided_records_hidden_by_the_old_rule_open_once_on_the_ai() {
        // Written before the design: guided, the AI pane hidden as the
        // 2026-11-23 rule left it with no agent signed in.
        let before = read(serde_json::json!({
            "guided": true, "files": false, "agents": false, "console": true,
            "left": "split", "middle": "top", "top": "variables", "bottom": "plots",
            "consoleTab": "console", "leftShare": 0.25, "agentsShare": 0.25,
            "variablesShare": 0.5, "consoleShare": 0.35
        }))
        .unwrap();
        assert!(before.show_right, "question 396");
        assert_eq!(before.right_tab, RightTab::Ai);
        assert_eq!(before.left_tab, LeftTab::Variables);
        assert!(!before.show_left);
        assert_eq!(before.version, PANES_VERSION);
        // Written by the design's first builds: the same, the rest kept.
        let design = Panes {
            version: DESIGN_VERSION,
            show_right: false,
            left_tab: LeftTab::Git,
            right_tab: RightTab::Help,
            left_share: 0.22,
            right_share: 0.27,
            ..Panes::first(true)
        };
        let opened = read(serde_json::to_value(design).unwrap()).unwrap();
        assert_eq!(
            opened,
            Panes {
                version: PANES_VERSION,
                show_right: true,
                right_tab: RightTab::Ai,
                ..design
            }
        );
        // Once: hidden again by the user, it stays hidden.
        let hidden = Panes {
            show_right: false,
            ..opened
        };
        assert_eq!(read(serde_json::to_value(hidden).unwrap()).unwrap(), hidden);
        // Shown on another tab, the full layout and ordinary projects: as
        // they were.
        for kept in [
            Panes {
                version: DESIGN_VERSION,
                right_tab: RightTab::Help,
                ..Panes::first(true)
            },
            Panes {
                version: DESIGN_VERSION,
                show_right: false,
                ..Panes::first(true).full()
            },
            Panes {
                version: DESIGN_VERSION,
                show_right: false,
                ..Panes::default()
            },
        ] {
            assert_eq!(
                read(serde_json::to_value(kept).unwrap()).unwrap(),
                Panes {
                    version: PANES_VERSION,
                    ..kept
                }
            );
        }
    }

    #[test]
    fn older_panes_ignore_an_unverified_guide_close_and_keep_the_other_choices() {
        let read_back = read(serde_json::json!({
            "guided": true,
            "guideClosed": true,
            "top": "guide",
            "leftShare": 0.4
        }))
        .unwrap();
        assert_eq!(
            read_back,
            Panes {
                guided: true,
                left_tab: LeftTab::Variables,
                ..Panes::default()
            }
        );
        let panes = Panes::first(true);
        let again = read(serde_json::to_value(panes).unwrap()).unwrap();
        assert_eq!(again, panes);
        let user_changed = Panes {
            show_left: true,
            guide_hidden_by_user: true,
            ..panes
        };
        let saved = serde_json::to_value(user_changed).unwrap();
        assert_eq!(saved["guideHiddenByUser"], true);
        assert!(saved.get("guideClosed").is_none());
        let again = read(saved).unwrap();
        assert_eq!(again, user_changed);
    }

    #[test]
    fn panes_are_written_with_their_version_and_one_tab_per_side() {
        let saved = serde_json::to_value(Panes::first(true)).unwrap();
        assert_eq!(saved["version"], PANES_VERSION);
        assert_eq!(saved["middle"], "top");
        assert_eq!(saved["leftTab"], "variables");
        assert_eq!(saved["rightTab"], "ai");
        assert_eq!(saved["consoleTab"], "console");
        assert_eq!(saved["files"], false);
        assert_eq!(saved["agents"], true);
        assert_eq!(saved["rightShare"], serde_json::json!(RIGHT_SHARE));
        for gone in ["top", "bottom", "left", "variablesShare", "agentsShare"] {
            assert!(saved.get(gone).is_none(), "{gone}");
        }
    }

    /// The property below's shrunk case (2026-12-07): a guided record of
    /// the design's first builds, hidden by the old rule while on the
    /// Viewer, opens once on the AI; the property had expected the Viewer.
    #[test]
    fn a_hidden_guided_record_on_the_viewer_opens_once_on_the_ai() {
        let saved = serde_json::json!({
            "version": 2, "guided": true, "guideHiddenByUser": false,
            "files": false, "agents": false, "console": false, "middle": "split",
            "leftTab": "files", "rightTab": "viewer", "consoleTab": "console",
            "leftShare": 0.05, "rightShare": 0.05, "consoleShare": 0.05,
        });
        let panes = read(saved).unwrap();
        assert!(panes.show_right);
        assert_eq!(panes.right_tab, RightTab::Ai);
        assert_eq!(
            (panes.left_share, panes.right_share, panes.console_share),
            (0.05, 0.05, 0.05)
        );
    }

    /// Saved layouts are a format Sandhill reads (CLAUDE.md, property
    /// tests): any record of any version, with any right tab including
    /// Plots, which went on 2026-12-07, reads into a tab that exists and
    /// keeps its columns, widths and Console as saved, but for the changes
    /// the older versions are read once with.
    mod properties {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #[test]
            fn any_record_reads_into_a_tab_that_exists_keeping_its_columns(
                version in 1u32..=4,
                flags in proptest::array::uniform5(any::<bool>()),
                middle in prop::sample::select(vec!["split", "top", "bottom"]),
                left in prop::sample::select(vec!["files", "variables", "git", "packages", "kernels"]),
                right in prop::sample::select(vec!["ai", "plots", "viewer", "help"]),
                console_tab in prop::sample::select(vec!["console", "terminal", "jobs"]),
                shares in proptest::array::uniform3(0.05f32..0.9),
            ) {
                let [guided, hidden_by_user, show_left, show_right, console] = flags;
                let saved = serde_json::json!({
                    "version": version, "guided": guided, "guideHiddenByUser": hidden_by_user,
                    "files": show_left, "agents": show_right, "console": console,
                    "middle": middle, "leftTab": left, "rightTab": right,
                    "consoleTab": console_tab, "leftShare": shares[0],
                    "rightShare": shares[1], "consoleShare": shares[2],
                });
                let panes = read(saved).expect("every record reads");
                // A guided record the old rule hid opens once, on the AI.
                let reopened = version < PANES_VERSION && guided && !show_right;
                // A right tab that exists: Plots reads as the AI; a record
                // from before the design keeps the AI in front.
                let tab = match (version, right) {
                    _ if reopened => RightTab::Ai,
                    (1, _) | (_, "ai" | "plots") => RightTab::Ai,
                    (_, "viewer") => RightTab::Viewer,
                    _ => RightTab::Help,
                };
                prop_assert_eq!(panes.right_tab, tab);
                // The Console and its height stay; the editor folded by the
                // old size buttons reads as the split.
                prop_assert_eq!(panes.console, console);
                prop_assert_eq!(panes.console_share, shares[2]);
                let want_middle = if middle == "top" { Vertical::Top } else { Vertical::Split };
                prop_assert_eq!(panes.middle, want_middle);
                prop_assert_eq!(panes.show_left, show_left);
                prop_assert_eq!(panes.guided, guided);
                if version >= DESIGN_VERSION {
                    // Since the design the widths and the left tab are kept
                    // (Kernels reads as Files).
                    prop_assert_eq!((panes.left_share, panes.right_share), (shares[0], shares[1]));
                    let left_tab = match left {
                        "variables" => LeftTab::Variables,
                        "git" => LeftTab::Git,
                        "packages" => LeftTab::Packages,
                        _ => LeftTab::Files,
                    };
                    prop_assert_eq!(panes.left_tab, left_tab);
                } else {
                    // Read once into the design's places at 2 : 5 : 3.
                    prop_assert_eq!((panes.left_share, panes.right_share), (LEFT_SHARE, RIGHT_SHARE));
                }
                // The right column stays as saved, but for a guided one
                // the old rule hid, which opens once, on the AI.
                if reopened {
                    prop_assert!(panes.show_right);
                } else {
                    prop_assert_eq!(panes.show_right, show_right);
                }
                // Written again, it reads as it is.
                let again = read(serde_json::to_value(panes).unwrap()).unwrap();
                prop_assert_eq!(again, Panes { version: again.version, ..panes });
            }
        }
    }
}
