//! Find the cells (drawn as `f-first`, `f-server`, `f-change`, `f-try`,
//! `f-try-cult`, `f-running`, `f-stopask`, `f-done`, `f-cellpose` and the
//! failures; questions 503 to 506): what it will do, the review of what is
//! added to sandhill-imaging (it follows the finder), Change…, Try on a Few
//! Fields beside the main action, a row per sample while it runs, each
//! failure with one way forward, and the numbers once found.

use nsh_core::prelude::*;
use sandhill_proto::{CellDevice, CellFinder, GuidedStepId, ImageRole, ReadsToolsState};

use super::super::bundle_send::{BundleSend, DOWNLOAD_AND_SEND};
use super::super::cells::{AfterTools, FindDraft};
use super::super::cells_words as cw;
use super::super::facts::{self, CellProgress, CellRun, Failure, FindFacts};
use super::super::{Work, words};
use super::addon::{self, AddOnActions};
use super::{
    Actions, Mark, Page, WIDE, bar, makes, mark_line, muted, plain_bar, running_footer, split,
    tile, toggle,
};
use crate::images::outlines::OutlineSpec;
use crate::look;
use crate::quick::guided::count;
use crate::quick::guided::fitted::{self, Fitted, Held, col, said};
use crate::quick::guided::reads::view::{ok_line, table_box, table_row, title, top};
use crate::quick::guided::view::{bold, column, look_at_note, prose, row, t};
use crate::quick::single_cell::python::download::decimal_size;
use crate::quick::view::{field, gp, line, pill, red_button, small_button, stop_button};
use crate::welcome::widgets::Kind;

/// What the step makes (`FIND_MAKES`).
const MAKES: &[(&str, &[(&str, &str)])] = &[
    (
        "Plots",
        &[
            (
                "Cells per field",
                "See each sample’s fields side by side; a field far below its sample stands out.",
            ),
            (
                "Nucleus sizes",
                "Check that the smallest-nucleus line sits below the real nuclei.",
            ),
        ],
    ),
    (
        "Tables",
        &[(
            "Cells",
            "One row per cell: field, sample, place, area, roundness and each channel’s brightness (cells.csv).",
        )],
    ),
    (
        "Files",
        &[(
            "Outlines",
            "Each field’s cells and outlines in results/cells/, for the image view and for QuPath.",
        )],
    ),
];

/// Image quality is done: cells can be found.
fn ready(page: &Page) -> bool {
    crate::quick::guided::finished(page.status(GuidedStepId::ImageQuality))
}

/// The failure to show: the find job's, else the add-on job's.
fn failure<'a>(page: &'a Page) -> Option<(Failure, Option<&'a CellProgress>)> {
    let c = &page.g.cells;
    if page.g.running.is_some() {
        return None;
    }
    if let Some(p) = &c.progress
        && matches!(p.state.as_str(), "failed" | "stopped")
    {
        let f = p.failure.clone().unwrap_or(Failure {
            kind: if p.state == "stopped" {
                "interrupted".into()
            } else {
                String::new()
            },
            message: String::new(),
            devices: Vec::new(),
        });
        return Some((f, Some(p)));
    }
    if let Some(tools) = &c.tools
        && matches!(tools.state.as_str(), "failed" | "stopped")
        && tools.layer != "readers"
        && matches!(page.g.failed, Some((Work::Tools, _)))
    {
        return tools.failure.clone().map(|f| (f, None));
    }
    match &page.g.failed {
        Some((Work::Trial | Work::Find, log)) => Some((
            Failure {
                kind: String::new(),
                message: log.clone(),
                devices: Vec::new(),
            },
            None,
        )),
        _ => None,
    }
}

pub fn find_body(page: &Page, a: &Actions, history: Option<View>) -> View {
    if super::skipped_step(page, GuidedStepId::FindCells) {
        return super::skipped_body(page, GuidedStepId::FindCells);
    }
    let p = gp();
    let c = &page.g.cells;
    let find = facts::find(page.analysis);
    let mut body = column()
        .gap(px(look::GAP_8))
        .test_id("find-cells")
        .child(title(if c.dab_bands.is_some() {
            "Prepare manual marking"
        } else {
            "Find the cells"
        }));
    if let Some(error) = &page.g.error {
        body = body.child(line(error.clone(), p.err).max_w(px(WIDE)));
    }
    let settings = &c.settings;
    body = body.child(if c.dab_bands.is_some() {
        prose("Prepare blank fields for marking. You choose each nucleus and its grade. No automatic finding or stain scoring.")
    } else {prose(cw::find_prose(page.imaging, settings))});
    if let Some(draft) = &c.change {
        body = body.child(change_form(page, a, draft));
        if draft.finder == CellFinder::Cellpose && !c.ready(CellFinder::Cellpose) {
            body = body.child(review(page, a, CellFinder::Cellpose));
        }
    }
    if page.g.running(Work::Tools) && c.after_tools.is_some() {
        return body.child(adding(page));
    }
    if page.g.running(Work::Trial) || page.g.running(Work::Find) {
        return body.child(running(page));
    }
    if let Some((f, progress)) = failure(page) {
        body = body.child(failure_card(page, a, &f, progress));
    }
    if c.dab_bands.is_some() {
        if let Some(run) = find.full.as_ref() {
            if let Some([marker, batch, rule, controls]) = &run.settings.dab_rule {
                body = body
                    .child(bold(format!("Locked · {marker} · {batch}")))
                    .child(prose(rule))
                    .child(prose(controls));
            }
            return body.child(muted(format!(
                "{} fields ready. Continue to mark nuclei.",
                run.fields.len()
            )));
        }
        if let Some(inputs) = c.dab_rule {
            body=body.child(prose("Use one marker and batch per analysis. Check exposure and overlapping photos before marking. These rules are locked when you prepare the fields. Start a separate analysis for different rules."));
            for (label, value) in [
                "Marker",
                "Batch",
                "Which nuclei count and what to exclude",
                "Control photo names and examples for grades 0–3",
            ]
            .into_iter()
            .zip(inputs)
            {
                body = body.child(bold(label)).child(field(value, label).w_full());
            }
        }
        if !c.ready(CellFinder::Classical) {
            body = body.child(review(page, a, CellFinder::Classical));
        }
        return body;
    }
    if let Some(trial) = find.trial.as_ref() {
        body = body.child(trial_view(page, a, &find, trial));
    }
    if let Some(run) = find.full.as_ref() {
        return done(page, a, run, body, history);
    }
    if find.trial.is_none() {
        body = body.child(
            t(cw::find_sentence(
                page.imaging,
                settings,
                page.device,
                page.server,
            ))
            .max_w(px(WIDE))
            .test_id("find-sentence"),
        );
        if !ready(page) {
            body = body.child(muted(
                "Check the images first: Image quality comes before cells are found.",
            ));
        }
        if c.change.is_none() || settings.finder != CellFinder::Cellpose {
            body = body.child(review(page, a, settings.finder));
        }
        if settings.finder == CellFinder::InstanSeg {
            body = body
                .children(nvidia_line(page, a))
                .children(addon::addon_card(page, a));
        }
        body = body.child(makes(MAKES));
    }
    body
}

/// A server with an NVIDIA card (drawn as `nvLine`, question 546): cells
/// are found on its processor, and Use the NVIDIA Card… offers the card
/// with NVIDIA's licence shown first; once added, the card is used until
/// Use the Processor.
fn nvidia_line(page: &Page, a: &Actions) -> Option<View> {
    if !page.server || page.g.addon.is_some() {
        return None;
    }
    let stats = page.g.stats.as_ref()?;
    let card = stats
        .gpus
        .iter()
        .find(|g| g.name.to_ascii_uppercase().contains("NVIDIA"))?;
    let p = gp();
    let on_card = page.g.cells.settings.device == CellDevice::Nvidia;
    let mut v = column()
        .gap(px(look::GAP_4))
        .max_w(px(WIDE))
        .test_id("find-nvidia")
        .child(super::super::review::section("Graphics chip"));
    if on_card {
        let back = a.cells.act(|wb| wb.images_use_processor());
        v = v.child(
            row()
                .child(
                    ok_line(format!(
                        "{}: cells are found on its NVIDIA card ({}).",
                        page.device, card.name
                    ))
                    .flex_1()
                    .min_w(px(0.0)),
                )
                .child(
                    small_button("Use the Processor", Kind::Plain, true, move || back())
                        .test_id("find-use-processor"),
                ),
        );
    } else {
        let open = a
            .cells
            .act(|wb| wb.images_addon_open(sandhill_proto::ImagingAddon::Nvidia));
        v = v
            .child(ok_line(format!(
                "{}: cells are found on its processor ({} cores).",
                page.device, stats.cpu.cores
            )))
            .child(
                row()
                    .child(
                        line(
                            format!(
                                "{} has an NVIDIA card ({}). Using it adds NVIDIA’s libraries under NVIDIA’s licence.",
                                page.device, card.name
                            ),
                            p.muted,
                        )
                        .flex_1()
                        .min_w(px(0.0)),
                    )
                    .child(
                        small_button("Use the NVIDIA Card…", Kind::Plain, !page.sending(), move || {
                            open()
                        })
                        .test_id("find-nvidia-open"),
                    ),
            );
    }
    Some(v)
}

/// The add-on's review for `finder`, or a line saying it is there.
fn review(page: &Page, a: &Actions, finder: CellFinder) -> View {
    let p = gp();
    let c = &page.g.cells;
    match c.review_for(finder) {
        None if c.reviewing => view().child(muted("Reading what cell finding needs…")),
        None => view(),
        Some(Err(err)) => {
            let retry = a.cells.act(move |wb| wb.images_cell_plan(finder));
            column()
                .child(
                    line(
                        format!("The add-on’s review couldn’t be read: {err}"),
                        p.err,
                    )
                    .max_w(px(WIDE)),
                )
                .child(
                    small_button("Try Again", Kind::Plain, true, move || retry())
                        .test_id("find-review-retry"),
                )
        }
        Some(Ok(r)) if r.imaging.tools.plan.state == ReadsToolsState::Ready => ok_line(format!(
            "{} is in sandhill-imaging on {}.",
            match finder {
                CellFinder::InstanSeg => "Cell finding with InstanSeg",
                CellFinder::Classical => "The classical way",
                CellFinder::Cellpose => "Cellpose",
            },
            page.device
        ))
        .test_id("find-addon-ready"),
        Some(Ok(r)) => addon::review_view(
            page,
            r,
            finder,
            &AddOnActions {
                command: a.review_command.clone(),
            },
        ),
    }
}

/// While the add-on is put into sandhill-imaging.
fn adding(page: &Page) -> View {
    let c = &page.g.cells;
    let finder = c.review.as_ref().map(|(f, _)| *f).unwrap_or_default();
    let then = match c.after_tools {
        Some(AfterTools::Find) => " Then cells are found in every field.",
        Some(AfterTools::Trial) => " Then it is tried on a few fields.",
        _ => "",
    };
    column()
        .child(mark_line(
            Mark::Busy,
            format!(
                "Adding {} to sandhill-imaging on {}…",
                match finder {
                    CellFinder::InstanSeg => "cell finding",
                    CellFinder::Classical => "the classical way",
                    CellFinder::Cellpose => "Cellpose",
                },
                page.device
            ),
            false,
        ))
        .child(muted(format!(
            "The packages and the model are fetched and checked; you can go on meanwhile.{then}"
        )))
}

/// The run's top line and its rows, while cells are found.
fn running(page: &Page) -> View {
    let c = &page.g.cells;
    let Some(progress) = c.progress.as_ref() else {
        return mark_line(Mark::Busy, "Starting to find the cells…", false);
    };
    let elapsed = page
        .g
        .running
        .as_ref()
        .map(|r| crate::units::duration(page.now_ms - r.started_ms))
        .unwrap_or_default();
    let mut head = cw::running_line(progress);
    if !elapsed.is_empty() {
        head.push_str(&format!(" · {elapsed} so far"));
    }
    if let Some(left) = time_left(progress) {
        head.push_str(&format!(" · about {left} left"));
    }
    let mut v = column()
        .gap(px(look::GAP_8))
        .child(top(head, Some(cw::running_note(progress, page.device))));
    if page.g.cells.ready(page.g.cells.settings.finder) {
        v = v.child(ok_line(match page.g.cells.settings.finder {
            CellFinder::Classical => "The classical way is in sandhill-imaging.".to_string(),
            _ => "Cell finding is in sandhill-imaging; the model was checked by its SHA-256."
                .to_string(),
        }));
    }
    if !progress.trial {
        v = v.child(sample_rows(progress));
    }
    v
}

/// The time left, once a field is done: the mean time a field took.
fn time_left(progress: &CellProgress) -> Option<String> {
    let done = progress
        .fields
        .iter()
        .filter(|f| matches!(f.state.as_str(), "done" | "empty" | "skipped"))
        .count();
    let left = progress.fields.len().saturating_sub(done);
    if done == 0 || left == 0 || progress.trial {
        return None;
    }
    let ms = progress.elapsed_seconds as f64 * 1000.0 / done as f64 * left as f64;
    Some(crate::units::duration(ms as i64))
}

/// A row per sample: its state, its fields and its cells.
fn sample_rows(progress: &CellProgress) -> View {
    let mut table = Fitted::new(vec![
        col("Sample", 150.0),
        col("State", 140.0),
        col("Fields", 80.0).number(),
        col("Cells", 90.0).number(),
    ]);
    for (i, r) in progress.samples().iter().enumerate() {
        let (m, state) = match r.state {
            "done" => (Mark::Ok, "Found"),
            "running" => (Mark::Busy, "Finding cells"),
            "failed" => (Mark::No, "Stopped"),
            _ => (Mark::Later, "Waiting"),
        };
        let name = if r.role == ImageRole::Sample {
            r.sample.clone()
        } else {
            format!("{} (control)", r.sample)
        };
        let fields = if r.state == "running" {
            format!("{} of {}", r.fields_done, r.fields)
        } else {
            r.fields.to_string()
        };
        let cells = if r.cells > 0 {
            count(r.cells)
        } else {
            String::new()
        };
        let state = if r.state == "waiting" {
            fitted::muted(state)
        } else {
            said(state)
        };
        let mark = Held::new(super::mark(m), look::icon_small());
        table.row(
            table_row(false, i % 2 == 1),
            vec![
                said(name),
                Held::line(vec![mark, state]),
                said(fields),
                said(cells),
            ],
        );
    }
    table.draw(table_box().test_id("find-rows"), 0.0)
}

/// A failure, in its own words, with one way forward (question 506 for the
/// graphics chip).
fn failure_card(page: &Page, a: &Actions, f: &Failure, progress: Option<&CellProgress>) -> View {
    let p = gp();
    let c = &page.g.cells;
    let finder = c.settings.finder;
    let busy = page.sending() || page.g.running.is_some();
    let mut v = column()
        .gap(px(look::GAP_6))
        .test_id(&format!(
            "find-failure-{}",
            if f.kind.is_empty() { "other" } else { &f.kind }
        ))
        .child(bold(cw::failure_head(f, progress)));
    if !f.message.is_empty() {
        v = v.child(line(f.message.clone(), p.err).max_w(px(WIDE)));
    }
    let button = |label: &str, id: &str, act: super::Act| {
        small_button(label, Kind::Plain, !busy, move || act()).test_id(id)
    };
    let buttons = match f.kind.as_str() {
        "graphics_chip" | "mac_too_old" => {
            v = v.child(muted(
                "Finding all of them again on the processor keeps every sample found the same way; it takes longer.",
            ));
            let mut b = vec![button(
                "Find All Again on the Processor",
                "find-on-processor",
                a.cells.act(|wb| wb.images_find_on(CellDevice::Cpu)),
            )];
            if f.kind == "graphics_chip" {
                b.push(button(
                    "Try the Graphics Chip Again",
                    "find-on-chip",
                    a.cells.act(|wb| wb.images_find_on(CellDevice::Default)),
                ));
            }
            b
        }
        "checksum" | "no_network" => {
            let again = button(
                "Try Again",
                "find-tools-again",
                a.cells
                    .act(move |wb| wb.images_cell_make(finder, AfterTools::Find)),
            );
            if f.kind == "no_network" && page.server {
                // Download on This Mac and Send, as references are sent.
                v = v.child(muted(format!(
                    "Download it on This Mac and send it to {}; it is checked by its SHA-256 there.",
                    page.device
                )));
                let (send, stop) = (
                    a.cells.act(move |wb| wb.images_send_bundle(finder)),
                    a.cells.act(|wb| wb.images_stop_bundle()),
                );
                let send_button = |label: &str| {
                    let send = send.clone();
                    small_button(label, Kind::Plain, !page.sending(), move || send())
                        .test_id("find-send-bundle")
                };
                match &page.g.cells.send {
                    None => vec![send_button(DOWNLOAD_AND_SEND), again],
                    Some(BundleSend::Downloading { job, stopping }) => {
                        v = v.child(mark_line(
                            Mark::Busy,
                            "Downloading the add-on on This Mac…",
                            false,
                        ));
                        if let Some(last) = job.as_ref().and_then(|j| {
                            j.output
                                .lines()
                                .rev()
                                .find(|l| !l.trim().is_empty())
                                .map(str::to_owned)
                        }) {
                            v = v.child(muted(last));
                        }
                        vec![
                            stop_button("Stop Download", !*stopping, move || stop())
                                .test_id("find-send-stop"),
                        ]
                    }
                    Some(BundleSend::Sending {
                        received,
                        size,
                        stopping,
                    }) => {
                        v = v.child(mark_line(
                            Mark::Busy,
                            format!(
                                "Sending to {} · {} of {}",
                                page.device,
                                decimal_size(*received),
                                decimal_size(*size)
                            ),
                            false,
                        ));
                        vec![
                            stop_button("Stop Sending", !*stopping, move || stop())
                                .test_id("find-send-stop"),
                        ]
                    }
                    Some(BundleSend::Stopped(message)) => {
                        v = v.child(muted(*message));
                        vec![send_button("Send Again"), again]
                    }
                    Some(BundleSend::Failed(err)) => {
                        v = v.child(mark_line(
                            Mark::No,
                            format!("{DOWNLOAD_AND_SEND} stopped: {err}"),
                            true,
                        ));
                        vec![send_button(DOWNLOAD_AND_SEND), again]
                    }
                }
            } else {
                if f.kind == "no_network" {
                    v = v.child(muted(format!(
                        "{} needs to reach GitHub once to fetch the model; it is checked by its SHA-256.",
                        page.device
                    )));
                }
                vec![again]
            }
        }
        "environment" => vec![button(
            "Check and Repair",
            "find-repair",
            a.cells.act(move |wb| wb.images_cell_plan(finder)),
        )],
        "interrupted" => {
            v = v.child(muted(
                "Find the Cells Again starts the run from the first sample, with the same settings.",
            ));
            vec![button(
                "Find the Cells Again",
                "find-again-after-stop",
                a.cells.act(|wb| wb.images_find(false)),
            )]
        }
        _ => vec![button(
            "Find the Cells Again",
            "find-again-after-failure",
            a.cells.act(|wb| wb.images_find(false)),
        )],
    };
    let mut r = row();
    for b in buttons {
        r = r.child(b);
    }
    v.child(r)
}

/// Try on a Few Fields: the pictures with outlines, and what agreed.
fn trial_view(page: &Page, a: &Actions, find: &FindFacts, trial: &CellRun) -> View {
    let c = &page.g.cells;
    let fields: Vec<&str> = trial.fields.iter().map(|f| f.field.as_str()).collect();
    let samples = {
        let mut s: Vec<&str> = fields
            .iter()
            .filter_map(|id| page.imaging.fields.iter().find(|f| f.id == *id))
            .map(|f| f.sample.as_str())
            .collect();
        s.sort_unstable();
        s.dedup();
        s.len()
    };
    let instanseg =
        trial.settings.finder == CellFinder::InstanSeg && find.classical_trial.is_some();
    let seconds = c
        .progress
        .as_ref()
        .filter(|p| p.trial && p.state == "done")
        .map(|p| {
            format!(
                " · {}",
                crate::units::duration(p.elapsed_seconds as i64 * 1000)
            )
        })
        .unwrap_or_default();
    let unit = if page.imaging.samples.unit
        == Some(sandhill_proto::ImageSampleUnit::IndependentExperiment)
    {
        ("experiment", "experiments")
    } else {
        ("sample", "samples")
    };
    let head = format!(
        "Tried on {} from {}{seconds}",
        words::n(fields.len(), "field", "fields"),
        words::n(samples, unit.0, unit.1)
    );
    let sub = if instanseg {
        "With InstanSeg, and the classical way beside it.".to_string()
    } else {
        format!("With {}.", cw::finder_name(trial.settings.finder))
    };
    let show_classical = instanseg && c.show_classical;
    let mut pictures = row().items_start().gap(px(look::GAP_8));
    for id in &fields {
        let mut spec = OutlineSpec::new(
            page.g.project.clone().unwrap_or_default(),
            id.to_string(),
            page.imaging.revision,
        );
        spec.trial = true;
        spec.classical = show_classical;
        let open = a.open_field.clone();
        let field_id = id.to_string();
        pictures = pictures.child(
            column()
                .gap(px(look::GAP_2))
                .child(
                    view()
                        .on_press(move || open(field_id.clone()))
                        .child(a.cells.outlined(id.to_string(), 236.0, None, Some(spec))),
                )
                .child(t(words::field_place(page.imaging, id))),
        );
    }
    let mut v = column()
        .gap(px(look::GAP_8))
        .test_id("find-trial")
        .child(top(head, Some(sub)))
        .child(pictures);
    if instanseg {
        v = v.child(muted(if show_classical {
            "Showing the classical way’s outlines. Click a picture to open the field."
        } else {
            "Showing InstanSeg’s outlines. Click a picture to open the field."
        }));
    }
    if let Some(agreement) = &find.trial_agreement {
        v = v.child(mark_line(
            Mark::Ok,
            cw::agreement_line(agreement, fields.len()),
            false,
        ));
    }
    let busy = page.sending() || page.g.running.is_some();
    let mut buttons = row();
    let suggest = find
        .trial_agreement
        .as_ref()
        .is_some_and(|t| t.suggest_classical)
        && c.settings.finder == CellFinder::InstanSeg
        && !c.settings_set;
    if suggest {
        let (classical, keep) = (
            a.cells
                .act(|wb| wb.images_use_finder(CellFinder::Classical)),
            a.cells
                .act(|wb| wb.images_use_finder(CellFinder::InstanSeg)),
        );
        buttons = buttons
            .child(
                small_button("Use the Classical Way", Kind::Plain, !busy, move || {
                    classical()
                })
                .test_id("find-use-classical"),
            )
            .child(
                small_button("Keep InstanSeg", Kind::Plain, !busy, move || keep())
                    .test_id("find-keep-instanseg"),
            );
    }
    if find.can_try_other_fields {
        let other = a.cells.act(|wb| wb.images_try_other_fields());
        buttons = buttons.child(
            small_button("Try Other Fields", Kind::Plain, !busy, move || other())
                .test_id("find-try-other"),
        );
    }
    if instanseg {
        let flip = a
            .cells
            .act(move |wb| wb.images_show_classical(!show_classical));
        buttons = buttons.child(
            small_button(
                if show_classical {
                    "Show InstanSeg’s Outlines"
                } else {
                    "Show the Classical Way’s Outlines"
                },
                Kind::Plain,
                true,
                move || flip(),
            )
            .test_id("find-show-classical"),
        );
    }
    v.child(buttons)
}

/// Found: the numbers, cells per field, and what to look at.
fn done(page: &Page, a: &Actions, run: &CellRun, head: View, history: Option<View>) -> View {
    let imaging = page.imaging;
    let role = |id: &str| imaging.fields.iter().find(|f| f.id == id).map(|f| f.role);
    let sample_fields: Vec<_> = run
        .fields
        .iter()
        .filter(|f| role(&f.field) == Some(ImageRole::Sample))
        .collect();
    let cells: u64 = sample_fields.iter().map(|f| u64::from(f.cells)).sum();
    let median = cw::median(
        &mut sample_fields
            .iter()
            .map(|f| u64::from(f.cells))
            .collect::<Vec<_>>(),
    );
    let diameter = run
        .diameter()
        .map(|d| format!("{} µm", words::number(d, 1)))
        .unwrap_or_else(|| "—".into());
    let seconds = page
        .g
        .cells
        .progress
        .as_ref()
        .filter(|p| !p.trial && p.state == "done")
        .map(|p| p.elapsed_seconds);
    let chip = cw::chip_name(page.g.stats.as_ref());
    let results = column()
        .gap(px(look::GAP_8))
        .child(
            row()
                .gap(px(look::GAP_8))
                .child(tile(count(cells), "cells", None))
                .child(tile(sample_fields.len().to_string(), "fields", None))
                .child(tile(count(median), "a field (median)", None))
                .child(tile(diameter, "nucleus diameter", None)),
        )
        .child(
            t(cw::found_sentence(
                imaging,
                run,
                page.device,
                chip.as_deref(),
                seconds,
            ))
            .max_w(px(WIDE))
            .test_id("find-found"),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_end()
                .gap(px(look::GAP_12))
                .child(cells_per_field(page, run))
                .children(match &page.g.cells.found {
                    Some(Ok(found))
                        if page.g.cells.dab_bands.is_none()
                            || imaging.settings.manual_pixel_um.is_some() =>
                    {
                        Some(nucleus_sizes(found))
                    }
                    _ => None,
                }),
        )
        .children(cells_table(page, a));
    // The notes: the warnings first, as in every Guide (Juanjose,
    // 2026-12-07), then what was checked, and what to look at.
    let mut notes = column().gap(px(look::GAP_6));
    let mut checked = Vec::new();
    let empty: Vec<_> = run.fields.iter().filter(|f| f.cells == 0).collect();
    if empty.is_empty() {
        let markers = imaging
            .channel_map
            .iter()
            .filter(|m| m.use_as == sandhill_proto::ImageChannelUse::Marker)
            .count();
        checked.push(mark_line(
            Mark::Ok,
            format!(
                "Every field has nuclei; each cell is measured in {}.",
                match markers {
                    1 => "the marker channel".to_string(),
                    2 => "both marker channels".to_string(),
                    _ => format!("all {markers} marker channels"),
                }
            ),
            false,
        ));
    }
    checked.push(mark_line(
        Mark::Ok,
        if run.model.is_some() {
            "The model matched its SHA-256; the device and every setting are in the record."
        } else {
            "The device and every setting are in the record."
        },
        false,
    ));
    for (field, cells, sample_median) in low_fields(page, run) {
        notes = notes.child(mark_line(
            Mark::Warn,
            format!(
                "{} has {} cells, under a tenth of its sample’s median ({}). Check the cells shows it.",
                words::field_place(imaging, &field),
                count(cells),
                count(sample_median)
            ),
            true,
        ));
    }
    for f in &empty {
        let place = words::field_place(imaging, &f.field);
        let (show, ask) = (a.open_field.clone(), a.leave_out_ask.clone());
        let (id1, id2) = (f.field.clone(), f.field.clone());
        notes = notes
            .child(mark_line(
                Mark::Warn,
                format!(
                    "{place}: no nuclei found. It may show empty glass, or its nuclei channel may be missing."
                ),
                true,
            ))
            .child(
                row()
                    .child(
                        small_button("Show", Kind::Plain, true, move || show(id1.clone()))
                            .test_id("find-empty-show"),
                    )
                    .child(
                        small_button("Leave Out a Field…", Kind::Plain, !page.sending(), move || {
                            ask(id2.clone())
                        })
                        .test_id("find-empty-leave-out"),
                    ),
            );
        if let Some((asked, reason)) = &page.g.leave_out
            && *asked == f.field
        {
            notes = notes.child(super::quality::leave_out_row(page, a, asked, *reason));
        }
    }
    notes = notes.children(checked).child(look_at_note(
        if matches!(&page.g.cells.found, Some(Ok(f)) if !f.nucleus_sizes.is_empty()) {
            "The outlines, next, in Check the cells: patches from every sample, before anything is measured. In Nucleus sizes the dashed line is the smallest nucleus kept; real nuclei should sit to its right."
        } else {
            "The outlines, next, in Check the cells: patches from every sample, before anything is measured."
        },
    ))
    .children(history);
    split(page.wide, head, results, notes)
}

/// Sample fields with under a tenth of their sample's median: (field,
/// cells, the sample's median).
pub(super) fn low_fields(page: &Page, run: &CellRun) -> Vec<(String, u64, u64)> {
    let mut by_sample: std::collections::BTreeMap<&str, Vec<(&str, u64)>> = Default::default();
    for f in &run.fields {
        if let Some(field) = page.imaging.fields.iter().find(|x| x.id == f.field)
            && field.role == ImageRole::Sample
            && f.cells > 0
        {
            by_sample
                .entry(field.sample.as_str())
                .or_default()
                .push((f.field.as_str(), u64::from(f.cells)));
        }
    }
    let mut out = Vec::new();
    for fields in by_sample.values() {
        if fields.len() < 2 {
            continue;
        }
        let median = cw::median(&mut fields.iter().map(|f| f.1).collect::<Vec<_>>());
        for (id, cells) in fields {
            if *cells * 10 < median {
                out.push((id.to_string(), *cells, median));
            }
        }
    }
    out
}

/// Cells per field: a bar a field, side by side by sample, a field far
/// below its sample in the warning colour.
fn cells_per_field(page: &Page, run: &CellRun) -> View {
    let p = gp();
    const H: f32 = 110.0;
    const W: f32 = 360.0;
    let low: Vec<String> = low_fields(page, run).into_iter().map(|f| f.0).collect();
    // The fields in the record's order, samples first.
    let mut bars: Vec<(String, String, u32)> = Vec::new();
    for field in page
        .imaging
        .fields
        .iter()
        .filter(|f| f.role == ImageRole::Sample)
    {
        if let Some(found) = run.fields.iter().find(|f| f.field == field.id) {
            bars.push((field.id.clone(), field.sample.clone(), found.cells));
        }
    }
    let max = bars.iter().map(|b| b.2).max().unwrap_or(1).max(1);
    let n = bars.len().max(1) as f32;
    let bar_w = ((W - n * 2.0) / n).clamp(2.0, 14.0);
    let shades = [
        look::both(0x4c78a8, 0x7aa6d8),
        look::both(0x9ab7d6, 0x4c6f99),
    ];
    let mut chart = view()
        .flex_row()
        .items_end()
        .h(px(H))
        .gap(px(1.0))
        .px(px(look::GAP_6))
        .pt(px(look::GAP_6))
        .border_b(px(look::HAIRLINE))
        .border_b_color(p.line);
    let mut sample_ix = 0;
    let mut last: Option<&str> = None;
    for (id, sample, cells) in &bars {
        if last.is_some_and(|l| l != sample) {
            sample_ix += 1;
            chart = chart.child(view().w(px(3.0)).flex_none());
        }
        last = Some(sample);
        let colour = if low.contains(id) {
            p.warn
        } else {
            shades[sample_ix % 2]
        };
        chart = chart.child(
            view()
                .w(px(bar_w))
                .h(px(((H - look::GAP_6) * *cells as f32 / max as f32).max(1.0)))
                .flex_none()
                .bg(colour)
                .tooltip(look::tip(&format!(
                    "{}: {} cells",
                    words::field_place(page.imaging, id),
                    count(u64::from(*cells))
                ))),
        );
    }
    column()
        .gap(px(look::GAP_4))
        .test_id("find-cells-per-field")
        .child(
            view()
                .p(px(look::GAP_6))
                .rounded(px(look::CONTROL_RADIUS))
                .border(px(look::HAIRLINE))
                .border_color(p.line)
                .child(
                    row()
                        .justify_between()
                        .child(line(format!("{} cells", count(u64::from(max))), p.muted))
                        .child(line(format!("{} fields by sample", bars.len()), p.muted)),
                )
                .child(chart),
        )
        .child(t("Cells per field"))
}

/// Every found field's nucleus sizes pooled into `bins` equal bins from 0
/// to the largest field's upper edge: (the bins' edges, their counts).
/// Each field's bin goes where its middle falls.
pub fn pooled_sizes(
    fields: &[sandhill_proto::ImageNucleusSizes],
    bins: usize,
) -> (Vec<f64>, Vec<u64>) {
    let top = fields
        .iter()
        .filter_map(|f| f.edges_um2.last().copied())
        .fold(0.0_f64, f64::max);
    let bins = bins.max(1);
    if top <= 0.0 {
        return (Vec::new(), Vec::new());
    }
    let width = top / bins as f64;
    let mut counts = vec![0_u64; bins];
    for f in fields {
        for (i, n) in f.counts.iter().enumerate() {
            let (Some(a), Some(b)) = (f.edges_um2.get(i), f.edges_um2.get(i + 1)) else {
                continue;
            };
            let at = (((a + b) / 2.0) / width).floor() as usize;
            counts[at.min(bins - 1)] += n;
        }
    }
    let edges = (0..=bins).map(|i| i as f64 * width).collect();
    (edges, counts)
}

/// Round steps for an axis to `top`: 1, 2 or 5 times a power of ten,
/// about four of them.
fn axis_step(top: f64) -> f64 {
    if top <= 0.0 {
        return 1.0;
    }
    let raw = top / 4.0;
    let power = 10f64.powf(raw.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .iter()
        .map(|m| m * power)
        .find(|s| *s >= raw)
        .unwrap_or(10.0 * power)
}

/// Nucleus sizes: every found field's nuclei by area, pooled, with the
/// smallest nucleus kept as a dashed line.
fn nucleus_sizes(found: &sandhill_proto::ImageFoundCells) -> View {
    let p = gp();
    const H: f32 = 110.0;
    const W: f32 = 300.0;
    let (edges, counts) = pooled_sizes(&found.nucleus_sizes, 56);
    let top = edges.last().copied().unwrap_or(1.0).max(f64::EPSILON);
    let max = counts.iter().copied().max().unwrap_or(1).max(1);
    let x_of = move |v: f64| ((v / top).clamp(0.0, 1.0) as f32) * W;
    let bar = look::both(0x4c78a8, 0x7aa6d8);
    let mut plot = view().relative().w(px(W)).h(px(H)).flex_none();
    for (i, n) in counts.iter().enumerate() {
        if *n == 0 {
            continue;
        }
        let (x0, x1) = (x_of(edges[i]), x_of(edges[i + 1]));
        let bh = (H - look::GAP_6) * *n as f32 / max as f32;
        plot = plot.child(
            view()
                .absolute()
                .left(px(x0))
                .top(px(H - bh))
                .w(px((x1 - x0 - 0.5).max(1.0)))
                .h(px(bh.max(1.0)))
                .bg(bar),
        );
    }
    // The smallest nucleus kept, dashed.
    let x = x_of(found.min_nucleus_um2);
    let mut dashes = view()
        .absolute()
        .left(px(x))
        .top(px(0.0))
        .h(px(H))
        .w(px(1.0))
        .test_id("find-smallest-nucleus");
    for k in 0..((H / 7.0) as i32) {
        dashes = dashes.child(
            view()
                .absolute()
                .top(px(k as f32 * 7.0))
                .w(px(1.0))
                .h(px(4.0))
                .bg(p.muted),
        );
    }
    plot = plot.child(dashes);
    let step = axis_step(top);
    let mut axis = view().relative().w(px(W)).h(px(16.0));
    let mut v = 0.0;
    while v <= top + 1e-9 {
        axis = axis.child(
            view()
                .absolute()
                .left(px((x_of(v) - 18.0).max(0.0)))
                .w(px(36.0))
                .child(line(words::number(v, 0), p.muted).w_full().text_center()),
        );
        v += step;
    }
    column()
        .gap(px(look::GAP_4))
        .test_id("find-nucleus-sizes")
        .child(
            view()
                .p(px(look::GAP_6))
                .rounded(px(look::CONTROL_RADIUS))
                .border(px(look::HAIRLINE))
                .border_color(p.line)
                .child(
                    row()
                        .justify_between()
                        .child(line("Nuclei", p.muted))
                        .child(line(
                            format!(
                                "smallest kept {} µm²",
                                words::number(found.min_nucleus_um2, 1)
                            ),
                            p.muted,
                        )),
                )
                .child(plot.border_b(px(look::HAIRLINE)).border_b_color(p.line))
                .child(axis)
                .child(line("Nucleus area (µm²)", p.muted).text_center()),
        )
        .child(t("Nucleus sizes"))
}

/// The Cells table: open it, or why it waits while the sample names are
/// hidden.
fn cells_table(page: &Page, a: &Actions) -> Option<View> {
    let Some(Ok(found)) = &page.g.cells.found else {
        return None;
    };
    let p = gp();
    let open = a.cells.open_file(found.cells_table.clone());
    let hidden = a.cells.names_hidden();
    Some(
        crate::quick::guided::view::result_table(
            "Cells",
            small_button("Open Table", Kind::Plain, !hidden, move || open())
                .test_id("find-open-cells"),
        )
        .children(hidden.then(|| {
            line(
                "It names the samples: it opens once the lines are saved.",
                p.muted,
            )
        })),
    )
}

/// Change…: the finder, the sizes in µm and Use the Processor Only.
fn change_form(page: &Page, a: &Actions, d: &FindDraft) -> View {
    let p = gp();
    const LABEL: f32 = 160.0;
    let frow = |label: &str| {
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .child(t(label.to_string()).w(px(LABEL)).flex_none())
    };
    let pick = |f: CellFinder| a.cells.act(move |wb| wb.images_change_finder(f));
    let (inst, classical, cellpose) = (
        pick(CellFinder::InstanSeg),
        pick(CellFinder::Classical),
        pick(CellFinder::Cellpose),
    );
    let edge = cw::edge_name(page.imaging);
    let last = facts::find(page.analysis)
        .full
        .and_then(|r| r.fields.iter().find_map(|f| f.diameter_um))
        .map(|d| format!(" ({} µm last time)", words::number(d, 1)))
        .unwrap_or_default();
    let grown = a
        .cells
        .act(|wb| wb.images_edit_change(|d| d.whole_cells = false));
    let whole = a
        .cells
        .act(|wb| wb.images_edit_change(|d| d.whole_cells = true));
    let cpu = d.cpu_only;
    let flip_cpu = a
        .cells
        .with(|wb, on: bool| wb.images_edit_change(|d| d.cpu_only = on));
    let cancel = a.cells.act(|wb| wb.images_change_find(false));
    let apply = a.cells.act(|wb| {
        if let Err(e) = wb.images_apply_find() {
            wb.guide.images.update(|g| g.error = Some(e));
        } else {
            wb.guide.images.update(|g| g.error = None);
        }
    });
    let mut form = column()
        .gap(px(look::GAP_6))
        .p(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .max_w(px(760.0))
        .test_id("find-change")
        .child(
            frow("Find nuclei with")
                .child(pill("InstanSeg", d.finder == CellFinder::InstanSeg, move || inst()))
                .child(pill("Classical", d.finder == CellFinder::Classical, move || {
                    classical()
                }))
                .child(pill(
                    "Cellpose, on request…",
                    d.finder == CellFinder::Cellpose,
                    move || cellpose(),
                )),
        )
        .child(
            frow("").child(line(cw::finder_note(d.finder), p.muted).max_w(px(520.0))),
        )
        .child(
            frow("Nuclei channel")
                .child(t(cw::nuclei_name(page.imaging)))
                .child(line("Set in Channels.", p.muted)),
        )
        .child(
            frow("Nucleus diameter")
                .child(field(d.diameter, "").w(px(64.0)).test_id("find-diameter"))
                .child(t("µm"))
                .child(line(
                    format!("Empty: measured on the first fields{last}."),
                    p.muted,
                )),
        )
        .child(
            frow("Smallest nucleus")
                .child(field(d.smallest, "").w(px(64.0)).test_id("find-smallest"))
                .child(t("µm²"))
                .child(line("Smaller objects are dropped: debris, not nuclei.", p.muted)),
        )
        .child(
            frow("Cells")
                .child(pill(
                    "Each nucleus grown outwards",
                    !(d.whole_cells && edge.is_some()),
                    move || grown(),
                ))
                .children(edge.is_some().then(|| {
                    pill("Whole cells from a cell-edge channel", d.whole_cells, move || {
                        whole()
                    })
                })),
        )
        .child(
            frow("Grow each nucleus by")
                .child(field(d.growth, "").w(px(64.0)).test_id("find-growth"))
                .child(t("µm"))
                .child(line(
                    if edge.is_some() {
                        "Stopping halfway to a neighbour."
                    } else {
                        "Stopping halfway to a neighbour. Whole cells need a channel marked Cell edge."
                    },
                    p.muted,
                )),
        );
    if !page.server && d.finder != CellFinder::Classical {
        form = form.child(
            frow("Graphics chip")
                .child(toggle(
                    cpu,
                    "Use the Processor Only",
                    "find-cpu-only",
                    move |on| flip_cpu(on),
                ))
                .child(t("Use the Processor Only"))
                .child(line(
                    "Slower; the methods name the device either way.",
                    p.muted,
                )),
        );
    }
    form.child(
        frow("")
            .child(
                small_button("Cancel", Kind::Plain, true, move || cancel())
                    .test_id("find-change-cancel"),
            )
            .child(
                small_button("Apply", Kind::Primary, true, move || apply())
                    .test_id("find-change-apply"),
            ),
    )
}

pub fn find_footer(page: &Page, a: &Actions) -> View {
    if super::skipped_step(page, GuidedStepId::FindCells) {
        return super::skipped_footer(a);
    }
    let c = &page.g.cells;
    if page.g.running(Work::Tools)
        && c.after_tools.is_some()
        && let Some(f) = running_footer(
            page,
            a,
            "Adding cell finding to sandhill-imaging".into(),
            "adding cell finding",
        )
    {
        return f;
    }
    if page.g.running(Work::Trial)
        && let Some(f) = running_footer(
            page,
            a,
            "Trying on a few fields".into(),
            "trying on a few fields",
        )
    {
        return f;
    }
    if page.g.running(Work::Find) {
        let at = c
            .progress
            .as_ref()
            .map(cw::running_line)
            .unwrap_or_else(|| "Starting".into());
        if let Some(f) = running_footer(page, a, format!("Finding cells: {at}"), "finding cells") {
            return f;
        }
    }
    let busy = page.sending() || page.g.running.is_some();
    let find = facts::find(page.analysis);
    let finder = c.settings.finder;
    // Cellpose's review in the step: its own Cancel and Add (question 505).
    if c.change
        .as_ref()
        .is_some_and(|d| d.finder == CellFinder::Cellpose)
        && !c.ready(CellFinder::Cellpose)
    {
        let (cancel, add) = (
            a.cells.act(|wb| wb.images_cellpose_cancel()),
            a.cells
                .act(|wb| wb.images_cell_make(CellFinder::Cellpose, AfterTools::Nothing)),
        );
        let reviewed = matches!(c.review_for(CellFinder::Cellpose), Some(Ok(_)));
        return plain_bar(
            "Cellpose, on request".into(),
            vec![
                small_button("Cancel", Kind::Plain, true, move || cancel())
                    .test_id("find-cellpose-cancel"),
                small_button(
                    "Add Cellpose",
                    Kind::Primary,
                    reviewed && !busy,
                    move || add(),
                )
                .test_id("find-cellpose-add"),
            ],
        );
    }
    // Run Again's question, in the row (question 508).
    if let Some(ask) = find_again_bar(page, a) {
        return ask;
    }
    let change = {
        let open = a.cells.act(|wb| wb.images_change_find(true));
        small_button(
            "Change…",
            Kind::Plain,
            !busy && c.change.is_none() && c.dab_bands.is_none(),
            move || open(),
        )
        .test_id("find-change-open")
    };
    let tools_ready = c.ready(finder);
    let repair = matches!(c.review_for(finder), Some(Ok(r))
        if r.imaging.tools.plan.state == ReadsToolsState::NeedsRepair);
    let reviewed = matches!(c.review_for(finder), Some(Ok(_)));
    let complete = c
        .dab_rule
        .is_none_or(|items| items.iter().all(|v| !v.get().trim().is_empty()));
    let can = complete && ready(page) && !busy && (tools_ready || reviewed);
    let find_label = if c.dab_bands.is_some() {
        if tools_ready {
            "Prepare fields"
        } else {
            "Add tools and prepare"
        }
    } else if tools_ready {
        "Find the Cells"
    } else if repair {
        "Repair and Find the Cells"
    } else {
        "Add and Find the Cells"
    };
    let find_button = |kind: Kind| {
        let go = a.cells.act(move |wb| {
            if wb.guide.images.with_untracked(|g| g.cells.ready(finder)) {
                wb.images_find(false);
            } else {
                wb.images_cell_make(finder, AfterTools::Find);
            }
        });
        small_button(find_label, kind, can, move || go()).test_id("find-cells")
    };
    if let Some((f, _)) = failure(page) {
        let log = a.show_log.clone();
        return bar(
            Mark::No,
            cw::failure_footer(&f),
            vec![
                small_button(
                    "Show Log",
                    Kind::Plain,
                    page.g.failed.is_some(),
                    move || log(),
                )
                .test_id("images-show-log"),
            ],
        );
    }
    if c.dab_bands.is_some() {
        if find.full.is_some() {
            let open = a.open.clone();
            return plain_bar(
                "Ready for manual marking".into(),
                vec![
                    small_button("Continue", Kind::Primary, !busy, move || {
                        open(GuidedStepId::CheckCells)
                    })
                    .test_id("guided-continue"),
                ],
            );
        }
        return plain_bar(
            "Set up fields without detecting nuclei.".into(),
            vec![find_button(Kind::Primary)],
        );
    }
    if let Some(run) = find.full.as_ref() {
        let open = a.open.clone();
        let again = {
            let has_fixes = facts::check(page.analysis).fixes() > 0;
            let act = a.cells.act(move |wb| {
                if has_fixes {
                    wb.images_find_again_ask(true);
                } else {
                    wb.images_find(false);
                }
            });
            small_button("Run Again", Kind::Plain, can, move || act()).test_id("find-run-again")
        };
        let warn = run.fields.iter().any(|f| f.cells == 0) || !low_fields(page, run).is_empty();
        return bar(
            if warn { Mark::Warn } else { Mark::Ok },
            "Ready to check the cells".into(),
            vec![
                change,
                again,
                small_button("Continue", Kind::Primary, !busy, move || {
                    open(GuidedStepId::CheckCells)
                })
                .test_id("guided-continue"),
            ],
        );
    }
    if let Some(trial) = find.trial.as_ref() {
        let message = if find.classical_trial.is_some() {
            format!(
                "Tried on {}: InstanSeg and the classical way.",
                words::n(trial.fields.len(), "field", "fields")
            )
        } else {
            format!(
                "Tried on {} with {}.",
                words::n(trial.fields.len(), "field", "fields"),
                cw::finder_name(trial.settings.finder)
            )
        };
        return bar(Mark::Ok, message, vec![change, find_button(Kind::Primary)]);
    }
    if !ready(page) {
        return bar(
            Mark::Warn,
            "Check the images first.".into(),
            vec![change, find_button(Kind::Primary)],
        );
    }
    let trial = {
        let go = a.cells.act(move |wb| {
            if wb.guide.images.with_untracked(|g| g.cells.ready(finder)) {
                wb.images_find(true);
            } else {
                wb.images_cell_make(finder, AfterTools::Trial);
            }
        });
        small_button("Try on a Few Fields", Kind::Plain, can, move || go()).test_id("find-try")
    };
    let message = if tools_ready {
        "Find the cells in every field, or try on a few first.".to_string()
    } else if repair {
        "Both repair sandhill-imaging first.".to_string()
    } else {
        format!(
            "Both add {} to sandhill-imaging first.",
            match finder {
                CellFinder::Classical => "the classical way",
                _ => "cell finding",
            }
        )
    };
    plain_bar(message, vec![change, trial, find_button(Kind::Primary)])
}

/// The rail's line for Find the cells.
pub fn find_rail(page: &Page) -> Option<String> {
    if page.g.running(Work::Tools) && page.g.cells.after_tools.is_some() {
        return Some("Adding cell finding…".into());
    }
    if let Some(p) = page
        .g
        .cells
        .progress
        .as_ref()
        .filter(|p| p.running() && !p.trial)
    {
        return Some(cw::running_line(p));
    }
    let run = facts::find(page.analysis).full?;
    let fields = run
        .fields
        .iter()
        .filter(|f| {
            page.imaging
                .fields
                .iter()
                .any(|x| x.id == f.field && x.role == ImageRole::Sample)
        })
        .count();
    Some(format!(
        "{} cells in {}",
        count(
            run.fields
                .iter()
                .filter(|f| page
                    .imaging
                    .fields
                    .iter()
                    .any(|x| x.id == f.field && x.role == ImageRole::Sample))
                .map(|f| u64::from(f.cells))
                .sum()
        ),
        words::n(fields, "field", "fields")
    ))
}

/// Find the cells again?, asked in the footer's row (question 508): what is
/// dropped and what is kept. Escape is Cancel.
pub(super) fn find_again_bar(page: &Page, a: &Actions) -> Option<View> {
    if !page.g.cells.find_again {
        return None;
    }
    let busy = page.sending() || page.g.running.is_some();
    let check = facts::check(page.analysis);
    let fixes = check.fixes();
    let (cancel, go) = (
        a.cells.act(|wb| wb.images_find_again_ask(false)),
        a.cells.act(|wb| wb.images_find(false)),
    );
    look::on_escape({
        let cancel = cancel.clone();
        move || cancel()
    });
    let left_out = page.imaging.fields.iter().any(|f| f.exclusion.is_some());
    let kept = match (check.regions() > 0, left_out) {
        (true, true) => "the excluded regions and the left-out fields are kept",
        (true, false) => "the excluded regions are kept",
        (false, true) => "the left-out fields are kept",
        (false, false) => "",
    };
    let dropped = (fixes > 0).then(|| {
        format!(
            "The {} dropped",
            words::n(fixes, "cell fix is", "cell fixes are")
        )
    });
    let message = match (dropped, kept.is_empty()) {
        (Some(d), true) => format!("Find the cells again? {d}."),
        (Some(d), false) => format!("Find the cells again? {d}; {kept}."),
        (None, true) => "Find the cells again, with the same settings?".to_string(),
        (None, false) => {
            let mut kept = kept.to_string();
            if let Some(first) = kept.get_mut(0..1) {
                first.make_ascii_uppercase();
            }
            format!("Find the cells again? {kept}.")
        }
    };
    Some(bar(
        Mark::Warn,
        message,
        vec![
            small_button("Cancel", Kind::Plain, true, move || cancel())
                .test_id("find-again-cancel"),
            red_button("Find Again", !busy, move || go()).test_id("find-again-confirm"),
        ],
    ))
}
