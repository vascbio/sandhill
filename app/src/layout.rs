//! Where the panes sit, and how they are resized, collapsed and maximized:
//! a straight port of `app/src/view/layout.rs` and
//! `app/src/shell/pane_sizes.rs`.
//!
//! The left column holds Variables, Kernels, Help and Packages over Files,
//! Git, Plots and the Viewer; the middle has the editor with the Console,
//! Terminal and Jobs under it; the AI pane is the right column. Shares start
//! at a quarter, a half and a quarter (1:2:1), the Console at 0.35 of the
//! height and Variables at half of the left column's.
//!
//! The rules are plain functions of numbers (tested below); [`Layout`] holds
//! one window's choices as signals, read by `window.rs`.

use nsh_core::prelude::*;

use crate::look::{EDGE, GAP, TITLE_BAR};

/// The five pane groups, each of which can fill the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Panel {
    LeftTop,
    LeftBottom,
    Editor,
    Console,
    Agents,
}

impl Panel {
    /// Whether it is the upper pane of its column.
    pub fn top(self) -> bool {
        matches!(self, Self::LeftTop | Self::Editor)
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::LeftTop => "left-top",
            Self::LeftBottom => "left-bottom",
            Self::Editor => "editor",
            Self::Console => "console",
            Self::Agents => "agents",
        }
    }
}

/// How a column's two panes share its height: split, or one filling it
/// while the other shows only its strip. The split's share is kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Vertical {
    #[default]
    Split,
    Top,
    Bottom,
}

impl Vertical {
    pub fn expanded(self, top: bool) -> bool {
        matches!((self, top), (Self::Top, true) | (Self::Bottom, false))
    }

    pub fn collapsed(self, top: bool) -> bool {
        self != Self::Split && !self.expanded(top)
    }

    /// The upper and lower panes' heights in `available` points.
    pub fn heights(self, available: f32, top_share: f32) -> (f32, f32) {
        let available = available.max(0.);
        let header = crate::look::strip().min(available / 2.);
        let top = match self {
            Self::Split => (available * top_share).clamp(header, available - header),
            Self::Top => available - header,
            Self::Bottom => header,
        };
        (top, available - top)
    }
}

/// The gaps that can be dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Split {
    /// Between the left column and the next.
    Files,
    /// Between the middle and the AI pane.
    Agents,
    /// Between Variables and Files.
    Variables,
    /// Between the editor and the Console.
    Console,
}

/// The tabs of the left column's upper pane. They are saved with each
/// project's panes (`guide::layout`) as today's app saves them; an old
/// "guide" tab reads as Variables.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TopTab {
    #[default]
    #[serde(alias = "guide")]
    Variables,
    Kernels,
    Help,
    Packages,
}

/// The tabs of the left column's lower pane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BottomTab {
    #[default]
    Files,
    Git,
    Plots,
    Viewer,
}

/// The tabs of the pane under the editor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConsoleTab {
    #[default]
    Console,
    Terminal,
    Jobs,
}

/// The height the left column's two panes share (and the middle's), less
/// the title bar, the gaps and the room at the window's bottom.
pub fn column_height(height: f32) -> f32 {
    (height - TITLE_BAR - 2. * GAP - EDGE).max(0.)
}

/// The width the three columns share: the window's, less the room at its
/// edges and the gaps between them.
pub fn panel_room(width: f32) -> f32 {
    (width - 2. * EDGE - 2. * GAP).max(0.)
}

/// The three columns' widths (left, middle, right) for a window `width`
/// wide with the columns shown: the left at least 220, the AI pane at
/// least 300 and the middle at least 360. Shares refer to the normal
/// three-column room, even with a column hidden.
pub fn column_widths(
    width: f32,
    left: bool,
    middle: bool,
    agents: bool,
    left_share: f32,
    agents_share: f32,
) -> (f32, f32, f32) {
    let count = left as u8 + middle as u8 + agents as u8;
    let available = (width - 2. * EDGE - GAP * count.saturating_sub(1) as f32).max(0.);
    if count == 0 {
        return (0., 0., 0.);
    }
    if !middle && !agents {
        return (available, 0., 0.);
    }
    if !middle {
        let l = if left {
            (panel_room(width) * left_share)
                .max(220.)
                .min((available - 300.).max(0.))
        } else {
            0.
        };
        return (l, 0., available - l);
    }
    let normal = (width - 2. * EDGE - GAP * (left as u8 + agents as u8) as f32).max(0.);
    let side_room = (normal - 360.).max(0.);
    let ai_min = if agents { 300_f32.min(side_room) } else { 0. };
    let l = if left {
        (panel_room(width) * left_share)
            .max(220.)
            .min((side_room - ai_min).max(0.))
    } else {
        0.
    };
    let a = if agents {
        (panel_room(width) * agents_share)
            .max(300.)
            .min((side_room - l).max(0.))
    } else {
        0.
    };
    (l, (available - l - a).max(0.), a)
}

/// One window's pane choices. Copy: every field is a signal handle.
#[derive(Clone, Copy)]
pub struct Layout {
    pub show_files: Signal<bool>,
    pub show_middle: Signal<bool>,
    pub show_agents: Signal<bool>,
    pub show_console: Signal<bool>,
    pub left_vertical: Signal<Vertical>,
    pub middle_vertical: Signal<Vertical>,
    pub maximized: Signal<Option<Panel>>,
    pub left_share: Signal<f32>,
    pub agents_share: Signal<f32>,
    pub variables_share: Signal<f32>,
    pub console_share: Signal<f32>,
    pub top_tab: Signal<TopTab>,
    pub bottom_tab: Signal<BottomTab>,
    pub console_tab: Signal<ConsoleTab>,
    /// The window's size in points, kept by `window.rs`.
    pub window: Signal<(f32, f32)>,
    /// The gap being dragged, and what it started from.
    pub dragging: Signal<Option<Split>>,
    drag_from: Signal<f32>,
}

impl Default for Layout {
    fn default() -> Self {
        Self::new()
    }
}

impl Layout {
    pub fn new() -> Self {
        Layout {
            show_files: signal(true),
            show_middle: signal(true),
            show_agents: signal(true),
            show_console: signal(true),
            left_vertical: signal(Vertical::Split),
            middle_vertical: signal(Vertical::Split),
            maximized: signal(None),
            left_share: signal(0.25),
            agents_share: signal(0.25),
            variables_share: signal(0.5),
            console_share: signal(0.35),
            top_tab: signal(TopTab::default()),
            bottom_tab: signal(BottomTab::default()),
            console_tab: signal(ConsoleTab::default()),
            window: signal((1200., 800.)),
            dragging: signal(None),
            drag_from: signal(0.),
        }
    }

    fn vertical(&self, panel: Panel) -> Signal<Vertical> {
        match panel {
            Panel::LeftTop | Panel::LeftBottom => self.left_vertical,
            Panel::Editor | Panel::Console | Panel::Agents => self.middle_vertical,
        }
    }

    /// Whether `panel` shows only its strip (tracked).
    pub fn collapsed(&self, panel: Panel) -> bool {
        if panel == Panel::Agents || self.maximized.get() == Some(panel) {
            return false;
        }
        if panel == Panel::Editor && !self.show_console.get() {
            return false;
        }
        self.vertical(panel).get().collapsed(panel.top())
    }

    /// Whether `panel` fills its column (tracked).
    pub fn expanded(&self, panel: Panel) -> bool {
        panel != Panel::Agents && self.vertical(panel).get().expanded(panel.top())
    }

    /// The strip's collapse and fill buttons: each click either does what
    /// its icon shows or, pressed again, goes back to the split.
    pub fn toggle(&self, panel: Panel, fill: bool) {
        if panel == Panel::Agents {
            return;
        }
        if matches!(panel, Panel::Editor | Panel::Console) {
            self.show_console.set(true);
        }
        let vertical = self.vertical(panel);
        let now = vertical.get_untracked();
        let top = panel.top();
        let restore = if fill {
            now.expanded(top)
        } else {
            now.collapsed(top)
        };
        vertical.set(if restore {
            Vertical::Split
        } else if top == fill {
            Vertical::Top
        } else {
            Vertical::Bottom
        });
    }

    /// A tab picked in a collapsed pane opens its column's split again.
    pub fn reveal(&self, panel: Panel) {
        let vertical = self.vertical(panel);
        if vertical.get_untracked().collapsed(panel.top()) {
            vertical.set(Vertical::Split);
        }
    }

    /// Whether `panel` is on screen (tracked).
    pub fn visible(&self, panel: Panel) -> bool {
        if let Some(max) = self.maximized.get() {
            return max == panel;
        }
        match panel {
            Panel::LeftTop | Panel::LeftBottom => self.show_files.get(),
            Panel::Editor => self.show_middle.get(),
            Panel::Console => self.show_middle.get() && self.show_console.get(),
            Panel::Agents => self.show_agents.get(),
        }
    }

    /// A pane fills the window, or goes back.
    pub fn maximize(&self, panel: Panel) {
        let now = self.maximized.get_untracked();
        self.maximized.set((now != Some(panel)).then_some(panel));
        self.dragging.set(None);
    }

    /// The title bar's column buttons: a column is hidden only while another
    /// stays, and shown again whenever.
    /// Shows the middle column again, as opening or running a document
    /// does (today's `reveal_middle`); a maximized pane other than the
    /// editor gives way to it.
    pub fn reveal_middle(&self) {
        self.show_middle.set(true);
        if self
            .maximized
            .get_untracked()
            .is_some_and(|panel| panel != Panel::Editor)
        {
            self.maximized.set(None);
        }
    }

    pub fn toggle_column(&self, panel: Panel) {
        let window_width = self.window.get_untracked().0;
        let (files, middle, agents) = (
            self.show_files.get_untracked(),
            self.show_middle.get_untracked(),
            self.show_agents.get_untracked(),
        );
        let (shown, can_hide) = match panel {
            Panel::LeftTop | Panel::LeftBottom => (self.show_files, middle || agents),
            Panel::Editor => (self.show_middle, files || agents),
            Panel::Agents => (self.show_agents, files || middle),
            Panel::Console => return,
        };
        if shown.get_untracked() && !can_hide {
            return;
        }
        // The left keeps its width when the middle hands its room to the
        // AI pane.
        if panel == Panel::Editor && middle && files {
            let (l, _, _) = self.widths(window_width);
            self.left_share.set(l / panel_room(window_width).max(1.));
        }
        shown.update(|s| *s = !*s);
        self.maximized.set(None);
        self.dragging.set(None);
    }

    /// The columns' widths for the window's width (tracked).
    pub fn widths(&self, width: f32) -> (f32, f32, f32) {
        column_widths(
            width,
            self.show_files.get(),
            self.show_middle.get(),
            self.show_agents.get(),
            self.left_share.get(),
            self.agents_share.get(),
        )
    }

    /// Variables' height in a window `height` high (tracked).
    pub fn variables_height(&self, height: f32) -> f32 {
        self.left_vertical
            .get()
            .heights(column_height(height), self.variables_share.get())
            .0
    }

    /// The Console's height in a window `height` high (tracked).
    pub fn console_height(&self, height: f32) -> f32 {
        self.middle_vertical
            .get()
            .heights(column_height(height), 1. - self.console_share.get())
            .1
    }

    /// A drag of `split` starts: what it moves from.
    pub fn drag_start(&self, split: Split) {
        let (width, height) = self.window.get_untracked();
        let from = match split {
            Split::Files => self.widths(width).0,
            Split::Agents => self.widths(width).2,
            Split::Variables => self.variables_height(height),
            Split::Console => self.console_height(height),
        };
        self.drag_from.set(from);
        self.dragging.set(Some(split));
    }

    /// The drag of `split` has moved `by` points (right and down positive)
    /// since it started: the panes beside it
    /// resize to the pointer, within today's limits.
    pub fn drag_move(&self, split: Split, by: f32) {
        let (width, height) = self.window.get_untracked();
        let from = self.drag_from.get_untracked();
        let shown = (
            self.show_files.get_untracked(),
            self.show_middle.get_untracked(),
            self.show_agents.get_untracked(),
        );
        let (files_w, _, agents_w) = untracked(|| self.widths(width));
        match split {
            Split::Files => {
                let share = files_share(from + by, width, shown, agents_w);
                self.left_share.set(share);
            }
            Split::Agents => {
                let share = agents_share(from - by, width, shown, files_w);
                self.agents_share.set(share);
            }
            Split::Variables => {
                self.left_vertical.set(Vertical::Split);
                let h = (from + by).clamp(90., (height - TITLE_BAR - GAP - 120.).max(90.));
                self.variables_share.set(h / column_height(height).max(1.));
            }
            Split::Console => {
                self.middle_vertical.set(Vertical::Split);
                let h = (from - by).clamp(80., (height - TITLE_BAR - 160.).max(80.));
                self.console_share.set(h / column_height(height).max(1.));
            }
        }
    }

    pub fn drag_end(&self) {
        self.dragging.set(None);
    }
}

/// The left column's share for a wanted width, as today's drag clamps it.
fn files_share(want: f32, width: f32, shown: (bool, bool, bool), agents_w: f32) -> f32 {
    let (files, middle, agents) = shown;
    let visible = files as u8 + middle as u8 + agents as u8;
    let available = (width - 2. * EDGE - GAP * visible.saturating_sub(1) as f32).max(0.);
    let other = match (middle, agents) {
        (true, true) => agents_w,
        (false, true) => 300.,
        _ => 0.,
    };
    let middle_min = if middle { 360. } else { 0. };
    let most = (available - other - middle_min).max(0.);
    want.clamp(220_f32.min(most), most) / panel_room(width).max(1.)
}

/// The AI pane's share for a wanted width, as today's drag clamps it.
fn agents_share(want: f32, width: f32, shown: (bool, bool, bool), files_w: f32) -> f32 {
    let (files, middle, agents) = shown;
    let visible = files as u8 + middle as u8 + agents as u8;
    let available = (width - 2. * EDGE - GAP * visible.saturating_sub(1) as f32).max(0.);
    let left = if files { files_w } else { 0. };
    let middle_min = if middle { 360. } else { 0. };
    let most = (available - left - middle_min).max(0.);
    want.clamp(300_f32.min(most), most) / panel_room(width).max(1.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_columns_share_all_available_room() {
        for width in [1000., 1440., 1920.] {
            for mask in 1u8..8 {
                let (left, middle, agents) = (mask & 1 != 0, mask & 2 != 0, mask & 4 != 0);
                let (l, m, a) = column_widths(width, left, middle, agents, 0.25, 0.25);
                let gaps = (mask.count_ones() - 1) as f32 * GAP;
                assert!((l + m + a + gaps + 2. * EDGE - width).abs() < 0.01);
                assert_eq!(l > 0., left);
                assert_eq!(m > 0., middle);
                assert_eq!(a > 0., agents);
                if middle {
                    assert!(m >= 360.);
                }
            }
            let normal = column_widths(width, true, true, true, 0.25, 0.25);
            let hidden = column_widths(width, true, false, true, 0.25, 0.25);
            assert_eq!(normal.0, hidden.0);
            assert!(hidden.2 > normal.2);
        }
    }

    #[test]
    fn side_only_split_can_use_the_former_middle_width() {
        let (left, middle, agents) = column_widths(1440., true, false, true, 0.7, 0.25);
        assert!(left > 900.);
        assert_eq!(middle, 0.);
        assert!(agents >= 300.);
        let (_, middle, _) = column_widths(1000., true, true, true, 0.9, 0.9);
        assert!(middle >= 360.);
        assert_eq!(
            column_widths(0., true, true, true, 0.25, 0.25),
            (0., 0., 0.)
        );
    }

    #[test]
    fn a_collapsed_pane_keeps_its_strip_and_the_other_fills_the_column() {
        let strip = crate::look::strip();
        assert_eq!(Vertical::Top.heights(600., 0.5), (600. - strip, strip));
        assert_eq!(Vertical::Bottom.heights(600., 0.5), (strip, 600. - strip));
        assert_eq!(Vertical::Split.heights(600., 0.65), (390., 210.));
        assert!(Vertical::Top.collapsed(false) && Vertical::Top.expanded(true));
        assert!(!Vertical::Split.collapsed(true));
    }

    #[test]
    fn drags_stay_within_todays_limits() {
        let shown = (true, true, true);
        let room = panel_room(1400.);
        // Too narrow: 220 at least.
        assert_eq!(files_share(50., 1400., shown, 300.), 220. / room);
        // Too wide: the middle keeps 360 and the AI pane its width.
        let most = 1400. - 2. * EDGE - 2. * GAP - 300. - 360.;
        assert_eq!(files_share(5000., 1400., shown, 300.), most / room);
        assert_eq!(agents_share(10., 1400., shown, 300.), 300. / room);
    }
}
