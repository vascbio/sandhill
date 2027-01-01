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

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use nsh_core::prelude::*;

use crate::icons::icon;
use crate::look::{self, palette};
use crate::media::native;
use crate::notebook::{self, Format};
use crate::workbench::{MediaState, Preview, Workbench};

/// A bar button (`app/src/look.rs` `bar_button`): 20 high, `px 8`, round
/// 6, 14 px muted text, an icon first when it has one.
pub fn bar_button(symbol: Option<&str>, label: &str) -> View {
    let p = palette();
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .h(move || px(look::control_row()))
        .px(px(look::TAB_PAD))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
        .focus_visible(look::focus_ring)
        .child(symbol.map(|s| icon(s, look::icon, p.muted)))
        .child((!label.is_empty()).then(|| {
            text(label.to_string())
                .text_size(move || px(look::label()))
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
    // Long lines wrap as the file type's saved choice says (the Wrap
    // button; Markdown and plain text by default).
    let wrap_kind = wrap_kind(&nb, 0);
    let wrap_changes = wb.wrap_changes;
    let wraps = Prop::bind(move || {
        wrap_changes.get();
        // General's wrap choices too, in every open project.
        let _ = crate::settings::changed();
        wrap_kind.is_some_and(crate::settings::editor_soft_wrap)
    });
    let source = signal(cell.source.clone());
    // The code editor of scripts and cells (src/editor): Sandhill's
    // colouring, completion, hover and find.
    let language = editor_language(&nb).unwrap_or_default();
    let editor = crate::editor::code_editor(&language, &cell.source, move |text| {
        source.set(text.to_string());
        edit_wb.typed(&id, text);
        edit_wb.find.refresh();
        crate::editor::language::edited(&edit_wb, &id);
        edit_wb.outline.edits.update(|n| *n += 1);
    });
    let api = editor.api;
    let focused = signal(false);
    let of_help = crate::editor::language::code_language(&language);
    crate::panes::side::help::bind_editor(wb, api, focused, move |_, _| of_help);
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
    let code = crate::editor::edit_menu::follow(wb, code, api, nb.truncated);
    let code = wb.find.attach(code, api, 0);
    // ⌘↵ and ⇧↵ run the statement at the caret in R and Python scripts.
    // A text file only coloured as R or Python doesn't run.
    if let Some(language) = editor_language(&nb)
        .filter(|_| !nb.can_recolour())
        .as_deref()
        .and_then(crate::editor::language::code_language)
    {
        crate::editor::run::bind_keys(wb, language.to_string());
    }
    // CSV and TSV: the header row stays pinned over the text once it
    // scrolls (today's delimited.rs).
    let pinned = (nb.format == Format::Delimited).then(|| {
        let sep = if nb.language.as_deref() == Some("csv") {
            b','
        } else {
            b'\t'
        };
        pinned_header(api, source, sep)
    });
    let rendered = wb.markdown_rendered;
    let page_scroll = wb.page_scroll.clone();
    let (images_wb, folder) = (wb.clone(), nb.folder().to_string());
    let truncated = nb.truncated.then(|| truncated_note(wb, nb.path.clone()));
    // A script or text file follows its file on disk (`crate::on_disk`).
    let on_disk = crate::on_disk::follows(&nb).then(|| {
        crate::on_disk::watch(wb, nb.path.clone());
        crate::on_disk::line(wb, nb.path.clone())
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(truncated)
        .child(on_disk)
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .relative()
                .style_when(move || rendered.get(), |s| s.hidden())
                .child(code)
                .child(pinned),
        )
        .child(when(
            move || rendered.get(),
            move || {
                // Lines fill the column up to GitHub's width, the page
                // centred once there's room left over (Juanjose, 2026-11-29).
                let page = page_scroll.follow(scroll(), element_ref(), || 0.0);
                images_wb.md_images.follow_page(&images_wb);
                page.flex_1().child(
                    view()
                        .px(px(24.0))
                        .py(px(16.0))
                        .child(look::reading_page(
                            (images_wb.md_images)
                                .show(
                                    &images_wb,
                                    look::editor_document_text().test_id("markdown-page"),
                                    0,
                                    folder.clone(),
                                    None,
                                    move || source.get(),
                                )
                                .selectable(true)
                                .selection_color(look::text_highlight),
                        ))
                        .test_id("markdown-rendered"),
                )
            },
        ))
        .into_element()
}

/// A CSV's or TSV's first record over the text once it scrolls down, at
/// the text's own place and sideways scroll, its fields in their columns'
/// colours, bold (today's pinned header editor).
fn pinned_header(
    editor: ComponentRef<nsh_base::Editor>,
    source: Signal<String>,
    sep: u8,
) -> AnyElement {
    let p = palette();
    // Read again once the editor is there (it mounts after this view).
    let mounted = signal(0_u32);
    dynamic(move || {
        mounted.get();
        let Some(api) = editor.api::<nsh_base::EditorApi>() else {
            if mounted.get_untracked() < 120 {
                request_animation_frame(move |_| mounted.update(|n| *n += 1));
            }
            return None;
        };
        let offset = api.scroll_offset_tracked();
        if offset.y <= px(0.5) {
            return None;
        }
        let text = source.get();
        let end = text.find('\n').unwrap_or(text.len());
        let header = text[..end].trim_end_matches('\r').to_string();
        // Measured on the first row in view (rows off screen have no box):
        // the first row's place unscrolled, the text's left as scrolled.
        let line = api.visible_range().start.line;
        let at = nsh_base::EditorPosition::new(line, 0);
        let first = api
            .range_bounds(nsh_base::EditorRange::new(at, at))
            .first()?
            .bounds;
        let height = first.size.height;
        let top = first.origin.y + offset.y - height * line as f32;
        // Clipped to the text's side of the line numbers.
        let text_left = first.origin.x + offset.x;
        let mut row = view()
            .flex_row()
            .absolute()
            .top(top)
            .left(px(0.0) - offset.x);
        let mut last = 0;
        for (range, look) in crate::editor::bio_text::delimited_spans(&header, sep) {
            if range.start > last {
                row = row.child(field(&header[last..range.start], None));
            }
            let colour = look.ink.map(|ink| {
                let (light, dark) = ink.rgb();
                look::both(light, dark)
            });
            row = row.child(field(&header[range.clone()], colour));
            last = range.end;
        }
        if last < header.len() {
            row = row.child(field(&header[last..], None));
        }
        Some(
            view()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .right(px(0.0))
                .h(top + height + px(2.0))
                .overflow_hidden()
                .bg(p.chunk)
                .border_b(px(0.5))
                .border_b_color(p.line)
                .test_id("pinned-header")
                .child(
                    view()
                        .absolute()
                        .top(px(0.0))
                        .bottom(px(0.0))
                        .left(text_left)
                        .right(px(0.0))
                        .overflow_hidden()
                        .child(row),
                ),
        )
    })
    .into_element()
}

/// A piece of the pinned header, in the editor's code font.
fn field(piece: &str, colour: Option<AdaptiveColor>) -> View {
    let p = palette();
    view().child(
        text(piece.to_string())
            .font_family(look::mono_family)
            .text_size(move || px(look::code()))
            .font_weight(FontWeight::BOLD)
            .text_color(colour.unwrap_or(p.text))
            .number_of_lines(1),
    )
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
        .bg(look::liquid::washed(p.chrome))
        .child(
            text("Read-only: showing the first 5 MB of this file.")
                .text_size(move || px(look::small()))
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
            .h(move || px(look::control_row()))
            .test_id("truncated-open-external")
            .on_press(move || crate::panes::files::open_external(&wb, path.clone())),
        )
}

/// Markdown's view switch, for the editor's bar: Rendered view or Edit
/// source.
pub fn markdown_switch(wb: &Workbench) -> Option<View> {
    let rendered = wb.markdown_rendered;
    let markdown = wb
        .notebook
        .with_untracked(|n| n.as_ref().is_some_and(|n| n.format == Format::Markdown));
    markdown.then(|| {
        view().child(dynamic(move || {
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
        }))
    })
}

/// The language an open R or Python script runs in, line by line; `None`
/// for anything else (a text file coloured as code is colour only).
pub fn script_language(wb: &Workbench) -> Option<String> {
    wb.notebook.with_untracked(|doc| {
        doc.as_ref()
            .filter(|d| d.single_editor() && !d.quarto_source())
            .filter(|d| !d.can_recolour())
            .and_then(|d| d.language.as_deref())
            .and_then(crate::editor::language::code_language)
            .map(str::to_string)
    })
}

/// A script's Run: the line or selection, in its kernel (⌘↵).
pub fn run_line_button(wb: &Workbench, language: String) -> View {
    let line = wb.clone();
    bar_button(Some("run"), "Run")
        .test_id("run-line")
        .tooltip(look::tip("Run the line or selection (⌘↵)"))
        .on_press(move || {
            if let Some((api, _)) = line.find.editor(0) {
                crate::editor::run::run_statement(&line, &api, &language);
            }
        })
}

/// Whether the open document is a script Jobs can run.
pub fn is_job_script(wb: &Workbench) -> bool {
    wb.notebook.with_untracked(|doc| {
        doc.as_ref()
            .is_some_and(|doc| crate::panes::bottom::jobs::is_job_script(&doc.path))
    })
}

/// Runs the open script as a job.
pub fn run_as_job(wb: &Workbench) {
    wb.bottom.jobs.run_open_script(wb);
}

/// The kind of file a Quarto page wraps as: its own, on by default
/// (`docs/decisions/editor-and-kernels.md`, 2026-12-04).
pub(crate) const QUARTO_WRAP: &str = "quarto";

/// The file type a document's cell `ix` wraps by (today's
/// `editor_wrap_type`): Markdown and text cells by "markdown", plain text
/// by its colouring, code by its language; CSV and TSV never wrap.
pub(crate) fn wrap_kind(nb: &notebook::Notebook, ix: usize) -> Option<&'static str> {
    if nb.format == Format::Delimited {
        return None;
    }
    // A Quarto page wraps as Quarto files do (on by default, as Markdown).
    if nb.quarto_source() {
        return Some(QUARTO_WRAP);
    }
    let cell = nb.cells.get(ix)?;
    if cell.kind == notebook::CellKind::Text || nb.format == Format::Markdown {
        return Some("markdown");
    }
    let language = if nb.format == Format::Text {
        nb.language.as_deref()
    } else {
        nb.cell_language(ix).or(nb.language.as_deref())
    };
    Some(match language {
        Some("fasta") => "fasta",
        Some("fastq") => "fastq",
        Some("bio-table") => "bio-table",
        Some("tree") => "tree",
        Some("nextflow") => "nextflow",
        Some("wdl") => "wdl",
        Some("bibtex") => "bibtex",
        Some("r") => "r",
        Some("python") => "python",
        Some("markdown") => "markdown",
        Some("bash" | "sh" | "shell") => "bash",
        Some("json") => "json",
        Some("yaml") => "yaml",
        Some("toml") => "toml",
        _ if nb.format == Format::Text => "text",
        _ => "code",
    })
}

/// The action row's Wrap button (Juanjose, 2026-11-13): long lines wrap or
/// not for every file of the open document's type, remembered on this Mac.
pub fn wrap_button(wb: &Workbench, ix: usize) -> Option<View> {
    let kind = wb
        .notebook
        .with_untracked(|n| n.as_ref().and_then(|n| wrap_kind(n, ix)))?;
    let changes = wb.wrap_changes;
    let on = move || {
        changes.get();
        let _ = crate::settings::changed();
        crate::settings::editor_soft_wrap(kind)
    };
    Some(
        // On is the text colour on a neutral wash (the shared rules; it was
        // the accent).
        look::icon_button("editor.wrap", false, on)
            .test_id("editor-wrap")
            .tooltip(look::tip("Wrap long lines"))
            .on_press(move || {
                crate::settings::save_editor_soft_wrap(
                    kind,
                    !crate::settings::editor_soft_wrap(kind),
                );
                changes.update(|n| *n += 1);
            }),
    )
}

/// The colouring menu beside Wrap (Juanjose, 2026-11-14): what a plain or
/// delimited text file is coloured as, remembered for the file on this
/// Mac; colour only.
pub fn colouring_button(wb: &Workbench) -> Option<View> {
    let (current, recolourable) = wb.notebook.with_untracked(|n| {
        n.as_ref()
            .map(|n| {
                (
                    n.language.clone().unwrap_or_else(|| "text".into()),
                    n.can_recolour(),
                )
            })
            .unwrap_or_default()
    });
    if !recolourable {
        return None;
    }
    let label = notebook::COLOURINGS
        .iter()
        .find(|(key, _)| *key == current)
        .map_or("Plain text", |(_, label)| label);
    let menu = wb.clone();
    Some(
        bar_button(None, label)
            .child(icon("chevron.down", look::icon_small, palette().muted))
            .test_id("text-colouring")
            .tooltip(look::tip("Colour this file as"))
            .on_press(move || colouring_menu(&menu)),
    )
}

fn colouring_menu(wb: &Workbench) {
    use nsh_core::element::desktop::{MenuItem, popup_menu};
    let Some(path) = wb
        .notebook
        .with_untracked(|n| n.as_ref().map(|n| n.path.clone()))
    else {
        return;
    };
    let chosen = crate::settings::text_colouring(&wb.host, &path);
    let auto = wb.clone();
    let mut items = vec![
        MenuItem::new("Automatic")
            .checked(chosen.is_none())
            .on_select(move || set_colouring(&auto, None)),
        MenuItem::separator(),
    ];
    for (key, label) in notebook::COLOURINGS {
        let pick = wb.clone();
        items.push(
            MenuItem::new(label)
                .checked(chosen.as_deref() == Some(key))
                .on_select(move || set_colouring(&pick, Some(key))),
        );
    }
    drop(popup_menu(items));
}

/// Colours the open text file as `choice` (`None`: its type's own) and
/// remembers it; unsaved edits stay, and the editor is made again.
pub(crate) fn set_colouring(wb: &Workbench, choice: Option<&str>) {
    let Some(nb) = wb.notebook.get_untracked().filter(|n| n.can_recolour()) else {
        return;
    };
    let text = nb
        .cells
        .first()
        .and_then(|c| wb.cell_source(&c.id))
        .unwrap_or_default();
    crate::settings::save_text_colouring(&wb.host, &nb.path, choice);
    let Ok(again) = notebook::parse_loaded(&nb.path, &text, nb.truncated) else {
        return;
    };
    let again = match choice {
        Some(choice) => again.recoloured(choice),
        None => again,
    };
    let dirty = wb.dirty.get_untracked();
    for cell in &again.cells {
        wb.edited(&cell.id, &cell.source);
    }
    let target = wb.notebook;
    let flag = wb.dirty;
    wb.editors_made_again();
    target.set(None);
    // The project's owner: emptying the notebook draws again what asked
    // (`crate::tasks`).
    wb.task(async move {
        timer(Duration::ZERO).await;
        target.set(Some(again));
        flag.set(dirty);
    });
}

/// Save, dimmed while there is nothing to save.
pub fn save_button(dirty: Signal<bool>, save: impl Fn() + 'static) -> View {
    bar_button(Some("doc.save"), "Save")
        .test_id("save")
        .opacity(move || if dirty.get() { 1.0_f32 } else { 0.45 })
        .on_press(save)
}

/// Save as its icon, where the editor's bar is short of room: faint while
/// there is nothing to save (Juanjose's design for the window,
/// 2026-11-28).
pub fn save_icon_button(dirty: Signal<bool>, save: impl Fn() + 'static) -> View {
    look::icon_button("doc.save", false, || false)
        .test_id("save")
        .tooltip(look::tip("Save"))
        .opacity(move || if dirty.get() { 1.0_f32 } else { 0.45 })
        .on_press(save)
}

/// Whether long lines of the open document's cell `ix` wrap, for its kind
/// of file; `None` when they never do (CSV and TSV).
pub fn wrapped(wb: &Workbench, ix: usize) -> Option<bool> {
    let kind = wb
        .notebook
        .with_untracked(|n| n.as_ref().and_then(|n| wrap_kind(n, ix)))?;
    Some(crate::settings::editor_soft_wrap(kind))
}

/// Wraps long lines, or stops, for every file of the open document's kind,
/// as the Wrap button does.
pub fn toggle_wrap(wb: &Workbench, ix: usize) {
    let Some(kind) = wb
        .notebook
        .with_untracked(|n| n.as_ref().and_then(|n| wrap_kind(n, ix)))
    else {
        return;
    };
    crate::settings::save_editor_soft_wrap(kind, !crate::settings::editor_soft_wrap(kind));
    wb.wrap_changes.update(|n| *n += 1);
}

/// A preview of a picture or a PDF, which follows its file.
pub fn media_view(wb: &Workbench) -> AnyElement {
    let p = palette();
    let (wb, media, preview) = (wb.clone(), wb.media, wb.preview);
    dynamic(move || {
        let Some(doc) = media.get() else {
            return view().into_element();
        };
        doc.follow(&wb);
        let (here, pdf) = (wb.clone(), doc.pdf);
        let state = computed(move || doc.state(&here));
        // The view is made once: it is told of the next copy, and keeps what
        // is looked at.
        let shows = computed(move || match state.get() {
            MediaState::Ready(_) => MediaState::Ready(String::new()),
            other => other,
        });
        dynamic(move || match shows.get() {
            MediaState::Loading => view()
                .p(px(16.0))
                .child(text("Loading preview…").text_color(p.muted))
                .into_element(),
            MediaState::Failed(err) => view()
                .p(px(16.0))
                .child(text(format!("This file could not be previewed: {err}")).text_color(p.err))
                .into_element(),
            MediaState::Ready(_) => drawn(preview, pdf, state),
        })
        .into_element()
    })
    .into_element()
}

/// The copy that `state` names, as the Mac draws it, with what the toolbar
/// asks of it.
fn drawn(preview: Preview, pdf: bool, state: Memo<MediaState>) -> AnyElement {
    // Its own: another window may show a file of the same name.
    static VIEWS: AtomicU64 = AtomicU64::new(0);
    let id = format!("preview-{}", VIEWS.fetch_add(1, Ordering::Relaxed));
    // The toolbar follows the view: its page and scale change with PDFKit's
    // own gestures too.
    let poll = id.clone();
    set_interval(Duration::from_millis(150), move || {
        let id = poll.clone();
        spawn(async move {
            if let Ok(Some(state)) = run_on_main_thread(move || native::state(&id)).await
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
        .prop("pdf", serde_json::Value::Bool(pdf))
        .prop("file", move || match state.get() {
            MediaState::Ready(copy) => serde_json::Value::String(copy),
            _ => serde_json::Value::Null,
        })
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

/// A preview's toolbar (`app/src/editor/media.rs` `render_toolbar`): the
/// pages and arrows for a PDF ("Preview" for a picture), then −, Fit, the
/// zoom, Actual Size, + and the hand.
pub fn media_bar(wb: &Workbench) -> View {
    let p = palette();
    let (wb, media, preview) = (wb.clone(), wb.media, wb.preview);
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
                            .text_size(move || px(look::small()))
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
                    .text_size(move || px(look::small()))
                    .text_color(p.muted)
                    .into_element()
            }
        }))
        .child(when(
            move || {
                let state = media.get().map(|doc| doc.state(&wb));
                matches!(state, Some(MediaState::Ready(_)))
            },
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
                                .text_size(move || px(look::small()))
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
                        look::icon_button("preview.hand", false, move || hand)
                            .tooltip(look::tip(if hand {
                                "Back to the pointer"
                            } else {
                                "Move the picture"
                            }))
                            .test_id("media-hand")
                            .on_press(move || preview.hand.update(|h| *h = !*h))
                    }))
            },
        ))
}

#[cfg(test)]
mod wrap_tests {
    use super::wrap_kind;
    use crate::notebook::parse;

    #[test]
    fn files_wrap_by_their_type_and_tables_never() {
        let kind = |path: &str, text: &str| wrap_kind(&parse(path, text).unwrap(), 0);
        assert_eq!(kind("a.R", "x <- 1\n"), Some("r"));
        assert_eq!(kind("a.py", "x = 1\n"), Some("python"));
        assert_eq!(kind("notes.md", "# Hi\n"), Some("markdown"));
        assert_eq!(kind("plain.txt", "words\n"), Some("text"));
        assert_eq!(kind("seq.fasta", ">a\nACGT\n"), Some("fasta"));
        assert_eq!(kind("data.csv", "a,b\n1,2\n"), None);
        // A .txt whose lines share their tab count is a table.
        assert_eq!(kind("tabs.txt", "g\ta\nx\t1\ny\t2\n"), None);
    }
}
