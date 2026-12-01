//! Where the image view meets `sandhill-imaging`'s review (question 491:
//! from Files, Make sandhill-imaging… shows the review in the file's own
//! tab). The review is the Guide's (Your images shows it the first time,
//! question 485): the same words and the same job, read for this window's
//! device.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_link::LOCAL;

use crate::look;
use crate::quick::guided::images::review::{ReviewActions, ReviewPage, review_view};
use crate::quick::single_cell::python::download::decimal_size;
use crate::quick::view::{gp, line, small_button};
use crate::welcome::widgets::Kind;
use crate::workbench::{Workbench, now_ms};

/// The review of `sandhill-imaging` for this device, in the file's tab
/// (`v-review`): its Cancel calls `cancel` (the tab goes back to "Sandhill
/// can't show this file yet"), and once the environment is made, `made`
/// (the file is opened again). While it is made, its progress.
pub fn files_review(wb: &Workbench, cancel: Rc<dyn Fn()>, made: Rc<dyn Fn()>) -> View {
    wb.images_review_for_files();
    let wb = wb.clone();
    view().child(dynamic(move || {
        let g = wb.guide.images.get();
        let p = gp();
        let device = crate::welcome::host_label(&wb.host);
        if let Some(running) = g
            .running
            .as_ref()
            .filter(|r| r.work == crate::quick::guided::images::Work::Tools)
        {
            let progress = crate::quick::guided::images::run::progress_line(&running.job.output)
                .unwrap_or_else(|| "Fetching Sandhill’s tested list for sandhill-imaging.".into());
            let elapsed = crate::units::duration(now_ms() - running.started_ms);
            return view()
                .gap(px(look::GAP_6))
                .child(
                    text(format!("Making sandhill-imaging · {elapsed} so far"))
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(move || px(look::small())),
                )
                .child(line(progress, p.muted))
                .child(line(
                    "The picture opens here once it is made; you can go on meanwhile.",
                    p.muted,
                ))
                .into_element();
        }
        let mut body = view().gap(px(look::GAP_8));
        if let Some((_, log)) = &g.failed {
            body = body
                .child(line("sandhill-imaging couldn’t be made.", p.err))
                .child(line(log.clone(), p.muted));
        }
        if let Some(error) = &g.error {
            body = body.child(line(error.clone(), p.err));
        }
        match &g.review {
            Some(Ok(review)) => {
                let (command, all, allow) = (wb.clone(), wb.clone(), wb.clone());
                let actions = ReviewActions {
                    command: Rc::new(move || {
                        command
                            .guide
                            .images
                            .update(|g| g.show_command = !g.show_command)
                    }),
                    all: Rc::new(move || all.guide.images.update(|g| g.show_all = !g.show_all)),
                    allow: Rc::new(move |on| allow.guide.images.update(|g| g.allow_node = on)),
                };
                body = body.child(review_view(
                    &ReviewPage {
                        review,
                        device: &device,
                        server: wb.host != LOCAL,
                        stats: g.stats.as_ref(),
                        show_command: g.show_command,
                        show_all: g.show_all,
                        allow_node: g.allow_node,
                    },
                    &actions,
                ));
                let ready =
                    review.tools.review.is_some() && (g.allow_node || review.scheduler.is_none());
                let (cancel, make, made) = (cancel.clone(), wb.clone(), made.clone());
                body = body.child(
                    view()
                        .flex_row()
                        .gap(px(look::GAP_8))
                        .child(
                            small_button("Cancel", Kind::Plain, true, move || cancel())
                                .test_id("image-review-cancel"),
                        )
                        .child(
                            small_button(
                                "Make sandhill-imaging",
                                Kind::Primary,
                                ready && !g.sending,
                                move || make.images_make_then(made.clone()),
                            )
                            .test_id("image-review-make"),
                        ),
                );
            }
            Some(Err(err)) => body = body.child(line(err.clone(), p.err)),
            None => body = body.child(line("Reading what sandhill-imaging needs…", p.muted)),
        }
        body.into_element()
    }))
}

/// The size words for the missing readers' line, as the review measures
/// them for this device: `Some("about 192 MB")`; `None` until the review
/// is read.
pub fn files_size_line(wb: &Workbench) -> Option<String> {
    wb.images_review_for_files();
    wb.guide.images.with(|g| match &g.review {
        Some(Ok(r)) => {
            let bytes = r
                .measurement
                .as_ref()
                .map_or(r.tools.plan.download_bytes, |m| m.download_bytes);
            Some(format!("about {}", decimal_size(bytes)))
        }
        _ => None,
    })
}
