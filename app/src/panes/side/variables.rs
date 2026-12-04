pub(crate) mod import_code;

use std::collections::{BTreeSet, HashMap};

use nsh_core::prelude::*;
use sandhill_proto::{Call, Variable, Variables};

use super::{field, icon_action, note, tool_row};
use crate::icons::icon;
use crate::{layout::LeftTab, look, workbench::Workbench};

type Path = Vec<String>;

#[derive(Clone)]
pub struct VariablesPane {
    session: Signal<Option<String>>,
    filter: Signal<String>,
    rows: Signal<HashMap<Path, Variables>>,
    expanded: Signal<BTreeSet<Path>>,
    request: Signal<u64>,
    loading: Signal<bool>,
    error: Signal<Option<String>>,
}

impl VariablesPane {
    /// The names listed at the top level now (completion puts them first,
    /// Juanjose 2026-11-16).
    pub fn names(&self) -> Vec<String> {
        self.rows.with_untracked(|rows| {
            rows.get(&Vec::new())
                .map(|root| root.variables.iter().map(|v| v.name.clone()).collect())
                .unwrap_or_default()
        })
    }
}

impl Default for VariablesPane {
    fn default() -> Self {
        Self {
            session: signal(Default::default()),
            filter: signal(Default::default()),
            rows: signal(Default::default()),
            expanded: signal(Default::default()),
            request: signal(Default::default()),
            loading: signal(Default::default()),
            error: signal(Default::default()),
        }
    }
}

impl VariablesPane {
    pub fn follow(&self, session: Option<&String>) {
        if self.session.get_untracked().as_ref() != session {
            batch(|| {
                self.session.set(session.cloned());
                self.rows.update(HashMap::clear);
                self.expanded.update(BTreeSet::clear);
                self.error.set(None);
                self.loading.set(false);
                self.request.update(|n| *n += 1);
            });
        }
    }

    pub fn finished(&self, wb: &Workbench, session: &str) {
        if self
            .session
            .with_untracked(|s| s.as_deref() == Some(session))
            && wb.layout.left_tab.get_untracked() == LeftTab::Variables
        {
            self.refresh(wb);
        }
    }

    pub fn refresh(&self, wb: &Workbench) {
        self.request.update(|n| *n += 1);
        self.load(wb, Vec::new());
        for path in self.expanded.get_untracked() {
            self.load(wb, path);
        }
    }

    fn load(&self, wb: &Workbench, path: Path) {
        let (Some(daemon), Some(session)) = (wb.daemon(), self.session.get_untracked()) else {
            return;
        };
        if path.is_empty() {
            self.loading.set(true);
            self.error.set(None);
        }
        let request = self.request.get_untracked();
        let reply = daemon.call::<Variables>(Call::ListVariables {
            session,
            path: path.clone(),
        });
        let state = self.clone();
        let notice = wb.notice;
        wb.task(async move {
            let result = reply.await;
            if request != state.request.get_untracked() {
                return;
            }
            if path.is_empty() {
                state.loading.set(false);
            }
            match result {
                Ok(rows) => state.rows.update(|all| {
                    all.insert(path, rows);
                }),
                Err(error) if format!("{error:#}").contains("busy") => {}
                Err(error) if path.is_empty() => state.error.set(Some(format!("{error:#}"))),
                Err(error) => {
                    state.expanded.update(|all| {
                        all.remove(&path);
                    });
                    notice.problem(format!("Could not list its parts: {error:#}"));
                }
            }
        });
    }
}

pub fn pane(wb: &Workbench) -> View {
    let p = look::palette();
    let vars = wb.side.variables.clone();
    let session = vars.session;
    let filter = vars.filter;
    let tools = wb.clone();
    let body = wb.clone();
    // The list starts below the filter row rather than under it, so nothing
    // scrolls under the row (pane bars are solid; Juanjose after stage 3,
    // question 380).
    let contents = scroll()
        .flex_1()
        .min_h(px(0.0))
        .style_when(
            move || session.with(Option::is_some),
            |style| style.mt(px(look::control_card() + 2.0 * look::GAP_4)),
        )
        .child(
            view()
                .pt(px(bar_over() + look::GAP_4))
                .child(dynamic(move || {
                    let vars = &body.side.variables;
                    let mut list = view().pb(px(look::PANE_PAD_Y));
                    let Some(id) = session.get() else {
                        // The empty state, centred over the pane (below).
                        return list;
                    };
                    let filter = filter.get().trim().to_lowercase();
                    let rows = vars.rows.get();
                    let expanded = vars.expanded.get();
                    if let Some(error) = vars.error.get() {
                        list = list.child(note(error, p.err).mx(px(look::PANE_PAD_X)));
                    }
                    let Some(root) = rows.get(&Vec::new()) else {
                        return if vars.loading.get() {
                            list.child(status("Reading variables…"))
                        } else {
                            list
                        };
                    };
                    let displayed = flatten(root, &rows, &expanded, &filter);
                    if displayed.is_empty() {
                        return list.child(status(if filter.is_empty() {
                            "No variables yet.".into()
                        } else {
                            format!("No variables match “{filter}”.")
                        }));
                    }
                    for (path, variable) in displayed {
                        list = list.child(row(&body, &id, path, variable, &expanded));
                    }
                    if root.more > 0 {
                        list = list.child(status(format!("{} more variables", root.more)));
                    }
                    list
                })),
        );
    view()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .test_id("variables-pane")
        .child(contents)
        // No kernel: what is missing and the next step, centred below the
        // strip (Juanjose, 2026-11-26; idea D).
        .child(when(move || session.with(Option::is_none), {
            let wb = wb.clone();
            move || {
                view()
                    .absolute()
                    .top(move || px(bar_over()))
                    .left(px(0.0))
                    .right(px(0.0))
                    .bottom(px(0.0))
                    .test_id("variables-empty")
                    .child(look::empty_state(
                        "No kernel running",
                        "Variables appear here once R or Python starts.",
                        crate::panes::bottom::console::kernel_offer(&wb),
                    ))
            }
        }))
        .child(when(
            move || session.with(Option::is_some),
            move || {
                let wb = tools.clone();
                let importer = wb.clone();
                tool_row()
                    .absolute()
                    .top(move || px(bar_over()))
                    .left(px(0.0))
                    .right(px(0.0))
                    .bg(look::bar_bg(false))
                    .child(
                        field()
                            .flex_1()
                            .min_w(px(0.0))
                            .test_id("variables-search")
                            .placeholder("Filter variables")
                            .value(move || filter.get())
                            .on_change(move |s: &str| filter.set(s.to_string())),
                    )
                    .child(
                        icon_action("data.import", "Import a dataset")
                            .test_id("variables-import")
                            .on_press(move || import_menu(&importer)),
                    )
                    .child(
                        icon_action("refresh", "Refresh variables")
                            .test_id("variables-refresh")
                            .on_press(move || wb.side.variables.refresh(&wb)),
                    )
            },
        ))
}

/// Import's menu: the session's ways to read a dataset, each then asking
/// for the file and showing the import card (`panes::import`), which the
/// CSV question's Import… shows too.
fn import_menu(wb: &Workbench) {
    use crate::panes::side::variables::import_code::imports_for;
    use nsh_core::element::desktop::{MenuItem, popup_menu};
    let Some(session) = wb
        .bottom
        .console
        .kernel()
        .and_then(|(id, _)| wb.bottom.console.session_info(&id))
    else {
        return;
    };
    let language = session.language.to_ascii_lowercase();
    let mut items = Vec::new();
    for (i, kind) in imports_for(&language).iter().enumerate() {
        if kind.group {
            items.push(MenuItem::separator());
        }
        let (wb, session) = (wb.clone(), session.clone());
        items.push(
            MenuItem::new(format!("{} · {}", kind.label, kind.function))
                .on_select(move || crate::panes::import::choose_file(&wb, session.clone(), i)),
        );
    }
    drop(popup_menu(items));
}

fn status(s: impl Into<String>) -> Text {
    note(s, look::palette().muted).mx(px(look::PANE_PAD_X))
}

fn flatten<'a>(
    group: &'a Variables,
    rows: &'a HashMap<Path, Variables>,
    expanded: &BTreeSet<Path>,
    filter: &str,
) -> Vec<(Path, &'a Variable)> {
    let mut result = Vec::new();
    for v in &group.variables {
        if group.path.is_empty() && !v.name.to_lowercase().contains(filter) {
            continue;
        }
        let mut path = group.path.clone();
        path.push(v.name.clone());
        let children = expanded.contains(&path).then(|| rows.get(&path)).flatten();
        result.push((path, v));
        if v.children
            && let Some(children) = children
        {
            result.extend(flatten(children, rows, expanded, filter));
        }
    }
    result
}

fn row(
    wb: &Workbench,
    session: &str,
    path: Path,
    variable: &Variable,
    expanded: &BTreeSet<Path>,
) -> View {
    let p = look::palette();
    let open = expanded.contains(&path);
    let wb_toggle = wb.clone();
    let toggle_path = path.clone();
    let mut row = view()
        .flex_row()
        .items_center()
        .h(move || px(look::dense_row()))
        .mx(px(look::GAP_4))
        // `n + 2` a level, as every tree.
        .pl({
            let level = (path.len() - 1) as f32;
            move || px(look::GAP_8 + level * look::icon_large())
        })
        .pr(px(look::GAP_8))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .test_id(&format!("var-{}", path.join(".")));
    row = if variable.children {
        // The chevron, small and muted, in its slot (the width of a
        // leaf's space), so every name lines up (it was a 22-wide button
        // beside a 12-wide space).
        // Pressed in a 20-point area around the slot (over the gaps beside
        // it), so nothing to press is smaller than 20.
        row.child(
            view()
                .relative()
                .w(move || px(look::icon_small()))
                .flex_none()
                .items_center()
                .child(icon(
                    if open {
                        "chevron.down"
                    } else {
                        "chevron.right"
                    },
                    look::icon_small,
                    p.muted,
                ))
                .child(
                    view()
                        .absolute()
                        .top(px(0.0))
                        .left(move || px((look::icon_small() - 20.0) / 2.0))
                        .w(px(20.0))
                        .h(move || px(look::dense_row()))
                        .mt(move || px((look::icon_small() - look::dense_row()) / 2.0))
                        .cursor_pointer()
                        .role(AccessibilityRole::Button)
                        .label(if open { "Fold" } else { "Show parts" }.to_string())
                        .test_id(&format!("var-fold-{}", path.join(".")))
                        .on_press(move || {
                            let vars = &wb_toggle.side.variables;
                            if open {
                                vars.expanded.update(|all| {
                                    all.remove(&toggle_path);
                                });
                            } else {
                                vars.expanded.update(|all| {
                                    all.insert(toggle_path.clone());
                                });
                                vars.load(&wb_toggle, toggle_path.clone());
                            }
                        }),
                ),
        )
    } else {
        row.child(view().w(move || px(look::icon_small())).flex_none())
    };
    row = row
        .child(
            // A row's leading name: body, medium (the Text design).
            text(variable.name.clone())
                .text_size(move || px(look::body()))
                .text_color(p.text)
                .font_weight(FontWeight::MEDIUM)
                .number_of_lines(1),
        )
        // The type gives way before the name, and the summary takes what
        // is left (Juanjose's design for the window, 2026-11-28: a narrow
        // left column).
        .child(
            note(variable.class.clone(), p.faint)
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .flex_shrink(1.0)
                .min_w(px(0.0)),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(note(variable.summary.clone(), p.muted).number_of_lines(1)),
        );
    // The cell map's button: an object with an embedding, and the
    // embedding's own row (its path is the object's, with the embedding to
    // open on).
    let map_button = variable.cellmap.clone().map(|target| {
        let wb = wb.clone();
        let session = session.to_string();
        let name = path.join(".");
        icon_action("cellmap", "Open Cell Map")
            .test_id(&format!("map-{name}"))
            .on_press(move || {
                wb.side.data.maps.open(
                    &wb,
                    super::cellmap::Source::Session(session.clone()),
                    target.path.clone(),
                    target.embedding.clone(),
                )
            })
    });
    if variable.table {
        let wb = wb.clone();
        let session = session.to_string();
        let name = path.join(".");
        row = row.child(
            icon_action("table", "Open in Data Explorer")
                .test_id(&format!("view-{name}"))
                .on_press(move || wb.side.data.open(&wb, session.clone(), path.clone())),
        );
    }
    if let Some(button) = map_button {
        row = row.child(button);
    }
    if let Some(code) = variable.accessor.clone().filter(|s| !s.is_empty()) {
        row = row.child(icon_action("edit.copy", "Copy as code").on_press(move || {
            drop(set_clipboard(code.clone()));
        }));
    }
    row
}

/// What floats over this pane: its column's icon tabs (and the row naming
/// it, when it has tools).
fn bar_over() -> f32 {
    crate::panes::bar_over(crate::panes::Tab::Left(crate::layout::LeftTab::Variables))
}
