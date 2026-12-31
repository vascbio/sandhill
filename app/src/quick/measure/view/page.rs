//! The figure page's screen (phase 5, `p5-figure-page`): the page's
//! width, columns, text and letters over its picture, the panels in order
//! with Add a Figure…, the checks beside, Script and Methods… and Save…
//! in the footer.

use nsh_core::geometry::{Axis, Points};
use nsh_core::prelude::*;
use sandhill_proto::{FigurePage, PageLetters, QuickCardTable};

use super::{check, column, note, notes, prose, title, track};
use crate::icons::icon;
use crate::look;
use crate::quick::guided::reads::view::{SPINNER, footer_bar};
use crate::quick::guided::view::{beside_notes, bold, t, with_r_words};
use crate::quick::measure::page::{NOT_DRAWN, PageUi, drawn_tables};
use crate::quick::measure::{kept, words};
use crate::quick::view::{gp, line, pill, small_button};
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

/// The page shown: its body over its footer.
pub fn page(
    wb: &Workbench,
    page: FigurePage,
    tables: Vec<QuickCardTable>,
    ui: PageUi,
    beside: bool,
) -> View {
    let (bw, fw) = (wb.clone(), wb.clone());
    let fpage = page.clone();
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .test_id("figure-page")
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                view()
                    .px(px(look::PANE_PAD_X))
                    .py(px(look::PANE_PAD_Y))
                    .child(dynamic(move || {
                        if ui.methods.get() {
                            untracked(|| methods_body(&bw, &page, ui))
                        } else {
                            untracked(|| body(&bw, &page, &tables, ui, beside))
                        }
                    })),
            ),
        )
        .child(dynamic(move || footer(&fw, &fpage, ui)))
}

fn row() -> View {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_6))
}

fn label(s: &str) -> Text {
    line(s.to_string(), gp().muted).w(px(96.0)).flex_none()
}

fn body(
    wb: &Workbench,
    page: &FigurePage,
    tables: &[QuickCardTable],
    ui: PageUi,
    beside: bool,
) -> View {
    let p = gp();
    let head = column()
        .gap(px(look::GAP_4))
        .child(title(&page.name))
        .child(prose(
            "The session’s figures on one page, lettered, at a journal’s width. Each is drawn again at its place’s size, so every word on the page is one size; a changed table draws its panel again.",
        ));
    // The page's settings, each a row of capsules.
    let w = page.width_mm;
    let widths = [(89.0, "89 mm"), (120.0, "120 mm"), (183.0, "183 mm")];
    let mut width_track = track();
    for (mm, name) in widths {
        let wb = wb.clone();
        width_track =
            width_track.child(pill(name, (w - mm).abs() < 0.01, move || wb.page_width(mm)));
    }
    let other = !widths.iter().any(|(mm, _)| (w - mm).abs() < 0.01);
    let settings = column()
        .gap(px(look::GAP_6))
        .child(
            row()
                .child(label("Width"))
                .child(width_track)
                .child(other.then(|| t(format!("{w:.0} mm"))))
                .child(line(
                    "One, one and a half or two of Nature’s columns.",
                    p.muted,
                )),
        )
        .child({
            let mut tr = track();
            for n in 1..=3u8 {
                let wb = wb.clone();
                tr = tr.child(pill(&n.to_string(), page.columns == n, move || {
                    wb.page_columns(n)
                }));
            }
            row().child(label("Columns")).child(tr).child(line(
                "The panels in order, left to right; a panel can take the whole width.",
                p.muted,
            ))
        })
        .child({
            let mut tr = track();
            for pt in [5.0, 6.0, 7.0] {
                let wb = wb.clone();
                tr = tr.child(pill(
                    &format!("{pt:.0} pt"),
                    (page.text_pt - pt).abs() < 0.01,
                    move || wb.page_text(pt),
                ));
            }
            row().child(label("Text")).child(tr).child(line(
                "Every word on the page; the letters are 8 pt. Nature asks 5 to 7 pt.",
                p.muted,
            ))
        })
        .child({
            let (a, b) = (wb.clone(), wb.clone());
            row()
                .child(label("Letters"))
                .child(
                    track()
                        .child(pill(
                            "a, b, c",
                            page.letters == PageLetters::Lower,
                            move || a.page_letters(PageLetters::Lower),
                        ))
                        .child(pill(
                            "A, B, C",
                            page.letters == PageLetters::Upper,
                            move || b.page_letters(PageLetters::Upper),
                        )),
                )
                .child(line("Plain, as every word in Sandhill’s figures.", p.muted))
        });
    // The page as drawn: its picture, its size under it.
    let open = wb.clone();
    let picture = view()
        .gap(px(look::GAP_8))
        .p(px(look::GAP_12))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .bg(look::liquid::washed(p.chrome))
        .max_w(px(780.0))
        .child(dynamic(move || {
            let p = gp();
            match (ui.figure.get(), ui.error.get(), ui.running.get()) {
                (_, Some(err), _) => {
                    Some(with_r_words(view().child(line(err.said, p.warn)), &err.r_words))
                }
                (Some(url), _, _) => Some(
                    view()
                        .w_full()
                        .bg(rgb(0xffffff))
                        .test_id("figure-page-picture")
                        .on_press({
                            let open = open.clone();
                            move || open.page_open_figure()
                        })
                        .child(image(url).w_full().object_fit(ResizeMode::Contain)),
                ),
                (None, None, true) => Some(view().child(line("Drawing the page…", p.muted))),
                (None, None, false) => Some(view().child(line(
                    if ui.off.with(Vec::is_empty) {
                        "Add the session’s figures to the page: Add a Figure…, below."
                    } else {
                        "No panel can be drawn now: each says why, below."
                    },
                    p.muted,
                ))),
            }
        }))
        .child(dynamic(move || {
            ui.result.get().map(|r| {
                line(
                    format!(
                        "{:.0} by {:.0} mm, shown to fit. Saved, it is that size, and its text {} pt.",
                        r.width_mm,
                        r.height_mm,
                        number(page_text(&r))
                    ),
                    gp().muted,
                )
            })
        }));
    let panels = {
        let (wb, page, tables) = (wb.clone(), page.clone(), tables.to_vec());
        view().child(dynamic(move || {
            let off = ui.off.get();
            untracked(|| Some(panels(&wb, &page, &tables, &off)))
        }))
    };
    let results = column()
        .gap(px(look::GAP_8))
        .pt(px(look::GAP_6))
        .child(settings)
        .child(picture)
        .child(panels);
    let notes_view = view().child(dynamic(move || page_notes(ui)));
    beside_notes(beside, head, results, notes_view)
}

fn number(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 {
        format!("{v:.0}")
    } else {
        format!("{v}")
    }
}

/// The text size the page was drawn at, from its check.
fn page_text(r: &sandhill_proto::PageResult) -> f64 {
    r.checks
        .iter()
        .find(|c| c.kind == "text")
        .and_then(|c| c.text.strip_prefix("Every word is "))
        .and_then(|t| t.split(' ').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or(7.0)
}

/// The panels in order: each with its grip (drag to move), its letter,
/// its figure's name and table, one column or the whole width, and ×;
/// then the session's other figures, each to add. The page was drawn
/// without the tables in `off`, each with why.
fn panels(
    wb: &Workbench,
    page: &FigurePage,
    tables: &[QuickCardTable],
    off: &[(String, String)],
) -> View {
    let p = gp();
    let drawn = drawn_tables(tables);
    let letters: Vec<char> = if page.letters == PageLetters::Upper {
        ('A'..='Z').collect()
    } else {
        ('a'..='z').collect()
    };
    let mut list = column().gap(px(look::GAP_2)).max_w(px(780.0));
    list = list.child(bold("Panels"));
    let mut k = 0;
    for (i, r) in page.panels.iter().enumerate() {
        let why = off
            .iter()
            .find(|(t, _)| *t == r.table)
            .map(|(_, why)| why.as_str());
        let name = drawn
            .iter()
            .find(|(t, _)| *t == r.table && why.is_none())
            .map(|(_, l)| l.clone());
        // Left out by a name that no one value has now: drawn, and counted.
        let counted = tables
            .iter()
            .find(|t| t.name == r.table && name.is_some())
            .and_then(|t| t.measure.as_ref())
            .and_then(|m| {
                kept::unsettled(m)
                    .first()
                    .map(|(_, l)| words::value_name(l))
            });
        let letter = if name.is_some() {
            let l = letters.get(k).copied().unwrap_or('?');
            k += 1;
            l.to_string()
        } else {
            "–".into()
        };
        let moved = std::rc::Rc::new(std::cell::Cell::new(0.0f64));
        let (mv, end) = (moved.clone(), moved);
        let grip_wb = wb.clone();
        let grip = nsh_base::resize_handle()
            .axis(Axis::Vertical)
            .accessibility_label("Move the panel up or down")
            .on_drag_start(move || mv.set(0.0))
            .on_drag_move({
                let m = end.clone();
                move |by: &Points| m.set(f64::from(by.0))
            })
            .on_drag_end(move |_: &Points| {
                let rows = (end.get() / 27.0).round() as i64;
                grip_wb.page_move(i, rows);
            })
            .child(icon("menu", look::icon_small, p.muted));
        let (ww, rw) = (wb.clone(), wb.clone());
        let wide = r.wide;
        list = list.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .min_h(px(27.0))
                .px(px(look::GAP_4))
                .rounded(px(look::RADIUS))
                .bg(look::liquid::washed(p.chrome))
                .test_id(&format!("figure-page-panel-{i}"))
                .child(grip)
                .child(t(letter).w(px(18.0)))
                .child(match &name {
                    Some(n) => t(n.clone()).flex_1().min_w(px(0.0)),
                    None => line(format!("{}: {}", r.table, why.unwrap_or(NOT_DRAWN)), p.warn)
                        .flex_1()
                        .min_w(px(0.0)),
                })
                .child(line(r.table.clone(), p.muted).w(px(130.0)))
                .child(
                    track()
                        .child(pill("One column", !wide, {
                            let ww = ww.clone();
                            move || ww.page_wide(i, false)
                        }))
                        .child(pill("Whole width", wide, move || ww.page_wide(i, true))),
                )
                .child(
                    small_button("×", Kind::Plain, true, move || rw.page_remove(i))
                        .test_id(&format!("figure-page-remove-{i}")),
                ),
        );
        if let Some(value) = counted {
            list = list.child(line(
                format!("It counts {value}, which was left out before: open the table and answer."),
                p.warn,
            ));
        }
    }
    if page.panels.is_empty() {
        list = list.child(line("No panels yet.", p.muted));
    }
    // Add a Figure…: the session's other drawn figures, each a button.
    let others: Vec<(String, String)> = drawn
        .into_iter()
        .filter(|(t, _)| !page.panels.iter().any(|r| &r.table == t))
        .collect();
    let mut add = row().pt(px(look::GAP_4)).child(line(
        if others.is_empty() {
            "Add a Figure…: every figure the session has drawn is on the page. A figure with several measures is one panel."
        } else {
            "Add a Figure…:"
        },
        p.muted,
    ));
    for (table, name) in others {
        let wb = wb.clone();
        add = add.child(
            small_button(&name, Kind::Plain, true, move || wb.page_add(table.clone()))
                .test_id("figure-page-add"),
        );
    }
    list.child(add)
}

fn page_notes(ui: PageUi) -> View {
    let Some(r) = ui.result.get() else {
        return notes(
            Vec::new(),
            Vec::new(),
            Some("the panels. Each is its table’s latest figure, drawn again here at its place’s size.".into()),
        );
    };
    let off = ui.off.get().into_iter().map(|(table, _)| {
        check(
            format!("{table} is not on the page: its line under Panels says why."),
            true,
        )
    });
    let warnings = r
        .checks
        .iter()
        .filter(|c| c.level == "warn")
        .map(|c| check(c.text.clone(), true))
        .chain(off)
        .collect();
    let oks = r
        .checks
        .iter()
        .filter(|c| c.level != "warn")
        .map(|c| check(c.text.clone(), false))
        .collect();
    notes(
        warnings,
        oks,
        Some(
            "the panels’ words. They are all one size, so a panel with numbers under its axis (time to an event) or with many p-values takes more height; each row is as tall as its tallest panel."
                .into(),
        ),
    )
}

/// Script and Methods… for the page: the legend to paste, the methods,
/// and the script (Save Script writes it).
fn methods_body(wb: &Workbench, page: &FigurePage, ui: PageUi) -> View {
    let p = gp();
    let result = ui.result.get_untracked();
    let spec = ui.drawn.get_untracked();
    let stem = crate::quick::measure::page::stem(&page.name);
    let script = spec
        .as_ref()
        .map(|s| {
            sandhill_daemon::quick::compare_script::page_script(
                s,
                &stem,
                &sandhill_daemon::quick::design::today(),
            )
        })
        .unwrap_or_default();
    let _ = wb;
    let boxed = |heading: &str, body: View| {
        view()
            .gap(px(look::GAP_6))
            .p(px(look::GAP_8))
            .rounded(px(look::RADIUS))
            .border(px(look::HAIRLINE))
            .border_color(gp().line)
            .max_w(px(820.0))
            .child(bold(heading.to_string()))
            .child(body)
    };
    column()
        .gap(px(look::GAP_8))
        .child(title(&format!("{}: script and methods", page.name)))
        .child(prose("The figure’s legend gathers the lines that were under each figure; the methods say how the page was drawn; the script draws it again outside Sandhill."))
        .child(boxed(
            "Legend",
            view()
                .test_id("figure-page-legend")
                .child(line(result.as_ref().map(|r| r.legend.clone()).unwrap_or_default(), p.text)),
        ))
        .child(boxed(
            "Methods",
            view().child(line(result.as_ref().map(|r| r.methods.clone()).unwrap_or_default(), p.text)),
        ))
        .child(boxed(
            &format!("scripts/{stem}.R"),
            view().child(text(script).font_family(look::mono_family()).text_size(move || px(look::code()))),
        ))
        .child(note(
            "Run it again",
            "Save Script writes it and the engine (scripts/sandhill-stats.R) into the session; in R, from the session’s folder, it draws the page into results/redrawn/.",
        ))
}

fn footer(wb: &Workbench, page: &FigurePage, ui: PageUi) -> View {
    let p = gp();
    if ui.methods.get() {
        let (back, save) = (ui, wb.clone());
        return footer_bar(
            None,
            ui.saved
                .get()
                .unwrap_or_else(|| "The script draws the same page.".into()),
            vec![
                small_button("Back to the Page", Kind::Plain, true, move || {
                    back.methods.set(false)
                }),
                small_button("Save Script", Kind::Primary, true, move || {
                    save.page_save_script()
                })
                .test_id("figure-page-save-script"),
            ],
        );
    }
    let drawn = ui.result.get();
    let running = ui.running.get();
    let (mark, message) = match (&drawn, running, ui.error.get()) {
        (_, true, _) => (Some((SPINNER, p.muted)), "Drawing the page…".to_string()),
        (_, _, Some(_)) => (
            Some(("warning", p.warn)),
            "The page could not be drawn.".to_string(),
        ),
        (Some(r), _, _) => (
            Some(("step.done", p.ok)),
            format!(
                "{} panels, {:.0} by {:.0} mm, text {} pt.",
                r.panels.len(),
                r.width_mm,
                r.height_mm,
                number(page.text_pt)
            ),
        ),
        (None, _, _) => (None, "Add the session’s figures to the page.".to_string()),
    };
    let ready = drawn.is_some() && !running;
    let (methods, save) = (ui, wb.clone());
    footer_bar(
        mark,
        message,
        vec![
            small_button("Script and Methods…", Kind::Plain, ready, move || {
                methods.saved.set(None);
                methods.methods.set(true)
            })
            .test_id("figure-page-methods"),
            small_button("Save…", Kind::Plain, ready, move || {
                save.page_open_figure()
            })
            .test_id("figure-page-save"),
        ],
    )
}
