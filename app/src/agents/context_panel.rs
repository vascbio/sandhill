//! The context panel (Juanjose, 2026-11-16; `docs/design/done/context-plan.md`),
//! opened from the ring in the message box, as today's app draws it
//! (`app/src/agents/context_panel.rs`): how full the conversation is (one
//! large number, a bar of the last request's parts, room left), the last
//! request part by part, the conversation's totals (Claude Code's cost at
//! API prices, time and lines changed), Codex's instruction files, and
//! what can be done: Compact (Claude Code with "keep in mind"), Claude
//! Code's full breakdown, Codex's Undo last exchange and Continue as new,
//! and New conversation with a summary. Other agents get the plain popup.

use nsh_core::prelude::*;
use sandhill_proto::Call;
use serde_json::{Value, json};

use super::{Conversation, composer, kind_of, turned_off};
use crate::{
    look::{self, palette},
    welcome::widgets::{self, Kind, Size},
    workbench::Workbench,
};

/// The agents with the full panel.
pub(super) fn has_panel(kind: &str) -> bool {
    matches!(kind, "claude" | "codex")
}

fn count(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_f64().map(|n| n.max(0.).round() as u64))
}

/// Token counts with a decimal below 100K: "3.1K", "71.2K", "412K", "1.2M".
pub(super) fn fine(n: u64) -> String {
    if (1000..100_000).contains(&n) {
        let k = format!("{:.1}", n as f64 / 1000.);
        format!("{}K", k.trim_end_matches(".0"))
    } else {
        composer::tokens(n)
    }
}

/// "$1.84", "$0.07", "<$0.01".
pub(super) fn dollars(usd: f64) -> String {
    if usd > 0. && usd < 0.005 {
        "<$0.01".into()
    } else {
        format!("${usd:.2}")
    }
}

/// The ring's two drawings, `size` points across: the whole circle (its
/// track) and the arc from the top, clockwise, for `fraction` (0..=1).
fn ring_svgs(fraction: f32, size: f32) -> (String, Option<String>) {
    let stroke = (size / 9.).max(1.5);
    let r = size / 2. - stroke;
    let c = size / 2.;
    let open = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{size}\" height=\"{size}\" viewBox=\"0 0 {size} {size}\">"
    );
    let track = format!(
        "{open}<circle cx=\"{c}\" cy=\"{c}\" r=\"{r}\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"{stroke}\"/></svg>"
    );
    let fraction = fraction.clamp(0., 1.);
    let arc = (fraction > 0.).then(|| {
        if fraction >= 0.999 {
            return track.clone();
        }
        let angle = std::f32::consts::TAU * fraction - std::f32::consts::FRAC_PI_2;
        let (x, y) = (c + r * angle.cos(), c + r * angle.sin());
        let large = u8::from(fraction > 0.5);
        format!(
            "{open}<path d=\"M{c} {top} A{r} {r} 0 {large} 1 {x:.3} {y:.3}\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"{stroke}\" stroke-linecap=\"butt\"/></svg>",
            top = c - r
        )
    });
    (track, arc)
}

/// How full the context is, as a ring drawn to the amount: the accent,
/// amber from 70%, red from 90%, as in the panel (today's app's
/// `composer_view.rs` ring, 14 points). It follows `percent` in place, as
/// the agent's reports move it.
pub(super) fn ring_following(percent: impl Fn() -> f64 + Copy + 'static) -> View {
    let p = palette();
    const SIZE: f32 = 14.;
    let color = move || {
        let percent = percent();
        if percent >= 90. {
            p.err
        } else if percent >= 70. {
            p.warn
        } else {
            p.accent
        }
    };
    let (track, _) = ring_svgs(0., SIZE);
    // Nothing used yet draws no arc: an empty picture of the ring's size.
    let empty = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{SIZE}\" height=\"{SIZE}\" viewBox=\"0 0 {SIZE} {SIZE}\"></svg>"
    );
    let arc = move || {
        let (_, arc) = ring_svgs((percent() / 100.) as f32, SIZE);
        nsh_core::element::ImageSrc::svg_markup(&arc.unwrap_or_else(|| empty.clone()))
    };
    let layer =
        |svg: nsh_core::element::Svg| svg.absolute().top(px(0.)).left(px(0.)).size(px(SIZE));
    view()
        .relative()
        .size(px(SIZE))
        .flex_shrink_0()
        .child(
            layer(nsh_core::element::svg(
                nsh_core::element::ImageSrc::svg_markup(&track),
            ))
            .text_color(p.ink(14.)),
        )
        .child(layer(nsh_core::element::svg(arc)).text_color(color))
}

/// How full the conversation is, in percent, from what the agent reported.
pub(super) fn percent(status: &Value) -> Option<f64> {
    let ctx = &status["context"];
    ctx.as_f64()
        .or_else(|| ctx["used_percentage"].as_f64())
        .or_else(|| {
            let size = ctx["context_window_size"]
                .as_f64()
                .filter(|size| *size > 0.0)?;
            let total = ctx["used"].as_f64()?;
            Some(total * 100.0 / size)
        })
        .map(|p| p.clamp(0.0, 100.0))
}

fn heading(label: &str) -> Text {
    text(label.to_owned())
        .text_size(move || px(look::group_heading()))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(palette().muted)
}

fn rule() -> View {
    view()
        .w_full()
        .h(px(1.))
        .my(px(look::GAP_12))
        .bg(palette().line)
}

fn note(label: &str) -> Text {
    text(label.to_owned())
        .pt(px(look::GAP_6))
        .text_size(move || px(look::small()))
        .text_color(palette().muted)
}

fn dot(color: AdaptiveColor, filled: bool) -> View {
    let d = view().size(px(8.)).rounded_full();
    if filled {
        d.bg(color)
    } else {
        d.border_1().border_color(color)
    }
}

/// A row of the last request: its dot, its name, the number at the right.
fn part_row(dot: View, label: &str, value: u64) -> View {
    view()
        .flex_row()
        .items_center()
        .h(move || px(look::dense_row()))
        .gap(px(look::GAP_8))
        .child(view().w(px(8.)).flex_shrink_0().child(dot))
        .child(text(label.to_owned()).flex_1())
        .child(text(fine(value)).text_color(palette().text))
}

/// A total: its number large, what it is small under it.
fn tile(value: View, label: String) -> View {
    view()
        .w(relative(1. / 3.))
        .min_w(px(96.))
        .gap(px(look::GAP_2))
        .pb(px(look::GAP_8))
        .child(
            value
                .tabular_nums()
                .text_size(move || px(look::title()))
                .line_height(look::title_line())
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(
            text(label)
                .text_size(move || px(look::small()))
                .text_color(palette().muted),
        )
}

pub(super) fn panel(wb: &Workbench) -> AnyElement {
    let a = &wb.agents;
    let Some(c) = a.current() else {
        return view()
            .gap(px(look::GAP_6))
            .child(heading("Context"))
            .child(super::view::small(
                "Context appears after the first request.",
            ))
            .into_element();
    };
    let status = c
        .info
        .agent
        .as_ref()
        .map(|a| a["status"].clone())
        .unwrap_or_default();
    let p = palette();
    let percent = percent(&status).unwrap_or(0.);
    let size = count(&status["context_size"]).filter(|s| *s > 0);
    let used = size.map(|s| (s as f64 * percent / 100.).round() as u64);
    let level = if percent >= 90. {
        p.err
    } else if percent >= 70. {
        p.warn
    } else {
        p.text
    };
    let name = kind_of(&c.info.kind).map_or("Agent", |k| k.name);
    let last = &status["last"];
    let total = &status["total"];

    // How full: one large number, then the bar made of the last request's
    // parts.
    let read = p.accent;
    let written = p.accent_a(0.55);
    let fresh = p.accent_a(0.35);
    let mut bar = view()
        .flex_row()
        .h(px(8.))
        .w_full()
        .rounded_full()
        .overflow_hidden()
        .bg(p.ink(10.));
    let measured: Vec<(f32, AdaptiveColor)> = size
        .map(|s| {
            [
                ("cache_read", read),
                ("cache_write", written),
                ("input", fresh),
            ]
            .into_iter()
            .filter_map(|(key, color)| {
                count(&last[key])
                    .filter(|n| *n > 0)
                    .map(|n| ((n as f64 / s as f64).min(1.) as f32, color))
            })
            .collect()
        })
        .unwrap_or_default();
    if measured.is_empty() {
        bar = bar.child(
            view()
                .h_full()
                .w(relative((percent / 100.) as f32))
                .bg(read),
        );
    } else {
        for (share, color) in measured {
            bar = bar.child(view().h_full().w(relative(share)).bg(color));
        }
    }
    let free = size
        .zip(used)
        .map(|(s, u)| format!("{} free", composer::tokens(s.saturating_sub(u))));

    let mut big = view()
        .flex_row()
        .items_end()
        .gap(px(look::GAP_6))
        .pt(px(look::GAP_12))
        .pb(px(look::GAP_8))
        .child(
            text(used.map_or(format!("{}%", percent.round()), composer::tokens))
                .text_size(move || px(look::title()))
                .line_height(look::title_line())
                .font_weight(FontWeight::SEMIBOLD),
        );
    if let Some(s) = size {
        big = big
            .child(text(format!("of {}", composer::tokens(s))).text_color(p.muted))
            .child(view().flex_1())
            .child(
                text(format!("{}%", percent.round()))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(level),
            );
    }
    let mut body = view()
        .test_id("context-panel")
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(text("Context").font_weight(FontWeight::SEMIBOLD))
                .child(view().flex_1())
                .child(
                    widgets::line(format!("{name} · {}", composer::model_label(&c.info)))
                        .text_color(p.muted),
                ),
        )
        .child(big)
        .child(bar);
    if let Some(free) = free {
        body = body.child(note(&free));
    }

    // The last request, part by part; what wasn't reported isn't shown.
    let rows: Vec<View> = [
        ("cache_read", "Read from cache", dot(read, true)),
        ("cache_write", "Written to cache", dot(written, true)),
        ("input", "New input", dot(fresh, true)),
        ("output", "Reply", dot(p.muted, false)),
        ("reasoning", "Reasoning", dot(p.faint, false)),
    ]
    .into_iter()
    .filter_map(|(key, label, dot)| {
        count(&last[key])
            .filter(|n| *n > 0 || key == "input")
            .map(|n| part_row(dot, label, n))
    })
    .collect();
    if !rows.is_empty() {
        body = body
            .child(rule())
            .child(heading("Last request").pb(px(look::GAP_4)));
        for row in rows {
            body = body.child(row);
        }
    }

    // The conversation's totals.
    let mut tiles: Vec<View> = Vec::new();
    let number = |label: String| view().child(text(label));
    if let Some(n) = count(&total["input"]) {
        tiles.push(tile(number(fine(n)), "tokens in".into()));
    }
    if let Some(n) = count(&total["output"]) {
        tiles.push(tile(number(fine(n)), "tokens out".into()));
    }
    if let Some(n) = count(&total["reasoning"]).filter(|n| *n > 0) {
        tiles.push(tile(number(fine(n)), "reasoning".into()));
    }
    if let Some(usd) = status["cost_usd"].as_f64() {
        tiles.push(tile(number(dollars(usd)), "at API prices".into()));
    }
    if let Some(ms) = count(&status["duration_ms"]) {
        let label = count(&status["api_duration_ms"]).map_or("so far".to_string(), |api| {
            format!("{} thinking", crate::units::duration(api as i64))
        });
        tiles.push(tile(number(crate::units::duration(ms as i64)), label));
    }
    let added = count(&status["lines_added"]);
    let removed = count(&status["lines_removed"]);
    if added.is_some() || removed.is_some() {
        let lines = view()
            .flex_row()
            .gap(px(look::GAP_6))
            .child(
                text(format!("+{}", added.unwrap_or(0)))
                    .tabular_nums()
                    .text_color(p.ok),
            )
            .child(
                text(format!("−{}", removed.unwrap_or(0)))
                    .tabular_nums()
                    .text_color(p.err),
            );
        tiles.push(tile(lines, "lines changed".into()));
    }
    if !tiles.is_empty() {
        let mut grid = view().flex_row().flex_wrap().items_start();
        for t in tiles {
            grid = grid.child(t);
        }
        body = body
            .child(rule())
            .child(heading("This conversation").pb(px(look::GAP_8)))
            .child(grid);
    }

    // Codex's instruction files: one in the project opens.
    let files: Vec<String> = status["instructions"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if !files.is_empty() {
        body = body
            .child(rule())
            .child(heading("Instructions it read").pb(px(look::GAP_4)));
        let project = wb.project_path().unwrap_or_default();
        for path in files {
            let inside = path
                .strip_prefix(&format!("{}/", project.trim_end_matches('/')))
                .filter(|_| !project.is_empty())
                .map(str::to_owned);
            let file = path.rsplit('/').next().unwrap_or(&path).to_string();
            let place = if inside.is_some() {
                "this project"
            } else if path.contains("/.codex/") {
                "your Codex folder"
            } else {
                "elsewhere"
            };
            let mut row = view()
                .flex_row()
                .items_center()
                .h(px(if inside.is_some() {
                    look::row()
                } else {
                    look::dense_row()
                }))
                .gap(px(look::GAP_8))
                .rounded(px(look::CONTROL_RADIUS))
                .child(
                    widgets::line(file)
                        .flex_1()
                        .text_color(if inside.is_some() { p.accent } else { p.text }),
                )
                .child(
                    text(place)
                        .text_size(move || px(look::small()))
                        .text_color(p.muted),
                );
            if let Some(rel) = inside {
                let wb = wb.clone();
                row = row
                    .cursor_pointer()
                    .hover(|s| s.bg(palette().ink(look::ROW_HOVER)))
                    .on_press(move || {
                        wb.agents.menu.set(None);
                        wb.open_file(rel.clone());
                    });
            }
            body = body.child(row);
        }
    }

    body = body.child(rule()).child(actions(wb, &c));
    scroll().max_h(px(560.0)).child(body).into_element()
}

/// What can be done with the conversation.
fn actions(wb: &Workbench, c: &Conversation) -> View {
    let a = &wb.agents;
    let ready =
        c.info.running && !c.active() && !turned_off(&c.info.kind) && a.summary.get().is_none();
    let button = |label: &str, kind: Kind, id: &str, press: Box<dyn Fn()>| {
        widgets::enabled(
            widgets::button(label, None, kind, Size::Card)
                .test_id(id)
                .on_press(press),
            ready,
        )
    };
    let compact = {
        let wb = wb.clone();
        let screen = c.screen.clone();
        let kind = c.info.kind.clone();
        let remember = a.compact_note;
        Box::new(move || {
            wb.agents.menu.set(None);
            let emphasis = remember.get_untracked();
            remember.set(String::new());
            if kind == "claude"
                && !emphasis.trim().is_empty()
                && let Some(screen) = screen.clone()
            {
                let state = wb.agents.clone();
                let command = format!("/compact {}", emphasis.replace(['\r', '\n', '\x1b'], " "));
                wb.task(async move {
                    if let Err(err) = screen.command(&command).await {
                        state.problem.set(Some(format!("{err:#}")));
                    }
                });
            } else {
                wb.agents.compact(&wb);
            }
        }) as Box<dyn Fn()>
    };
    let summary = {
        let wb = wb.clone();
        let c = c.clone();
        Box::new(move || wb.agents.summarize(&wb, &c)) as Box<dyn Fn()>
    };
    let summary_label = if a.summary.get().is_some() {
        "Writing a summary…"
    } else {
        "New conversation with a summary"
    };
    let mut col = view().gap(px(look::GAP_8));
    if c.info.kind == "codex" {
        let undo = {
            let wb = wb.clone();
            let id = c.info.id.clone();
            Box::new(move || {
                wb.agents.menu.set(None);
                wb.agents.call(
                    &wb,
                    Call::TellTerminal {
                        terminal: id.clone(),
                        command: json!({"kind":"undo"}),
                    },
                );
            }) as Box<dyn Fn()>
        };
        let fork = {
            let wb = wb.clone();
            let c = c.clone();
            Box::new(move || wb.agents.fork(&wb, &c)) as Box<dyn Fn()>
        };
        col = col
            .child(button("Compact", Kind::Primary, "ctx-compact", compact))
            .child(
                view()
                    .flex_row()
                    .gap(px(look::GAP_8))
                    .child(button("Undo last exchange", Kind::Plain, "ctx-undo", undo).flex_1())
                    .child(button("Continue as new", Kind::Plain, "ctx-fork", fork).flex_1()),
            )
            .child(button(summary_label, Kind::Plain, "ctx-summary", summary))
            .child(note(
                "Undo takes the last message and its reply out of the chat. Continue as new copies this conversation into a new one.",
            ));
    } else {
        let full = {
            let wb = wb.clone();
            let screen = c.screen.clone();
            Box::new(move || {
                let Some(screen) = screen.clone() else {
                    return;
                };
                let state = wb.agents.clone();
                state.menu.set(None);
                state.command_line.set(true);
                wb.task(async move {
                    if let Err(err) = screen.command("/context").await {
                        state.problem.set(Some(format!("{err:#}")));
                    }
                });
            }) as Box<dyn Fn()>
        };
        col = col
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_8))
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.))
                            .child(widgets::field(a.compact_note, "Keep in mind (optional)")),
                    )
                    .child(button("Compact", Kind::Primary, "ctx-compact", compact)),
            )
            .child(note(
                "Compact replaces the conversation with a summary, to make room.",
            ))
            .child(button(
                "Full breakdown ↗",
                Kind::Plain,
                "ctx-breakdown",
                full,
            ))
            .child(button(summary_label, Kind::Plain, "ctx-summary", summary))
            .child(note("Full breakdown runs /context on Claude's own screen."));
    }
    if c.info.running && c.active() && a.summary.get().is_none() {
        col = col.child(note("These wait until the agent finishes its reply."));
    }
    col
}

/// Other agents' plain popup: how full, and Compact now.
pub(super) fn plain(wb: &Workbench) -> AnyElement {
    let a = &wb.agents;
    let c = a.current();
    let used = c
        .as_ref()
        .and_then(|c| c.info.agent.as_ref())
        .and_then(|a| percent(&a["status"]));
    let ready = c
        .as_ref()
        .is_some_and(|c| c.info.running && !c.active() && !turned_off(&c.info.kind));
    let wb = wb.clone();
    view()
        .gap(px(look::GAP_8))
        .child(text("Context").font_weight(FontWeight::SEMIBOLD))
        .child(super::view::small(used.map_or_else(
            || "Context appears after the first request.".to_owned(),
            |u| format!("{u:.0}% used"),
        )))
        .child(note(
            "Compacting replaces the conversation with a summary, to make room. Sent to the agent as /compact.",
        ))
        .child(widgets::enabled(
            widgets::button("Compact now", None, Kind::Plain, Size::Card).on_press(move || {
                wb.agents.menu.set(None);
                wb.agents.compact(&wb);
            }),
            ready,
        ))
        .into_element()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_ring_is_drawn_to_the_amount() {
        let (_, none) = super::ring_svgs(0., 14.);
        assert!(none.is_none());
        let (_, quarter) = super::ring_svgs(0.25, 14.);
        let quarter = quarter.unwrap();
        // A quarter from the top ends at the right, on the small arc.
        assert!(quarter.contains(" 0 0 1 12.444 7.000"), "{quarter}");
        let (_, most) = super::ring_svgs(0.75, 14.);
        assert!(most.unwrap().contains(" 0 1 1 "));
    }

    #[test]
    fn numbers_read_as_today() {
        assert_eq!(super::fine(3100), "3.1K");
        assert_eq!(super::fine(71_200), "71.2K");
        assert_eq!(super::dollars(0.001), "<$0.01");
        assert_eq!(super::dollars(1.844), "$1.84");
        assert_eq!(
            super::percent(&serde_json::json!({"context": 42})),
            Some(42.0)
        );
    }
}
