//! The Guide is the first editor tab in a guided analysis or explored table.

use gpui_kit::component::Disableable as _;
use gpui_kit::component::input::InputState;
use sandhill_proto::{
    Known, QuickColumnKind, QuickCutoffs, QuickPlot, QuickTableKind, QuickValues,
};

use super::*;
use crate::quick::pathways::{enrich_runs, run_label};
use crate::quick::{self, Edit, Item};

mod differential;
mod guided;
mod pathways;
mod single_cell;

/// The width of a fact's name on the card.
const FACT_LABEL: f32 = 92.;

fn guide_scroll(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .flex_1()
        .min_w_0()
        .min_h_0()
        .overflow_y_scroll()
}

fn guide_padding(body: Div) -> Div {
    body.px(px(look::PANE_PAD_X)).py(px(look::PANE_PAD_Y))
}

fn guide_narrow(width: f32) -> bool {
    width < look::GUIDE_FOLD
}

fn cutoff_inputs(padj: &Entity<InputState>, lfc: Option<&Entity<InputState>>, busy: bool) -> Div {
    h_flex()
        .flex_wrap()
        .gap(px(look::GAP_4))
        .child(div().flex_none().child("Adjusted p below"))
        .child(
            div()
                .w(px(look::GUIDE_NUMBER_FIELD))
                .child(Input::new(padj).small().disabled(busy)),
        )
        .children(lfc.map(|lfc| {
            h_flex()
                .flex_none()
                .gap(px(look::GAP_4))
                .child(div().flex_none().child("|log2 fold change| above"))
                .child(
                    div()
                        .w(px(look::GUIDE_NUMBER_FIELD))
                        .child(Input::new(lfc).small().disabled(busy)),
                )
        }))
}

/// The table names genes by Ensembl or Entrez IDs, which symbols can
/// replace on plots.
fn ids_to_name(table: &sandhill_proto::QuickCardTable) -> bool {
    table.gene.as_ref().and_then(Known::usable).is_some()
        && matches!(
            table.gene_ids.as_ref().and_then(Known::usable),
            Some(sandhill_proto::GeneIds::Ensembl | sandhill_proto::GeneIds::Entrez)
        )
}

impl Workbench {
    /// One header and independently scrollable columns in the editor.
    pub(super) fn render_guide(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = *Palette::get(cx);
        let Some(q) = &self.quick else {
            return pane(&p)
                .flex_1()
                .h_full()
                .child(self.render_tabs(cx))
                .into_any_element();
        };
        let body = match &q.analysis {
            Some(analysis) => self.render_guided(q, analysis, window, &p, cx),
            None if q.record == quick::GuideRecord::Analysis => {
                let error = if q.card_read {
                    q.error.as_deref()
                } else {
                    None
                };
                div()
                    .px(px(look::PANE_PAD_X))
                    .py(px(look::PANE_PAD_Y))
                    .text_color(if error.is_some() { p.err } else { p.muted })
                    .child(error.unwrap_or("Reading the analysis…").to_string())
            }
            None => self.render_explored_guide(q, guide_narrow(self.editor_width(window)), &p, cx),
        };
        pane(&p)
            .flex_1()
            .min_w_0()
            .h_full()
            .text_size(px(look::small()))
            .child(self.guide_header(q, &p, cx))
            .child(body)
            .into_any_element()
    }

    fn guide_header(&self, q: &quick::Quick, p: &Palette, cx: &mut Context<Self>) -> Div {
        use crate::panes::files::base_name;
        let (facts, files) = if let Some(analysis) = &q.analysis {
            (
                self.guided_header_facts(q, analysis),
                analysis
                    .inputs
                    .iter()
                    .map(|input| {
                        input.sample.as_ref().map_or_else(
                            || base_name(&input.file).to_string(),
                            |sample| format!("{sample} · {}", base_name(&input.file)),
                        )
                    })
                    .collect::<Vec<_>>(),
            )
        } else if q.record == quick::GuideRecord::Analysis {
            ("Guide".into(), Vec::new())
        } else {
            let mut seen = std::collections::HashSet::new();
            let files: Vec<_> = q
                .card
                .tables
                .iter()
                .map(|table| table.file.as_str())
                .filter(|file| !file.starts_with("results/") && seen.insert(*file))
                .map(|file| base_name(file).to_string())
                .collect();
            let n = files.len();
            (
                if n == 0 {
                    "Explore a table".into()
                } else {
                    format!(
                        "Explore a table · {n} {}",
                        if n == 1 { "file" } else { "files" }
                    )
                },
                files,
            )
        };
        Self::strip(p)
            .pl(px(look::PANE_PAD_X))
            .child(
                div()
                    .flex_shrink_0()
                    .max_w(relative(0.6))
                    .truncate()
                    .child(facts),
            )
            .child(div().flex_1())
            .child(
                h_flex()
                    .id("guide-input-files")
                    .min_w_0()
                    .overflow_x_scroll()
                    .gap(px(look::GAP_4))
                    .children(files.into_iter().map(|file| {
                        h_flex()
                            .flex_none()
                            .gap(px(look::GAP_4))
                            .h(px(look::tab_h()))
                            .px(px(look::GAP_6))
                            .rounded(px(look::CONTROL_RADIUS))
                            .bg(p.ink(look::ROW_HOVER))
                            .whitespace_nowrap()
                            .child(icon("table").size(px(look::ICON_SMALL)))
                            .child(file)
                    })),
            )
            .child(self.panel_buttons(Panel::Editor, cx))
    }

    fn render_explored_guide(
        &self,
        q: &quick::Quick,
        narrow: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let ready = q.loaded_in.is_some() && q.busy.is_none();
        let actions = h_flex()
            .flex_wrap()
            .gap(px(look::GAP_8))
            .child(
                Button::new("quick-add-table")
                    .small()
                    .label("Add Table…")
                    .disabled(q.busy.is_some() || q.archive_picker.is_some())
                    .on_click(cx.listener(|this, _, _, cx| this.quick_choose_tables(cx))),
            )
            .map(|d| match (self.quick_unkept(), self.quick_folder()) {
                (true, _) => d.child(
                    Button::new("quick-save")
                        .small()
                        .label("Save Session…")
                        .disabled(q.keeping.is_some())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.quick_needs_folder(quick::KeepReason::Save, window, cx)
                        })),
                ),
                (false, Some(folder)) => d.child(
                    Button::new("quick-reveal-folder")
                        .small()
                        .label("Show in Finder")
                        .on_click(move |_, _, cx| cx.reveal_path(std::path::Path::new(&folder))),
                ),
                (false, None) => d,
            })
            .child(
                Button::new("quick-export")
                    .small()
                    .label("Export…")
                    .disabled(!ready || q.keeping.is_some())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.quick_needs_folder(quick::KeepReason::Export, window, cx)
                    })),
            );
        let mut body = v_flex()
            .items_start()
            .gap(px(look::GAP_8))
            .child(actions)
            .when_some(self.guide_tables(q, p, cx), |body, tables| {
                body.child(heading("Tables", p)).child(tables)
            });
        if q.not_ready {
            body = body.child(
                v_flex()
                    .gap(px(look::GAP_8))
                    .child(div().text_color(p.warn).child(look::mac_or(
                        "R isn't ready to explore tables on this Mac yet. Open R and Python in Welcome to see what's missing.",
                        "R isn't ready to explore tables on this computer yet. Open R and Python in Welcome to see what's missing.",
                    )))
                    .child(
                        Button::new("quick-setup")
                            .small()
                            .label("Open R and Python")
                            .on_click(cx.listener(|_, _, _, cx| {
                                cx.defer(|cx| {
                                    crate::shell::app_window::show_welcome(
                                        Some(crate::welcome::start_screen::StartMode::Ready(sandhill_link::LOCAL.into())),
                                        cx,
                                    )
                                });
                            })),
                    ),
            );
        }
        if !q.ai_ready {
            body = body.child(
                v_flex()
                    .gap(px(look::GAP_4))
                    .child(
                        div()
                            .text_color(p.muted)
                            .child("Everything here works without AI. To set up a helper, go to Manage, then Agents in Welcome."),
                    )
                    .child(
                        Button::new("setup-explore-ai")
                            .small()
                            .label("Set Up an AI Helper…")
                            .on_click(|_, _, cx| {
                                cx.defer(|cx| {
                                    crate::shell::app_window::show_welcome(
                                        Some(crate::welcome::start_screen::StartMode::Accounts(sandhill_link::LOCAL.into())),
                                        cx,
                                    )
                                });
                            }),
                    ),
            );
        }
        if let Some(busy) = &q.busy {
            body = body.child(div().text_color(p.muted).child(busy.clone()));
        }
        if let Some(error) = &q.error {
            body = body.child(div().text_color(p.err).child(error.clone()));
            // A template's packages are installed from R and Python.
            if error.contains("Missing R packages") {
                body = body.child(
                    Button::new("quick-open-ready")
                        .small()
                        .label("Open R and Python")
                        .on_click(|_, _, cx| {
                            cx.defer(|cx| {
                                crate::shell::app_window::show_welcome(
                                    Some(crate::welcome::start_screen::StartMode::Ready(
                                        sandhill_link::LOCAL.into(),
                                    )),
                                    cx,
                                )
                            });
                        }),
                );
            }
        }
        if let Some(path) = &q.exported {
            let at = path.clone();
            body = body.child(
                h_flex()
                    .gap(px(look::GAP_8))
                    .child(
                        div()
                            .max_w(px(look::GUIDE_FORM_FIELD))
                            .min_w_0()
                            .text_color(p.muted)
                            .child("Saved the workbook and methods.txt in results."),
                    )
                    .child(
                        Button::new("quick-reveal")
                            .small()
                            .label("Show in Finder")
                            .on_click(move |_, _, cx| cx.reveal_path(std::path::Path::new(&at))),
                    ),
            );
        }
        if self.quick_table().is_some() || q.card_read {
            body = body
                .child(heading("What we know", p))
                .children(self.render_quick_suggestions(q, p, cx));
        }
        let mut make = v_flex().items_start().gap(px(look::GAP_8));
        if let Some(table) = self.quick_table() {
            body = body.child(self.render_quick_card(table, cx));
            make = make
                .child(heading("Make Plots", p))
                .child(self.render_quick_make(table, cx))
                .when(
                    table.kind.usable() == Some(&QuickTableKind::Counts),
                    |make| {
                        make.child(heading("Find Changed Genes", p))
                            .child(self.render_find_changed_genes(table, cx))
                    },
                )
                .when(
                    table.kind.usable() == Some(&QuickTableKind::Results),
                    |make| {
                        make.child(heading("Find Enriched Pathways", p))
                            .child(self.render_find_pathways(table, cx))
                    },
                )
                .children(q.sentence.as_ref().map(|sentence| {
                    div()
                        .p(px(look::GAP_8))
                        .rounded(px(look::CONTROL_RADIUS))
                        .bg(p.ink(look::ROW_HOVER))
                        .child(sentence.clone())
                }));
        }
        if narrow {
            return v_flex()
                .flex_1()
                .min_h_0()
                .child(guide_scroll("explored-guide").child(guide_padding(
                    v_flex().gap(px(look::GAP_12)).child(body).child(make),
                )));
        }
        h_flex()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .child(
                guide_scroll("explored-facts")
                    .flex_none()
                    .w(px(look::GUIDE_FACTS))
                    .bg(p.chrome)
                    .border_r_1()
                    .border_color(p.glass_edge)
                    .child(guide_padding(body)),
            )
            .child(guide_scroll("explored-actions").child(guide_padding(make)))
    }

    /// Find Enriched Pathways for a results table: the choices, what they
    /// still need, and the plots of the session's results from it (Juanjose,
    /// 2026-11-21).
    fn render_find_pathways(
        &self,
        table: &sandhill_proto::QuickCardTable,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *Palette::get(cx);
        let Some(q) = &self.quick else {
            return div().into_any_element();
        };
        let blocked = self.quick_enrich_request(table, &[], cx).err();
        let results: Vec<_> = enrich_runs(&q.enriched)
            .filter(|(from, _)| **from == table.name)
            .map(|(_, settings)| (run_label(settings), settings.clone()))
            .collect();
        v_flex()
            .gap(px(look::GAP_6))
            .child(self.render_pathways(
                blocked,
                "Find Enriched Pathways",
                Workbench::quick_enrich,
                cx,
            ))
            .when(!results.is_empty(), |d| {
                d.child(
                    div()
                        .text_color(p.muted)
                        .child("Plots of the results found here:"),
                )
            })
            .children(self.render_pathway_plots(results, cx))
            .into_any_element()
    }

    /// The session's tables and the tables made from them, as tabs: the one
    /// the Data Explorer shows is picked.
    fn guide_tables(
        &self,
        q: &quick::Quick,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let mut tables = v_flex().items_start().min_w_0().gap(px(look::GAP_2));
        let mut any = false;
        for (ix, table) in q.card.tables.iter().enumerate() {
            if !q.tables.iter().any(|t| t.name == table.name) {
                continue;
            }
            any = true;
            let file = crate::panes::files::base_name(&table.file);
            let label = match &table.sheet {
                Some(sheet) => format!("{file} · {sheet}"),
                None => file.to_string(),
            };
            let picked = q.viewing.as_deref() == Some(&table.name);
            let name = table.name.clone();
            tables = tables.child(
                Self::tab(("quick-table", ix), None, label, picked, p).on_click(cx.listener(
                    move |this, _, window, cx| this.quick_pick(name.clone(), window, cx),
                )),
            );
        }
        for (ix, (output, _)) in q.outputs.iter().enumerate() {
            any = true;
            let picked = q.viewing.as_deref() == Some(output);
            let name = output.clone();
            tables = tables.child(
                Self::tab(("quick-output", ix), None, output.clone(), picked, p).on_click(
                    cx.listener(move |this, _, window, cx| {
                        this.quick_view_output(name.clone(), window, cx)
                    }),
                ),
            );
        }
        any.then(|| tables.into_any_element())
    }

    fn render_quick_suggestions(
        &self,
        q: &quick::Quick,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let suggestions = crate::agents::quick::suggestions(&q.card);
        if suggestions.is_empty() {
            return None;
        }
        let mut list = v_flex().gap(px(look::GAP_4));
        for (i, suggestion) in suggestions.into_iter().enumerate() {
            let table_name = suggestion.table.map(str::to_string);
            let field = suggestion.field;
            let table = suggestion
                .table
                .and_then(|name| q.card.tables.iter().find(|t| t.name == name));
            let label = table.map_or_else(
                || suggestion.label.to_string(),
                |table| match &table.sheet {
                    Some(sheet) => format!("{} · {sheet}: {}", table.file, suggestion.label),
                    None => format!("{}: {}", table.file, suggestion.label),
                },
            );
            list = list.child(
                h_flex()
                    .items_start()
                    .gap(px(look::GAP_4))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_color(p.muted).child(label))
                            .child(div().child(suggestion.value)),
                    )
                    .child(
                        Button::new(("accept-quick-suggestion", i))
                            .small()
                            .label("Accept")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.quick_accept(Some((table_name.as_deref(), field)), cx);
                            })),
                    ),
            );
        }
        Some(
            v_flex()
                .gap(px(look::GAP_4))
                .p(px(look::GAP_8))
                .rounded(px(look::CONTROL_RADIUS))
                .bg(p.ink(look::ROW_HOVER))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Suggested by AI"),
                )
                .child(list)
                .child(
                    Button::new("accept-all-quick-suggestions")
                        .small()
                        .label("Accept All")
                        .on_click(cx.listener(|this, _, _, cx| this.quick_accept(None, cx))),
                )
                .into_any_element(),
        )
    }

    /// The facts about the table picked, and the session's own.
    fn render_quick_card(
        &self,
        table: &sandhill_proto::QuickCardTable,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *Palette::get(cx);
        let Some(q) = &self.quick else {
            return div().into_any_element();
        };
        let kind = table
            .kind
            .usable()
            .copied()
            .unwrap_or(QuickTableKind::Unknown);
        let mut card = v_flex().gap(px(look::GAP_2));
        if table.dates > 0 {
            card = card.child(div().text_color(p.warn).child(format!(
                "{} gene names look like dates Excel made (1-Mar, 2-Sep). Those genes can't be matched by name.",
                table.dates
            )));
        }
        if let Some(question) = &table.question {
            card = card.child(
                div()
                    .text_color(p.warn)
                    .child(format!("{question} Choose below what the table is.")),
            );
        }
        card = card.child(
            self.fact(
                Item::Kind,
                "Table",
                table
                    .kind
                    .usable()
                    .map(|_| (quick::kind_label(kind).to_string(), table.kind.from)),
                cx,
            ),
        );
        let column = |known: &Option<Known<String>>| {
            known
                .as_ref()
                .and_then(|k| Some((k.usable()?.clone(), k.from)))
        };
        let gene = table
            .gene
            .as_ref()
            .filter(|g| g.usable().is_some())
            .map(|g| {
                let ids = table
                    .gene_ids
                    .as_ref()
                    .and_then(Known::usable)
                    .map(|&i| format!(" ({})", quick::ids_label(i)))
                    .unwrap_or_default();
                (format!("{}{ids}", g.value), g.from)
            });
        match kind {
            QuickTableKind::Results => {
                card = card
                    .child(self.fact(Item::Gene, "Genes", gene, cx))
                    .children(self.symbols_line(table, true, &p, cx))
                    .child(self.fact(Item::Fc, "Fold change", column(&table.fc), cx))
                    .child(self.fact(Item::Padj, "Adjusted p", column(&table.padj), cx))
                    .child(self.fact(Item::Mean, "Average", column(&table.mean), cx));
                if let Some(samples) = table.samples.as_ref().and_then(Known::usable) {
                    card = card
                        .child(self.fact(
                            Item::Values,
                            "Sample values",
                            table.values.as_ref().and_then(|v| {
                                Some((quick::values_label(*v.usable()?).to_string(), v.from))
                            }),
                            cx,
                        ))
                        .child(self.fact(
                            Item::Groups,
                            "Sample factors",
                            self.factor_summary(samples),
                            cx,
                        ));
                }
                let comparison = quick::comparison(&q.card, table)
                    .filter(|c| c.usable().is_some())
                    .map(|c| {
                        (
                            format!("higher in {} than in {}", c.value.higher, c.value.lower),
                            c.from,
                        )
                    });
                card = card.child(self.fact(Item::Comparison, "Positive means", comparison, cx));
                let omnibus = table.differential.as_ref().is_some_and(|info| info.omnibus);
                if omnibus {
                    card = card.child(div().text_color(p.muted)
                        .child("P-values test the full design against the reduced design. Fold changes show the chosen comparison."));
                }
                card = card.child(self.fact(
                    Item::Cutoffs,
                    "Cutoffs",
                    Some((
                        if omnibus {
                            format!("adjusted p below {}", q.card.cutoffs.padj)
                        } else {
                            format!(
                                "adjusted p below {}, |log2 fold change| above {}",
                                q.card.cutoffs.padj, q.card.cutoffs.lfc
                            )
                        },
                        sandhill_proto::QuickFrom::Told,
                    )),
                    cx,
                ));
            }
            QuickTableKind::Counts | QuickTableKind::Normalized => {
                let samples = table.samples.as_ref().and_then(Known::usable);
                card = card
                    .child(self.fact(Item::Gene, "Genes", gene, cx))
                    .children(self.symbols_line(table, true, &p, cx))
                    .child(
                        div()
                            .pl(px(FACT_LABEL))
                            .text_color(p.muted)
                            .child(format!("{} samples", samples.map_or(0, Vec::len))),
                    )
                    .child(self.fact(
                        Item::Values,
                        "Values",
                        table.values.as_ref().and_then(|v| {
                            Some((quick::values_label(*v.usable()?).to_string(), v.from))
                        }),
                        cx,
                    ));
                if let Some(samples) = samples {
                    card = card.child(self.fact(
                        Item::Groups,
                        "Sample factors",
                        self.factor_summary(samples),
                        cx,
                    ));
                }
            }
            QuickTableKind::Enrichment => {
                card = card
                    .child(self.fact(Item::Term, "Terms", column(&table.term), cx))
                    .child(self.fact(Item::Padj, "Adjusted p", column(&table.padj), cx))
                    .child(self.fact(Item::Count, "Gene count", column(&table.count), cx))
                    .child(self.fact(Item::Ratio, "Gene ratio", column(&table.ratio), cx));
            }
            QuickTableKind::SampleSheet | QuickTableKind::Unknown => {}
        }
        // No Quick Plot needs the organism: it shows once known, or when
        // gene symbols need it.
        let organism = q.card.organism.as_ref().filter(|o| o.usable().is_some());
        if organism.is_some() || ids_to_name(table) {
            card = card.child(self.fact(
                Item::Organism,
                "Organism",
                organism.map(|o| (o.value.clone(), o.from)),
                cx,
            ));
        }
        card.into_any_element()
    }

    /// Under the genes: gene symbols for Ensembl or Entrez IDs (Juanjose,
    /// 2026-11-19; `docs/design/gene-symbols-plan.md`): Add Gene Symbols,
    /// or, once added, Use IDs Instead. `indent` lines it up with the
    /// card's facts; the guided samples card stacks the text and action.
    pub(super) fn symbols_line(
        &self,
        table: &sandhill_proto::QuickCardTable,
        indent: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !ids_to_name(table) {
            return None;
        }
        let q = self.quick.as_ref()?;
        let busy = q.busy.is_some() || q.loaded_in.is_none() || q.links.locating.is_some();
        let name = table.name.clone();
        let line = if indent {
            h_flex().pl(px(FACT_LABEL)).gap(px(look::GAP_8))
        } else {
            v_flex().w_full().items_start().gap(px(look::GAP_4))
        }
        .text_color(p.muted);
        if let Some(column) = table.labels.as_ref().and_then(Known::usable) {
            return Some(
                line.child(
                    div()
                        .when(indent, |text| text.flex_1())
                        .min_w_0()
                        .child(format!("Plots name genes by the symbols in {column}.")),
                )
                .child(
                    Button::new("quick-use-ids")
                        .small()
                        .label("Use IDs Instead")
                        .disabled(busy)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.quick_use_ids(name.clone(), cx)),
                        ),
                )
                .into_any_element(),
            );
        }
        let organism = q.card.organism.as_ref().and_then(Known::usable);
        let Some(package) = organism.and_then(|o| sandhill_proto::symbols_package(o)) else {
            return Some(
                line.child("Gene symbols need the organism: human or mouse.")
                    .into_any_element(),
            );
        };
        Some(
            line.child(
                div()
                    .when(indent, |text| text.flex_1())
                    .min_w_0()
                    .child(format!("Add a symbol for each gene, from {package}.")),
            )
            .child(
                Button::new("quick-add-symbols")
                    .small()
                    .when(indent, |button| button.primary())
                    .label("Add Gene Symbols")
                    .disabled(busy)
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.quick_add_symbols(name.clone(), cx)),
                    ),
            )
            .into_any_element(),
        )
    }

    fn factor_summary(&self, samples: &[String]) -> Option<(String, sandhill_proto::QuickFrom)> {
        let q = self.quick.as_ref()?;
        let known = q.card.factors.as_ref()?;
        let matching: Vec<_> = known
            .usable()?
            .iter()
            .filter(|f| {
                f.assignments
                    .iter()
                    .any(|(sample, _)| samples.contains(sample))
            })
            .map(|f| format!("{} ({})", f.name, f.levels.len()))
            .collect();
        (!matching.is_empty()).then(|| (matching.join(", "), known.from))
    }

    /// One fact: its name, value and where it came from; a click opens its
    /// choices under it.
    fn fact(
        &self,
        item: Item,
        label: &'static str,
        value: Option<(String, sandhill_proto::QuickFrom)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *Palette::get(cx);
        let open = self.quick.as_ref().is_some_and(|q| q.open == Some(item));
        let hover = p.ink(look::ROW_HOVER);
        let (text, from) = match value {
            Some((text, from)) => (text, Some(from)),
            None => ("Still needed".to_string(), None),
        };
        // Cutoffs nobody changed are Sandhill's defaults.
        let default_cutoffs = item == Item::Cutoffs
            && self
                .quick
                .as_ref()
                .is_some_and(|q| q.card.cutoffs == sandhill_proto::QuickCutoffs::default());
        let row = h_flex()
            .id(SharedString::from(format!("quick-fact-{item:?}")))
            .min_h(px(look::row()))
            .px(px(look::GAP_4))
            .py(px(look::GAP_2))
            .gap(px(look::GAP_4))
            .rounded(px(look::CONTROL_RADIUS))
            .cursor_pointer()
            .hover(move |d| d.bg(hover))
            .child(
                div()
                    .w(px(FACT_LABEL))
                    .flex_none()
                    .text_color(p.muted)
                    .child(label),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_color(if from.is_some() { p.text } else { p.warn })
                            .child(text),
                    )
                    .children(from.map(|from| {
                        div().text_size(px(look::tiny())).text_color(p.faint).child(
                            if default_cutoffs {
                                "default"
                            } else {
                                quick::from_label(from)
                            },
                        )
                    })),
            )
            .child(
                icon(if open {
                    "chevron.down"
                } else {
                    "chevron.right"
                })
                .size(px(look::ICON))
                .text_color(p.faint),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.quick_toggle(item, cx)));
        v_flex()
            .child(row)
            .when(open, |d| d.child(self.render_choices(item, cx)))
            .into_any_element()
    }

    /// The choices under an opened fact.
    fn render_choices(&self, item: Item, cx: &mut Context<Self>) -> AnyElement {
        let p = *Palette::get(cx);
        let Some(q) = &self.quick else {
            return div().into_any_element();
        };
        let Some(table) = self.quick_table() else {
            return div().into_any_element();
        };
        let loaded = q.tables.iter().find(|t| t.name == table.name);
        // Each row of choices needs ids of its own: shared ids made only
        // the first sample's group choices clickable.
        let pills = |key: &str, choices: Vec<(String, bool, Edit)>, cx: &mut Context<Self>| {
            let mut row = h_flex().flex_wrap().gap(px(look::GAP_4));
            for (ix, (label, picked, edit)) in choices.into_iter().enumerate() {
                let edit = std::cell::RefCell::new(Some(edit));
                row = row.child(
                    Self::tab(
                        SharedString::from(format!("quick-choice-{item:?}-{key}-{ix}")),
                        None,
                        label,
                        picked,
                        &p,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(edit) = edit.borrow_mut().take() {
                            this.quick_edit(edit, cx);
                        }
                    })),
                );
            }
            row
        };
        let body: AnyElement = match item {
            Item::Kind => pills(
                "kind",
                [
                    QuickTableKind::Results,
                    QuickTableKind::Counts,
                    QuickTableKind::Normalized,
                    QuickTableKind::Enrichment,
                    QuickTableKind::SampleSheet,
                    QuickTableKind::Unknown,
                ]
                .into_iter()
                .map(|k| {
                    (
                        quick::kind_label(k).to_string(),
                        table.kind.value == k,
                        Edit::Kind(k),
                    )
                })
                .collect(),
                cx,
            )
            .into_any_element(),
            Item::Gene
            | Item::Fc
            | Item::Padj
            | Item::Mean
            | Item::Term
            | Item::Count
            | Item::Ratio => {
                let current = match item {
                    Item::Gene => &table.gene,
                    Item::Fc => &table.fc,
                    Item::Padj => &table.padj,
                    Item::Mean => &table.mean,
                    Item::Term => &table.term,
                    Item::Count => &table.count,
                    _ => &table.ratio,
                };
                let text = matches!(item, Item::Gene | Item::Term);
                let columns: Vec<(String, bool, Edit)> = loaded
                    .map(|t| {
                        t.columns
                            .iter()
                            .filter(|c| {
                                item == Item::Ratio || (c.kind == QuickColumnKind::Number) != text
                            })
                            .map(|c| {
                                (
                                    c.name.clone(),
                                    current.as_ref().is_some_and(|k| k.value == c.name),
                                    Edit::Column(item, c.name.clone()),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                pills("column", columns, cx).into_any_element()
            }
            Item::Values => pills(
                "values",
                [
                    QuickValues::Counts,
                    QuickValues::Normalized,
                    QuickValues::Logged,
                ]
                .into_iter()
                .map(|v| {
                    (
                        quick::values_label(v).to_string(),
                        table.values.as_ref().is_some_and(|k| k.value == v),
                        Edit::Values(v),
                    )
                })
                .collect(),
                cx,
            )
            .into_any_element(),
            Item::Organism => {
                let now = q.card.organism.as_ref().map(|o| o.value.as_str());
                pills(
                    "organism",
                    vec![
                        (
                            "human".into(),
                            now == Some("human"),
                            Edit::Organism(Some("human".into())),
                        ),
                        (
                            "mouse".into(),
                            now == Some("mouse"),
                            Edit::Organism(Some("mouse".into())),
                        ),
                        (
                            "Other or not sure".into(),
                            now.is_none(),
                            Edit::Organism(None),
                        ),
                    ],
                    cx,
                )
                .into_any_element()
            }
            Item::Groups => self.render_sample_factors(table, cx),
            Item::Comparison => {
                let inputs = q
                    .inputs
                    .as_ref()
                    .map(|i| (i.higher.clone(), i.lower.clone()));
                let names = quick::colour_factor(&q.card, table, None)
                    .map_or(&[][..], |f| f.levels.as_slice());
                let now = quick::comparison(&q.card, table).map(|c| &c.value);
                let ways: Vec<(String, bool, Edit)> = names
                    .iter()
                    .flat_map(|higher| {
                        names
                            .iter()
                            .filter(move |lower| *lower != higher)
                            .map(move |lower| {
                                (
                                    format!("{higher} vs {lower}"),
                                    now.is_some_and(|c| &c.higher == higher && &c.lower == lower),
                                    Edit::Comparison(higher.clone(), lower.clone()),
                                )
                            })
                    })
                    .take(12)
                    .collect();
                v_flex()
                    .gap(px(look::GAP_4))
                    .child(
                        div()
                            .text_color(p.muted)
                            .child("Which group is a positive fold change higher in?"),
                    )
                    .when(!ways.is_empty(), |d| d.child(pills("comparison", ways, cx)))
                    .children(inputs.map(|(higher, lower)| {
                        h_flex()
                            .gap(px(look::GAP_4))
                            .child(div().flex_none().child("Higher in"))
                            .child(div().flex_1().child(Input::new(&higher).small()))
                            .child(div().flex_none().child("than in"))
                            .child(div().flex_1().child(Input::new(&lower).small()))
                    }))
                    .child(
                        Button::new("quick-save-comparison")
                            .small()
                            .label("Save")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let higher = this.quick_input(|i| &i.higher, cx);
                                let lower = this.quick_input(|i| &i.lower, cx);
                                this.quick_edit(Edit::Comparison(higher, lower), cx);
                            })),
                    )
                    .into_any_element()
            }
            Item::Cutoffs => {
                let omnibus = table.differential.as_ref().is_some_and(|info| info.omnibus);
                self.render_cutoffs_editor(
                    omnibus,
                    false,
                    |this, cutoffs, cx| {
                        this.quick_edit(Edit::Cutoffs(cutoffs.padj, cutoffs.lfc), cx)
                    },
                    cx,
                )
            }
        };
        div()
            .pl(px(look::GAP_8))
            .py(px(look::GAP_4))
            .child(body)
            .into_any_element()
    }

    /// The two cutoffs to type, and Save, which hands them to `save`
    /// (Explore's card and the guided Changed genes step). An omnibus test
    /// has only the adjusted p. A number that doesn't fit keeps the one now.
    pub(super) fn render_cutoffs_editor(
        &self,
        omnibus: bool,
        busy: bool,
        save: fn(&mut Workbench, QuickCutoffs, &mut Context<Workbench>),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(q) = &self.quick else {
            return div().into_any_element();
        };
        let inputs = q.inputs.as_ref().map(|i| (i.padj.clone(), i.lfc.clone()));
        v_flex()
            .gap(px(look::GAP_4))
            .children(
                inputs.map(|(padj, lfc)| cutoff_inputs(&padj, (!omnibus).then_some(&lfc), busy)),
            )
            .child(
                Button::new("quick-save-cutoffs")
                    .small()
                    .label("Save")
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let now = this
                            .quick
                            .as_ref()
                            .map(|q| q.card.cutoffs)
                            .unwrap_or_default();
                        let padj = this
                            .quick_input(|i| &i.padj, cx)
                            .trim()
                            .parse::<f64>()
                            .ok()
                            .filter(|v| *v > 0. && *v <= 1.)
                            .unwrap_or(now.padj);
                        let lfc = if omnibus {
                            now.lfc
                        } else {
                            this.quick_input(|i| &i.lfc, cx)
                                .trim()
                                .parse::<f64>()
                                .ok()
                                .filter(|v| *v >= 0.)
                                .unwrap_or(now.lfc)
                        };
                        save(this, QuickCutoffs { padj, lfc }, cx);
                    })),
            )
            .into_any_element()
    }

    /// A button for each plot the table can make; one that can't be made
    /// yet says what it needs.
    fn render_quick_make(
        &self,
        table: &sandhill_proto::QuickCardTable,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *Palette::get(cx);
        let Some(q) = &self.quick else {
            return div().into_any_element();
        };
        let kind = table
            .kind
            .usable()
            .copied()
            .unwrap_or(QuickTableKind::Unknown);
        let plots = quick::plots_for(kind);
        if plots.is_empty() {
            return div()
                .text_color(p.muted)
                .child(match kind {
                    QuickTableKind::SampleSheet => {
                        "A sample sheet has nothing to plot on its own. Its factors can be set on a counts table's card."
                    }
                    _ => "Choose what this table is above to see what can be made from it.",
                })
                .into_any_element();
        }
        let show_gene = self.quick_input(|i| &i.gene, cx);
        let busy = q.busy.is_some() || q.loaded_in.is_none();
        let mut list = v_flex()
            .items_start()
            .gap(px(look::GAP_4))
            .children(self.render_colour_choice(table, cx));
        for (ix, plot) in plots.iter().copied().enumerate() {
            if plot == QuickPlot::GeneByGroup
                && let Some(input) = q.inputs.as_ref().map(|i| &i.gene)
            {
                list = list.child(
                    div()
                        .w(px(look::GUIDE_FORM_FIELD))
                        .max_w_full()
                        .child(Input::new(input).small()),
                );
            }
            let needs = quick::missing(table, plot, &show_gene);
            let tip = (!needs.is_empty()).then(|| format!("Needs {}.", needs.join(", ")));
            list = list.child(
                div()
                    .id(("quick-make-wrap", ix))
                    .child(
                        Button::new(("quick-make", ix))
                            .small()
                            .label(quick::plot_label(plot))
                            .disabled(busy || tip.is_some())
                            .on_click(cx.listener(move |this, _, _, cx| this.quick_make(plot, cx))),
                    )
                    .when_some(tip, |d, tip| {
                        d.tooltip(move |w, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                        })
                    }),
            );
        }
        list.into_any_element()
    }

    /// "Keep the plots and steps from de_results?" (Juanjose, 2026-11-19):
    /// where and under which name, in the trust card's style. Asked on
    /// Save Session…, Export…, and closing the project after making
    /// something; nothing is made beside the tables before this.
    pub(crate) fn render_quick_keep(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let q = self.quick.as_ref()?;
        let keeping = q.keeping.as_ref()?;
        let p = *Palette::get(cx);
        let reason = keeping.reason;
        let closing = reason == quick::KeepReason::Close;
        let title = format!("Keep the plots and steps from {}?", self.quick_name());
        let detail = match reason {
            quick::KeepReason::Close => {
                "Sandhill saves the results and steps.R in a folder with links to your tables. Your tables stay where they are. If you don't keep the session, nothing is left behind."
            }
            quick::KeepReason::Export => {
                "Exported files go in a folder with the results, steps.R and links to your tables. Your tables stay where they are."
            }
            quick::KeepReason::Save => {
                "Sandhill saves the results and steps.R in a folder with links to your tables. Your tables stay where they are. What you make next goes there too."
            }
        };
        let input = q.inputs.as_ref().map(|i| i.keep_name.clone());
        let busy = keeping.busy;
        let wide = |button: Button| button.w_full();
        let mut buttons = v_flex().gap(px(look::GAP_8)).child(wide(
            Button::new("quick-keep")
                .primary()
                .label(if busy { "Keeping…" } else { "Keep" })
                .disabled(busy)
                .on_click(cx.listener(|this, _, _, cx| this.quick_keep(cx))),
        ));
        if closing {
            buttons = buttons.child(wide(
                Button::new("quick-dont-keep")
                    .label("Don't Keep")
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, window, cx| this.quick_dont_keep(window, cx))),
            ));
        }
        buttons = buttons.child(wide(
            Button::new("quick-keep-cancel")
                .label("Cancel")
                .disabled(busy)
                .on_click(cx.listener(|this, _, _, cx| this.quick_cancel_keep(cx))),
        ));
        let card = v_flex()
            .id("quick-keep-card")
            .occlude()
            .w(px(440.))
            .max_w(relative(0.95))
            .p(px(20.))
            .gap(px(look::GAP_12))
            .rounded(px(look::RADIUS))
            .bg(p.panel)
            .border_1()
            .border_color(p.glass_edge)
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .text_size(px(look::title()))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(div().text_color(p.muted).child(detail))
            .child(
                v_flex()
                    .gap(px(look::GAP_4))
                    .child(div().text_color(p.muted).child("Folder name"))
                    .children(input.map(|i| Input::new(&i).small())),
            )
            .child(
                v_flex()
                    .gap(px(look::GAP_4))
                    .child(div().text_color(p.muted).child("In"))
                    .child(
                        h_flex()
                            .gap(px(look::GAP_8))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(keeping.parent.clone()),
                            )
                            .child(
                                Button::new("quick-keep-change")
                                    .small()
                                    .label("Change…")
                                    .disabled(busy)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.quick_keep_change_folder(cx)
                                    })),
                            ),
                    ),
            )
            .when_some(keeping.error.clone(), |d, error| {
                d.child(div().text_color(p.err).child(error))
            })
            .child(buttons);
        Some(
            deferred(
                div()
                    .id("quick-keep-backdrop")
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(p.shadow.opacity(0.35))
                    .child(card),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }
}

fn heading(text: &'static str, p: &Palette) -> Div {
    div()
        .pt(px(look::GAP_8))
        .text_color(p.faint)
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

#[cfg(test)]
mod tests {
    use super::{guide_narrow, look};

    #[test]
    fn guide_folds_at_the_editor_breakpoint() {
        assert!(guide_narrow(look::GUIDE_FOLD - 1.));
        assert!(!guide_narrow(look::GUIDE_FOLD));
    }
}
