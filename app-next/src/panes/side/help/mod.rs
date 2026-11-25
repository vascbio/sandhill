//! The Console kernel's R and Python documentation.

mod links;

pub(crate) use links::console_help;
use links::{HelpLink, HelpRequest, example_code, help_link, name_at};
use crate::editor::doc_text::{self, signature_lines};

use std::time::Duration;

use nsh_base::{TextViewLinkPressEvent, TextViewLinks, text_view};
use nsh_core::prelude::*;
use sandhill_proto::{
    Call, FileText, HelpPage, HelpSource, HelpTopic, HelpTopics, HelpVignette, PageUrl, RunStarted,
};

use super::{action, field, icon_action, note, tool_row};
use crate::{
    layout::{BottomTab, Panel, TopTab},
    look,
    workbench::Workbench,
};

#[derive(Clone)]
pub struct Help {
    kernel: Signal<Option<(String, String)>>,
    query: Signal<String>,
    package: Signal<String>,
    topics: Signal<Option<HelpTopics>>,
    search_error: Signal<Option<String>>,
    folded: Signal<bool>,
    all: Signal<bool>,
    page: Signal<Option<HelpPage>>,
    page_error: Signal<Option<String>>,
    loading: Signal<bool>,
    trail: Signal<Vec<HelpRequest>>,
    at: Signal<usize>,
    search_revision: Signal<u64>,
    page_revision: Signal<u64>,
    source: Signal<Option<Result<String, String>>>,
    showing_source: Signal<bool>,
    vignette: Signal<Option<(String, String)>>,
}

impl Default for Help {
    fn default() -> Self {
        Self {
            kernel: signal(Default::default()),
            query: signal(Default::default()),
            package: signal(Default::default()),
            topics: signal(Default::default()),
            search_error: signal(Default::default()),
            folded: signal(Default::default()),
            all: signal(Default::default()),
            page: signal(Default::default()),
            page_error: signal(Default::default()),
            loading: signal(Default::default()),
            trail: signal(Default::default()),
            at: signal(Default::default()),
            search_revision: signal(Default::default()),
            page_revision: signal(Default::default()),
            source: signal(Default::default()),
            showing_source: signal(Default::default()),
            vignette: signal(Default::default()),
        }
    }
}

impl Help {
    pub fn follow(&self, kernel: Option<(String, String)>) {
        if self.kernel.get_untracked() != kernel {
            batch(|| {
                self.kernel.set(kernel);
                self.search_revision.update(|v| *v += 1);
                self.page_revision.update(|v| *v += 1);
                self.topics.set(None);
                self.search_error.set(None);
                self.page.set(None);
                self.page_error.set(None);
                self.trail.update(Vec::clear);
                self.at.set(0);
                self.source.set(None);
                self.showing_source.set(false);
                self.vignette.set(None);
                self.loading.set(false);
            });
        }
    }

    pub(crate) fn ask(&self, wb: &Workbench, request: HelpRequest) {
        if !wb.trusted() {
            return;
        }
        wb.layout.top_tab.set(TopTab::Help);
        wb.layout.reveal(Panel::LeftTop);
        if request.search || request.topic.is_empty() {
            self.query.set(request.topic);
            self.package.set(request.package.unwrap_or_default());
            self.search(wb);
        } else {
            self.open(wb, request, true);
        }
    }

    fn edit(&self, wb: &Workbench, value: &str, package: bool) {
        if package {
            self.package.set(value.into());
        } else {
            self.query.set(value.into());
        }
        self.search_revision.update(|n| *n += 1);
        let rev = self.search_revision.get_untracked();
        let wb = wb.clone();
        let help = self.clone();
        wb.clone().task(async move {
            crate::daemon::runtime()
                .spawn(async { tokio::time::sleep(Duration::from_millis(150)).await })
                .await
                .ok();
            if rev == help.search_revision.get_untracked() {
                help.search(&wb);
            }
        });
    }

    fn search(&self, wb: &Workbench) {
        self.search_revision.update(|n| *n += 1);
        self.folded.set(false);
        self.all.set(false);
        self.search_error.set(None);
        let revision = self.search_revision.get_untracked();
        let query = self.query.get_untracked().trim().to_string();
        let package = self.package.get_untracked().trim().to_string();
        if query.is_empty() && package.is_empty() {
            self.topics.set(None);
            return;
        }
        let (Some(daemon), Some((session, _))) = (wb.daemon(), self.kernel.get_untracked()) else {
            return;
        };
        let reply = daemon.call_in_order::<HelpTopics>(Call::HelpTopics {
            session,
            query,
            package: (!package.is_empty()).then_some(package),
            limit: Some(50),
        });
        let help = self.clone();
        wb.task(async move {
            let answer = reply.await;
            if revision != help.search_revision.get_untracked() {
                return;
            }
            match answer {
                Ok(topics) => help.topics.set(Some(topics)),
                Err(err) => {
                    help.topics.set(None);
                    help.search_error
                        .set(Some(format!("Could not search Help: {err:#}")));
                }
            }
        });
    }

    fn typed(&self, wb: &Workbench) {
        let query = self.query.get_untracked().trim().to_string();
        let language = self
            .kernel
            .with_untracked(|v| v.as_ref().map(|(_, language)| language.clone()))
            .unwrap_or_default();
        if let Some(request) = console_help(&query, &language) {
            self.ask(wb, request);
        } else if let Some(topic) = self
            .topics
            .with_untracked(|v| v.as_ref().and_then(|r| r.topics.first().cloned()))
        {
            self.open_topic(wb, &topic);
        } else if !query.is_empty() {
            let package = self.package.get_untracked().trim().to_string();
            self.open(
                wb,
                HelpRequest {
                    topic: query,
                    package: (!package.is_empty()).then_some(package),
                    search: false,
                },
                true,
            );
        } else {
            self.search(wb);
        }
    }

    fn open_topic(&self, wb: &Workbench, topic: &HelpTopic) {
        self.open(
            wb,
            HelpRequest {
                topic: topic.topic.clone(),
                package: (!topic.package.is_empty()).then(|| topic.package.clone()),
                search: false,
            },
            true,
        );
    }

    fn open(&self, wb: &Workbench, request: HelpRequest, push: bool) {
        let (Some(daemon), Some((session, _))) = (wb.daemon(), self.kernel.get_untracked()) else {
            self.page_error
                .set(Some("Choose a kernel in the Console to read Help.".into()));
            return;
        };
        if push {
            let at = self.at.get_untracked();
            self.trail.update(|all| {
                if all.get(at) != Some(&request) {
                    all.truncate(at + 1);
                    all.push(request.clone());
                }
            });
            self.at.set(self.trail.with_untracked(|all| all.len() - 1));
        }
        batch(|| {
            self.folded.set(true);
            self.page.set(None);
            self.page_error.set(None);
            self.source.set(None);
            self.showing_source.set(false);
            self.loading.set(true);
            self.page_revision.update(|n| *n += 1);
        });
        let revision = self.page_revision.get_untracked();
        let read = daemon.call_in_order::<HelpPage>(Call::HelpPage {
            session,
            topic: request.topic,
            package: request.package,
        });
        let help = self.clone();
        wb.task(async move {
            let answer = read.await;
            if revision != help.page_revision.get_untracked() {
                return;
            }
            help.loading.set(false);
            match answer {
                Ok(page) => help.page.set(Some(page)),
                Err(err) => help
                    .page_error
                    .set(Some(format!("Could not open the help page: {err:#}"))),
            }
        });
    }

    fn step(&self, wb: &Workbench, offset: isize) {
        let Some(next) = self.at.get_untracked().checked_add_signed(offset) else {
            return;
        };
        let Some(p) = self.trail.with_untracked(|all| all.get(next).cloned()) else {
            return;
        };
        self.at.set(next);
        self.open(wb, p, false);
    }

    fn toggle_source(&self, wb: &Workbench, page: &HelpPage) {
        self.showing_source.update(|v| *v = !*v);
        if !self.showing_source.get_untracked() || self.source.with_untracked(Option::is_some) {
            return;
        }
        let Some(d) = wb.daemon() else {
            return;
        };
        let source = self.source;
        let revision = self.page_revision;
        let mine = revision.get_untracked();
        let answer = d.call_in_order::<HelpSource>(Call::HelpSource {
            session: page.session.clone(),
            topic: page.topic.clone(),
            package: Some(page.package.clone()),
        });
        wb.task(async move {
            let result = answer.await;
            if revision.get_untracked() == mine {
                source.set(Some(result.map(|s| s.text).map_err(|e| format!("{e:#}"))));
            }
        });
    }

    fn follow_link(&self, wb: &Workbench, href: &str, package: &str) {
        match help_link(href, Some(package)) {
            Some(HelpLink::Web(url)) => {
                drop(open_url(url));
            }
            Some(HelpLink::Topic { topic, package }) => self.open(
                wb,
                HelpRequest {
                    topic,
                    package,
                    search: false,
                },
                true,
            ),
            Some(HelpLink::Index(package)) => self.ask(
                wb,
                HelpRequest {
                    topic: String::new(),
                    package,
                    search: true,
                },
            ),
            Some(HelpLink::Example { topic, package }) => {
                let (Some(d), Some((session, _))) = (wb.daemon(), self.kernel.get_untracked())
                else {
                    return;
                };
                wb.bottom.choose(wb, crate::layout::ConsoleTab::Console);
                let result = d.call_in_order::<RunStarted>(Call::Execute {
                    session,
                    code: example_code(&topic, package.as_deref()),
                    cell: None,
                    quiet: false,
                    by: None,
                });
                let notice = wb.notice;
                wb.task(async move {
                    if let Err(e) = result.await {
                        notice.set(Some(format!("Could not run the example: {e:#}")));
                    }
                });
            }
            None => {}
        }
    }

    fn open_vignette(&self, wb: &Workbench, vignette: &HelpVignette, code: bool) {
        let Some(d) = wb.daemon() else {
            return;
        };
        let state = self.clone();
        if code {
            let Some(path) = vignette.code.clone() else {
                return;
            };
            let read = d.call::<FileText>(Call::ReadFile { path });
            wb.task(async move {
                let result = read.await.map(|f| f.text).map_err(|err| format!("{err:#}"));
                batch(|| {
                    state.page.set(None);
                    state.source.set(Some(result));
                    state.showing_source.set(true);
                    state.folded.set(true);
                });
            });
        } else {
            let read = d.call::<PageUrl>(Call::ServePage {
                path: vignette.file.clone(),
            });
            let title = vignette.title.clone();
            let layout = wb.layout;
            wb.task(async move {
                match read.await {
                    Ok(p) => {
                        let link = format!("http://127.0.0.1:{}{}", p.port, p.path);
                        state.vignette.set(Some((title, link)));
                        layout.bottom_tab.set(BottomTab::Viewer);
                        layout.reveal(Panel::LeftBottom);
                    }
                    Err(e) => state
                        .page_error
                        .set(Some(format!("Could not open the vignette: {e:#}"))),
                }
            });
        }
    }
}

pub(crate) fn vignette_view(wb: &Workbench) -> View {
    let item = wb.side.help.vignette;
    let layout = wb.layout;
    let p = look::palette();
    view().flex_1().min_h(px(0.0)).child(when(
        move || {
            layout.bottom_tab.get() == BottomTab::Viewer
                && !layout.collapsed(Panel::LeftBottom)
                && layout.visible(Panel::LeftBottom)
        },
        move || {
            dynamic(move || match item.get() {
                None => note("Web pages and R vignettes appear here.", p.muted)
                    .mx(px(look::PANE_PAD_X))
                    .my(px(look::PANE_PAD_Y))
                    .into_element(),
                Some((title, url)) => view()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(tool_row().child(note(title, p.text).number_of_lines(1)))
                    .child(
                        web_view(url)
                            .flex_1()
                            .min_h(px(0.0))
                            .test_id("help-vignette"),
                    )
                    .into_element(),
            })
        },
    ))
}

pub fn pane(wb: &Workbench) -> View {
    let p = look::palette();
    let help = wb.side.help.clone();
    let kernel = help.kernel;
    let query = help.query;
    let package = help.package;
    let left = (wb.clone(), help.clone());
    let right = (wb.clone(), help.clone());
    let typing = (wb.clone(), help.clone());
    let find = (wb.clone(), help.clone());
    let enter = (wb.clone(), help.clone());
    let packages = (wb.clone(), help.clone());
    let history = help.trail;
    let at = help.at;
    let body = wb.clone();
    let show_source = help.showing_source;
    let source = help.source;
    let page = help.page;
    let error = help.page_error;
    let loading = help.loading;
    let text_content = scroll().flex_1().min_h(px(0.0)).child(
        view()
            .pt(px(look::strip() + look::control_card() + 3.0 * look::GAP_4))
            .px(px(look::PANE_PAD_X))
            .pb(px(look::PANE_PAD_Y))
            .gap(px(look::GAP_6))
            .child(dynamic(move || {
                let wb = &body;
                if kernel.with(Option::is_none) {
                    return note("Choose a kernel in the Console to read Help.", p.muted)
                        .into_element();
                }
                let mut results = view().gap(px(look::GAP_6)).child(topics(wb));
                if let Some(error) = error.get() {
                    results = results.child(note(error, p.err));
                }
                if loading.get() {
                    return results
                        .child(note("Opening the help page…", p.muted))
                        .into_element();
                }
                if let Some(page) = page.get() {
                    results = results.child(document(wb, &page));
                } else if show_source.get()
                    && let Some(source) = source.get()
                {
                    results = results.child(match source {
                        Ok(code) => markdown(doc_text::r_code_markdown(&code)).into_element(),
                        Err(err) => note(err, p.err).into_element(),
                    });
                }
                results.into_element()
            })),
    );
    view()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .test_id("help-pane")
        .child(text_content)
        .child(when(
            move || kernel.with(Option::is_some),
            move || {
                let (left, right, typing, find, enter, packages) = (
                    left.clone(),
                    right.clone(),
                    typing.clone(),
                    find.clone(),
                    enter.clone(),
                    packages.clone(),
                );
                tool_row()
                    .absolute()
                    .left(px(0.0))
                    .right(px(0.0))
                    .top(px(look::strip()))
                    .bg(look::bar_bg(false))
                    .child(
                        icon_action("previous", "Back")
                            .test_id("help-back")
                            .style_when(move || at.get() == 0, |s| s.opacity(0.35))
                            .on_press(move || left.1.step(&left.0, -1)),
                    )
                    .child(
                        icon_action("next", "Forward")
                            .test_id("help-forward")
                            .style_when(
                                move || at.get() + 1 >= history.with(Vec::len),
                                |s| s.opacity(0.35),
                            )
                            .on_press(move || right.1.step(&right.0, 1)),
                    )
                    .child(
                        field()
                            .flex_1()
                            .min_w(px(30.0))
                            .placeholder("Function or topic")
                            .test_id("help-search")
                            .value(move || query.get())
                            .on_change(move |s: &str| typing.1.edit(&typing.0, s, false))
                            .on_submit(move |_: &str| enter.1.typed(&enter.0)),
                    )
                    .child(
                        field()
                            .flex_1()
                            .min_w(px(30.0))
                            .placeholder("All packages")
                            .test_id("help-package")
                            .value(move || package.get())
                            .on_change(move |s: &str| packages.1.edit(&packages.0, s, true))
                            .on_submit(move |_: &str| find.1.search(&find.0)),
                    )
            },
        ))
}

fn topics(wb: &Workbench) -> View {
    let p = look::palette();
    let help = &wb.side.help;
    let mut list = view().gap(px(look::GAP_2));
    if let Some(error) = help.search_error.get() {
        list = list.child(note(error, p.err));
    }
    let Some(results) = help.topics.get() else {
        return list;
    };
    let count = results.topics.len() + results.vignettes.len();
    if count == 0 {
        return list.child(note("No matching topics.", p.muted));
    }
    if help.folded.get() {
        let folded = help.folded;
        return list
            .child(action(format!("Show {count} results")).on_press(move || folded.set(false)));
    }
    let limit = if help.all.get() { usize::MAX } else { 6 };
    for topic in results.topics.iter().take(limit).cloned() {
        let wb = wb.clone();
        let label = format!("{} · {}", topic.topic, topic.package);
        let title = topic.title.clone();
        list = list.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .child(
                    action(label)
                        .test_id(&format!("help-topic-{}", topic.topic))
                        .on_press(move || wb.side.help.open_topic(&wb, &topic)),
                )
                .child(note(title, p.muted).number_of_lines(1)),
        );
    }
    for vignette in results.vignettes.into_iter().take(limit) {
        let wb = wb.clone();
        let (doc, code) = (vignette.clone(), vignette.clone());
        let source = wb.clone();
        let row = tool_row().child(
            action(vignette.title).on_press(move || wb.side.help.open_vignette(&wb, &doc, false)),
        );
        list = list.child(if code.code.is_some() {
            row.child(
                action("Source")
                    .on_press(move || source.side.help.open_vignette(&source, &code, true)),
            )
        } else {
            row
        });
    }
    if count > limit {
        let all = help.all;
        list = list.child(action("Show more").on_press(move || all.set(true)));
    }
    if results.more > 0 {
        list = list.child(note(
            format!(
                "{} more matches. Narrow the search to see them.",
                results.more
            ),
            p.muted,
        ));
    }
    list
}

fn document(wb: &Workbench, page: &HelpPage) -> View {
    let p = look::palette();
    let toggle = wb.clone();
    let selected = page.clone();
    let source = wb.side.help.showing_source.get();
    let mut contents = view()
        .gap(px(look::GAP_6))
        .test_id("help-document")
        .child(note(format!("{} {}", page.package, page.version), p.muted))
        .child(
            text(if page.title.is_empty() {
                page.topic.clone()
            } else {
                page.title.clone()
            })
            .text_color(p.text)
            .text_size(px(look::chrome()))
            .font_weight(FontWeight::SEMIBOLD),
        )
        .child(
            action(if source { "Documentation" } else { "Source" })
                .test_id("help-source")
                .on_press(move || toggle.side.help.toggle_source(&toggle, &selected)),
        );
    if source {
        return contents.child(match wb.side.help.source.get() {
            Some(Ok(source)) if page.html.is_some() => {
                markdown(doc_text::r_code_markdown(&source)).into_element()
            }
            Some(Ok(source)) => markdown(doc_text::python_code_markdown(&source)).into_element(),
            Some(Err(error)) => note(error, p.err).into_element(),
            None => note("Reading source…", p.muted).into_element(),
        });
    }
    if let Some(html) = &page.html {
        for part in doc_text::split_pre(html) {
            let wb = wb.clone();
            let package = page.package.clone();
            contents = contents.child(match part {
                doc_text::HelpPart::Html(html) => text_view()
                    .html(Some(SharedString::from(html)))
                    .text_size(px(look::chrome()))
                    .text_color(p.text)
                    .links(TextViewLinks::Report)
                    .on_link_press(move |e: &TextViewLinkPressEvent| {
                        wb.side.help.follow_link(&wb, &e.url, &package)
                    })
                    .into_element(),
                doc_text::HelpPart::Code(code) => {
                    markdown(doc_text::r_code_markdown(&code)).into_element()
                }
            });
        }
    } else {
        if let Some(signature) = &page.signature {
            contents = contents.child(markdown(doc_text::python_code_markdown(&signature_lines(
                &page.topic,
                signature,
                64,
            ))));
        }
        if let Some(doc) = &page.text {
            contents = contents.child(markdown(doc_text::docstring_markdown(doc)));
        }
        for member in &page.members {
            let wb = wb.clone();
            let request = HelpRequest {
                topic: format!("{}.{}", page.topic, member.name),
                package: None,
                search: false,
            };
            contents = contents.child(
                action(member.name.clone())
                    .on_press(move || wb.side.help.ask(&wb, request.clone())),
            );
        }
    }
    for topic in &page.alternatives {
        let wb = wb.clone();
        let topic = topic.clone();
        let label = format!("{} in {}", topic.topic, topic.package);
        contents =
            contents.child(action(label).on_press(move || wb.side.help.open_topic(&wb, &topic)));
    }
    contents
}

fn markdown(text: String) -> nsh_base::TextViewElement {
    text_view()
        .markdown(Some(SharedString::from(text)))
        .font_family(look::UI_FONT)
        .text_size(px(look::chrome()))
        .text_color(look::palette().text)
        .links(TextViewLinks::Open)
}

pub(crate) fn at_caret(
    wb: &Workbench,
    editor: &nsh_base::EditorApi,
    language: &str,
    document: bool,
) {
    if !(language.eq_ignore_ascii_case("r") || language.to_ascii_lowercase().starts_with("python"))
    {
        return;
    }
    let Some(selection) = editor.selections().last().copied() else {
        return;
    };
    let source = editor.value();
    let Some(line) = source.lines().nth(selection.head.line as usize) else {
        return;
    };
    let mut units = 0;
    let column = line
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= selection.head.column as usize
        })
        .count();
    let Some(request) = name_at(line, column, language) else {
        return;
    };
    if document && let crate::workbench::Session::Ready(id) = wb.session.get_untracked() {
        wb.bottom.console.follow_document(wb, id.clone());
        wb.side.help.follow(Some((id, language.into())));
    } else if wb
        .bottom
        .console
        .kernel()
        .is_none_or(|(_, lang)| !lang.eq_ignore_ascii_case(language))
    {
        wb.notice.set(Some(format!(
            "Choose a {language} kernel in the Console to read Help."
        )));
        return;
    }
    wb.side.help.ask(wb, request);
}

pub(crate) fn bind_editor(
    wb: &Workbench,
    editor: ComponentRef<nsh_base::Editor>,
    focused: Signal<bool>,
    language: String,
) {
    let wb = wb.clone();
    effect(move || {
        if !focused.get() || wb.side.data.shown() {
            return;
        }
        let wb = wb.clone();
        let language = language.clone();
        on_key_with(
            "f1",
            KeyOptions {
                when: nsh_core::keymap::When::Always,
                ..Default::default()
            },
            move |_| {
                if let Some(api) = editor.api::<nsh_base::EditorApi>() {
                    at_caret(&wb, &api, &language, true);
                }
            },
        );
    });
}
