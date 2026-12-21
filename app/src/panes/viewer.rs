//! The Viewer pane (today's `app/src/panes/viewer.rs` and `render_viewer`
//! in `app/src/view/side.rs`): the web pages the Console's runs (and
//! scripts') showed, oldest first, then its own pages: Quarto previews
//! (`quarto preview` on the daemon's machine, rendered again each time the
//! document is saved), HTML files opened from the file tree, and text shown
//! as written (a vignette's code). A notebook's pages stay under its cells.
//!
//! Its row: back and next, "2 of 3", the page's title, Reload, Open in
//! browser, and Close (Stop for a preview) for its own pages.
//!
//! For other panes: [`preview_document`] (the editor's Quarto Preview),
//! [`open_html`] (HTML files, a package's vignette) and [`show_text`]
//! (a vignette's R code).

use nsh_core::prelude::*;
use sandhill_proto::{Call, PageUrl, PreviewInfo};
use serde_json::Value;

use crate::look::{self, palette};
use crate::notebook::{self, Page, Shown};
use crate::workbench::{Picture, Workbench};

/// A page the Viewer was asked to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Extra {
    pub key: String,
    pub title: String,
    pub state: ExtraState,
    /// The terminal a preview runs in; closing it ends the preview.
    pub terminal: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExtraState {
    Rendering,
    Failed(String),
    Ready(Page),
}

/// One of the Viewer's pages, as it shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub page: Option<Page>,
    pub title: String,
    /// Said instead of a page: rendering, or why it failed.
    pub note: Option<String>,
    /// The Viewer's own pages can be closed (a preview is stopped).
    pub extra: Option<String>,
    pub stoppable: bool,
}

/// The Viewer's state, kept in the project's workbench.
#[derive(Clone)]
pub struct Viewer {
    pub extras: Signal<Vec<Extra>>,
    /// The page shown; `None` is the newest.
    pub index: Signal<Option<usize>>,
    /// Bumped by Reload: the page is made again.
    pub reloads: Signal<u64>,
}

impl Viewer {
    pub fn new() -> Self {
        Self {
            extras: signal(Vec::new()),
            index: signal(None),
            reloads: signal(0),
        }
    }

    /// A new project: none of the old one's pages.
    pub fn reset(&self) {
        batch(|| {
            self.extras.set(Vec::new());
            self.index.set(None);
        });
    }
}

impl Default for Viewer {
    fn default() -> Self {
        Self::new()
    }
}

pub fn is_html(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".html") || lower.ends_with(".htm")
}

/// A script's file (`.R`, `.py`), whose runs are the Console's.
pub fn is_script(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    lower.ends_with(".r") || lower.ends_with(".py")
}

fn file_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

/// Brings the Viewer forward on its newest page.
fn show_newest(wb: &Workbench) {
    batch(|| {
        wb.viewer.index.set(None);
        wb.layout.pick(crate::layout::RightTab::Viewer);
    });
}

/// Puts a page at the end of the Viewer's own and shows it.
fn add_extra(wb: &Workbench, extra: Extra) {
    wb.viewer.extras.update(|e| {
        e.retain(|x| x.key != extra.key);
        e.push(extra);
    });
    show_newest(wb);
}

/// A run of the Console in front showed a web page: the Viewer comes
/// forward on it.
pub fn page_shown(wb: &Workbench, session: &str) {
    if wb.bottom.console.shown_session().as_deref() == Some(session) {
        show_newest(wb);
    }
}

/// Previews a Quarto document in the Viewer. Asking again starts a preview
/// that stopped.
pub fn preview_document(wb: &Workbench, path: String) {
    let Some(daemon) = wb.daemon() else {
        return;
    };
    if !wb.trusted() {
        wb.notice
            .notice(crate::window::restricted_text("render documents"));
        wb.asking_trust.set(true);
        return;
    }
    let key = format!("preview:{path}");
    let name = file_name(&path);
    add_extra(
        wb,
        Extra {
            key: key.clone(),
            title: format!("Quarto Preview · {name}"),
            state: ExtraState::Rendering,
            terminal: None,
        },
    );
    let preview = daemon.call::<PreviewInfo>(Call::PreviewDocument {
        path,
        project: wb.project_path(),
    });
    let extras = wb.viewer.extras;
    wb.task(async move {
        let preview = preview.await;
        extras.update(|e| {
            let Some(extra) = e.iter_mut().find(|e| e.key == key) else {
                return;
            };
            match preview {
                Ok(info) => {
                    extra.state = ExtraState::Ready(Page::Url(info.url));
                    extra.terminal = Some(info.terminal.id);
                }
                Err(err) => {
                    extra.state = ExtraState::Failed(format!("Could not preview {name}.\n{err:#}"))
                }
            }
        });
    });
}

/// Shows an HTML file of the project in the Viewer.
pub fn open_html(wb: &Workbench, path: String, title: String) {
    add_extra(
        wb,
        Extra {
            key: format!("file:{path}"),
            title,
            state: ExtraState::Ready(Page::File(path)),
            terminal: None,
        },
    );
}

/// Shows `page` (a web page or HTML widget a Quarto chunk made) in the
/// Viewer, as `title`; `key` names it, so asking again shows it again.
pub fn show_page(wb: &Workbench, key: String, title: String, page: Page) {
    add_extra(
        wb,
        Extra {
            key,
            title,
            state: ExtraState::Ready(page),
            terminal: None,
        },
    );
}

/// Shows text (a vignette's R code) in the Viewer, as written.
pub fn show_text(wb: &Workbench, key: String, title: String, text: &str) {
    let escaped = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let font_size = look::code();
    // General's code font first, as the editor and the Console have it.
    let picked = look::picked_code_font()
        .map(|name| format!("'{}',", name.replace(['\'', '\\', '<', '>'], "")))
        .unwrap_or_default();
    let html = format!(
        "<!doctype html><meta charset=\"utf-8\"><style>body{{margin:0;padding:12px 16px;\
         font:{font_size}px/1.5 {picked}ui-monospace,SFMono-Regular,Menlo,monospace;white-space:pre-wrap}}\
         @media (prefers-color-scheme: dark){{body{{background:#1f1f24;color:#dddddf}}}}</style>{escaped}"
    );
    add_extra(
        wb,
        Extra {
            key,
            title,
            state: ExtraState::Ready(Page::Html(html)),
            terminal: None,
        },
    );
}

/// Closes one of the Viewer's own pages, ending its preview.
pub fn close_extra(wb: &Workbench, key: &str) {
    let mut closed = None;
    wb.viewer.extras.update(|e| {
        if let Some(ix) = e.iter().position(|e| e.key == key) {
            closed = Some(e.remove(ix));
        }
    });
    if let (Some(terminal), Some(daemon)) = (closed.and_then(|c| c.terminal), wb.daemon()) {
        daemon.fire(Call::CloseTerminal { terminal });
    }
    wb.viewer.index.set(None);
}

/// The Viewer's pages (tracked): those the Console's runs (and scripts')
/// showed, oldest first, then its own.
pub fn pages(wb: &Workbench) -> Vec<Item> {
    let mut items: Vec<Item> = wb
        .bottom
        .console
        .viewer_outputs()
        .iter()
        .filter_map(|output| match notebook::show(output) {
            Shown::Page(page) => Some(Item {
                page: Some(page),
                title: notebook::page_title(output),
                note: None,
                extra: None,
                stoppable: false,
            }),
            _ => None,
        })
        .collect();
    items.extend(wb.viewer.extras.get().into_iter().map(|e| {
        let (page, note) = match e.state {
            ExtraState::Rendering => (
                None,
                Some(format!(
                    "Rendering {} with Quarto…",
                    e.title.trim_start_matches("Quarto Preview · ")
                )),
            ),
            ExtraState::Failed(err) => (None, Some(err)),
            ExtraState::Ready(page) => (Some(page), None),
        };
        Item {
            page,
            title: e.title.clone(),
            note,
            extra: Some(e.key.clone()),
            stoppable: e.terminal.is_some(),
        }
    }));
    items
}

/// The Viewer's page now (tracked), with its place and how many there are.
pub fn current(wb: &Workbench) -> Option<(Item, usize, usize)> {
    let pages = pages(wb);
    let count = pages.len();
    let ix = wb
        .viewer
        .index
        .get()
        .unwrap_or(count.checked_sub(1)?)
        .min(count - 1);
    let item = pages.into_iter().nth(ix)?;
    Some((item, ix, count))
}

/// Loads the Viewer's page again. A Quarto preview that stopped or failed
/// is started again.
pub fn reload(wb: &Workbench) {
    let Some((item, ..)) = untracked(|| current(wb)) else {
        return;
    };
    if let Some(path) = item
        .extra
        .as_deref()
        .and_then(|k| k.strip_prefix("preview:"))
        && item.page.is_none()
    {
        preview_document(wb, path.to_string());
        return;
    }
    wb.viewer.reloads.update(|n| *n += 1);
}

/// Where a page can be opened in a browser on this Mac: its address, or
/// one the daemon serves its HTML at (`app/src/editor/pages.rs` `address`).
async fn address(wb: &Workbench, page: Page) -> anyhow::Result<String> {
    let daemon = wb
        .daemon()
        .ok_or_else(|| anyhow::anyhow!("not connected"))?;
    let near = wb
        .notebook
        .with_untracked(|n| n.as_ref().map(|n| n.path.clone()));
    let served = |url: PageUrl| format!("http://127.0.0.1:{}{}", url.port, url.path);
    let url = match page {
        Page::Url(url) => return Ok(url),
        Page::File(path) => return Ok(served(daemon.serve_file(path).await?)),
        Page::Html(html) => {
            daemon
                .call(Call::ServeHtml {
                    html: Some(html),
                    blob: None,
                })
                .await?
        }
        Page::Blob(hash) => {
            daemon
                .call(Call::ServeHtml {
                    html: None,
                    blob: Some(hash),
                })
                .await?
        }
        Page::PlotlyBlob(hash) => {
            let blob: sandhill_proto::Blob = daemon.call(Call::GetBlob { hash, near }).await?;
            let figure: Value = serde_json::from_str(&blob.data)?;
            daemon
                .call(Call::ServeHtml {
                    html: Some(notebook::plotly_page(&figure)),
                    blob: None,
                })
                .await?
        }
    };
    Ok(served(daemon.reach_page(url).await?))
}

/// Opens the Viewer's page in the Mac's web browser.
pub fn open_in_browser(wb: &Workbench) {
    let Some((
        Item {
            page: Some(page), ..
        },
        ..,
    )) = untracked(|| current(wb))
    else {
        return;
    };
    let wb2 = wb.clone();
    wb.task(async move {
        match address(&wb2, page).await {
            Ok(url) => {
                if !open_url(url).await {
                    wb2.notice.problem("Could not open the page in a browser");
                }
            }
            Err(err) => wb2
                .notice
                .problem(format!("Could not open the page: {err:#}")),
        }
    });
}

/// The Viewer has no buttons in its strip: its row is under it.
pub fn tools(_wb: &Workbench) -> View {
    view().flex_1()
}

/// The pane's body, under its strip: the row, then the page (a web view,
/// made only while the Viewer shows, as a native view hidden by style
/// alone could stay painted over another tab).
pub fn pane(wb: &Workbench) -> AnyElement {
    let p = palette();
    let l = wb.layout;
    let row_wb = wb.clone();
    let body_wb = wb.clone();
    let shown = move || l.showing(crate::layout::RightTab::Viewer);
    let empty_wb = wb.clone();
    let empty = computed(move || pages(&empty_wb).is_empty());
    // The page shown, made again only when it changes (not on every new
    // output of the Console).
    let item_wb = wb.clone();
    let item = computed(move || current(&item_wb).map(|(item, ..)| item));
    dynamic(move || {
        if empty.get() {
            return view()
                .flex_1()
                .px(px(look::PANE_PAD_X))
                .py(px(look::PANE_PAD_Y))
                .child(
                    text(
                        "Web pages shown from the Console (plotly, DT, leaflet, Shiny…), Quarto previews and HTML files appear here.",
                    )
                    .text_size(move || px(look::small()))
                    .text_color(p.muted),
                )
                .into_element();
        }
        let body_wb = body_wb.clone();
        view()
            .flex_1()
            .min_h(px(0.0))
            .child(row(&row_wb))
            .child(view().flex_1().min_h(px(0.0)).child(when(shown, move || {
                let wb = body_wb.clone();
                dynamic(move || body(&wb, item.get()))
            })))
            .into_element()
    })
}

/// Back and next, "1 of 3", the title, Reload, Open in browser, and Close
/// (Stop for a preview).
fn row(wb: &Workbench) -> View {
    let p = palette();
    let wb = wb.clone();
    view()
        .flex_row()
        .items_center()
        .flex_none()
        .h(move || px(look::row()))
        .px(px(look::PANE_PAD_X))
        .gap(px(look::GAP_4))
        .border_b(px(0.5))
        .border_b_color(p.line)
        .child(dynamic(move || {
            let Some((item, ix, count)) = current(&wb) else {
                return view().flex_1();
            };
            let index = wb.viewer.index;
            let dim = |off: bool| if off { 0.35 } else { 1.0 };
            let mut tools = view()
                .flex_1()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .child(
                    look::icon_button("previous", false, || false)
                        .opacity(dim(ix == 0))
                        .test_id("viewer-back")
                        .tooltip(look::tip("Previous page"))
                        .on_press(move || index.set(Some(ix.saturating_sub(1)))),
                )
                .child(
                    look::icon_button("next", false, || false)
                        .opacity(dim(ix + 1 >= count))
                        .test_id("viewer-next")
                        .tooltip(look::tip("Next page"))
                        .on_press(move || {
                            if ix + 1 < count {
                                index.set(Some(ix + 1));
                            }
                        }),
                )
                .child(
                    text(format!("{} of {count}", ix + 1))
                        .text_size(move || px(look::small()))
                        .text_color(p.muted),
                )
                .child(
                    text(item.title.clone())
                        .flex_1()
                        .min_w(px(0.0))
                        .pl(px(look::GAP_4))
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                        .test_id("viewer-title"),
                );
            let reload_wb = wb.clone();
            tools = tools.child(
                look::icon_button("refresh", false, || false)
                    .test_id("viewer-reload")
                    .tooltip(look::tip("Reload the page"))
                    .on_press(move || reload(&reload_wb)),
            );
            let browser_wb = wb.clone();
            tools = tools.child(
                look::icon_button("globe", false, || false)
                    .opacity(dim(item.page.is_none()))
                    .test_id("viewer-browser")
                    .tooltip(look::tip("Open in browser"))
                    // The pointing hand: it opens a web page (Juanjose, 2026-12-08, Q962).
                    .cursor_pointer()
                    .on_press(move || open_in_browser(&browser_wb)),
            );
            if let Some(key) = item.extra.clone() {
                let close_wb = wb.clone();
                let (label, symbol) = if item.stoppable {
                    ("Stop", "stop")
                } else {
                    ("Close", "close")
                };
                tools = tools.child(
                    crate::welcome::widgets::button(
                        label,
                        Some(symbol),
                        crate::welcome::widgets::Kind::Plain,
                        crate::welcome::widgets::Size::Row,
                    )
                    .test_id("viewer-close")
                    .on_press(move || close_extra(&close_wb, &key)),
                );
            }
            tools
        }))
}

/// The page itself, or what is said in its place.
fn body(wb: &Workbench, item: Option<Item>) -> AnyElement {
    let p = palette();
    let say = move |note: String| {
        view()
            .px(px(look::PANE_PAD_X))
            .py(px(look::PANE_PAD_Y))
            .child(
                text(note)
                    .text_size(move || px(look::small()))
                    .text_color(p.muted),
            )
            .into_element()
    };
    let Some(item) = item else {
        return view().into_element();
    };
    let page = match (item.page, item.note) {
        (_, Some(note)) => return say(note),
        (Some(page), None) => page,
        (None, None) => return view().into_element(),
    };
    // Pages kept elsewhere (a blob, a served file) are fetched first.
    fetch(wb, &page);
    let pages = wb.pages;
    let reloads = wb.viewer.reloads;
    let by_address = matches!(page, Page::File(_) | Page::Url(_));
    let source = move || -> Option<Result<String, String>> {
        match &page {
            Page::Html(h) => Some(Ok(h.clone())),
            Page::Url(u) => Some(Ok(u.clone())),
            other => match pages.with(|p| p.get(&crate::workbench::page_key(other)).cloned()) {
                Some(Picture::Ready(v, _)) => Some(Ok(v)),
                Some(Picture::Failed(e)) => Some(Err(e)),
                _ => None,
            },
        }
    };
    dynamic(move || {
        let _ = reloads.get();
        match source() {
            None => say("Loading the page…".into()),
            Some(Err(e)) => say(format!("The page could not be shown: {e}")),
            Some(Ok(v)) if by_address => web_view(move || v.clone())
                .size_full()
                .bg(look::web_page_backing())
                .test_id("viewer-page")
                .on_error(|e: &str| tracing::warn!("the Viewer's page: {e}"))
                .into_element(),
            Some(Ok(v)) => web_view_html(move || v.clone(), None)
                .size_full()
                .bg(look::web_page_backing())
                .test_id("viewer-page")
                .on_error(|e: &str| tracing::warn!("the Viewer's page: {e}"))
                .into_element(),
        }
    })
}

/// Fetches a page kept elsewhere into the workbench's pages, as the
/// cells' pages are (`Workbench::fetch_pictures`): a blob's HTML, a plotly
/// figure's page, or the address the daemon serves a file at.
fn fetch(wb: &Workbench, page: &Page) {
    if matches!(page, Page::Html(_) | Page::Url(_)) {
        return;
    }
    let key = crate::workbench::page_key(page);
    if wb.pages.with_untracked(|p| p.contains_key(&key)) {
        return;
    }
    let Some(daemon) = wb.daemon() else {
        return;
    };
    let near = wb
        .notebook
        .with_untracked(|n| n.as_ref().map(|n| n.path.clone()));
    let pages = wb.pages;
    let page = page.clone();
    let wb2 = wb.clone();
    wb.task(async move {
        // Marked first, off the drawing, so it is fetched once.
        if pages.with_untracked(|p| p.contains_key(&key)) {
            return;
        }
        pages.update(|p| {
            p.insert(key.clone(), Picture::Loading);
        });
        let served_file = matches!(page, Page::File(_));
        let got: anyhow::Result<String> = match page {
            Page::Blob(hash) => daemon
                .call::<sandhill_proto::Blob>(Call::GetBlob { hash, near })
                .await
                .map(|b| b.data),
            Page::PlotlyBlob(hash) => daemon
                .call::<sandhill_proto::Blob>(Call::GetBlob { hash, near })
                .await
                .and_then(|b| {
                    let figure: Value = serde_json::from_str(&b.data)?;
                    Ok(notebook::plotly_page(&figure))
                }),
            Page::File(path) => daemon
                .serve_file(path)
                .await
                .map(|u| format!("http://127.0.0.1:{}{}", u.port, u.path)),
            Page::Html(_) | Page::Url(_) => return,
        };
        if served_file && !wb2.is_current_daemon(&daemon) {
            return;
        }
        let shown = match got {
            Ok(v) => Picture::Ready(v, None),
            Err(err) => Picture::Failed(format!("{err:#}")),
        };
        pages.update(|p| {
            p.insert(key, shown);
        });
    });
}

/// The check aid's commands for the Viewer (`src/checks.rs`):
///
/// - `viewer-html REL`: show an HTML file of the project, as the tree does;
/// - `viewer-text TITLE`: show some text as written;
/// - `viewer-preview REL`: Quarto Preview of a document;
/// - `viewer-back`, `viewer-next`, `viewer-reload`, `viewer-close`;
/// - `viewer-pages`: log the pages, the one shown starred.
pub(crate) fn checks(
    wb: &Workbench,
    command: &str,
    arg: &str,
) -> Option<Result<Option<String>, String>> {
    let join = |rel: &str| {
        wb.project_path()
            .map(|p| format!("{}/{rel}", p.trim_end_matches('/')))
            .ok_or_else(|| "no project".to_string())
    };
    let run = || -> Result<Option<String>, String> {
        match command {
            "viewer-html" => open_html(wb, join(arg)?, arg.to_string()),
            "viewer-text" => show_text(
                wb,
                format!("text:{arg}"),
                arg.to_string(),
                "library(DESeq2)\ndds <- DESeqDataSetFromMatrix(counts, coldata, ~ condition)\n",
            ),
            "viewer-preview" => preview_document(wb, join(arg)?),
            "viewer-back" | "viewer-next" => {
                let (_, ix, count) = untracked(|| current(wb)).ok_or("no pages")?;
                let to = if command == "viewer-back" {
                    ix.saturating_sub(1)
                } else {
                    (ix + 1).min(count - 1)
                };
                wb.viewer.index.set(Some(to));
            }
            "viewer-reload" => reload(wb),
            "viewer-close" => {
                let (item, ..) = untracked(|| current(wb)).ok_or("no pages")?;
                close_extra(wb, &item.extra.ok_or("not one of the Viewer's own pages")?);
            }
            "viewer-pages" => {
                let shown = untracked(|| current(wb)).map(|(_, ix, _)| ix);
                let list = untracked(|| pages(wb))
                    .iter()
                    .enumerate()
                    .map(|(n, i)| {
                        format!(
                            "{}{}{}",
                            if Some(n) == shown { "*" } else { "" },
                            i.title,
                            i.note
                                .as_ref()
                                .map(|n| format!(" ({})", n.lines().next().unwrap_or("")))
                                .unwrap_or_default()
                        )
                    })
                    .collect::<Vec<_>>();
                return Ok(Some(format!("viewer-pages: {}", list.join(" | "))));
            }
            _ => return Err(format!("unknown command {command:?}")),
        }
        Ok(None)
    };
    command.starts_with("viewer-").then(run)
}

#[cfg(test)]
mod tests {
    use super::{is_html, is_script};

    #[test]
    fn knows_its_kinds_of_files() {
        assert!(is_html("a/report.HTML"));
        assert!(is_html("x.htm"));
        assert!(!is_html("x.qmd"));
        assert!(is_script("a.R"));
        assert!(is_script("b.py"));
        assert!(!is_script("c.ipynb"));
    }
}
