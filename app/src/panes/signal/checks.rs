//! The check aid's `signal` commands (`crate::checks`), for the phase 1
//! pictures and the drag measurement:
//!
//! - `open [PLACE]`: Show the Signal, as Read quality's button does, at a
//!   gene or place when given;
//! - `go TEXT`: TEXT typed in the field and ↵ pressed (a gene's name, a
//!   place);
//! - `groups` / `every`: the bar's Groups and Every sample;
//! - `zoom FACTOR`: − (2) and + (0.5) as the buttons, about the middle;
//! - `pan POINTS`: the view moved as a drag of POINTS does;
//! - `hover X`: the pointer X points across the signal (`off`: gone);
//! - `close`: the tab's ×; `pop-out`: ⋯'s Open in a New Window;
//! - `state`: logs the place, the rows, the scale, what was read and the
//!   states shown;
//! - `drag SECONDS`: drags the tracks back and forth for SECONDS, one move
//!   a display frame as a held drag does, and logs the pictures a second
//!   the tracks were drawn and the gaps between frames;
//! - `hand-drag SECONDS X Y`: the mouse pressed at (X, Y), points from the
//!   top left of the window's content, moved once a display frame back
//!   and forth for SECONDS and let go, each move posted as the system
//!   posts it; logs the moves the tracks followed and the pictures drawn
//!   a second.
//!
//! Phase 2's, for the list of changed regions:
//!
//! - `list`: logs the list (its state, filter, order, count, the row
//!   chosen, the band and the first rows kept);
//! - `step N`: ↓ pressed N times (↑ for a negative N), as the keys do;
//! - `pick N`: row N of the list (from 1) chosen, as a click does;
//! - `filter all|opened|closed`, `order biggest|certain`: the list's
//!   capsule and its order;
//! - `region ID`: a row's mark in the Guide's short table, the Signal
//!   opened at that region;
//! - `top`: logs the Guide's short table.
//!
//! Phase 3's, for the figures:
//!
//! - `save`: Save as Figure, as the bar's button does, waiting until R
//!   has drawn it (at most five minutes); logs what was saved and opened;
//! - `saved`: logs the figures saved from the Signal, and the step's own
//!   picture.
//!
//! Phase 4's, for Copy the Tracks to This Mac:
//!
//! - `copy-review [FOLDER]`: ⋯'s Copy the Tracks to This Mac…, the new
//!   folder going in FOLDER when given (as Choose… would set it); logs the
//!   review once its list is read;
//! - `copy-start`: the review's Copy the Tracks; logs the new folder;
//! - `copy-wait`: waits for the copy to end (at most thirty minutes) and
//!   logs its folder, files, bytes, seconds and how it ended;
//! - `copy-stop`: the copy card's Stop; `copy-cancel`: the review's
//!   Cancel. A `hold-copy` file in the check aid's folder holds the copy
//!   between two pieces, so it can be pictured under way.

use std::time::{Duration, Instant};

use nsh_core::prelude::*;

use super::Described;
use crate::workbench::Workbench;

pub async fn run(wb: &Workbench, arg: &str) -> Result<String, String> {
    let (command, rest) = arg.split_once(' ').unwrap_or((arg, ""));
    let rest = rest.trim();
    let tab = wb.signal.clone();
    let s = tab.inner();
    match command {
        "open" => {
            wb.show_signal((!rest.is_empty()).then(|| rest.to_string()));
            for _ in 0..200 {
                if matches!(
                    s.described.get_untracked(),
                    Described::Ready(_) | Described::Failed(_)
                ) && s.window.get_untracked().is_some()
                {
                    break;
                }
                timer(Duration::from_millis(50)).await;
            }
            settle(&tab).await;
            Ok(state(wb))
        }
        "go" => {
            s.text.set(rest.to_string());
            tab.go_to_typed(wb);
            timer(Duration::from_millis(300)).await;
            settle(&tab).await;
            Ok(state(wb))
        }
        "groups" | "every" => {
            s.every.set(command == "every");
            settle(&tab).await;
            Ok(state(wb))
        }
        "zoom" => {
            let factor: f64 = rest.parse().map_err(|_| "zoom FACTOR".to_string())?;
            tab.zoom(factor, 0.5);
            settle(&tab).await;
            Ok(state(wb))
        }
        "pan" => {
            let points: f64 = rest.parse().map_err(|_| "pan POINTS".to_string())?;
            tab.pan_points(points);
            settle(&tab).await;
            Ok(state(wb))
        }
        "hover" => {
            if rest == "off" {
                s.pointer.set(None);
            } else {
                let x: f64 = rest.parse().map_err(|_| "hover X".to_string())?;
                s.pointer.set(Some(x));
            }
            timer(Duration::from_millis(100)).await;
            Ok(state(wb))
        }
        "pop-out" => {
            super::ui::pop_out(wb, &tab);
            timer(Duration::from_millis(800)).await;
            Ok(format!("detached {}", s.detached.get_untracked()))
        }
        "close" => {
            wb.close_signal();
            Ok("closed".into())
        }
        "state" => Ok(state(wb)),
        "hand-drag" => {
            let v: Vec<f64> = rest
                .split_whitespace()
                .filter_map(|v| v.parse().ok())
                .collect();
            let [seconds, x, y] = v[..] else {
                return Err("hand-drag SECONDS X Y".into());
            };
            hand_drag(
                &tab,
                Duration::from_secs_f64(seconds.clamp(0.5, 30.0)),
                x,
                y,
            )
            .await
        }
        "drag" => {
            let seconds: f64 = rest.parse().unwrap_or(3.0);
            drag(&tab, Duration::from_secs_f64(seconds.clamp(0.5, 30.0))).await
        }
        "list" => Ok(list_state(wb)),
        "step" => {
            let n: i64 = rest.parse().map_err(|_| "step N".to_string())?;
            for _ in 0..n.unsigned_abs() {
                tab.step(wb, n.signum());
                timer(Duration::from_millis(60)).await;
            }
            settle_list(&tab).await;
            settle(&tab).await;
            Ok(list_state(wb))
        }
        "pick" => {
            let n: u32 = rest.parse().map_err(|_| "pick N".to_string())?;
            tab.pick(wb, n.saturating_sub(1));
            settle_list(&tab).await;
            settle(&tab).await;
            Ok(list_state(wb))
        }
        "filter" => {
            use sandhill_proto::SignalChangeFilter as F;
            let filter = match rest {
                "all" => F::All,
                "opened" => F::Opened,
                "closed" => F::Closed,
                _ => return Err("filter all|opened|closed".into()),
            };
            tab.set_filter(wb, filter);
            settle_list(&tab).await;
            Ok(list_state(wb))
        }
        "order" => {
            use sandhill_proto::SignalChangeOrder as O;
            let order = match rest {
                "biggest" => O::Biggest,
                "certain" => O::Certain,
                _ => return Err("order biggest|certain".into()),
            };
            tab.set_order(wb, order);
            settle_list(&tab).await;
            Ok(list_state(wb))
        }
        "region" => {
            wb.show_signal_region(rest.to_string());
            for _ in 0..200 {
                if s.changes.picked.get_untracked().is_some() {
                    break;
                }
                timer(Duration::from_millis(50)).await;
            }
            settle_list(&tab).await;
            settle(&tab).await;
            Ok(list_state(wb))
        }
        "save" => {
            if let Some(why) = wb.signal_figure_blocked() {
                return Err(why.to_string());
            }
            let view = tab.saved_view(wb).ok_or("the tab shows nothing to save")?;
            let name = view.name.clone();
            let place = view.place.clone();
            wb.signal_save_figure(view);
            timer(Duration::from_millis(200)).await;
            for _ in 0..3000 {
                if s.saving.get_untracked().is_none() {
                    break;
                }
                timer(Duration::from_millis(100)).await;
            }
            if let Some(state) = s.saving.get_untracked() {
                return Err(format!("still {state:?}"));
            }
            Ok(format!(
                "saved Signal at {name}: {}:{}-{} at {} bases a column; {}",
                place.chromosome,
                place.start,
                place.end,
                place.detail,
                saved(wb)
            ))
        }
        "saved" => Ok(saved(wb)),
        "top" => Ok(match wb.signal_top() {
            Some(top) => format!(
                "top: {}; {}",
                top.head.said(),
                top.rows
                    .iter()
                    .map(|r| format!("{} {} {}", r.id, r.gene, super::place::fold_said(r.fold)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            None => "top: none".into(),
        }),
        "copy-review" => {
            tab.copy_review(wb);
            if !rest.is_empty() {
                tab.copy_parent(std::path::PathBuf::from(rest));
            }
            for _ in 0..600 {
                if s.copy_review
                    .with_untracked(|r| r.as_ref().is_some_and(|r| r.listing.is_some()))
                {
                    break;
                }
                timer(Duration::from_millis(100)).await;
            }
            timer(Duration::from_millis(300)).await;
            Ok(copy_state(wb))
        }
        "copy-cancel" => {
            tab.copy_cancel();
            Ok(copy_state(wb))
        }
        "copy-start" => {
            tab.copy_start(wb);
            timer(Duration::from_millis(300)).await;
            Ok(copy_state(wb))
        }
        "copy-stop" => {
            let id = copy_card(wb).ok_or("no copy under way")?;
            super::copy::stop(wb.notice, id);
            Ok(copy_state(wb))
        }
        "copy-wait" => {
            for _ in 0..(30 * 60 * 5) {
                if !s.copying.get_untracked() {
                    break;
                }
                timer(super::copy::CHECK_EVERY).await;
            }
            Ok(copy_state(wb))
        }
        other => Err(format!("unknown signal command {other}")),
    }
}

/// The figures saved from the Signal and the step's own picture, as the
/// step keeps them.
fn saved(wb: &Workbench) -> String {
    wb.with_quick_untracked(|q| {
        let analysis = q.analysis.as_ref()?;
        let step = crate::quick::guided::step(analysis, sandhill_proto::GuidedStepId::Changed)?;
        let figures: Vec<String> = step
            .figures
            .iter()
            .filter(|f| {
                matches!(
                    f.plot,
                    Some(
                        sandhill_proto::QuickPlot::SignalView
                            | sandhill_proto::QuickPlot::SignalTop
                    )
                )
            })
            .map(|f| format!("{} ({})", f.label, f.file))
            .collect();
        Some(format!("signal figures: {}", figures.join(", ")))
    })
    .flatten()
    .unwrap_or_else(|| "signal figures: none".into())
}

/// Waits until nothing is asked for and the genes are read, at most ten
/// seconds.
async fn settle(tab: &super::SignalTab) {
    let s = tab.inner();
    for _ in 0..200 {
        timer(Duration::from_millis(50)).await;
        let busy = !s.cache_quiet() || s.genes_reading.get_untracked();
        if !busy {
            timer(Duration::from_millis(150)).await;
            if s.cache_quiet() {
                return;
            }
        }
    }
}

fn state(wb: &Workbench) -> String {
    let tab = &wb.signal;
    let s = tab.inner();
    let place = s
        .window
        .get_untracked()
        .map(|w| format!("{} ({})", w.said(), super::place::width_said(w.width)))
        .unwrap_or_else(|| "none".into());
    let described = match s.described.get_untracked() {
        Described::Idle => "idle".to_string(),
        Described::Reading => "reading".to_string(),
        Described::Failed(e) => format!("failed: {e}"),
        Described::Ready(d) => format!(
            "{} tracks, {} chromosomes, genes {} ({}), regions {}",
            d.tracks.len(),
            d.chromosomes.len(),
            d.genes.annotation,
            if d.genes.ready { "kept" } else { "not made" },
            d.regions.is_some()
        ),
    };
    let rows = untracked(|| tab.rows(wb));
    let names: Vec<String> = rows.iter().map(|r| r.name.clone()).collect();
    let genes = s
        .window
        .get_untracked()
        .map(|w| {
            untracked(|| tab.genes_in_view(&w))
                .iter()
                .map(|g| g.name.clone())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let regions = s
        .window
        .get_untracked()
        .map(|w| untracked(|| tab.regions_in_view(&w)).len())
        .unwrap_or(0);
    format!(
        "shown {}; open {}; place {place}; described {described}; every {}; rows {}; genes {}; open regions in view {regions}; area {:?}; waiting {}; away {}; pieces {}",
        s.shown.get_untracked(),
        s.open.get_untracked(),
        s.every.get_untracked(),
        names.join(", "),
        genes.join(", "),
        s.area.get_untracked(),
        s.waiting.get_untracked(),
        s.away.get_untracked(),
        s.kept_count(),
    )
}

/// A drag held for `length`: one move a display frame, back and forth a
/// screen's width, as a hand drags; how often the tracks were drawn and
/// the frames' gaps.
async fn drag(tab: &super::SignalTab, length: Duration) -> Result<String, String> {
    let s = tab.inner();
    let Some(from) = s.window.get_untracked() else {
        return Err("nothing in view".into());
    };
    let width = s.area.get_untracked().0.max(1.0);
    let drawn_before = s.drawn.get();
    s.dragging.set(true);
    let started = Instant::now();
    let mut frames: Vec<Instant> = Vec::new();
    let mut i = 0u64;
    while started.elapsed() < length {
        let at = next_frame().await;
        frames.push(at);
        // 12 points a frame, back and forth over a screen.
        let phase = (i as f64 * 12.0) % (2.0 * width);
        let x = if phase < width {
            phase
        } else {
            2.0 * width - phase
        };
        tab.pan_from(&from, x * from.width / width);
        i += 1;
    }
    s.dragging.set(false);
    let drawn = s.drawn.get() - drawn_before;
    let rows = s.rows_drawn();
    if frames.len() < 2 {
        return Err(format!("only {} frames", frames.len()));
    }
    let span = (frames[frames.len() - 1] - frames[0]).as_secs_f64();
    let mut gaps: Vec<f64> = frames
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).as_secs_f64() * 1000.0)
        .collect();
    gaps.sort_by(f64::total_cmp);
    let at = |q: f64| gaps[((gaps.len() - 1) as f64 * q).round() as usize];
    let pictures = drawn as f64 / rows.max(1) as f64;
    Ok(format!(
        "{} frames in {span:.2} s, {:.1} frames a second; track pictures drawn {drawn} ({rows} tracks, {:.1} a second each); gaps median {:.1} ms, 95% {:.1} ms, longest {:.1} ms",
        frames.len(),
        (frames.len() - 1) as f64 / span.max(1e-9),
        pictures / span.max(1e-9),
        at(0.5),
        at(0.95),
        gaps[gaps.len() - 1],
    ))
}

/// A drag by hand: the mouse held down on the tracks and moved once a
/// display frame, 12 points at a time back and forth over 480 points, each
/// move a posted system event that reaches the tracks as a real drag does;
/// then let go. Counts the frames, the moves the view followed and the
/// track pictures drawn.
async fn hand_drag(
    tab: &super::SignalTab,
    length: Duration,
    x: f64,
    y: f64,
) -> Result<String, String> {
    use crate::checks::{Mouse, mouse};
    let s = tab.inner();
    let post = |kind: Mouse, x: f64, y: f64| run_on_main_thread(move || mouse(kind, x, y));
    post(Mouse::Down, x, y)
        .await
        .map_err(|e| format!("{e:?}"))??;
    let drawn_before = s.drawn.get();
    let mut last = s.window.get_untracked();
    let (mut frames, mut followed) = (Vec::new(), 0u32);
    let started = Instant::now();
    let mut i = 0u64;
    while started.elapsed() < length {
        let at = next_frame().await;
        frames.push(at);
        let now = s.window.get_untracked();
        if now != last {
            followed += 1;
            last = now;
        }
        i += 1;
        let phase = (i as f64 * 12.0) % 960.0;
        let offset = if phase < 480.0 { phase } else { 960.0 - phase };
        // Posted without waiting for AppKit to take it, so the frames are
        // counted as the screen gives them, not as fast as posting is.
        drop(post(Mouse::Drag, x + offset, y));
    }
    post(Mouse::Up, x, y)
        .await
        .map_err(|e| format!("{e:?}"))??;
    let drawn = s.drawn.get() - drawn_before;
    let rows = s.rows_drawn().max(1);
    if frames.len() < 2 {
        return Err(format!("only {} frames", frames.len()));
    }
    let span = (frames[frames.len() - 1] - frames[0])
        .as_secs_f64()
        .max(1e-9);
    let mut gaps: Vec<f64> = frames
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).as_secs_f64() * 1000.0)
        .collect();
    gaps.sort_by(f64::total_cmp);
    let at = |q: f64| gaps[((gaps.len() - 1) as f64 * q).round() as usize];
    Ok(format!(
        "{} frames in {span:.2} s, {:.1} frames a second; the view followed {followed} moves ({:.1} a second); {rows} tracks drawn {:.1} times a second each; gaps median {:.1} ms, 95% {:.1} ms, longest {:.1} ms",
        frames.len(),
        (frames.len() - 1) as f64 / span,
        f64::from(followed) / span,
        drawn as f64 / rows as f64 / span,
        at(0.5),
        at(0.95),
        gaps[gaps.len() - 1],
    ))
}

/// Waits until the list is read and its view has gone where it goes, at
/// most ten seconds.
async fn settle_list(tab: &super::SignalTab) {
    let s = tab.inner();
    for _ in 0..200 {
        timer(Duration::from_millis(50)).await;
        let reading = matches!(
            s.changes.listed.get_untracked(),
            super::changed::Listed::Reading | super::changed::Listed::Idle
        );
        if !reading && !s.dragging.get_untracked() {
            timer(Duration::from_millis(250)).await;
            return;
        }
    }
}

fn list_state(wb: &Workbench) -> String {
    let tab = &wb.signal;
    let s = tab.inner();
    let c = &s.changes;
    let listed = match c.listed.get_untracked() {
        super::changed::Listed::Idle => "idle".to_string(),
        super::changed::Listed::Reading => "reading".to_string(),
        super::changed::Listed::NotRun => "not run".to_string(),
        super::changed::Listed::Failed(e) => format!("failed: {e}"),
        super::changed::Listed::Ready(head) => {
            format!("{} · {} in the list", head.said(), head.total)
        }
    };
    let band = c
        .band
        .get_untracked()
        .map(|b| super::place::place_said(&b.chromosome, b.start, b.end))
        .unwrap_or_else(|| "none".into());
    let place = s
        .window
        .get_untracked()
        .map(|w| format!("{} ({})", w.said(), super::place::width_said(w.width)))
        .unwrap_or_else(|| "none".into());
    let first: Vec<String> = c
        .block
        .get_untracked()
        .map(|b| {
            b.rows
                .iter()
                .take(5)
                .enumerate()
                .map(|(i, r)| {
                    format!(
                        "{}. {} {} {} {}",
                        b.offset as usize + i + 1,
                        r.id,
                        r.gene,
                        super::place::fold_said(r.fold),
                        super::place::padj_said(r.padj)
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let picked = c.picked.get_untracked().map(|at| {
        let row = c.row(at);
        format!(
            "{} ({})",
            at + 1,
            row.map(|r| format!("{} {}", r.id, r.gene))
                .unwrap_or_default()
        )
    });
    format!(
        "list {listed}; filter {:?}; order {:?}; picked {}; band {band}; place {place}; rows {}",
        c.filter.get_untracked(),
        c.order.get_untracked(),
        picked.unwrap_or_else(|| "none".into()),
        first.join(" | ")
    )
}

/// The copy card's id in the stack, while a copy is under way.
fn copy_card(wb: &Workbench) -> Option<u64> {
    wb.signal
        .inner()
        .copy_card
        .get()
        .filter(|id| wb.notice.copy(*id).is_some())
}

/// The review, the copy under way and how the last one ended.
fn copy_state(wb: &Workbench) -> String {
    let s = wb.signal.inner();
    let review = s.copy_review.get_untracked().map(|r| {
        let listing = match &r.listing {
            None => "reading".to_string(),
            Some(Err(err)) => format!("error {err}"),
            Some(Ok(copy)) => copy
                .files
                .iter()
                .map(|f| format!("{} {}", f.name, f.bytes))
                .collect::<Vec<_>>()
                .join(", "),
        };
        format!(
            "review into {} (free {:?}): {listing}",
            r.parent.display(),
            r.free
        )
    });
    let under_way = copy_card(wb).and_then(|id| wb.notice.copy(id)).map(|t| {
        format!(
            "copying {} of {} bytes, file {} of {} ({}){}",
            t.done,
            t.total,
            t.files_done + 1,
            t.files,
            t.file,
            if t.stopping { ", stopping" } else { "" }
        )
    });
    let copied = s.copied.borrow().as_ref().map(|c| {
        format!(
            "copied into {}: {} files, {} bytes in {:.1} s: {}",
            c.folder.display(),
            c.files,
            c.bytes,
            c.seconds,
            match &c.result {
                Ok(()) => "done".to_string(),
                Err(err) => err.clone(),
            }
        )
    });
    [review, under_way, copied]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("; ")
}
