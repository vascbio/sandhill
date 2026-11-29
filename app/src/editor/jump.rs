//! The editor's jump bar (Juanjose's design for the window, 2026-11-28,
//! `docs/design/xcode-layout-plan.md`, question 325): one bar over the open
//! file, as high as the side columns' icon tabs, so the panes' first rows
//! line up.
//!
//! At its left, the file's path below the project: its folders by name,
//! then the file with its icon, whose chevron lists its cells, headings or
//! functions (the outline). At its right, Run (Run All for a notebook), the
//! kernel picker and Save, then file history, the outline and wrap. Short of
//! room it folds, in this order ([`fold`]): file history, the outline and
//! wrap go under ⋯; Save shows as its icon; the folders fold into "…",
//! which lists them when clicked. What the drawings have no place for (a
//! notebook's AI questions and Suggest, a script's Run as job) waits under
//! ⋯ too.

use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::prelude::*;

use crate::icons::{icon, picture};
use crate::look::{self, palette};
use crate::notebook;
use crate::viewers::{self, bar_button};
use crate::workbench::Workbench;

/// The bar's room at its left and right.
const PAD_LEFT: f32 = 12.0;
const PAD_RIGHT: f32 = 6.0;
/// The least space kept between the path and what follows it.
const SPACE: f32 = 12.0;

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
    /// The folders are folded into "…".
    Folders,
}

/// What the bar's parts need, in points, each with the space after it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Needs {
    /// The whole path: the folders, then the file.
    pub path: f32,
    /// "…", then the file.
    pub folded_path: f32,
    /// What never folds: Run (or the file's own actions) and the kernel.
    pub actions: f32,
    /// Save with its name; 0 for a file with nothing to save.
    pub save: f32,
    /// Save as its icon.
    pub save_icon: f32,
    /// The file's size, file history, the outline and wrap; 0 for none.
    pub tools: f32,
    /// ⋯.
    pub more: f32,
    /// Whether ⋯ shows even with room: the file has items of its own there.
    pub extras: bool,
}

/// How far a bar `width` points wide folds to fit `needs`: the first step
/// that fits, else the last, where the file's name gives way.
pub fn fold(width: f32, needs: &Needs) -> Fold {
    let n = needs;
    let fits = |path: f32, save: f32, tail: f32| {
        PAD_LEFT + PAD_RIGHT + SPACE + path + n.actions + save + tail <= width
    };
    let extras = if n.extras { n.more } else { 0.0 };
    if fits(n.path, n.save, n.tools + extras) {
        return Fold::None;
    }
    // Once the tools are under ⋯, it shows.
    let more = if n.tools > 0.0 || n.extras {
        n.more
    } else {
        0.0
    };
    let save_icon = if n.save > 0.0 { n.save_icon } else { 0.0 };
    if fits(n.path, n.save, more) {
        Fold::Tools
    } else if fits(n.path, save_icon, more) {
        Fold::SaveIcon
    } else {
        Fold::Folders
    }
}

/// What the open file is, for its bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    None,
    Preview,
    H5ad,
    Document,
    Notebook,
}

/// The parts the open file's bar has, read once per file.
#[derive(Clone, Debug, PartialEq)]
struct Parts {
    kind: Kind,
    /// The file as the project knows it (or its full path, outside it).
    rel: String,
    /// The folders shown before it, each with its path from the project.
    folders: Vec<(String, String)>,
    /// Outside the project: the folders are always "…".
    outside: bool,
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
    let outside = rel.starts_with('/');
    let mut folders = Vec::new();
    if !outside {
        let mut at = String::new();
        let names: Vec<&str> = rel.split('/').filter(|p| !p.is_empty()).collect();
        for name in names.iter().take(names.len().saturating_sub(1)) {
            at = if at.is_empty() {
                (*name).to_string()
            } else {
                format!("{at}/{name}")
            };
            folders.push(((*name).to_string(), at.clone()));
        }
    }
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
        Kind::Document => viewers::wrapped(wb, 0).map(|_| 0),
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
        folders,
        outside,
        script: document.then(|| viewers::script_language(wb)).flatten(),
        markdown: document && viewers::markdown_switch(wb).is_some(),
        colouring,
        job: document && viewers::is_job_script(wb),
        wrap,
    }
}

impl Parts {
    fn editable(&self) -> bool {
        matches!(self.kind, Kind::Document | Kind::Notebook)
    }

    /// Whether ⋯ has items of the file's own, shown even with room.
    fn extras(&self) -> bool {
        self.kind == Kind::Notebook || self.job
    }

    fn file_name(&self) -> &str {
        self.rel.rsplit('/').next().unwrap_or(&self.rel)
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

/// What `parts` need, with the kernel picker showing `kernel`.
fn needs(parts: &Parts, kernel: &str) -> Needs {
    let gap = look::GAP_4;
    let chevron = look::icon_small();
    let label = look::label();
    let file = chevron + look::icon_gap() + words(parts.file_name(), label) + gap + chevron;
    let folder = |name: &str| words(name, label) + gap + chevron + gap;
    let path = if parts.outside && !parts.rel.is_empty() {
        folder("…") + file
    } else {
        parts.folders.iter().map(|(n, _)| folder(n)).sum::<f32>() + file
    };
    let folded_path = if parts.folders.is_empty() && !parts.outside {
        file
    } else {
        folder("…") + file
    };
    let kernel_picker =
        6.0 + look::icon() + gap + words(kernel, label) + gap + 7.0 + gap + chevron + 8.0 + gap;
    let mut actions = 0.0;
    match parts.kind {
        Kind::Notebook => actions += bar_button_width(true, "Run All") + gap + kernel_picker,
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
        }
        _ => {}
    }
    let button = look::tab_track() + gap;
    let (save, save_icon, tools) = if parts.editable() {
        let size = if parts.kind == Kind::Document {
            words("30,001 ln", look::small()) + gap
        } else {
            0.0
        };
        let divider = 1.0 + 2.0 * 3.0 + gap;
        let wrap = if parts.wrap.is_some() { button } else { 0.0 };
        (
            bar_button_width(true, "Save") + gap,
            button,
            size + divider + 2.0 * button + wrap,
        )
    } else {
        (0.0, 0.0, 0.0)
    };
    Needs {
        path,
        folded_path,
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
    let kind = computed(move || {
        if media.with(Option::is_some) {
            Kind::Preview
        } else if h5ad.with(Option::is_some) {
            Kind::H5ad
        } else {
            match nb.with(|n| n.as_ref().map(|n| n.single_editor())) {
                Some(true) => Kind::Document,
                Some(false) => Kind::Notebook,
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
    let width = signal(0.0_f32);
    let folded = computed(move || {
        let width = width.get();
        if width <= 0.0 {
            return Fold::None;
        }
        let parts = parts.get();
        if matches!(parts.kind, Kind::Preview | Kind::H5ad | Kind::None) {
            return Fold::None;
        }
        fold(width, &needs(&parts, &kernel.get()))
    });
    // The outline's list opens under the file's name, from its chevron, the
    // outline button or ⋯.
    let file_anchor = element_ref();
    let build_wb = wb.clone();
    view()
        .relative()
        .flex_row()
        .items_center()
        .flex_none()
        .h(move || px(look::side_bar()))
        .pl(px(PAD_LEFT))
        .pr(px(PAD_RIGHT))
        .gap(px(look::GAP_4))
        .overflow_hidden()
        .border_b(px(1.0))
        .border_b_color(p.line)
        .test_id("jump-bar")
        .on_layout(move |bounds: &Bounds<Points>| {
            let w = bounds.size.width.0;
            if (width.get_untracked() - w).abs() > 0.5 {
                width.set(w);
            }
        })
        .child(dynamic(move || {
            let parts = parts.get();
            let folded = folded.get();
            contents(&build_wb, &parts, folded, file_anchor)
        }))
        .child(crate::editor::outline::popup_under(wb, file_anchor))
}

/// The bar's contents for `parts`, folded to `folded`.
fn contents(wb: &Workbench, parts: &Parts, folded: Fold, file_anchor: ElementRef) -> AnyElement {
    if parts.kind == Kind::None {
        return view().flex_1().into_element();
    }
    let mut row = view()
        .flex_1()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .gap(px(look::GAP_4))
        .child(path(wb, parts, folded >= Fold::Folders, file_anchor))
        .child(view().flex_1().min_w(px(SPACE)));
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
        Kind::Document => {
            row = row.child(viewers::markdown_switch(wb));
            if let Some(language) = &parts.script {
                row = row
                    .child(viewers::run_line_button(wb, language.clone()))
                    .child(crate::cells::kernel_capsule(wb, wb.notebook, wb.session));
            }
            row = row.child(viewers::colouring_button(wb));
        }
        Kind::None => {}
    }
    let (dirty, save) = (wb.dirty, wb.clone());
    row = row.child(if folded >= Fold::SaveIcon {
        viewers::save_icon_button(dirty, move || save.save())
    } else {
        viewers::save_button(dirty, move || save.save())
    });
    if folded == Fold::None {
        row = row
            .child((parts.kind == Kind::Document).then(|| crate::editor::outline::size_label(wb)))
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

/// The path below the project: its folders by name (a click shows one in
/// Files), or "…" for them, then the file with its icon and a chevron that
/// opens its outline.
fn path(wb: &Workbench, parts: &Parts, fold_folders: bool, file_anchor: ElementRef) -> View {
    let p = palette();
    let mut row = view()
        .flex_row()
        .items_center()
        .flex_shrink(1.0)
        .min_w(px(0.0))
        .gap(px(look::GAP_4))
        .test_id("jump-path");
    let separator = || icon("chevron.right", look::icon_small, p.faint);
    if parts.outside || (fold_folders && !parts.folders.is_empty()) {
        let (menu_wb, folders, rel) = (wb.clone(), parts.folders.clone(), parts.rel.clone());
        row = row
            .child(
                segment("…")
                    .test_id("jump-folders")
                    .on_press(move || folders_menu(&menu_wb, &folders, &rel)),
            )
            .child(separator());
    } else {
        for (name, at) in &parts.folders {
            let (reveal_wb, at) = (wb.clone(), at.clone());
            row = row
                .child(
                    segment(name)
                        .flex_shrink(1.0)
                        .min_w(px(0.0))
                        .test_id(&format!("jump-folder-{at}"))
                        .on_press(move || reveal_folder(&reveal_wb, &at)),
                )
                .child(separator());
        }
    }
    let toggle = wb.clone();
    row.child(
        view()
            .flex_row()
            .items_center()
            .flex_shrink(1.0)
            .min_w(px(0.0))
            .gap(move || px(look::icon_gap()))
            .px(px(look::GAP_2))
            .h(move || px(look::control_row()))
            .rounded(px(look::CONTROL_RADIUS))
            .cursor_pointer()
            .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
            .element_ref(&file_anchor)
            .test_id("jump-file")
            .tooltip(look::tip(&parts.rel))
            .on_press(move || crate::editor::outline::toggle(&toggle))
            .child(picture(
                &crate::icons::file_icon(&parts.rel),
                look::icon_small,
            ))
            .child(
                text(parts.file_name().to_string())
                    .text_size(move || px(look::label()))
                    .text_color(p.text)
                    .number_of_lines(1)
                    .text_overflow(nsh_core::EllipsizeMode::Tail)
                    .min_w(px(0.0)),
            )
            .child(icon("chevron.down", look::icon_small, p.muted)),
    )
}

/// A folder's name in the path, muted, a press away.
fn segment(name: &str) -> View {
    let p = palette();
    view()
        .flex_row()
        .items_center()
        .h(move || px(look::control_row()))
        .px(px(look::GAP_2))
        .rounded(px(look::CONTROL_RADIUS))
        .cursor_pointer()
        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
        .child(
            text(name.to_string())
                .text_size(move || px(look::label()))
                .text_color(p.muted)
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .min_w(px(0.0)),
        )
}

/// "…" pressed: the whole path, each folder a press away from Files.
fn folders_menu(wb: &Workbench, folders: &[(String, String)], rel: &str) {
    let items: Vec<MenuItem> = if folders.is_empty() {
        // A file outside the project: its folder, as it is.
        let parent = rel.rsplit_once('/').map_or(rel, |(parent, _)| parent);
        vec![MenuItem::new(parent).disabled(true)]
    } else {
        folders
            .iter()
            .map(|(name, at)| {
                let (wb, at) = (wb.clone(), at.clone());
                MenuItem::new(name.clone()).on_select(move || reveal_folder(&wb, &at))
            })
            .collect()
    };
    drop(popup_menu(items));
}

/// Shows a folder of the project in Files: its tab picked, the tree open to
/// it and the folder selected.
fn reveal_folder(wb: &Workbench, at: &str) {
    wb.layout.pick(crate::layout::LeftTab::Files);
    crate::panes::files::open_to(wb, at);
    wb.files.selected.set(Some((at.to_string(), true)));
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
    if parts.kind == Kind::Notebook {
        use crate::agents::cell_ai::{NotebookAction, ask_about_notebook};
        let (explain, improve) = (wb.clone(), wb.clone());
        own.push(
            MenuItem::new("Explain this notebook")
                .on_select(move || ask_about_notebook(&explain, NotebookAction::Explain)),
        );
        own.push(
            MenuItem::new("Improve this notebook")
                .on_select(move || ask_about_notebook(&improve, NotebookAction::Improve)),
        );
        let suggesting = crate::settings::general().ghost_cells;
        own.push(
            MenuItem::new("Suggest the next cell after each run")
                .checked(suggesting)
                .on_select(move || crate::settings::save_flag("ghostCells", !suggesting)),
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

    /// The drawings' two files at 504 points (two thirds of a 14-inch
    /// MacBook Pro's middle column), with widths near what the system font
    /// gives them, and with room at 854.
    fn script() -> Needs {
        Needs {
            path: 180.0,
            folded_path: 150.0,
            actions: 213.0,
            save: 62.0,
            save_icon: 27.0,
            tools: 118.0,
            more: 27.0,
            extras: false,
        }
    }

    fn notebook() -> Needs {
        Needs {
            path: 215.0,
            folded_path: 175.0,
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
    fn at_504_the_script_folds_its_tools_and_save_the_notebook_its_folders_too() {
        // As drawn: the R script needs the first two steps, the notebook
        // all three.
        assert_eq!(fold(504.0, &script()), Fold::SaveIcon);
        assert_eq!(fold(504.0, &notebook()), Fold::Folders);
    }

    #[test]
    fn the_steps_come_in_order() {
        let n = script();
        let mut last = Fold::None;
        for width in (300..900).rev().map(|w| w as f32) {
            let now = fold(width, &n);
            assert!(now >= last, "{width}: {now:?} after {last:?}");
            last = now;
        }
        assert_eq!(last, Fold::Folders);
    }

    #[test]
    fn a_file_with_nothing_to_fold_goes_straight_to_its_folders() {
        let n = Needs {
            save: 0.0,
            save_icon: 0.0,
            tools: 0.0,
            extras: false,
            ..script()
        };
        // 30 of room, the path and the actions: 423 points.
        assert_eq!(fold(430.0, &n), Fold::None);
        assert_eq!(fold(420.0, &n), Fold::Folders);
    }
}
