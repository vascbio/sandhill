//! A guided project opens on the Guide in the editor, with the left column
//! hidden and the Console collapsed to its title row. The full layout opens
//! every pane. Switching never changes widths. Each project's panes are
//! remembered on this Mac, in the settings file today's app shares
//! (`app/src/shell/guided_layout.rs`).

use nsh_core::prelude::*;
use serde::{Deserialize, Serialize};

use crate::layout::{BottomTab, ConsoleTab, Layout, TopTab, Vertical};
use crate::quick::GuideRecord;
use crate::workbench::Workbench;

/// A project's panes as remembered: the layout, what is open and how wide.
/// Maximizing a pane and hiding the middle column stay session-only.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Panes {
    pub guided: bool,
    /// Legacy `guideClosed` could come from Close Tab or the Guide's ×, so
    /// it is not read into this menu-only preference.
    pub guide_hidden_by_user: bool,
    pub files: bool,
    pub agents: bool,
    pub console: bool,
    pub left: Vertical,
    pub middle: Vertical,
    pub top: TopTab,
    pub bottom: BottomTab,
    pub console_tab: ConsoleTab,
    pub left_share: f32,
    pub agents_share: f32,
    pub variables_share: f32,
    pub console_share: f32,
}

/// A project's panes before anything is changed: the window's own.
impl Default for Panes {
    fn default() -> Self {
        Self {
            guided: false,
            guide_hidden_by_user: false,
            files: true,
            agents: true,
            console: true,
            left: Vertical::Split,
            middle: Vertical::Split,
            top: TopTab::Variables,
            bottom: BottomTab::Files,
            console_tab: ConsoleTab::Console,
            left_share: 0.25,
            agents_share: 0.25,
            variables_share: 0.5,
            console_share: 0.35,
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

    /// The guided layout hides the left column with Variables and Plots
    /// ready when shown, and collapses the Console to its title row.
    pub fn guided(self) -> Self {
        Self {
            guided: true,
            files: false,
            console: true,
            left: Vertical::Split,
            middle: Vertical::Top,
            top: TopTab::Variables,
            bottom: BottomTab::Plots,
            console_tab: ConsoleTab::Console,
            ..self
        }
    }

    /// The full layout: every pane open, the tabs as they were.
    pub fn full(self) -> Self {
        Self {
            guided: false,
            files: true,
            agents: true,
            console: true,
            left: Vertical::Split,
            middle: Vertical::Split,
            ..self
        }
    }

    /// The panes as the window has them now (tracked).
    pub fn of(l: &Layout, guide: &super::Guide) -> Self {
        Panes {
            guided: guide.guided.get(),
            guide_hidden_by_user: guide.hidden_by_user.get(),
            files: l.show_files.get(),
            agents: l.show_agents.get(),
            console: l.show_console.get(),
            left: l.left_vertical.get(),
            middle: l.middle_vertical.get(),
            top: l.top_tab.get(),
            bottom: l.bottom_tab.get(),
            console_tab: l.console_tab.get(),
            left_share: l.left_share.get(),
            agents_share: l.agents_share.get(),
            variables_share: l.variables_share.get(),
            console_share: l.console_share.get(),
        }
    }

    /// Puts these panes in the window.
    pub fn apply(self, l: &Layout, guide: &super::Guide) {
        batch(|| {
            guide.guided.set(self.guided);
            guide.hidden_by_user.set(self.guide_hidden_by_user);
            l.show_files.set(self.files);
            l.show_agents.set(self.agents);
            l.show_console.set(self.console);
            l.left_vertical.set(self.left);
            l.middle_vertical.set(self.middle);
            l.top_tab.set(self.top);
            l.bottom_tab.set(self.bottom);
            l.console_tab.set(self.console_tab);
            l.left_share.set(self.left_share);
            l.agents_share.set(self.agents_share);
            l.variables_share.set(self.variables_share);
            l.console_share.set(self.console_share);
            l.maximized.set(None);
        });
    }
}

/// A project's saved panes, if this Mac has them.
fn saved(host: &str, path: &str) -> Option<Panes> {
    serde_json::from_value(crate::settings::project_panes(host, path)).ok()
}

impl Workbench {
    /// Opens the project's saved or default panes, and selects the Guide
    /// when its tab shows. Called when the daemon has opened the folder,
    /// with what the folder's record says.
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
        let follow = guided && saved.is_none();
        if follow {
            panes.agents = false;
        }
        guide.agents_expected.set(Some(panes.agents));
        panes.apply(&self.layout, guide);
        guide.agents_follow_ready.set(follow);
        guide.panes_saved.set(Some(panes));
        if self.guide_tab_visible_untracked() {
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
            if l.dragging.get().is_some() || l.maximized.get().is_some() {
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
        let Some(ready) = self.with_quick_untracked(|q| q.ai_ready) else {
            return;
        };
        let l = self.layout;
        let panes = Panes::of_untracked(&l, &self.guide);
        let mut panes = if guided { panes.guided() } else { panes.full() };
        if guided {
            panes.agents = ready;
        }
        self.guide.agents_expected.set(Some(panes.agents));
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

    #[test]
    fn guided_panes_hide_the_left_column_and_collapse_the_console() {
        let panes = Panes::first(true);
        assert!(panes.guided);
        assert!(!panes.files);
        assert_eq!(
            (panes.top, panes.bottom),
            (TopTab::Variables, BottomTab::Plots)
        );
        assert_eq!(panes.left, Vertical::Split);
        assert_eq!(panes.middle, Vertical::Top);
        assert!(panes.console, "collapsed to its title row, not hidden");
        assert_eq!(panes.left_share, Panes::default().left_share);
        assert_eq!(panes.agents_share, Panes::default().agents_share);
        assert_eq!(Panes::first(false), Panes::default());
    }

    #[test]
    fn switching_layouts_changes_panes_never_widths() {
        let dragged = Panes {
            left_share: 0.41,
            agents_share: 0.2,
            variables_share: 0.62,
            console_share: 0.3,
            ..Panes::first(true)
        };
        let full = dragged.full();
        assert!(!full.guided);
        assert!(full.files);
        assert_eq!(full.middle, Vertical::Split);
        let back = full.guided();
        assert!(!back.files);
        for panes in [full, back] {
            assert_eq!(
                (
                    panes.left_share,
                    panes.agents_share,
                    panes.variables_share,
                    panes.console_share
                ),
                (0.41, 0.2, 0.62, 0.3)
            );
        }
        assert_eq!(back.middle, Vertical::Top);
    }

    #[test]
    fn a_guide_hidden_by_the_user_stays_hidden_in_the_guided_layout() {
        let panes = Panes {
            guide_hidden_by_user: true,
            top: TopTab::Help,
            ..Panes::default()
        }
        .guided();
        assert_eq!(panes.top, TopTab::Variables);
        assert!(panes.guide_hidden_by_user);
    }

    #[test]
    fn older_panes_ignore_an_unverified_guide_close_and_keep_the_other_choices() {
        let read: Panes = serde_json::from_value(serde_json::json!({
            "guided": true,
            "guideClosed": true,
            "top": "guide",
            "leftShare": 0.4
        }))
        .unwrap();
        assert_eq!(
            read,
            Panes {
                guided: true,
                left_share: 0.4,
                ..Panes::default()
            }
        );
        assert_eq!(serde_json::to_value(read).unwrap()["top"], "variables");
        let panes = Panes::first(true);
        let again: Panes = serde_json::from_value(serde_json::to_value(panes).unwrap()).unwrap();
        assert_eq!(again, panes);
        let user_changed = Panes {
            files: true,
            guide_hidden_by_user: true,
            ..panes
        };
        let saved = serde_json::to_value(user_changed).unwrap();
        assert_eq!(saved["guideHiddenByUser"], true);
        assert!(saved.get("guideClosed").is_none());
        let again: Panes = serde_json::from_value(saved).unwrap();
        assert_eq!(again, user_changed);
    }

    #[test]
    fn panes_are_written_as_todays_app_writes_them() {
        let saved = serde_json::to_value(Panes::first(true)).unwrap();
        assert_eq!(saved["middle"], "top");
        assert_eq!(saved["bottom"], "plots");
        assert_eq!(saved["consoleTab"], "console");
        assert_eq!(saved["left"], "split");
        assert_eq!(saved["variablesShare"], 0.5);
    }
}
