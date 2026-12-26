//! Where the panes sit, and how they are resized and hidden (Juanjose's
//! design, 2026-11-28, `docs/design/xcode-layout-plan.md`): three flat
//! columns edge to edge, split by thin lines, nothing floating.
//!
//! The left column shows one of Files, Variables, Git and Packages, picked
//! by its icon tabs (the kernels moved to the device menu, Juanjose,
//! 2026-11-29); the middle has the editor with the Console,
//! Terminal and Jobs under it; the right column shows one of the AI, the
//! Viewer and Help (Plots went on 2026-12-07, question 847). The columns
//! share the window's width 2 : 5 : 3, and the Console opens at 0.35 of the
//! middle's height. Its fold button
//! minimizes it to its tab bar and one input line, as every project window
//! starts (Juanjose, 2026-11-29).
//!
//! Columns hide by the title bar's buttons and by dragging their edge past
//! their narrowest; the window never hides one by itself. A pane can fill
//! the window below the title bar until it is asked back (Juanjose after
//! stage 2, question 363): [`Layout::filled`], never saved.
//!
//! The rules are plain functions of numbers (tested below); [`Layout`] holds
//! one window's choices as signals, read by `window.rs`.

use nsh_core::prelude::*;

use crate::look::TITLE_AREA;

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

/// How the middle's editor and Console share its height: split, or the
/// Console minimized to its tab bar and one input line (`Top`: the editor
/// takes the rest; Juanjose, 2026-11-29). The split's share is kept.
/// `Bottom`, the editor folded, came from the old size buttons; saved
/// layouts read it as the split.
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

    /// The upper and lower panes' heights in `available` points: the
    /// minimized Console keeps its tab bar and one input line
    /// ([`console_minimized`]), the open one its least ([`console_min`]),
    /// the folded editor the Console's header.
    pub fn heights(self, available: f32, top_share: f32) -> (f32, f32) {
        let available = available.max(0.);
        let header = crate::look::pane_head().min(available / 2.);
        let top = match self {
            Self::Split => {
                let most = (available - console_min()).max(header);
                (available * top_share).clamp(header, most)
            }
            Self::Top => available - console_minimized().min(available / 2.),
            Self::Bottom => header,
        };
        (top, available - top)
    }
}

/// The minimized Console's height (Juanjose, 2026-11-29: "when minized it,
/// only the tab bar and the single line input area are shown"): the line
/// over the Console, its tab bar `head` high with its line under it, and
/// one input line of code `line` high with the input's room above and
/// below it.
pub fn minimized_height(head: f32, line: f32) -> f32 {
    1. + head + 2. * crate::look::INPUT_PAD_Y + line
}

/// [`minimized_height`] at today's interface and code sizes (live).
pub fn console_minimized() -> f32 {
    minimized_height(crate::look::pane_head(), crate::look::code_line())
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
/// panes (`guide::layout`). Kernels was one until Juanjose moved them to
/// the device capsule's menu (2026-11-29: "move the kernels tab in the
/// left column to the device capsule"): a project saved on it opens on
/// Files.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum LeftTab {
    #[default]
    #[serde(alias = "kernels")]
    Files,
    Variables,
    Git,
    Packages,
}

/// The right column's icon tabs, in their order; the AI comes first.
/// Plots was the second until Juanjose removed it (2026-12-07, question
/// 847): a project saved on it opens on the AI, the rest as saved.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum RightTab {
    #[default]
    #[serde(alias = "plots")]
    Ai,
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
/// The narrowest the left column is dragged (question 358): room for its
/// four icon tabs, and above it in the title bar for the window's buttons,
/// the sidebar button and the device capsule's logo and dot before the
/// divider over its edge ([`left_min`] at other interface sizes).
pub const LEFT_MIN: f32 = 180.0;

/// The narrowest the left column is dragged at today's interface size: its
/// four icon tabs at their narrowest in their track, with the row's
/// margins, so none is cut off, and never under [`LEFT_MIN`] (which holds
/// them up to size 18).
pub fn left_min() -> f32 {
    use crate::look;
    (4. * look::icon_tab_w() + 2. * look::ICON_TAB_INSET + 2. * look::GAP_6).max(LEFT_MIN)
}
/// The narrowest the right column is dragged.
pub const RIGHT_MIN: f32 = 240.0;
/// The narrowest the middle column is dragged.
pub const MIDDLE_MIN: f32 = 360.0;

/// The lowest the open Console gets, dragged or in a low window: its tab bar
/// `head` high with its line over it, and room for the prompt's line of code
/// `code` high under a line of small text `small` high that says why code
/// didn't run (`panes::bottom::console`, its gaps). At any less that line
/// was under the tabs.
fn console_least(head: f32, small: f32, code: f32) -> f32 {
    use crate::look::{GAP_2, GAP_4, GAP_6};
    let line = small + 2. * GAP_2 + GAP_4;
    1. + head + line + code + GAP_4 + 2. * GAP_6
}

/// [`console_least`] at today's text sizes (live): 92 at the default ones.
pub fn console_min() -> f32 {
    use crate::look;
    let small = (look::small() * look::INTERFACE_LINE).ceil();
    console_least(look::pane_head(), small, look::code_line())
}

/// Whether a drag that wants a column `want` points wide has gone past
/// its narrowest `least` far enough to hide it: below half of it.
pub fn drags_out(want: f32, least: f32) -> bool {
    want < least / 2.
}

/// The height the middle's editor and Console share, less the title bar,
/// the room under it and the line over the panes.
pub fn column_height(height: f32) -> f32 {
    (height - TITLE_AREA - 1.).max(0.)
}

/// The three columns' widths (left, middle, right) for a window `width`
/// wide with the columns shown, edge to edge: each side column its share of
/// the width, rounded to a point, the middle the rest (no line between
/// them, Juanjose, 2026-11-29: their backgrounds set them apart). Shares refer to the whole width,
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
    column_widths_least(
        width,
        (left, middle, right),
        left_share,
        right_share,
        LEFT_MIN,
    )
}

/// [`column_widths`] with the left column's narrowest `left_least`
/// ([`left_min`] at the interface size).
pub fn column_widths_least(
    width: f32,
    shown: (bool, bool, bool),
    left_share: f32,
    right_share: f32,
    left_least: f32,
) -> (f32, f32, f32) {
    let width = width.max(0.);
    let side = |share: f32, least: f32| (width * share).round().max(least);
    let (left, _, right) = shown;
    match shown {
        (false, false, false) => (0., 0., 0.),
        (true, false, false) => (width, 0., 0.),
        (false, true, false) => (0., width, 0.),
        (false, false, true) => (0., 0., width),
        // The middle's room goes to the right column; the left keeps its
        // width.
        (true, false, true) => {
            let l = side(left_share, left_least).min((width - RIGHT_MIN).max(0.));
            (l, 0., width - l)
        }
        _ => {
            let mut l = if left {
                side(left_share, left_least)
            } else {
                0.
            };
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

/// A 13-inch MacBook Air's screen in points: the main window's size the
/// first time it opens (Juanjose, 2026-11-28, question 357: "initial window
/// use the 13in macbook screen size"; two thirds of the screen before).
pub const FIRST_WINDOW: (f32, f32) = (1470., 956.);

/// The main window's size the first time it opens: [`FIRST_WINDOW`], never
/// larger than the part of the screen windows use (`room`). After that it
/// opens as it was left.
pub fn opening_size(room: (f32, f32)) -> (f32, f32) {
    (
        FIRST_WINDOW.0.min(room.0.max(0.)),
        FIRST_WINDOW.1.min(room.1.max(0.)),
    )
}

/// One window's pane choices. Copy: every field is a signal handle.
#[derive(Clone, Copy)]
pub struct Layout {
    pub show_left: Signal<bool>,
    pub show_middle: Signal<bool>,
    pub show_right: Signal<bool>,
    pub show_console: Signal<bool>,
    pub middle_vertical: Signal<Vertical>,
    pub left_share: Signal<f32>,
    pub right_share: Signal<f32>,
    pub console_share: Signal<f32>,
    pub left_tab: Signal<LeftTab>,
    pub right_tab: Signal<RightTab>,
    pub console_tab: Signal<ConsoleTab>,
    /// The window's size in points, kept by `window.rs`.
    pub window: Signal<(f32, f32)>,
    /// The pane filling the window below the title bar, if any: a
    /// double-click on its top row or View ▸ Fill the Window, until the
    /// same again or Escape (Juanjose after stage 2, question 363). Not
    /// saved: a project opens with its columns.
    pub filled: Signal<Option<Panel>>,
    /// The pane last clicked in, which View ▸ Fill the Window fills.
    pub in_use: Signal<Panel>,
    /// The line being dragged, and what it started from.
    pub dragging: Signal<Option<Split>>,
    drag_from: Signal<f32>,
    /// The dragged column's share when the drag began, which it keeps when
    /// the drag hides it, so showing it again gives its width back.
    drag_share: Signal<f32>,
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
            // Every project window opens with the Console minimized
            // (Juanjose, 2026-11-29: "Default to minimize the console pane
            // when starting sandhill."; `Workbench::open_panes`).
            middle_vertical: signal(Vertical::Top),
            left_share: signal(LEFT_SHARE),
            right_share: signal(RIGHT_SHARE),
            console_share: signal(CONSOLE_SHARE),
            left_tab: signal(LeftTab::default()),
            right_tab: signal(RightTab::default()),
            console_tab: signal(ConsoleTab::default()),
            window: signal((1200., 800.)),
            filled: signal(None),
            in_use: signal(Panel::Editor),
            dragging: signal(None),
            drag_from: signal(0.),
            drag_share: signal(0.),
        }
    }

    /// Whether `panel` shows only its bar (tracked): the Console minimized
    /// to its tab bar and input line.
    pub fn collapsed(&self, panel: Panel) -> bool {
        if !matches!(panel, Panel::Editor | Panel::Console) {
            return false;
        }
        if panel == Panel::Editor && !self.show_console.get() {
            return false;
        }
        if self.filled.get().is_some() {
            return false;
        }
        self.middle_vertical.get().collapsed(panel.top())
    }

    /// Whether the Console is minimized to its tab bar and input line
    /// (tracked); never while it fills the window.
    pub fn console_folded(&self) -> bool {
        self.middle_vertical.get() == Vertical::Top && self.filled.get() != Some(Panel::Console)
    }

    /// Minimizes the Console: its tab bar and the Console's input line. It
    /// shows on the Console tab, whose input that line is: the Terminal and
    /// Jobs have no one-line form (their AppKit views leave while
    /// minimized), and picking either opens the pane again.
    pub fn minimize_console(&self) {
        batch(|| {
            self.middle_vertical.set(Vertical::Top);
            self.console_tab.set(ConsoleTab::Console);
        });
    }

    /// Fills the window below the title bar with `panel`, or brings the
    /// other panes back when it already fills it.
    pub fn fill(&self, panel: Panel) {
        batch(|| {
            self.dragging.set(None);
            self.filled
                .update(|f| *f = if *f == Some(panel) { None } else { Some(panel) });
        });
    }

    /// Brings the other panes back around a pane filling the window.
    pub fn unfill(&self) {
        if self.filled.get_untracked().is_some() {
            self.filled.set(None);
        }
    }

    /// The Console's fold button: minimizes the Console, Terminal and Jobs
    /// to their tab bar and the Console's input line
    /// ([`Self::minimize_console`]), or opens them again at the height they
    /// had.
    pub fn fold_console(&self) {
        self.unfill();
        self.show_console.set(true);
        if self.middle_vertical.get_untracked() == Vertical::Top {
            self.middle_vertical.set(Vertical::Split);
        } else {
            self.minimize_console();
        }
    }

    /// A folded Console (or editor) opens the middle's split again: a tab
    /// picked in it, a run.
    pub fn reveal(&self, panel: Panel) {
        if !matches!(panel, Panel::Editor | Panel::Console) {
            return;
        }
        if self.middle_vertical.get_untracked().collapsed(panel.top()) {
            self.middle_vertical.set(Vertical::Split);
        }
    }

    /// Whether `panel` is on screen (tracked): while a pane fills the
    /// window, that pane alone.
    pub fn visible(&self, panel: Panel) -> bool {
        if let Some(filled) = self.filled.get() {
            return panel == filled;
        }
        match panel {
            Panel::Left => self.show_left.get(),
            Panel::Editor => self.show_middle.get(),
            Panel::Console => self.show_middle.get() && self.show_console.get(),
            Panel::Right => self.show_right.get(),
        }
    }

    /// Shows the middle column again, as opening or running a document
    /// does; a side column filling the window gives it back its room.
    pub fn reveal_middle(&self) {
        if matches!(
            self.filled.get_untracked(),
            Some(Panel::Left | Panel::Right)
        ) {
            self.filled.set(None);
        }
        self.show_middle.set(true);
    }

    /// The title bar's column buttons: a column is hidden only while another
    /// stays, and shown again whenever. They follow what is on screen: while
    /// a pane fills the window, a button brings the others back with its
    /// column shown, or hidden when it is the one filling it.
    pub fn toggle_column(&self, panel: Panel) {
        let on = untracked(|| self.visible(panel));
        self.unfill();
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
        if on && !can_hide {
            return;
        }
        // The left keeps its width when the middle hands its room to the
        // right column.
        if panel == Panel::Editor && on && middle && left {
            let (l, _, _) = untracked(|| self.widths(window_width));
            self.left_share.set(l / window_width.max(1.));
        }
        shown.set(!on);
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

    /// Picks a side column's tab and shows its column (the Guide's pages,
    /// Ask AI): another pane filling the window gives it room again.
    pub fn open(&self, tab: impl Into<SideTab>) {
        let tab = tab.into();
        let column = match tab {
            SideTab::Left(_) => Panel::Left,
            SideTab::Right(_) => Panel::Right,
        };
        batch(|| {
            if self.filled.get_untracked().is_some_and(|f| f != column) {
                self.filled.set(None);
            }
            self.pick(tab);
            match tab {
                SideTab::Left(_) => self.show_left.set(true),
                SideTab::Right(_) => self.show_right.set(true),
            }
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

    /// The columns' widths for the window's width (tracked): all of it for
    /// a pane filling the window.
    pub fn widths(&self, width: f32) -> (f32, f32, f32) {
        let width = width.max(0.);
        match self.filled.get() {
            Some(Panel::Left) => return (width, 0., 0.),
            Some(Panel::Right) => return (0., 0., width),
            Some(Panel::Editor | Panel::Console) => return (0., width, 0.),
            None => {}
        }
        column_widths_least(
            width,
            (
                self.show_left.get(),
                self.show_middle.get(),
                self.show_right.get(),
            ),
            self.left_share.get(),
            self.right_share.get(),
            left_min(),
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
        let share = match split {
            Split::Left => self.left_share.get_untracked(),
            Split::Right => self.right_share.get_untracked(),
            Split::Console => self.console_share.get_untracked(),
        };
        batch(|| {
            self.drag_from.set(from);
            self.drag_share.set(share);
            self.dragging.set(Some(split));
        });
    }

    /// The drag of `split` has moved `by` points (right and down positive)
    /// since it started: the panes beside it resize to the pointer, each
    /// column no narrower than its narrowest. Past half of that, the
    /// column hides (the Console folds to its header), keeping the size it
    /// had for when it shows again; dragged back, it shows again
    /// (Juanjose, 2026-11-28, question 327).
    pub fn drag_move(&self, split: Split, by: f32) {
        let (width, height) = self.window.get_untracked();
        let from = self.drag_from.get_untracked();
        let kept = self.drag_share.get_untracked();
        let shown = (
            self.show_left.get_untracked(),
            self.show_middle.get_untracked(),
            self.show_right.get_untracked(),
        );
        let (left_w, _, right_w) = untracked(|| self.widths(width));
        let left_least = left_min();
        batch(|| match split {
            Split::Left => {
                let want = from + by;
                if drags_out(want, left_least) {
                    self.left_share.set(kept);
                    self.show_left.set(false);
                } else {
                    self.show_left.set(true);
                    self.left_share
                        .set(left_share_for(want, width, shown, right_w, left_least));
                }
            }
            Split::Right => {
                let want = from - by;
                if drags_out(want, RIGHT_MIN) {
                    self.right_share.set(kept);
                    self.show_right.set(false);
                } else {
                    self.show_right.set(true);
                    self.right_share
                        .set(right_share_for(want, width, shown, left_w));
                }
            }
            Split::Console => {
                let want = from - by;
                let least = console_min();
                if drags_out(want, least) {
                    self.console_share.set(kept);
                    self.minimize_console();
                } else {
                    self.middle_vertical.set(Vertical::Split);
                    let most = (height - TITLE_AREA - 160.).max(least);
                    let h = want.clamp(least, most);
                    self.console_share.set(h / column_height(height).max(1.));
                }
            }
        });
    }

    pub fn drag_end(&self) {
        self.dragging.set(None);
    }
}

/// The left column's share for a wanted width: at least its narrowest
/// (`least`), and leaving the middle its narrowest and the right column its
/// width.
fn left_share_for(
    want: f32,
    width: f32,
    shown: (bool, bool, bool),
    right_w: f32,
    least: f32,
) -> f32 {
    let (_, middle, right) = shown;
    let other = match (middle, right) {
        (true, true) => right_w,
        (false, true) => RIGHT_MIN,
        _ => 0.,
    };
    let middle_min = if middle { MIDDLE_MIN } else { 0. };
    let most = (width - other - middle_min).max(0.);
    want.round().clamp(least.min(most), most) / width.max(1.)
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
    fn the_columns_are_2_5_3_on_the_plans_screens() {
        for (_, window, columns) in SCREENS {
            let widths = column_widths(window.0, true, true, true, LEFT_SHARE, RIGHT_SHARE);
            assert_eq!(widths, columns, "{window:?}");
        }
        // The first window, a 13-inch MacBook Air's screen.
        assert_eq!(
            column_widths(1470., true, true, true, LEFT_SHARE, RIGHT_SHARE),
            (294., 735., 441.)
        );
    }

    #[test]
    fn the_first_window_is_a_13_inch_screen_never_larger_than_the_screen() {
        // A 27-inch display, less its menu bar.
        assert_eq!(opening_size((2560., 1415.)), (1470., 956.));
        // A 14-inch MacBook Pro: the menu bar and the Dock leave 945 high.
        assert_eq!(opening_size((1512., 945.)), (1470., 945.));
        // The 13-inch MacBook Air itself: all of the room it has.
        assert_eq!(opening_size((1470., 919.)), (1470., 919.));
        assert_eq!(opening_size((1280., 760.)), (1280., 760.));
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
    fn a_minimized_console_keeps_its_tab_bar_and_one_input_line() {
        // At the default sizes (14): the line over it, the 30-point tab bar
        // and one 20-point line of code with 7 above and below.
        assert_eq!(crate::look::pane_head(), 30.);
        assert_eq!(crate::look::code_line(), 20.);
        assert_eq!(console_minimized(), 65.);
        assert_eq!(minimized_height(30., 20.), 65.);
        // Larger sizes give it room for their taller bar and line.
        assert_eq!(minimized_height(34., 26.), 1. + 34. + 14. + 26.);
        let minimized = console_minimized();
        assert_eq!(
            Vertical::Top.heights(600., 0.5),
            (600. - minimized, minimized)
        );
        // In a middle too short for it, the editor keeps half.
        assert_eq!(Vertical::Top.heights(100., 0.5), (50., 50.));
    }

    #[test]
    fn the_console_starts_minimized_and_minimizes_on_its_own_tab() {
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        nsh_core::prelude::Owner::detached().run(|| {
            let l = Layout::new();
            assert_eq!(l.middle_vertical.get_untracked(), Vertical::Top);
            assert!(l.show_console.get_untracked());
            // The fold button opens it, at the height it had.
            l.console_tab.set(ConsoleTab::Terminal);
            l.fold_console();
            assert_eq!(l.middle_vertical.get_untracked(), Vertical::Split);
            assert_eq!(l.console_tab.get_untracked(), ConsoleTab::Terminal);
            // Minimized again, it shows the Console's input line.
            l.fold_console();
            assert_eq!(l.middle_vertical.get_untracked(), Vertical::Top);
            assert_eq!(l.console_tab.get_untracked(), ConsoleTab::Console);
            // Hiding is another state: shown again, it is still minimized.
            l.show_console.set(false);
            l.show_console.set(true);
            assert_eq!(l.middle_vertical.get_untracked(), Vertical::Top);
        });
    }

    #[test]
    fn a_folded_editor_keeps_the_consoles_header() {
        let head = crate::look::pane_head();
        assert_eq!(Vertical::Bottom.heights(600., 0.5), (head, 600. - head));
        assert_eq!(Vertical::Split.heights(600., 0.65), (390., 210.));
        // Open, it keeps the prompt and the line over it in view, also
        // where its share of a low window is less.
        assert_eq!(Vertical::Split.heights(300., 0.9), (208., 92.));
        assert_eq!(Vertical::Split.heights(100., 0.9), (head, 100. - head));
        assert!(Vertical::Top.collapsed(false) && Vertical::Top.expanded(true));
        assert!(!Vertical::Split.collapsed(true));
    }

    #[test]
    fn drags_stop_at_each_columns_narrowest() {
        let shown = (true, true, true);
        // Too narrow: the left at its narrowest, the right at its own.
        assert_eq!(
            left_share_for(50., 1008., shown, 302., LEFT_MIN),
            LEFT_MIN / 1008.
        );
        assert_eq!(right_share_for(10., 1008., shown, 202.), RIGHT_MIN / 1008.);
        // Too wide: the middle keeps its narrowest and the other side its
        // width.
        let most = 1008. - 302. - MIDDLE_MIN;
        assert_eq!(
            left_share_for(5000., 1008., shown, 302., LEFT_MIN),
            most / 1008.
        );
        // A drag lands on a whole point.
        assert_eq!(
            left_share_for(250.4, 1008., shown, 302., LEFT_MIN),
            250. / 1008.
        );
        // A larger narrowest (as five tabs needed at interface size 18).
        assert_eq!(left_share_for(50., 1008., shown, 302., 200.), 200. / 1008.);
        let (l, _, _) = column_widths_least(1008., shown, 0.05, RIGHT_SHARE, 200.);
        assert_eq!(l, 200.);
    }

    #[test]
    fn a_drag_past_half_the_narrowest_hides_the_column() {
        // Between half its narrowest and its narrowest the column stays,
        // at its narrowest (above); below half, it hides.
        assert!(!drags_out(LEFT_MIN, LEFT_MIN));
        assert!(!drags_out(LEFT_MIN / 2., LEFT_MIN));
        assert!(drags_out(LEFT_MIN / 2. - 1., LEFT_MIN));
        assert!(drags_out(-40., RIGHT_MIN));
        assert!(!drags_out(console_min(), console_min()));
        assert!(drags_out(30., console_min()));
    }
}
