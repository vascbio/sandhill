//! Where the panes sit, and how they are resized and hidden (Juanjose's
//! design, 2026-11-28, `docs/design/xcode-layout-plan.md`): three flat
//! columns edge to edge, split by thin lines, nothing floating.
//!
//! The left column shows one of Files, Variables, Git, Kernels and Packages,
//! picked by its icon tabs; the middle has the editor with the Console,
//! Terminal and Jobs under it; the right column shows one of the AI, Plots,
//! the Viewer and Help. The columns share the window's width 2 : 5 : 3, and
//! the Console starts at 0.35 of the middle's height.
//!
//! The rules are plain functions of numbers (tested below); [`Layout`] holds
//! one window's choices as signals, read by `window.rs`.

use nsh_core::prelude::*;

use crate::look::{TITLE_BAR, TITLE_GAP};

/// The window's columns and the middle's two panes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Panel {
    Left,
    Editor,
    Console,
    Right,
}

impl Panel {
    /// Whether it is the upper pane of the middle column.
    pub fn top(self) -> bool {
        self == Self::Editor
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Editor => "editor",
            Self::Console => "console",
            Self::Right => "right",
        }
    }
}

/// How the middle's editor and Console share its height: split, or one
/// filling it while the other shows only its bar. The split's share is
/// kept.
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

/// The lines between panes that can be dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Split {
    /// The left column's edge.
    Left,
    /// The right column's edge.
    Right,
    /// The line over the Console.
    Console,
}

/// The left column's icon tabs, in their order. Saved with each project's
/// panes (`guide::layout`).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum LeftTab {
    #[default]
    Files,
    Variables,
    Git,
    Kernels,
    Packages,
}

/// The right column's icon tabs, in their order; the AI comes first.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum RightTab {
    #[default]
    Ai,
    Plots,
    Viewer,
    Help,
}

/// A tab of either side column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SideTab {
    Left(LeftTab),
    Right(RightTab),
}

impl From<LeftTab> for SideTab {
    fn from(tab: LeftTab) -> Self {
        Self::Left(tab)
    }
}

impl From<RightTab> for SideTab {
    fn from(tab: RightTab) -> Self {
        Self::Right(tab)
    }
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

/// The left column's share of the window's width (2 of 10).
pub const LEFT_SHARE: f32 = 0.2;
/// The right column's share (3 of 10); the middle has the rest (5).
pub const RIGHT_SHARE: f32 = 0.3;
/// The Console's share of the middle column's height.
pub const CONSOLE_SHARE: f32 = 0.35;
/// The narrowest the left column is dragged: its five icon tabs.
pub const LEFT_MIN: f32 = 180.0;
/// The narrowest the right column is dragged.
pub const RIGHT_MIN: f32 = 240.0;
/// The narrowest the middle column is dragged.
pub const MIDDLE_MIN: f32 = 360.0;

/// The height the middle's editor and Console share, less the title bar,
/// the room under it and the line over the panes.
pub fn column_height(height: f32) -> f32 {
    (height - TITLE_BAR - TITLE_GAP - 1.).max(0.)
}

/// The three columns' widths (left, middle, right) for a window `width`
/// wide with the columns shown, edge to edge: each side column its share of
/// the width, rounded to a point (the lines between them are drawn inside
/// the side columns), the middle the rest. Shares refer to the whole width,
/// so a hidden column's room goes to the middle. Each side is at least its
/// narrowest; in a window too narrow for that, the sides give way together
/// and the middle keeps its narrowest.
pub fn column_widths(
    width: f32,
    left: bool,
    middle: bool,
    right: bool,
    left_share: f32,
    right_share: f32,
) -> (f32, f32, f32) {
    let width = width.max(0.);
    let side = |share: f32, least: f32| (width * share).round().max(least);
    match (left, middle, right) {
        (false, false, false) => (0., 0., 0.),
        (true, false, false) => (width, 0., 0.),
        (false, true, false) => (0., width, 0.),
        (false, false, true) => (0., 0., width),
        // The middle's room goes to the right column; the left keeps its
        // width.
        (true, false, true) => {
            let l = side(left_share, LEFT_MIN).min((width - RIGHT_MIN).max(0.));
            (l, 0., width - l)
        }
        _ => {
            let mut l = if left { side(left_share, LEFT_MIN) } else { 0. };
            let mut r = if right {
                side(right_share, RIGHT_MIN)
            } else {
                0.
            };
            let room = (width - MIDDLE_MIN).max(0.);
            if l + r > room {
                let scale = room / (l + r);
                l = (l * scale).floor();
                r = (r * scale).floor();
            }
            (l, width - l - r, r)
        }
    }
}

/// A new main window's size on a screen `screen` big: two thirds of its
/// width and height, to the nearest point (Juanjose, 2026-11-28, question
/// 326), within the part of the screen windows use (`visible`).
pub fn opening_size(screen: (f32, f32), visible: (f32, f32)) -> (f32, f32) {
    let third = |whole: f32, room: f32| (whole * 2. / 3.).round().min(room.max(0.));
    (third(screen.0, visible.0), third(screen.1, visible.1))
}

/// One window's pane choices. Copy: every field is a signal handle.
#[derive(Clone, Copy)]
pub struct Layout {
    pub show_left: Signal<bool>,
    pub show_middle: Signal<bool>,
    pub show_right: Signal<bool>,
    pub show_console: Signal<bool>,
    pub middle_vertical: Signal<Vertical>,
    pub maximized: Signal<Option<Panel>>,
    pub left_share: Signal<f32>,
    pub right_share: Signal<f32>,
    pub console_share: Signal<f32>,
    pub left_tab: Signal<LeftTab>,
    pub right_tab: Signal<RightTab>,
    pub console_tab: Signal<ConsoleTab>,
    /// The window's size in points, kept by `window.rs`.
    pub window: Signal<(f32, f32)>,
    /// The line being dragged, and what it started from.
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
            show_left: signal(true),
            show_middle: signal(true),
            show_right: signal(true),
            show_console: signal(true),
            middle_vertical: signal(Vertical::Split),
            maximized: signal(None),
            left_share: signal(LEFT_SHARE),
            right_share: signal(RIGHT_SHARE),
            console_share: signal(CONSOLE_SHARE),
            left_tab: signal(LeftTab::default()),
            right_tab: signal(RightTab::default()),
            console_tab: signal(ConsoleTab::default()),
            window: signal((1200., 800.)),
            dragging: signal(None),
            drag_from: signal(0.),
        }
    }

    /// Whether `panel` shows only its bar (tracked): the editor or the
    /// Console, while the other fills the middle.
    pub fn collapsed(&self, panel: Panel) -> bool {
        if !matches!(panel, Panel::Editor | Panel::Console) || self.maximized.get() == Some(panel) {
            return false;
        }
        if panel == Panel::Editor && !self.show_console.get() {
            return false;
        }
        self.middle_vertical.get().collapsed(panel.top())
    }

    /// Whether `panel` fills the middle (tracked).
    pub fn expanded(&self, panel: Panel) -> bool {
        matches!(panel, Panel::Editor | Panel::Console)
            && self.middle_vertical.get().expanded(panel.top())
    }

    /// The editor's and the Console's collapse and fill buttons: each click
    /// either does what its icon shows or, pressed again, goes back to the
    /// split.
    pub fn toggle(&self, panel: Panel, fill: bool) {
        if !matches!(panel, Panel::Editor | Panel::Console) {
            return;
        }
        self.show_console.set(true);
        let now = self.middle_vertical.get_untracked();
        let top = panel.top();
        let restore = if fill {
            now.expanded(top)
        } else {
            now.collapsed(top)
        };
        self.middle_vertical.set(if restore {
            Vertical::Split
        } else if top == fill {
            Vertical::Top
        } else {
            Vertical::Bottom
        });
    }

    /// A collapsed editor or Console opens the middle's split again (a tab
    /// picked in it, a run).
    pub fn reveal(&self, panel: Panel) {
        if !matches!(panel, Panel::Editor | Panel::Console) {
            return;
        }
        if self.middle_vertical.get_untracked().collapsed(panel.top()) {
            self.middle_vertical.set(Vertical::Split);
        }
    }

    /// Whether `panel` is on screen (tracked).
    pub fn visible(&self, panel: Panel) -> bool {
        if let Some(max) = self.maximized.get() {
            return max == panel;
        }
        match panel {
            Panel::Left => self.show_left.get(),
            Panel::Editor => self.show_middle.get(),
            Panel::Console => self.show_middle.get() && self.show_console.get(),
            Panel::Right => self.show_right.get(),
        }
    }

    /// A pane fills the window, or goes back.
    pub fn maximize(&self, panel: Panel) {
        let now = self.maximized.get_untracked();
        self.maximized.set((now != Some(panel)).then_some(panel));
        self.dragging.set(None);
    }

    /// Shows the middle column again, as opening or running a document
    /// does; a maximized pane other than the editor gives way to it.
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

    /// The title bar's column buttons: a column is hidden only while another
    /// stays, and shown again whenever.
    pub fn toggle_column(&self, panel: Panel) {
        let window_width = self.window.get_untracked().0;
        let (left, middle, right) = (
            self.show_left.get_untracked(),
            self.show_middle.get_untracked(),
            self.show_right.get_untracked(),
        );
        let (shown, can_hide) = match panel {
            Panel::Left => (self.show_left, middle || right),
            Panel::Editor => (self.show_middle, left || right),
            Panel::Right => (self.show_right, left || middle),
            Panel::Console => return,
        };
        if shown.get_untracked() && !can_hide {
            return;
        }
        // The left keeps its width when the middle hands its room to the
        // right column.
        if panel == Panel::Editor && middle && left {
            let (l, _, _) = untracked(|| self.widths(window_width));
            self.left_share.set(l / window_width.max(1.));
        }
        shown.update(|s| *s = !*s);
        self.maximized.set(None);
        self.dragging.set(None);
    }

    /// Picks a side column's tab, as a click on it does; a hidden column
    /// stays hidden.
    pub fn pick(&self, tab: impl Into<SideTab>) {
        match tab.into() {
            SideTab::Left(tab) => self.left_tab.set(tab),
            SideTab::Right(tab) => self.right_tab.set(tab),
        }
    }

    /// Picks a side column's tab and shows its column, out of a maximized
    /// pane (the Guide's Show Plots and its pages).
    pub fn open(&self, tab: impl Into<SideTab>) {
        let tab = tab.into();
        batch(|| {
            self.pick(tab);
            match tab {
                SideTab::Left(_) => self.show_left.set(true),
                SideTab::Right(_) => self.show_right.set(true),
            }
            self.maximized.set(None);
        });
    }

    /// Whether a side column's tab is on screen: picked, in a column shown
    /// (tracked).
    pub fn showing(&self, tab: impl Into<SideTab>) -> bool {
        match tab.into() {
            SideTab::Left(tab) => self.left_tab.get() == tab && self.visible(Panel::Left),
            SideTab::Right(tab) => self.right_tab.get() == tab && self.visible(Panel::Right),
        }
    }

    /// The columns' widths for the window's width (tracked).
    pub fn widths(&self, width: f32) -> (f32, f32, f32) {
        column_widths(
            width,
            self.show_left.get(),
            self.show_middle.get(),
            self.show_right.get(),
            self.left_share.get(),
            self.right_share.get(),
        )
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
        let from = untracked(|| match split {
            Split::Left => self.widths(width).0,
            Split::Right => self.widths(width).2,
            Split::Console => self.console_height(height),
        });
        self.drag_from.set(from);
        self.dragging.set(Some(split));
    }

    /// The drag of `split` has moved `by` points (right and down positive)
    /// since it started: the panes beside it resize to the pointer, each
    /// column no narrower than its narrowest.
    pub fn drag_move(&self, split: Split, by: f32) {
        let (width, height) = self.window.get_untracked();
        let from = self.drag_from.get_untracked();
        let shown = (
            self.show_left.get_untracked(),
            self.show_middle.get_untracked(),
            self.show_right.get_untracked(),
        );
        let (left_w, _, right_w) = untracked(|| self.widths(width));
        match split {
            Split::Left => self
                .left_share
                .set(left_share_for(from + by, width, shown, right_w)),
            Split::Right => self
                .right_share
                .set(right_share_for(from - by, width, shown, left_w)),
            Split::Console => {
                self.middle_vertical.set(Vertical::Split);
                let most = (height - TITLE_BAR - TITLE_GAP - 160.).max(80.);
                let h = (from - by).clamp(80., most);
                self.console_share.set(h / column_height(height).max(1.));
            }
        }
    }

    pub fn drag_end(&self) {
        self.dragging.set(None);
    }
}

/// The left column's share for a wanted width: at least its narrowest, and
/// leaving the middle its narrowest and the right column its width.
fn left_share_for(want: f32, width: f32, shown: (bool, bool, bool), right_w: f32) -> f32 {
    let (_, middle, right) = shown;
    let other = match (middle, right) {
        (true, true) => right_w,
        (false, true) => RIGHT_MIN,
        _ => 0.,
    };
    let middle_min = if middle { MIDDLE_MIN } else { 0. };
    let most = (width - other - middle_min).max(0.);
    want.round().clamp(LEFT_MIN.min(most), most) / width.max(1.)
}

/// The right column's share for a wanted width: at least its narrowest,
/// and leaving the middle its narrowest and the left column its width.
fn right_share_for(want: f32, width: f32, shown: (bool, bool, bool), left_w: f32) -> f32 {
    let (left, middle, _) = shown;
    let other = if left { left_w } else { 0. };
    let middle_min = if middle { MIDDLE_MIN } else { 0. };
    let most = (width - other - middle_min).max(0.);
    want.round().clamp(RIGHT_MIN.min(most), most) / width.max(1.)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A screen's size, the new window's, and its columns.
    type Screen = ((f32, f32), (f32, f32), (f32, f32, f32));

    /// The plan's table: two thirds of four common screens, in columns
    /// 2 : 5 : 3 (`docs/design/xcode-layout-plan.md`).
    const SCREENS: [Screen; 4] = [
        ((1470., 956.), (980., 637.), (196., 490., 294.)),
        ((1512., 982.), (1008., 655.), (202., 504., 302.)),
        ((1728., 1117.), (1152., 745.), (230., 576., 346.)),
        ((2560., 1440.), (1707., 960.), (341., 854., 512.)),
    ];

    #[test]
    fn a_new_window_opens_at_two_thirds_of_the_screen_in_columns_2_5_3() {
        for (screen, window, columns) in SCREENS {
            // The menu bar and the Dock leave less room than the screen.
            let visible = (screen.0, screen.1 - 37.);
            assert_eq!(opening_size(screen, visible), window, "{screen:?}");
            let widths = column_widths(window.0, true, true, true, LEFT_SHARE, RIGHT_SHARE);
            assert_eq!(widths, columns, "{window:?}");
        }
        // Never larger than the room windows have.
        assert_eq!(opening_size((1512., 982.), (900., 600.)), (900., 600.));
    }

    #[test]
    fn visible_columns_share_the_whole_width() {
        for width in [720., 1008., 1440., 1920.] {
            for mask in 1u8..8 {
                let (left, middle, right) = (mask & 1 != 0, mask & 2 != 0, mask & 4 != 0);
                let (l, m, r) = column_widths(width, left, middle, right, LEFT_SHARE, RIGHT_SHARE);
                assert!((l + m + r - width).abs() < 0.01, "{width} {mask}");
                assert_eq!(l > 0., left);
                assert_eq!(m > 0., middle);
                assert_eq!(r > 0., right);
                if middle {
                    assert!(m >= MIDDLE_MIN, "{width} {mask}: {m}");
                }
            }
        }
    }

    #[test]
    fn a_hidden_columns_room_goes_to_the_editor() {
        // The guided layout's left column hidden: the editor takes its room
        // (706 points in the drawings).
        assert_eq!(
            column_widths(1008., false, true, true, LEFT_SHARE, RIGHT_SHARE),
            (0., 706., 302.)
        );
        assert_eq!(
            column_widths(1008., true, true, false, LEFT_SHARE, RIGHT_SHARE),
            (202., 806., 0.)
        );
        // With the middle hidden, the left keeps its width.
        assert_eq!(
            column_widths(1008., true, false, true, LEFT_SHARE, RIGHT_SHARE),
            (202., 0., 806.)
        );
    }

    #[test]
    fn a_narrow_window_keeps_each_side_at_its_narrowest_and_the_middle_too() {
        let (l, m, r) = column_widths(1000., true, true, true, 0.05, 0.05);
        assert_eq!((l, r), (LEFT_MIN, RIGHT_MIN));
        assert_eq!(m, 1000. - LEFT_MIN - RIGHT_MIN);
        let (l, m, r) = column_widths(720., true, true, true, LEFT_SHARE, RIGHT_SHARE);
        assert!(m >= MIDDLE_MIN, "{m}");
        assert!(l > 0. && r > 0., "the sides give way, never hide: {l} {r}");
        assert_eq!(
            column_widths(0., true, true, true, LEFT_SHARE, RIGHT_SHARE),
            (0., 0., 0.)
        );
    }

    #[test]
    fn a_collapsed_pane_keeps_its_bar_and_the_other_fills_the_middle() {
        let strip = crate::look::strip();
        assert_eq!(Vertical::Top.heights(600., 0.5), (600. - strip, strip));
        assert_eq!(Vertical::Bottom.heights(600., 0.5), (strip, 600. - strip));
        assert_eq!(Vertical::Split.heights(600., 0.65), (390., 210.));
        assert!(Vertical::Top.collapsed(false) && Vertical::Top.expanded(true));
        assert!(!Vertical::Split.collapsed(true));
    }

    #[test]
    fn drags_stop_at_each_columns_narrowest() {
        let shown = (true, true, true);
        // Too narrow: the left at its five icon tabs, the right at its own.
        assert_eq!(left_share_for(50., 1008., shown, 302.), LEFT_MIN / 1008.);
        assert_eq!(right_share_for(10., 1008., shown, 202.), RIGHT_MIN / 1008.);
        // Too wide: the middle keeps its narrowest and the other side its
        // width.
        let most = 1008. - 302. - MIDDLE_MIN;
        assert_eq!(left_share_for(5000., 1008., shown, 302.), most / 1008.);
        // A drag lands on a whole point.
        assert_eq!(left_share_for(250.4, 1008., shown, 302.), 250. / 1008.);
    }
}
