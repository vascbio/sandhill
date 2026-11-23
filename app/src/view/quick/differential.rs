use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::radio::Radio;
use sandhill_proto::{
    GuidedCheck, GuidedOutcome, GuidedStepId, QuickCardTable, QuickDeMethod, QuickFactor, QuickFrom,
};

use super::guided::check_line;
use super::*;
use crate::quick::{
    Quick, differential as de,
    samples::{self, SampleEdit},
};

fn update<T: Clone + 'static>(
    id: &'static str,
    items: impl IntoIterator<Item = (String, bool, T)>,
    set: fn(&mut Quick, T),
    cx: &mut Context<Workbench>,
) -> Div {
    h_flex()
        .flex_wrap()
        .gap(px(look::GAP_4))
        .children(
            items
                .into_iter()
                .enumerate()
                .map(|(ix, (label, selected, value))| {
                    let button = Button::new((id, ix)).small().label(label);
                    (if selected { button.primary() } else { button }).on_click(cx.listener(
                        move |this, _, _, cx| {
                            if let Some(quick) = &mut this.quick {
                                set(quick, value.clone());
                                cx.notify();
                            }
                        },
                    ))
                }),
        )
}

pub(super) fn note(p: &Palette, text: impl Into<SharedString>) -> Div {
    div().text_color(p.muted).child(text.into())
}

const MIN_GUIDED_SAMPLE_ROWS: usize = 3;
const VISIBLE_EXPLORED_SAMPLE_ROWS: usize = 12;

type SampleRow<'a> = (&'a str, Option<(u64, u64)>);

fn sample_cell(width: f32) -> Div {
    div().w(px(width)).flex_none().pr(px(look::GAP_6))
}

fn sample_label() -> Div {
    div().overflow_hidden().whitespace_nowrap().text_ellipsis()
}

fn sample_count(count: usize) -> String {
    if count == 1 {
        "1 sample".into()
    } else {
        format!("{count} samples")
    }
}

fn sample_card(title: impl IntoElement, p: &Palette) -> Div {
    v_flex()
        .items_start()
        .gap(px(look::GAP_4))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border_1()
        .border_color(p.line)
        .bg(p.ink(look::ROW_HOVER))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
}

pub(super) fn sample_checks(checks: &[GuidedCheck], p: &Palette) -> Div {
    v_flex().gap(px(look::GAP_4)).children(
        checks
            .iter()
            .filter(|check| check.outcome != GuidedOutcome::Pass)
            .chain(
                checks
                    .iter()
                    .filter(|check| check.outcome == GuidedOutcome::Pass),
            )
            .map(|check| {
                check_line(check, p).when(check.outcome != GuidedOutcome::Pass, |line| {
                    let color = if check.outcome == GuidedOutcome::Fail {
                        p.err
                    } else {
                        p.warn
                    };
                    line.rounded(px(look::CONTROL_RADIUS))
                        .p(px(look::GAP_6))
                        .bg(color.opacity(look::ROW_HOVER / 100.))
                })
            }),
    )
}

fn sample_menu_edit(
    label: &'static str,
    owner: &WeakEntity<Workbench>,
    edit: impl Fn() -> Edit + 'static,
) -> PopupMenuItem {
    let owner = owner.clone();
    PopupMenuItem::new(label).on_click(move |_, _, cx| {
        let _ = owner.update(cx, |this, cx| this.quick_edit(edit(), cx));
    })
}

impl Workbench {
    pub(super) fn guided_samples_problem(&self, q: &Quick, single_cell: bool) -> Option<String> {
        if q.links.locating.is_some() {
            return Some("Looking for the input files...".into());
        }
        if q.links.has_missing() {
            return Some("Find the missing input files first.".into());
        }
        if q.not_ready {
            return Some("Set up R first.".into());
        }
        if let Some(busy) = &q.busy {
            return Some(busy.clone());
        }
        if q.sc.sheet_loading {
            return Some("Reading the sample sheet...".into());
        }
        if q.loaded_in.is_none() {
            return Some("Waiting for R...".into());
        }
        let checks = if single_cell {
            self.sc_sample_checks()
        } else {
            self.guided_sample_checks()
        };
        if checks.is_empty() {
            return Some(if single_cell {
                "Read the Cell Ranger samples first.".into()
            } else {
                "Waiting for the count table...".into()
            });
        }
        checks
            .into_iter()
            .find(|check| check.outcome == GuidedOutcome::Fail)
            .map(|check| check.text)
    }

    pub(super) fn render_bulk_samples(
        &self,
        q: &Quick,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(table) = self.guided_counts() else {
            return if q.links.has_missing() {
                div()
            } else {
                note(p, "Reading the count table...")
            };
        };
        let checks = self.guided_sample_checks();
        let names = table
            .samples
            .as_ref()
            .and_then(Known::usable)
            .map_or(&[][..], Vec::as_slice);
        v_flex()
            .flex_auto()
            .gap(px(look::GAP_6))
            .children((!checks.is_empty()).then(|| sample_checks(&checks, p).flex_none()))
            .child(self.render_guided_samples(
                names.iter().map(|name| (name.as_str(), None)),
                Some(table),
                window,
                cx,
            ))
    }

    pub(super) fn render_guided_samples<'a>(
        &self,
        rows: impl ExactSizeIterator<Item = SampleRow<'a>> + Clone,
        counts: Option<&QuickCardTable>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(q) = &self.quick else { return div() };
        let p = *Palette::get(cx);
        let busy = q.busy.is_some()
            || q.loaded_in.is_none()
            || q.links.locating.is_some()
            || q.sc.sheet_loading;
        let row_count = rows.len();
        let left_out = samples::left_out(q);
        let summary = if counts.is_some() && !left_out.is_empty() {
            let kept = rows
                .clone()
                .filter(|(sample, _)| !left_out.iter().any(|left| left.sample == *sample))
                .count();
            format!("{kept} of {row_count} samples kept")
        } else {
            samples::summary(q, rows.clone().map(|(sample, _)| sample))
        };
        let assignments = Button::new("guided-open-samples-table")
            .small()
            .label("Open as Table")
            .disabled(busy || row_count == 0 || self.guided_samples_session().is_none())
            .on_click(cx.listener(|this, _, _, cx| this.guided_open_samples_table(cx)));
        let card_width = look::row() * 7.;
        let editor_width = self.editor_width(window);
        let step_width = editor_width
            - 2. * look::PANE_PAD_X
            - if guide_narrow(editor_width) {
                0.
            } else {
                look::GUIDE_RAIL
            };
        let stacked = step_width < look::row() * 11. + card_width + look::GAP_8;
        let cards = v_flex()
            .w(px(card_width))
            .max_w_full()
            .flex_none()
            .self_start()
            .gap(px(look::GAP_8))
            .child(Self::sample_sheet_card(q, busy, &p, cx))
            .children(
                counts
                    .and_then(|table| self.symbols_line(table, false, &p, cx))
                    .map(|symbols| sample_card("Gene symbols", &p).child(symbols)),
            )
            .child(
                sample_card("View assignments", &p)
                    .child(note(&p, "Open the sample data frame in the Data Explorer."))
                    .child(assignments),
            );
        let layout = if stacked {
            v_flex()
        } else {
            h_flex().items_stretch()
        };
        v_flex()
            .flex_auto()
            .gap(px(look::GAP_6))
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(summary),
            )
            .child(
                layout
                    .flex_auto()
                    .gap(px(look::GAP_8))
                    .child(Self::sample_table(
                        q,
                        rows,
                        counts.is_none(),
                        busy,
                        Some(window),
                        cx,
                    ))
                    .child(cards),
            )
    }

    pub(super) fn render_sample_factors(
        &self,
        table: &QuickCardTable,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(q) = &self.quick else {
            return div().into_any_element();
        };
        let p = *Palette::get(cx);
        let names = table
            .samples
            .as_ref()
            .and_then(Known::usable)
            .map_or(&[][..], Vec::as_slice);
        let rows = names.iter().map(|sample| (sample.as_str(), None));
        let busy = q.busy.is_some() || q.loaded_in.is_none();
        h_flex()
            .items_start()
            .flex_wrap()
            .gap(px(look::GAP_8))
            .child(Self::sample_table(q, rows, false, busy, None, cx))
            .child(
                div()
                    .w(px(look::row() * 7.))
                    .max_w_full()
                    .child(Self::sample_sheet_card(q, busy, &p, cx)),
            )
            .into_any_element()
    }

    fn sample_table<'a>(
        q: &Quick,
        rows: impl ExactSizeIterator<Item = SampleRow<'a>> + Clone,
        single_cell: bool,
        busy: bool,
        window: Option<&Window>,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = *Palette::get(cx);
        let factors = quick::factors(&q.card);
        let elastic = window.is_some();
        let min_width = look::row() * 11.;
        let owner = cx.entity().downgrade();
        let row_count = rows.len();
        let show_keep = elastic && !single_cell;
        let left_out = samples::left_out(q);
        let kept = |sample: &str| !show_keep || !left_out.iter().any(|left| left.sample == sample);
        let keep_count = rows.clone().filter(|(sample, _)| kept(sample)).count();
        let mut sample_w = look::row() * 3.;
        let mut factor_min = look::row() * 3.5;
        let measure = window.map(|window| {
            let regular = window.text_style();
            let mut bold = regular.clone();
            bold.font_weight = FontWeight::SEMIBOLD;
            move |label: &str, bold_text: bool, size: Pixels| {
                let style = if bold_text { &bold } else { &regular };
                label
                    .split('\n')
                    .map(|line| {
                        f32::from(
                            window
                                .text_system()
                                .layout_line(line, size, &[style.to_run(line.len())], None)
                                .width,
                        )
                    })
                    .fold(0., f32::max)
                    .ceil()
            }
        });
        // Leave space for the Kit button's padding and caret as well as the cell gap.
        let chooser_chrome = look::row() + look::ICON_LARGE + look::GAP_6;
        if let Some(measure) = &measure {
            let size = px(look::small());
            let widest_name = rows
                .clone()
                .map(|(name, _)| measure(name, false, size))
                .fold(measure("Sample", true, size), f32::max);
            sample_w = sample_w.max(widest_name + look::GAP_6);
            factor_min =
                factor_min.max(measure("Unassigned", false, px(look::chrome())) + chooser_chrome);
        } else {
            sample_w = look::row() * 4.5;
        }
        let columns: Vec<_> = factors
            .iter()
            .map(|factor| {
                let width = measure.as_ref().map_or(factor_min, |measure| {
                    let size = px(look::chrome());
                    let widest = factor
                        .levels
                        .iter()
                        .map(|level| measure(level, false, size))
                        .fold(measure(&factor.name, true, size), f32::max);
                    factor_min.max(widest + chooser_chrome)
                });
                (
                    width,
                    SharedString::from(factor.name.clone()),
                    samples::assignments(factor),
                )
            })
            .collect();
        let keep_w = look::row() * 2.5;
        let metric_w = look::row() * 2.;
        let add_w = look::row() * 3.5;
        let inset = look::GAP_8;
        let width = sample_w
            + if show_keep { keep_w } else { 0. }
            + columns.iter().map(|(width, _, _)| width).sum::<f32>()
            + add_w
            + inset * 2.
            + if single_cell { metric_w * 2. } else { 0. };
        let row = || {
            h_flex()
                .h(px(look::row()))
                .flex_shrink_0()
                .px(px(inset))
                .border_b_1()
                .border_color(p.line)
        };
        let header = row()
            .bg(p.ink(look::ROW_HOVER))
            .font_weight(FontWeight::SEMIBOLD)
            .children(show_keep.then(|| {
                sample_cell(keep_w).child(
                    Checkbox::new("quick-keep-all-samples")
                        .small()
                        .label("Keep")
                        .accessibility_label("Keep all samples")
                        .checked(keep_count == row_count && row_count > 0)
                        .indeterminate(keep_count > 0 && keep_count < row_count)
                        .disabled(busy || row_count == 0)
                        .on_click(cx.listener(|this, keep: &bool, window, cx| {
                            if let Some(names) = this
                                .guided_counts()
                                .and_then(|table| table.samples.as_ref())
                                .and_then(Known::usable)
                                .cloned()
                            {
                                this.quick_keep_samples(names, *keep, window, cx);
                            }
                        })),
                )
            }))
            .child(sample_cell(sample_w).child("Sample"))
            .children(factors.iter().zip(&columns).enumerate().map(
                |(ix, (factor, (width, _, _)))| {
                    sample_cell(*width)
                        .child(Self::sample_factor_menu(factor, ix, *width, busy, cx))
                },
            ))
            .children(single_cell.then(|| sample_cell(metric_w).child("Cells")))
            .children(single_cell.then(|| sample_cell(metric_w).child("Genes")))
            .child(
                sample_cell(add_w)
                    .child(Self::add_sample_factor_menu(busy || q.inputs.is_none(), cx)),
            );
        let list = look::inner_scroll(
            div()
                .id("guided-sample-list")
                .when(elastic, |list| list.flex_1().min_h_0())
                .when(!elastic, |list| {
                    list.max_h(px(look::row() * VISIBLE_EXPLORED_SAMPLE_ROWS as f32))
                })
                .flex()
                .flex_col(),
            &q.sample_scroll,
        )
        .children(rows.clone().enumerate().map(|(ix, (sample, metrics))| {
            let key: SharedString = sample.to_owned().into();
            let is_kept = kept(sample);
            row()
                .id(("sample-row", ix))
                .when(ix % 2 == 1, |row| row.bg(p.ink(look::ROW_HOVER / 2.)))
                .when(!is_kept, |row| row.text_color(p.muted))
                .children(show_keep.then(|| {
                    let key = key.clone();
                    sample_cell(keep_w).child(
                        Checkbox::new(("quick-keep-sample", ix))
                            .small()
                            .accessibility_label(format!("Keep {sample}"))
                            .checked(is_kept)
                            .disabled(busy)
                            .on_click(cx.listener(move |this, keep: &bool, window, cx| {
                                this.quick_keep_samples(vec![key.to_string()], *keep, window, cx);
                            })),
                    )
                }))
                .child(sample_cell(sample_w).child(sample_label().child(key.clone())))
                .children(columns.iter().enumerate().map(
                    |(column, (factor_w, factor, assigned))| {
                        let factor = factor.clone();
                        let current = assigned.get(sample).copied();
                        sample_cell(*factor_w).child(
                            Button::new(("quick-factor-sample", column))
                                .small()
                                .label(current.unwrap_or("Unassigned").to_owned())
                                .max_w(px(*factor_w - look::GAP_6))
                                .dropdown_caret(true)
                                .disabled(busy || !is_kept)
                                .dropdown_menu_with_anchor(Anchor::TopLeft, {
                                    let owner = owner.clone();
                                    let key = key.clone();
                                    move |menu, _, cx| {
                                        let levels = owner
                                            .upgrade()
                                            .and_then(|owner| {
                                                let q = owner.read(cx).quick.as_ref()?;
                                                quick::factors(&q.card)
                                                    .iter()
                                                    .find(|f| f.name == factor.as_ref())
                                                    .map(|f| f.levels.as_slice())
                                            })
                                            .unwrap_or_default();
                                        levels
                                            .iter()
                                            .map(|level| (level.as_str(), Some(level.clone())))
                                            .chain([("Unassigned", None)])
                                            .fold(menu, |menu, (label, level)| {
                                                let (owner, factor, key) =
                                                    (owner.clone(), factor.clone(), key.clone());
                                                menu.item(
                                                    PopupMenuItem::new(label.to_owned()).on_click(
                                                        move |_, _, cx| {
                                                            let _ = owner.update(cx, |this, cx| {
                                                                this.quick_edit(
                                                                    Edit::Group(
                                                                        factor.to_string(),
                                                                        key.to_string(),
                                                                        level.clone(),
                                                                    ),
                                                                    cx,
                                                                );
                                                            });
                                                        },
                                                    ),
                                                )
                                            })
                                    }
                                }),
                        )
                    },
                ))
                .children(
                    metrics
                        .into_iter()
                        .flat_map(|(cells, genes)| [cells, genes])
                        .map(|n| {
                            sample_cell(metric_w)
                                .child(sample_label().child(quick::guided::count(n)))
                        }),
                )
        }));
        let viewport = div()
            .id("guide-samples-table")
            .min_w_0()
            .when(elastic, |viewport| {
                // Keep a few rows usable in a short window; the outer step can scroll.
                let table_height = |rows| px(look::row() * (1 + rows) as f32 + 2.);
                let minimum = table_height(row_count.min(MIN_GUIDED_SAMPLE_ROWS));
                viewport
                    .flex_auto()
                    .h(minimum)
                    .min_h(minimum)
                    .max_h(table_height(row_count))
            })
            .overflow_x_scroll()
            .rounded(px(look::CONTROL_RADIUS))
            .border_1()
            .border_color(p.line)
            .child(
                v_flex()
                    .w(px(width))
                    .when(elastic, |table| table.h_full())
                    .child(header)
                    .child(list),
            );
        v_flex()
            .when(elastic, |table| table.flex_auto().min_w_0())
            .when(!elastic, |table| {
                table.flex_1().min_w(px(width.min(min_width)))
            })
            .max_w(px(width + 2.))
            .gap(px(look::GAP_6))
            .child(viewport)
            .children(
                Self::sample_factor_field(
                    q,
                    rows.filter_map(|(sample, _)| kept(sample).then_some(sample)),
                    busy,
                    cx,
                )
                .map(|field| field.flex_none()),
            )
    }

    fn add_sample_factor_menu(disabled: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.entity().downgrade();
        Button::new("quick-add-factor")
            .small()
            .label("+ Factor")
            .dropdown_caret(true)
            .disabled(disabled)
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |mut menu, _, cx| {
                let mut has_columns = false;
                if let Some(entity) = owner.upgrade()
                    && let Some(q) = &entity.read(cx).quick
                {
                    for (sheet, key) in quick::sheet_columns(q) {
                        for name in samples::sheet_factor_columns(&sheet.columns, &key, &q.card) {
                            let (owner, table, key, column) = (
                                owner.clone(),
                                sheet.name.clone(),
                                key.clone(),
                                name.to_owned(),
                            );
                            menu = menu.item(PopupMenuItem::new(column.clone()).on_click(
                                move |_, _, cx| {
                                    let _ = owner.update(cx, |this, cx| {
                                        this.quick_add_sheet_factor(
                                            table.clone(),
                                            key.clone(),
                                            column.clone(),
                                            cx,
                                        )
                                    });
                                },
                            ));
                            has_columns = true;
                        }
                    }
                }
                if has_columns {
                    menu = menu.separator();
                }
                let combine = owner.clone();
                let new = owner.clone();
                menu.item(
                    PopupMenuItem::new("Combine Factors…").on_click(move |_, window, cx| {
                        let _ = combine.update(cx, |this, cx| {
                            if let Some(q) = &this.quick {
                                let choices = samples::factor_choices(q);
                                this.show_sample_edit(SampleEdit::Combine(choices), window, cx);
                            }
                        });
                    }),
                )
                .item(
                    PopupMenuItem::new("New Factor…").on_click(move |_, window, cx| {
                        let _ = new.update(cx, |this, cx| {
                            this.show_sample_edit(SampleEdit::AddFactor, window, cx)
                        });
                    }),
                )
            })
    }

    fn sample_factor_menu(
        factor: &QuickFactor,
        column: usize,
        width: f32,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let owner = cx.entity().downgrade();
        let name: SharedString = factor.name.clone().into();
        Button::new(("quick-factor-menu", column))
            .small()
            .ghost()
            .label(name.clone())
            .max_w(px(width - look::GAP_6))
            .dropdown_caret(true)
            .disabled(busy)
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, _| {
                let field = |label, edit: fn(String) -> SampleEdit| {
                    let (owner, name) = (owner.clone(), name.clone());
                    PopupMenuItem::new(label).on_click(move |_, window, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            this.show_sample_edit(edit(name.to_string()), window, cx)
                        });
                    })
                };
                let remove = name.clone();
                menu.item(field("Rename…", SampleEdit::RenameFactor))
                    .item(field("Levels…", SampleEdit::Levels))
                    .separator()
                    .item(sample_menu_edit("Remove Factor", &owner, move || {
                        Edit::RemoveFactor(remove.to_string())
                    }))
            })
    }

    fn quick_keep_samples(
        &mut self,
        samples: Vec<String>,
        keep: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.quick_finish_sample_reason(cx);
        let excluded = self.guided_set_samples_kept(samples, keep, cx);
        if !excluded.is_empty() {
            self.show_sample_edit(SampleEdit::Reason(excluded), window, cx);
        }
        cx.notify();
    }

    pub(super) fn show_sample_edit(
        &mut self,
        edit: SampleEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.quick_finish_sample_reason(cx);
        let Some(q) = &mut self.quick else { return };
        if edit.label().is_some() || matches!(edit, SampleEdit::Reason(_)) {
            let Some(input) = q.inputs.as_ref().map(|inputs| inputs.factor.clone()) else {
                return;
            };
            let start = match &edit {
                SampleEdit::RenameFactor(name) => name.as_str(),
                _ => "",
            };
            input.update(cx, |input, cx| {
                input.set_value(start.to_owned(), window, cx)
            });
            window.defer(cx, move |window, cx| {
                input.update(cx, |input, cx| input.focus(window, cx))
            });
        }
        q.sample_edit = Some(edit);
        cx.notify();
    }

    fn sample_factor_field<'a>(
        q: &Quick,
        kept: impl Iterator<Item = &'a str>,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let edit = q.sample_edit.as_ref()?;
        let p = *Palette::get(cx);
        Some(match edit {
            SampleEdit::Levels(name) | SampleEdit::AddLevel(name) => {
                let factor = quick::factors(&q.card).iter().find(|f| f.name == *name)?;
                let header = h_flex()
                    .flex_wrap()
                    .gap(px(look::GAP_6))
                    .child(format!("Levels of {name}"))
                    .child(Self::sample_panel_done(busy, cx));
                let counts = samples::level_counts(factor, kept);
                let len = factor.levels.len();
                let factor_name = SharedString::from(name.clone());
                let panel = sample_card(header, &p)
                    .w_full()
                    .children(factor.levels.iter().enumerate().map(|(index, level)| {
                        let count = counts.get(level.as_str()).copied().unwrap_or(0);
                        let unused = count == 0
                            && !factor.assignments.iter().any(|(_, value)| value == level);
                        let name = factor_name.clone();
                        let move_level = |arrow, label, to, at_end| {
                            let name = name.clone();
                            Button::new(arrow)
                                .small()
                                .label(arrow)
                                .accessibility_label(label)
                                .tooltip(label)
                                .disabled(busy || at_end)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.quick_edit(Edit::MoveLevel(name.to_string(), index, to), cx);
                                }))
                        };
                        let up = move_level("↑", "Move up", index.saturating_sub(1), index == 0);
                        let down = move_level("↓", "Move down", index + 1, index + 1 == len);
                        let reference = name.clone();
                        h_flex()
                            .id(("quick-level-row", index))
                            .w_full()
                            .gap(px(look::GAP_6))
                            .child(
                                Radio::new("quick-level-reference")
                                    .small()
                                    .checked(index == 0)
                                    .accessibility_label(format!("Use {level} as the reference"))
                                    .disabled(busy)
                                    .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                        if *checked && index != 0 {
                                            this.quick_edit(
                                                Edit::ReferenceLevel(reference.to_string(), index),
                                                cx,
                                            );
                                        }
                                    })),
                            )
                            .child(div().flex_1().min_w_0().child(level.clone()))
                            .children((index == 0).then(|| {
                                note(&p, "Reference")
                                    .rounded_full()
                                    .bg(p.ink(look::ROW_HOVER))
                                    .px(px(look::GAP_6))
                                    .text_size(px(look::tiny()))
                            }))
                            .child(note(&p, sample_count(count)))
                            .child(up)
                            .child(down)
                            .children(unused.then(|| {
                                Button::new("quick-remove-level")
                                    .small()
                                    .label("Remove")
                                    .disabled(busy)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.quick_edit(Edit::RemoveLevel(name.to_string(), index), cx);
                                    }))
                            }))
                    }))
                    .child(note(
                        &p,
                        "The reference is the group the others are compared with: a positive fold change means higher than in the reference. The order is the order in plots.",
                    ));
                if let SampleEdit::AddLevel(_) = edit {
                    panel.child(Self::sample_name_field(q, edit, busy, cx)?)
                } else {
                    let name = name.clone();
                    panel.child(
                        Button::new("quick-add-level")
                            .small()
                            .label("Add Level…")
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.show_sample_edit(
                                    SampleEdit::AddLevel(name.clone()),
                                    window,
                                    cx,
                                )
                            })),
                    )
                }
            }
            SampleEdit::Combine(choices) => {
                let combined = samples::combined_factor(&q.card, choices);
                let available = combined.as_ref().is_some_and(|factor| {
                    quick::factors(&q.card)
                        .iter()
                        .all(|other| other.name != factor.name)
                });
                let header = h_flex()
                    .flex_wrap()
                    .gap(px(look::GAP_6))
                    .child("Combine factors")
                    .child(Self::sample_panel_done(busy, cx));
                sample_card(header, &p)
                    .w_full()
                    .child(h_flex().flex_wrap().gap(px(look::GAP_8)).children(
                        choices.iter().enumerate().map(|(index, choice)| {
                            Checkbox::new(("quick-combine-factor", index))
                                .small()
                                .label(choice.name().to_owned())
                                .checked(choice.selected)
                                .disabled(busy)
                                .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                    this.quick_toggle_combine_factor(index, *checked, cx);
                                }))
                        }),
                    ))
                    .children(combined.map(|factor| {
                        let counts = samples::level_counts(&factor, kept);
                        v_flex()
                            .gap(px(look::GAP_4))
                            .child(format!("Makes {} groups:", factor.levels.len()))
                            .children(factor.levels.iter().map(|level| {
                                let count = counts.get(level.as_str()).copied().unwrap_or(0);
                                h_flex()
                                    .flex_wrap()
                                    .gap(px(look::GAP_4))
                                    .child(level.clone())
                                    .child(
                                        div()
                                            .when(count == 1, |label| label.text_color(p.muted))
                                            .child(format!("({})", sample_count(count))),
                                    )
                            }))
                    }))
                    .child(
                        Button::new("quick-add-combined-factor")
                            .small()
                            .primary()
                            .label("Add Factor")
                            .disabled(busy || !available)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(q) = &mut this.quick
                                    && let Some(SampleEdit::Combine(choices)) = q.sample_edit.take()
                                {
                                    this.quick_edit(Edit::CombineFactors(choices), cx);
                                }
                            })),
                    )
            }
            SampleEdit::Reason(samples) => {
                let input = &q.inputs.as_ref()?.factor;
                let title = if let [sample] = samples.as_slice() {
                    format!("Leave out {sample}")
                } else {
                    format!("Leave out {} samples", samples.len())
                };
                sample_card(title, &p)
                    .w_full()
                    .child(note(&p, "Why leave it out? The report gives the reason."))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap(px(look::GAP_6))
                            .child(
                                div()
                                    .w(px(look::GUIDE_FORM_FIELD))
                                    .max_w_full()
                                    .child(Input::new(input).small().disabled(busy)),
                            )
                            .child(Self::sample_panel_done(busy, cx)),
                    )
            }
            _ => Self::sample_name_field(q, edit, busy, cx)?,
        })
    }

    fn sample_panel_done(busy: bool, cx: &mut Context<Self>) -> Button {
        Button::new("quick-sample-panel-done")
            .small()
            .label("Done")
            .disabled(busy)
            .on_click(cx.listener(|this, _, _, cx| {
                this.quick_finish_sample_reason(cx);
                if let Some(q) = &mut this.quick {
                    q.sample_edit = None;
                    cx.notify();
                }
            }))
    }

    fn sample_name_field(
        q: &Quick,
        edit: &SampleEdit,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let input = q.inputs.as_ref()?.factor.clone();
        let label = edit.label()?;
        let valid = edit.valid(&q.card, input.read(cx).value().trim());
        let p = *Palette::get(cx);
        Some(
            v_flex()
                .items_start()
                .gap(px(look::GAP_4))
                .children(match edit {
                    SampleEdit::RenameFactor(name) => Some(note(&p, format!("{label}: {name}"))),
                    _ => None,
                })
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap(px(look::GAP_4))
                        .child(
                            div()
                                .w(px(look::row() * 5.))
                                .child(Input::new(&input).small().disabled(busy)),
                        )
                        .child(
                            Button::new("quick-save-factor-edit")
                                .small()
                                .label(label)
                                .disabled(busy || !valid)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let Some(q) = &mut this.quick else { return };
                                    let value = input.read(cx).value();
                                    let name = value.trim();
                                    if q.sample_edit
                                        .as_ref()
                                        .is_some_and(|edit| edit.valid(&q.card, name))
                                        && let Some(edit) = q.sample_edit.take()
                                    {
                                        if let SampleEdit::AddLevel(factor) = &edit {
                                            q.sample_edit =
                                                Some(SampleEdit::Levels(factor.clone()));
                                        }
                                        if let Some(edit) = edit.into_edit(name.to_owned()) {
                                            this.quick_edit(edit, cx);
                                        }
                                    }
                                })),
                        )
                        .child(
                            Button::new("quick-cancel-factor-edit")
                                .small()
                                .label("Cancel")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(q) = &mut this.quick {
                                        q.sample_edit = match q.sample_edit.take() {
                                            Some(SampleEdit::AddLevel(factor)) => {
                                                Some(SampleEdit::Levels(factor))
                                            }
                                            _ => None,
                                        };
                                        cx.notify();
                                    }
                                })),
                        ),
                ),
        )
    }

    fn sample_sheet_card(q: &Quick, busy: bool, p: &Palette, cx: &mut Context<Self>) -> Div {
        let sheets = quick::sheet_columns(q);
        sample_card("Sample sheet", p)
            .children(
                sheets
                    .is_empty()
                    .then(|| note(p, "No sample sheet loaded.")),
            )
            .children(sheets.into_iter().enumerate().map(|(ix, (sheet, key))| {
                let file = crate::panes::files::base_name(&sheet.file).to_owned();
                let name = sheet.name.clone();
                v_flex()
                    .min_w_0()
                    .max_w_full()
                    .items_start()
                    .gap(px(look::GAP_4))
                    .child(
                        h_flex()
                            .min_w_0()
                            .max_w_full()
                            .gap(px(look::GAP_4))
                            .child(icon("table").size(px(look::ICON_SMALL)))
                            .child(sample_label().min_w_0().child(file)),
                    )
                    .child(
                        Button::new(("quick-factor-sheet", ix))
                            .small()
                            .label("Take Factors From It")
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.quick_factors_from(
                                    name.clone(),
                                    key.clone(),
                                    QuickFrom::Told,
                                    cx,
                                )
                            })),
                    )
            }))
            .child(
                Button::new("quick-import-sheet")
                    .small()
                    .label("Import a Sample Sheet...")
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| this.quick_import_sheet(cx))),
            )
    }

    pub(super) fn render_colour_choice(
        &self,
        table: &QuickCardTable,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let q = self.quick.as_ref()?;
        let samples = table.samples.as_ref()?.usable()?;
        let p = *Palette::get(cx);
        let choices: Vec<_> = quick::factors(&q.card)
            .iter()
            .filter(|f| f.assignments.iter().any(|(s, _)| samples.contains(s)))
            .collect();
        if choices.len() <= 1 {
            return None;
        }
        let chosen = quick::colour_factor(&q.card, table, q.colour_by.as_deref());
        Some(
            v_flex()
                .gap(px(look::GAP_4))
                .child(note(&p, "Colour samples by"))
                .child(update(
                    "quick-plot-factor",
                    choices.into_iter().map(|f| {
                        (
                            f.name.clone(),
                            chosen.is_some_and(|c| c.name == f.name),
                            Some(f.name.clone()),
                        )
                    }),
                    |q, choice| q.colour_by = choice,
                    cx,
                )),
        )
    }

    pub(super) fn render_find_changed_genes(
        &self,
        table: &QuickCardTable,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(q) = &self.quick else {
            return div().into_any_element();
        };
        let p = *Palette::get(cx);
        let form = &q.de;
        let mut body = v_flex().items_start().gap(px(look::GAP_6));
        if !q.show_differential {
            return body
                .child(
                    Button::new("quick-open-de")
                        .small()
                        .label("Set Up a Comparison…")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(q) = &mut this.quick {
                                q.show_differential = true;
                                cx.notify();
                            }
                        })),
                )
                .into_any_element();
        }
        body = body.when(q.analysis.is_none(), |d| {
            d.child(
                Button::new("quick-close-de")
                    .small()
                    .label("Hide Setup")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(q) = &mut this.quick {
                            q.show_differential = false;
                            cx.notify();
                        }
                    })),
            )
        });
        let choices = form.choices(&q.card, table);
        let (first, second) = form.chosen(&choices);
        let Some(first) = first else {
            let where_to = if q.analysis.is_some() {
                "Your samples"
            } else {
                "What we know"
            };
            return body.child(note(&p, format!("Add a sample factor with at least two levels in {where_to}. You can type levels or import a sample sheet.")))
                .child(Button::new("quick-de-set-factors").small().label("Edit Sample Factors")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.quick.as_ref().is_some_and(|q| q.analysis.is_some()) {
                            this.guided_open(GuidedStepId::Samples, cx);
                        } else if let Some(q) = &mut this.quick {
                            q.open = Some(Item::Groups);
                            cx.notify();
                        }
                    }))).into_any_element();
        };
        let busy = q.busy.is_some() || q.loaded_in.is_none();
        let batch_factor = form.batch_factor(&choices, Some(first), second);
        body = body.child(heading("Method", &p)).child(update(
            "quick-de-method",
            [
                QuickDeMethod::Deseq2,
                QuickDeMethod::Edger,
                QuickDeMethod::Limma,
            ]
            .into_iter()
            .map(|m| (m.label().into(), form.method == m, m)),
            |q, m| q.de.method = m,
            cx,
        ));
        body = match form.method {
            QuickDeMethod::Deseq2 => body.child(
                Checkbox::new("quick-de-shrink")
                    .label("Shrink fold changes with apeglm")
                    .checked(form.shrink)
                    .on_click(cx.listener(|this, yes: &bool, _, cx| {
                        if let Some(q) = &mut this.quick {
                            q.de.shrink = *yes;
                            cx.notify();
                        }
                    })),
            ),
            QuickDeMethod::Limma => body.child(
                Checkbox::new("quick-de-weights")
                    .label("Estimate sample quality weights")
                    .checked(form.quality_weights)
                    .on_click(cx.listener(|this, yes: &bool, _, cx| {
                        if let Some(q) = &mut this.quick {
                            q.de.quality_weights = *yes;
                            cx.notify();
                        }
                    })),
            ),
            QuickDeMethod::Edger => body,
        };
        body = body.child(heading("What do you want to find?", &p))
            .child(update("quick-de-form", [("Ready-made design".into(), !form.own, false), ("Write my own formula".into(), form.own, true)],
                |q, own| { q.de.own = own; q.de.effect = None; }, cx))
            .child(note(&p, "A Wald test compares two things and gives their fold change. An LRT asks if several terms matter together. Its p-value answers that wider question; you pick the comparison for the fold change. edgeR and limma use F-tests for the wider question."));

        let can_run;
        if form.own {
            let formula = self.quick_input(|i| &i.formula, cx);
            body = body.child(note(
                &p,
                format!(
                    "Use the sample factors: {}.",
                    quick::factors(&q.card)
                        .iter()
                        .map(|f| de::r_term(&f.name))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
            if let Some(inputs) = &q.inputs {
                body = body.child(
                    div()
                        .w(px(look::GUIDE_FORM_FIELD))
                        .max_w_full()
                        .child(Input::new(&inputs.formula).small()),
                );
            }
            body = body.child(update(
                "quick-de-test",
                [
                    (
                        de::test_label(form.method, false).into(),
                        !form.own_lrt,
                        false,
                    ),
                    (
                        de::test_label(form.method, true).to_string() + " (full vs reduced)",
                        form.own_lrt,
                        true,
                    ),
                ],
                |q, yes| q.de.own_lrt = yes,
                cx,
            ));
            if form.own_lrt {
                body = body.child(note(
                    &p,
                    "Reduced formula: leave out the terms you want to test.",
                ));
                if let Some(inputs) = &q.inputs {
                    body = body.child(
                        div()
                            .w(px(look::GUIDE_FORM_FIELD))
                            .max_w_full()
                            .child(Input::new(&inputs.reduced).small()),
                    );
                }
            }
            if form.batch.named()
                && matches!(form.batch, de::BatchChoice::Model | de::BatchChoice::Pairs)
                && !formula.trim().is_empty()
            {
                body = body.child(note(
                    &p,
                    format!(
                        "With batch: {}",
                        de::batch_formula(&formula, form.batch, batch_factor)
                    ),
                ));
            }
            body = body
                .child(heading(
                    if form.own_lrt {
                        "Fold change to show"
                    } else {
                        "Contrast to test"
                    },
                    &p,
                ))
                .child(update(
                    "quick-de-own-contrast",
                    [
                        ("Two levels".into(), !form.by_coefficient, false),
                        ("One coefficient".into(), form.by_coefficient, true),
                    ],
                    |q, coefficient| {
                        q.de.by_coefficient = coefficient;
                        q.de.effect = None;
                    },
                    cx,
                ));
            let effects = if form.by_coefficient {
                let request = form.coefficients_request(&q.card, table, &formula, batch_factor);
                let effects: Vec<_> = form
                    .coefficients_for(&request)
                    .iter()
                    .map(|name| de::Effect::coefficient(name))
                    .collect();
                body = body.child(
                    Button::new("quick-de-coefficients")
                        .small()
                        .label("List Coefficients from R")
                        .disabled(busy || formula.trim().is_empty() || request.is_none())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(request) = request.clone() {
                                this.quick_run_analysis(request, cx);
                            }
                        })),
                );
                effects
            } else {
                body = body.child(Self::de_factor_choice(
                    "quick-de-contrast-factor",
                    &choices,
                    first,
                    cx,
                ));
                de::all_pairs(first)
            };
            can_run = !effects.is_empty()
                && !formula.trim().is_empty()
                && (!form.own_lrt || !self.quick_input(|i| &i.reduced, cx).trim().is_empty());
            body = body.child(Self::de_effects(form, effects, cx));
        } else {
            body = body
                .child(note(&p, "First factor (genotype for two factors)"))
                .child(Self::de_factor_choice(
                    "quick-de-factor-first",
                    &choices,
                    first,
                    cx,
                ));
            if choices.len() > 1 {
                body = body
                    .child(note(&p, "Second factor, if needed (dose or treatment)"))
                    .child(update(
                        "quick-de-factor-second",
                        std::iter::once(("None".into(), second.is_none(), None)).chain(
                            choices.iter().filter(|f| f.name != first.name).map(|f| {
                                (
                                    f.name.clone(),
                                    second.is_some_and(|s| s.name == f.name),
                                    Some(f.name.clone()),
                                )
                            }),
                        ),
                        |q, name| {
                            q.de.second = name;
                            q.de.question = None;
                            q.de.effect = None;
                        },
                        cx,
                    ));
            }
            let designs = de::ready_designs(first, second, &q.card);
            let chosen = form.ready(&designs);
            for (ix, design) in designs.iter().enumerate() {
                let selected = chosen.is_some_and(|d| d.question == design.question);
                let question = design.question;
                let formula = de::batch_formula(&design.formula, form.batch, batch_factor);
                let reduced = design.reduced.as_ref().map_or_else(String::new, |r| {
                    format!(
                        " against {}",
                        de::batch_formula(r, form.batch, batch_factor)
                    )
                });
                let combined = design.combined.as_ref().map_or_else(String::new, |g| {
                    format!(" ({} joins {} and {})", g.name, g.first, g.second)
                });
                let button = Button::new(("quick-de-question", ix))
                    .small()
                    .label(design.title);
                body = body.child(
                    v_flex()
                        .gap(px(look::GAP_2))
                        .child((if selected { button.primary() } else { button }).on_click(
                            cx.listener(move |this, _, _, cx| {
                                if let Some(q) = &mut this.quick {
                                    q.de.question = Some(question);
                                    q.de.effect = None;
                                    cx.notify();
                                }
                            }),
                        ))
                        .child(note(
                            &p,
                            format!(
                                "{formula}{reduced}{combined}; {}",
                                de::test_label(form.method, design.reduced.is_some())
                            ),
                        ))
                        .child(note(&p, design.note)),
                );
            }
            can_run = chosen.is_some_and(|d| match d.effect_choice {
                de::EffectChoice::Pairs => d
                    .effects
                    .iter()
                    .enumerate()
                    .any(|(index, effect)| form.pair_checked(effect, index)),
                _ => !d.effects.is_empty(),
            });
            if let Some(chosen) = chosen {
                body = match chosen.effect_choice {
                    de::EffectChoice::Pairs => body
                        .child(heading("Comparisons to test", &p))
                        .child(Self::de_pairs(form, &chosen.effects, cx))
                        .when(!can_run, |body| {
                            body.child(note(&p, "Tick at least one pair to run."))
                        }),
                    de::EffectChoice::One => body
                        .child(heading(
                            if chosen.reduced.is_some() {
                                "Fold change to show"
                            } else {
                                "Comparison to test"
                            },
                            &p,
                        ))
                        .child(Self::de_effects(form, chosen.effects.clone(), cx)),
                    de::EffectChoice::All => body.child(note(
                        &p,
                        format!(
                            "{} results {}.",
                            chosen.effects.len(),
                            if chosen.effects.len() == 1 {
                                "table"
                            } else {
                                "tables"
                            }
                        ),
                    )),
                };
            }
        }

        body = body
            .child(heading("Batch handling", &p))
            .child(update(
                "quick-de-batch",
                de::BatchChoice::ALL
                    .into_iter()
                    .map(|batch| (batch.labels().0.into(), form.batch == batch, batch)),
                |q, batch| {
                    q.de.batch = batch;
                    q.de.effect = None;
                },
                cx,
            ))
            .child(note(&p, form.batch.labels().1));
        if form.batch.named() {
            body = body.child(note(
                &p,
                if form.batch == de::BatchChoice::Pairs {
                    "Which factor identifies pairs or donors?"
                } else {
                    "Which factor identifies the batches?"
                },
            ));
            let candidates = choices.iter().copied().filter(|f| {
                form.own || (f.name != first.name && !second.is_some_and(|s| s.name == f.name))
            });
            body = body.child(update(
                "quick-de-batch-factor",
                candidates.map(|f| {
                    (
                        f.name.clone(),
                        batch_factor == Some(&f.name),
                        Some(f.name.clone()),
                    )
                }),
                |q, factor| {
                    q.de.batch_factor = factor;
                    q.de.effect = None;
                },
                cx,
            ));
            if batch_factor.is_none() {
                body = body.child(note(
                    &p,
                    "Add a separate factor for batches or pairs in What we know.",
                ));
            }
        }
        let has_gene = table.gene.as_ref().and_then(Known::usable).is_some();
        if !has_gene {
            body = body.child(note(
                &p,
                "Choose the gene identifier column in What we know.",
            ));
        }
        body.when(q.analysis.is_none(), |body| {
            body.child(
                Button::new("quick-run-de")
                    .small()
                    .primary()
                    .label("Find Changed Genes")
                    .disabled(
                        busy || !can_run
                            || !has_gene
                            || (form.batch.named() && batch_factor.is_none()),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.quick_analyze(cx))),
            )
        })
        .into_any_element()
    }

    fn de_factor_choice(
        id: &'static str,
        choices: &[&sandhill_proto::QuickFactor],
        first: &sandhill_proto::QuickFactor,
        cx: &mut Context<Self>,
    ) -> Div {
        update(
            id,
            choices.iter().map(|f| {
                let selected = f.name == first.name;
                (f.name.clone(), selected, (f.name.clone(), selected))
            }),
            |q, (name, selected)| {
                q.de.first = Some(name);
                if !selected {
                    q.de.reset_pairs();
                }
                q.de.effect = None;
            },
            cx,
        )
    }

    fn de_pairs(form: &de::DeForm, effects: &[de::Effect], cx: &mut Context<Self>) -> Div {
        v_flex()
            .gap(px(look::GAP_2))
            .children(effects.iter().enumerate().map(|(index, effect)| {
                let contrast = effect.contrast.clone();
                Checkbox::new(("quick-de-pair", index))
                    .label(effect.label())
                    .checked(form.pair_checked(effect, index))
                    .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                        if let Some(q) = &mut this.quick {
                            q.de.set_pair(&q.card, &contrast, *checked);
                            cx.notify();
                        }
                    }))
            }))
    }

    fn de_effects(form: &de::DeForm, effects: Vec<de::Effect>, cx: &mut Context<Self>) -> Div {
        let Some(selected) = form.pick(&effects) else {
            return div();
        };
        let owner = cx.entity().downgrade();
        div().child(
            Button::new("quick-de-effect")
                .small()
                .label(selected.label())
                .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, _| {
                    effects.iter().fold(menu, |menu, effect| {
                        let owner = owner.clone();
                        let contrast = effect.contrast.clone();
                        menu.item(
                            PopupMenuItem::new(effect.label()).on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |this, cx| {
                                    if let Some(q) = &mut this.quick {
                                        q.de.effect = Some(contrast.clone());
                                        cx.notify();
                                    }
                                });
                            }),
                        )
                    })
                }),
        )
    }
}
