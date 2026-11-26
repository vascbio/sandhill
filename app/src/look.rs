//! Sandhill's look on nsh: the same named values and size functions as
//! `app/src/look.rs`, and Kit's Default Light/Dark colour values (shadcn
//! neutral) so nothing shifts in the straight port.
//!
//! Sizes are functions because General can change the interface and code
//! sizes and the code font (Juanjose, 2026-11-18). Each reads the settings'
//! version, so a size given as a closure (`move || px(look::small())`)
//! changes at once in every window when General changes it.

use std::cell::RefCell;

use nsh_core::prelude::*;

// ---- Sizes -------------------------------------------------------------

/// This Mac's typography and glass, read again when the settings change.
#[derive(Clone)]
struct Live {
    version: u64,
    typography: crate::settings::Typography,
    glass: bool,
}

fn live() -> Live {
    thread_local! {
        static LIVE: RefCell<Option<Live>> = const { RefCell::new(None) };
    }
    let version = crate::settings::changed();
    LIVE.with(|cell| {
        let mut cell = cell.borrow_mut();
        if cell.as_ref().is_none_or(|l| l.version != version) {
            *cell = Some(Live {
                version,
                typography: crate::settings::typography(),
                glass: crate::settings::glass(),
            });
        }
        cell.clone().expect("just made")
    })
}

/// The interface size minus 15, added to every row size.
fn shift() -> f32 {
    ui_size() - crate::settings::DEFAULT_SIZE
}

/// General's Interface size, 12 to 18 (live).
pub fn ui_size() -> f32 {
    live().typography.ui_size
}

/// Whether the window has glass now (General's Glass, live).
pub fn glass_on() -> bool {
    live().glass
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

/// A comfortable line for text of size `s`.
pub fn line_height(s: f32) -> f32 {
    (s * 4.0 / 3.0).round()
}

// ---- Text roles ----------------------------------------------------------
//
// Text sizes are named by what the text is (Juanjose, 2026-11-26;
// `docs/design/look-refresh-plan.md`, Text, step 18), each a function of
// General's Interface size `n`, so a size given as a closure
// (`move || px(look::small())`) follows a change at once. They keep the
// sizes the app has had (15 at the default `n`): the new scale is a later
// step.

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
    /// Kind letters in completion.
    Badge,
}

impl Role {
    pub const ALL: [Role; 8] = [
        Role::PageTitle,
        Role::Title,
        Role::Body,
        Role::Reading,
        Role::Label,
        Role::Small,
        Role::GroupHeading,
        Role::Badge,
    ];

    /// Its size at Interface size `n`.
    pub fn at(self, n: f32) -> f32 {
        match self {
            Role::PageTitle => n + 9.0,
            Role::Title => n + 1.0,
            Role::Body | Role::Reading => n,
            Role::Label => n - 1.0,
            Role::Small | Role::GroupHeading => n - 2.0,
            Role::Badge => 10.0,
        }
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
/// Kind letters in completion.
pub fn badge() -> f32 {
    Role::Badge.size()
}
/// The code size (General's code size, 10 to 24).
pub fn code() -> f32 {
    live().typography.code_size
}

/// Rendered documents use the interface size and the selected code font.
pub fn document_text() -> nsh_base::TextViewElement {
    nsh_base::text_view()
        .font_family(UI_FONT)
        .body_size(|| Some(reading()))
        .code_family(|| Some(mono_family()))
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
                .line_height(px(line_height(size))),
        );
        TextViewStyles {
            table: Some(table.clone().into()),
            table_header_cell: Some(table.into()),
            ..Default::default()
        }
    })
}

pub fn tab_h() -> f32 {
    20.0 + shift()
}
pub fn tab_track() -> f32 {
    24.0 + shift()
}
/// A pane's tab strip.
pub fn strip() -> f32 {
    29.0 + shift()
}
pub fn control_row() -> f32 {
    20.0 + shift()
}
pub fn control_card() -> f32 {
    26.0 + shift()
}
/// A table's row under a cell.
pub fn dense_row() -> f32 {
    22.0 + shift()
}
/// A list row (the file tree).
pub fn row() -> f32 {
    28.0 + shift()
}

pub const TITLE_BAR: f32 = 31.0;
/// Where the title bar's content starts, clear of the traffic lights.
pub const TITLE_BAR_LEFT: f32 = 78.0;
pub const RADIUS: f32 = 12.0;
pub const CONTROL_RADIUS: f32 = 6.0;
/// Small corners inside code and tables.
pub const CODE_RADIUS: f32 = 4.0;
pub const TAB_PAD: f32 = 8.0;
/// Between panes.
pub const GAP: f32 = 3.0;
/// The room at the window's left, right and bottom.
pub const EDGE: f32 = 7.0;
pub const GAP_2: f32 = 2.0;
pub const GAP_4: f32 = 4.0;
pub const GAP_6: f32 = 6.0;
pub const GAP_8: f32 = 8.0;
pub const GAP_12: f32 = 12.0;
/// The room above and below the Console input's lines: its drawn box is
/// 36 points around a 20-point line (`plan-page.html`'s `.cin`).
pub const INPUT_PAD_Y: f32 = 7.0;
pub const PANE_PAD_X: f32 = 12.0;
pub const PANE_PAD_Y: f32 = 8.0;
pub const ICON_SMALL: f32 = 12.0;
pub const ICON: f32 = 14.0;
pub const ICON_LARGE: f32 = 16.0;
/// Hover tints, as a percentage of the text colour.
pub const ROW_HOVER: f32 = 6.0;
pub const BUTTON_HOVER: f32 = 8.0;
/// Bars float over scrolling content at this opacity.
pub const BAR_ALPHA: f32 = 0.82;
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

/// The window's three column widths (left, middle, right) for `width`, as
/// `app/src/view/layout.rs` divides it: shares of 0.25, 0.5 and 0.25, the left
/// at least 220, the right at least 300 and the middle at least 360.
pub fn column_widths(width: f32, left_share: f32, right_share: f32) -> (f32, f32, f32) {
    let room = (width - 2.0 * EDGE - 2.0 * GAP).max(0.0);
    let right = (room * right_share).max(300.0);
    let left = (room * left_share)
        .max(220.0)
        .min((room - 360.0 - right).max(220.0));
    let middle = (room - left - right).max(360.0);
    (left, middle, right)
}

#[cfg(test)]
mod text_role_tests {
    use super::Role;

    /// The sizes each role had before roles had names (step 18 of the look
    /// refresh renames them and must change no size): `chrome()` 15,
    /// `tab_text()` 14, `small()` 13, `title()` 16, Welcome's titles
    /// `title() + 8`, the kind letter 10, each moving with the Interface
    /// size from its default of 15.
    fn before(role: Role, n: f32) -> f32 {
        let shift = n - 15.0;
        match role {
            Role::PageTitle => 16.0 + shift + 8.0,
            Role::Title => 16.0 + shift,
            Role::Body | Role::Reading => 15.0 + shift,
            Role::Label => 14.0 + shift,
            Role::Small | Role::GroupHeading => 13.0 + shift,
            Role::Badge => 10.0,
        }
    }

    #[test]
    fn every_role_keeps_todays_size_at_every_interface_size() {
        for n in 12..=18 {
            let n = n as f32;
            for role in Role::ALL {
                assert_eq!(role.at(n), before(role, n), "{role:?} at {n}");
                assert!(role.at(n) >= 10.0, "{role:?} at {n} is under 10");
            }
        }
    }
}

// ---- Colours -----------------------------------------------------------

fn hex(c: u32) -> Hsla {
    rgb(c).to_hsla()
}

pub fn both(light: u32, dark: u32) -> AdaptiveColor {
    AdaptiveColor::new(hex(light), hex(dark))
}

fn both_a(light: u32, la: f32, dark: u32, da: f32) -> AdaptiveColor {
    AdaptiveColor::new(hex(light).alpha(la), hex(dark).alpha(da))
}

/// Sandhill's palette: Kit's Default Light and Dark values, with the glass
/// alphas of `app/src/look.rs`.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg: AdaptiveColor,
    pub panel: AdaptiveColor,
    pub line: AdaptiveColor,
    pub text: AdaptiveColor,
    pub muted: AdaptiveColor,
    pub faint: AdaptiveColor,
    pub accent: AdaptiveColor,
    pub chunk: AdaptiveColor,
    pub busy: AdaptiveColor,
    pub ok: AdaptiveColor,
    pub err: AdaptiveColor,
    pub warn: AdaptiveColor,
    /// What fills the window under the panes.
    pub wall: AdaptiveColor,
    /// Kit's title bar colour: notes over a document, around a PDF.
    pub chrome: AdaptiveColor,
    /// The side panes' translucent surface.
    pub glass: AdaptiveColor,
    pub glass_edge: AdaptiveColor,
    pub glass_hi: AdaptiveColor,
    pub cap_bg: AdaptiveColor,
    pub cap_on: AdaptiveColor,
    pub shadow: AdaptiveColor,
    /// `ink(n)`: the text colour at n% opacity.
    text_rgb: (Hsla, Hsla),
}

impl Palette {
    pub fn new(glass: bool) -> Self {
        let (wall_a, glass_a) = if glass {
            (166.0 / 255.0, 0.62)
        } else {
            (1.0, 1.0)
        };
        Palette {
            bg: both(0xFFFFFF, 0x0A0A0A),
            panel: both(0xFAFAFA, 0x0A0A0A),
            line: both(0xE5E5E5, 0x262626),
            text: both(0x0A0A0A, 0xFAFAFA),
            muted: both(0x737373, 0xA3A3A3),
            faint: both_a(0xA3A3A3, 0.9, 0x525252, 0.9),
            accent: both(0x142844, 0x8DACD5),
            chunk: both(0xF5F5F5, 0x262626),
            busy: both(0x06B6D4, 0x22D3EE),
            ok: both(0x22C55E, 0x4ADE80),
            err: both(0xEF4444, 0xF87171),
            warn: both(0xEAB308, 0xFACC15),
            wall: both_a(0xF8F8F8, wall_a, 0x171717, wall_a),
            chrome: both(0xF8F8F8, 0x171717),
            glass: both_a(0xFFFFFF, glass_a, 0x0A0A0A, glass_a),
            glass_edge: both_a(0xE5E5E5, 26.0 / 255.0, 0x262626, 140.0 / 255.0),
            glass_hi: both_a(0xFFFFFF, 0.749, 0xFAFAFA, 0.078),
            cap_bg: both_a(0x0A0A0A, 0.055, 0xFAFAFA, 0.075),
            cap_on: both_a(0xFFFFFF, 1.0, 0xFAFAFA, 0.20),
            shadow: both_a(0x0A0A0A, 56.0 / 255.0, 0x0A0A0A, 179.0 / 255.0),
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

    /// The accent at `alpha`.
    pub fn accent_a(&self, alpha: f32) -> AdaptiveColor {
        self.accent.opacity(alpha)
    }
}

/// The window's own colour over the blur (opaque with Glass off), live.
pub fn wall() -> AdaptiveColor {
    Palette::new(glass_on()).wall
}

/// A translucent pane's surface (opaque with Glass off), live.
pub fn glass_surface() -> AdaptiveColor {
    Palette::new(glass_on()).glass
}

/// The palette (its `wall` and `glass` as at start-up: what follows Glass
/// uses [`wall`] and [`glass_surface`]).
pub fn palette() -> Palette {
    static GLASS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    Palette::new(*GLASS.get_or_init(crate::settings::glass))
}

// ---- Surfaces ----------------------------------------------------------

/// A solid pane (the editor): `bg`, a 1 px glass edge, radius 12, and
/// today's three shadows.
pub fn pane() -> View {
    let p = palette();
    view()
        .bg(p.bg)
        .border_1()
        .border_color(p.glass_edge)
        .rounded(px(RADIUS))
        .overflow_hidden()
        .shadow(pane_shadows(&p, true, false))
        .dark(move |s| s.shadow(pane_shadows(&p, true, true)))
}

/// A translucent side pane: the `glass` surface, with the first two shadows.
pub fn side_pane() -> View {
    let p = palette();
    view()
        .bg(glass_surface)
        .border_1()
        .border_color(p.glass_edge)
        .rounded(px(RADIUS))
        .overflow_hidden()
        .shadow(pane_shadows(&p, false, false))
        .dark(move |s| s.shadow(pane_shadows(&p, false, true)))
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

/// Today's pane shadows for one appearance: an inset highlight, a 1 px
/// contact shadow and, on a lifted pane, a soft drop shadow.
fn pane_shadows(p: &Palette, lifted: bool, dark: bool) -> Vec<BoxShadow> {
    let pick = |c: AdaptiveColor| if dark { c.dark } else { c.light };
    let shadow = pick(p.shadow);
    let mut layers = vec![
        layer(pick(p.glass_hi), 1.0, 0.0, 0.0, true),
        layer(shadow.alpha(shadow.a * 0.13), 1.0, 2.0, 0.0, false),
    ];
    if lifted {
        layers.push(layer(shadow, 10.0, 26.0, -12.0, false));
    }
    layers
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

/// A pane's tab: height 20, `px 8`, round, 14 px text; the picked one is
/// raised on `cap_on`.
pub fn tab(label: &str, picked: bool) -> View {
    tab_with_icon(label, picked, None)
}

/// A tab led by an icon (a document's, in the title bar).
pub fn tab_with_icon(label: &str, picked: bool, lead: Option<AnyElement>) -> View {
    let p = palette();
    let mut t = view()
        .flex_row()
        .items_center()
        .h(px(tab_h()))
        .px(px(TAB_PAD))
        .gap(px(GAP_4))
        .rounded_full()
        .child(lead)
        .child(
            text(label.to_string())
                .text_size(move || px(self::label()))
                .text_color(if picked { p.text } else { p.muted })
                .number_of_lines(1),
        );
    if picked {
        let black = hex(0x0A0A0A);
        t = t
            .bg(p.cap_on)
            .shadow([
                layer(black.alpha(0.06), 0.0, 0.0, 0.5, false),
                layer(black.alpha(0.10), 1.0, 3.0, 0.0, false),
            ])
            .dark(move |s| s.shadow([layer(black.alpha(0.35), 1.0, 2.0, 0.0, false)]));
    } else {
        t = t.hover(move |s| s.bg(p.ink(BUTTON_HOVER)));
    }
    t
}

/// A small coloured dot (connection state, kernel state).
pub fn dot(color: AdaptiveColor) -> View {
    view().size(px(7.0)).rounded_full().bg(color)
}

/// Text on the accent (a primary button).
pub fn primary_text() -> AdaptiveColor {
    both(0xFFFFFF, 0x142844)
}

/// A pane bar's backdrop: its surface's colour (`bg` for the editor, the
/// glass for side panes) at 82%, so scrolling content shows through without
/// tinting text. The surface's own alpha is replaced, not multiplied.
pub fn bar_bg(solid: bool) -> AdaptiveColor {
    let p = palette();
    let surface = if solid { p.bg } else { p.glass };
    surface.map(|c| c.alpha(BAR_ALPHA))
}

/// A bar floating over its pane's scrolling content, at its top.
pub fn floating(bar: View, solid: bool) -> View {
    bar.absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .bg(bar_bg(solid))
}

/// An icon button (`app/src/look.rs` `icon_button`): round (28 wide, a
/// 16 px icon) in the title bar, else 22 wide with a 14 px icon and corner
/// 6; `control_row()` high, muted until pointed at.
pub fn icon_button(name: &str, round: bool, on: impl Fn() -> bool + 'static) -> View {
    let p = palette();
    let name = name.to_string();
    let b = view()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_none()
        .w(px(if round { 28.0 } else { 22.0 }))
        .h(px(control_row()))
        .cursor_pointer()
        .hover(move |s| s.bg(p.ink(BUTTON_HOVER)));
    let b = if round {
        b.rounded_full()
    } else {
        b.rounded(px(CONTROL_RADIUS))
    };
    b.child(
        crate::icons::icon(&name, if round { ICON_LARGE } else { ICON }, p.muted)
            .tint_color(move || if on() { p.text } else { p.muted }),
    )
}

// ---- Reach -------------------------------------------------------------

/// The group a pane bar is (`window::strip_row`): what shows on reach
/// inside it follows the pointer on the bar.
pub const BAR: &str = "bar";

/// How long something shown on reach takes to fade in or out, in
/// milliseconds (the plan's shared rules: hover reveals fade in 0.12 s).
/// nsh jumps instead with the Mac's Reduce Motion on.
pub const REACH_MS: f32 = 120.0;

/// Secondary buttons on a bar, shown on reach (Juanjose, 2026-11-26;
/// `docs/design/look-refresh-plan.md`, idea D): hidden until the pointer
/// is on the bar (`group`, the bar's named group) or the keyboard is on one
/// of them, fading in quickly; always while `shown` (a state that isn't the
/// usual one, so the way back stays visible). Hidden, they keep their room
/// and still take presses.
pub fn reach(buttons: View, group: &'static str, shown: impl Fn() -> bool + 'static) -> View {
    buttons
        .opacity(move || if shown() { 1.0_f32 } else { 0.0 })
        .group_hover_named(group, |s| s.opacity(1.0))
        .focus_within(|s| s.opacity(1.0))
        .transition_opacity()
        .duration(REACH_MS)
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
    view()
        .px(px(GAP_8))
        .py(px(GAP_4))
        .rounded(px(CONTROL_RADIUS))
        .bg(p.panel)
        .border_1()
        .border_color(p.line)
        .shadow_md()
        .child(
            text(label.to_string())
                .text_size(move || px(small()))
                .text_color(p.text)
                .number_of_lines(1),
        )
        .into_element()
}

/// A close button's cross: muted, turning to the text colour under the
/// pointer (today's `close_circle`, Juanjose, 2026-11-14). Its button is the
/// nearest `group()` around it.
pub fn close_cross() -> View {
    let p = palette();
    view()
        .relative()
        .size(px(ICON_SMALL))
        .child(
            view()
                .absolute()
                .inset_0()
                .group_hover(|s| s.opacity(0.0))
                .child(crate::icons::icon("close", ICON_SMALL, p.muted)),
        )
        .child(
            view()
                .absolute()
                .inset_0()
                .opacity(0.0)
                .group_hover(|s| s.opacity(1.0))
                .child(crate::icons::icon("close", ICON_SMALL, p.text)),
        )
}
