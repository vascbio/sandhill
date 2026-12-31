//! What each pane shows under its bar, by tab. The frames, bars, sizes and
//! buttons around them are `window.rs`'s; the editor's are `cells.rs`'s.
//!
//! Each body fills its pane. A side column's icon tabs (and, for a pane
//! with tools, the row naming it under them) float over its body, so the
//! body starts [`bar_over`] lower; the Console's strip floats the same way
//! over its transcript ([`floats`]). They do on Liquid Glass; elsewhere every
//! bar stands above its pane.

pub mod bottom;
pub mod files;
pub mod git;
pub mod import;
pub mod kernels;
pub mod packages;
pub mod pipeline_map;
pub mod side;
pub mod signal;
pub mod viewer;

use nsh_core::prelude::*;

use crate::layout::{ConsoleTab, LeftTab, RightTab};
use crate::look::{self, palette};
use crate::workbench::Workbench;

/// A pane's tab: a side column's icon tab, or one of the Console's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Left(LeftTab),
    Right(RightTab),
    Console(ConsoleTab),
}

/// Whether a tab's bar floats over its content (tracked). On Liquid Glass
/// the content slides under it (Juanjose, 2026-12-31, Q1730), but for what
/// can't: the Terminal's and a job's log, whose grid begins at its first
/// line, and the Viewer, whose page is a web page of its own. Elsewhere none
/// does since pane bars became solid (Juanjose after stage 3, question 380):
/// every bar stands above its pane, and [`bar_over`] is 0.
pub fn floats(tab: Tab) -> bool {
    look::liquid::on()
        && !matches!(
            tab,
            Tab::Console(ConsoleTab::Terminal | ConsoleTab::Jobs) | Tab::Right(RightTab::Viewer)
        )
}

/// `list`, the scroll view that fills `tab`'s pane, under what floats over
/// it: it begins that much lower and its scroll bar keeps clear, and a row
/// brought into view stops under the bars, not behind them. `own` is the
/// height of the pane's own row over the list (a filter), which stands above
/// the list where no bar floats.
pub fn under_bars(tab: Tab, list: Scroll, own: impl Fn() -> f32 + Copy + 'static) -> Scroll {
    let over = move || EdgeInsets {
        top: px(if floats(tab) {
            bar_over(tab) + own()
        } else {
            0.0
        }),
        ..EdgeInsets::default()
    };
    list.mt(move || px(if floats(tab) { 0.0 } else { own() }))
        .content_inset(over)
        .scrollbar_inset(over)
}

/// `row`, a side pane's own row over its list (a filter), under the
/// column's bars.
pub fn own_row(tab: Tab, row: impl IntoElement) -> View {
    view()
        .absolute()
        .top(move || px(bar_over(tab)))
        .left(px(0.0))
        .right(px(0.0))
        .child(look::liquid::scroll_edge(
            move || floats(tab),
            look::liquid::Edge::SideRow,
        ))
        .child(row)
}

/// Whether a side pane has tools, shown in a row under the icon tabs
/// (today's strip tools: Files', Git's and Packages'; no right tab has any
/// since Plots went, 2026-12-07). The picked tab names the pane, so the
/// row names it only while the tab is too narrow to (Juanjose,
/// 2026-12-20).
pub fn has_head(tab: Tab) -> bool {
    matches!(
        tab,
        Tab::Left(LeftTab::Files | LeftTab::Git | LeftTab::Packages)
    )
}

/// What floats over a pane's body, so it starts this much lower: the title
/// bar and a side column's icon tabs, and the row naming the pane when it has
/// tools or the open conversation's; the Console's strip; nothing over a pane
/// whose bar stacks (tracked).
pub fn bar_over(tab: Tab) -> f32 {
    if !floats(tab) {
        return 0.0;
    }
    match tab {
        Tab::Console(_) => look::pane_head(),
        _ if has_head(tab) || tab == Tab::Right(RightTab::Ai) => {
            look::liquid::title_over() + look::side_bar() + look::pane_head()
        }
        _ => look::liquid::title_over() + look::side_bar(),
    }
}

/// A side pane's name, as its icon tab's tooltip and the row under the
/// tabs say it.
pub fn name(tab: Tab) -> &'static str {
    match tab {
        Tab::Left(LeftTab::Files) => "Files",
        Tab::Left(LeftTab::Variables) => "Variables",
        Tab::Left(LeftTab::Git) => "Git",
        Tab::Left(LeftTab::Packages) => "Packages",
        Tab::Right(RightTab::Ai) => "AI",
        Tab::Right(RightTab::Viewer) => "Viewer",
        Tab::Right(RightTab::Help) => "Help",
        Tab::Console(ConsoleTab::Console) => "Console",
        Tab::Console(ConsoleTab::Terminal) => "Terminal",
        Tab::Console(ConsoleTab::Jobs) => "Jobs",
    }
}

/// The left column's pane.
pub fn left_body(wb: &Workbench, tab: LeftTab) -> AnyElement {
    let body = wb.clone();
    match tab {
        LeftTab::Files => crate::tree::files_pane(wb).into_element(),
        LeftTab::Git => {
            crate::window::restricted_or(wb, "use Git", Tab::Left(tab), move || git::pane(&body))
        }
        _ => {
            let what = match tab {
                LeftTab::Variables => "see variables",
                _ => "see packages",
            };
            crate::window::restricted_or(wb, what, Tab::Left(tab), move || match tab {
                LeftTab::Variables => side::variables::pane(&body).into_element(),
                _ => packages::pane(&body),
            })
        }
    }
}

/// The right column's pane.
pub fn right_body(wb: &Workbench, tab: RightTab) -> AnyElement {
    match tab {
        RightTab::Ai => crate::agents::pane(wb),
        RightTab::Viewer => viewer::pane(wb),
        RightTab::Help => {
            let body = wb.clone();
            crate::window::restricted_or(wb, "read help", Tab::Right(tab), move || {
                side::help::pane(&body).into_element()
            })
        }
    }
}

/// The pane under the editor.
pub fn console_body(wb: &Workbench, tab: ConsoleTab) -> AnyElement {
    let what = match tab {
        ConsoleTab::Console => "run code",
        ConsoleTab::Terminal => "use the Terminal",
        ConsoleTab::Jobs => "run jobs",
    };
    let contents = wb.clone();
    crate::window::restricted_or(wb, what, Tab::Console(tab), move || {
        if tab == ConsoleTab::Console {
            return bottom::pane(&contents, tab).into_element();
        }
        // Native views have their own AppKit surface and must leave it
        // when the tab disappears. Their buffers live in the workbench.
        let layout = contents.layout;
        let contents = contents.clone();
        when(
            move || {
                layout.console_tab.get() == tab
                    && layout.visible(crate::layout::Panel::Console)
                    && !layout.collapsed(crate::layout::Panel::Console)
            },
            move || bottom::pane(&contents, tab),
        )
        .into_element()
    })
}

/// The buttons a tab puts in its bar: the Console's after its tabs, the
/// Terminal's "+" and its terminals' tabs there too (Juanjose, 2026-12-14,
/// Q1354), a side pane's in the row naming it. A flexible space when it
/// has none.
pub fn tools(wb: &Workbench, tab: Tab) -> View {
    match tab {
        Tab::Console(ConsoleTab::Console) => bottom::console_tools(wb),
        Tab::Console(ConsoleTab::Terminal) => bottom::terminal_tools(wb),
        Tab::Left(LeftTab::Files) => files::tools(wb),
        Tab::Left(LeftTab::Git) => git::tools(wb),
        Tab::Left(LeftTab::Packages) => packages::tools(wb),
        _ => view().flex_1(),
    }
}

/// The check aid's commands of the side panes (`src/checks.rs`): `None`
/// when `command` is none of theirs.
pub(crate) fn checks(
    wb: &Workbench,
    command: &str,
    arg: &str,
) -> Option<Result<Option<String>, String>> {
    bottom::checks::run(wb, command, arg)
        .or_else(|| side::checks::run(wb, command, arg))
        .or_else(|| files::checks(wb, command, arg))
        .or_else(|| viewer::checks(wb, command, arg))
        .or_else(|| git::checks(wb, command, arg))
        .or_else(|| packages::checks(wb, command, arg))
        .or_else(|| import::checks(wb, command, arg))
        .or_else(|| kernels::checks(wb, command, arg))
}

/// A faint line in the middle of an unbuilt pane.
pub fn empty_note(note: &str, tab: Tab) -> AnyElement {
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .pt(move || px(bar_over(tab)))
        .child(
            text(note.to_string())
                .text_size(move || px(look::small()))
                .text_color(palette().faint),
        )
        .into_element()
}
