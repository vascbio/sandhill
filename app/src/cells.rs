//! The editor pane with an open notebook: its strip (Run All and the
//! kernel), then its cells, each an nsh `Editor` with its run line and
//! outputs under it. A straight port of `app/src/view/cells.rs` and
//! `app/src/editor/cell_view.rs`.

use nsh_core::prelude::*;

use crate::icons::{icon, picture};
use crate::look::{self, palette};
use crate::notebook::{self, CellKind, Shown};
use crate::panes::files::names::NewKind;
use crate::units::duration;
use crate::web_result::Place;
use crate::workbench::{Picture, RunView, Session, Workbench};

pub fn editor_pane(wb: &Workbench) -> View {
    let wb2 = wb.clone();
    let wb3 = wb.clone();
    let history_wb = wb.clone();
    let p = palette();
    let nb = wb.notebook;
    let err = wb.doc_error;
    let open = wb.open_file;
    let media = wb.media;
    let h5ad = wb.h5ad;
    let image = wb.images.doc;
    let l = wb.layout;
    let agent_edits = wb.agents.editor_changes;
    // What the pane shows: rebuilt only when another document opens.
    #[derive(Clone, PartialEq)]
    enum Shows {
        Error(String),
        Preview(String),
        H5ad(String),
        // An image tab: its view follows its tab (as it moves between an
        // analysis's fields) without being made again.
        Image,
        Cells(String, u64),
        Document(String),
        // A Quarto document as one page (`crate::quarto_page`).
        Page(String),
        Opening,
        Nothing,
    }
    let shows = computed(move || {
        if let Some(e) = err.get() {
            return Shows::Error(e);
        }
        if let Some(m) = media.with(|m| m.as_ref().map(|m| m.rel.clone())) {
            return Shows::Preview(m);
        }
        if let Some(h) = h5ad.with(|h| h.as_ref().map(|h| h.rel.clone())) {
            return Shows::H5ad(h);
        }
        if image.with(Option::is_some) {
            return Shows::Image;
        }
        match nb.with(|n| {
            n.as_ref()
                .map(|n| (n.path.clone(), n.single_editor(), n.quarto_source()))
        }) {
            Some((path, _, true)) => Shows::Page(path),
            Some((path, true, false)) => Shows::Document(path),
            Some((path, false, false)) => Shows::Cells(path, agent_edits.get()),
            None if open.with(Option::is_some) => Shows::Opening,
            None => Shows::Nothing,
        }
    });
    // A file's history covers the document, which stays as it is behind it
    // (Juanjose, 2026-12-23).
    let file = wb.history.file;
    let history = computed(move || file.with(|f| f.as_ref().map(|(path, _)| path.clone())));
    rest_while_covered(wb);
    // The missing-packages bar, under the strip, over a notebook or script.
    let bar_wb = wb.clone();
    let barred = computed(move || {
        history.with(Option::is_none)
            && matches!(
                shows.get(),
                Shows::Cells(_, _) | Shows::Document(_) | Shows::Page(_)
            )
            && crate::missing_packages::bar_shown(&bar_wb)
    });
    // Notebooks' strip floats over their cells, solid (Juanjose after
    // stage 3, question 380), as today's does;
    // code editors and previews keep a stacked one (look.md), and so does a
    // notebook while the bar shows, as today's, or the line saying it is
    // from the Guide or changed on disk, which the strip would cover.
    // On Liquid Glass it has no ground, and the cells pass under it.
    let bar_wb = wb.clone();
    let floating = computed(move || {
        history.with(Option::is_none)
            && matches!(
                shows.get(),
                Shows::Cells(_, _) | Shows::Nothing | Shows::Opening
            )
            && !barred.get()
            && !crate::on_disk::says(&bar_wb)
            && !crate::quick::guided::ai_work::notebook_is_open(&bar_wb)
    });
    let bar_wb = wb.clone();
    let title_wb = wb.clone();
    let pane_height = signal(px(0.0));
    view()
        .flex_1()
        .relative()
        .on_layout(move |bounds: &Bounds<Points>| pane_height.set(bounds.size.height))
        // The action row, then the find bar while find is open.
        .child(
            view()
                .flex_none()
                .z_index(1)
                .bg(look::bar_bg(true))
                .style_when(
                    move || floating.get(),
                    |s| s.absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)),
                )
                .pt(move || px(title_inset(&title_wb)))
                .child(look::liquid::scroll_edge(
                    move || floating.get(),
                    look::liquid::Edge::Middle,
                ))
                .child(crate::editor::jump::bar(wb, move || floating.get()))
                .child(crate::editor::find::find_bar(&wb.find))
                .child(when(
                    move || barred.get(),
                    move || crate::missing_packages::bar(&bar_wb, pane_height),
                )),
        )
        .child(dynamic({
            let wb = wb.clone();
            move || {
                let file = wb.open_file.get()?;
                crate::quick::guided::ai_work::notebook_note(&wb, &file)
            }
        }))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .style_when(
                    move || l.collapsed(crate::layout::Panel::Editor),
                    |s| s.hidden(),
                )
                .child(
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .style_when(move || history.with(Option::is_some), |s| s.hidden())
                        .child(dynamic(move || match shows.get() {
                            Shows::Error(e) => {
                                empty(&format!("The file could not be read: {e}"), p.err)
                                    .into_element()
                            }
                            Shows::Preview(_) => crate::viewers::media_view(&wb2),
                            Shows::H5ad(_) => crate::h5ad::summary(&wb2),
                            // It has keys of its own, and its tab keeps
                            // how it was looked at.
                            Shows::Image => {
                                let wb = wb2.clone();
                                when(
                                    move || history.with(Option::is_none),
                                    move || crate::images::image_view(&wb),
                                )
                                .into_element()
                            }
                            Shows::Document(_) => crate::viewers::document_view(&wb2),
                            Shows::Page(_) => crate::quarto_page::page_view(&wb2),
                            Shows::Cells(_, _) => cell_list(&wb2).into_element(),
                            Shows::Opening => opening(&wb2).into_element(),
                            Shows::Nothing => welcome_note(&wb3).into_element(),
                        })),
                )
                .child(dynamic(move || {
                    history.get()?;
                    Some(crate::editor::history::history_view(&history_wb))
                })),
        )
}

/// How far the document's bar stands under the title bar on Liquid Glass,
/// where the column reaches up behind it (tracked): nothing while the data
/// explorer's tabs stand over the document, which keep that room themselves.
fn title_inset(wb: &Workbench) -> f32 {
    if wb.side.data.any_open() {
        0.0
    } else {
        look::liquid::title_over()
    }
}

/// The document's editor gives the keyboard up while the document is out of
/// sight ([`Workbench::document_covered`]), so that what is typed then
/// doesn't change it unseen, and has it again after, unless something else
/// took it.
fn rest_while_covered(wb: &Workbench) {
    wb.follow_keyboard(use_context::<crate::panes::side::data::WindowFocus>().map(|f| f.0));
    let wb = wb.clone();
    let covered_wb = wb.clone();
    let covered = computed(move || covered_wb.document_covered());
    let had = std::cell::Cell::new(None);
    effect(move || {
        if covered.get() {
            // Also when an editor takes the keyboard while it is covered:
            // it was being given back as this began.
            wb.find.focus_ticks.get();
            if let Some(order) = wb.find.focused_order()
                && let Some((api, _)) = wb.find.editor(order)
            {
                had.set(Some((wb.document_load(), order)));
                api.blur();
            }
        } else if let Some((load, order)) = had.take()
            && load == wb.document_load()
        {
            wb.give_keyboard(order);
        }
    });
}

/// While a document opens: a thin still line across the pane's top and
/// "Opening…"; the pointer never changes (Juanjose, 2026-11-11). The line
/// slid along the top until 2026-12-13, when nothing in Sandhill loops any
/// more (Q1292–Q1295, `docs/design/static-running-mark-plan.md`); it
/// stands as Reduce Motion drew it.
fn opening(_wb: &Workbench) -> View {
    let p = palette();
    view()
        .flex_1()
        .child(
            view()
                // Under the editor's bar, which floats over this pane.
                .mt(move || px(look::side_bar()))
                .h(px(2.0))
                .w_full()
                .bg(look::accent_mark)
                .test_id("opening-bar"),
        )
        .child(empty("Opening…", p.faint))
}

fn empty(note: &str, color: AdaptiveColor) -> View {
    view().flex_1().items_center().justify_center().child(
        text(note.to_string())
            .text_size(move || px(look::small()))
            .text_color(color),
    )
}

/// With nothing open: how to begin. In a project, what is missing and the
/// next step (Juanjose, 2026-11-26; idea D): the same New items as Files' +
/// menu.
fn welcome_note(wb: &Workbench) -> View {
    let project = wb.project;
    let p = palette();
    let wb = wb.clone();
    view().flex_1().child(dynamic(move || {
        if project.with(Option::is_none) {
            return view().flex_1().items_center().justify_center().child(
                text("File → Open Folder… (⌘O) to open a project.")
                    .text_size(move || px(look::small()))
                    .text_color(p.faint),
            );
        }
        let new = |kind: NewKind, lead: AnyElement, label: &str, id: &str| {
            let wb = wb.clone();
            crate::window::button_with(Some(lead), label, false)
                .test_id(id)
                .on_press(move || {
                    // Files shows the name field for it, as its + menu does.
                    wb.layout.open(crate::layout::LeftTab::Files);
                    crate::panes::files::start_new(&wb, kind, None);
                })
                .into_element()
        };
        view()
            .flex_1()
            .test_id("editor-empty")
            .child(look::empty_state(
                "Nothing open",
                "Open a file from Files, or start a new one.",
                vec![
                    new(
                        NewKind::Notebook,
                        icon("file.new", look::icon, p.muted).into_element(),
                        "New Notebook",
                        "editor-new-notebook",
                    ),
                    new(
                        NewKind::Quarto,
                        crate::icons::picture(&crate::icons::file_icon("untitled.qmd"), look::icon)
                            .into_element(),
                        "New Quarto Document",
                        "editor-new-quarto",
                    ),
                ],
            ))
    }))
}

/// The kernel picker's capsule: language icon, name, state dot; a press
/// opens the document's kernel list under it (`panes::kernels`).
/// The document kernel's name as the picker shows it.
pub(crate) fn kernel_label(wb: &Workbench) -> String {
    let name = wb.document_kernel();
    let display = wb.kernels.with(|k| {
        k.iter()
            .find(|k| Some(&k.name) == name.as_ref())
            .map(|k| k.display_name.clone())
    });
    display.or(name).unwrap_or_else(|| "Choose a kernel".into())
}

pub(crate) fn kernel_capsule(
    wb: &Workbench,
    nb: Signal<Option<notebook::Notebook>>,
    session: Signal<Session>,
) -> View {
    let p = palette();
    let kernels = wb.kernels;
    let anchor = element_ref();
    let (name_wb, press_wb) = (wb.clone(), wb.clone());
    let kernel = computed(move || name_wb.document_kernel());
    view()
        .relative()
        .child(
            view()
                .element_ref(&anchor)
                .flex_row()
                .items_center()
                .h(move || px(look::control_row()))
                .pl(px(6.0))
                .pr(px(8.0))
                .gap(px(look::GAP_4))
                .rounded_full()
                .bg(p.cap_bg)
                .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
                .test_id("kernel-picker")
                // The full status, and why a kernel didn't start, in the
                // tooltip (today's `session_text`).
                .tooltip(dynamic(move || look::tip(&session_text(&session.get()))))
                .on_press(move || crate::panes::kernels::toggle(&press_wb))
                .child(dynamic(move || {
                    let language = kernel.get().and_then(|k| {
                        kernels
                            .with(|ks| ks.iter().find(|s| s.name == k).map(|s| s.language.clone()))
                    });
                    let language = language
                        .or_else(|| nb.with(|n| n.as_ref().and_then(|n| n.language.clone())));
                    language
                        .as_deref()
                        .and_then(crate::panes::kernels::language_icon)
                        .map(|l| picture(l, look::icon))
                }))
                .child({
                    let label_wb = wb.clone();
                    text(move || kernel_label(&label_wb)).text_size(move || px(look::label()))
                })
                // A kernel starting: the running mark at the dot's size
                // (Juanjose, 2026-12-18).
                .child(dynamic(move || {
                    let color = match session.get() {
                        Session::Starting => return look::motion::running_dot(look::BUSY_DOT),
                        Session::Ready(_) => p.ok,
                        Session::Failed(_) => p.err,
                        Session::None => p.faint,
                    };
                    look::dot(color)
                }))
                .child(icon("chevron.down", look::icon_small, p.muted)),
        )
        .child(crate::panes::kernels::picker(wb, anchor))
}

/// The document kernel's state in words, for the picker's tooltip.
pub(crate) fn session_text(session: &Session) -> String {
    match session {
        Session::None => "Kernel not started".into(),
        Session::Starting => "Starting kernel…".into(),
        Session::Ready(_) => "Kernel ready".into(),
        Session::Failed(err) => format!("Kernel: {err}"),
    }
}

/// Shift+Return in a cell's editor runs that cell, as in Jupyter and today's
/// app: one binding for the notebook, firing inside the editors too (nsh
/// leaves keys that edit text to a focused editor unless told otherwise).
fn bind_run_key(wb: &Workbench) {
    let wb = wb.clone();
    let focuses = wb.focuses;
    // The newest binding of a key takes it, and an editor binds its own keys
    // (Shift+Return: a new line) as it takes the focus: bound again each
    // time a cell's editor takes it, this one comes after.
    effect(move || {
        focuses.get();
        let wb = wb.clone();
        let options = KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..Default::default()
        };
        on_key_with("shift+enter", options, move |_| {
            if let Some(cell) = wb.focused_cell.get_untracked() {
                // A template's blank nobody typed into is selected, and
                // nothing runs (2026-12-04).
                if wb
                    .find
                    .focused_editor()
                    .is_some_and(|api| crate::editor::language::blanks::select_untouched(&api))
                {
                    return;
                }
                wb.run_cell(cell);
            }
        });
    });
}

/// How much of the cells the floating strip and the find bar cover
/// (tracked); with the missing-packages bar, the Guide's line or that of a
/// change on disk the strip stacks above the cells instead.
pub(crate) fn strip_over(wb: &Workbench) -> f32 {
    if crate::missing_packages::bar_shown(wb)
        || crate::on_disk::says(wb)
        || crate::quick::guided::ai_work::notebook_is_open(wb)
    {
        0.0
    } else {
        title_inset(wb) + look::side_bar() + wb.find.height()
    }
}

/// Scrolls the open document so that `at`, a cell, stands at its top, then
/// does `then`. In a notebook that is under the strip that floats over its
/// cells: nsh's own way there ([`nsh_core::ScrollAlignment::Start`]) goes to
/// the scroll view's edge, behind the strip.
pub(crate) fn to_the_top(wb: &Workbench, at: ElementRef, then: impl FnOnce() + 'static) {
    let (cells, page) = (wb.cells_scroll, wb.cells_page);
    if cells.node().is_none() {
        at.reveal(nsh_core::RevealOptions::default());
        then();
        return;
    }
    let (place, page, bar_wb) = (at.measure(), page.measure(), wb.clone());
    // The window's task: what asked for it (the outline's list) may close.
    wb.task(async move {
        if let (Some(place), Some(page)) = (place.await, page.await) {
            let down = place.page.y - page.page.y;
            let over = px(untracked(|| strip_over(&bar_wb)));
            cells.scroll_to(point(px(0.0), down - over), false);
        }
        then();
    });
}

fn cell_list(wb: &Workbench) -> impl IntoElement {
    bind_run_key(wb);
    let nb = wb.notebook.get_untracked().expect("a notebook is open");
    crate::editor::language::notebook_shown(wb, nb.path.clone());
    let language = nb.language.clone().unwrap_or_else(|| "r".into());
    // As the scroll view's own inset, so that what is brought into view (a
    // match, the caret) stops under the strip and not behind it.
    let bar_wb = wb.clone();
    let under_strip = computed(move || strip_over(&bar_wb));
    let over = move || under_strip.get();
    let insets = move || EdgeInsets {
        top: px(over()),
        ..EdgeInsets::default()
    };
    let mut list = view()
        .element_ref(&wb.cells_page)
        .pl(px(6.0))
        .pr(px(24.0))
        .pt(px(10.0))
        .pb(px(200.0))
        .gap(px(28.0));
    for (i, cell) in nb.cells.iter().enumerate() {
        // Where the agent deleted cells, with Undo (agents::cell_ai).
        list = list.child(crate::agents::cell_ai::deleted_lines(wb, i));
        list = list.child(match cell.kind {
            CellKind::Code => {
                let lang = nb.cell_language(i).unwrap_or(&language).to_string();
                view()
                    .gap(px(4.0))
                    .child(code_cell(wb, i, cell, &lang))
                    // The agent's next-cell suggestion, under the cell run.
                    .child(crate::agents::cell_ai::ghost_after(wb, &cell.id))
                    .into_element()
            }
            CellKind::Text => text_cell(wb, i, cell).into_element(),
        });
    }
    list = list.child(crate::agents::cell_ai::deleted_lines(wb, nb.cells.len()));
    // A notebook follows its file on disk (`crate::on_disk`).
    let on_disk = crate::on_disk::follows(&nb).then(|| {
        crate::on_disk::watch(wb, nb.path.clone());
        crate::on_disk::line(wb, nb.path.clone())
    });
    let cells = wb
        .page_scroll
        .follow(scroll(), wb.cells_scroll, over)
        .flex_1()
        .min_h(px(0.0))
        .content_inset(insets)
        .scrollbar_inset(insets)
        .test_id("cells")
        .child(list);
    // As a picture above it changes, the cell that is typed in stays.
    let find = wb.find.clone();
    wb.page_scroll.typed_in(move || {
        let cell = find.focused_order()?;
        Some((cell, find.editor(cell)?.1))
    });
    wb.md_images.follow_page(wb);
    view().flex_1().min_h(px(0.0)).child(on_disk).child(cells)
}

fn text_cell(wb: &Workbench, index: usize, cell: &notebook::Cell) -> View {
    let source = cell.source.clone();
    let folder = (wb.notebook).with_untracked(|n| n.as_ref().map(|n| n.folder().to_string()));
    let folder = folder.unwrap_or_default();
    view()
        .element_ref(&wb.outline.text_cell(index))
        .px(px(8.0))
        .py(px(2.0))
        .min_h(px(26.0))
        .pl(px(18.0))
        .child(
            // Reading text in the editor: its lines fill the column up to
            // GitHub's width, like rendered Markdown, but keep to the left,
            // lined up with the code cells around them (Juanjose,
            // 2026-11-29).
            // Its pictures: the project's, `https://` ones and the cell's
            // attachments.
            wb.md_images
                .show(
                    wb,
                    look::editor_document_text()
                        .test_id(&format!("text-cell-{index}"))
                        .max_w(move || px(look::reading_measure())),
                    index,
                    folder,
                    Some(cell.attachments().clone()),
                    move || source.clone(),
                )
                .selectable(true)
                .selection_color(look::text_highlight),
        )
}

fn code_cell(wb: &Workbench, index: usize, cell: &notebook::Cell, language: &str) -> View {
    let p = palette();
    let id = cell.id.clone();
    let focused = signal(false);
    let edit_wb = wb.clone();
    let edit_id = id.clone();
    let run_wb = wb.clone();
    let run_id = id.clone();
    let ask_wb = wb.clone();
    let ask_id = id.clone();
    let key_wb = wb.clone();
    let key_id = id.clone();
    let blur_wb = wb.clone();
    let blur_id = id.clone();
    let lines = cell.source.lines().count().max(1);
    // The code now, for "edited since run".
    let current = signal(cell.source.clone());
    let editor = crate::editor::code_editor(language, &cell.source, move |text| {
        current.set(text.to_string());
        edit_wb.typed(&edit_id, text);
        edit_wb.find.refresh();
        crate::editor::language::edited(&edit_wb, &edit_id);
    });
    let api = editor.api;
    let of_help = crate::editor::language::code_language(language);
    crate::panes::side::help::bind_editor(wb, api, focused, move |_, _| of_help);
    let (source_wb, source_id) = (wb.clone(), id.clone());
    let code = crate::editor::language::completion::complete(wb, editor.element, api, move || {
        crate::editor::language::cell_source(&source_wb, &source_id)
    })
    .line_numbers(false)
    .soft_wrap({
        // Code cells wrap as their language's saved choice says (the Wrap
        // button), as today's notebook editors do.
        let kind = wb
            .notebook
            .with_untracked(|n| n.as_ref().and_then(|n| crate::viewers::wrap_kind(n, index)));
        let changes = wb.wrap_changes;
        Prop::bind(move || {
            changes.get();
            // General's wrap choices too, in every open project.
            let _ = crate::settings::changed();
            kind.is_some_and(crate::settings::editor_soft_wrap)
        })
    })
    .folding(false)
    .indent_guides(false)
    .active_line(false)
    .min_rows(Some(lines as u32))
    .test_id(&format!("cell-{index}"))
    .on_focus(move || {
        focused.set(true);
        key_wb.find.focused(index);
        key_wb.focused_cell.set(Some(key_id.clone()));
        key_wb.selected_cell.set(Some(key_id.clone()));
        // After the editor binds its own keys for the focus.
        let focuses = key_wb.focuses;
        spawn(async move {
            timer(std::time::Duration::ZERO).await;
            focuses.update(|n| *n += 1);
        });
    })
    .on_blur(move || {
        focused.set(false);
        blur_wb.find.blurred(index);
        // Shift+Return runs the focused cell only while one has the
        // keyboard (not from the find bar's query).
        if blur_wb
            .focused_cell
            .with_untracked(|f| f.as_deref() == Some(blur_id.as_str()))
        {
            blur_wb.focused_cell.set(None);
        }
    });
    let code = crate::editor::edit_menu::follow(wb, code, api, false);
    let runs = wb.cell_runs;
    let saved = cell.clone();
    let run_for_frame = id.clone();
    // Clicked (code or output): both frames stronger, same width, no
    // stripe (Juanjose, 2026-11-16); it stays until another cell is clicked.
    let selected_cell = wb.selected_cell;
    let selected_id = id.clone();
    let selected =
        computed(move || selected_cell.with(|s| s.as_deref() == Some(selected_id.as_str())));
    let select_id = id.clone();
    let cell_ref = element_ref();
    wb.cell_refs.borrow_mut().insert(id.clone(), cell_ref);
    let (lit, lit_id) = (wb.lit_cell, id.clone());
    let frame_color = move || {
        let run = runs.with(|r| r.get(&run_for_frame).cloned());
        match run {
            _ if selected.get()
                || focused.get()
                || lit.with(|l| l.as_deref() == Some(lit_id.as_str())) =>
            {
                look::accent_mark()
            }
            Some(r) if !r.finished => p.running,
            Some(r) if matches!(r.status.as_deref(), Some(s) if s != "ok") => p.err,
            _ => p.line,
        }
    };
    view()
        .element_ref(&cell_ref)
        .relative()
        .group()
        .pl(px(18.0))
        .child(
            view()
                .test_id(&format!("cell-frame-{index}"))
                .bg(look::liquid::washed(p.chunk))
                .border_1()
                .border_color(move || {
                    if selected.get() || focused.get() {
                        look::accent_mark()
                    } else {
                        p.line
                    }
                })
                .rounded(px(look::RADIUS))
                .py(px(10.0))
                .px(px(8.0))
                .child(wb.find.attach(code, api, index)),
        )
        .child(
            view()
                .mx(px(8.0))
                .mb(px(2.0))
                .border_l(px(1.0))
                .border_r(px(1.0))
                .border_b(px(1.0))
                .border_color(frame_color)
                .rounded_bl(px(look::RADIUS))
                .rounded_br(px(look::RADIUS))
                .on_mouse_up(move |_: &MouseEvent| selected_cell.set(Some(select_id.clone())))
                .child(run_line(wb, index, &saved, current))
                .child(outputs(wb, &saved))
                .child(crate::missing_packages::cell_error(wb, &saved.id))
                // Fix and Explain after an error; the agent's change, with
                // Keep and Undo (agents::cell_ai).
                .child(crate::agents::cell_ai::under_cell(wb, &saved)),
        )
        .child(
            // The cell's toolbar, over its top right corner on hover.
            view()
                .absolute()
                .top(px(-12.0))
                .right(px(6.0))
                .flex_row()
                .items_center()
                .h(px(24.0))
                .px(px(2.0))
                .gap(px(2.0))
                .rounded(px(look::CONTROL_RADIUS))
                .border(px(0.5))
                .border_color(p.line)
                // The middle column's surface, which it straddles.
                .bg(p.content)
                .style_with(look::liquid::skin(look::liquid::Part::PictureBar))
                .opacity(0.0)
                .group_hover(|s| s.opacity(1.0))
                .child(
                    look::icon_button("sparkle.ai", false, || false)
                        .test_id(&format!("ask-ai-{index}"))
                        .tooltip(look::tip("Ask AI"))
                        .on_press(move || crate::agents::ask_cell(&ask_wb, &ask_id)),
                )
                .child(
                    look::icon_button("run", false, || false)
                        .test_id(&format!("run-{index}"))
                        .tooltip(look::tip("Run cell"))
                        .on_press(move || run_wb.run_cell(run_id.clone())),
                ),
        )
}

/// "#N   Output [n]   1.2s" under the code, in the code font.
fn run_line(wb: &Workbench, index: usize, cell: &notebook::Cell, current: Signal<String>) -> View {
    let p = palette();
    let runs = wb.cell_runs;
    let id = cell.id.clone();
    let (ran_id, busy_id) = (id.clone(), id.clone());
    let saved_count = cell.execution_count;
    // A running cell counts its seconds on the one clock (Q1294); a cell
    // that isn't running reads no clock and draws nothing again: every
    // cell ticked each second, running or not, and each tick copied the
    // cell's whole run, its outputs included
    // (`docs/design/performance-plan.md`, phase 3).
    let id2 = id.clone();
    let status = move || runs.with(|r| status_text(r.get(&id2), run_clock(r.get(&id2))));
    let id3 = id.clone();
    let id4 = id.clone();
    // The running mark before "running 12s" (Juanjose, 2026-12-07 and
    // 2026-12-13, `docs/design/static-running-mark-plan.md`); not while
    // it waits.
    let spinning = computed(move || runs.with(|r| r.get(&id4).is_some_and(spins)));
    view()
        .flex_row()
        .items_center()
        .mt(px(3.0))
        .pl(px(14.0))
        .gap(px(10.0))
        .child(
            text(format!("#{}", index + 1))
                .font_family(look::mono_family)
                .text_size(move || px(look::caption()))
                .text_color(p.faint),
        )
        .child(
            text(move || {
                let count = runs
                    .with(|r| r.get(&id).and_then(|r| r.execution_count))
                    .or(saved_count);
                match count {
                    Some(n) => format!("Output [{n}]"),
                    None => "Output".into(),
                }
            })
            .font_family(look::mono_family)
            .text_size(move || px(look::caption()))
            .text_color(p.faint),
        )
        .child(dynamic(move || {
            spinning
                .get()
                .then(|| look::motion::spinner(look::icon_small))
        }))
        .child(
            text(move || status().0)
                .font_family(look::mono_family)
                .text_size(move || px(look::caption()))
                .text_color(move || match runs.with(|r| status_text(r.get(&id3), 0)).1 {
                    Tone::Busy => p.running,
                    Tone::Err => p.err,
                    Tone::Faint => p.faint,
                }),
        )
        // "· edited since run", in the warning colour.
        .child(crate::editor::diff::edited_label(
            current,
            move || runs.with(|r| r.get(&ran_id).and_then(|r| r.code.clone())),
            move || runs.with(|r| r.get(&busy_id).is_some_and(|r| !r.finished)),
        ))
}

/// Whether a run shows the running mark: it started and hasn't ended
/// (waiting has none; it goes when the run ends or fails).
pub(crate) fn spins(run: &RunView) -> bool {
    run.started_ms.is_some() && !run.finished
}

/// The time a run's words count to: the one clock's while it runs
/// (`look::motion::second`, which draws them again at each tick), else
/// none, so a run that doesn't run reads no clock.
pub(crate) fn run_clock(run: Option<&RunView>) -> i64 {
    if run.is_some_and(spins) {
        look::motion::second()
    } else {
        0
    }
}

pub(crate) enum Tone {
    Faint,
    Busy,
    Err,
}

/// How a run went, in words, and their tone (a Quarto page's run line too).
/// What a run's line says at `now_ms` on the one clock: "waiting",
/// "running 12s" from 1 second (`look::motion::running_time`), how long it
/// took, or "failed after 12s".
pub(crate) fn status_text(run: Option<&RunView>, now_ms: i64) -> (String, Tone) {
    let Some(run) = run else {
        return (String::new(), Tone::Faint);
    };
    match (run.started_ms, run.finished) {
        (None, false) => ("waiting".into(), Tone::Faint),
        (Some(start), false) => (
            look::motion::running_time(now_ms - start)
                .map(|t| format!("running {t}"))
                .unwrap_or_default(),
            Tone::Busy,
        ),
        (start, true) => {
            let took = start
                .zip(run.finished_ms)
                .map(|(s, f)| duration(f - s))
                .unwrap_or_default();
            match run.status.as_deref() {
                Some("ok") | None => (took, Tone::Faint),
                _ => (format!("failed after {took}"), Tone::Err),
            }
        }
    }
}

/// The cell's outputs: its latest run's, else those saved in the file.
fn outputs(wb: &Workbench, cell: &notebook::Cell) -> AnyElement {
    let runs = wb.cell_runs;
    let pictures = wb.pictures;
    let pages = wb.pages;
    let id = cell.id.clone();
    let saved = cell.outputs.clone();
    // Only this cell's outputs: another cell's run leaves them alone.
    let outs = computed(move || {
        runs.with(|r| r.get(&id).map(|r| r.outputs.clone()))
            .unwrap_or_else(|| saved.clone())
            .into_iter()
            .enumerate()
            .collect::<Vec<_>>()
    });
    let workbench = wb.clone();
    let cell_id = cell.id.clone();
    // The session that ran the cell, when its run's outputs show.
    let ran_id = cell.id.clone();
    let ran_in = move || {
        runs.with_untracked(|r| r.get(&ran_id).map(|r| r.session.clone()))
            .unwrap_or_default()
    };
    let file = wb
        .notebook
        .with_untracked(|n| n.as_ref().map(|n| n.path.clone()));
    // Past 480 points the outputs scroll on their own, as today's.
    scroll()
        .bounces(false)
        .test_id(&format!("outputs-{}", cell.id))
        .max_h(px(look::OUTPUT_MAX_HEIGHT))
        .child(
            view()
                .test_id(&format!("output-content-{}", cell.id))
                .px(px(12.0))
                .pt(px(2.0))
                .pb(px(8.0))
                .gap(px(3.75))
                .child(each(
                    move || outs.get(),
                    // An output keeps its views (a web page keeps its page) while
                    // it stays the same kind at the same place.
                    |(i, o): &(usize, serde_json::Value)| {
                        (*i, o["output_type"].as_str().unwrap_or("").to_string())
                    },
                    move |item, _| {
                        let shown = computed(move || notebook::show(&item.get().1));
                        let wb = workbench.clone();
                        let cell = cell_id.clone();
                        let (ran_in, file) = (ran_in.clone(), file.clone());
                        dynamic(move || {
                            let output = shown.get();
                            if matches!(output, Shown::Table(_))
                                && let Session::Ready(session) = wb.session.get()
                                && let Some(name) = wb
                                    .cell_source(&cell)
                                    .as_deref()
                                    .and_then(notebook::html_table::shown_name)
                            {
                                let open = wb.clone();
                                let label = format!("Open {name} in the Data Explorer");
                                return view()
                                    .child(render_output(output, pictures, pages))
                                    .child(
                                        crate::viewers::bar_button(Some("table"), &label)
                                            .test_id("cell-open-data")
                                            .on_press(move || {
                                                open.side.data.open(
                                                    &open,
                                                    session.clone(),
                                                    vec![name.clone()],
                                                );
                                            }),
                                    )
                                    .into_element();
                            }
                            let cell = cell.clone();
                            let add = crate::quick::guided::captions::figure_action(
                                &wb,
                                &output,
                                move || Some(cell.clone()),
                                item.with_untracked(|(n, _)| *n),
                            );
                            let drawn = plot_with_tools(&wb, output, ran_in.clone(), file.clone());
                            if let Some(add) = add {
                                view()
                                    .gap(px(look::GAP_4))
                                    .child(drawn)
                                    .child(add)
                                    .into_element()
                            } else {
                                drawn
                            }
                        })
                    },
                )),
        )
        .into_element()
}

pub(crate) fn render_output(
    shown: Shown,
    pictures: Signal<std::collections::HashMap<String, Picture>>,
    pages: Signal<std::collections::HashMap<String, Picture>>,
) -> AnyElement {
    let p = palette();
    let mono = |s: String, color: AdaptiveColor| {
        let s = s.trim_end_matches('\n');
        // A long output in pieces, only those near the screen laid out.
        if let Some(pieces) = crate::long_output::Pieces::of(s) {
            return crate::long_output::shown(pieces, color);
        }
        text(s.to_string())
            .font_family(look::mono_family)
            .text_size(move || px(look::code()))
            .line_height(move || px(look::code_line()))
            .text_color(color)
            .select_text()
            .into_element()
    };
    match shown {
        Shown::Text(s) => mono(s, p.text),
        Shown::Warning(s) => mono(s, p.warn),
        Shown::Error(s) => mono(s, p.err),
        Shown::Note(s) => text(s)
            .text_size(move || px(look::small()))
            .text_color(p.faint)
            .into_element(),
        Shown::Plot {
            value,
            display_size,
            ..
        } => plot(&value, display_size, pictures, None),
        Shown::Table(table) => output_table(table),
        Shown::Page(page) => {
            let by_address = matches!(page, notebook::Page::File(_) | notebook::Page::Url(_));
            // Each page's source, once it is there: its HTML, or what the
            // workbench fetched for it (a blob's HTML, a plotly figure's
            // page, a served file's address). No page is made before, so
            // the first to load in its box is the result.
            let source = computed(move || {
                let fetched = |key: &str| match pages.with(|p| p.get(key).cloned())? {
                    Picture::Ready(v, _) => Some(v),
                    Picture::Failed(_) if by_address => None,
                    Picture::Failed(e) => Some(format!(
                        "<p style=\"font: 13px -apple-system\">The page could not be shown: {e}</p>"
                    )),
                    Picture::Loading => None,
                };
                match &page {
                    notebook::Page::Html(h) => Some(h.clone()),
                    notebook::Page::Url(u) => Some(u.clone()),
                    other => fetched(&crate::workbench::page_key(other)),
                }
            });
            let place = Place::new();
            let page = dynamic(move || Some(place.page(by_address, source.get()?, || (), |_| ())));
            view()
                .gap(px(look::GAP_4))
                .child(web_frame().bg(look::web_page_backing()).child(page))
                .child(place.back())
                .into_element()
        }
    }
}

/// The box of a web page in an output.
pub(crate) fn web_frame() -> View {
    view()
        .h(px(look::PAGE_HEIGHT))
        .rounded(px(look::RADIUS))
        .overflow_hidden()
}

/// Goes where a link to a place in the same page says. The page has no
/// address of its own, so to WebKit such a link leaves it, and is refused.
const LINKS_WITHIN: &str = r##"
if (location.protocol === "about:") addEventListener("click", (event) => {
  const link = event.target.closest?.('a[href^="#"]');
  if (!link || event.defaultPrevented) return;
  event.preventDefault();
  const id = decodeURIComponent(link.getAttribute("href").slice(1));
  const place = document.getElementById(id) ?? document.getElementsByName(id)[0];
  (id ? place : document.documentElement)?.scrollIntoView();
});
"##;

/// A web page in an output, by its HTML or its address. The one place that
/// makes it, under a notebook's cell and under a Quarto chunk, so what a page
/// may do is the same in both. It runs its own code and loads what it names
/// from the internet, as in a browser. The HTML has no address of its own,
/// so it reads no file of the Mac's and nothing of other sites. A link
/// opens in the page's own box; one that asks for a new window opens
/// nothing. nsh refuses the camera, the microphone and `file:` addresses.
/// `loaded` hears each time it has loaded, and what.
pub(crate) fn web_page(
    by_address: bool,
    loaded: impl Fn(&WebNavigation) + 'static,
    source: impl Fn() -> String + 'static,
) -> WebView {
    let page = if by_address {
        web_view(source)
    } else {
        web_view_html(source, None).injected_java_script(LINKS_WITHIN)
    };
    page.size_full()
        .bg(look::web_page_backing())
        .test_id("page")
        .on_load(move |page: &WebNavigation| {
            tracing::info!("page under a cell loaded");
            loaded(page);
        })
        .on_error(|e: &str| tracing::warn!("page under a cell: {e}"))
}

/// A plot's picture, with `tools` over its top right corner when given.
fn plot(
    value: &serde_json::Value,
    display_size: sandhill_daemon::outputs::ImageDisplaySize,
    pictures: Signal<std::collections::HashMap<String, Picture>>,
    tools: Option<std::rc::Rc<dyn Fn() -> View>>,
) -> AnyElement {
    let p = palette();
    let key = notebook::image_key(value);
    dynamic(move || match pictures.with(|p| p.get(&key).cloned()) {
        Some(Picture::Ready(url, size)) => {
            let shown = crate::plot_image::render(url, display_size, size, None);
            match &tools {
                Some(tools) => shown
                    .relative()
                    .group_named("plot")
                    .child(tools())
                    .into_element(),
                None => shown.into_element(),
            }
        }
        Some(Picture::Failed(e)) => text(format!("The plot could not be shown: {e}"))
            .text_size(move || px(look::small()))
            .text_color(p.err)
            .into_element(),
        _ => text("Loading the plot…")
            .text_size(move || px(look::small()))
            .text_color(p.faint)
            .into_element(),
    })
    .into_element()
}

/// A plot under a notebook cell or a Quarto chunk, with Zoom and Copy over
/// its top right corner while the pointer is on it, as the cell's own
/// toolbar shows over the cell's (Juanjose, 2026-12-07, question 826).
/// `session` ran it (empty for one kept in the file); `file` is the
/// document. Any other output is drawn as [`render_output`] draws it.
pub(crate) fn plot_with_tools(
    wb: &Workbench,
    shown: Shown,
    session: impl Fn() -> String + 'static,
    file: Option<String>,
) -> AnyElement {
    let Shown::Plot {
        mime,
        value,
        display_size,
    } = shown
    else {
        return render_output(shown, wb.pictures, wb.pages);
    };
    let drawn = crate::plot_window::Item::picture(
        "",
        file.as_deref().unwrap_or("plot"),
        &mime,
        value.clone(),
        file.as_deref(),
    );
    let wb_tools = wb.clone();
    let session = std::rc::Rc::new(session);
    let tools = std::rc::Rc::new(move || {
        let p = palette();
        let (zoom, copy) = (wb_tools.clone(), wb_tools.clone());
        let (zoom_item, copy_item) = (drawn.clone(), drawn.clone());
        let zoom_session = session.clone();
        view()
            .absolute()
            .top(px(6.0))
            .right(px(6.0))
            .flex_row()
            .items_center()
            .h(px(24.0))
            .px(px(2.0))
            .gap(px(2.0))
            .rounded(px(look::CONTROL_RADIUS))
            .border(px(0.5))
            .border_color(p.line)
            .bg(p.content)
            .style_with(look::liquid::skin(look::liquid::Part::PictureBar))
            .opacity(0.0)
            .group_hover_named("plot", |s| s.opacity(1.0))
            .test_id("output-plot-tools")
            .child(
                look::icon_button("zoom", false, || false)
                    .test_id("output-plot-zoom")
                    .label("Zoom plot")
                    .tooltip(look::tip("Zoom plot"))
                    .on_press(move || {
                        zoom.plot_window
                            .zoom_picture(&zoom, &zoom_session(), zoom_item.clone());
                    }),
            )
            .child(
                look::icon_button("edit.copy", false, || false)
                    .test_id("output-plot-copy")
                    .label("Copy plot")
                    .tooltip(look::tip("Copy plot"))
                    .on_press(move || crate::plot_window::copy(&copy, copy_item.clone())),
            )
    }) as std::rc::Rc<dyn Fn() -> View>;
    plot(&value, display_size, wb.pictures, Some(tools))
}

/// The narrowest and widest a table's column starts, in its text's digits.
const COLUMN_DIGITS: (f32, f32) = (3.0, 28.0);

/// How wide a table's column starts and how wide it grows into room beside
/// the table: its widest text's width, at first within `COLUMN_DIGITS`.
/// `head` is its name's width as drawn; `measure` gives a text's.
fn column_width<'a>(
    head: f32,
    texts: impl Iterator<Item = &'a str>,
    measure: impl Fn(&str) -> f32,
) -> (f32, f32) {
    // The code font's own letters are all as wide: of the plain texts only
    // the longest is measured, and each with others (é, β, 中).
    let (plain, others): (Vec<_>, Vec<_>) = texts.partition(|t| t.is_ascii());
    let longest = plain.into_iter().max_by_key(|t| t.len());
    let widest = others.into_iter().chain(longest).map(&measure);
    let [least, most] = [COLUMN_DIGITS.0, COLUMN_DIGITS.1].map(|n| n * measure("0"));
    let whole = widest.fold(head, f32::max).max(least);
    (whole.min(most).ceil(), whole.ceil())
}

/// The table's columns at today's sizes, measured in the font they are
/// drawn in, with the room at each cell's sides.
fn column_widths(table: &notebook::html_table::Table) -> Vec<(f32, f32)> {
    let (words, heading) = (
        look::columns::words().code(),
        look::columns::heading().code(),
    );
    let pad = 2.0 * look::GAP_8;
    (table.columns.iter().enumerate())
        .map(|(column, name)| {
            let texts = table.rows.iter().filter_map(|row| row.get(column));
            let (start, whole) =
                column_width(heading.width(name), texts.map(String::as_str), |t| {
                    words.width(t)
                });
            (start + pad, whole + pad)
        })
        .collect()
}

/// A data frame under a cell (`app/src/editor/output_table.rs` and
/// `cell_view.rs` `render_table`): a grid in the code font, its header on
/// the chunk colour, every other row faintly shaded, the row index muted,
/// scrolling sideways when wide; the kernel's note of its size under it.
/// A long text is cut only where the table fills its place already.
pub fn output_table(mut table: notebook::html_table::Table) -> AnyElement {
    let p = palette();
    let caption = table.caption.take();
    if let Some(first) = table.columns.first_mut().filter(|name| name.is_empty()) {
        *first = "#".to_string();
    }
    let table = std::rc::Rc::new(table);
    // Follows General's sizes and code font, as the text does.
    let measured = table.clone();
    let widths = computed(move || column_widths(&measured));
    let cell = |value: String, column: usize, muted: bool| {
        let width = move || widths.with(|w| w[column]);
        view()
            .w(move || px(width().0))
            .max_w(move || px(width().1))
            .h(move || px(look::dense_row()))
            .flex_grow(1.0)
            .flex_shrink(0.0)
            .justify_center()
            .px(px(look::GAP_8))
            .overflow_hidden()
            .child(
                text(value)
                    .font_family(look::mono_family)
                    .text_size(move || px(look::small()))
                    .text_color(if muted { p.muted } else { p.text })
                    .number_of_lines(1)
                    .text_overflow(nsh_core::EllipsizeMode::Tail)
                    .select_text(),
            )
    };
    let all = move || px(widths.with(|w| w.iter().map(|(start, _)| start).sum()));
    let mut grid = view().w(all).min_w(relative(1.0));
    let mut head = view()
        .flex_row()
        .flex_none()
        .bg(look::liquid::washed(p.chunk))
        .border_b(px(0.5))
        .border_b_color(p.line);
    for (column, name) in table.columns.iter().enumerate() {
        head = head.child(
            cell(name.clone(), column, false).style_with(|s| s.font_weight(FontWeight::SEMIBOLD)),
        );
    }
    grid = grid.child(head);
    for (r, row) in table.rows.iter().enumerate() {
        let mut line = view()
            .flex_row()
            .flex_none()
            .border_b(px(0.5))
            .border_b_color(p.line);
        if r % 2 == 1 {
            line = line.bg(p.ink(3.0));
        }
        for column in 0..table.columns.len() {
            let value = row.get(column).cloned().unwrap_or_default();
            line = line.child(cell(value, column, column == 0));
        }
        grid = grid.child(line);
    }
    view()
        .w_full()
        .gap(px(4.0))
        .child(
            view()
                .w_full()
                .rounded(px(look::CODE_RADIUS))
                .border(px(0.5))
                .border_color(p.line)
                .overflow_hidden()
                .test_id("table")
                .child(scroll().horizontal().child(grid)),
        )
        .child(caption.map(|c| {
            text(c)
                .text_size(move || px(look::small()))
                .text_color(p.faint)
                .select_text()
        }))
        .into_element()
}

/// After an agent added or changed cell `id`: scrolls to it and lights it
/// up for a moment, unless General's "Follow the AI's edits" is off
/// (today's `follow_agent`, 1.6 s).
pub fn follow_agent(wb: &Workbench, id: &str) {
    if !crate::settings::general().follow_agent {
        return;
    }
    let Some(cell) = wb.cell_refs.borrow().get(id).copied() else {
        return;
    };
    to_the_top(wb, cell, || {});
    light(wb, id);
}

/// Lights up cell `id` for a moment.
pub(crate) fn light(wb: &Workbench, id: &str) {
    wb.lit_cell.set(Some(id.to_string()));
    let (lit, id) = (wb.lit_cell, id.to_string());
    spawn(async move {
        timer(std::time::Duration::from_millis(1600)).await;
        if lit.with_untracked(|l| l.as_deref() == Some(id.as_str())) {
            lit.set(None);
        }
    });
}

#[cfg(test)]
mod table_tests {
    use proptest::prelude::*;

    use super::{COLUMN_DIGITS, column_width};

    /// A text's width in a code font whose plain letters are `letter` wide
    /// and whose others, from a stand-in font, up to twice that.
    fn drawn(text: &str, letter: f32) -> f32 {
        let wide =
            |c: char| 1.0 + f32::from(u8::from(!c.is_ascii())) * (c as u32 % 11) as f32 / 10.0;
        text.chars().map(|c| wide(c) * letter).sum()
    }

    proptest! {
        /// A column holds every text once it has grown, and from the start
        /// each of at most 28 digits, at any size of the text (at Interface
        /// size 18, 22.8 read "22…": Juanjose, 2026-12-26).
        #[test]
        fn a_columns_text_fits(
            texts in prop::collection::vec("[ -~]{0,40}|[ -~é-ώ一-十]{0,40}", 0..12),
            head in 0.0_f32..400.0,
            letter in 5.0_f32..15.0,
        ) {
            let (start, whole) =
                column_width(head, texts.iter().map(String::as_str), |t| drawn(t, letter));
            let (least, most) = (COLUMN_DIGITS.0 * letter, COLUMN_DIGITS.1 * letter);
            prop_assert!(least <= start && start <= whole && start <= most.ceil());
            for width in texts.iter().map(|t| drawn(t, letter)).chain([head]) {
                prop_assert!(width <= whole + 0.01, "{width} of {whole}");
                prop_assert!(width.min(most) <= start + 0.01, "{width} of {start}");
            }
        }
    }
}

#[cfg(test)]
mod plot_tests {
    use std::{collections::HashMap, time::Duration};

    use base64::Engine as _;
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;
    use serde_json::json;

    use super::*;

    #[component]
    fn Plots() -> impl IntoElement {
        let mut png = resvg::tiny_skia::Pixmap::new(640, 360).unwrap();
        png.fill(resvg::tiny_skia::Color::BLACK);
        let encoded = base64::engine::general_purpose::STANDARD.encode(png.encode_png().unwrap());
        let mime = "image/png";
        let mut plain = json!({"output_type": "display_data", "data": {(mime): encoded}});
        let key = notebook::image_key(&plain["data"][mime]);
        let pictures = signal(HashMap::from([(
            key,
            Picture::Ready(
                crate::workbench::data_url(mime, &encoded),
                crate::plot_image::intrinsic_size(mime, &encoded),
            ),
        )]));
        let pages = signal(HashMap::new());
        let ordinary = notebook::show(&plain);
        plain["metadata"] = json!({(mime): {"width": 320, "height": 180}});
        let retina = notebook::show(&plain);
        plain["metadata"] = json!({(mime): {"width": 960, "height": 540}});
        let oversized = notebook::show(&plain);
        plain["metadata"] = json!({"width": 320});
        let width_only = notebook::show(&plain);

        let mut out = view();
        for (id, shown, room) in [
            ("retina", retina.clone(), 1000.0),
            ("ordinary", ordinary, 1000.0),
            ("narrow", retina, 240.0),
            ("capped", oversized, 1000.0),
            ("width-only", width_only, 1000.0),
        ] {
            out = out.child(
                view()
                    .w(px(room))
                    .test_id(id)
                    .child(render_output(shown, pictures, pages))
                    .child(view().h(px(5.0)).test_id("after-plot")),
            );
        }
        out
    }

    #[test]
    fn plots_use_display_dimensions_and_leave_no_band_when_constrained() {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<Plots>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(1100.0), px(1500.0));
        let mut app = Headless::start(config).unwrap();
        app.wait_for_within("id:width-only >> id:after-plot", Duration::from_secs(5))
            .unwrap();
        let bounds = |id: &str| app.screen().layout(id).unwrap().unwrap().bounds;
        for (id, width, height) in [
            ("retina", 320.0, 180.0),
            ("ordinary", 640.0, 360.0),
            ("narrow", 240.0, 135.0),
            ("capped", look::PLOT_MAX_WIDTH, 405.0),
            ("width-only", 320.0, 180.0),
        ] {
            let plot = bounds(&format!("id:{id} >> id:plot"));
            let after = bounds(&format!("id:{id} >> id:after-plot"));
            assert_eq!(
                plot.size,
                nsh_core::geometry::size(px(width), px(height)),
                "{id}"
            );
            assert_eq!(after.origin.y, plot.origin.y + plot.size.height, "{id}");
        }
    }
}

#[cfg(test)]
mod running_tests {
    /// The running mark shows only while a cell runs, not while it waits,
    /// and goes when the run ends or fails: the same rule as its words,
    /// which say the time from 1 second (Q1294).
    #[test]
    fn a_cell_shows_the_running_mark_only_while_it_runs() {
        use super::spins;
        use crate::workbench::RunView;
        let waiting = RunView::default();
        assert!(!spins(&waiting));
        let running = RunView {
            started_ms: Some(1_000),
            ..RunView::default()
        };
        assert!(spins(&running));
        assert_eq!(super::status_text(Some(&running), 1_500).0, "");
        assert_eq!(super::status_text(Some(&running), 2_000).0, "running 1.0s");
        assert_eq!(super::status_text(Some(&running), 13_000).0, "running 12s");
        let failed = RunView {
            started_ms: Some(1_000),
            finished: true,
            finished_ms: Some(13_000),
            status: Some("error".into()),
            ..RunView::default()
        };
        assert!(!spins(&failed));
        assert_eq!(super::status_text(Some(&failed), 0).0, "failed after 12s");
        assert_eq!(super::run_clock(Some(&failed)), 0);
        assert_eq!(super::run_clock(None), 0);
    }
}
