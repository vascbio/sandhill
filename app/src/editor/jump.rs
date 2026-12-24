//! The editor's bar (Juanjose's design for the window, 2026-11-28,
//! `docs/design/xcode-layout-plan.md`, question 325): one bar over the open
//! file, as high as the side columns' icon tabs, so the panes' first rows
//! line up.
//!
//! It names no file (Juanjose, 2026-11-29: "do not show the file names in
//! the left corner of the editor."; the file's tab in the title bar names
//! it): its left is empty. At its right, Run (Run All for a notebook), the
//! kernel picker and Save, the file's length (always, as the settled rule
//! has it), then file history, the outline and wrap. The outline, which the
//! file's chevron also opened, opens from its button or ⋯, under the bar's
//! start. Short of room it folds, in this order ([`fold`]): file history,
//! the outline and wrap go under ⋯; then Save shows as its icon. What the
//! drawings have no place for (a notebook's AI questions and Suggest, a
//! script's Run as job) waits under ⋯ too.

use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::prelude::*;

use crate::look::{self, palette};
use crate::notebook;
use crate::viewers::{self, bar_button};
use crate::workbench::Workbench;

/// The bar's room at its left and right.
const PAD_LEFT: f32 = 12.0;
const PAD_RIGHT: f32 = 6.0;

/// How far the bar has folded, short of room; each step keeps the ones
/// before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fold {
    /// Everything shows.
    None,
    /// File history, the outline and wrap are under ⋯.
    Tools,
    /// Save shows as its icon.
    SaveIcon,
}

/// What the bar's parts need, in points, each with the space after it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Needs {
    /// What never folds: Run (or the file's own actions), the kernel and
    /// the file's length.
    pub actions: f32,
    /// Save with its name; 0 for a file with nothing to save.
    pub save: f32,
    /// Save as its icon.
    pub save_icon: f32,
    /// File history, the outline and wrap; 0 for none.
    pub tools: f32,
    /// ⋯.
    pub more: f32,
    /// Whether ⋯ shows even with room: the file has items of its own there.
    pub extras: bool,
}

/// How far a bar `width` points wide folds to fit `needs`: the first step
/// that fits, else the last.
pub fn fold(width: f32, needs: &Needs) -> Fold {
    let n = needs;
    let fits = |save: f32, tail: f32| PAD_LEFT + PAD_RIGHT + n.actions + save + tail <= width;
    let extras = if n.extras { n.more } else { 0.0 };
    if fits(n.save, n.tools + extras) {
        return Fold::None;
    }
    // Once the tools are under ⋯, it shows.
    let more = if n.tools > 0.0 || n.extras {
        n.more
    } else {
        0.0
    };
    if fits(n.save, more) {
        Fold::Tools
    } else {
        Fold::SaveIcon
    }
}

/// What the open file is, for its bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    None,
    Preview,
    H5ad,
    /// An image tab (`crate::images`): its place and zoom fill the bar.
    Image,
    Document,
    Notebook,
    /// A Quarto document as one page (`crate::quarto_page`).
    Page,
}

/// The parts the open file's bar has, read once per file.
#[derive(Clone, Debug, PartialEq)]
struct Parts {
    kind: Kind,
    /// The file as the project knows it (or its full path, outside it).
    rel: String,
    /// A script's language, when it runs line by line.
    script: Option<String>,
    markdown: bool,
    /// A text file's colouring, when it can change.
    colouring: Option<String>,
    job: bool,
    /// The cell whose kind of file Wrap follows, when it wraps at all.
    wrap: Option<usize>,
}

fn parts(wb: &Workbench, kind: Kind) -> Parts {
    let rel = wb.open_file.get_untracked().unwrap_or_default();
    let document = kind == Kind::Document;
    let colouring = if document {
        wb.notebook.with_untracked(|n| {
            let n = n.as_ref().filter(|n| n.can_recolour())?;
            let current = n.language.clone().unwrap_or_else(|| "text".into());
            Some(
                notebook::COLOURINGS
                    .iter()
                    .find(|(key, _)| *key == current)
                    .map_or("Plain text", |(_, label)| label)
                    .to_string(),
            )
        })
    } else {
        None
    };
    let wrap = match kind {
        Kind::Document | Kind::Page => viewers::wrapped(wb, 0).map(|_| 0),
        Kind::Notebook => wb.notebook.with_untracked(|n| {
            n.as_ref().and_then(|n| {
                n.cells
                    .iter()
                    .position(|c| c.kind == notebook::CellKind::Code)
            })
        }),
        _ => None,
    }
    .filter(|ix| viewers::wrapped(wb, *ix).is_some());
    Parts {
        kind,
        rel,
        script: document.then(|| viewers::script_language(wb)).flatten(),
        markdown: document && viewers::markdown_switch(wb).is_some(),
        colouring,
        job: document && viewers::is_job_script(wb),
        wrap,
    }
}

impl Parts {
    fn editable(&self) -> bool {
        matches!(self.kind, Kind::Document | Kind::Notebook | Kind::Page)
    }

    /// Whether ⋯ has items of the file's own, shown even with room.
    fn extras(&self) -> bool {
        matches!(self.kind, Kind::Notebook | Kind::Page) || self.job
    }
}

/// The width of `words` in the interface font at `size`.
fn words(words: &str, size: f32) -> f32 {
    measure_text(&format!("{size}px {}", look::UI_FONT), words).0
}

/// A bar button's width, with its icon or not.
fn bar_button_width(symbol: bool, label: &str) -> f32 {
    let label = if label.is_empty() {
        0.0
    } else {
        words(label, look::label())
    };
    let icon = if symbol { look::icon() } else { 0.0 };
    let gap = if symbol && label > 0.0 {
        look::GAP_4
    } else {
        0.0
    };
    2.0 * look::TAB_PAD + icon + gap + label
}

/// What `parts` need, with the kernel picker showing `kernel` and the
/// file's length reading `length`.
fn needs(parts: &Parts, kernel: &str, length: &str) -> Needs {
    let gap = look::GAP_4;
    let chevron = look::icon_small();
    let label = look::label();
    let kernel_picker =
        6.0 + look::icon() + gap + words(kernel, label) + gap + 7.0 + gap + chevron + 8.0 + gap;
    let mut actions = 0.0;
    match parts.kind {
        Kind::Notebook => actions += bar_button_width(true, "Run All") + gap + kernel_picker,
        Kind::Page => {
            actions += bar_button_width(true, "Run All") + gap + kernel_picker;
            if !length.is_empty() {
                actions += words(length, look::small()) + gap;
            }
        }
        Kind::Document => {
            if parts.markdown {
                actions += bar_button_width(false, "Rendered view") + gap;
            }
            if parts.script.is_some() {
                actions += bar_button_width(true, "Run") + gap + kernel_picker;
            }
            if let Some(colouring) = &parts.colouring {
                actions += bar_button_width(false, colouring) + gap + chevron + gap;
            }
            if !length.is_empty() {
                actions += words(length, look::small()) + gap;
            }
        }
        _ => {}
    }
    let button = look::tab_track() + gap;
    let (save, save_icon, tools) = if parts.editable() {
        let divider = 1.0 + 2.0 * 3.0 + gap;
        let wrap = if parts.wrap.is_some() { button } else { 0.0 };
        (
            bar_button_width(true, "Save") + gap,
            button,
            divider + 2.0 * button + wrap,
        )
    } else {
        (0.0, 0.0, 0.0)
    };
    Needs {
        actions,
        save,
        save_icon,
        tools,
        more: button,
        extras: parts.extras(),
    }
}

/// The editor's bar, over the open file.
pub fn bar(wb: &Workbench) -> View {
    let p = palette();
    let (nb, media, h5ad, open) = (wb.notebook, wb.media, wb.h5ad, wb.open_file);
    let image = wb.images.doc;
    let kind = computed(move || {
        if media.with(Option::is_some) {
            Kind::Preview
        } else if h5ad.with(Option::is_some) {
            Kind::H5ad
        } else if image.with(Option::is_some) {
            Kind::Image
        } else {
            match nb.with(|n| n.as_ref().map(|n| (n.single_editor(), n.quarto_source()))) {
                Some((_, true)) => Kind::Page,
                Some((true, false)) => Kind::Document,
                Some((false, false)) => Kind::Notebook,
                None => Kind::None,
            }
        }
    });
    let parts_wb = wb.clone();
    let parts = computed(move || {
        let _ = open.get();
        let kind = kind.get();
        untracked(|| parts(&parts_wb, kind))
    });
    let kernel_wb = wb.clone();
    let kernel = computed(move || crate::cells::kernel_label(&kernel_wb));
    let length_wb = wb.clone();
    let length = computed(move || crate::editor::outline::length(&length_wb).unwrap_or_default());
    let width = signal(0.0_f32);
    let folded = computed(move || {
        let width = width.get();
        if width <= 0.0 {
            return Fold::None;
        }
        let parts = parts.get();
        if matches!(
            parts.kind,
            Kind::Preview | Kind::H5ad | Kind::Image | Kind::None
        ) {
            return Fold::None;
        }
        fold(width, &needs(&parts, &kernel.get(), &length.get()))
    });
    // The outline's list opens under the bar's start, from the outline
    // button or ⋯ (it opened under the file's name, gone since 2026-11-29).
    let outline_anchor = element_ref();
    let build_wb = wb.clone();
    view()
        .relative()
        .flex_row()
        .items_center()
        .flex_none()
        .on_press(crate::window::fills_on_double_click(
            wb.layout,
            crate::layout::Panel::Editor,
        ))
        .h(move || px(look::side_bar()))
        .pl(px(PAD_LEFT))
        .pr(px(PAD_RIGHT))
        .gap(px(look::GAP_4))
        .overflow_hidden()
        .border_b(px(look::HAIRLINE))
        .border_b_color(p.line)
        .test_id("jump-bar")
        .on_layout(move |bounds: &Bounds<Points>| {
            let w = bounds.size.width.0;
            if (width.get_untracked() - w).abs() > 0.5 {
                width.set(w);
            }
        })
        // The outline's anchor: the bar's contents, so a press on its
        // button or ⋯ is not one outside it (which would close it, and the
        // button open it again).
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .element_ref(&outline_anchor)
                .child(dynamic(move || {
                    let parts = parts.get();
                    let folded = folded.get();
                    contents(&build_wb, &parts, folded)
                })),
        )
        .child(crate::editor::outline::popup_under(wb, outline_anchor))
}

/// The bar's contents for `parts`, folded to `folded`: no file's name, its
/// buttons at the right.
fn contents(wb: &Workbench, parts: &Parts, folded: Fold) -> AnyElement {
    if parts.kind == Kind::None {
        return view().flex_1().into_element();
    }
    // An image tab's bar is its own, from its start (the drawings'
    // `ivbar`).
    if parts.kind == Kind::Image {
        return crate::images::bar::bar(wb).into_element();
    }
    let mut row = view()
        .flex_1()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .gap(px(look::GAP_4))
        .child(view().flex_1().min_w(px(0.0)));
    match parts.kind {
        Kind::Preview => {
            return row.child(viewers::media_bar(wb).flex_none()).into_element();
        }
        Kind::H5ad => {
            return row
                .child(crate::h5ad::toolbar(wb).flex_none())
                .into_element();
        }
        Kind::Notebook => {
            let run_all = wb.clone();
            row = row
                .child(
                    bar_button(Some("run"), "Run All")
                        .test_id("run-all")
                        .on_press(move || run_all.run_all()),
                )
                .child(crate::cells::kernel_capsule(wb, wb.notebook, wb.session));
        }
        Kind::Page => {
            let run_all = wb.clone();
            row = row
                .child(
                    bar_button(Some("run"), "Run All")
                        .test_id("run-all")
                        .on_press(move || crate::quarto_page::run_all(&run_all)),
                )
                .child(crate::cells::kernel_capsule(wb, wb.notebook, wb.session));
        }
        Kind::Document => {
            row = row.child(viewers::markdown_switch(wb));
            if let Some(language) = &parts.script {
                row = row
                    .child(viewers::run_line_button(wb, language.clone()))
                    .child(crate::cells::kernel_capsule(wb, wb.notebook, wb.session));
            }
            row = row.child(viewers::colouring_button(wb));
        }
        Kind::None | Kind::Image => {}
    }
    let (dirty, save) = (wb.dirty, wb.clone());
    row = row.child(if folded >= Fold::SaveIcon {
        viewers::save_icon_button(dirty, move || save.save())
    } else {
        viewers::save_button(dirty, move || save.save())
    });
    // The file's length always shows, at the right before the outline
    // (editor-and-kernels.md; Juanjose after stage 2).
    if matches!(parts.kind, Kind::Document | Kind::Page) {
        row = row.child(crate::editor::outline::size_label(wb));
    }
    if folded == Fold::None {
        row = row
            .child(look::capsule_divider())
            .child(history_button(wb, &parts.rel))
            .child(crate::editor::outline::button(wb))
            .child(parts.wrap.and_then(|ix| viewers::wrap_button(wb, ix)));
    }
    if folded >= Fold::Tools || parts.extras() {
        row = row.child(more_button(wb, parts, folded >= Fold::Tools));
    }
    row.into_element()
}

/// The file's history, in the editor in place of the file.
fn history_button(wb: &Workbench, rel: &str) -> View {
    let (wb, rel) = (wb.clone(), rel.to_string());
    look::icon_button("history", false, || false)
        .test_id("jump-history")
        .tooltip(look::tip("File history"))
        .on_press(move || crate::editor::history::open(&wb, &rel))
}

/// ⋯: what folded away (`tools`), then the file's own items.
fn more_button(wb: &Workbench, parts: &Parts, tools: bool) -> View {
    let (wb, parts) = (wb.clone(), parts.clone());
    look::icon_button("more", false, || false)
        .test_id("jump-more")
        .tooltip(look::tip("More"))
        .on_press(move || more_menu(&wb, &parts, tools))
}

fn more_menu(wb: &Workbench, parts: &Parts, tools: bool) {
    let mut items = Vec::new();
    if tools {
        let (history, outline) = (wb.clone(), wb.clone());
        let rel = parts.rel.clone();
        items.push(
            MenuItem::new("File History…")
                .on_select(move || crate::editor::history::open(&history, &rel)),
        );
        items.push(
            MenuItem::new("Outline").on_select(move || crate::editor::outline::toggle(&outline)),
        );
        if let Some(ix) = parts.wrap {
            let wrap = wb.clone();
            items.push(
                MenuItem::new("Wrap long lines")
                    .checked(viewers::wrapped(wb, ix).unwrap_or(false))
                    .on_select(move || viewers::toggle_wrap(&wrap, ix)),
            );
        }
    }
    let mut own = Vec::new();
    if matches!(parts.kind, Kind::Notebook | Kind::Page) {
        use crate::agents::cell_ai::{NotebookAction, ask_about_notebook};
        let labels = match parts.kind {
            Kind::Page => ["Explain this document", "Improve this document"],
            _ => ["Explain this notebook", "Improve this notebook"],
        };
        let actions = [NotebookAction::Explain, NotebookAction::Improve];
        for (label, action) in labels.into_iter().zip(actions) {
            let wb = wb.clone();
            own.push(MenuItem::new(label).on_select(move || ask_about_notebook(&wb, action)));
        }
    }
    if parts.kind == Kind::Notebook {
        let suggesting = crate::settings::general().ghost_cells;
        own.push(
            MenuItem::new("Suggest the next cell after each run")
                .checked(suggesting)
                .on_select(move || crate::settings::save_flag("ghostCells", !suggesting)),
        );
        // A Quarto document shown as cells goes back to its page.
        if wb.notebook.with_untracked(|n| {
            n.as_ref()
                .is_some_and(|n| n.format == notebook::Format::Quarto)
        }) {
            let page = wb.clone();
            own.push(
                MenuItem::new("Show as Page")
                    .on_select(move || crate::quarto_page::show_as_page(&page)),
            );
        }
    }
    if parts.kind == Kind::Page {
        let (clear, insert, cells) = (wb.clone(), wb.clone(), wb.clone());
        own.push(
            MenuItem::new("Clear All Results")
                .on_select(move || crate::quarto_page::clear_all(&clear)),
        );
        own.push(
            MenuItem::new("Insert Chunk")
                .shortcut(crate::quarto_page::INSERT_CHUNK)
                .on_select(move || crate::quarto_page::code::insert_chunk(&insert)),
        );
        // Today's cell view, until phase 4 of the plan.
        own.push(
            MenuItem::new("Show as Cells")
                .on_select(move || crate::quarto_page::show_as_cells(&cells)),
        );
    }
    if parts.job {
        let job = wb.clone();
        own.push(MenuItem::new("Run as job").on_select(move || viewers::run_as_job(&job)));
    }
    if !items.is_empty() && !own.is_empty() {
        items.push(MenuItem::separator());
    }
    items.extend(own);
    drop(popup_menu(items));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The drawings' two files, with widths near what the system font gives
    /// their buttons. The bar names no file (Juanjose, 2026-11-29), so all
    /// of it is for the buttons.
    fn script() -> Needs {
        Needs {
            actions: 250.0,
            save: 62.0,
            save_icon: 27.0,
            tools: 88.0,
            more: 27.0,
            extras: false,
        }
    }

    fn notebook() -> Needs {
        Needs {
            actions: 221.0,
            save: 62.0,
            save_icon: 27.0,
            tools: 88.0,
            more: 27.0,
            extras: true,
        }
    }

    #[test]
    fn with_room_everything_shows() {
        assert_eq!(fold(854.0, &script()), Fold::None);
        assert_eq!(fold(854.0, &notebook()), Fold::None);
    }

    #[test]
    fn without_the_files_name_the_old_opening_middle_shows_everything() {
        // At 504 (the old opening size's middle column) history, the
        // outline and wrap folded under ⋯ while the name took its room.
        assert_eq!(fold(504.0, &script()), Fold::None);
        assert_eq!(fold(504.0, &notebook()), Fold::None);
        // The pads, the actions, Save and the tools: 418 points.
        assert_eq!(fold(418.0, &script()), Fold::None);
        assert_eq!(fold(417.0, &script()), Fold::Tools);
    }

    #[test]
    fn short_of_room_the_tools_fold_then_save_shows_as_its_icon() {
        assert_eq!(fold(400.0, &script()), Fold::Tools);
        assert_eq!(fold(400.0, &notebook()), Fold::Tools);
        assert_eq!(fold(350.0, &script()), Fold::SaveIcon);
    }

    #[test]
    fn the_steps_come_in_order() {
        let n = script();
        let mut last = Fold::None;
        for width in (200..900).rev().map(|w| w as f32) {
            let now = fold(width, &n);
            assert!(now >= last, "{width}: {now:?} after {last:?}");
            last = now;
        }
        assert_eq!(last, Fold::SaveIcon);
    }

    #[test]
    fn a_file_with_nothing_to_fold_needs_only_its_actions() {
        let n = Needs {
            save: 0.0,
            save_icon: 0.0,
            tools: 0.0,
            extras: false,
            ..script()
        };
        // The pads and the actions: 268 points.
        assert_eq!(fold(268.0, &n), Fold::None);
        assert_eq!(fold(267.0, &n), Fold::SaveIcon);
    }
}
