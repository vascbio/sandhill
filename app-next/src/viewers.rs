//! The editor pane's views of files that aren't notebooks
//! (`docs/decisions/files.md`):
//!
//! - **Text documents** (scripts, Markdown, CSV/TSV, shell, JSON, YAML,
//!   TOML, bioinformatics text and plain text): one editor for the whole
//!   file, with line numbers; Markdown and plain text wrap. Markdown has a
//!   rendered view. A file over 5 MB shows its first 5 MB, read-only, with
//!   a way to open it in its default app.
//! - **Previews** of pictures and PDFs, with today's toolbar: the pages,
//!   Fit, the zoom, Actual Size and the hand.
//!
//! The editor's insides (colouring by tree-sitter, completion, hover,
//! find, the outline) are built by the editor's own phase-2 work; this
//! file only places the editor and saves what it holds.

use std::time::Duration;

use nsh_core::prelude::*;

use crate::icons::icon;
use crate::look::{self, palette};
use crate::media::native;
use crate::notebook::{self, Format};
use crate::workbench::{MediaState, Workbench};

/// A bar button (`app/src/look.rs` `bar_button`): 20 high, `px 8`, round
/// 6, 14 px muted text, an icon first when it has one.
pub fn bar_button(symbol: Option<&str>, label: &str) -> View {
    let p = palette();
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .h(px(look::control_row()))
        .px(px(look::TAB_PAD))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .cursor_pointer()
        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
        .child(symbol.map(|s| icon(s, look::ICON, p.muted)))
        .child((!label.is_empty()).then(|| {
            text(label.to_string())
                .text_size(px(look::tab_text()))
                .text_color(p.muted)
        }))
}

/// The editor's language name for a document's: nsh's editor knows its
/// languages by these.
fn editor_language(nb: &notebook::Notebook) -> Option<String> {
    let lang = nb.language.as_deref()?;
    Some(
        match lang {
            "r" => "r",
            "python" => "python",
            "markdown" => "markdown",
            "bash" | "sh" | "shell" => "bash",
            "json" => "json",
            "yaml" => "yaml",
            "toml" => "toml",
            other => other,
        }
        .to_string(),
    )
}

/// A text document: one editor for the whole file, or Markdown rendered.
pub fn document_view(wb: &Workbench) -> AnyElement {
    let Some(nb) = wb.notebook.get_untracked() else {
        return view().into_element();
    };
    let Some(cell) = nb.cells.first().cloned() else {
        return view().into_element();
    };
    let id = cell.id.clone();
    let edit_wb = wb.clone();
    let wraps = matches!(nb.format, Format::Markdown | Format::Text)
        && matches!(nb.language.as_deref(), Some("markdown" | "text") | None);
    let source = signal(cell.source.clone());
    // The code editor of scripts and cells (src/editor): Sandhill's
    // colouring, completion, hover and find.
    let language = editor_language(&nb).unwrap_or_default();
    let editor = crate::editor::code_editor(&language, &cell.source, move |text| {
        source.set(text.to_string());
        edit_wb.edited(&id, text);
        edit_wb.find.refresh();
        crate::editor::language::edited(&edit_wb, &id);
        edit_wb.outline.edits.update(|n| *n += 1);
    });
    let api = editor.api;
    let focused = signal(false);
    crate::panes::side::help::bind_editor(wb, api, focused, language);
    let target = wb.side.editor_link;
    let rel = wb.open_file.get_untracked();
    effect(move || {
        let Some((path, line, column)) = target.get() else {
            return;
        };
        if rel.as_deref() != Some(&path) {
            return;
        }
        request_animation_frame(move |_| {
            if let Some(api) = api.api::<nsh_base::EditorApi>() {
                let source = api.value();
                let row = line
                    .saturating_sub(1)
                    .min(source.lines().count().saturating_sub(1) as u32);
                let pos = nsh_base::EditorPosition::new(row, column.saturating_sub(1));
                api.focus();
                api.set_selections(vec![nsh_base::EditorSelection::caret(pos)]);
                api.reveal_position(pos, true);
                target.set(None);
            }
        });
    });
    let (source_wb, source_id) = (wb.clone(), cell.id.clone());
    let (focus, blur) = (wb.clone(), wb.find.clone());
    let code = crate::editor::language::completion::complete(wb, editor.element, api, move || {
        crate::editor::language::cell_source(&source_wb, &source_id)
    })
    .read_only(nb.truncated)
    .line_numbers(true)
    .soft_wrap(wraps)
    .test_id("document")
    .flex_1()
    .min_h(px(0.0))
    .on_focus(move || {
        focused.set(true);
        focus.find.focused(0);
        // After the editor binds its own keys for the focus (Tab).
        let focuses = focus.focuses;
        spawn(async move {
            timer(Duration::ZERO).await;
            focuses.update(|n| *n += 1);
        });
    })
    .on_blur(move || {
        focused.set(false);
        blur.blurred(0);
    });
    let code = wb.find.attach(code, api, 0);
    // ⌘↵ and ⇧↵ run the statement at the caret in R and Python scripts.
    if let Some(language) = editor_language(&nb)
        .as_deref()
        .and_then(crate::editor::language::code_language)
    {
        crate::editor::run::bind_keys(wb, language.to_string());
    }
    let rendered = wb.markdown_rendered;
    let truncated = nb.truncated.then(|| truncated_note(wb, nb.path.clone()));
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(truncated)
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .style_when(move || rendered.get(), |s| s.hidden())
                .child(code),
        )
        .child(when(
            move || rendered.get(),
            move || {
                scroll().flex_1().child(
                    view()
                        .px(px(24.0))
                        .py(px(16.0))
                        .child(
                            nsh_base::text_view()
                                .markdown(Some(SharedString::from(source.get())))
                                .selectable(true),
                        )
                        .test_id("markdown-rendered"),
                )
            },
        ))
        .into_element()
}

/// "Read-only: showing the first 5 MB of this file." with Open with
/// Default App (today's `render_truncated_note`).
fn truncated_note(wb: &Workbench, path: String) -> View {
    let p = palette();
    let wb = wb.clone();
    view()
        .flex_row()
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_8))
        .px(px(look::PANE_PAD_X))
        .py(px(6.0))
        .bg(p.chrome)
        .child(
            text("Read-only: showing the first 5 MB of this file.")
                .text_size(px(look::small()))
                .text_color(p.muted),
        )
        .child(
            crate::window::button(
                if wb.host == sandhill_link::LOCAL {
                    "Open with Default App"
                } else {
                    "Download to This Mac and Open"
                },
                false,
            )
            .h(px(look::control_row()))
            .test_id("truncated-open-external")
            .on_press(move || crate::panes::files::open_external(&wb, path.clone())),
        )
}

/// The editor strip's actions for a text document: Markdown's view
/// switch, then Save (dimmed with nothing to save).
pub fn document_bar(wb: &Workbench) -> View {
    let nb = wb.notebook;
    let rendered = wb.markdown_rendered;
    let dirty = wb.dirty;
    let save = wb.clone();
    let markdown = nb.with_untracked(|n| n.as_ref().is_some_and(|n| n.format == Format::Markdown));
    let job = wb.clone();
    let line = wb.clone();
    let run_line = nb.with_untracked(|doc| {
        doc.as_ref()
            .filter(|d| d.single_editor())
            .and_then(|d| d.language.as_deref())
            .and_then(crate::editor::language::code_language)
            .map(str::to_string)
    });
    let is_script = nb.with_untracked(|doc| {
        doc.as_ref()
            .is_some_and(|doc| crate::panes::bottom::jobs::is_job_script(&doc.path))
    });
    view()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .child(markdown.then(|| {
            dynamic(move || {
                bar_button(
                    None,
                    if rendered.get() {
                        "Edit source"
                    } else {
                        "Rendered view"
                    },
                )
                .test_id("markdown-view")
                .on_press(move || rendered.update(|r| *r = !*r))
            })
        }))
        // R and Python scripts: Run line (⌘↵), as today's.
        .child(run_line.map(|language| {
            bar_button(Some("run"), "Run line")
                .test_id("run-line")
                .tooltip(look::tip("Run the line or selection (⌘↵)"))
                .on_press(move || {
                    if let Some((api, _)) = line.find.editor(0) {
                        crate::editor::run::run_statement(&line, &api, &language);
                    }
                })
        }))
        .child(is_script.then(|| {
            bar_button(Some("run"), "Run as job")
                .test_id("run-as-job")
                .on_press(move || job.bottom.jobs.run_open_script(&job))
        }))
        .child(save_button(dirty, move || save.save()))
}

/// Save, dimmed while there is nothing to save.
pub fn save_button(dirty: Signal<bool>, save: impl Fn() + 'static) -> View {
    bar_button(Some("doc.save"), "Save")
        .test_id("save")
        .opacity(move || if dirty.get() { 1.0_f32 } else { 0.45 })
        .on_press(save)
}

/// A preview of a picture or a PDF.
pub fn media_view(wb: &Workbench) -> AnyElement {
    let p = palette();
    let media = wb.media;
    let preview = wb.preview;
    dynamic(move || {
        let Some(doc) = media.get() else {
            return view().into_element();
        };
        match doc.state {
            MediaState::Loading => view()
                .p(px(16.0))
                .child(text("Loading preview…").text_color(p.muted))
                .into_element(),
            MediaState::Failed(err) => view()
                .p(px(16.0))
                .child(text(format!("This file could not be previewed: {err}")).text_color(p.err))
                .into_element(),
            MediaState::Ready(file) => {
                let id = format!("preview-{}", doc.rel);
                // The toolbar follows the view: its page and scale change
                // with PDFKit's own gestures too.
                let poll = id.clone();
                set_interval(Duration::from_millis(150), move || {
                    let id = poll.clone();
                    spawn(async move {
                        if let Ok(Some(state)) =
                            run_on_main_thread(move || native::state(&id)).await
                            && state != preview.shown.get_untracked()
                        {
                            preview.shown.set(state);
                        }
                    });
                });
                native(native::NAME)
                    .flex_1()
                    .test_id("preview")
                    .prop("id", serde_json::Value::String(id))
                    .prop("pdf", serde_json::Value::Bool(doc.pdf))
                    .prop("file", serde_json::Value::String(file))
                    .prop("zoom", move || match preview.zoom.get() {
                        Some(z) => serde_json::json!(z),
                        None => serde_json::Value::Null,
                    })
                    .prop("page", move || serde_json::json!(preview.page.get()))
                    .prop("hand", move || serde_json::Value::Bool(preview.hand.get()))
                    .prop(
                        "dark",
                        || serde_json::Value::Bool(nsh_core::element::dark()),
                    )
                    .into_element()
            }
        }
    })
    .into_element()
}

/// A preview's toolbar (`app/src/editor/media.rs` `render_toolbar`): the
/// pages and arrows for a PDF ("Preview" for a picture), then −, Fit, the
/// zoom, Actual Size, + and the hand.
pub fn media_bar(wb: &Workbench) -> View {
    let p = palette();
    let preview = wb.preview;
    let media = wb.media;
    let step = move |factor: f64| {
        let scale = preview.shown.get_untracked().scale.max(0.05);
        preview.zoom.set(Some((scale * factor).clamp(0.05, 16.)));
    };
    let turn = move |delta: isize| {
        let shown = preview.shown.get_untracked();
        let page = shown
            .page
            .saturating_add_signed(delta)
            .min(shown.pages.saturating_sub(1));
        preview.page.set(page);
    };
    view()
        .flex_row()
        .items_center()
        .h_full()
        .px(px(6.0))
        .gap(px(6.0))
        .child(dynamic(move || {
            let shown = preview.shown.get();
            if shown.pages > 0 {
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        bar_button(Some("previous"), "")
                            .opacity(if shown.page == 0 { 0.35 } else { 1.0 })
                            .tooltip(look::tip("Previous page"))
                            .test_id("media-previous")
                            .on_press(move || turn(-1)),
                    )
                    .child(
                        text(format!("{} / {}", shown.page + 1, shown.pages))
                            .text_size(px(look::small()))
                            .text_color(p.muted),
                    )
                    .child(
                        bar_button(Some("next"), "")
                            .opacity(if shown.page + 1 >= shown.pages {
                                0.35
                            } else {
                                1.0
                            })
                            .tooltip(look::tip("Next page"))
                            .test_id("media-next")
                            .on_press(move || turn(1)),
                    )
                    .into_element()
            } else {
                text("Preview")
                    .text_size(px(look::small()))
                    .text_color(p.muted)
                    .into_element()
            }
        }))
        .child(when(
            move || media.with(|m| matches!(m, Some(d) if matches!(d.state, MediaState::Ready(_)))),
            move || {
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        bar_button(None, "−")
                            .tooltip(look::tip("Zoom out"))
                            .test_id("media-zoom-out")
                            .on_press(move || step(1. / 1.25)),
                    )
                    .child(
                        bar_button(None, "Fit")
                            .tooltip(look::tip("Fit to pane"))
                            .test_id("media-fit")
                            .on_press(move || preview.zoom.set(None)),
                    )
                    .child(dynamic(move || {
                        preview.zoom.get().map(|z| {
                            text(format!("{:.0}%", z * 100.))
                                .text_size(px(look::small()))
                                .text_color(p.muted)
                        })
                    }))
                    .child(
                        bar_button(None, "Actual Size")
                            .tooltip(look::tip("Actual size"))
                            .test_id("media-actual-size")
                            .on_press(move || preview.zoom.set(Some(1.))),
                    )
                    .child(
                        bar_button(None, "+")
                            .tooltip(look::tip("Zoom in"))
                            .test_id("media-zoom-in")
                            .on_press(move || step(1.25)),
                    )
                    .child(dynamic(move || {
                        let hand = preview.hand.get();
                        let b = look::icon_button("preview.hand", false, move || hand)
                            .tooltip(look::tip(if hand {
                                "Back to the pointer"
                            } else {
                                "Move the picture"
                            }))
                            .test_id("media-hand")
                            .on_press(move || preview.hand.update(|h| *h = !*h));
                        if hand { b.bg(p.accent_a(0.16)) } else { b }
                    }))
            },
        ))
}
