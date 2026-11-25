//! What each side pane shows under its strip, by tab. The frames, strips,
//! sizes and buttons around them are `window.rs`'s; screens are built into
//! the arms here as their phases come (the Console, Terminal and Jobs in
//! phase 3, the AI pane in phase 4).
//!
//! Each body fills its pane. Whether a tab's strip floats over its body
//! (so the body starts `strip()` lower) is [`floats`].

pub mod bottom;
pub mod side;

use nsh_core::prelude::*;

use crate::layout::{BottomTab, ConsoleTab, TopTab};
use crate::look::{self, palette};
use crate::workbench::Workbench;

/// Whether a tab's strip floats over its content at 82% (Files, Git, the
/// Console, Jobs and the upper left pane) or stacks above it (Plots, the
/// Viewer, the Terminal and the AI pane), as today's.
pub fn floats(tab: Tab) -> bool {
    match tab {
        Tab::Top(_) => true,
        Tab::Bottom(t) => matches!(t, BottomTab::Files | BottomTab::Git),
        Tab::Console(t) => t != ConsoleTab::Terminal,
        Tab::Agents => false,
    }
}

/// A side pane's tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Top(TopTab),
    Bottom(BottomTab),
    Console(ConsoleTab),
    Agents,
}

/// The left column's upper pane.
pub fn top_body(wb: &Workbench, tab: TopTab) -> AnyElement {
    let what = match tab {
        TopTab::Variables => "see variables",
        TopTab::Kernels => "use kernels",
        TopTab::Help => "read help",
        TopTab::Packages => "see packages",
    };
    let body = wb.clone();
    crate::window::restricted_or(wb, what, true, move || match tab {
        TopTab::Variables => side::variables::pane(&body).into_element(),
        TopTab::Kernels => empty_note("Kernels come in phase 3.", true),
        TopTab::Help => side::help::pane(&body).into_element(),
        TopTab::Packages => empty_note("Packages come in phase 3.", true),
    })
}

/// The left column's lower pane.
pub fn bottom_body(wb: &Workbench, tab: BottomTab) -> AnyElement {
    match tab {
        BottomTab::Files => crate::tree::files_pane(wb).into_element(),
        BottomTab::Git => crate::window::restricted_or(wb, "use Git", true, || {
            empty_note("Git comes in phase 3.", true)
        }),
        BottomTab::Plots => side::plots::pane(wb).into_element(),
        BottomTab::Viewer => empty_note("The Viewer comes in phase 3.", false),
    }
}

/// The pane under the editor.
pub fn console_body(wb: &Workbench, tab: ConsoleTab) -> AnyElement {
    let (what, floating) = match tab {
        ConsoleTab::Console => ("run code", true),
        ConsoleTab::Terminal => ("use the Terminal", false),
        ConsoleTab::Jobs => ("run jobs", true),
    };
    let contents = wb.clone();
    crate::window::restricted_or(wb, what, floating, move || {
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

/// The AI pane.
pub fn agents_body(_wb: &Workbench) -> AnyElement {
    empty_note("The AI pane comes in phase 4.", false)
}

/// A faint line in the middle of an unbuilt pane.
pub fn empty_note(note: &str, floating: bool) -> AnyElement {
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .pt(px(if floating { look::strip() } else { 0.0 }))
        .child(
            text(note.to_string())
                .text_size(px(look::small()))
                .text_color(palette().faint),
        )
        .into_element()
}
