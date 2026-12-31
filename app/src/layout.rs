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

/// The left column's width in points until it is dragged: a larger or
/// smaller window doesn't change it (Juanjose, 2026-12-31, Q1728).
pub const LEFT_WIDTH: f32 = 260.0;
/// The right column's part of what the left one leaves until it is dragged;
/// the middle has the rest, 3 : 2 (Juanjose, 2026-12-31, Q1728).
pub const RIGHT_PART: f32 = 0.4;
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
/// wide with the columns shown, edge to edge: the left column its own
/// `left_width` in points, the right one its part of what that leaves,
/// rounded to a point, the middle the rest (no line between them, Juanjose,
/// 2026-11-29: their backgrounds set them apart). The right column's part is
/// counted with the left column there or not, so a hidden column's room goes
/// to the middle. In a window too narrow for all three the right column gives
/// way first, down to its narrowest, then the left, down to its own; in one
/// too narrow for that too, both give way together and the middle keeps its
/// narrowest (Juanjose, 2026-12-31, Q1728).
pub fn column_widths(
    width: f32,
    left: bool,
    middle: bool,
    right: bool,
    left_width: f32,
    right_part: f32,
) -> (f32, f32, f32) {
    column_widths_least(
        width,
        (left, middle, right),
        left_width,
        right_part,
        LEFT_MIN,
    )
}

/// [`column_widths`] with the left column's narrowest `left_least`
/// ([`left_min`] at the interface size).
pub fn column_widths_least(
    width: f32,
    shown: (bool, bool, bool),
    left_width: f32,
    right_part: f32,
    left_least: f32,
) -> (f32, f32, f32) {
    let width = width.max(0.);
    let wanted = left_width.round().max(left_least);
    let (left, _, right) = shown;
    match shown {
        (false, false, false) => (0., 0., 0.),
        (true, false, false) => (width, 0., 0.),
        (false, true, false) => (0., width, 0.),
        (false, false, true) => (0., 0., width),
        // The middle's room goes to the right column; the left keeps its
        // width.
        (true, false, true) => {
            let l = wanted.min((width - RIGHT_MIN).max(0.));
            (l, 0., width - l)
        }
        _ => {
            let mut l = if left { wanted } else { 0. };
            let mut r = if right {
                (beside_left(width, left_width, left_least) * right_part)
                    .round()
                    .max(RIGHT_MIN)
            } else {
                0.
            };
            let room = (width - MIDDLE_MIN).max(0.);
            if right && l + r > room {
                r = (room - l).floor().max(RIGHT_MIN);
            }
            if left && l + r > room {
                l = (room - r).floor().max(left_least);
            }
            if l + r > room {
                let scale = room / (l + r);
                l = (l * scale).floor();
                r = (r * scale).floor();
            }
            (l, width - l - r, r)
        }
    }
}

/// What the left column leaves of a window `width` wide, which the right
/// one's part is of: with the left at its own width, or, in a window too
/// narrow for it, as narrow as it gets there.
fn beside_left(width: f32, left_width: f32, left_least: f32) -> f32 {
    let left = left_width
        .round()
        .min(width - MIDDLE_MIN - RIGHT_MIN)
        .max(left_least);
    (width - left).max(0.)
}

/// The part of what the left column leaves that a right column `right`
/// points wide takes.
fn right_part_of(right: f32, width: f32, left_width: f32, left_least: f32) -> f32 {
    right / beside_left(width, left_width, left_least).max(1.)
}

/// The side columns' widths as saved until 2026-12-31: shares of the
/// window's width, which grew and shrank with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OldShares {
    pub left: f32,
    pub right: f32,
}

impl OldShares {
    /// What the columns had until they were dragged: 2 : 5 : 3.
    pub const FIRST: Self = Self {
        left: 0.2,
        right: 0.3,
    };

    /// Whether a share was dragged: further from the first one than half a
    /// point of the narrowest window, which a width rounded to a point can
    /// be off by.
    fn dragged(share: f32, first: f32) -> bool {
        (share - first).abs() > 0.5 / 720.
    }

    /// Whether either column was dragged.
    pub fn any_dragged(self) -> bool {
        Self::dragged(self.left, Self::FIRST.left) || Self::dragged(self.right, Self::FIRST.right)
    }

    /// The left column's points and the right one's part for these shares in
    /// a window `width` wide: a dragged column as wide as it was there, one
    /// never dragged at its new first width.
    pub fn carried(self, width: f32, left_least: f32) -> (f32, f32) {
        let points = |share: f32, least: f32| (width * share).round().max(least);
        let left = if Self::dragged(self.left, Self::FIRST.left) {
            points(self.left, left_least)
        } else {
            LEFT_WIDTH
        };
        let right = if Self::dragged(self.right, Self::FIRST.right) {
            right_part_of(points(self.right, RIGHT_MIN), width, left, left_least)
        } else {
            RIGHT_PART
        };
        (left, right)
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
    /// The left column's width in points ([`LEFT_WIDTH`]).
    pub left_width: Signal<f32>,
    /// The right column's part of what the left one leaves
    /// ([`RIGHT_PART`]).
    pub right_part: Signal<f32>,
    /// Widths saved as shares of the window, until its size is known
    /// ([`Self::carry_over`]).
    pub old_shares: Signal<Option<OldShares>>,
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
    /// The dragged line's size when the drag began (`left_width`,
    /// `right_part` or `console_share`), which it keeps when the drag hides
    /// its pane, so showing it again gives its size back.
    drag_kept: Signal<f32>,
    /// The right column's part and its width beside the middle when the drag
    /// began: it stays as wide while the left column is dragged.
    drag_right: Signal<(f32, f32)>,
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
            left_width: signal(LEFT_WIDTH),
            right_part: signal(RIGHT_PART),
            old_shares: signal(None),
            console_share: signal(CONSOLE_SHARE),
            left_tab: signal(LeftTab::default()),
            right_tab: signal(RightTab::default()),
            console_tab: signal(ConsoleTab::default()),
            window: signal((1200., 800.)),
            filled: signal(None),
            in_use: signal(Panel::Editor),
            dragging: signal(None),
            drag_from: signal(0.),
            drag_kept: signal(0.),
            drag_right: signal((0., 0.)),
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
            self.left_width.get(),
            self.right_part.get(),
            left_min(),
        )
    }

    /// Turns widths saved as shares of the window into today's, once, now
    /// that the window is `width` wide: a dragged column opens as wide as it
    /// was (Juanjose, 2026-12-31, Q1728).
    pub fn carry_over(&self, width: f32) {
        let Some(old) = self.old_shares.get_untracked() else {
            return;
        };
        let (left, right) = old.carried(width, left_min());
        batch(|| {
            self.old_shares.set(None);
            self.left_width.set(left);
            self.right_part.set(right);
        });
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
        let kept = match split {
            Split::Left => self.left_width.get_untracked(),
            Split::Right => self.right_part.get_untracked(),
            Split::Console => self.console_share.get_untracked(),
        };
        let part = self.right_part.get_untracked();
        let (_, _, right) = column_widths_least(
            width,
            (self.show_left.get_untracked(), true, true),
            self.left_width.get_untracked(),
            part,
            left_min(),
        );
        batch(|| {
            self.drag_from.set(from);
            self.drag_kept.set(kept);
            self.drag_right.set((part, right));
            self.dragging.set(Some(split));
        });
    }

    /// The drag of `split` has moved `by` points (right and down positive)
    /// since it started: the panes beside it resize to the pointer, each
    /// column no narrower than its narrowest. The left column's line moves
    /// only the left column and the middle; the right one stays as wide. Past half of that, the
    /// column hides (the Console folds to its header), keeping the size it
    /// had for when it shows again; dragged back, it shows again
    /// (Juanjose, 2026-11-28, question 327).
    pub fn drag_move(&self, split: Split, by: f32) {
        let (width, height) = self.window.get_untracked();
        let from = self.drag_from.get_untracked();
        let kept = self.drag_kept.get_untracked();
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
                let (part, right) = self.drag_right.get_untracked();
                if drags_out(want, left_least) {
                    self.left_width.set(kept);
                    self.right_part.set(part);
                    self.show_left.set(false);
                } else {
                    let left = left_width_for(want, width, shown, right_w, left_least);
                    self.show_left.set(true);
                    self.left_width.set(left);
                    self.right_part
                        .set(right_part_of(right, width, left, left_least));
                }
            }
            Split::Right => {
                let want = from - by;
                if drags_out(want, RIGHT_MIN) {
                    self.right_part.set(kept);
                    self.show_right.set(false);
                } else {
                    let right = right_width_for(want, width, shown, left_w);
                    let left_width = self.left_width.get_untracked();
                    self.show_right.set(true);
                    self.right_part
                        .set(right_part_of(right, width, left_width, left_least));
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

/// The left column's points for a wanted width: at least its narrowest
/// (`least`), and leaving the middle its narrowest and the right column its
/// width.
fn left_width_for(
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
    want.round().clamp(least.min(most), most)
}

/// The right column's points for a wanted width: at least its narrowest,
/// and leaving the middle its narrowest and the left column its width.
fn right_width_for(want: f32, width: f32, shown: (bool, bool, bool), left_w: f32) -> f32 {
    let (left, middle, _) = shown;
    let other = if left { left_w } else { 0. };
    let middle_min = if middle { MIDDLE_MIN } else { 0. };
    let most = (width - other - middle_min).max(0.);
    want.round().clamp(RIGHT_MIN.min(most), most)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window's width and its columns until one is dragged.
    type Window = (f32, (f32, f32, f32));

    /// The plan's table (`docs/design/liquid-glass-plan.md`, Q1728): the
    /// left column 260 points, the rest 3 : 2.
    const WINDOWS: [Window; 6] = [
        (980., (260., 432., 288.)),
        (1152., (260., 535., 357.)),
        (1470., (260., 726., 484.)),
        (1707., (260., 868., 579.)),
        (1920., (260., 996., 664.)),
        (2560., (260., 1380., 920.)),
    ];

    #[test]
    fn the_left_column_is_260_points_and_the_rest_3_to_2() {
        for (window, columns) in WINDOWS {
            let widths = column_widths(window, true, true, true, LEFT_WIDTH, RIGHT_PART);
            assert_eq!(widths, columns, "{window:?}");
        }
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
                let (l, m, r) = column_widths(width, left, middle, right, LEFT_WIDTH, RIGHT_PART);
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
        // The guided layout's left column hidden: the editor takes its room,
        // and the right column stays as wide as beside it.
        assert_eq!(
            column_widths(1470., false, true, true, LEFT_WIDTH, RIGHT_PART),
            (0., 986., 484.)
        );
        assert_eq!(
            column_widths(1470., true, true, false, LEFT_WIDTH, RIGHT_PART),
            (260., 1210., 0.)
        );
        // With the middle hidden, the left keeps its width.
        assert_eq!(
            column_widths(1470., true, false, true, LEFT_WIDTH, RIGHT_PART),
            (260., 0., 1210.)
        );
    }

    #[test]
    fn a_narrow_window_takes_from_the_right_column_first_then_from_the_left() {
        let widths = |width| column_widths(width, true, true, true, LEFT_WIDTH, RIGHT_PART);
        // The left column keeps its 260 points down to a window of 860, where
        // the other two are at their narrowest.
        assert_eq!(widths(860.), (260., 360., 240.));
        assert_eq!(widths(859.), (259., 360., 240.));
        assert_eq!(widths(780.), (LEFT_MIN, MIDDLE_MIN, RIGHT_MIN));
        // A wide right column gives way before the left does.
        let wide = |width| column_widths(width, true, true, true, 300., 0.6);
        assert_eq!(wide(1300.), (300., 400., 600.));
        assert_eq!(wide(1000.), (300., 360., 340.));
        assert_eq!(wide(880.), (280., 360., 240.));
        // A window too narrow for all three: the sides give way together,
        // never hide.
        let (l, m, r) = widths(720.);
        assert!(m >= MIDDLE_MIN, "{m}");
        assert!(l > 0. && r > 0., "{l} {r}");
        assert!(l < LEFT_MIN && r < RIGHT_MIN, "{l} {r}");
        assert_eq!(widths(0.), (0., 0., 0.));
        // A window on part of a point (the property's shrunk case below): the
        // left column was a part of a point under its narrowest.
        let (l, m, r) = column_widths_least(3840.299, (true, true, true), 0., 1.35, 181.70007);
        assert_eq!((l, r), (181.70007, 3298.));
        assert!(m >= MIDDLE_MIN, "{m}");
        // Widths under the narrowest show at it.
        let (l, m, r) = column_widths(1000., true, true, true, 50., 0.05);
        assert_eq!((l, r), (LEFT_MIN, RIGHT_MIN));
        assert_eq!(m, 1000. - LEFT_MIN - RIGHT_MIN);
    }

    /// A layout in a window `width` wide, outside a screen.
    fn in_a_window(width: f32, check: impl FnOnce(Layout)) {
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        nsh_core::prelude::Owner::detached().run(|| {
            let l = Layout::new();
            l.window.set((width, 956.));
            check(l);
        });
    }

    #[test]
    fn a_dragged_left_column_keeps_its_points_and_the_right_one_its_width() {
        in_a_window(1470., |l| {
            let widths = |width| untracked(|| l.widths(width));
            l.drag_start(Split::Left);
            l.drag_move(Split::Left, 40.);
            l.drag_end();
            assert_eq!(widths(1470.), (300., 686., 484.));
            // A larger window: the left column as it was dragged, the other
            // two larger.
            let (left, middle, right) = widths(2560.);
            assert_eq!(left, 300.);
            assert!(middle > 686. && right > 484., "{middle} {right}");
            // Back in the first one, all as before.
            assert_eq!(widths(1470.), (300., 686., 484.));
            // Hiding the middle and showing it again changes nothing.
            l.toggle_column(Panel::Editor);
            assert_eq!(widths(1470.), (300., 0., 1170.));
            l.toggle_column(Panel::Editor);
            assert_eq!(widths(1470.), (300., 686., 484.));
        });
    }

    #[test]
    fn a_dragged_right_column_keeps_its_part_of_what_the_left_one_leaves() {
        in_a_window(1470., |l| {
            let widths = |width| untracked(|| l.widths(width));
            l.drag_start(Split::Right);
            l.drag_move(Split::Right, -121.);
            l.drag_end();
            // Half of 1210 points, and half of 2300 in a larger window.
            assert_eq!(widths(1470.), (260., 605., 605.));
            assert_eq!(widths(2560.), (260., 1150., 1150.));
            // With the left column hidden the right one stays, and a drag
            // lands under the pointer.
            l.toggle_column(Panel::Left);
            assert_eq!(widths(1470.), (0., 865., 605.));
            l.drag_start(Split::Right);
            l.drag_move(Split::Right, 100.);
            l.drag_end();
            assert_eq!(widths(1470.), (0., 965., 505.));
        });
    }

    #[test]
    fn a_column_dragged_out_comes_back_with_the_widths_from_before() {
        in_a_window(1470., |l| {
            let widths = || untracked(|| l.widths(1470.));
            for (split, by, column) in [
                (Split::Left, -240., Panel::Left),
                (Split::Right, 440., Panel::Right),
            ] {
                l.drag_start(split);
                l.drag_move(split, by / 2.);
                l.drag_move(split, by);
                l.drag_end();
                assert!(!untracked(|| l.visible(column)), "{split:?}");
                l.toggle_column(column);
                assert_eq!(widths(), (260., 726., 484.), "{split:?}");
            }
        });
    }

    #[test]
    fn widths_saved_as_shares_open_as_wide_as_they_were() {
        let carried = |left, right, width| {
            let (left, right) = OldShares { left, right }.carried(width, LEFT_MIN);
            column_widths(width, true, true, true, left, right)
        };
        // Never dragged, also where a width rounded to a point was saved
        // (341 of 1707): the new first widths.
        assert_eq!(carried(0.2, 0.3, 1470.), (260., 726., 484.));
        assert_eq!(carried(341. / 1707., 0.3, 1470.), (260., 726., 484.));
        assert!(!OldShares::FIRST.any_dragged());
        // One dragged: as wide as it was in this window, the other new.
        assert_eq!(carried(0.25, 0.3, 1470.), (368., 661., 441.));
        assert_eq!(carried(0.2, 0.4, 1470.), (260., 622., 588.));
        // Both.
        assert_eq!(carried(0.15, 0.35, 1707.), (256., 854., 597.));
        // Under the left column's narrowest, at it, as before.
        assert_eq!(carried(0.05, 0.3, 1470.).0, LEFT_MIN);
        // Once: later windows follow the new rules.
        in_a_window(1470., |l| {
            l.old_shares.set(Some(OldShares {
                left: 0.25,
                right: 0.4,
            }));
            l.carry_over(1470.);
            assert_eq!(l.old_shares.get_untracked(), None);
            assert_eq!(untracked(|| l.widths(1470.)), (368., 514., 588.));
            l.carry_over(2560.);
            assert_eq!(untracked(|| l.widths(2560.)).0, 368.);
        });
    }

    mod properties {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            /// Whatever was dragged or saved and however wide the window:
            /// the columns fill it, only shown ones take room, and none is
            /// under its narrowest while there is room for all.
            #[test]
            fn the_columns_fill_the_window_and_keep_their_narrowest(
                width in 0f32..4000.,
                mask in 1u8..8,
                left_width in -50f32..3000.,
                right_part in -0.5f32..3.,
                left_least in 180f32..260.,
            ) {
                let shown = (mask & 1 != 0, mask & 2 != 0, mask & 4 != 0);
                let (l, m, r) =
                    column_widths_least(width, shown, left_width, right_part, left_least);
                prop_assert!((l + m + r - width).abs() < 0.01, "{l} {m} {r}");
                prop_assert!(l >= 0. && m >= 0. && r >= 0., "{l} {m} {r}");
                let mut least = 0.;
                for (shown, w, narrowest) in [
                    (shown.0, l, left_least),
                    (shown.1, m, MIDDLE_MIN),
                    (shown.2, r, RIGHT_MIN),
                ] {
                    prop_assert!(shown || w == 0., "{l} {m} {r}");
                    least += if shown { narrowest } else { 0. };
                }
                if width >= least {
                    prop_assert!(!shown.0 || l >= left_least - 0.01, "{l} {m} {r}");
                    prop_assert!(!shown.1 || m >= MIDDLE_MIN - 0.01, "{l} {m} {r}");
                    prop_assert!(!shown.2 || r >= RIGHT_MIN - 0.01, "{l} {m} {r}");
                }
            }

            /// A dragged line lands under the pointer, and moves only the
            /// two columns beside it, also when it was saved as a part.
            #[test]
            fn a_drag_moves_only_the_columns_beside_its_line(
                width in 800f32..4000.,
                left_width in 180f32..1500.,
                right_part in 0.05f32..0.95,
                hidden_left in any::<bool>(),
                of_right in any::<bool>(),
                by in -900f32..900.,
            ) {
                let width = width.round();
                let mut outcome = Ok(());
                in_a_window(width, |l| {
                    l.left_width.set(left_width);
                    l.right_part.set(right_part);
                    l.show_left.set(!(hidden_left && of_right));
                    let (l0, _, r0) = untracked(|| l.widths(width));
                    let split = if of_right { Split::Right } else { Split::Left };
                    l.drag_start(split);
                    l.drag_move(split, by);
                    l.drag_end();
                    let (l1, m1, r1) = untracked(|| l.widths(width));
                    let gone = !l.show_left.get_untracked() || !l.show_right.get_untracked();
                    outcome = (|| {
                        prop_assert!(m1 >= MIDDLE_MIN - 0.01, "{m1}");
                        if of_right {
                            prop_assert!((l1 - l0).abs() < 0.01 || gone, "{l0} {l1}");
                            let most = width - l0 - MIDDLE_MIN;
                            let want = (r0 - by).round().max(RIGHT_MIN).min(most);
                            prop_assert!((r1 - want).abs() <= 1. || r1 == 0., "{r1} {want}");
                        } else {
                            // Hidden, the left column gives back what a
                            // window too narrow took from the right one.
                            prop_assert!((r1 - r0).abs() <= 1. || gone, "{r0} {r1}");
                            let most = width - r0 - MIDDLE_MIN;
                            let want = (l0 + by).round().max(LEFT_MIN).min(most);
                            prop_assert!((l1 - want).abs() <= 1. || l1 == 0., "{l1} {want}");
                        }
                        Ok(())
                    })();
                });
                outcome?;
            }
        }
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
        assert_eq!(left_width_for(50., 1008., shown, 302., LEFT_MIN), LEFT_MIN);
        assert_eq!(right_width_for(10., 1008., shown, 202.), RIGHT_MIN);
        // Too wide: the middle keeps its narrowest and the other side its
        // width.
        let most = 1008. - 302. - MIDDLE_MIN;
        assert_eq!(left_width_for(5000., 1008., shown, 302., LEFT_MIN), most);
        // A drag lands on a whole point.
        assert_eq!(left_width_for(250.4, 1008., shown, 302., LEFT_MIN), 250.);
        // A larger narrowest (as five tabs needed at interface size 18).
        assert_eq!(left_width_for(50., 1008., shown, 302., 200.), 200.);
        let (l, _, _) = column_widths_least(1008., shown, 50., RIGHT_PART, 200.);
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
