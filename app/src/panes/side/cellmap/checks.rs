//! The cell map's commands for the check aid (`cellmap COMMAND` in
//! `src/checks.rs`), acting on the map tab shown:
//!
//! - `made-up N`: a map of N made-up human blood cells (PBMC-like), read
//!   through the same code as a session's;
//! - `open PATH [EMBEDDING]`: the map of PATH (its parts joined by dots)
//!   in the Console's session, as Variables' map button opens it;
//! - `state`: what the map shows, its zoom, the cell under the pointer,
//!   the frames drawn and the wheel turns and pinches it heard;
//! - `fit`, `zoom FACTOR [X Y]`, `pan DX DY`: as Fit, a pinch about X Y
//!   (the middle by default) and a drag;
//! - `colour NAME`, `embedding NAME [A B]`: the panel's column, the menu's
//!   embedding and components;
//! - `gene NAME [K]`: the panel's gene, the Kth of those that share the
//!   name; `matrix WORDS`: the panel's menu of where genes are read from
//!   ("raw", "RNA · data"); `find TEXT`: typed into the panel's field;
//!   `labels on|off`: names written on the map; `give-up`: the × beside
//!   what the map waits for;
//! - `session busy|free|run|values|layout|removed`: what the made-up cells' session
//!   does: runs code, stops, finishes a run that changed nothing, the
//!   genes' values, or where the cells are; `takes SECONDS`: how long each
//!   of its answers takes;
//! - `hide LABEL`, `point LABEL|none`: a legend value pressed, pointed at;
//! - `hover X Y`: the pointer at X Y in the map: logs its tooltip;
//!   `hover-cell N`: the pointer on cell N (from 0);
//! - `lasso on|off`: the strip's button; `loop new|add|take X Y X Y …`: a
//!   loop let go of, through points of the view, and `loop-map` through
//!   the map's own; `draw …`: as `loop`, but not let go of yet;
//!   `escape`: what Escape lets go of;
//! - `picked FILE`: writes the cells picked, by number from 0, the loops
//!   they were picked with, and what Copy Names would copy, which goes on
//!   no clipboard;
//! - `send list|column|object [NAME]`: the Send popup opened with that
//!   choice; `send replace`: its tick; `send run`: its Send;
//! - `figure`: Save as Figure's popup opened, with its code; `figure draw`:
//!   its Draw; `figure code FILE`: writes its code;
//! - `dots FILE`: writes the dots the graphics card has, in their order: a
//!   line each with its place, its colour on white, and 1 for a picked one;
//! - `panel`: the panel shown or hidden; `pop-out`: Open in a New Window;
//! - `keep`: saves what the project keeps of the map at once, into the
//!   test copy's own home (the check aid saves nothing by itself), so a
//!   map closed and opened again reads it;
//! - `sweep SECONDS`: zooms in and out over the middle for SECONDS, as a
//!   pinch does, and logs the frames a second the graphics card drew.

use std::time::{Duration, Instant};

use nsh_core::prelude::*;

use sandhill_daemon::cellmap::pick::What;

use super::{
    Map, Source, Status,
    cells::MapView,
    lasso::{How, Loop},
};
use crate::workbench::Workbench;

pub(crate) async fn run(wb: &Workbench, arg: &str) -> Result<String, String> {
    let mut words = arg.split_whitespace();
    let command = words.next().unwrap_or_default();
    let rest: Vec<&str> = words.collect();
    let maps = &wb.side.data.maps;
    let number = |i: usize| -> Result<f64, String> {
        rest.get(i)
            .and_then(|v| v.parse::<f64>().ok())
            .ok_or_else(|| format!("{command}: expected a number"))
    };
    match command {
        "made-up" => {
            let n = number(0)? as usize;
            let made = std::rc::Rc::new(super::made_up::MadeUp::new(n));
            maps.open(wb, Source::MadeUp(made), vec!["cells".into()], None);
            return Ok(String::new());
        }
        "open" => {
            let (session, _) = wb.bottom.console.kernel().ok_or("No active kernel.")?;
            let path = rest
                .first()
                .ok_or("open: expected a path")?
                .split('.')
                .map(str::to_string)
                .collect();
            maps.open(
                wb,
                Source::Session(session),
                path,
                rest.get(1).map(|e| e.to_string()),
            );
            return Ok(String::new());
        }
        _ => {}
    }
    let map = maps.active_map().ok_or("No map tab is shown.")?;
    let s = &map.0;
    match command {
        "state" => Ok(state(&map)),
        "keep" => map.keep_now().map(|()| " → kept".into()),
        "fit" => {
            map.fit();
            Ok(String::new())
        }
        "zoom" => {
            let (w, h) = s.canvas.get_untracked();
            let at = match (number(1), number(2)) {
                (Ok(x), Ok(y)) => (x, y),
                _ => (w / 2.0, h / 2.0),
            };
            map.zoom(number(0)?, at);
            Ok(String::new())
        }
        "pan" => {
            map.pan(number(0)?, number(1)?);
            Ok(String::new())
        }
        "colour" => {
            let name = rest.first().ok_or("colour: expected a column")?;
            colour_by(wb, &map, super::Colouring::column(*name)).await
        }
        "gene" => {
            let name = rest.first().ok_or("gene: expected a gene")?;
            let nth = number(1).ok().map(|k| k as u32);
            let genes = s
                .genes
                .get_untracked()
                .ok_or("The genes are not read yet.")?;
            let gene = match nth {
                None => genes.named(name),
                Some(k) => (0..genes.len())
                    .filter_map(|i| genes.get(i))
                    .find(|g| g.name == *name && g.twin.is_some_and(|(nth, _)| nth == k)),
            };
            let gene = gene.ok_or("No one gene is called that.")?;
            colour_by(wb, &map, gene.colouring(&genes.matrix)).await
        }
        "matrix" => {
            let said = rest.join(" ");
            let matrix = s.description.with_untracked(|d| {
                let mut matrices = d.iter().flat_map(|d| &d.matrices).map(|m| &m.matrix);
                matrices
                    .find(|m| super::genes::matrix_said(m) == said)
                    .cloned()
            });
            map.set_matrix(wb, matrix.ok_or("No matrix is called that.")?);
            Ok(String::new())
        }
        "find" => {
            s.query.set(rest.join(" "));
            Ok(String::new())
        }
        "labels" => {
            map.set_labels(wb, rest.first() == Some(&"on"));
            Ok(String::new())
        }
        "give-up" => {
            map.give_up();
            Ok(String::new())
        }
        "session" | "takes" => {
            let Source::MadeUp(made) = &s.source else {
                return Err("Only made-up cells' session can be told what to do.".into());
            };
            if command == "takes" {
                made.takes
                    .set(Duration::from_secs_f64(number(0)?.clamp(0.0, 60.0)));
                return Ok(String::new());
            }
            let said = rest.first().copied().unwrap_or_default();
            made.busy.set(said == "busy");
            made.removed.set(said == "removed");
            match said {
                "busy" | "free" | "run" | "removed" => {}
                "values" => made.values.set(made.values.get() + 1),
                "layout" => made.layout.set(made.layout.get() + 1),
                _ => {
                    return Err(
                        "session: expected busy, free, run, values, layout or removed".into(),
                    );
                }
            }
            if said != "busy" {
                map.look_again(wb, false);
            }
            Ok(String::new())
        }
        "embedding" => {
            let name = rest
                .first()
                .ok_or("embedding: expected a name")?
                .to_string();
            let pair = match (number(1), number(2)) {
                (Ok(a), Ok(b)) => [a as u32, b as u32],
                _ => [1, 2],
            };
            map.set_embedding(wb, name, pair);
            Ok(String::new())
        }
        "hide" => {
            let label = rest.join(" ");
            s.hidden.update(|h| {
                if !h.remove(&label) {
                    h.insert(label.clone());
                }
            });
            Ok(String::new())
        }
        "point" => {
            let label = rest.join(" ");
            let at = s.values.with_untracked(|v| match v.as_deref() {
                Some(super::cells::Values::Category(c)) => {
                    c.labels.iter().position(|l| *l == label)
                }
                _ => None,
            });
            s.pointed.set(at.map(|i| i as u32));
            Ok(String::new())
        }
        "hover" | "hover-cell" => {
            let at = if command == "hover" {
                (number(0)?, number(1)?)
            } else {
                // Where cell N shows now.
                let cell = number(0)? as usize;
                let (_, view) = map.fitted(false).ok_or("The map isn't shown.")?;
                let [x, y] = s
                    .points
                    .with_untracked(|p| p.as_ref().and_then(|p| p.xy.get(cell).copied()))
                    .ok_or("No such cell.")?;
                view.to_screen((f64::from(x), f64::from(y)), s.canvas.get_untracked())
            };
            map.point_at(at);
            Ok(match s.hover.get_untracked() {
                Some((cell, _)) => {
                    let (name, value) = map.said(cell);
                    format!(
                        " → cell {cell}: {name}{}",
                        value.map(|v| format!(" · {v}")).unwrap_or_default()
                    )
                }
                None => " → no cell there".into(),
            })
        }
        "lasso" => {
            s.picking.lasso.set(rest.first() == Some(&"on"));
            Ok(String::new())
        }
        "loop" | "loop-map" | "draw" => {
            let how = match rest.first() {
                Some(&"new") => How::New,
                Some(&"add") => How::Add,
                Some(&"take") => How::Take,
                _ => return Err("loop: expected new, add or take".into()),
            };
            let numbers: Vec<f64> = (1..rest.len()).map(number).collect::<Result<_, _>>()?;
            let points = numbers.as_chunks::<2>().0.iter().map(|p| (p[0], p[1]));
            draw_loop(&map, how, points.collect(), command).await
        }
        "escape" => {
            map.step_back(wb);
            Ok(String::new())
        }
        "picked" => {
            let file = rest.first().ok_or("picked: expected a file")?;
            write_picked(wb, &map, file).await
        }
        "send" => send(wb, &map, &rest).await,
        "figure" => figure(wb, &map, &rest).await,
        "dots" => write_dots(&map, rest.first().ok_or("dots: expected a file")?),
        "panel" => {
            s.panel.update(|p| *p = !*p);
            Ok(String::new())
        }
        "pop-out" => {
            super::ui::pop_out(wb, &map);
            Ok(String::new())
        }
        "sweep" => sweep(&map, Duration::from_secs_f64(number(0)?.clamp(0.5, 60.0))).await,
        other => Err(format!("cellmap: no command {other:?}")),
    }
}

/// Picks a colouring and waits up to 10 seconds for the map to show it.
async fn colour_by(
    wb: &Workbench,
    map: &Map,
    colouring: super::Colouring,
) -> Result<String, String> {
    let started = Instant::now();
    map.colour_by(wb, colouring.clone());
    while started.elapsed() < Duration::from_secs(10) {
        if map.0.reads.borrow().shows(&colouring) {
            let ms = started.elapsed().as_millis();
            return Ok(format!(" → shown after {ms} ms"));
        }
        timer(Duration::from_millis(5)).await;
    }
    Ok(" → not shown yet".into())
}

/// Lets go of a loop through `points` and waits until its cells are picked
/// and drawn.
async fn draw_loop(
    map: &Map,
    how: How,
    points: Vec<(f64, f64)>,
    command: &str,
) -> Result<String, String> {
    let p = &map.0.picking;
    let (_, view) = map.fitted(false).ok_or("The map isn't shown.")?;
    let size = map.0.canvas.get_untracked();
    let first = *points.first().ok_or("loop: expected points")?;
    let drawn = if command == "loop-map" {
        Loop {
            how,
            points,
            closed: false,
        }
    } else {
        let mut drawn = Loop::new(how, first, view, size);
        for at in points {
            drawn.to(at, view, size);
        }
        drawn
    };
    p.drawing.set(Some(drawn));
    if command == "draw" {
        return Ok(String::new());
    }
    let started = Instant::now();
    map.close_loop().await;
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    let picked = p
        .pick
        .with_untracked(|p| p.as_ref().map_or(0, |p| p.cells.len()));
    Ok(format!(" → {picked} picked after {ms:.1} ms"))
}

async fn write_picked(wb: &Workbench, map: &Map, file: &str) -> Result<String, String> {
    let p = &map.0.picking;
    let cells: Vec<usize> = p
        .pick
        .with_untracked(|p| p.iter().flat_map(|p| p.cells.iter()).collect());
    let loops: Vec<_> = (p.loops.borrow().iter())
        .map(|l| serde_json::json!({"how": format!("{:?}", l.how), "points": l.points}))
        .collect();
    let started = Instant::now();
    let copied = map.names_to_copy(wb).await;
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    let (names, words) = copied.unzip();
    let said = p.said.get_untracked().map(|s| s.words);
    let all = serde_json::json!({
        "cells": cells, "loops": loops, "names": names, "words": words, "said": said,
        "hidden": map.0.hidden.get_untracked(),
    });
    std::fs::write(file, all.to_string()).map_err(|e| format!("{file}: {e}"))?;
    Ok(format!(
        " → {} cells; {words:?} after {ms:.0} ms; said {said:?}",
        cells.len()
    ))
}

async fn send(wb: &Workbench, map: &Map, rest: &[&str]) -> Result<String, String> {
    let sending = map.0.picking.sending;
    let started = Instant::now();
    let what = match rest.first() {
        Some(&"list") => What::List,
        Some(&"column") => What::Column,
        Some(&"object") => What::Object,
        Some(&"replace") => {
            let s = sending.get_untracked().ok_or("No popup is open.")?;
            s.replace.set(true);
            return Ok(String::new());
        }
        Some(&"run") => {
            map.send_now(wb).await;
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            let error = sending
                .get_untracked()
                .and_then(|s| s.error.get_untracked());
            return Ok(format!(" → after {ms:.0} ms; error {error:?}"));
        }
        _ => return Err("send: expected list, column, object, replace or run".into()),
    };
    if sending.with_untracked(Option::is_none) {
        map.ask_send(wb).await;
    }
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    let Some(s) = sending.get_untracked() else {
        let said = map.0.picking.said.get_untracked().map(|s| s.words);
        return Ok(format!(" → no popup; said {said:?}"));
    };
    batch(|| {
        s.what.set(what);
        if let Some(name) = rest.get(1) {
            s.name.set(name.to_string());
        }
    });
    let plan = untracked(|| s.plan());
    let chars = plan.code.chars().count();
    let code: String = plan.code.chars().take(1500).collect();
    Ok(format!(
        " → open after {ms:.0} ms; file {:?}; bad {:?}; {chars} characters:\n{code}",
        plan.file, plan.bad
    ))
}

async fn figure(wb: &Workbench, map: &Map, rest: &[&str]) -> Result<String, String> {
    let popup = map.0.picking.figure;
    let started = Instant::now();
    let ms = move || started.elapsed().as_secs_f64() * 1000.0;
    match rest.first() {
        Some(&"draw") => {
            map.draw_now(wb).await;
            let error = popup.get_untracked().and_then(|f| f.error.get_untracked());
            return Ok(format!(" → after {:.0} ms; error {error:?}", ms()));
        }
        None => map.ask_figure(wb).await,
        Some(_) => {}
    }
    let ms = ms();
    let said = map.0.picking.said.get_untracked().map(|s| s.words);
    let Some(open) = popup.get_untracked() else {
        return Ok(format!(" → no popup after {ms:.0} ms; said {said:?}"));
    };
    let draft = untracked(|| map.draft(&open)).ok_or("The map isn't shown.")?;
    if let (Some(&"code"), Some(file)) = (rest.first(), rest.get(1)) {
        std::fs::write(file, &draft.code).map_err(|e| format!("{file}: {e}"))?;
    }
    Ok(format!(
        " → open after {ms:.0} ms; lacks {:?}; fades {}; file {:?}:\n{}",
        draft.lacks,
        draft.fades,
        draft.file,
        draft.code.chars().take(3000).collect::<String>()
    ))
}

fn write_dots(map: &Map, file: &str) -> Result<String, String> {
    use std::fmt::Write as _;
    let dots = map.0.scene.dots();
    let mut lines = String::with_capacity(dots.len() * 40);
    for ([x, y], colour, dimmed) in &dots {
        let (colour, on) = (super::colour::on_paper(*colour), u8::from(!dimmed));
        writeln!(lines, "{x:?} {y:?} {colour} {on}").map_err(|e| e.to_string())?;
    }
    std::fs::write(file, lines).map_err(|e| format!("{file}: {e}"))?;
    Ok(format!(" → {} dots", dots.len()))
}

/// One line of what the map shows.
pub(super) fn state(map: &Map) -> String {
    let s = &map.0;
    let (cells, drawn, missing) = s
        .points
        .with_untracked(|p| p.as_ref().map(|p| (p.len(), p.drawn(), p.missing)))
        .unwrap_or_default();
    let zoom = map
        .fitted(false)
        .map(|(fit, view)| format!("{:.2}", view.scale / fit.scale))
        .unwrap_or_else(|| "-".into());
    let hover = s.hover.get_untracked().map(|(cell, _)| {
        let (name, value) = map.said(cell);
        format!(
            "{name}{}",
            value.map(|v| format!(" · {v}")).unwrap_or_default()
        )
    });
    let values = s.values.with_untracked(|v| match v.as_deref() {
        Some(super::cells::Values::Category(c)) => format!("{} values", c.labels.len()),
        Some(super::cells::Values::Number(n)) => format!(
            "numbers {}..{}",
            super::cells::number_said(n.low),
            super::cells::number_said(n.high)
        ),
        None => "none".into(),
    });
    let status = match s.status.get_untracked() {
        Status::Shown => "shown".to_string(),
        other => format!("{other:?}"),
    };
    format!(
        " → {status}; title {:?}; {cells} cells, {drawn} drawn, {missing} without a position; \
         embedding {:?} {:?}; colour {:?} ({values}); hidden {:?}; names {}; zoom {zoom}; \
         canvas {:?}; hover {hover:?}; note {:?}; trouble {}; graphics card {}; frames {}; wheels {}; pinches {}; \
         keyboard {}; window {}; round {}; waiting {:?}; labels {}; matrix {}; genes {}; \
         lasso {}; picked {}; said {:?}",
        map.title(),
        s.embedding.get_untracked(),
        s.components.get_untracked(),
        s.coloured
            .with_untracked(|c| c.as_ref().map(|c| c.said.clone())),
        s.hidden.get_untracked(),
        if s.names.with_untracked(Option::is_some) {
            "read"
        } else {
            "not yet"
        },
        s.canvas.get_untracked(),
        s.note.get_untracked(),
        s.trouble.get_untracked(),
        if s.scene.answered() {
            "answered"
        } else {
            "silent"
        },
        s.scene.frames(),
        s.wheels.get(),
        s.pinches.get(),
        s.keys.get_untracked(),
        s.detached.get_untracked(),
        s.reads.borrow().round(),
        s.pending
            .with_untracked(|p| p.as_ref().map(|p| p.words.clone())),
        s.written
            .with_untracked(|w| w.as_ref().map_or(0, |w| w.names.len())),
        s.matrix
            .with_untracked(|m| m.as_ref().map_or("none".into(), super::genes::matrix_said)),
        s.genes
            .with_untracked(|g| g.as_ref().map_or(0, |g| g.len())),
        s.picking.lasso.get_untracked(),
        s.picking
            .pick
            .with_untracked(|p| p.as_ref().map_or(0, |p| p.cells.len())),
        s.picking
            .said
            .with_untracked(|s| s.as_ref().map(|s| s.words.clone())),
    )
}

/// Zooms in to 30 times and out again over the middle, a new view every
/// few milliseconds as a pinch sends them, and says how often the
/// graphics card drew.
async fn sweep(map: &Map, length: Duration) -> Result<String, String> {
    let s = &map.0;
    let (fit, _) = map.fitted(false).ok_or("The map isn't shown.")?;
    let started = Instant::now();
    while started.elapsed() < length {
        let t = started.elapsed().as_secs_f64();
        let wave = (1.0 - (std::f64::consts::TAU * t / 3.0).cos()) / 2.0;
        s.view.set(Some(MapView {
            scale: fit.scale * (30.0_f64.ln() * wave).exp(),
            ..fit
        }));
        timer(Duration::from_millis(4)).await;
    }
    let frames = s.scene.drawn_since(started);
    if frames.len() < 2 {
        return Err(format!("only {} frames drawn", frames.len()));
    }
    let span = (frames[frames.len() - 1] - frames[0]).as_secs_f64();
    let mut gaps: Vec<f64> = frames
        .windows(2)
        .map(|w| (w[1] - w[0]).as_secs_f64() * 1000.0)
        .collect();
    gaps.sort_by(f64::total_cmp);
    let at = |q: f64| gaps[((gaps.len() - 1) as f64 * q).round() as usize];
    let cells = s
        .points
        .with_untracked(|p| p.as_ref().map_or(0, |p| p.drawn()));
    Ok(format!(
        " → {cells} cells: {} frames in {span:.2} s, {:.1} frames a second; gaps median {:.1} ms, \
         95th {:.1} ms, longest {:.1} ms, {} over 25 ms",
        frames.len(),
        (frames.len() - 1) as f64 / span.max(1e-9),
        at(0.5),
        at(0.95),
        gaps[gaps.len() - 1],
        gaps.iter().filter(|g| **g > 25.0).count(),
    ))
}
