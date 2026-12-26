//! A result's table: a row of headings, then its rows. Its columns are as
//! wide as what they hold, so that a comparison, an interval and "p, 10
//! measures (…)" show whole at every text size (Juanjose, 2026-12-26); a
//! table wider than the page scrolls sideways.

use nsh_core::prelude::*;

use crate::look::{self, columns};
use crate::quick::guided::reads::view::sideways;
use crate::quick::guided::view::t;
use crate::quick::view::gp;

/// How wide a column is.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Width {
    /// As its widest text needs, never less than this. The first is names,
    /// the others numbers at the right.
    Least(f32),
    /// Names, whole, and the room the others leave.
    Names,
    /// A sentence in the room the others leave: "…" where it is longer, and
    /// the whole under the pointer.
    Sentence,
}

/// A head row, then rows, at most 1000 points wide.
pub(super) fn table(head: Vec<String>, rows: Vec<Vec<String>>, widths: &[Width], id: &str) -> View {
    made(head, rows, widths, id, px(1000.0).into())
}

/// The same, as wide as the page.
pub(super) fn full_table(
    head: Vec<String>,
    rows: Vec<Vec<String>>,
    widths: &[Width],
    id: &str,
) -> View {
    made(head, rows, widths, id, relative(1.0).into())
}

fn made(
    head: Vec<String>,
    rows: Vec<Vec<String>>,
    widths: &[Width],
    id: &str,
    most: Length,
) -> View {
    let p = gp();
    let names = |i: usize| i == 0 || !matches!(widths[i], Width::Least(_));
    let needs: Vec<f32> = (widths.iter().enumerate())
        .map(|(i, width)| {
            let (heading, face) = if names(i) {
                (columns::heading(), columns::words())
            } else {
                (columns::heading().digits(), columns::digits())
            };
            let heading = heading.width(&head[i]);
            let widest = face.widest(rows.iter().filter_map(|row| row.get(i)));
            match width {
                Width::Least(least) => heading.max(widest).ceil().max(*least),
                Width::Names => heading.max(widest).ceil(),
                Width::Sentence => heading.max(columns::letters(160.0).min(widest)).ceil(),
            }
        })
        .collect();
    let row_of = |cells: Vec<String>, is_head: bool| {
        let mut r = view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_12))
            .px(px(look::GAP_6))
            .h(move || px(look::row()));
        for (i, c) in cells.into_iter().enumerate() {
            if widths[i] == Width::Sentence && !is_head {
                let said = columns::cut_text(c, |said| said.text_color(p.text));
                r = r.child(view().flex_1().min_w(px(0.0)).child(said));
                continue;
            }
            let mut x = t(c).number_of_lines(1);
            if is_head {
                x = x.font_weight(FontWeight::SEMIBOLD);
            }
            r = r.child(match widths[i] {
                Width::Names | Width::Sentence => view().flex_1().min_w(px(needs[i])).child(x),
                Width::Least(_) if i == 0 => view().w(px(needs[i])).flex_none().child(x),
                Width::Least(_) => view()
                    .w(px(needs[i]))
                    .flex_none()
                    .items_end()
                    .child(x.tabular_nums()),
            });
        }
        if is_head {
            r.bg(p.ink(look::ROW_HOVER))
        } else {
            r.border_t(px(look::HAIRLINE)).border_t_color(p.line)
        }
    };
    let gaps = look::GAP_12 * widths.len().saturating_sub(1) as f32;
    let whole = needs.iter().sum::<f32>() + gaps + columns::edged(look::GAP_6);
    let mut table = view()
        .w_full()
        .max_w(most)
        .min_w(px(whole))
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .overflow_hidden()
        .test_id(id)
        .child(row_of(head, true));
    for r in rows {
        table = table.child(row_of(r, false));
    }
    view()
        .w_full()
        .min_w(px(0.0))
        .child(sideways().w_full().child(table))
}

#[cfg(test)]
mod tests {
    use nsh_engine::EngineConfig;

    use super::Width::{Least, Names, Sentence};
    use super::*;
    use crate::quick::guided::whole_tables::{LONG, nothing_cut};

    fn said(cells: &[&str]) -> Vec<String> {
        cells.iter().map(|cell| cell.to_string()).collect()
    }

    /// Ten measures compared, and a curve's numbers with what each is, on a
    /// page with room for them and one without.
    #[component]
    fn Results() -> impl IntoElement {
        let long = format!("{} with {}", LONG[0], LONG[1]);
        let tables = |page: &str| {
            let compared = full_table(
                said(&[
                    "Measure",
                    "Comparison",
                    "Difference (ng/mL)",
                    "95% interval",
                    "p (Dunnett’s)",
                    "p, 10 measures (Benjamini and Hochberg’s)",
                ]),
                vec![
                    said(&[
                        "Interleukin 1 receptor antagonist",
                        &long,
                        "−1,234.5678",
                        "−0.0123 to 0.0123",
                        "< 0.0001",
                        "0.0123",
                    ]),
                    said(&["", "Drug with Vehicle", "+1", "0.1 to 2", "0.5", "1"]),
                ],
                &[
                    Least(90.0),
                    Names,
                    Least(100.0),
                    Least(120.0),
                    Least(110.0),
                    Least(170.0),
                ],
                &format!("compared-{page}"),
            );
            let curve = table(
                said(&["", "Value", "95% interval", "What it is"]),
                vec![said(&[
                    "Half-maximal X",
                    "1,234.5 nmol/L",
                    "1,234.5 to 12,345.6",
                    "the concentration at which half of the effect is reached, and more words than any page has room for on its one line",
                ])],
                &[Least(90.0), Least(100.0), Least(130.0), Sentence],
                &format!("curve-{page}"),
            );
            view().child(compared).child(curve)
        };
        view()
            .child(view().w(px(1300.0)).child(tables("wide")))
            .child(view().w(px(420.0)).child(tables("narrow")))
    }

    /// "p, 10 measures (…)" was cut at every size, and an interval from 16.
    #[test]
    fn a_results_table_cuts_nothing_at_any_size() {
        let tables =
            ["compared", "curve"].map(|t| ["wide", "narrow"].map(|p| format!("id:{t}-{p}")));
        nothing_cut(tables.as_flattened(), || {
            let mut config = EngineConfig::new(nsh_testing::windowed_root::<Results>());
            config.environment.os = nsh_core::platform::Os::MacOs;
            config.viewport = nsh_core::geometry::size(px(1400.0), px(700.0));
            config
        });
    }
}
