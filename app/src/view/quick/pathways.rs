//! Find Enriched Pathways' choices (`crate::quick::pathways`), one view for
//! Explore's card and the guided Pathways step, and the plots of results.

use gpui_kit::component::checkbox::Checkbox;
use sandhill_proto::{QuickEnrichSettings, QuickGeneSets};

use super::differential::note;
use super::*;
use crate::quick::pathways::{self as choices, METHODS};

impl Workbench {
    /// The method, gene sets and cutoffs, kept on the card; what a run
    /// still needs (`blocked`); and the button that runs it. Every choice
    /// starts at its default, so the button works at once.
    pub(super) fn render_pathways(
        &self,
        blocked: Option<&'static str>,
        run_label: &'static str,
        run: fn(&mut Workbench, &mut Context<Workbench>),
        cx: &mut Context<Self>,
    ) -> Div {
        let busy = self
            .quick
            .as_ref()
            .is_none_or(|q| q.busy.is_some() || q.loaded_in.is_none());
        self.render_pathway_choices(cx)
            .children(blocked.map(|message| div().text_color(Palette::get(cx).warn).child(message)))
            .child(
                h_flex().child(
                    Button::new("pathways-run")
                        .small()
                        .primary()
                        .label(run_label)
                        .disabled(busy || blocked.is_some())
                        .on_click(cx.listener(move |this, _, _, cx| run(this, cx))),
                ),
            )
    }

    pub(super) fn render_pathway_choices(&self, cx: &mut Context<Self>) -> Div {
        let p = *Palette::get(cx);
        let Some(q) = &self.quick else {
            return div();
        };
        let chosen = &q.card.enrichment;
        let mut methods = h_flex().flex_wrap().gap(px(look::GAP_4));
        for (ix, method) in METHODS.into_iter().enumerate() {
            let button = Button::new(("pathways-method", ix))
                .small()
                .label(choices::method_label(method));
            methods = methods.child(
                (if chosen.method == method {
                    button.primary()
                } else {
                    button
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.quick_set_enrichment(|c| c.method = method, cx)
                })),
            );
        }
        let mut sets = h_flex().flex_wrap().gap(px(look::GAP_4));
        for (ix, set) in QuickGeneSets::ALL.into_iter().enumerate() {
            let button = Button::new(("pathways-sets", ix))
                .small()
                .label(choices::sets_label(set));
            sets = sets.child(
                (if chosen.sets == set {
                    button.primary()
                } else {
                    button
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if set == QuickGeneSets::Gmt {
                        this.quick_choose_gmt(cx);
                    } else {
                        this.quick_set_enrichment(|c| c.sets = set, cx);
                    }
                })),
            );
        }
        let mut body = v_flex()
            .gap(px(look::GAP_6))
            .child(note(&p, choices::method_explanation(chosen.method)))
            .child(heading("Method", &p))
            .child(methods)
            .children(choices::method_note(chosen.method).map(|text| note(&p, text)))
            .child(heading("Gene sets", &p))
            .child(sets)
            .children(
                choices::sets_notes(chosen)
                    .into_iter()
                    .map(|text| note(&p, text)),
            );
        if chosen.sets == QuickGeneSets::Gmt {
            body = body.child(
                h_flex().child(
                    Button::new("pathways-gmt")
                        .small()
                        .label(if chosen.gmt.is_some() {
                            "Choose Another File…"
                        } else {
                            "Choose a File…"
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.quick_choose_gmt(cx))),
                ),
            );
        }
        let sizes = choices::sizes_apply(chosen);
        let merge = choices::simplify_applies(chosen);
        body = body.child(heading("Cutoffs", &p));
        if let Some(inputs) = &q.inputs {
            let words = |text: &'static str| {
                div()
                    .flex_none()
                    .text_color(if sizes { p.text } else { p.muted })
                    .child(text)
            };
            body = body
                .child(
                    h_flex()
                        .gap(px(look::GAP_4))
                        .child(div().flex_none().child("Terms with an adjusted p below"))
                        .child(
                            div()
                                .w(px(look::GUIDE_NUMBER_FIELD))
                                .child(Input::new(&inputs.term_padj).small()),
                        ),
                )
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap(px(look::GAP_4))
                        .child(words("Gene sets of"))
                        .child(
                            div()
                                .w(px(look::GUIDE_NUMBER_FIELD))
                                .child(Input::new(&inputs.min_size).small().disabled(!sizes)),
                        )
                        .child(words("to"))
                        .child(
                            div()
                                .w(px(look::GUIDE_NUMBER_FIELD))
                                .child(Input::new(&inputs.max_size).small().disabled(!sizes)),
                        )
                        .child(words("genes")),
                );
        }
        body.when(!sizes, |d| {
            d.child(note(
                &p,
                "g:Profiler doesn't take gene set sizes: it tests gene sets of every size.",
            ))
        })
        .child(
            Checkbox::new("pathways-merge")
                .label("Merge similar GO terms")
                .checked(chosen.simplify && merge)
                .disabled(!merge)
                .on_click(cx.listener(|this, yes: &bool, _, cx| {
                    let yes = *yes;
                    this.quick_set_enrichment(|c| c.simplify = yes, cx);
                })),
        )
        .when(!merge, |d| {
            d.child(note(
                &p,
                "Merging similar terms is for over-representation with clusterProfiler on GO.",
            ))
        })
    }

    /// Each result `(what it is, its settings)` with its plots a click
    /// away: they draw again from `results/<object>.rds` after a restart.
    pub(super) fn render_pathway_plots(
        &self,
        results: Vec<(String, QuickEnrichSettings)>,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let q = self.quick.as_ref()?;
        if results.is_empty() {
            return None;
        }
        let busy = q.busy.is_some() || q.loaded_in.is_none();
        Some(
            v_flex()
                .gap(px(look::GAP_6))
                .children(results.iter().enumerate().map(|(ix, (label, settings))| {
                    v_flex()
                        .items_start()
                        .gap(px(look::GAP_4))
                        .child(label.clone())
                        .child(self.render_pathway_plot_buttons(ix, settings, busy, cx))
                })),
        )
    }

    pub(super) fn render_pathway_plot_buttons(
        &self,
        index: usize,
        settings: &QuickEnrichSettings,
        busy: bool,
        cx: &Context<Self>,
    ) -> Div {
        h_flex().flex_wrap().gap(px(look::GAP_6)).children(
            choices::result_plots(settings.choices.method)
                .iter()
                .map(|&plot| {
                    let settings = settings.clone();
                    Button::new(format!("pathways-plot-{index}-{plot:?}"))
                        .small()
                        .label(choices::plot_button(plot))
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.quick_draw_enrichment(plot, &settings, cx);
                            this.guide_show_plots(cx);
                        }))
                }),
        )
    }
}
