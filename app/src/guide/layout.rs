//! A guided project opens with the Guide tab available, with the left column
//! hidden, the Console minimized and the right column on the AI, which
//! says how to sign in while no agent is (Juanjose, 2026-12-07, question
//! 821). The full layout is an ordinary project's: every pane open, the
//! left column on Files, and the file last looked at in the middle, or the
//! Guide while none is open (Juanjose, 2027-01-01, question 1745).
//! Switching never changes widths. Each project's panes are remembered on this Mac, in the app's
//! settings file, except that every window opens with the Console
//! minimized (Juanjose, 2026-11-29); records from before the window's
//! design are read once into its places, guided ones the old rule left
//! with the right column hidden open once on the AI, and one saved on
//! Plots, which went on 2026-12-07, opens on the AI with the rest as saved.

use nsh_core::prelude::*;
use sandhill_proto::{Call, FileStat};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::layout::{
    CONSOLE_SHARE, ConsoleTab, LEFT_WIDTH, Layout, LeftTab, OldShares, RIGHT_PART, RightTab,
    Vertical,
};
use crate::quick::GuideRecord;
use crate::workbench::{Workbench, restorable};

/// The panes' record since Juanjose's design for the window (2026-11-28):
/// one tab per side column. Records without it are read once into the new
/// places ([`Panes::read_once`]).
const DESIGN_VERSION: u32 = 2;

/// The panes' record since a guided analysis's right column opens with no
/// agent signed in (Juanjose, 2026-11-29, question 390). Guided records
/// from before it with the column hidden open once on the AI
/// ([`Panes::ai_once`]; on Plots until 2026-12-07).
const AI_VERSION: u32 = 3;

/// The panes' record since the left column has a width in points and the
/// right one a part of what it leaves (Juanjose, 2026-12-31, Q1728). The
/// shares of the window in records from before it are turned into those
/// once, when the window's size is known ([`Layout::carry_over`]). The new
/// widths have names of their own, so an older Sandhill reading this record
/// opens at its own first widths.
pub const PANES_VERSION: u32 = 4;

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
    /// The left column's points.
    pub left_width: f32,
    /// The right column's part of what the left one leaves.
    pub right_part: f32,
    /// Shares of the window that a record from before
    /// [`PANES_VERSION`] holds, one of them dragged.
    #[serde(skip)]
    pub old_shares: Option<OldShares>,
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
            left_width: LEFT_WIDTH,
            right_part: RIGHT_PART,
            old_shares: None,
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

    /// The full layout: every pane open as in an ordinary project, the left
    /// column on Files (Juanjose, 2027-01-01, question 1745), the other tabs
    /// as they were.
    pub fn full(self) -> Self {
        Self {
            guided: false,
            show_left: true,
            show_right: true,
            console: true,
            middle: Vertical::Split,
            left_tab: LeftTab::Files,
            ..self
        }
    }

    /// A record written before Juanjose's design for the window, read once
    /// into its places (`old` is the record as written). The left column
    /// keeps the files or Git when its lower pane showed them, else
    /// Variables or Packages from its upper pane, else the files (Kernels
    /// too, since they moved to the device menu on 2026-11-29);
    /// Help, Plots and the Viewer moved right, where the AI, always on
    /// screen before, keeps the tab. The widths start again at the first
    /// ones; the rest (what was hidden, the Console's height) is kept.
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
            left_width: LEFT_WIDTH,
            right_part: RIGHT_PART,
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
            version: AI_VERSION,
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

    /// A record that holds shares of the window (`old` is the record as
    /// written): a dragged one is kept for when the window's size is known,
    /// and one never dragged takes the new first widths.
    pub fn in_points(self, old: &Value) -> Self {
        let share = |key: &str, first: f32| {
            let saved = old.get(key).and_then(Value::as_f64);
            saved.map_or(first, |share| share as f32)
        };
        let shares = OldShares {
            left: share("leftShare", OldShares::FIRST.left),
            right: share("rightShare", OldShares::FIRST.right),
        };
        Self {
            version: PANES_VERSION,
            left_width: LEFT_WIDTH,
            right_part: RIGHT_PART,
            old_shares: shares.any_dragged().then_some(shares),
            ..self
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
            left_width: l.left_width.get(),
            right_part: l.right_part.get(),
            old_shares: l.old_shares.get(),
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
            l.left_width.set(self.left_width);
            l.right_part.set(self.right_part);
            l.old_shares.set(self.old_shares);
            l.console_share.set(self.console_share);
        });
    }
}

/// A record as saved, read into today's panes: as it is, or once into the
/// new places when it was written before them, a guided one hidden by the
/// old rule once on the AI, and widths saved as shares of the window once
/// into today's. A right tab saved as Plots reads as the AI
/// ([`RightTab`]).
fn read(saved: Value) -> Option<Panes> {
    let mut panes: Panes = serde_json::from_value(saved.clone()).ok()?;
    let before_design = panes.version < DESIGN_VERSION;
    if before_design {
        panes = panes.read_once(&saved);
    }
    if panes.version < AI_VERSION {
        panes = panes.ai_once();
    }
    if panes.version < PANES_VERSION {
        panes = if before_design {
            Panes {
                version: PANES_VERSION,
                ..panes
            }
        } else {
            panes.in_points(&saved)
        };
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
            // Nor before widths saved as shares are today's.
            if l.dragging.get().is_some() || panes.old_shares.is_some() {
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

    /// The title bar's Guided | Full, View → Guided Layout and Full Layout,
    /// and the ☰ menu: which panes are open and what the middle shows
    /// change, never the widths. Only guided projects have the guided
    /// layout. The layout already there chosen again opens (or hides) its
    /// panes, and what shows stays.
    pub fn use_guided_layout(&self, guided: bool) {
        if self.with_quick_untracked(|_| ()).is_none() {
            return;
        }
        let l = self.layout;
        let now = Panes::of_untracked(&l, &self.guide);
        let panes = match (guided, now.guided) {
            (true, _) => now.guided(),
            (false, true) => now.full(),
            (false, false) => Panes {
                left_tab: now.left_tab,
                ..now.full()
            },
        };
        batch(|| {
            panes.apply(&l, &self.guide);
            l.show_middle.set(true);
            l.unfill();
            if guided == now.guided {
                return;
            }
            if !guided {
                self.show_last_file();
            } else if self.guide_tab_visible_untracked() {
                self.select_guide();
            }
        });
    }

    /// The file last looked at comes in front of the Guide, as its tab
    /// brings it; a table, a diff or another tab in front stays. In a
    /// project opened again with a table or a web page shown last, which
    /// don't show by themselves, it is the last tab of another kind. A file
    /// that is gone from disk gives the Guide its place back.
    fn show_last_file(&self) {
        let last = || {
            self.tabs
                .with_untracked(|tabs| tabs.iter().rfind(|t| restorable(t)).cloned())
        };
        let file = self.open_file.get_untracked().or_else(last);
        let (true, Some(file)) = (self.guide_selected(), file) else {
            return;
        };
        crate::window::show_file(self, file.clone());
        let (Some(daemon), Some(path)) = (self.daemon(), self.join(&file)) else {
            return;
        };
        let stat = daemon.call::<Vec<FileStat>>(Call::StatFiles {
            paths: vec![path],
            pixels: false,
        });
        let (wb, project) = (self.clone(), self.project_path());
        self.task(async move {
            let stat = stat.await;
            let gone = matches!(stat.as_deref(), Ok([file, ..]) if file.mtime_ms.is_none());
            if gone
                && wb.project_path() == project
                && !wb.guide.guided.get_untracked()
                && wb.open_file.get_untracked().as_ref() == Some(&file)
                && !untracked(|| wb.page_covered())
            {
                wb.select_guide();
            }
        });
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
        assert_eq!(panes.left_width, LEFT_WIDTH);
        assert_eq!(panes.right_part, RIGHT_PART);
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
            left_width: 320.,
            right_part: 0.37,
            console_share: 0.3,
            right_tab: RightTab::Help,
            ..Panes::first(true)
        };
        let full = dragged.full();
        assert!(!full.guided);
        assert!(full.show_left && full.show_right && full.console);
        assert_eq!(full.middle, Vertical::Split);
        // On Files, not on the guided layout's Variables (question 1745).
        assert_eq!(
            (full.left_tab, full.right_tab),
            (LeftTab::Files, RightTab::Help)
        );
        let back = full.guided();
        assert!(!back.show_left);
        for panes in [full, back] {
            assert_eq!(
                (panes.left_width, panes.right_part, panes.console_share),
                (320., 0.37, 0.3)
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
        // The widths start again at the first ones; the rest is kept.
        assert_eq!(
            (panes.left_width, panes.right_part),
            (LEFT_WIDTH, RIGHT_PART)
        );
        assert_eq!(panes.old_shares, None);
        assert_eq!(panes.console_share, 0.42);
        assert!(panes.show_left && !panes.show_right && panes.console);
        // The editor folded by the old size buttons reads as the split.
        assert_eq!(panes.middle, Vertical::Split);
        assert_eq!(panes.console_tab, ConsoleTab::Jobs);
        // Read once: written again, it reads as it is, the widths kept.
        let dragged = Panes {
            left_width: 320.,
            ..panes
        };
        let again = read(serde_json::to_value(dragged).unwrap()).unwrap();
        assert_eq!(again, dragged);
    }

    #[test]
    fn a_project_saved_on_the_kernels_tab_opens_on_files_keeping_the_rest() {
        // Kernels moved to the device menu (Juanjose, 2026-11-29): a record
        // written while it was the left column's tab still reads, on Files,
        // its widths and the rest as they were.
        let mut saved = serde_json::to_value(Panes {
            left_width: 340.,
            right_part: 0.34,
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
            (panes.left_width, panes.right_part, panes.console_share),
            (340., 0.34, 0.4)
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
            left_width: 340.,
            right_part: 0.34,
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
                right_part: 0.33,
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

    /// `panes` as a Sandhill from before 2026-12-31 wrote them: the widths
    /// as shares of the window.
    fn with_shares(panes: Panes, shares: OldShares) -> Value {
        let mut saved = serde_json::to_value(panes).unwrap();
        let record = saved.as_object_mut().unwrap();
        record.remove("leftWidth");
        record.remove("rightPart");
        record.insert("leftShare".into(), serde_json::json!(shares.left));
        record.insert("rightShare".into(), serde_json::json!(shares.right));
        saved
    }

    #[test]
    fn widths_saved_as_shares_wait_for_the_windows_size() {
        let old = Panes {
            version: AI_VERSION,
            left_tab: LeftTab::Git,
            console_share: 0.4,
            ..Panes::default()
        };
        let today = Panes {
            version: PANES_VERSION,
            ..old
        };
        // Never dragged: today's first widths, with nothing to wait for.
        assert_eq!(read(with_shares(old, OldShares::FIRST)).unwrap(), today);
        // One dragged: both are kept until the window's size is known
        // (`Layout::carry_over`), the rest as it was.
        let shares = OldShares {
            left: 0.2,
            right: 0.41,
        };
        let panes = read(with_shares(old, shares)).unwrap();
        assert_eq!(
            panes,
            Panes {
                old_shares: Some(shares),
                ..today
            }
        );
        // They are never written again: an older Sandhill opens a new
        // record at its own first widths.
        let saved = serde_json::to_value(panes).unwrap();
        for gone in ["leftShare", "rightShare", "oldShares"] {
            assert!(saved.get(gone).is_none(), "{gone}");
        }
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
            ..Panes::first(true)
        };
        let shares = OldShares {
            left: 0.22,
            right: 0.27,
        };
        let opened = read(with_shares(design, shares)).unwrap();
        assert_eq!(
            opened,
            Panes {
                version: PANES_VERSION,
                show_right: true,
                right_tab: RightTab::Ai,
                old_shares: Some(shares),
                ..design
            }
        );
        // Once: hidden again by the user, it stays hidden.
        let hidden = Panes {
            show_right: false,
            old_shares: None,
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
        assert_eq!(saved["leftWidth"], serde_json::json!(LEFT_WIDTH));
        assert_eq!(saved["rightPart"], serde_json::json!(RIGHT_PART));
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
            panes.old_shares,
            Some(OldShares {
                left: 0.05,
                right: 0.05
            })
        );
        assert_eq!(panes.console_share, 0.05);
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
                version in 1u32..=5,
                flags in proptest::array::uniform5(any::<bool>()),
                middle in prop::sample::select(vec!["split", "top", "bottom"]),
                left in prop::sample::select(vec!["files", "variables", "git", "packages", "kernels"]),
                right in prop::sample::select(vec!["ai", "plots", "viewer", "help"]),
                console_tab in prop::sample::select(vec!["console", "terminal", "jobs"]),
                shares in proptest::array::uniform3(0.05f32..0.9),
                left_width in 100f32..2000.,
            ) {
                let [guided, hidden_by_user, show_left, show_right, console] = flags;
                let saved = serde_json::json!({
                    "version": version, "guided": guided, "guideHiddenByUser": hidden_by_user,
                    "files": show_left, "agents": show_right, "console": console,
                    "middle": middle, "leftTab": left, "rightTab": right,
                    "consoleTab": console_tab, "leftShare": shares[0],
                    "rightShare": shares[1], "consoleShare": shares[2],
                    "leftWidth": left_width, "rightPart": shares[1],
                });
                let panes = read(saved).expect("every record reads");
                // A guided record the old rule hid opens once, on the AI.
                let reopened = version < AI_VERSION && guided && !show_right;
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
                let first = (LEFT_WIDTH, RIGHT_PART);
                let widths = (panes.left_width, panes.right_part);
                let old = OldShares { left: shares[0], right: shares[1] };
                if version >= PANES_VERSION {
                    // Today's widths as saved, whatever shares are beside them.
                    prop_assert_eq!(widths, (left_width, shares[1]));
                    prop_assert_eq!(panes.old_shares, None);
                } else {
                    // Shares of the window since the design wait for its
                    // size, when one was dragged; from before it the widths
                    // start again.
                    let waits = version >= DESIGN_VERSION && old.any_dragged();
                    prop_assert_eq!(widths, first);
                    prop_assert_eq!(panes.old_shares, waits.then_some(old));
                }
                if version >= DESIGN_VERSION {
                    // Since the design the left tab is kept (Kernels reads
                    // as Files).
                    let left_tab = match left {
                        "variables" => LeftTab::Variables,
                        "git" => LeftTab::Git,
                        "packages" => LeftTab::Packages,
                        _ => LeftTab::Files,
                    };
                    prop_assert_eq!(panes.left_tab, left_tab);
                }
                // The right column stays as saved, but for a guided one
                // the old rule hid, which opens once, on the AI.
                if reopened {
                    prop_assert!(panes.show_right);
                } else {
                    prop_assert_eq!(panes.show_right, show_right);
                }
                // Written again (once no shares wait), it reads as it is.
                let panes = Panes { old_shares: None, ..panes };
                let again = read(serde_json::to_value(panes).unwrap()).unwrap();
                prop_assert_eq!(again, Panes { version: again.version, ..panes });
            }
        }
    }
}
