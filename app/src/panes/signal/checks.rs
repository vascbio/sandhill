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
        other => Err(format!("unknown signal command {other}")),
    }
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
