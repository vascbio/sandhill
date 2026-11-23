//! A guided project opens on the Guide in the editor, with the left column
//! hidden and the Console collapsed to its title row. The full layout opens
//! every pane. Switching never changes widths. Each project's panes are
//! remembered on this Mac.

use gpui_kit::*;
use serde::{Deserialize, Serialize};

use crate::quick::{GuideRecord, Quick};
use crate::shell::pane_sizes::Vertical;
use crate::workbench::{BottomTab, ConsoleTab, EditorTab, TopTab, Workbench};

/// A project's panes as remembered: the layout, what is open and how wide.
/// Maximizing a pane and hiding the middle column stay session-only.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Panes {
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

/// A project's panes before anything is changed: the Workbench's own.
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
    pub(crate) fn first(guided: bool) -> Self {
        if guided {
            Self::default().guided()
        } else {
            Self::default()
        }
    }

    /// The guided layout hides the left column with Variables and Plots
    /// ready when shown, and collapses the Console to its title row.
    pub(crate) fn guided(self) -> Self {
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
    pub(crate) fn full(self) -> Self {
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
}

impl Workbench {
    /// The panes as they are now.
    pub(crate) fn panes(&self) -> Panes {
        Panes {
            guided: self.guided,
            guide_hidden_by_user: self.guide_hidden_by_user,
            files: self.show_files,
            agents: self.show_agents,
            console: self.show_console,
            left: self.left_vertical,
            middle: self.middle_vertical,
            top: self.top_tab,
            bottom: self.bottom_tab,
            console_tab: self.console_tab,
            left_share: self.left_share,
            agents_share: self.agents_share,
            variables_share: self.variables_share,
            console_share: self.console_share,
        }
    }

    fn set_panes(&mut self, panes: Panes) {
        self.guided = panes.guided;
        self.guide_hidden_by_user = panes.guide_hidden_by_user;
        self.show_files = panes.files;
        self.show_agents = panes.agents;
        self.show_console = panes.console;
        self.left_vertical = panes.left;
        self.middle_vertical = panes.middle;
        self.top_tab = panes.top;
        self.bottom_tab = panes.bottom;
        self.console_tab = panes.console_tab;
        self.left_share = panes.left_share;
        self.agents_share = panes.agents_share;
        self.variables_share = panes.variables_share;
        self.console_share = panes.console_share;
        self.maximized_panel = None;
    }

    /// Opens the project's saved or default panes. Recheck the Guide when
    /// the daemon opens the folder: a record can be found after the tab
    /// already had its initial layout.
    pub(crate) fn open_panes(&mut self, host: &str, path: &str, record: Option<GuideRecord>) {
        let had_guide = self.quick.is_some();
        if let Some(record) = record {
            self.quick.get_or_insert_with(Quick::default).record = record;
        } else {
            self.quick = None;
            self.guide_selected = false;
        }
        let guided = record.is_some();
        if self.panes_saved.is_some() && had_guide == guided {
            return;
        }
        let saved = crate::prefs::project_panes(host, path);
        let mut panes = saved.unwrap_or_else(|| Panes::first(guided));
        self.agents_follow_ready = guided && saved.is_none();
        if self.agents_follow_ready {
            panes.agents = false;
        }
        self.set_panes(panes);
        self.panes_saved = Some(panes);
        if self.guide_tab_visible() {
            self.select_editor_tab(EditorTab::Guide);
        }
    }

    /// Remembers the panes for this project when they changed: not while a
    /// gap is dragged, in Focus Editor (which is temporary), or for an
    /// explored table not kept, whose folder goes when it closes.
    pub(crate) fn remember_panes(&mut self) {
        if self.panes_saved.is_none()
            || self.dragging.is_some()
            || self.focus_mode.active()
            || self.quick_unkept()
        {
            return;
        }
        let Some(path) = self.project.clone() else {
            return;
        };
        let panes = self.panes();
        if self.panes_saved == Some(panes) {
            return;
        }
        crate::prefs::save_project_panes(&self.host(), &path, &panes);
        self.panes_saved = Some(panes);
    }

    /// The Guide tab shows: a guided project whose Guide isn't closed.
    pub(crate) fn guide_tab_visible(&self) -> bool {
        self.quick.is_some() && !self.guide_hidden_by_user
    }

    /// The Guide fills the editor if selected or if no other body is active.
    pub(crate) fn guide_active(&self) -> bool {
        self.guide_tab_visible()
            && (self.guide_selected
                || (!self.explorer_shown
                    && !self.diff_shown
                    && !self.history_shown
                    && !self.objects.is_shown()
                    && self.active_document_path().is_none()))
    }

    /// View → Guided Layout and Full Layout: which panes are open changes,
    /// never the widths. Only guided projects have the guided layout.
    pub(crate) fn use_guided_layout(&mut self, guided: bool, cx: &mut Context<Self>) {
        let Some(ready) = self.quick.as_ref().map(|q| q.ai_ready) else {
            return;
        };
        let panes = self.panes();
        let mut panes = if guided { panes.guided() } else { panes.full() };
        if guided {
            panes.agents = ready;
        }
        self.set_panes(panes);
        if guided {
            self.show_middle = true;
        }
        cx.notify();
    }

    /// Close Guide and Show Guide in the ☰ menu: the tab goes or comes back;
    /// nothing in the folder changes.
    pub(crate) fn toggle_guide_from_menu(&mut self, cx: &mut Context<Self>) {
        if self.quick.is_none() {
            return;
        }
        let was_active = self.guide_active();
        self.guide_hidden_by_user = !self.guide_hidden_by_user;
        if !self.guide_hidden_by_user {
            self.select_editor_tab(EditorTab::Guide);
        } else {
            self.guide_selected = false;
            if was_active && self.active_document_path().is_none() {
                if let Some(next) = self.tabs.first().cloned() {
                    self.show_file_tab(&next, cx);
                } else if self.explorer.is_some() {
                    self.select_editor_tab(EditorTab::Explorer);
                } else if self.diff.is_some() {
                    self.select_editor_tab(EditorTab::Diff);
                } else if self.history.is_some() {
                    self.select_editor_tab(EditorTab::History);
                } else if let Some(id) = self.objects.first_tab() {
                    self.select_editor_tab(EditorTab::Object(id));
                }
            }
        }
        self.remember_panes();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: gpui's own `test` macro would replace `#[test]`.
    use super::{BottomTab, Panes, TopTab, Vertical};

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
}
