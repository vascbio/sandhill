//! The check aid's `image …` commands (`crate::checks`), so the image
//! view's screenshots can be driven without clicks:
//!
//! - `image field PROJECT FIELD`: open an analysis's field as the Guide
//!   does ([`super::open_field`]);
//! - `image channel N on|off`, `image range N LOW HIGH`, `image auto`,
//!   `image same on|off`: the Channels section (N from 1);
//! - `image z projection|N`: the Z section (N from 1);
//! - `image next|previous|next-sample|previous-sample|next-flagged`: the
//!   keys and Next Flagged;
//! - `image filter all|flagged|left-out|SAMPLE|GROUP`: the strip's filter;
//! - `image zoom fit|X`: Fit, or X points a pixel (1 is Actual Size);
//!   `image hand`: the hand on or off;
//! - `image pointer X Y`: as if the pointer rested at that full-resolution
//!   pixel;
//! - `image cells on|off`, `image by found|first|second|both`, `image
//!   layer cell|nucleus`: the Cells section's switch, Outlines by and
//!   Cell or Nucleus; `image tool
//!   look|remove|merge|split|draw|exclude`: the bar's fixing tools; `image
//!   click X Y`: a click at that full-resolution pixel, by the tool;
//!   `image finish`: Return (Merge's two cells, Draw's outline closed);
//! - `image series N`: a file's series N (from 1);
//! - `image pyramid make|not-now`: the untiled file's question;
//! - `image make`, `image cancel`: the missing state's Make
//!   sandhill-imaging… and the review's Cancel; `image made`: as if the
//!   review had made it;
//! - `image state`: log what is shown.

use anyhow::{Context, Result, bail};
use sandhill_proto::ImageRange;

use super::{Doc, Filter, view};
use crate::workbench::Workbench;

fn doc(wb: &Workbench) -> Result<Doc> {
    wb.images
        .doc
        .get_untracked()
        .context("no image tab is shown")
}

fn number<T: std::str::FromStr>(word: Option<&str>, what: &str) -> Result<T> {
    word.and_then(|w| w.parse().ok())
        .with_context(|| format!("give {what} as a number"))
}

/// Runs `image ARGS`; what it says is added to the log's `did:` line.
pub fn run(wb: &Workbench, args: &str) -> Result<String> {
    let mut words = args.split_whitespace();
    let command = words.next().unwrap_or("state");
    match command {
        "field" => {
            let project = words.next().context("image field PROJECT FIELD")?;
            let field = words.next().context("image field PROJECT FIELD")?;
            super::open_field(wb, project.to_string(), field.to_string());
        }
        "channel" => {
            let doc = doc(wb)?;
            let n: usize = number(words.next(), "the channel")?;
            let on = match words.next() {
                Some("on") => true,
                Some("off") => false,
                _ => bail!("image channel N on|off"),
            };
            super::set_on(&doc, n.checked_sub(1).context("channels count from 1")?, on);
        }
        "range" => {
            let doc = doc(wb)?;
            let n: usize = number(words.next(), "the channel")?;
            let low: f64 = number(words.next(), "the low end")?;
            let high: f64 = number(words.next(), "the high end")?;
            super::set_range(
                &doc,
                n.checked_sub(1).context("channels count from 1")?,
                ImageRange { low, high },
            );
        }
        "auto" => super::auto(&doc(wb)?),
        "same" => {
            let doc = doc(wb)?;
            match words.next() {
                Some("on") => super::set_same(&doc, true),
                Some("off") => super::set_same(&doc, false),
                _ => bail!("image same on|off"),
            }
        }
        "z" => {
            let doc = doc(wb)?;
            match words.next() {
                Some("projection") => doc.slice.set(None),
                word => {
                    let n: u32 = number(word, "the slice")?;
                    doc.slice
                        .set(Some(n.checked_sub(1).context("slices count from 1")?));
                }
            }
        }
        "next" => super::step(wb, &doc(wb)?, 1, 0),
        "previous" => super::step(wb, &doc(wb)?, -1, 0),
        "next-sample" => super::step(wb, &doc(wb)?, 0, 1),
        "previous-sample" => super::step(wb, &doc(wb)?, 0, -1),
        "next-flagged" => super::next_flagged(wb, &doc(wb)?),
        "filter" => {
            let doc = doc(wb)?;
            let rest: Vec<&str> = words.collect();
            let name = rest.join(" ");
            let filter = match name.as_str() {
                "all" => Filter::All,
                "flagged" => Filter::Flagged,
                "left-out" => Filter::LeftOut,
                other => {
                    let strip = doc.strip.get_untracked().context("no analysis strip")?;
                    if strip.samples.iter().any(|s| s == other) {
                        Filter::Sample(other.to_string())
                    } else if strip.groups.iter().any(|g| g == other) {
                        Filter::Group(other.to_string())
                    } else {
                        bail!("no sample or group is called {other}")
                    }
                }
            };
            doc.filter.set(filter);
        }
        "zoom" => {
            let doc = doc(wb)?;
            match words.next() {
                Some("fit") => view::fit(&doc),
                word => view::zoom_to(&doc, number(word, "the zoom")?),
            }
        }
        "hand" => doc(wb)?.hand.update(|h| *h = !*h),
        // `image panel Y`: the right side scrolled to Y points.
        "panel" => {
            let y: f32 = number(words.next(), "the scroll")?;
            let to = nsh_core::prelude::point(nsh_core::prelude::px(0.0), nsh_core::prelude::px(y));
            doc(wb)?.side.scroll_to(to, false);
        }
        "pointer" => {
            let doc = doc(wb)?;
            let x: u32 = number(words.next(), "x")?;
            let y: u32 = number(words.next(), "y")?;
            doc.pointer.set(Some((x, y)));
        }
        "cells" => {
            let doc = doc(wb)?;
            let on = match words.next() {
                Some("on") => true,
                Some("off") => false,
                _ => bail!("image cells on|off"),
            };
            doc.cells.on.set(on);
        }
        "by" => {
            use super::cells::By;
            let doc = doc(wb)?;
            doc.cells.by.set(match words.next() {
                Some("first") => By::First,
                Some("second") => By::Second,
                Some("both") => By::Both,
                _ => By::Found,
            });
        }
        "layer" => {
            let doc = doc(wb)?;
            doc.cells.nucleus.set(match words.next() {
                Some("nucleus") => true,
                Some("cell") => false,
                _ => bail!("image layer cell|nucleus"),
            });
        }
        "tool" => {
            use super::cells::Tool;
            let doc = doc(wb)?;
            let tool = match words.next() {
                Some("remove") => Tool::Remove,
                Some("merge") => Tool::Merge,
                Some("split") => Tool::Split,
                Some("draw") => Tool::Draw,
                Some("exclude") => Tool::Exclude,
                _ => Tool::Look,
            };
            doc.cells.reset();
            doc.cells.tool.set(tool);
        }
        "click" => {
            let doc = doc(wb)?;
            let x: u32 = number(words.next(), "x")?;
            let y: u32 = number(words.next(), "y")?;
            let field = doc.opened.get_untracked().context("the file isn't open")?;
            let (w, h) = (field.field.width, field.field.height);
            if x >= w || y >= h {
                bail!("{x}, {y} is outside the field ({w} by {h} pixels)");
            }
            doc.pointer.set(Some((x, y)));
            doc.cells.over.set(true);
            super::cells::press(wb, &doc);
        }
        "finish" => super::cells::finish(wb, &doc(wb)?),
        "series" => {
            let doc = doc(wb)?;
            let n: usize = number(words.next(), "the series")?;
            let opened = doc.opened.get_untracked().context("the file isn't open")?;
            let series = opened
                .series
                .get(n.checked_sub(1).context("series count from 1")?)
                .and_then(|f| f.planes.first())
                .map(|p| p.series)
                .context("the file has no such series")?;
            super::go_series(wb, &doc, series);
        }
        "make" => super::make(&doc(wb)?),
        "pyramid" => {
            let doc = doc(wb)?;
            match words.next() {
                Some("make") => super::pyramid::make(wb, &doc),
                Some("not-now") => doc.pyramid.state.set(super::pyramid::State::NotNow),
                _ => bail!("image pyramid make|not-now"),
            }
        }
        "cancel" => super::cancel_review(&doc(wb)?),
        "made" => super::made(wb, &doc(wb)?),
        "state" => {
            return Ok(match wb.images.doc.get_untracked() {
                Some(doc) => format!(" → {}", view::describe(wb, &doc)),
                None => " → no image tab is shown".into(),
            });
        }
        other => bail!("unknown image command {other}"),
    }
    Ok(String::new())
}
