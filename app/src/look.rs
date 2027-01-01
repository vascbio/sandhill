//! Sandhill's look on nsh: the same named values and size functions as
//! `app/src/look.rs`, and Kit's Default Light/Dark colour values (shadcn
//! neutral) so nothing shifts in the straight port.
//!
//! Sizes are functions because General can change the interface and code
//! sizes and the code font (Juanjose, 2026-11-18). Each reads the settings'
//! version, so a size given as a closure (`move || px(look::small())`)
//! changes at once in every window when General changes it.

pub mod columns;
pub mod controls;
pub mod data;
pub mod liquid;
pub mod motion;
pub mod wide;
use motion::Eases as _;
use motion::Moves as _;

use std::cell::RefCell;

use nsh_core::ClipInset;
use nsh_core::LineHeight;
use nsh_core::prelude::*;

// ---- Sizes -------------------------------------------------------------

/// This Mac's typography and glass, read again when the settings change.
#[derive(Clone)]
struct Live {
    version: u64,
    typography: crate::settings::Typography,
    glass: bool,
    see_through: u8,
    sheets: [crate::settings::SheetGlass; 2],
    floats: u8,
}

thread_local! {
    static LIVE: RefCell<Option<Live>> = const { RefCell::new(None) };
}

fn live() -> Live {
    let version = crate::settings::changed();
    LIVE.with(|cell| {
        let mut cell = cell.borrow_mut();
        if cell.as_ref().is_none_or(|l| l.version != version) {
            *cell = Some(Live {
                version,
                typography: crate::settings::typography(),
                glass: crate::settings::glass(),
                see_through: crate::settings::see_through(),
                sheets: crate::settings::Sheet::ALL.map(crate::settings::sheet_glass),
                floats: crate::settings::glass_floats(),
            });
        }
        cell.clone().expect("just made")
    })
}

/// This thread's app drawn at Interface size `ui`, its settings left alone.
#[cfg(test)]
pub(crate) fn draw_at(ui: f32) {
    let mut now = live();
    now.typography.ui_size = ui;
    LIVE.set(Some(now));
}

/// The Interface size the row, strip and tab heights below are given at:
/// 15, the old default, so they come out a point shorter at today's 14
/// (the plan's Text design, step 19). Not the default: changing that alone
/// would move no height.
const HEIGHTS_AT: f32 = 15.0;

/// A height given at Interface size 15, at size `n`.
fn at_size(base: f32, n: f32) -> f32 {
    base + n - HEIGHTS_AT
}

/// A height given at Interface size 15, at today's size.
fn sized(base: f32) -> f32 {
    at_size(base, ui_size())
}

/// General's Interface size, 12 to 18 (live).
pub fn ui_size() -> f32 {
    live().typography.ui_size
}

/// Whether the window has glass now (General's Glass, live).
pub fn glass_on() -> bool {
    live().glass
}

/// A column's Liquid Glass as saved (live; [`liquid::sheet_now`] while its
/// slider moves).
fn sheet_saved(sheet: crate::settings::Sheet) -> crate::settings::SheetGlass {
    live().sheets[sheet as usize]
}

/// How see-through menus, buttons and cards are, as saved (live;
/// [`liquid::parts::moving`] while its slider moves).
fn floats_saved() -> u8 {
    live().floats
}

thread_local! {
    /// General's See-through while its slider moves, before the level is
    /// saved where the move ends: saving bumps the settings' version,
    /// which draws General's page again and would end the drag.
    static SEE_THROUGH_MOVING: Signal<Option<u8>> =
        Owner::detached().run(|| signal(None));
}

/// General's See-through (live): 0 solid, 50 Finder's sidebar (the
/// default), 100 the most see-through; while its slider moves, where it is.
pub fn see_through() -> u8 {
    SEE_THROUGH_MOVING
        .with(|s| s.get())
        .unwrap_or_else(|| live().see_through)
}

/// General's See-through slider moving through `level` (`None` once the
/// level it ended at is saved): every window's glass follows at once.
pub fn see_through_moving(level: Option<u8>) {
    SEE_THROUGH_MOVING.with(|s| s.set(level));
}

/// The code font: the one picked on General, else SF Mono (live).
pub fn mono_family() -> SharedString {
    live()
        .typography
        .code_font
        .map(SharedString::from)
        .unwrap_or_else(|| MONO_FONT.into())
}

/// The code font picked on General, if one was (`None`: SF Mono), for
/// views that take a real font name (the Terminal's grid, web pages).
pub fn picked_code_font() -> Option<SharedString> {
    live().typography.code_font.map(SharedString::from)
}

/// General's "Italic in syntax highlighting" (live): off, syntax colouring
/// draws nothing in italic (Juanjose, 2026-11-29).
pub fn code_italic() -> bool {
    live().typography.italic
}

/// General's "Ligatures" (live): off, the code font draws `->`, `!=` and
/// `|>` as their separate characters (Juanjose, 2026-11-29).
pub fn code_ligatures() -> bool {
    live().typography.ligatures
}

/// What each window's root carries for General's Ligatures (live): with
/// them off, the `fontVariant` bit Sandhill's copy of nsh's Mac text
/// engine reads as ligatures off for monospaced fonts, which every text
/// inherits; the interface's proportional font keeps its own. nsh has no
/// ligature setting of its own (0.7.1).
pub fn code_ligatures_style() -> nsh_core::element::Style {
    let bits = if code_ligatures() {
        0
    } else {
        nsh_platform_macos::CODE_LIGATURES_OFF
    };
    nsh_core::element::Style::default().with(
        nsh_core::StyleKey::FontVariant,
        nsh_core::PropertyValue::FontVariant(Some(nsh_core::FontVariant(bits))),
    )
}

/// A comfortable line for text of size `s`.
pub fn line_height(s: f32) -> f32 {
    (s * 4.0 / 3.0).round()
}

/// Interface text's line spacing, 1.35 (Juanjose, 2026-11-26; the Text
/// design): set once on each window's root, so every text inside takes it
/// with its own size (19 for body, 18 for labels, 16 for small text).
pub fn interface_line() -> LineHeight {
    LineHeight::Multiple(INTERFACE_LINE)
}

/// [`interface_line`]'s multiple.
pub const INTERFACE_LINE: f32 = 1.35;

/// Titles' line spacing (22 at 17).
pub fn title_line() -> LineHeight {
    LineHeight::Multiple(1.3)
}

/// Welcome's page titles' line spacing (32 at 26).
pub fn page_title_line() -> LineHeight {
    LineHeight::Multiple(32.0 / 26.0)
}

/// A line of code at General's code size, 1.43 (20 at 14, 21 at 15).
pub fn code_line() -> f32 {
    (code() * 1.43).round()
}

// ---- Text roles ----------------------------------------------------------
//
// Text sizes are named by what the text is (Juanjose, 2026-11-26;
// `docs/design/look-refresh-plan.md`, Text, steps 18 and 19), each a
// function of General's Interface size `n` (14 by default), so a size given
// as a closure (`move || px(look::small())`) follows a change at once.
// Built on macOS's own text styles, a point up, titles on Apple's sizes;
// nothing is drawn under 10.

/// What a piece of text is, for its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Welcome's page titles.
    PageTitle,
    /// Cards and dialogs.
    Title,
    /// Rows, fields, the leading name in a row; the window's own size.
    Body,
    /// Text one reads: replies, messages, Help, the message box.
    Reading,
    /// Tabs, strip buttons, title-bar capsules, picked values.
    Label,
    /// Secondary text, buttons, menus, popups, tooltips, notices.
    Small,
    /// A group's heading in panes, popups and Welcome (semibold).
    GroupHeading,
    /// Sizes, times, counts, run lines (faint, fixed-width digits).
    Caption,
    /// Kind letters in completion.
    Badge,
}

/// The smallest text Sandhill draws.
pub const LEAST_TEXT: f32 = 10.0;

impl Role {
    pub const ALL: [Role; 9] = [
        Role::PageTitle,
        Role::Title,
        Role::Body,
        Role::Reading,
        Role::Label,
        Role::Small,
        Role::GroupHeading,
        Role::Caption,
        Role::Badge,
    ];

    /// Its size at Interface size `n`: page title n + 12 (26 at 14, Apple's
    /// Large Title), title n + 3 (17, Title 2), body and reading n, label
    /// n − 1 (13, the Mac's own), small, group heading and caption n − 2,
    /// badge 10; never under 10.
    pub fn at(self, n: f32) -> f32 {
        match self {
            Role::PageTitle => n + 12.0,
            Role::Title => n + 3.0,
            Role::Body | Role::Reading => n,
            Role::Label => n - 1.0,
            Role::Small | Role::GroupHeading | Role::Caption => n - 2.0,
            Role::Badge => LEAST_TEXT,
        }
        .max(LEAST_TEXT)
    }

    /// Its size now.
    pub fn size(self) -> f32 {
        self.at(ui_size())
    }
}

/// Welcome's page titles.
pub fn page_title() -> f32 {
    Role::PageTitle.size()
}
/// Cards and dialogs.
pub fn title() -> f32 {
    Role::Title.size()
}
/// Rows, fields and the window's own text.
pub fn body() -> f32 {
    Role::Body.size()
}
/// Text one reads: replies, messages, Help, the message box.
pub fn reading() -> f32 {
    Role::Reading.size()
}
/// Tabs, strip buttons, title-bar capsules, picked values.
pub fn label() -> f32 {
    Role::Label.size()
}
/// Secondary text, buttons, menus, popups, tooltips, notices.
pub fn small() -> f32 {
    Role::Small.size()
}
/// A group's heading (semibold).
pub fn group_heading() -> f32 {
    Role::GroupHeading.size()
}
/// Sizes, times, counts and run lines (faint, fixed-width digits).
pub fn caption() -> f32 {
    Role::Caption.size()
}
/// Kind letters in completion.
pub fn badge() -> f32 {
    Role::Badge.size()
}
/// The code size (General's code size, 10 to 24).
pub fn code() -> f32 {
    live().typography.code_size
}

/// Text one reads in the editor: notebook text cells, rendered Markdown
/// (n + 1, 15 at 14; Juanjose, 2026-11-26, the Text design), where lines run
/// long enough to want a point more than the side panes' reading text.
pub fn reading_doc() -> f32 {
    ui_size() + 1.0
}

/// GitHub's (and VS Code's) Markdown width, at the editor's default reading
/// size.
const GITHUB_MEASURE: f32 = 980.0;
/// The editor's reading size at the default Interface size (14 + 1).
const GITHUB_MEASURE_AT: f32 = 15.0;

/// The most a line of reading text in the editor holds: lines fill their
/// column and stop at GitHub's Markdown width, 980 at the default reading
/// size 15, moving with it (Juanjose, 2026-11-29: "Fill the column,
/// GitHub's cap"; code cells keep the full width).
pub fn reading_measure() -> f32 {
    reading_measure_at(reading_doc())
}

/// [`reading_measure`] for reading text of size `reading`.
fn reading_measure_at(reading: f32) -> f32 {
    GITHUB_MEASURE * reading / GITHUB_MEASURE_AT
}

/// A rendered file's page in the editor: `doc` fills the column up to
/// [`reading_measure`] and sits in its middle once the column is wider,
/// with equal room on both sides, as GitHub and VS Code show Markdown
/// (Juanjose, 2026-11-29: "Centred"). Notebook text cells don't use it:
/// they keep to the left, lined up with the code cells around them.
pub fn reading_page(doc: nsh_base::TextViewElement) -> View {
    view()
        .items_center()
        .child(doc.w_full().max_w(move || px(reading_measure())))
}

/// Reading text's line spacing (the Text design: 1.5).
const READING_LINE: f32 = 1.5;

/// A rendered document at reading size `body`, with its headings `heads`
/// (levels 1, 2, 3 and 4 to 6): spaced 1.5, code in the chosen code font a
/// point under the text around it (SF Mono looks a point larger than the
/// system font at the same size), following the text, never the code size.
fn reading_text(
    body: impl Fn() -> f32 + 'static,
    heads: impl Fn(f32) -> [f32; 4] + 'static,
) -> nsh_base::TextViewElement {
    let n = std::rc::Rc::new(body);
    let sizes = n.clone();
    nsh_base::text_view()
        .selection_color(text_highlight)
        .font_family(UI_FONT)
        .body_size(move || Some(n()))
        .line_spacing(|| Some(READING_LINE))
        .heading_sizes(move || Some(heads(sizes()).to_vec()))
        .code_under(|| Some(1.0))
        .code_family(|| Some(mono_family()))
}

/// Rendered documents in side panes (replies and messages, Help): reading
/// 14 at the default size, headings 17, 15, 14 and 14 (the Text design).
pub fn document_text() -> nsh_base::TextViewElement {
    reading_text(reading, |n| [n + 3.0, n + 1.0, n, n])
}

/// Rendered documents in the editor (notebook text cells, Markdown and
/// other rendered files): reading 15 at the default size, headings 22, 17,
/// 15 and 15. Callers cap the column at [`reading_measure`]: rendered files
/// through [`reading_page`], notebook text cells with a `max_w`.
pub fn editor_document_text() -> nsh_base::TextViewElement {
    reading_text(reading_doc, document_headings)
}

/// The headings (levels 1, 2, 3 and 4 to 6) of a document in the editor
/// whose text is `body`.
fn document_headings(body: f32) -> [f32; 4] {
    [body + 7.0, body + 2.0, body, body]
}

/// A heading of `level` (1 for `#`) on a Quarto page, which shows its text
/// as typed, in the code font: as large as in a rendered document (22, 17,
/// 15 and 15 at the default sizes), and always a point larger at least than
/// the code size, the size of the text around it (Q601 B).
pub fn page_heading(level: usize) -> f32 {
    page_heading_at(level, reading_doc(), code())
}

fn page_heading_at(level: usize, reading: f32, code: f32) -> f32 {
    document_headings(reading.max(code + 1.0))[level.clamp(1, 4) - 1]
}

/// Documentation beside the completion list and in the hover box: reading
/// text at the label size (13 at the default).
pub fn popup_document_text() -> nsh_base::TextViewElement {
    reading_text(label, |n| [n + 3.0, n + 1.0, n, n])
}

/// Help puts R arguments in a table. Their names and descriptions use the
/// page's reading size, like the rest of the documentation.
pub fn help_text() -> nsh_base::TextViewElement {
    use nsh_base::text_view::TextViewStyles;
    use nsh_core::element::{Style, StyleRefinement};

    document_text().text_color(palette().text).styles(|| {
        let size = reading();
        let table = Style::from(
            StyleRefinement::default()
                .text_size(px(size))
                .line_height(px((size * READING_LINE).round())),
        );
        TextViewStyles {
            table: Some(table.clone().into()),
            table_header_cell: Some(table.into()),
            ..Default::default()
        }
    })
}

pub fn tab_h() -> f32 {
    sized(20.0)
}
pub fn tab_track() -> f32 {
    sized(24.0)
}
/// A pane's tab strip.
pub fn strip() -> f32 {
    sized(29.0)
}
pub fn control_row() -> f32 {
    sized(20.0)
}
pub fn control_card() -> f32 {
    sized(26.0)
}
/// A table's row under a cell.
pub fn dense_row() -> f32 {
    sized(22.0)
}
/// A list row (the file tree).
pub fn row() -> f32 {
    sized(28.0)
}
/// A list row of two lines of small text (a job's name and its time), 41 at
/// the default size: it follows the text, as [`small`] does.
pub fn row_of_two() -> f32 {
    2.0 * (small() * INTERFACE_LINE).ceil() + 2.0 * GAP_4
}

pub const TITLE_BAR: f32 = 31.0;
/// The room above and below a project window's title bar contents, the
/// same both ways: its capsules stand 5 points clear of the panes' top line
/// (Juanjose, 2026-11-28: "leave some space between top capsule and panes
/// below"; 8 at first, then 2026-11-29: "reduce the 8-point gap to 5"), and
/// as far from the window's top (after stage 1: "move all elements on title
/// bar down to keep up/down pading same hight").
pub const TITLE_PAD: f32 = 5.0;
/// A project window's title bar, from the window's top to its panes' top
/// line: the 28-point capsules (at the default size) with `TITLE_PAD` above
/// and below, 38 in all. Larger interface sizes keep them centred in it.
pub const TITLE_AREA: f32 = 2.0 * TITLE_PAD + 28.0;
/// A project window's title-bar capsules (the device's and the projects')
/// and file tabs: a fifth taller than a control, less 2 points, 28 at the
/// default size (Juanjose after stage 2: "Increase the hight of project
/// capsules 20%, but keep up/down padding same height"; 2026-11-29:
/// "Reduce the capsule height by 2px").
pub fn title_capsule() -> f32 {
    (control_card() * 1.2).round() - 2.0
}
/// The title bar's file tabs, which stand on their own after the project's
/// capsule: as high as the capsules, as drawn (Juanjose's design for the
/// window, 2026-11-28).
pub fn title_tab_h() -> f32 {
    title_capsule()
}
/// Where the title bar's content starts, clear of the traffic lights.
pub const TITLE_BAR_LEFT: f32 = 78.0;
/// The side columns' row of icon tabs: 34 at the default size (Juanjose's
/// design for the window, 2026-11-28).
pub fn side_bar() -> f32 {
    sized(35.0)
}
/// A side column's tab track, as Xcode's (Juanjose, 2026-11-29: "use
/// xcode's style of tabs in left and right columns"): one capsule across
/// the column inside its side margins, 26 high at the default size, its
/// icon tabs sharing its width evenly.
pub fn icon_tab_h() -> f32 {
    sized(27.0)
}
/// How far the picked icon tab's inner capsule, and an icon tab's hover
/// wash, stand inside the track: the track's own padding, so the inner
/// capsule is as far from the track's ends as from its top and bottom.
pub const ICON_TAB_INSET: f32 = 2.0;
/// The narrowest an icon tab gets in its track: its icon with
/// [`TAB_PAD`] (8) on each side.
pub fn icon_tab_w() -> f32 {
    icon_large() + 2.0 * TAB_PAD
}
/// How wide the picked icon tab is drawn with its pane's name after its
/// icon (Juanjose, 2026-12-20: "在左右边栏，如果标签被激活，标签显示题目文字"),
/// in a track whose tabs have `inner` points between its insets, `count`
/// tabs in all: the least width that holds its icon, [`icon_gap`] and
/// the name (`name_w` points wide), or, when the other tabs at
/// [`icon_tab_w`] leave less, all they leave, the name cut short with an
/// ellipsis. `short_w` is the narrowest the name may be cut to (its first
/// three letters and "…", [`icon_tab_name_widths`]); with no more room
/// than that the tab shows its icon alone: `None` (more, not as much:
/// the tabs are laid out on whole points, and at just its measured width
/// the text engine cuts a letter more). The tab still takes its even
/// share when that is wider, and the others share the rest.
pub fn icon_tab_named_w(inner: f32, count: usize, name_w: f32, short_w: f32) -> Option<f32> {
    named_tab_w(inner, count, icon_tab_w(), icon_gap(), name_w, short_w)
}

/// [`icon_tab_named_w`] for an icon tab `bare` points wide at its
/// narrowest and `gap` from icon to name.
fn named_tab_w(
    inner: f32,
    count: usize,
    bare: f32,
    gap: f32,
    name_w: f32,
    short_w: f32,
) -> Option<f32> {
    let most = (inner - count.saturating_sub(1) as f32 * bare).floor();
    let named = bare + gap + name_w;
    (most > bare + gap + short_w).then(|| named.ceil().min(most))
}
/// An icon tab's name at the label size, as drawn: its whole width and the
/// width of the shortest it may be cut to, its first three letters and
/// "…" (a name of three letters or fewer is never cut).
pub fn icon_tab_name_widths(name: &str) -> (f32, f32) {
    let font = format!("{}px {}", label(), UI_FONT);
    let width = |words: &str| nsh_core::element::measure_text(&font, words).0.ceil();
    let whole = width(name);
    let short = if name.chars().count() <= 3 {
        whole
    } else {
        width(&format!("{}…", name.chars().take(3).collect::<String>()))
    };
    (whole, short.min(whole))
}
/// The row under a side column's icon tabs that names its pane and holds
/// the pane's tools, for the panes that have some: 30 at the default size,
/// as the AI's conversation row in the drawings.
pub fn pane_head() -> f32 {
    sized(31.0)
}
pub const RADIUS: f32 = 12.0;
/// The AI message box's round shell (Juanjose, 2026-12-16, choice C).
pub const AI_COMPOSER_RADIUS: f32 = 16.0;
pub const CONTROL_RADIUS: f32 = 6.0;
/// Small corners inside code and tables.
pub const CODE_RADIUS: f32 = 4.0;
pub const TAB_PAD: f32 = 8.0;
/// The widest a terminal's tab is in the Console panel's bar: a longer
/// name, such as the title a server's shell sets, is cut with an ellipsis
/// (Juanjose, 2026-12-14, Q1355, `docs/design/terminal-redesign-plan.md`).
pub const TERMINAL_TAB_MAX: f32 = 240.0;
/// The width the terminals' tabs are laid out in, wider than any bar, so
/// they keep their own width where the bar is short of room and the bar
/// can tell when they fit (Q1356).
pub const TERMINAL_TABS_SPAN: f32 = 8000.0;
/// The width of the list under the terminals' folded capsule (Q1356).
pub const TERMINAL_LIST_WIDTH: f32 = 280.0;
/// The widest a tab of the project in front is in the title bar, a longer
/// name cut with an ellipsis, as a terminal's tab (Juanjose, 2026-12-16:
/// the title bar's tabs follow the Terminal's rule, `title_tabs`).
pub const TITLE_TAB_MAX: f32 = 240.0;
/// The width of the list under the title bar's folded tabs, as the
/// terminals' list.
pub const TITLE_TABS_LIST_WIDTH: f32 = 280.0;
/// The tallest that list is: about sixteen rows, scrolled past that.
pub const TITLE_TABS_LIST_HEIGHT: f32 = 420.0;
/// A project capsule's room after its close button. (It was the gap
/// between floating panes, which meet edge to edge since Juanjose's design
/// for the window, 2026-11-28.)
pub const GAP: f32 = 3.0;
/// A project capsule's room before its picture, and Welcome's title-bar
/// buttons' room from the window's right. (It was the room around the
/// floating panes.)
pub const EDGE: f32 = 7.0;
pub const GAP_2: f32 = 2.0;
pub const GAP_4: f32 = 4.0;
pub const GAP_6: f32 = 6.0;
pub const GAP_8: f32 = 8.0;
pub const GAP_12: f32 = 12.0;
/// The room between a Guide step's parts: its numbers, figures and tables
/// (Juanjose, 2026-12-14, Q1335, `docs/design/guide-calm-plan.md`).
pub const GAP_16: f32 = 16.0;
/// The room above and below the Console input's lines: its drawn box is
/// 36 points around a 20-point line (`plan-page.html`'s `.cin`).
pub const INPUT_PAD_Y: f32 = 7.0;
pub const PANE_PAD_X: f32 = 12.0;
pub const PANE_PAD_Y: f32 = 8.0;
/// The AI pane's conversation and its message box sit this far from the
/// pane's sides, so long answers have room to breathe (Juanjose,
/// 2026-12-15, Q1382: "A 20 点"); every other pane keeps [`PANE_PAD_X`].
pub const AI_PAD_X: f32 = 20.0;
/// The width of a card that asks a question and stops the window (closing
/// a file, trusting a folder, quitting, saving a linked file, starting an
/// analysis again). Forms and the folder chooser are wider
/// (`docs/decisions/look.md`, card widths).
pub const CARD_WIDTH: f32 = 380.0;
/// The width of a card that is a form: one with fields, choices or a list
/// to fill in (project settings, import, keeping a session, an archive's
/// tables, Git's squash and reorder, Welcome's dialogs). The
/// shortest forms are 520; the folder chooser is 720.
pub const CARD_FORM_WIDTH: f32 = 560.0;
/// The room inside the edge of every card over a window, questions and
/// forms alike; only the daemon log's card has less.
pub const CARD_PAD: f32 = 20.0;
/// Icon sizes are roles that follow General's Interface size `n`, like
/// text: an icon is the size of the text beside it, in whole points, never
/// under 10 (`docs/design/look-refresh-plan.md`, Icons; Juanjose, 2026-11-26).
/// The tick inside a checkbox: n − 4 (10 at the default).
pub fn icon_tick() -> f32 {
    (ui_size() - 4.0).max(LEAST_TEXT)
}
/// Chevrons, close crosses, icons beside small text: n − 2 (12).
pub fn icon_small() -> f32 {
    (ui_size() - 2.0).max(LEAST_TEXT)
}
/// The running mark in the Console's prompt mark, where the busy dot
/// stood: the code size − 5 (9 at the default code size 14; Juanjose,
/// 2026-12-07, Q926), never smaller than the dot it replaced.
pub fn icon_prompt() -> f32 {
    (code() - 5.0).max(BUSY_DOT)
}
/// The status dot ([`dot`]: connection and kernel state, the Kernels
/// list); while something starts, connects or works, the running mark at
/// its size takes its place (`look::motion::running_dot`; Juanjose,
/// 2026-12-18).
pub const BUSY_DOT: f32 = 7.0;
/// Every icon beside body or label text: bars, menus, buttons, rows, file
/// pictures in tabs and capsules: n (14).
pub fn icon() -> f32 {
    ui_size()
}
/// The title bar's buttons (no label beside them): n + 2 (16).
pub fn icon_large() -> f32 {
    ui_size() + 2.0
}
/// Agent cards and the project-icon picker: n + 10 (24).
pub fn icon_card() -> f32 {
    ui_size() + 10.0
}
/// The mark of an empty page or pane: n + 22 (36).
pub fn icon_empty() -> f32 {
    ui_size() + 22.0
}
/// Between an icon and its label: three sevenths of n (6 at the default,
/// 5 at 12, 8 at 18).
pub fn icon_gap() -> f32 {
    (ui_size() * 3.0 / 7.0).round()
}
/// A control icon's line at `size` points: the interface text's stem
/// rounded to half a point, 1 at Interface sizes 12 to 14 and 1.5 from 15
/// to 18, the same at every size; a line icon at the card or empty size
/// takes 1.5 and 2 so it doesn't look spindly.
pub fn icon_line(size: f32) -> f32 {
    icon_line_at(size, ui_size())
}

/// [`icon_line`] at Interface size `n`.
pub fn icon_line_at(size: f32, n: f32) -> f32 {
    if size >= n + 22.0 {
        2.0
    } else if size >= n + 10.0 {
        1.5
    } else if n <= 14.0 {
        1.0
    } else {
        1.5
    }
}
/// Hover tints, as a percentage of the text colour.
pub const ROW_HOVER: f32 = 6.0;
/// A row in a pane's list pointed at (the Data Explorer's columns).
pub const LIST_HOVER: f32 = 7.0;
pub const BUTTON_HOVER: f32 = 8.0;
/// How far in from its edge a wide table ([`wide`]) fades out where more of it
/// lies beyond (Juanjose, 2026-12-23): under half its narrowest column.
pub const TABLE_FADE: f32 = 28.0;
/// The widest a plot shows under a cell.
pub const PLOT_MAX_WIDTH: f32 = 720.0;
/// Outputs taller than this scroll under their cell.
pub const OUTPUT_MAX_HEIGHT: f32 = 480.0;
/// A web page under a cell.
pub const PAGE_HEIGHT: f32 = 420.0;

/// The interface font, the Mac's, through AppKit's system-font route
/// (`systemFontOfSize:weight:`), which brings its optical sizes, Apple's
/// letter spacing and every weight.
pub const UI_FONT: &str = "system-ui";
/// The code font: SF Mono, through `monospacedSystemFontOfSize:weight:`.
pub const MONO_FONT: &str = "ui-monospace";

#[cfg(test)]
mod see_through_tests {
    use super::{GLASS_A, GlassMix, WALL_A, glass_mix};

    /// Finder's sidebar at the default is today's glass exactly; 0 is Glass
    /// off's solid; 100 is the most see-through; each step between moves
    /// one way only.
    #[test]
    fn the_default_is_todays_glass_and_the_ends_are_solid_and_clearest() {
        assert_eq!(
            glass_mix(50),
            GlassMix {
                solid: 0.0,
                material: 1.0,
                wall: 166.0 / 255.0,
                glass: 0.62,
            }
        );
        assert_eq!(
            glass_mix(0),
            GlassMix {
                solid: 1.0,
                material: 1.0,
                wall: 1.0,
                glass: 1.0,
            }
        );
        let clearest = glass_mix(100);
        assert_eq!((clearest.solid, clearest.material), (0.0, 0.0));
        assert!(clearest.wall < WALL_A && clearest.glass < GLASS_A);
        assert!(clearest.wall > 0.0 && clearest.glass > 0.0, "never bare");
        assert_eq!(glass_mix(255), clearest, "above 100 is 100");
        for level in 0..100u8 {
            let (a, b) = (glass_mix(level), glass_mix(level + 1));
            assert!(b.solid <= a.solid && b.material <= a.material, "{level}");
            assert!(b.wall <= a.wall && b.glass <= a.glass, "{level}");
        }
    }

    /// At every See-through setting, in Light and Dark, muted text keeps
    /// the contrast measured at the clear end (a4bf6e8e, a55e71ba: at a
    /// third each it fell to 1.3:1): no setting is clearer than the end,
    /// where the window's colour covers three quarters of the blur
    /// (`docs/decisions/look.md`). Every level a setting can hold is
    /// tried, a complete check.
    #[test]
    fn no_setting_is_clearer_than_the_measured_end() {
        use super::{GLASS_CLEAR, WALL_CLEAR};
        let covers = |m: GlassMix| 1.0 - (1.0 - m.wall) * (1.0 - m.glass);
        let end = glass_mix(crate::settings::SEE_THROUGH_MOST);
        assert_eq!((end.wall, end.glass), (WALL_CLEAR, GLASS_CLEAR));
        assert_eq!(covers(end), 0.75);
        for level in 0..=u8::MAX {
            let m = glass_mix(level);
            assert!(
                m.wall >= WALL_CLEAR && m.glass >= GLASS_CLEAR,
                "{level}: {m:?}"
            );
            assert!(covers(m) >= covers(end), "{level}: {m:?}");
            assert!((0.0..=1.0).contains(&m.solid) && (0.0..=1.0).contains(&m.material));
        }
    }
}

/// WCAG's relative luminance and contrast: the tests that check a colour
/// reads on another, and the words on the Mac's accent ([`on_accent`]).
pub(crate) mod contrast {
    use nsh_core::prelude::Hsla;

    /// `c`'s relative luminance, 0 (black) to 1 (white).
    pub fn luminance(c: Hsla) -> f64 {
        let c = c.to_rgb();
        let lin = |v: f32| {
            let v = f64::from(v);
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
    }

    /// The contrast between `a` and `b`, 1 to 21.
    pub fn contrast(a: Hsla, b: Hsla) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

#[cfg(test)]
mod line_tests {
    use super::contrast::{contrast, luminance};
    use super::{HAIRLINE, Palette, over};

    /// Lines are half a point and see-through, the Mac's own separator
    /// (Juanjose, 2026-12-16, A): they show on every surface, about 1.25:1
    /// on white and the side columns in Light, as faint as Finder's, and
    /// 1.4:1 or more in Dark, where they are always lighter than what they
    /// sit on, never the groove Kit's #262626 was (2026-12-08, Q964). A
    /// field's and a plain button's edge keeps the line of 2026-12-08:
    /// about 1.7:1 on white and 1.5:1 on the editor.
    #[test]
    fn lines_show_on_every_surface() {
        let p = Palette::new(false);
        let line = p.line;
        let edge = p.control_edge;
        for (name, line, surface, least) in [
            ("light on white", line.light, p.content.light, 1.2),
            (
                "light on the side columns",
                line.light,
                p.sidebar.light,
                1.2,
            ),
            ("dark on the editor", line.dark, p.content.dark, 1.4),
            ("dark on the side columns", line.dark, p.sidebar.dark, 1.4),
            ("dark on what floats", line.dark, p.float.dark, 1.4),
            (
                "a field's edge, light on white",
                edge.light,
                p.content.light,
                1.6,
            ),
            (
                "a field's edge, dark on the editor",
                edge.dark,
                p.content.dark,
                1.5,
            ),
            (
                "a field's edge, dark on what floats",
                edge.dark,
                p.float.dark,
                1.3,
            ),
        ] {
            let shown = over(line, surface);
            let ratio = contrast(shown, surface);
            assert!(ratio >= least, "{name}: {ratio:.2}:1");
            if name.contains("dark") {
                assert!(luminance(shown) > luminance(surface), "{name}: a groove");
            }
        }
        assert_eq!(p.float_edge.light, line.light);
        assert_eq!(p.float_edge.dark, line.dark);
        // The Mac's separator: black at 10%, white at 12%.
        assert_eq!(
            (super::LINE, super::LINE_A),
            ((0x000000, 0xFFFFFF), (0.10, 0.12))
        );
        assert!(contrast(over(line.light, p.content.light), p.content.light) < 1.4);
        assert_eq!(HAIRLINE, 0.5);
    }
}

#[cfg(test)]
mod focus_ring_tests {
    use super::contrast::contrast;
    use super::{FOCUS_RING, FOCUS_RING_GAP, Palette, focus_ring_color, over};

    /// The one focus ring reads at 4.4:1 or more against every surface it
    /// sits on, in Light and Dark, with and without Glass (Juanjose,
    /// 2026-12-18, Q1495 A: KokonutUI's 2-point ring with a 2-point gap,
    /// grey; 4.4 to 4.8:1 in Light, 4.5 to 7.6:1 in Dark as measured for
    /// the plan); a focus ring needs 3:1.
    #[test]
    fn the_focus_ring_shows_on_every_surface() {
        let ring = focus_ring_color();
        for glass in [false, true] {
            let p = Palette::new(glass);
            for (name, ring, surface) in [
                ("light on white", ring.light, p.content.light),
                ("light on the side columns", ring.light, p.sidebar.light),
                ("light on a panel", ring.light, p.panel.light),
                ("light on a chunk", ring.light, p.chunk.light),
                ("dark on the editor", ring.dark, p.content.dark),
                ("dark on the side columns", ring.dark, p.sidebar.dark),
                ("dark on what floats", ring.dark, p.float.dark),
                ("dark on a chunk", ring.dark, p.chunk.dark),
            ] {
                let ratio = contrast(over(ring, surface), surface);
                assert!(ratio >= 4.4, "{glass} {name}: {ratio:.2}:1");
            }
        }
        assert_eq!((FOCUS_RING, FOCUS_RING_GAP), (2.0, 2.0));
    }
}

#[cfg(test)]
mod ai_column_tests {
    use super::contrast::{contrast, luminance};
    use super::{Palette, hex, over};
    use nsh_core::prelude::Hsla;

    fn grey(c: Hsla) -> u32 {
        let v = (c.to_rgb().r * 255.0).round() as u32;
        v << 16 | v << 8 | v
    }

    /// The AI pane lies on the right column's own background (Juanjose,
    /// 2026-12-19, withdrawing Q1467's plain page): AppKit's opaque
    /// sidebar with Glass off, in front and behind, and Finder's sidebar
    /// material with Glass on, measured over the desktop the same day
    /// (#E6E6E6 in Light, #434343 in Dark). What KokonutUI draws a step
    /// off its page (your bubble, a ghost button pointed at and pressed,
    /// the steps' thread) is that step over its page exactly, and shows
    /// the same step off each of these; the words read on each at least as
    /// well as the left column's own grey words, and the quiet ones (what
    /// a step acts on) above 2:1, as macOS's own tertiary labels.
    #[test]
    fn the_ai_pane_reads_on_the_side_columns() {
        let p = Palette::new(false);
        let ai = p.ai;
        for (name, step, light, dark) in [
            ("bubble", ai.bubble, 0xF5F5F5, 0x262626),
            ("ghost pointed at", ai.ghost_hover, 0xF5F5F5, 0x262626),
            ("ghost pressed", ai.ghost_pressed, 0xE5E5E5, 0x404040),
            ("thread", ai.thread, 0xE5E5E5, 0x404040),
        ] {
            assert_eq!(grey(over(step.light, hex(0xFFFFFF))), light, "{name}");
            assert_eq!(grey(over(step.dark, hex(0x0A0A0A))), dark, "{name}");
        }
        let column = [
            ("light, in front", p.sidebar.light, false),
            ("light, behind", p.sidebar_behind.light, false),
            ("light, glass", hex(0xE6E6E6), false),
            ("dark, in front", p.sidebar.dark, true),
            ("dark, behind", p.sidebar_behind.dark, true),
            ("dark, glass", hex(0x434343), true),
        ];
        for (name, under, dark) in column {
            let pick = |c: super::AdaptiveColor| if dark { c.dark } else { c.light };
            let off = |c| contrast(over(pick(c), under), under);
            let (one, two) = if dark { (1.3, 1.8) } else { (1.08, 1.2) };
            for (part, step, least) in [
                ("bubble", ai.bubble, one),
                ("ghost pointed at", ai.ghost_hover, one),
                ("ghost pressed", ai.ghost_pressed, two),
                ("thread", ai.thread, two),
            ] {
                let ratio = off(step);
                assert!(ratio >= least, "{part}, {name}: {ratio:.2}:1");
                if dark {
                    let shown = over(pick(step), under);
                    assert!(luminance(shown) > luminance(under), "{part}, {name}");
                }
            }
            let words = |c| contrast(pick(c), under);
            assert!(words(ai.strong) >= 9.0, "strong, {name}");
            assert!(words(ai.mid) >= words(p.muted), "mid, {name}");
            assert!(words(ai.quiet) >= 2.0, "quiet, {name}");
        }
    }
}

#[cfg(test)]
mod float_tests {
    use super::Palette;
    use super::contrast::{contrast, luminance};

    /// Dark's floating surface is a step lighter than the middle column it
    /// floats over, as the look refresh asked (question 8), where #1C1C1C
    /// had become a shade darker than the editor's #1E1E1E once the columns
    /// took Finder's colours; muted text on it still reads, and Light stays
    /// white (Juanjose, 2026-12-08, Q960).
    #[test]
    fn darks_floating_surface_is_a_step_lighter_than_the_editor() {
        for glass in [false, true] {
            let p = Palette::new(glass);
            let (float, editor) = (p.float.dark, p.content.dark);
            assert!(luminance(float) > luminance(editor), "{glass}");
            let step = contrast(float, editor);
            assert!(step >= 1.15, "{glass}: {step:.2}:1");
            let muted = contrast(p.muted.dark, float);
            assert!(muted >= 4.5, "{glass}: muted {muted:.2}:1");
            assert_eq!(p.float.light, p.content.light, "Light stays white");
        }
    }
}

#[cfg(test)]
mod red_button_tests {
    use super::contrast::contrast;
    use super::{DANGER_HOVER, DANGER_PRESSED, danger_fill, danger_fill_at, danger_text};

    /// A red button's label reads in both appearances (d0fa8dcd: dark
    /// mode's light red couldn't carry its label). White on the buttons'
    /// own deeper red reaches 4.5:1, the error colour of text kept as it is
    /// (Juanjose, 2026-12-05).
    #[test]
    fn a_red_buttons_label_reads_in_both_appearances() {
        let (fill, label) = (danger_fill(), danger_text());
        for (name, fill, label) in [
            ("light", fill.light, label.light),
            ("dark", fill.dark, label.dark),
        ] {
            let ratio = contrast(label, fill);
            assert!(ratio >= 4.5, "{name}: {ratio:.2}:1");
        }
    }

    /// A red button darkens under the pointer and while pressed, black at
    /// 8% and 16% over its red, so its white label keeps about 5.6:1
    /// (5.55) and 6.4:1, more the further it darkens (Juanjose,
    /// 2026-12-08, Q963); fading to 90%, as it did, dropped the label to
    /// 4.3:1 on a white card.
    #[test]
    fn a_red_button_darkens_and_its_label_reads_better() {
        let label = danger_text().light;
        let rest = contrast(label, danger_fill().light);
        let hover = contrast(label, danger_fill_at(DANGER_HOVER).light);
        let pressed = contrast(label, danger_fill_at(DANGER_PRESSED).light);
        assert!(hover >= 5.5, "pointed at: {hover:.2}:1");
        assert!(pressed >= 6.3, "pressed: {pressed:.2}:1");
        assert!(
            rest < hover && hover < pressed,
            "{rest:.2} {hover:.2} {pressed:.2}"
        );
        // One red in both appearances, so Dark's are the same.
        assert_eq!(
            danger_fill_at(DANGER_PRESSED).light,
            danger_fill_at(DANGER_PRESSED).dark
        );
    }
}

#[cfg(test)]
mod button_tests {
    use super::contrast::luminance;
    use super::{Palette, over, plain_fill, plain_fill_hover, plain_fill_pressed};

    /// A plain button is filled and answers the pointer and a press, each a
    /// step further from its fill in both appearances (Juanjose,
    /// 2026-12-08, Q963; KokonutUI's white, zinc-50 and zinc-100 since
    /// 2026-12-18, Q1491 A), over each surface it sits on in Dark.
    #[test]
    fn a_plain_button_steps_away_from_its_fill() {
        let (rest, hover, pressed) = (plain_fill(), plain_fill_hover(), plain_fill_pressed());
        // Light darkens toward the text, Dark lightens toward it.
        let l = |c| luminance(c);
        assert!(l(rest.light) > l(hover.light) && l(hover.light) > l(pressed.light));
        let p = Palette::new(false);
        for under in [p.float.dark, p.content.dark, p.sidebar.dark] {
            let (r, h, d) = (
                over(rest.dark, under),
                over(hover.dark, under),
                over(pressed.dark, under),
            );
            assert!(l(r) < l(h) && l(h) < l(d));
        }
    }

    /// In Dark a plain button is a step lighter than the card it sits on,
    /// raised rather than a slot, and its label keeps at least 4.5:1 at
    /// rest, pointed at and pressed, in both appearances (Juanjose,
    /// 2026-12-08, Q999).
    #[test]
    fn a_plain_button_is_raised_on_a_card_and_its_label_reads() {
        use super::contrast::contrast;
        let p = Palette::new(false);
        let card = p.float.dark;
        let rest = over(plain_fill().dark, card);
        assert!(luminance(rest) > luminance(card), "a slot in Dark");
        let step = contrast(rest, card);
        assert!(step >= 1.1, "not a step lighter: {step:.2}:1");
        for (state, fill) in [
            ("at rest", plain_fill()),
            ("pointed at", plain_fill_hover()),
            ("pressed", plain_fill_pressed()),
        ] {
            for (name, label, fill) in [
                ("light", p.text.light, over(fill.light, p.content.light)),
                ("dark", p.text.dark, over(fill.dark, card)),
            ] {
                let ratio = contrast(label, fill);
                assert!(ratio >= 4.5, "{state}, {name}: {ratio:.2}:1");
            }
        }
    }

    /// The main button's words read on the ink at rest, pointed at and
    /// pressed, in both appearances (Q1491 A): what shows where the Mac
    /// gives no theme colour.
    #[test]
    fn the_main_buttons_words_read_on_the_ink() {
        use super::contrast::contrast;
        let p = Palette::new(false);
        let words = super::on_accent();
        let ink = super::accent();
        for (name, fill, label) in [
            ("light", ink.light, words.light),
            ("light pointed at", p.ai.ink_hover.light, words.light),
            ("light pressed", p.ai.ink_pressed.light, words.light),
            ("dark", ink.dark, words.dark),
            ("dark pointed at", p.ai.ink_hover.dark, words.dark),
            ("dark pressed", p.ai.ink_pressed.dark, words.dark),
        ] {
            let ratio = contrast(label, fill);
            assert!(ratio >= 4.5, "{name}: {ratio:.2}:1");
        }
    }

    /// Every theme colour of System Settings → Appearance, as AppKit gives
    /// it in Light and Dark (`MAC_ACCENTS`), with its words at
    /// `WORDS_CONTRAST` or more at rest, pointed at and pressed; a colour
    /// only deepened where white would read below it, and only as far as
    /// it must. `--nocapture` prints the table the report gives.
    #[test]
    fn words_read_on_every_mac_theme_colour() {
        use super::contrast::contrast;
        use super::{
            MARK_CONTRAST, WHITE_WORDS_FROM, WORDS_CONTRAST, away_from_words, hex, mark_ground,
            on_page, over, readable, rgb_hex, words_on,
        };
        let p = Palette::new(false);
        let white = hex(0xFFFFFF);
        println!(
            "colour | look | Mac | drawn | words | rest | pointed | pressed | white knob | on page | mark | mark on ground | mark on page"
        );
        // The ground is the darkest surface a mark shows on, in Light.
        let ground = mark_ground();
        let surfaces = [
            ("page", p.content.light),
            ("title bar", p.wall.light),
            ("side column", p.sidebar.light),
            ("side column behind", p.sidebar_behind.light),
            ("chunk", p.chunk.light),
            (
                "capsule on the title bar",
                over(p.cap_bg.light, p.wall.light),
            ),
            (
                "capsule on a side column",
                over(p.cap_bg.light, p.sidebar.light),
            ),
        ];
        for (name, surface) in surfaces {
            assert!(
                contrast(surface, hex(0x000000)) >= contrast(ground.light, hex(0x000000)),
                "{name} #{:06X} is darker than the ground",
                rgb_hex(surface)
            );
        }
        assert_eq!(rgb_hex(ground.light), 0xE9E9E9);
        assert_eq!(ground.dark, p.content.dark);
        for (name, light, dark) in super::MAC_ACCENTS {
            for (look, mac, page) in [
                ("Light", hex(light), p.content.light),
                ("Dark", hex(dark), p.content.dark),
            ] {
                let drawn = readable(mac);
                let words = words_on(drawn);
                let [rest, pointed, pressed] = [
                    drawn,
                    away_from_words(drawn, false),
                    away_from_words(drawn, true),
                ]
                .map(|fill| contrast(words, fill));
                for (state, ratio) in [("rest", rest), ("pointed", pointed), ("pressed", pressed)] {
                    assert!(
                        ratio >= WORDS_CONTRAST,
                        "{name} {look} {state}: {ratio:.2}:1"
                    );
                }
                let w = contrast(white, mac);
                if w >= WORDS_CONTRAST || w < WHITE_WORDS_FROM {
                    assert_eq!(drawn, mac, "{name} {look} changed");
                } else {
                    let just = contrast(white, drawn);
                    assert!(just < WORDS_CONTRAST + 0.15, "{name} {look}: {just:.2}");
                }
                // A mark keeps 3:1 on the darkest surface, deepened only as
                // far as it must, and only in Light: Dark's all reach it.
                let floor = if look == "Light" {
                    ground.light
                } else {
                    ground.dark
                };
                let mark = on_page(drawn, floor);
                let on = contrast(mark, floor);
                assert!(on >= MARK_CONTRAST, "{name} {look} mark: {on:.2}:1");
                if contrast(drawn, floor) >= MARK_CONTRAST {
                    assert_eq!(mark, drawn, "{name} {look} mark changed");
                } else {
                    assert_eq!(look, "Light", "{name}: Dark's mark changed");
                    assert!(on < MARK_CONTRAST + 0.15, "{name} {look} mark: {on:.2}");
                }
                println!(
                    "{name} | {look} | #{:06X} | #{:06X} | {} | {rest:.2} | {pointed:.2} | {pressed:.2} | {:.2} | {:.2} | #{:06X} | {on:.2} | {:.2}",
                    rgb_hex(mac),
                    rgb_hex(drawn),
                    if words == white { "white" } else { "ink" },
                    contrast(white, drawn),
                    contrast(drawn, page),
                    rgb_hex(mark),
                    contrast(mark, page),
                );
            }
        }
    }
}

#[cfg(test)]
mod icon_role_tests {
    use super::icon_line_at;

    /// One line at every size: 1 point at Interface 12 to 14, 1.5 from 15
    /// to 18; card and empty sizes 1.5 and 2.
    #[test]
    fn icons_have_one_line_by_interface_size() {
        for n in [12.0, 13.0, 14.0] {
            for size in [n - 2.0, n, n + 2.0] {
                assert_eq!(icon_line_at(size, n), 1.0, "{size} at {n}");
            }
        }
        for n in [15.0, 16.0, 18.0] {
            assert_eq!(icon_line_at(n, n), 1.5, "{n}");
        }
        assert_eq!(icon_line_at(24.0, 14.0), 1.5);
        assert_eq!(icon_line_at(36.0, 14.0), 2.0);
    }
}

#[cfg(test)]
mod bar_tests {
    use super::bar_share;
    use proptest::prelude::*;

    /// A thin bar counts what is done: 4 of 12 while sample 5 is counted
    /// is a third, nothing before the first is done, never past full.
    #[test]
    fn a_bar_is_the_share_done() {
        assert_eq!(bar_share(4, 12), Some(1.0 / 3.0));
        assert_eq!(bar_share(9, 14), Some(9.0 / 14.0));
        assert_eq!(bar_share(12, 12), Some(1.0));
        assert_eq!(bar_share(0, 12), None);
        assert_eq!(bar_share(3, 0), None);
        assert_eq!(bar_share(15, 12), Some(1.0));
    }

    proptest! {
        #[test]
        fn a_bar_stays_between_empty_and_full(done in any::<u64>(), total in any::<u64>()) {
            match bar_share(done, total) {
                Some(share) => prop_assert!(share > 0.0 && share <= 1.0, "{share}"),
                None => prop_assert!(done == 0 || total == 0),
            }
        }
    }
}

#[cfg(test)]
mod page_heading_tests {
    use super::page_heading_at;

    #[test]
    fn a_heading_is_as_in_a_rendered_document_and_larger_than_its_text() {
        let at =
            |reading: f32, code: f32| [1, 2, 3, 4, 6].map(|l| page_heading_at(l, reading, code));
        // The Text design's sizes at the defaults: reading 15, code 14.
        assert_eq!(at(15.0, 14.0), [22.0, 17.0, 15.0, 15.0, 15.0]);
        // With a larger Interface size, as large as the reading text says.
        assert_eq!(at(19.0, 14.0), [26.0, 21.0, 19.0, 19.0, 19.0]);
        // With a larger Code size, larger than the text around it.
        assert_eq!(at(15.0, 24.0), [32.0, 27.0, 25.0, 25.0, 25.0]);
    }
}

#[cfg(test)]
mod reading_measure_tests {
    use super::reading_measure_at;

    /// GitHub's 980 at the default reading size 15 (Interface 14), moving
    /// with the size: 849⅓ at Interface 12, 1241⅓ at 18. At a 13-inch
    /// MacBook Air's 1470 points, the middle column's 726 holds 678 of
    /// text, under the cap, so lines fill it (Juanjose, 2026-11-29).
    #[test]
    fn reading_lines_stop_at_githubs_width_scaled_by_the_size() {
        assert_eq!(reading_measure_at(15.0), 980.0);
        for (reading, cap) in [(13.0, 849.333), (16.0, 1045.333), (19.0, 1241.333)] {
            let got = reading_measure_at(reading);
            assert!((got - cap).abs() < 0.01, "{got} at {reading}");
        }
        assert!(726.0 - 48.0 < reading_measure_at(15.0));
    }
}

#[cfg(test)]
mod text_role_tests {
    use super::{Role, at_size};

    #[test]
    fn the_scale_is_the_text_designs() {
        // (page title, title, body, reading, label, small, group heading,
        // caption, badge), from `plan-page.html`'s Text table and its
        // "How it scales".
        let table = [
            (12.0, [24.0, 15.0, 12.0, 12.0, 11.0, 10.0, 10.0, 10.0, 10.0]),
            (14.0, [26.0, 17.0, 14.0, 14.0, 13.0, 12.0, 12.0, 12.0, 10.0]),
            (18.0, [30.0, 21.0, 18.0, 18.0, 17.0, 16.0, 16.0, 16.0, 10.0]),
        ];
        for (n, sizes) in table {
            for (role, size) in Role::ALL.into_iter().zip(sizes) {
                assert_eq!(role.at(n), size, "{role:?} at {n}");
            }
        }
        for n in 12..=18 {
            for role in Role::ALL {
                assert!(role.at(n as f32) >= 10.0, "{role:?} at {n} is under 10");
            }
        }
    }

    #[test]
    fn heights_are_a_point_shorter_at_the_new_default() {
        // Row 27, strip 28, tab 19, track 23, capsule 25, dense row 21 at
        // 14; today's at 15.
        for (base, at14) in [
            (28.0, 27.0),
            (29.0, 28.0),
            (20.0, 19.0),
            (24.0, 23.0),
            (26.0, 25.0),
            (22.0, 21.0),
        ] {
            assert_eq!(at_size(base, 14.0), at14);
            assert_eq!(at_size(base, 15.0), base);
            assert_eq!(at_size(base, 18.0), base + 3.0);
        }
    }
}

// ---- Colours -----------------------------------------------------------

/// KokonutUI's ink, light and dark: near-black in Light and white in Dark,
/// the accent where the Mac gives none ([`accent`]; it was the accent
/// everywhere from 2026-12-18, Q1490 A, Q1500 A, Q1501 A; navy until
/// then). Work is green (`Palette::running`); `docs/decisions/look.md`.
pub const ACCENT: (u32, u32) = (0x171717, 0xFFFFFF);

/// Sandhill's own theme colour, given while the Mac's is Multicolor: the
/// crane icon's navy, with its lighter blue in Dark, the accent until
/// 2026-12-18 (Juanjose, 2026-12-20, Q1536). AppKit would give Blue's to
/// an app that names none; the Mac host gives this one instead
/// (`nsh_platform_macos::set_app_accent_color`).
pub const MULTICOLOR_ACCENT: (u32, u32) = (0x142844, 0x8DACD5);

/// The theme colours one can pick in System Settings → Appearance, as the
/// Mac gives them to Sandhill: `NSColor.controlAccentColor` drawn in Aqua
/// and in DarkAqua, read on macOS 27.2.1 with each picked for that one
/// program by the `-AppleAccentColor` launch argument (no setting changed;
/// 2026-12-20); Multicolor, Sandhill's own ([`MULTICOLOR_ACCENT`]). For the
/// check aid's `accent` and the contrast tests.
pub const MAC_ACCENTS: [(&str, u32, u32); 9] = [
    ("multicolor", MULTICOLOR_ACCENT.0, MULTICOLOR_ACCENT.1),
    ("blue", 0x007AFF, 0x007AFF),
    ("purple", 0x953D96, 0xA550A7),
    ("pink", 0xF74F9E, 0xF74F9E),
    ("red", 0xE0383E, 0xFF5257),
    ("orange", 0xF7821B, 0xF7821B),
    ("yellow", 0xFFC726, 0xFFC600),
    ("green", 0x62BA46, 0x62BA46),
    ("graphite", 0x989898, 0x8C8C8C),
];

#[cfg(not(test))]
thread_local! {
    /// The check aid's theme colour in place of the Mac's (`accent NAME`):
    /// `Some(None)` draws as if the Mac gave none (the ink).
    static SHOWN_ACCENT: Signal<Option<Option<AdaptiveColor>>> =
        Owner::detached().run(|| signal(None));
}

/// The check aid's theme colour in place of the Mac's ([`SHOWN_ACCENT`]);
/// `None` puts the Mac's back.
#[cfg(not(test))]
pub fn show_accent(shown: Option<Option<AdaptiveColor>>) {
    SHOWN_ACCENT.with(|s| s.set(shown));
}

/// Unit tests have no reactive store and never run the check aid.
#[cfg(test)]
pub fn show_accent(_shown: Option<Option<AdaptiveColor>>) {}

/// The theme colour picked in System Settings → Appearance, in its light
/// and dark shade (or the check aid's in its place); `None` where there is
/// none (a unit test, a test's surface that gives none). Read in a
/// closure, what reads it follows a change at once.
pub fn system_accent() -> Option<AdaptiveColor> {
    // Outside the app's engine (a test's own thread, before the window)
    // there is no Mac colour and no reactive store to read: the ink.
    try_os()?;
    #[cfg(not(test))]
    if let Some(shown) = SHOWN_ACCENT.with(|s| s.get()) {
        return shown;
    }
    accent_color()
}

/// White's contrast at or above which words on a shade of the Mac's
/// accent are white (the shade deepened until they read at
/// [`WORDS_CONTRAST`]); below it they are the ink, which reads at 7:1 or
/// more there. 3:1 is what large words need, so white goes on the
/// colours the Mac itself puts white words on (blue, purple, pink, red)
/// and the ink on the light ones (orange, yellow, green, graphite in
/// Light).
pub const WHITE_WORDS_FROM: f64 = 3.0;

/// The contrast words on the accent keep, at rest, pointed at and pressed
/// (the main button's words, a ticked box's tick).
pub const WORDS_CONTRAST: f64 = 4.5;

/// The accent (Juanjose, 2026-12-20: "改成跟着这个设置变", the theme colour
/// of System Settings → Appearance): the Mac's, each shade as
/// [`readable`] makes it, or the ink where the Mac gives none; what is
/// on, ticked, picked or selected, the main button, lines, frames, marks
/// and the focus ring take it. Read it in a closure (`.bg(look::accent)`)
/// so a colour picked while Sandhill is open reaches what shows at once.
pub fn accent() -> AdaptiveColor {
    match system_accent() {
        Some(a) => AdaptiveColor::new(readable(a.light), readable(a.dark)),
        None => both(ACCENT.0, ACCENT.1),
    }
}

/// [`accent`] at `alpha` (selection tints).
pub fn accent_a(alpha: f32) -> AdaptiveColor {
    accent().opacity(alpha)
}

/// The contrast a mark in the accent keeps against what it sits on: a
/// line, an edge, a dot, a ring, the focus ring (3:1, what shapes need).
pub const MARK_CONTRAST: f64 = 3.0;

/// What a mark is measured against ([`accent_mark`]): in Light the darkest
/// surface a focus ring shows on, the side column's tab strip (`cap_bg`
/// over Finder's sidebar with Glass off, `#E9E9E9`; darker than the title
/// bar's `#F8F8F8` and a side column behind other windows, `#ECECEC`;
/// Juanjose, 2026-12-20); in Dark the page, `#1E1E1E`.
pub fn mark_ground() -> AdaptiveColor {
    let p = Palette::new(false);
    AdaptiveColor::new(over(p.cap_bg.light, p.sidebar.light), p.content.dark)
}

/// The accent drawn as a mark (the focus ring, a picked edge, a dot, a
/// ring's arc, a line; Juanjose, 2026-12-20): [`accent`]'s hue, each
/// shade deepened toward black in Light (lightened in Dark) a step at a
/// time until it reaches [`MARK_CONTRAST`] against [`mark_ground`], as
/// words on it are ([`readable`]). Yellow's `#FFC726` becomes `#A48019`
/// in Light; Dark's shades all reach it as they are. Fills that carry
/// words (buttons, a ticked box, an on switch) stay [`accent`].
pub fn accent_mark() -> AdaptiveColor {
    let a = accent();
    let ground = mark_ground();
    AdaptiveColor::new(on_page(a.light, ground.light), on_page(a.dark, ground.dark))
}

/// [`accent_mark`] at `alpha`.
pub fn accent_mark_a(alpha: f32) -> AdaptiveColor {
    accent_mark().opacity(alpha)
}

/// `shade` as it is where it reaches [`MARK_CONTRAST`] against `page`;
/// otherwise moved away from the page (toward black on a light one,
/// white on a dark one) in steps of half a percent until it does.
pub fn on_page(shade: Hsla, page: Hsla) -> Hsla {
    use contrast::contrast;
    if contrast(shade, page) >= MARK_CONTRAST {
        return shade;
    }
    let toward = if contrast::luminance(page) > 0.5 {
        hex(0x000000)
    } else {
        hex(0xFFFFFF)
    };
    (1..=200)
        .map(|step| over(toward.alpha(step as f32 / 200.0), shade))
        .find(|moved| contrast(*moved, page) >= MARK_CONTRAST)
        .unwrap_or(toward)
}

/// One shade of the Mac's accent as Sandhill draws it: as it is, unless
/// white words would read on it only between [`WHITE_WORDS_FROM`] and
/// [`WORDS_CONTRAST`]; then deepened toward black, a step at a time, until
/// they read at [`WORDS_CONTRAST`] (Blue's `#007AFF` becomes `#0072EE`), as
/// the red button's fill is ([`danger_fill`]).
pub fn readable(shade: Hsla) -> Hsla {
    use contrast::contrast;
    let white = hex(0xFFFFFF);
    let w = contrast(white, shade);
    if w >= WORDS_CONTRAST || w < WHITE_WORDS_FROM {
        return shade;
    }
    let black = hex(0x000000);
    (1..=100)
        .map(|step| over(black.alpha(step as f32 / 200.0), shade))
        .find(|deeper| contrast(white, *deeper) >= WORDS_CONTRAST)
        .unwrap_or(black)
}

/// The words for a fill of the accent's: white where white reads at
/// [`WORDS_CONTRAST`], else the ink.
pub fn words_on(fill: Hsla) -> Hsla {
    let white = hex(0xFFFFFF);
    if contrast::contrast(white, fill) >= WORDS_CONTRAST {
        white
    } else {
        hex(ACCENT.0)
    }
}

/// Words and marks on the accent (the main button's label, a ticked box's
/// tick and dash): white or the ink, whichever reads, in each appearance;
/// white on the ink in Light and the ink on white in Dark where the Mac
/// gives no colour, as before (Q1490 A).
pub fn on_accent() -> AdaptiveColor {
    let a = accent();
    AdaptiveColor::new(words_on(a.light), words_on(a.dark))
}

/// The main button's fill pointed at (`pressed`: pressed): the ink's own
/// where the Mac gives no colour (`#262626` and `#404040`, white's
/// `#E5E5E5` and `#D4D4D4` in Dark; Q1491 A); otherwise the accent 8%
/// (16%) further from its words, darker under white and lighter under the
/// ink, so they keep [`WORDS_CONTRAST`].
pub fn accent_state(pressed: bool) -> AdaptiveColor {
    if system_accent().is_none() {
        let ai = palette().ai;
        return if pressed {
            ai.ink_pressed
        } else {
            ai.ink_hover
        };
    }
    let a = accent();
    AdaptiveColor::new(
        away_from_words(a.light, pressed),
        away_from_words(a.dark, pressed),
    )
}

/// `fill` 8% (16% `pressed`) further from its words ([`words_on`]):
/// toward black under white, toward white under the ink.
pub fn away_from_words(fill: Hsla, pressed: bool) -> Hsla {
    let share = if pressed { 0.16 } else { 0.08 };
    let toward = if words_on(fill) == hex(0xFFFFFF) {
        hex(0x000000)
    } else {
        hex(0xFFFFFF)
    };
    over(toward.alpha(share), fill)
}

/// An on switch's knob: white on the Mac's colour, as the Mac's switches;
/// where it gives none, white on the ink in Light and the ink on white in
/// Dark, as before (Q1493 A).
pub fn on_switch_knob() -> AdaptiveColor {
    if system_accent().is_some() {
        both(0xFFFFFF, 0xFFFFFF)
    } else {
        on_accent()
    }
}

/// `0xRRGGBB`, opaque.
pub(crate) fn hex(c: u32) -> Hsla {
    rgb(c).to_hsla()
}

/// `c` as `0xRRGGBB` (its alpha left out).
pub fn rgb_hex(c: Hsla) -> u32 {
    let c = c.to_rgb();
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    (byte(c.r) << 16) | (byte(c.g) << 8) | byte(c.b)
}

/// `top` (with its alpha) laid on the opaque `under`: the one colour the
/// two show as.
pub fn over(top: Hsla, under: Hsla) -> Hsla {
    let (t, u) = (top.to_rgb(), under.to_rgb());
    let mix = |a: f32, b: f32| a * t.a + b * (1.0 - t.a);
    Rgba {
        r: mix(t.r, u.r),
        g: mix(t.g, u.g),
        b: mix(t.b, u.b),
        a: 1.0,
    }
    .to_hsla()
}

pub fn both(light: u32, dark: u32) -> AdaptiveColor {
    AdaptiveColor::new(hex(light), hex(dark))
}

pub fn both_a(light: u32, la: f32, dark: u32, da: f32) -> AdaptiveColor {
    AdaptiveColor::new(hex(light).alpha(la), hex(dark).alpha(da))
}

/// The line colour (groups' edges, separators, the floating edge): the
/// Mac's own `NSColor.separatorColor` as macOS 27 gives it, black at 10%
/// in Light and white at 12% in Dark, see-through, so a line shows on
/// every surface, as faint as Finder's in Light, and is lighter than the
/// surface in Dark (Juanjose, 2026-12-16, A;
/// `docs/design/done/look-shadcn-compare-2-plan.md`). It was grey at 29% and
/// 60% (UIKit's separator, 2026-12-08, Q964), which fields and plain
/// buttons keep as their edge ([`CONTROL_EDGE`]); before that Kit's
/// opaque #E5E5E5 / #262626, a groove in Dark.
pub const LINE: (u32, u32) = (0x000000, 0xFFFFFF);
/// The line colour's opacity, Light and Dark.
pub const LINE_A: (f32, f32) = (0.10, 0.12);
/// A field's and a plain button's edge: the line of 2026-12-08 (Q964),
/// grey at 29% in Light and 60% in Dark, kept so a field still reads as a
/// place to type (Juanjose, 2026-12-16, A).
pub const CONTROL_EDGE: (u32, u32) = (0x3C3C3C, 0x545454);
/// The control edge's opacity, Light and Dark.
pub const CONTROL_EDGE_A: (f32, f32) = (0.29, 0.60);
/// A line's width: half a point, one screen pixel on a Retina screen and
/// one pixel on others (Juanjose, 2026-12-08, Q964; it was 1 point).
pub const HAIRLINE: f32 = 0.5;

/// The metro map's line of a run's route: the green nf-core gives STAR
/// and Salmon, as drawn (Juanjose, 2026-12-09, Q1091;
/// `docs/design/metro-map-plan.md`). The routes a run doesn't take are
/// grey: on a progress map colour means this run.
pub const METRO_LINE: AdaptiveColor = AdaptiveColor::rgb(0x2DB572, 0x34C57E);
/// A run's second line on its metro map, in its map file's colour: Bulk
/// ATAC-seq's groups, their replicates merged (`docs/design/metro-map-plan.md`,
/// phase 3), and ChIP-seq's controls (phase 4), lighter in Dark.
pub const METRO_SECOND_LINE: AdaptiveColor = AdaptiveColor::rgb(0x0570B0, 0x4FA3E0);

/// Sandhill's palette: Kit's Default Light and Dark values, with the glass
/// alphas of `app/src/look.rs`; the line is the Apple theme's (pick 5).
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg: AdaptiveColor,
    pub panel: AdaptiveColor,
    pub line: AdaptiveColor,
    pub text: AdaptiveColor,
    pub muted: AdaptiveColor,
    pub faint: AdaptiveColor,
    pub chunk: AdaptiveColor,
    /// Cyan: Git's changed files and tags, and Storage's "in use". Nothing
    /// that works now takes it since Juanjose, 2026-12-18 ("青色和整体不搭配",
    /// cyan doesn't go with the rest): that is [`Palette::running`].
    pub busy: AdaptiveColor,
    pub ok: AdaptiveColor,
    /// What works now (Juanjose, 2026-12-18: "绿色的空心圆，和上面带钩的已完成图标
    /// 一样颜色和大小"): the done mark's green, `ok`, for the running mark
    /// (`look::motion::spinner`), a running cell's frame, "running 48s",
    /// a working station on the metro map. It was the cyan `busy` from
    /// 2026-12-07 (Q925) to 2026-12-18.
    pub running: AdaptiveColor,
    /// The Console's prompt marks (`>`, `+`, `>>>`, `...`), drawn bold
    /// (Juanjose, 2026-12-03: “Use green bold ">"”). Dark is `ok`'s green;
    /// Light is a step darker, 5:1 on white (`ok`'s is 2.3:1).
    pub prompt: AdaptiveColor,
    pub err: AdaptiveColor,
    pub warn: AdaptiveColor,
    /// What fills the window under the panes.
    pub wall: AdaptiveColor,
    /// Kit's title bar colour: notes over a document, around a PDF.
    pub chrome: AdaptiveColor,
    /// The middle column's surface (the editor, the Console and the bars
    /// above them): Finder's file list, `NSColor.controlBackgroundColor`
    /// as macOS 27 gives it in Light and Dark (white; #1E1E1E). Juanjose,
    /// 2026-11-29: "the mid column has the same background settings as
    /// right column of finder".
    pub content: AdaptiveColor,
    /// The side columns with Glass off, in a window in front: AppKit's
    /// opaque sidebar, the one Finder shows with Reduce Transparency
    /// (`Mica: Sidebar-Opaque`, Active, in macOS 27.2.1's
    /// `SystemAppearance.bundle`, `Aqua.car` and `DarkAqua.car`).
    pub sidebar: AdaptiveColor,
    /// The same in a window behind others (its Inactive layer).
    pub sidebar_behind: AdaptiveColor,
    /// Welcome's sidebar: a translucent surface over the window's glass.
    pub glass: AdaptiveColor,
    pub glass_hi: AdaptiveColor,
    pub cap_bg: AdaptiveColor,
    pub cap_on: AdaptiveColor,
    /// A selected row in a list (Welcome's sidebar): raised and neutral
    /// like the picked tab, a touch quieter in dark (`plan-page.html`'s
    /// `--selr`).
    pub raised: AdaptiveColor,
    pub shadow: AdaptiveColor,
    /// What floats (menus, popups, cards, notices, tooltips): white in
    /// light, one step lighter than the panes in dark (Juanjose, 2026-11-26;
    /// `plan-page.html`'s `--float`): #2C2C2C, a step lighter than the
    /// editor's #1E1E1E, since the columns took Finder's colours had made
    /// #1C1C1C a shade darker (Juanjose, 2026-12-08, Q960;
    /// `docs/design/done/look-shadcn-compare-plan.md`, pick 1).
    pub float: AdaptiveColor,
    /// The floating surface's hairline edge: the line colour, half a
    /// point (Juanjose, 2026-12-08, Q964; it was black 8% / white 9%).
    pub float_edge: AdaptiveColor,
    /// A field's and a plain button's edge (`CONTROL_EDGE`): the line of
    /// 2026-12-08, kept so a field reads as a place to type (Juanjose,
    /// 2026-12-16, A).
    pub control_edge: AdaptiveColor,
    /// The faint dim behind a card that stops the window.
    pub scrim: AdaptiveColor,
    /// The AI pane's own colours, after KokonutUI's AI parts.
    pub ai: AiColours,
    /// `ink(n)`: the text colour at n% opacity.
    text_rgb: (Hsla, Hsla),
}

/// The AI pane's colours, after KokonutUI's free AI parts (MIT,
/// kokonut-labs/kokonutui `0a991d4f`; Juanjose, 2026-12-18, Q1466–Q1479,
/// A to every one; `docs/design/ai-pane-kokonut-plan.md`). KokonutUI's
/// zinc greys are Sandhill's neutral greys of the same step. Drawn by
/// `agents::surfaces`. The pane lies on the right column's own
/// background, Finder's sidebar as the left column's (Juanjose,
/// 2026-12-19, withdrawing Q1467's plain page): what KokonutUI draws a
/// step off its page is see-through, so it is that step off the glass,
/// the opaque sidebar or a card alike ([`step_of`]).
#[derive(Clone, Copy, Debug)]
pub struct AiColours {
    /// A tray: what lies under it darkened 3.5% (lightened 3.5% in Dark),
    /// around a raised card (Q1470) or the message box (Q1468).
    pub tray: AdaptiveColor,
    /// A tray's faint ring.
    pub tray_ring: AdaptiveColor,
    /// The raised card in a tray, a step's details and a popup.
    pub card: AdaptiveColor,
    /// A raised card's ring, outside its edge.
    pub card_ring: AdaptiveColor,
    /// The message box's ring while typing in it (Q1468).
    pub card_ring_typing: AdaptiveColor,
    /// A popup's edge (Q1470).
    pub popup_edge: AdaptiveColor,
    /// Card titles and the verb of a step in hand.
    pub strong: AdaptiveColor,
    /// A finished step's verb, "Worked for …" and a ghost button's words.
    pub mid: AdaptiveColor,
    /// What a step acts on, and its time.
    pub quiet: AdaptiveColor,
    /// The thread through the steps' marks (Q1473), fading downward, and
    /// a finished thought's dot: two steps off what lies under it.
    pub thread: AdaptiveColor,
    /// The one main button's fill pointed at and pressed where the Mac
    /// gives no theme colour (Q1469; [`accent_state`]); at rest it is
    /// [`accent`], the ink, with [`on_accent`] on it.
    pub ink_hover: AdaptiveColor,
    pub ink_pressed: AdaptiveColor,
    /// Send while there is nothing to send, and its arrow.
    pub ink_off: AdaptiveColor,
    pub on_ink_off: AdaptiveColor,
    /// A ghost button pointed at (one step off what lies under it), and
    /// pressed (two).
    pub ghost_hover: AdaptiveColor,
    pub ghost_pressed: AdaptiveColor,
    /// Your message's bubble: one step off what lies under it.
    pub bubble: AdaptiveColor,
    /// A command in a card (what an approval would run).
    pub field: AdaptiveColor,
    pub field_ring: AdaptiveColor,
    /// A to-do not started: its solid grey ring (Q1472, Q1482).
    pub todo_ring: AdaptiveColor,
    /// The middle of the line under the to-do card's head.
    pub todo_rule: AdaptiveColor,
    /// The panel under a failed command, its words and its line numbers,
    /// the Dark theme's in Light too (Q1479).
    pub panel: AdaptiveColor,
    pub panel_text: AdaptiveColor,
    pub panel_number: AdaptiveColor,
    /// The kinds of work's tints (Q1478): a pale wash and its mark.
    pub read: Tint,
    pub run: Tint,
    pub web: Tint,
    pub edit: Tint,
}

/// One kind of work's tint: its circle's wash and its mark.
#[derive(Clone, Copy, Debug)]
pub struct Tint {
    pub wash: AdaptiveColor,
    pub mark: AdaptiveColor,
}

impl AiColours {
    fn new() -> Self {
        let tint = |wash: (u32, u32), mark: (u32, u32)| Tint {
            wash: both(wash.0, wash.1),
            mark: both(mark.0, mark.1),
        };
        AiColours {
            tray: both_a(0x0A0A0A, 0.035, 0xFFFFFF, 0.035),
            tray_ring: both_a(0x000000, 0.03, 0xFFFFFF, 0.04),
            card: both(0xFFFFFF, 0x171717),
            card_ring: both_a(0x000000, 0.06, 0xFFFFFF, 0.08),
            card_ring_typing: both_a(0x000000, 0.20, 0xFFFFFF, 0.25),
            popup_edge: both_a(0x000000, 0.10, 0xFFFFFF, 0.10),
            strong: both(0x171717, 0xF5F5F5),
            mid: both(0x525252, 0xA3A3A3),
            quiet: both(0xA3A3A3, 0x737373),
            thread: step_of(0xE5E5E5, 0x404040),
            ink_hover: both(0x262626, 0xE5E5E5),
            ink_pressed: both(0x404040, 0xD4D4D4),
            ink_off: both_a(0x000000, 0.05, 0xFFFFFF, 0.10),
            on_ink_off: both_a(0x000000, 0.30, 0xFFFFFF, 0.30),
            ghost_hover: step_of(0xF5F5F5, 0x262626),
            ghost_pressed: step_of(0xE5E5E5, 0x404040),
            bubble: step_of(0xF5F5F5, 0x262626),
            field: both(0xFAFAFA, 0x222222),
            field_ring: both_a(0x000000, 0.05, 0xFFFFFF, 0.10),
            todo_ring: both(0xD4D4D4, 0x525252),
            todo_rule: both_a(0x000000, 0.07, 0xFFFFFF, 0.08),
            panel: both(0x0A0A0A, 0x0A0A0A),
            panel_text: both(0xD4D4D4, 0xD4D4D4),
            panel_number: both(0x737373, 0x737373),
            read: tint((0xF5F3FF, 0x2E1065), (0x7C3AED, 0xC4B5FD)),
            run: tint((0xECFDF5, 0x022C22), (0x059669, 0x6EE7B7)),
            web: tint((0xF0F9FF, 0x082F49), (0x0284C7, 0x7DD3FC)),
            edit: tint((0xFFF7ED, 0x431407), (0xEA580C, 0xFDBA74)),
        }
    }
}

/// KokonutUI's grey `light` on its white page and `dark` on its #0A0A0A
/// one, as the text colour see-through: exactly those greys over those
/// pages, and the same step off anything else, as the left column's rows
/// show hover and selection with the text colour see-through
/// ([`Palette::ink`]). What the AI pane draws a step off its page uses
/// it, now that the pane lies on the side column's glass or opaque
/// sidebar, which has no one colour (Juanjose, 2026-12-19).
fn step_of(light: u32, dark: u32) -> AdaptiveColor {
    let grey = |c: u32| (c & 0xFF) as f32;
    both_a(
        0x0A0A0A,
        (255.0 - grey(light)) / (255.0 - 10.0),
        0xFAFAFA,
        (grey(dark) - 10.0) / (250.0 - 10.0),
    )
}

/// The `wall` colour's alpha over the blur with Glass on, at Finder's
/// See-through (the default; 166 of 255 since the GPUI app).
const WALL_A: f32 = 166.0 / 255.0;
/// Welcome's sidebar's alpha over the wall with Glass on, at
/// Finder's See-through.
const GLASS_A: f32 = 0.62;
/// Both at the most see-through, where the sidebar material is gone: two
/// walls under the side columns (the shell's and the project's), and the
/// Settings sidebar over one wall, at half each leave a quarter of the
/// untinted blur showing, its colours stronger than through Finder's
/// sidebar. It stops there: muted text keeps about 2.5:1 over a black
/// desktop in Light (Finder's sidebar about 3:1) and 3.2:1 over a white
/// one in Dark (as Finder's); at a third each it fell to 1.3:1
/// (measured 2026-12-01).
const WALL_CLEAR: f32 = 0.5;
const GLASS_CLEAR: f32 = 0.5;

/// What General's See-through does to Sandhill's glass at one level (0 to
/// 100; Juanjose, 2026-12-01: "Yes, I'd like to have it"). Finder's
/// sidebar at 50, the default, is today's glass exactly. Toward 0 AppKit's
/// opaque sidebar, Glass off's, is laid over it, until it is solid. Toward
/// 100 the sidebar material fades and the window's own colours thin, so
/// Sandhill's glass under the material (`glass.rs`: the Mac's blur with
/// its tint taken out) shows more. The blur's strength is the Mac's
/// throughout: AppKit offers no public way to change it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassMix {
    /// The opaque sidebar's share over the side columns' material: 0 at
    /// Finder's and above, 1 at solid.
    pub solid: f32,
    /// The side columns' material's opacity: 1 at Finder's and below, 0
    /// at the most see-through.
    pub material: f32,
    /// The `wall` colour's alpha over the blur.
    pub wall: f32,
    /// Welcome's sidebar's alpha over the wall.
    pub glass: f32,
}

/// [`GlassMix`] at `level` (above 100 is 100).
pub fn glass_mix(level: u8) -> GlassMix {
    let finders = f32::from(crate::settings::SEE_THROUGH_DEFAULT);
    let most = f32::from(crate::settings::SEE_THROUGH_MOST);
    let level = f32::from(level).min(most);
    let toward = |from: f32, to: f32, t: f32| from + (to - from) * t;
    if level <= finders {
        let t = (finders - level) / finders;
        GlassMix {
            solid: t,
            material: 1.0,
            wall: toward(WALL_A, 1.0, t),
            glass: toward(GLASS_A, 1.0, t),
        }
    } else {
        let t = (level - finders) / (most - finders);
        GlassMix {
            solid: 0.0,
            material: 1.0 - t,
            wall: toward(WALL_A, WALL_CLEAR, t),
            glass: toward(GLASS_A, GLASS_CLEAR, t),
        }
    }
}

impl Palette {
    pub fn new(glass: bool) -> Self {
        let (wall_a, glass_a) = if glass { (WALL_A, GLASS_A) } else { (1.0, 1.0) };
        let ok = both(0x22C55E, 0x4ADE80);
        Palette {
            bg: both(0xFFFFFF, 0x0A0A0A),
            panel: both(0xFAFAFA, 0x0A0A0A),
            line: both_a(LINE.0, LINE_A.0, LINE.1, LINE_A.1),
            text: both(0x0A0A0A, 0xFAFAFA),
            muted: both(0x737373, 0xA3A3A3),
            // See-through white in Dark, so that it rises with what lies
            // under it: a solid grey was lost on glass and on a picked row
            // (Juanjose, 2026-12-31, Q1739).
            faint: both_a(0xA3A3A3, 0.9, 0xFAFAFA, 0.40),
            chunk: both(0xF5F5F5, 0x262626),
            busy: both(0x06B6D4, 0x22D3EE),
            ok,
            running: ok,
            prompt: both(0x15803D, 0x4ADE80),
            err: both(0xEF4444, 0xF87171),
            warn: both(0xEAB308, 0xFACC15),
            wall: both_a(0xF8F8F8, wall_a, 0x171717, wall_a),
            chrome: both(0xF8F8F8, 0x171717),
            content: both(0xFFFFFF, 0x1E1E1E),
            sidebar: both(0xF6F6F6, 0x383838),
            sidebar_behind: both(0xECECEC, 0x141414),
            glass: both_a(0xFFFFFF, glass_a, 0x0A0A0A, glass_a),
            glass_hi: both_a(0xFFFFFF, 0.749, 0xFAFAFA, 0.078),
            cap_bg: both_a(0x0A0A0A, 0.055, 0xFAFAFA, 0.075),
            cap_on: both_a(0xFFFFFF, 1.0, 0xFAFAFA, 0.20),
            raised: both_a(0xFFFFFF, 1.0, 0xFAFAFA, 0.12),
            shadow: both_a(0x0A0A0A, 56.0 / 255.0, 0x0A0A0A, 179.0 / 255.0),
            float: both(0xFFFFFF, 0x2C2C2C),
            float_edge: both_a(LINE.0, LINE_A.0, LINE.1, LINE_A.1),
            control_edge: both_a(
                CONTROL_EDGE.0,
                CONTROL_EDGE_A.0,
                CONTROL_EDGE.1,
                CONTROL_EDGE_A.1,
            ),
            scrim: both_a(0x0A0A0A, 0.16, 0x0A0A0A, 0.45),
            ai: AiColours::new(),
            text_rgb: (hex(0x0A0A0A), hex(0xFAFAFA)),
        }
    }

    /// The text colour at `percent`% opacity (hover and selection tints).
    pub fn ink(&self, percent: f32) -> AdaptiveColor {
        AdaptiveColor::new(
            self.text_rgb.0.alpha(percent / 100.0),
            self.text_rgb.1.alpha(percent / 100.0),
        )
    }
}

/// The window's own colour over the blur (opaque with Glass off), live,
/// as General's See-through has it.
pub fn wall() -> AdaptiveColor {
    let glass = glass_on();
    let wall = Palette::new(glass).wall;
    if glass {
        let a = glass_mix(see_through()).wall;
        wall.map(|c| c.alpha(a))
    } else {
        wall
    }
}

/// [`wall`] under the project window's columns: nothing on Liquid Glass,
/// whose sheets lie there ([`liquid::ground`]).
pub fn wall_under_columns() -> AdaptiveColor {
    if liquid::on() { clear() } else { wall() }
}

/// Welcome's sidebar's translucent surface over the window's
/// glass (opaque with Glass off), live, as General's See-through has it.
/// The project window's side columns use Finder's sidebar instead
/// ([`side_pane`]).
pub fn glass_surface() -> AdaptiveColor {
    let glass = glass_on();
    let surface = Palette::new(glass).glass;
    if glass {
        let a = glass_mix(see_through()).glass;
        surface.map(|c| c.alpha(a))
    } else {
        surface
    }
}

/// The palette (its `wall` and `glass` as at start-up: what follows Glass
/// uses [`wall`] and [`glass_surface`]; so is `muted`, a step darker in
/// Light with Liquid Glass, which reads as well on a solid ground).
pub fn palette() -> Palette {
    static GLASS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let glass = *GLASS.get_or_init(crate::settings::glass);
    let mut p = Palette::new(glass);
    if glass && liquid::here() {
        p.muted = liquid::muted(p.muted);
    }
    p
}

// ---- Surfaces ----------------------------------------------------------

/// The middle column's surface, flat and opaque: the editor, the Console
/// and what takes the editor's place (the Guide, a Git diff). Finder's
/// file list, `NSColor.controlBackgroundColor` (Juanjose, 2026-11-29,
/// replacing Welcome's page of 2026-11-28). The columns meet edge to edge,
/// split by thin lines, and nothing floats (Juanjose's design for the
/// window, 2026-11-28). On Liquid Glass it has no colour of its own: one
/// sheet lies under it and the right column ([`liquid::ground`]).
pub fn pane() -> View {
    view().bg(liquid::content).overflow_hidden()
}

/// Finder's sidebar: AppKit's own sidebar material, an `NSVisualEffectView`
/// blurring what is behind the window, following Light and Dark, whether
/// the window is in front, and Reduce Transparency and Increase Contrast
/// (where AppKit makes it opaque by itself).
fn sidebar_material() -> MacOsBackdrop {
    let mut m = MacOsBackdrop::default();
    m.material = MacOsBackdropMaterial::Sidebar;
    m.blending = MacOsBackdropBlending::BehindWindow;
    m.state = MacOsBackdropState::FollowsWindowActiveState;
    m
}

/// No colour of its own: what is under it shows.
pub fn clear() -> AdaptiveColor {
    palette().glass.map(|c| c.alpha(0.0))
}

/// Under a web page in the Viewer and under a notebook cell, and under a
/// picture in a Quarto page's text (a figure's empty parts are paper): in
/// Dark, white, the canvas a browser puts under a page, so one that sets no
/// background reads (its text is black, which disappeared on the dark
/// column); a page that sets its own background paints over it, and one
/// that declares a dark colour scheme gets WebKit's dark canvas, as in a
/// browser. In Light, nothing: the column shows through, as before
/// (Juanjose, 2026-12-21, "Do it", the Viewer, then the cells). An opaque
/// colour here lets the web view draw its own canvas
/// (`WebHost::sync_background` in nsh-platform-macos).
pub fn web_page_backing() -> AdaptiveColor {
    both_a(0xFFFFFF, 0.0, 0xFFFFFF, 1.0)
}

/// A side column's surface, flat, as Finder's sidebar (Juanjose,
/// 2026-11-29: "left and right column of sandhill the same left background
/// pane settings of finder", replacing Welcome's sidebar and page of
/// 2026-11-28): the sidebar material while Glass is on, as General's
/// See-through has it ([`GlassMix`]: at its default, with no colour of its
/// own over it); with Glass off, AppKit's opaque sidebar as Finder shows
/// it with Reduce Transparency, lighter while the window is in front
/// (`front`).
///
/// The material is a view of its own under the column's contents, so
/// See-through can fade it without fading them. On Liquid Glass the column
/// has neither: a sheet lies under it ([`liquid::ground`]).
pub fn side_pane(front: impl Fn() -> bool + 'static) -> View {
    let p = palette();
    let front = std::rc::Rc::new(front);
    let opaque = {
        let front = front.clone();
        move || if front() { p.sidebar } else { p.sidebar_behind }
    };
    let over = opaque.clone();
    view()
        .relative()
        .bg(move || if glass_on() { clear() } else { opaque() })
        .overflow_hidden()
        .child(
            view()
                .absolute()
                .inset_0()
                .pointer_events(PointerEvents::None)
                .style_when(liquid::on, |s| s.hidden())
                .macos_backdrop(move || (glass_on() && !liquid::on()).then(sidebar_material))
                .bg(move || {
                    if glass_on() {
                        over().opacity(glass_mix(see_through()).solid)
                    } else {
                        clear()
                    }
                })
                .opacity(move || {
                    if glass_on() {
                        glass_mix(see_through()).material
                    } else {
                        1.0
                    }
                }),
        )
}

fn layer(color: Hsla, y: f32, blur: f32, spread: f32, inset: bool) -> BoxShadow {
    BoxShadow {
        offset_x: px(0.0),
        offset_y: px(y),
        blur: px(blur),
        spread: px(spread),
        color: color.into(),
        inset,
    }
}

// ---- What floats ----------------------------------------------------------
//
// One floating surface for every menu, dropdown, popup, card, notice and
// tooltip Sandhill draws (Juanjose, 2026-11-26; `docs/design/look-refresh-plan.md`,
// the shared rules; `plan-page.html`'s `.surf`): the `float` colour, a
// hairline edge, 12-point corners (6 for a one-line tooltip) and one soft
// shadow.

/// The floating surface's one soft shadow, for one appearance: a half-point
/// contact line and a soft drop.
fn float_shadows(dark: bool) -> Vec<BoxShadow> {
    if dark {
        vec![
            layer(hex(0x000000).alpha(0.85), 0.0, 0.0, 0.5, false),
            layer(hex(0x000000).alpha(0.5), 12.0, 32.0, 0.0, false),
        ]
    } else {
        vec![
            layer(hex(0x000000).alpha(0.05), 0.0, 0.0, 0.5, false),
            layer(hex(0x0A0A0A).alpha(0.14), 12.0, 32.0, 0.0, false),
        ]
    }
}

/// Gives `v` the floating surface: its colour, edge, `corner` and shadow. On
/// Liquid Glass a small corner is a tooltip's glass and the rest a dialog's.
pub fn float_on(v: View, corner: f32) -> View {
    let part = if corner < RADIUS {
        liquid::Part::Tip
    } else {
        liquid::Part::Dialog
    };
    float_as(v, corner, part)
}

/// [`float_on`] as another part of Liquid Glass (a notice, a bar over a
/// picture).
pub fn float_as(v: View, corner: f32, part: liquid::Part) -> View {
    let p = palette();
    v.bg(p.float)
        .border(px(HAIRLINE))
        .border_color(p.float_edge)
        .rounded(px(corner))
        .shadow(float_shadows(false))
        .dark(|s| s.shadow(float_shadows(true)))
        .style_with(liquid::skin(part))
}

/// `.on_float()`: a view on the floating surface, 12-point corners (a
/// card, a dialog, a popup built elsewhere).
pub trait Floats {
    fn on_float(self) -> Self;
}

impl Floats for View {
    fn on_float(self) -> Self {
        float_on(self, RADIUS)
    }
}

/// Escape is Cancel for every question, in a row or on a card, wherever
/// the keyboard focus is, a text box included (a commit message keeps the
/// focus while Git asks): the one rule (Juanjose, 2026-11-26). Bound while the
/// question shows, so call it where the question is built.
pub fn on_escape(cancel: impl Fn() + 'static) {
    on_key_with(
        "escape",
        KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..Default::default()
        },
        move |_| cancel(),
    );
}

/// The floating surface, 12-point corners.
pub fn float_surface() -> View {
    float_on(view(), RADIUS)
}

/// [`float_surface`] for a bar or a label over a picture.
pub fn float_bar() -> View {
    float_as(view(), RADIUS, liquid::Part::PictureBar)
}

/// The surface of every menu, dropdown and popup Sandhill draws (Juanjose,
/// 2026-12-18, Q1497 A): the AI pane's KokonutUI popup (Q1470), 16-point
/// corners, a point of edge at 10% and its soft wide shadow, on the
/// floating surface's fill, a step lighter than the editor in Dark (Q960).
/// Cards, dialogs, notices and tooltips keep [`float_surface`].
pub fn popup_on(v: View) -> View {
    let p = palette();
    v.bg(p.float)
        .border(px(AI_RING))
        .border_color(p.ai.popup_edge)
        .rounded(px(AI_POPUP_RADIUS))
        .shadow(ai_popup_shadows(false))
        .dark(|s| s.shadow(ai_popup_shadows(true)))
        .style_with(liquid::skin(liquid::Part::Menu))
}

/// [`popup_on`] on a new view.
pub fn popup_surface() -> View {
    popup_on(view())
}

/// `.on_popup()`: a menu, dropdown or popup built elsewhere on
/// [`popup_on`]'s surface.
pub trait Pops {
    fn on_popup(self) -> Self;
}

impl Pops for View {
    fn on_popup(self) -> Self {
        popup_on(self)
    }
}

// ---- The AI pane, after KokonutUI ------------------------------------------
//
// KokonutUI's free AI parts (MIT, kokonut-labs/kokonutui `0a991d4f`;
// `notices/kokonutui-MIT.txt`), redrawn on nsh: their values read from its
// sources, none of its code (Juanjose, 2026-12-18, Q1466–Q1479, A to every
// one; `docs/design/ai-pane-kokonut-plan.md`). Its colours are
// [`AiColours`]; `agents::surfaces` draws them. Elsewhere the floating
// surface above stays.

/// A tray's corners, around a raised card or the message box (Q1468,
/// Q1470).
pub const AI_TRAY_RADIUS: f32 = 22.0;
/// The room between a tray's edge and its card.
pub const AI_TRAY_PAD: f32 = 4.0;
/// A raised card's corners: the tray's, less its room.
pub const AI_CARD_RADIUS: f32 = AI_TRAY_RADIUS - AI_TRAY_PAD;
/// A raised card's room inside.
pub const AI_CARD_PAD: f32 = 14.0;
/// A popup's corners.
pub const AI_POPUP_RADIUS: f32 = 16.0;
/// The corners of what lies inside a card or under a step: a step's
/// details, the failed command's panel, a turn's files.
pub const AI_INNER_RADIUS: f32 = 12.0;
/// A command's field on a card.
pub const AI_FIELD_RADIUS: f32 = 8.0;
/// The ring of a card, a popup and a pill: one point, outside the shape
/// as KokonutUI's.
pub const AI_RING: f32 = 1.0;
/// Your message's bubble: its corners, the one at the pane's edge
/// smaller, its room inside and how far across the pane it reaches.
pub const AI_BUBBLE_RADIUS: f32 = 18.0;
pub const AI_BUBBLE_TAIL: f32 = 6.0;
pub const AI_BUBBLE_PAD_X: f32 = 14.0;
pub const AI_BUBBLE_PAD_Y: f32 = 8.0;
pub const AI_BUBBLE_MOST: f32 = 0.85;
/// The room left of the bubble that Edit needs to show its word, not its
/// pencil alone: 68 at the default size.
pub fn ai_edit_room() -> f32 {
    (ui_size() * 4.5).ceil()
}
/// How far over the bubble's foot a button `h` high beside it stands: at
/// the middle of the message's last line.
pub fn ai_edit_up(h: f32) -> f32 {
    AI_BUBBLE_PAD_Y + ((reading() * READING_LINE).round() - h) / 2.0
}
/// AI replies' line spacing: KokonutUI's 28 points on 15 (Q1477), at the
/// interface size; messages, Help and the editor keep 1.5.
pub const AI_REPLY_SPACING: f32 = 1.85;
/// The AI pane's labelled buttons, ink and ghost, and Send and Stop: 30
/// at the default size (KokonutUI's 32 beside its 14-point text).
pub fn ai_button() -> f32 {
    sized(31.0)
}
/// The room at a labelled button's sides.
pub const AI_BUTTON_PAD: f32 = 12.0;
/// The message box's pills (the mode, Code File, the model): 28.
pub fn ai_pill() -> f32 {
    sized(29.0)
}
/// The room at a pill's sides.
pub const AI_PILL_PAD: f32 = 9.0;
/// The new conversation page's group (Start with, the project notes,
/// Continue and the notice) is at most 30 times the interface size wide:
/// 360 at 12, 420 at 14, 540 at 18, so a line of small text keeps about
/// 60 to 70 letters; in a narrower pane, the pane less its sides
/// (Juanjose, 2026-12-21, Q1538 A, `docs/design/ai-pane-start-plan.md`).
pub fn ai_start_measure() -> f32 {
    (ui_size() * 30.0).round()
}
/// The room between the agent (its mark, model and sessions) and that
/// group, and between the group's parts.
pub const AI_START_GAP: f32 = 28.0;
pub const AI_START_PARTS_GAP: f32 = GAP_16;
/// An open item's ring on the page's notes card: 8 points, its line the
/// pill's ring, its middle at the first line's.
pub const AI_NOTE_RING: f32 = 8.0;
pub fn ai_note_ring_top() -> f32 {
    ((body() * INTERFACE_LINE - AI_NOTE_RING) / 2.0).max(0.0)
}
/// The message box's line over its card, the hint and "46% of context"
/// on it (Q1468): 34.
pub fn ai_box_line() -> f32 {
    sized(35.0)
}
/// The room at that line's sides.
pub const AI_BOX_LINE_PAD: f32 = 12.0;
/// The message text's room above it and at its sides (Q1468).
pub const AI_BOX_TEXT_TOP: f32 = 14.0;
pub const AI_BOX_TEXT_SIDE: f32 = 16.0;
/// A step's row: 24 at the default size, its mark centred in a column a
/// little wider than the mark, the thread (Q1473) down that column's
/// middle.
pub fn ai_step_row() -> f32 {
    sized(25.0)
}
pub fn ai_mark_column() -> f32 {
    icon() + 6.0
}
/// The room over a step's words that puts their first line's middle at
/// its mark's.
pub fn ai_step_words_top() -> f32 {
    ((ai_step_row() - label() * INTERFACE_LINE) / 2.0).max(0.0)
}
/// The room at a next-step pill's sides.
pub const AI_CHIP_PAD: f32 = 10.0;
/// The room between a turn's steps.
pub const AI_STEPS_GAP: f32 = 2.0;
/// The thread: one point wide, from under a step's mark to the next one's.
pub const AI_THREAD: f32 = 1.0;
/// The thread's gap under a mark and the step it reaches.
pub const AI_THREAD_GAP: f32 = 2.0;
/// The thread's colour at its foot, as a share of its colour at its top.
pub const AI_THREAD_FADE: f32 = 0.4;
/// A finished thought's mark: a small dot (Q1472).
pub const AI_THOUGHT_DOT: f32 = 7.0;
/// The kinds of work before "Worked for …" (Q1478): circles 8 wider
/// than their marks, each over the last by 6, edged in the page's colour,
/// three at most.
pub fn ai_kind_circle() -> f32 {
    icon_small() + 8.0
}
pub const AI_KIND_OVERLAP: f32 = 6.0;
pub const AI_KIND_EDGE: f32 = 1.5;
pub const AI_KINDS_SHOWN: usize = 3;
/// The to-do card (Q1475): its head 44 and its rows at least 36 at the
/// default size; a row's corners and room.
pub fn ai_todo_head() -> f32 {
    sized(45.0)
}
pub fn ai_todo_row() -> f32 {
    sized(37.0)
}
pub const AI_TODO_RADIUS: f32 = 12.0;
pub const AI_TODO_ROW_PAD_X: f32 = 10.0;
pub const AI_TODO_ROW_PAD_Y: f32 = 8.0;
/// The room round the card's rows, between them and between a row's mark
/// and its words.
pub const AI_TODO_ROWS_PAD: f32 = 6.0;
pub const AI_TODO_ROWS_GAP: f32 = 1.0;
pub const AI_TODO_MARK_GAP: f32 = 12.0;
/// The room between the head's ring, its title and its count.
pub const AI_TODO_HEAD_GAP: f32 = 10.0;
/// An item's mark and the head's ring: KokonutUI's 16 beside its 13.5
/// text, growing with General's size.
pub fn ai_todo_mark() -> f32 {
    icon() + 2.0
}
/// The room over an item's mark that puts its middle at its words' first
/// line's.
pub fn ai_todo_mark_top() -> f32 {
    ((label() * INTERFACE_LINE - ai_todo_mark()) / 2.0).max(0.0)
}
/// A to-do not started: its ring's line, solid, so it stays apart by shape
/// from the dashed running mark (Juanjose, 2026-12-18, Q1482).
pub const AI_TODO_RING: f32 = 1.5;
/// The ring that bursts from a to-do ticked off live, in the accent.
pub const AI_TODO_BURST: f32 = 1.5;
/// The item in hand's wash: the running green at these opacities from
/// its left to its middle, none at its right, and its ring.
pub const AI_TODO_WASH: (f32, f32) = (0.10, 0.03);
pub const AI_TODO_WASH_RING: f32 = 0.14;
/// The line under the to-do card's head, 1 point: black at 7% (white at
/// 8% in Dark) in its middle, fading out at both ends
/// ([`AiColours::todo_rule`]).
pub const AI_TODO_RULE: f32 = 1.0;
/// A failed command's last lines shown on its panel (Q1476), and its
/// foot's height: 36.
pub const AI_FAILED_LINES: usize = 3;
pub fn ai_failed_foot() -> f32 {
    sized(37.0)
}
/// The width of the panel's line numbers, at least: wider for more
/// digits and a larger code size.
pub const AI_LINE_NUMBERS: f32 = 28.0;
/// A digit's width in the code font, as a share of its size (the
/// monospaced fonts' 0.6, a little over).
pub const CODE_DIGIT: f32 = 0.62;
/// The room after a line number and at the lines' right.
pub const AI_PANEL_PAD: f32 = 10.0;

/// A raised card's long soft shadow, KokonutUI's `0 1px 2px /4%, 0 12px
/// 32px -16px /18%`; in Dark a highlight along its top and the shadow at
/// 70%. Its ring is its edge ([`AiColours::card_ring`]).
pub fn ai_card_shadows(dark: bool) -> Vec<BoxShadow> {
    if dark {
        vec![
            layer(hex(0xFFFFFF).alpha(0.06), 1.0, 0.0, 0.0, true),
            layer(hex(0x000000).alpha(0.70), 12.0, 32.0, -16.0, false),
        ]
    } else {
        vec![
            layer(hex(0x000000).alpha(0.04), 1.0, 2.0, 0.0, false),
            layer(hex(0x000000).alpha(0.18), 12.0, 32.0, -16.0, false),
        ]
    }
}

/// A tray's ring, outside its edge, so the card in it stays concentric.
pub fn ai_tray_shadows(dark: bool) -> Vec<BoxShadow> {
    let ring = palette().ai.tray_ring;
    vec![layer(
        if dark { ring.dark } else { ring.light },
        0.0,
        0.0,
        AI_RING,
        false,
    )]
}

/// A popup's soft shadow, KokonutUI's `0 8px 24px -8px /18%` (60% in
/// Dark).
pub fn ai_popup_shadows(dark: bool) -> Vec<BoxShadow> {
    vec![layer(
        hex(0x000000).alpha(if dark { 0.60 } else { 0.18 }),
        8.0,
        24.0,
        -8.0,
        false,
    )]
}

/// A white pill over the conversation (Latest): a hair of shadow and a
/// soft drop, KokonutUI's `0 1px 2px /6%, 0 6px 16px -6px /18%`.
pub fn ai_lifted_shadows(dark: bool) -> Vec<BoxShadow> {
    if dark {
        vec![
            layer(hex(0xFFFFFF).alpha(0.06), 1.0, 0.0, 0.0, true),
            layer(hex(0x000000).alpha(0.60), 6.0, 16.0, -6.0, false),
        ]
    } else {
        vec![
            layer(hex(0x000000).alpha(0.06), 1.0, 2.0, 0.0, false),
            layer(hex(0x000000).alpha(0.18), 6.0, 16.0, -6.0, false),
        ]
    }
}

/// A white pill in the conversation (the next-step chips): a hair of
/// shadow, KokonutUI's `0 1px 2px /5%`; in Dark a highlight along its top.
pub fn ai_chip_shadows(dark: bool) -> Vec<BoxShadow> {
    if dark {
        vec![layer(hex(0xFFFFFF).alpha(0.05), 1.0, 0.0, 0.0, true)]
    } else {
        vec![layer(hex(0x000000).alpha(0.05), 1.0, 2.0, 0.0, false)]
    }
}

/// An ink button's highlight along its top and its contact shadow,
/// KokonutUI's `inset 0 1px 0 rgb(255 255 255/0.14), 0 1px 2px /16%`.
pub fn ai_ink_shadows() -> Vec<BoxShadow> {
    vec![
        layer(hex(0xFFFFFF).alpha(0.14), 1.0, 0.0, 0.0, true),
        layer(hex(0x000000).alpha(0.16), 1.0, 2.0, 0.0, false),
    ]
}

/// A menu or dropdown on the floating surface: 6 inside its edge, rows 2
/// apart, its text at the label size.
pub fn menu() -> View {
    let p = palette();
    popup_surface()
        .p(px(GAP_6))
        .gap(px(GAP_2))
        .text_size(move || px(label()))
        .text_color(p.text)
        // Opens with a short fade and a slight grow (motion).
        .pops_in()
}

/// A menu row's height: 24 at the default size, growing with General's
/// size.
pub fn menu_row_h() -> f32 {
    sized(25.0)
}

/// A menu row's hover and picked tint, neutral (the accent is for the one
/// main button, focus and links).
pub const MENU_TINT: f32 = 8.0;

/// The group a checkbox's row forms (`group_named`): the row takes the
/// keyboard and its box shows the focus ring (Juanjose, 2026-12-08, Q1001).
pub const CHECKBOX_GROUP: &str = "checkbox";

/// The faint wash under a completion blank still waiting to be filled: the
/// text colour at this percent, under the muted name (2026-12-04,
/// `docs/design/completion-blanks-plan.md`).
pub const BLANK_WASH: f32 = 8.0;

/// A menu row: `lead` (a 14-point muted icon, or its room), the label,
/// and the keys that do it, faint, at the right; tinted under the pointer
/// and while `picked`.
pub fn menu_row(lead: Option<&str>, label_text: &str, keys: Option<&str>, picked: bool) -> View {
    let p = palette();
    let row = view()
        .flex_row()
        .items_center()
        .gap(move || px(icon_gap()))
        .min_h(move || px(menu_row_h()))
        .px(px(GAP_6))
        .rounded(px(CONTROL_RADIUS))
        .hover(move |s| s.bg(p.ink(MENU_TINT)))
        .role(AccessibilityRole::Menuitem)
        .label(label_text.to_string())
        .child(
            view()
                .w(move || px(icon()))
                .flex_none()
                // A picked item's check is in the text colour (the shared
                // rules); other leading icons are muted.
                .child(lead.map(|name| {
                    crate::icons::icon(name, icon, if name == "check" { p.text } else { p.muted })
                })),
        )
        .child(
            text(label_text.to_string())
                .flex_1()
                .min_w(px(0.0))
                .number_of_lines(1),
        )
        .child(keys.map(|keys| {
            text(keys.to_string())
                .pl(px(16.0))
                .flex_none()
                .tabular_nums()
                .text_color(p.faint)
        }));
    if picked {
        row.bg(p.ink(MENU_TINT))
    } else {
        row
    }
}

/// A group's name in a menu: small, semibold, muted (never capitals).
pub fn menu_heading(name: &str) -> View {
    let p = palette();
    view().pt(px(5.0)).pb(px(1.0)).px(px(GAP_6)).child(
        text(name.to_string())
            .text_size(move || px(group_heading()))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.muted),
    )
}

/// The line between a menu's groups: half a point (Q964).
pub fn menu_separator() -> View {
    view()
        .h(px(HAIRLINE))
        .my(px(3.0))
        .mx(px(GAP_6))
        .bg(palette().line)
}

/// What a saved figure sits on: white in both themes, as R saves its
/// figures, so one that isn't 4:3 shows no grey or black bands beside it
/// (Juanjose, 2026-12-14, Q1335, `docs/design/guide-calm-plan.md`).
pub fn figure_paper() -> AdaptiveColor {
    let white = palette().content.light;
    AdaptiveColor::new(white, white)
}

/// A saved figure's edge: a hairline in Light, where the white figure
/// meets the white page; none in Dark, where its own edge shows.
pub fn figure_edge() -> AdaptiveColor {
    let line = palette().line;
    AdaptiveColor::new(line.light, line.dark.alpha(0.0))
}

/// A page's group of rows (Welcome's lists and settings, R and Python's
/// boxes, the agents' pages, the explored table's cards): one hairline
/// edge, 12-point corners, no fill (the look refresh's "groups unified";
/// some were filled with the panel colour or a grey).
pub fn group() -> View {
    view()
        .w_full()
        .rounded(px(RADIUS))
        .border(px(HAIRLINE))
        .border_color(palette().line)
        .style_with(liquid::group)
        .overflow_hidden()
}

/// A pill: fully round, `cap_bg`, `px 2`.
pub fn capsule(h: f32) -> View {
    view()
        .flex_row()
        .items_center()
        .h(px(h))
        .px(px(2.0))
        .rounded_full()
        .bg(palette().cap_bg)
}

/// A 1×14 divider inside a capsule.
pub fn capsule_divider() -> View {
    view()
        .w(px(1.0))
        .h(px(14.0))
        .mx(px(3.0))
        .bg(palette().ink(16.0))
}

/// The picked tab's lift: a hairline and a soft shadow in light, one
/// shadow in dark.
pub fn raise<S: Styled>(v: S) -> S {
    let black = hex(0x0A0A0A);
    v.shadow([
        layer(black.alpha(0.06), 0.0, 0.0, 0.5, false),
        layer(black.alpha(0.10), 1.0, 3.0, 0.0, false),
    ])
    .dark(move |s| s.shadow([layer(black.alpha(0.35), 1.0, 2.0, 0.0, false)]))
}

/// A selected row (Welcome's sidebar, a guided step): raised and neutral,
/// like the picked tab; the accent stays for the one main button, focus
/// and links (Juanjose, 2026-11-26, question 7).
pub fn selected(v: View) -> View {
    raise(v.bg(liquid::plate(palette().raised)))
}

/// [`selected`] while `on` holds (the column picked in the table).
pub fn selected_when(v: View, on: impl Fn() -> bool + 'static) -> View {
    let raised = palette().raised;
    v.style_when(on, move |s| raise(s.bg(liquid::plate(raised))))
}

/// A pane's tab: height 20, `px 8`, round, 14 px text; the picked one is
/// raised on `cap_on`.
pub fn tab(label: &str, picked: bool) -> View {
    tab_with_icon(label, picked, None)
}

/// How wide a [`tab`] is with `label` whole.
pub fn tab_width(label: &str) -> f32 {
    columns::Face::sized(self::label()).width(label).ceil() + 2.0 * TAB_PAD
}

/// A tab led by an icon (a document's, in the title bar).
pub fn tab_with_icon(label: &str, picked: bool, lead: Option<AnyElement>) -> View {
    tab_as(label, picked, lead, None, true)
}

/// A tab in a strip with a sliding pill ([`tab_pill`]): the pill behind it
/// shows it is picked, so only its text colour changes.
pub fn pill_tab(label: &str, picked: bool) -> View {
    tab_as(label, picked, None, None, false)
}

/// [`pill_tab`] led by an icon.
pub fn pill_tab_with_icon(label: &str, picked: bool, lead: Option<AnyElement>) -> View {
    tab_as(label, picked, lead, None, false)
}

/// [`pill_tab`] with something before and after its name (the Console
/// tab's running mark and time while the Terminal or Jobs is in
/// front).
pub fn pill_tab_around(
    label: &str,
    picked: bool,
    lead: Option<AnyElement>,
    trail: Option<AnyElement>,
) -> View {
    tab_as(label, picked, lead, trail, false)
}

/// The picked tab's raised pill, drawn once behind a strip's tabs: it
/// follows the picked tab (`target`) and slides to the next on KokonutUI's
/// spring ([`motion::tab_slide`]; at once with Reduce Motion), `inset` from
/// the strip's top and bottom. Hidden while nothing is picked (Juanjose,
/// 2026-11-26: the picked tab slides; on KokonutUI's spring since
/// 2026-12-18, Q1505 A, the white plate kept, 2026-12-19, Q1496 A).
pub fn tab_pill(
    target: impl Fn() -> Option<ElementRef> + 'static,
    inset: impl Fn() -> f32 + Copy + 'static,
) -> View {
    raised_behind(target, inset, view().rounded_full())
}

/// A side column's icon tabs, as Xcode's (Juanjose, 2026-11-29): one
/// track across the column ([`capsule`], [`icon_tab_h`] high), the picked
/// tab's inner capsule ([`tab_pill`], raised on `cap_on`, so lighter than
/// the track in both appearances) [`ICON_TAB_INSET`] inside it and sliding
/// to the next. `pill_target` is the picked tab's ref; the tabs follow,
/// sharing it evenly but for the picked one, which takes the room its
/// name needs ([`icon_tab_named_w`]; Juanjose, 2026-12-20).
pub fn icon_tab_track(pill_target: impl Fn() -> Option<ElementRef> + 'static) -> View {
    capsule(icon_tab_h())
        .style_with(liquid::skin(liquid::Part::Track))
        .relative()
        .flex_1()
        .min_w(px(0.0))
        .px(px(ICON_TAB_INSET))
        .h(move || px(icon_tab_h()))
        .child(tab_pill(pill_target, || ICON_TAB_INSET))
}

fn raised_behind(
    target: impl Fn() -> Option<ElementRef> + 'static,
    inset: impl Fn() -> f32 + Copy + 'static,
    shape: View,
) -> View {
    let p = palette();
    let target = std::rc::Rc::new(target);
    let (follow, none) = (target.clone(), target);
    raise(
        shape
            .absolute()
            .top(move || px(inset()))
            .bottom(move || px(inset()))
            .bg(liquid::plate(p.cap_on)),
    )
    .test_id("tab-pill")
    .follow(move || follow())
    .follow_transition(motion::tab_slide)
    .style_when(move || none().is_none(), |s| s.hidden())
}

fn tab_as(
    label: &str,
    picked: bool,
    lead: Option<AnyElement>,
    trail: Option<AnyElement>,
    raised: bool,
) -> View {
    let p = palette();
    let mut t = view()
        .flex_row()
        .items_center()
        .h(px(tab_h()))
        .px(px(TAB_PAD))
        .gap(move || px(icon_gap()))
        .rounded_full()
        .child(lead)
        .child(
            text(label.to_string())
                .text_size(move || px(self::label()))
                .text_color(if picked { p.text } else { p.muted })
                .number_of_lines(1)
                // A tab that gives way (the title bar's file tabs) cuts its
                // name short; the others never shrink.
                .flex_shrink(1.0)
                .text_overflow(nsh_core::EllipsizeMode::Tail),
        )
        .child(trail)
        .focus_visible(focus_ring);
    if picked {
        if raised {
            t = raise(t.bg(liquid::plate(p.cap_on)));
        }
    } else {
        t = t.hover(move |s| s.bg(p.ink(BUTTON_HOVER)));
    }
    t
}

/// A small coloured dot (connection state, kernel state); `color` may be
/// a closure ([`accent`], followed live).
pub fn dot(color: impl IntoReactive<AdaptiveColor>) -> View {
    view().size(px(BUSY_DOT)).rounded_full().bg(color)
}

/// A thin bar of `done` of `total` (Juanjose, 2026-12-07, Q927): 4 points
/// high, the share done in the work green on a faint track (Juanjose,
/// 2026-12-18, Q1499 A; the accent until then), as the compress and extract
/// card's. Empty while nothing is counted yet. Amount meters (Storage,
/// usage) draw their own fill in the accent. Its share moves in 0.2 s on the
/// house curve (Q1504 A), at once with Reduce Motion: the fill is the
/// whole track, its clip moving.
pub fn progress_bar_of(share: impl Fn() -> Option<f32> + 'static) -> View {
    let p = palette();
    view()
        .w_full()
        .h(px(GAP_4))
        .rounded_full()
        .bg(p.ink(BAR_TRACK))
        .test_id("progress-bar")
        .child(
            view()
                .absolute()
                .inset_0()
                .rounded_full()
                .bg(p.running)
                .test_id("progress-fill")
                .clip_path(move || bar_clip(share().unwrap_or(0.0)))
                .eases_clip(motion::CONTROL_MS),
        )
}

/// [`progress_bar_of`] for a bar made again with each count, known by
/// `key`: its share moves on from where the last one with that key stood
/// (and back to the start of another run at once).
pub fn progress_bar_at(key: &str, done: u64, total: u64) -> View {
    thread_local! {
        static SHARES: RefCell<std::collections::HashMap<String, f32>> = RefCell::default();
    }
    let now = bar_share(done, total).unwrap_or(0.0);
    let was = SHARES.with(|s| s.borrow_mut().insert(key.to_string(), now));
    let start = match was {
        Some(was) if was < now && motion::moves() => was,
        _ => now,
    };
    if start == now {
        return progress_bar_of(move || Some(now));
    }
    // Once it is in the window, from where it was to where it is.
    let drawn = motion::after_first_draw();
    progress_bar_of(move || Some(if drawn.get() { now } else { start }))
}

/// A thin bar's fill clipped at `share` of the track, its end round.
fn bar_clip(share: f32) -> ClipInset {
    let mut c = ClipInset::new().rounded(px(GAP_4 / 2.0));
    c.fractions.right = Percentage(1.0 - share.clamp(0.0, 1.0));
    c
}

/// A thin bar's track, as a percentage of the text colour.
pub const BAR_TRACK: f32 = 12.0;

/// The share of a thin bar that is done: `done` of `total`, at most all
/// of it; nothing to draw while nothing is counted.
pub fn bar_share(done: u64, total: u64) -> Option<f32> {
    (total > 0 && done > 0).then(|| (done.min(total) as f64 / total as f64) as f32)
}

/// A text field's corners, after KokonutUI's (Q1498 B): 12 points, or a
/// pill where the field is lower than 24.
pub const FIELD_RADIUS: f32 = 12.0;
/// A focused field's halo, outside its edge: 4 points.
pub const FIELD_HALO: f32 = 4.0;

/// A text field's edge: zinc-200 `#E4E4E7` (about 1.3:1 on white), white
/// at 10% in Dark.
pub fn field_edge() -> AdaptiveColor {
    both_a(0xE4E4E7, 1.0, 0xFFFFFF, 0.10)
}

/// A focused field's edge: zinc-400 `#9F9FA9`, zinc-600 `#52525C` in Dark.
pub fn field_focused_edge() -> AdaptiveColor {
    both(0x9F9FA9, 0x52525C)
}

/// A focused field's faint halo: the ink at 5%, white at 5% in Dark.
pub fn field_halo() -> AdaptiveColor {
    both_a(ACCENT.0, 0.05, 0xFFFFFF, 0.05)
}

/// KokonutUI's text field on an input (Juanjose, 2026-12-18, Q1498 B; the
/// control edge at 29% and 60% with the focus ring until then): 12-point
/// corners and a point of its light edge; while it edits, the edge darkens
/// and a faint 4-point halo shows around it in place of the focus ring.
pub trait FieldLook: Sized {
    fn field_look(self) -> Self;
}

impl FieldLook for nsh_core::element::Input {
    fn field_look(self) -> Self {
        let (edge, focused, halo) = (field_edge(), field_focused_edge(), field_halo());
        self.rounded(px(FIELD_RADIUS))
            .border_1()
            .border_color(edge)
            .style_with(liquid::field)
            .focus_visible(move |s| {
                s.border_color(focused)
                    .outline(px(FIELD_HALO))
                    .outline_offset(px(0.0))
                    .outline_color(halo)
            })
    }
}

/// [`FieldLook`] on a frame around a field (a search field with its icon):
/// the frame takes the field's edge, and its darker edge and halo while
/// the field inside edits.
pub fn field_frame(v: View) -> View {
    let (edge, focused, halo) = (field_edge(), field_focused_edge(), field_halo());
    v.rounded(px(FIELD_RADIUS))
        .border_1()
        .border_color(edge)
        .style_with(liquid::field)
        .focus_within(move |s| {
            s.border_color(focused)
                .outline(px(FIELD_HALO))
                .outline_offset(px(0.0))
                .outline_color(halo)
        })
}

/// The Mac's own colour for selected text (System Settings → Appearance →
/// Highlight colour), as fields and the editor show it, for the texts nsh
/// draws itself: replies, rendered documents, Help, outputs (Juanjose,
/// 2026-12-18, Q1502 A; iOS's blue at 30% until then). Set on each
/// selectable text, not on the window, so fields keep AppKit's own. Read
/// once a run in both appearances; nsh draws an opaque selection colour at
/// 30%, so the shades carry an alpha just under 1, drawn as written.
pub fn text_highlight() -> Hsla {
    thread_local! {
        static SHADES: std::cell::OnceCell<(Hsla, Hsla)> =
            const { std::cell::OnceCell::new() };
    }
    let (light, dark) = SHADES.with(|s| *s.get_or_init(read_text_highlight));
    if nsh_core::element::dark() {
        dark
    } else {
        light
    }
}

/// [`text_highlight`]'s two shades, from AppKit: `selectedTextBackgroundColor`
/// resolved in the light and the dark appearance (the Mac's default blue
/// when one can't be read).
fn read_text_highlight() -> (Hsla, Hsla) {
    use nsh_platform_macos::objc2_app_kit::{
        NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSColor, NSColorSpace,
    };
    let shade = |name: &nsh_platform_macos::objc2_foundation::NSString, fallback: u32| {
        let read = NSAppearance::appearanceNamed(name).and_then(|appearance| {
            // A dynamic colour resolves in the current appearance; the
            // block-free way to set it for one read, then put it back.
            #[allow(deprecated)]
            let before = NSAppearance::currentAppearance();
            // SAFETY: AppKit's current appearance, set on the main thread
            // and restored at once; `None` is what it is outside drawing.
            #[allow(deprecated)]
            unsafe {
                NSAppearance::setCurrentAppearance(Some(&appearance))
            };
            let color = NSColor::selectedTextBackgroundColor()
                .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace());
            // SAFETY: as above.
            #[allow(deprecated)]
            unsafe {
                NSAppearance::setCurrentAppearance(before.as_deref())
            };
            color
        });
        read.map_or_else(
            || hex(fallback),
            |c| {
                Rgba {
                    r: c.redComponent() as f32,
                    g: c.greenComponent() as f32,
                    b: c.blueComponent() as f32,
                    a: 1.0,
                }
                .to_hsla()
            },
        )
        .alpha(0.99)
    };
    // SAFETY: immutable AppKit constants.
    let (aqua, dark_aqua) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    (shade(aqua, 0xB3D7FF), shade(dark_aqua, 0x3F638B))
}

/// Words one can click, a link: the text colour, underlined, the line at
/// 40% of it, as rendered documents' links (Juanjose, 2026-12-18, Q1509 A;
/// the accent with no line until then). Words that only mark something
/// (Git's head, a commit's short name) stay ink with no line (Q1501 A).
pub fn link<S: Styled>(s: S) -> S {
    let p = palette();
    s.text_color(p.text)
        .underline()
        .text_decoration_color(p.ink(40.0))
}

/// A red button's fill (it removes or stops something): one deeper red in
/// both appearances, so its white label reaches about 4.8:1; the error
/// colour of text stays as it is (Juanjose, 2026-12-05,
/// `docs/decisions/look.md`).
pub fn danger_fill() -> AdaptiveColor {
    both(0xDC2626, 0xDC2626)
}

/// A red button's label: white in both appearances.
pub fn danger_text() -> AdaptiveColor {
    both(0xFFFFFF, 0xFFFFFF)
}

// ---- Labelled buttons ------------------------------------------------------
//
// One labelled button (Juanjose, 2026-12-08, Q963;
// `docs/design/done/look-shadcn-compare-plan.md`, pick 4), KokonutUI's
// pills since 2026-12-18 (Q1491 A): the main button ink with the AI pane's
// highlight and contact shadow, the plain one white with the control edge
// and a hair of shadow, the red one a red pill; colours change in 0.15 s
// and nothing shrinks (Q1492 A): the Mac's own buttons darken and keep
// their size.

/// A plain button's fill, after KokonutUI's outline button: white in
/// Light; in Dark white at 6% over what it sits on, so it stays a step
/// lighter than the card under it, raised rather than a slot (Q999).
pub fn plain_fill() -> AdaptiveColor {
    both_a(0xFFFFFF, 1.0, 0xFFFFFF, 0.06)
}

/// A plain button pointed at: zinc-50 `#FAFAFA` (white at 10% in Dark).
pub fn plain_fill_hover() -> AdaptiveColor {
    both_a(0xFAFAFA, 1.0, 0xFFFFFF, 0.10)
}

/// A plain button pressed: zinc-100 `#F4F4F5` (white at 14% in Dark).
pub fn plain_fill_pressed() -> AdaptiveColor {
    both_a(0xF4F4F5, 1.0, 0xFFFFFF, 0.14)
}

/// A plain button's hair of shadow: black at 5%, a point down, 2 points
/// soft (KokonutUI's `shadow-xs`).
fn plain_shadow() -> Vec<BoxShadow> {
    vec![layer(hex(0x000000).alpha(0.05), 1.0, 2.0, 0.0, false)]
}

/// A red button pointed at and pressed: black at this percent over its
/// red, so its white label keeps 5.6:1 and 6.4:1 (fading it, as before,
/// took the label under 4.5:1).
pub const DANGER_HOVER: f32 = 8.0;
pub const DANGER_PRESSED: f32 = 16.0;

/// A red button's fill darkened by black at `percent`%.
pub fn danger_fill_at(percent: f32) -> AdaptiveColor {
    let (fill, black) = (danger_fill(), hex(0x000000).alpha(percent / 100.0));
    AdaptiveColor::new(over(black, fill.light), over(black, fill.dark))
}

/// The kinds of labelled button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// Filled with Kit's secondary and an edge.
    Plain,
    /// The one main action: the accent.
    Primary,
    /// Removes or stops something: white on the buttons' deeper red.
    Danger,
    /// The AI pane's one main action (Juanjose, 2026-12-18, Q1469): the
    /// accent as [`ButtonKind::Primary`] (the ink, black in Light and white
    /// in Dark, until the accent followed the Mac, 2026-12-20), round, a
    /// highlight along its top, as KokonutUI's. Nowhere else.
    Ink,
    /// The AI pane's other choices on a card (Q1471): their words, round,
    /// a wash only when pointed at, as KokonutUI's.
    Ghost,
}

/// Gives `b` a labelled button's fill, edge and the looks it answers the
/// pointer and a press with; its label takes [`button_label`]'s colour.
/// Every kind is a pill whose colours change in 0.15 s while things move
/// (Q1491 A); its height stays General's.
pub fn button_look(b: View, kind: ButtonKind) -> View {
    let p = palette();
    let b = b.rounded_full().eases_colors(motion::PRESS_MS);
    let b = match kind {
        ButtonKind::Plain => {
            let (hover, pressed) = (plain_fill_hover(), plain_fill_pressed());
            b.bg(plain_fill())
                .border(px(HAIRLINE))
                .border_color(p.control_edge)
                .shadow(plain_shadow())
                .hover(move |s| s.bg(move || liquid::pointed(kind, false, hover)))
                .active(move |s| s.bg(move || liquid::pointed(kind, true, pressed)))
        }
        // The accent, as the AI pane's main button: a little further from
        // its words pointed at and pressed (`accent_state`).
        ButtonKind::Primary | ButtonKind::Ink => b
            .bg(accent)
            .shadow(ai_ink_shadows())
            .hover(move |s| s.bg(move || liquid::pointed(kind, false, accent_state(false))))
            .active(move |s| s.bg(move || liquid::pointed(kind, true, accent_state(true)))),
        ButtonKind::Danger => {
            let (hover, pressed) = (danger_fill_at(DANGER_HOVER), danger_fill_at(DANGER_PRESSED));
            b.bg(danger_fill())
                .shadow(ai_ink_shadows())
                .hover(move |s| s.bg(move || liquid::pointed(kind, false, hover)))
                .active(move |s| s.bg(move || liquid::pointed(kind, true, pressed)))
        }
        ButtonKind::Ghost => {
            let ai = p.ai;
            b.hover(move |s| s.bg(ai.ghost_hover))
                .active(move |s| s.bg(ai.ghost_pressed))
        }
    };
    b.style_with(liquid::button(kind))
}

/// A labelled button's label colour for its kind.
pub fn button_label(kind: ButtonKind) -> AdaptiveColor {
    match kind {
        ButtonKind::Plain => palette().text,
        ButtonKind::Primary | ButtonKind::Ink => on_accent(),
        ButtonKind::Danger => danger_text(),
        ButtonKind::Ghost => palette().ai.mid,
    }
}

/// A pane bar's backdrop. Pane bars are solid (Juanjose after stage 3,
/// question 380, replacing the see-through bars of 2026-11-11): every bar
/// stands above its content, never over it. In the middle column
/// (`solid`: the editor, the Console) a bar is its surface; in the side
/// columns it has nothing of its own, so the column's sidebar shows
/// (Juanjose, 2026-11-29: the right column's bars as the left's). On Liquid
/// Glass no bar has a colour.
pub fn bar_bg(solid: bool) -> impl Fn() -> AdaptiveColor + Copy + 'static {
    move || if solid { liquid::content() } else { clear() }
}

/// The wash behind an icon button that is on (a toggle on, its menu
/// open), and behind one pressed or on and pointed at.
pub const ON_TINT: f32 = 10.0;
pub const PRESSED_TINT: f32 = 14.0;

/// One icon button (the shared rules for states; Juanjose, 2026-11-26): a
/// `tab_track()` square with 6-point corners in every bar and row, so it
/// lines up with the tabs beside it; in the title bar (`round`) a circle
/// `control_card()` across with a title-bar icon. Its icon is muted at
/// rest; the text colour with an 8% wash when pointed at, 14% when
/// pressed; while `on`, the text colour on 10% (14% pointed at). Disabled
/// with [`Off::off_when`]: faint, no wash, no presses. The accent is
/// never its colour.
pub fn icon_button(name: &str, round: bool, on: impl Fn() -> bool + 'static) -> View {
    let name = name.to_string();
    icon_button_as(move || name.clone(), round, on, true)
}

/// [`icon_button`] whose `picked` shows in the text colour alone, with no
/// wash: a favourite's filled star, whose shape shows it is on.
pub fn picked_icon_button(name: &str, round: bool, picked: impl Fn() -> bool + 'static) -> View {
    let name = name.to_string();
    icon_button_as(move || name.clone(), round, picked, false)
}

fn icon_button_as(
    name: impl Fn() -> String + 'static,
    round: bool,
    on: impl Fn() -> bool + 'static,
    wash_on: bool,
) -> View {
    let p = palette();
    let on = std::rc::Rc::new(on);
    let hovered = signal(false);
    let side = move || if round { control_card() } else { tab_track() };
    let (on_fg, on_bg) = (on.clone(), on);
    let b = view()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_none()
        .w(move || px(side()))
        .h(move || px(side()))
        .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
        .text_color(move || {
            if on_fg() || hovered.get() {
                p.text
            } else {
                p.muted
            }
        })
        .bg(move || {
            p.ink(match (wash_on && on_bg(), hovered.get()) {
                (true, true) => PRESSED_TINT,
                (true, false) => ON_TINT,
                (false, true) => BUTTON_HOVER,
                (false, false) => 0.0,
            })
        })
        .active(move |s| s.text_color(p.text).bg(p.ink(PRESSED_TINT)))
        .focus_visible(focus_ring);
    let b = if round {
        b.rounded_full()
    } else {
        b.rounded(px(CONTROL_RADIUS))
    };
    b.child(crate::icons::glyph_of(
        name,
        if round {
            icon_large as fn() -> f32
        } else {
            icon
        },
    ))
}

/// A row's fold chevron as a button: small and muted, the text colour on
/// a wash under the pointer, pointing down while `open`, answering in 20
/// points.
pub fn chevron_button(open: impl Fn() -> bool + 'static) -> View {
    let p = palette();
    view()
        .w(px(20.0))
        .h(move || px(tab_track()))
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(CONTROL_RADIUS))
        .text_color(p.muted)
        .hover(move |s| s.text_color(p.text).bg(p.ink(BUTTON_HOVER)))
        .active(move |s| s.text_color(p.text).bg(p.ink(PRESSED_TINT)))
        .focus_visible(focus_ring)
        .child(turning(
            open,
            1.0,
            crate::icons::glyph("chevron.right", icon_small),
        ))
}

/// What turns where it used to swap (a chevron; Juanjose, 2026-12-18,
/// Q1504 A): `child` turned `quarters` quarter turns while `turned`,
/// turning in 0.2 s on the house curve, at once with Reduce Motion.
pub fn turning(
    turned: impl Fn() -> bool + 'static,
    quarters: f32,
    child: impl IntoElement,
) -> View {
    view()
        .flex_none()
        .items_center()
        .justify_center()
        .rotate(move || {
            Radians(if turned() {
                quarters * std::f32::consts::FRAC_PI_2
            } else {
                0.0
            })
        })
        .eases(motion::CONTROL_MS)
        .child(child)
}

/// A fold's chevron: pointing right while folded, turning down as it
/// opens.
pub fn fold_chevron(
    open: impl Fn() -> bool + 'static,
    size: impl crate::icons::IconSize,
    colour: AdaptiveColor,
) -> View {
    turning(open, 1.0, crate::icons::icon("chevron.right", size, colour))
}

/// Words that change in place (a button's Save turning Saving…), after
/// KokonutUI's without its blur (Juanjose, 2026-12-18, Q1504 A): the new
/// words rise 6 points into place as they fade in while the old rise 6
/// points out as they fade, in 0.2 s on the house curve, inside the words'
/// own box; at once with Reduce Motion. The box keeps the old words' width
/// while they go, so they leave whole (not cut short, as "Sa…", by shorter
/// words coming), and takes the new words' width smoothly once they are
/// gone: only the frames its change moves (the button, the buttons beside
/// it), not whatever else changes then; nothing once the box has gone.
/// `style` sets both words' size and colour.
pub fn changing_words(
    words: impl Fn() -> String + 'static,
    style: impl Fn(Text) -> Text + 'static,
) -> View {
    use nsh_core::animation::{KeyframeTiming, MotionChannel, MotionSpec};
    use nsh_core::element::{motion as new_motion, set_timeout};
    let now = computed(words);
    let old = signal(String::new());
    // The words' width as last laid out, and the width kept while the old
    // words go.
    let laid = std::rc::Rc::new(std::cell::Cell::new(0.0_f32));
    let held = signal(None::<f32>);
    let boxed = element_ref();
    let comes = new_motion();
    let goes = new_motion();
    goes.value(MotionChannel::Opacity).set(0.0);
    let last = std::rc::Rc::new(RefCell::new(now.get_untracked()));
    let width = laid.clone();
    effect(move || {
        let next = now.get();
        let before = std::mem::replace(&mut *last.borrow_mut(), next.clone());
        if before == next || !motion::moves() {
            return;
        }
        held.set(Some(width.get()));
        old.set(before);
        let timing = || KeyframeTiming::new(motion::CONTROL_MS).easing(motion::house());
        drop(
            goes.play(
                MotionSpec::new(timing())
                    .values(MotionChannel::Opacity, [1.0, 0.0])
                    .values(MotionChannel::TranslateY, [0.0, -motion::WORDS_RISE]),
            ),
        );
        drop(
            comes.play(
                MotionSpec::new(timing())
                    .values(MotionChannel::Opacity, [0.0, 1.0])
                    .values(MotionChannel::TranslateY, [motion::WORDS_RISE, 0.0]),
            ),
        );
        // Gone with its motion, so only the words now are read; then the
        // box goes to their width.
        drop(set_timeout(
            std::time::Duration::from_millis(motion::CONTROL_MS as u64 + 50),
            move || {
                old.set(String::new());
                if motion::moves() {
                    boxed.animate_layout(nsh_core::LayoutTransition::spring(motion::spring()));
                }
                held.set(None);
            },
        ));
    });
    let kept = move || held.get().unwrap_or(0.0);
    // Centred in the width kept, as a button's words are.
    view()
        .relative()
        .overflow_hidden()
        .items_center()
        .min_w(move || px(kept()))
        .element_ref(&boxed)
        .on_layout(move |b: &Bounds<Points>| laid.set(b.size.width.0))
        .child(style(text(move || now.get())).bind_motion(&comes))
        .child(
            style(text(move || old.get()))
                .number_of_lines(1)
                .absolute()
                .left(px(0.0))
                .top(px(0.0))
                .w(move || px(kept()))
                .accessibility_elements_hidden(true)
                .pointer_events(nsh_core::PointerEvents::None)
                .bind_motion(&goes),
        )
}

/// [`turning`] for what is made again as it turns (a row of a page made
/// anew when it opens or folds), known by `key`: it turns from where the
/// last one with that key was, and stands where it is the first time.
pub fn turned_at(key: &str, turned: bool, quarters: f32, child: impl IntoElement) -> View {
    use nsh_core::animation::{KeyframeTiming, MotionChannel, MotionSpec};
    thread_local! {
        static TURNED: RefCell<std::collections::HashMap<String, bool>> = RefCell::default();
    }
    let was = TURNED.with(|t| t.borrow_mut().insert(key.to_string(), turned));
    // The motion's turn is in degrees.
    let degrees = move |t: bool| if t { quarters * 90.0 } else { 0.0 };
    let v = view()
        .flex_none()
        .items_center()
        .justify_center()
        .child(child);
    if was == Some(!turned) && motion::moves() {
        let m = nsh_core::element::motion();
        m.value(MotionChannel::Rotate).set(degrees(!turned));
        drop(
            m.play(
                MotionSpec::new(KeyframeTiming::new(motion::CONTROL_MS).easing(motion::house()))
                    .values(MotionChannel::Rotate, [degrees(!turned), degrees(turned)]),
            ),
        );
        v.bind_motion(&m)
    } else {
        v.rotate(Radians(degrees(turned).to_radians()))
    }
}

/// A button's disabled state, one for all (the shared rules): faint, no
/// wash under the pointer, and no presses while `off` (it was four
/// opacities, and some still took presses).
pub trait Off {
    fn off_when(self, off: impl Fn() -> bool + 'static) -> Self;
}

impl Off for View {
    fn off_when(self, off: impl Fn() -> bool + 'static) -> Self {
        let p = palette();
        let off = std::rc::Rc::new(off);
        let styled = off.clone();
        self.disabled(move || off()).style_when(
            move || styled(),
            move |s| s.text_color(p.faint).bg(p.ink(0.0)),
        )
    }
}

/// One close button for everything that closes (cards, notices, banners,
/// Welcome's rows, the Terminal's and the Data Explorer's tabs, filter
/// chips): an `n + 2` circle with a small cross, muted; the text colour on
/// an 8% wash under the pointer, which it answers in a 20-point area
/// around the circle (the shared rules; there were five forms). Tabs keep
/// their own for now.
pub fn close_button() -> View {
    let p = palette();
    view()
        .group()
        .flex_none()
        .items_center()
        .justify_center()
        .size(move || px(icon_large().max(20.0)))
        .child(
            view()
                .size(move || px(icon_large()))
                .rounded_full()
                .items_center()
                .justify_center()
                .text_color(p.muted)
                .group_hover(move |s| s.bg(p.ink(BUTTON_HOVER)).text_color(p.text))
                .group_active(move |s| s.bg(p.ink(PRESSED_TINT)).text_color(p.text))
                .child(crate::icons::glyph("close", icon_small)),
        )
        .focus_visible(move |s| focus_ring(s).rounded_full())
}

/// The focus ring's width: KokonutUI's 2 points, following the control's
/// corners (Juanjose, 2026-12-18, Q1495 A; 3 points at the edge from
/// Q961 until then).
pub const FOCUS_RING: f32 = 2.0;

/// The gap between a control's edge and its focus ring: KokonutUI's
/// 2 points, so the ring reaches 4 points outside (Q1495 A).
pub const FOCUS_RING_GAP: f32 = 2.0;

/// The focus ring's colour: the Mac's theme colour as a mark
/// ([`accent_mark`], 3:1 or more on every surface; Juanjose, 2026-12-20,
/// Q1535, replacing Q1495 A's grey); where the Mac gives none (a test's
/// window), that grey, one shade darker than KokonutUI's in Light,
/// zinc-500 `#71717B`, and zinc-400 `#9F9FA9` in Dark, at least 4.4:1
/// against every surface it sits on (the accent at 50% and 70% until
/// 2026-12-18).
pub fn focus_ring_color() -> AdaptiveColor {
    if system_accent().is_some() {
        accent_mark()
    } else {
        both(0x71717B, 0x9F9FA9)
    }
}

/// The one ring that shows where the keyboard is (Juanjose, 2026-12-08,
/// Q961; `docs/design/done/look-shadcn-compare-plan.md`, pick 2): a field
/// shows it while it edits; a button, a tab and an icon button when Tab
/// brings the keyboard there, not after a click (`focus_visible`). The
/// message box, the Console's prompt and the editor don't take it: they
/// are where one types all the time. A text field shows its own focus
/// instead, a darker edge and a faint halo (Q1498 B). Drawn as an outline
/// 2 points outside the edge, whose corners follow the view's outwards:
/// it takes no room and needs no shadow (KokonutUI's ring, Q1495 A).
pub fn focus_ring(s: nsh_core::element::StyleRefinement) -> nsh_core::element::StyleRefinement {
    s.outline(px(FOCUS_RING))
        .outline_offset(px(FOCUS_RING_GAP))
        .outline_color(focus_ring_color)
}

/// What an empty pane says, centred (Juanjose, 2026-11-26;
/// `docs/design/look-refresh-plan.md`, idea D): what is missing, one line on
/// what will appear, and the next step as buttons.
pub fn empty_state(title: &str, line: &str, actions: Vec<AnyElement>) -> View {
    let p = palette();
    let mut go = view()
        .flex_row()
        .flex_wrap()
        .justify_center()
        .gap(px(GAP_8))
        .mt(px(GAP_12 - GAP_4));
    for action in actions {
        go = go.child(action);
    }
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(GAP_4))
        .px(px(PANE_PAD_X))
        .py(px(GAP_12))
        .child(
            text(title.to_string())
                .text_size(move || px(body()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .text_center(),
        )
        .child(
            text(line.to_string())
                .text_size(move || px(small()))
                .text_color(p.muted)
                .text_center(),
        )
        .child(go)
}

/// A tooltip: one line of small text on the panel colour, as Kit's.
pub fn tip(label: &str) -> AnyElement {
    let p = palette();
    // The floating surface, its corners 6 for one line (the shared rules).
    float_on(view(), CONTROL_RADIUS)
        .px(px(GAP_8))
        .py(px(GAP_4))
        .child(
            text(label.to_string())
                .text_size(move || px(small()))
                .text_color(p.text)
                .number_of_lines(1),
        )
        .into_element()
}

/// A close button's cross: muted, turning to the text colour under the
/// pointer (Juanjose, 2026-11-14). Its button is the nearest `group()` around
/// it; one vector cross takes the colour (it was two pictures).
pub fn close_cross() -> View {
    let p = palette();
    view()
        .size(move || px(icon_small()))
        .flex_none()
        .text_color(p.muted)
        .group_hover(move |s| s.text_color(p.text))
        .child(crate::icons::glyph("close", icon_small))
}

#[cfg(test)]
mod icon_tab_name_tests {
    use super::named_tab_w;
    use proptest::prelude::*;

    /// Four tabs at Interface 14 (32 at their narrowest, 6 from icon to
    /// name), with the names' widths measured in the app: Variables 56
    /// ("Var…" 30), Files 28 ("Fil…" 25).
    #[test]
    fn the_name_shows_whole_then_cut_then_not_at_all() {
        let w = |inner, name, short| named_tab_w(inner, 4, 32.0, 6.0, name, short);
        // The left column at its default 260: room for the whole name.
        assert_eq!(w(244.0, 56.0, 30.0), Some(94.0));
        // Less room: all the other tabs leave, the name cut short.
        assert_eq!(w(180.0, 56.0, 30.0), Some(84.0));
        assert_eq!(w(165.0, 56.0, 30.0), Some(69.0));
        // Room for exactly "Var…" isn't enough (the text engine cuts a
        // letter more there): the icon alone, at the column's narrowest.
        assert_eq!(w(164.0, 56.0, 30.0), None);
        // A short name still shows whole at the narrowest.
        assert_eq!(w(164.0, 28.0, 25.0), Some(66.0));
        // The window at its narrowest: the left column 154.
        assert_eq!(w(138.0, 28.0, 25.0), None);
        // One tab alone takes the whole track.
        assert_eq!(named_tab_w(50.0, 1, 32.0, 6.0, 56.0, 30.0), None);
        assert_eq!(named_tab_w(80.0, 1, 32.0, 6.0, 56.0, 30.0), Some(80.0));
    }

    proptest! {
        /// Whatever the room, the other tabs keep their narrowest width,
        /// a shown name has more than its shortest cut, the tab is never
        /// wider than its whole name needs, and more room never hides it
        /// or narrows it.
        #[test]
        fn the_named_tab_leaves_the_others_their_room(
            inner in 0.0f32..800.0,
            more in 0.0f32..200.0,
            count in 1usize..6,
            bare in 20.0f32..40.0,
            gap in 4.0f32..9.0,
            name in 1.0f32..120.0,
            cut in 0.1f32..1.0,
        ) {
            let short = (name * cut).ceil().min(name);
            let now = named_tab_w(inner, count, bare, gap, name, short);
            if let Some(w) = now {
                prop_assert!(inner - w >= (count - 1) as f32 * bare - 0.001);
                prop_assert!(w > bare + gap + short);
                prop_assert!(w <= (bare + gap + name).ceil());
            }
            let wider = named_tab_w(inner + more, count, bare, gap, name, short);
            match (now, wider) {
                (Some(_), None) => prop_assert!(false, "more room hid the name"),
                (Some(a), Some(b)) => prop_assert!(b >= a),
                _ => {}
            }
        }
    }
}
