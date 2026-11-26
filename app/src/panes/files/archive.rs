//! Compressing and extracting from the Files menu, with their progress in
//! a card in the window's stack of notices (`crate::notices`; today's
//! `shell/archive_tasks.rs` and its card in `view/notices.rs`). The daemon
//! does the work and says how many input bytes it has read; the app asks
//! four times a second while it runs.

use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_proto::{ArchiveFormat, ArchiveProgress, CANCELLED_ERROR, Call, FileWritten};

use super::names::{base_name, join_path};
use crate::look::{self, palette};
use crate::workbench::Workbench;

/// How often a running task is asked how far it is.
const POLL: Duration = Duration::from_millis(250);

/// One compression or extraction under way; its card's id is its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArchiveTask {
    /// The name the daemon knows it by.
    pub wire_id: String,
    /// "Compressing counts.csv".
    pub label: String,
    pub done: u64,
    pub total: u64,
    pub cancelling: bool,
}

/// What the work is called, by what it does: (doing, done, verb).
pub fn words(
    name: &str,
    format: Option<ArchiveFormat>,
) -> (&'static str, &'static str, &'static str) {
    match format {
        Some(_) => ("Compressing", "Compressed", "compressing"),
        None if single_gzip(name) => ("Decompressing", "Decompressed", "decompressing"),
        None => ("Extracting", "Extracted", "extracting"),
    }
}

/// A gzip file that is not a tarball: it decompresses to one file.
fn single_gzip(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [".gz", ".bgz"].iter().any(|e| lower.ends_with(e))
        && ![".tar.gz", ".tgz"].iter().any(|e| lower.ends_with(e))
}

/// Packs `rel` into an archive beside it (`format`), or unpacks the
/// archive it is (none), in the daemon, keeping the original.
pub fn archive(wb: &Workbench, rel: String, format: Option<ArchiveFormat>) {
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    wb.files.close_menus();
    let path = join_path(&project, &rel);
    let name = base_name(&path).to_string();
    // Only what a compression or a gzip file's decompression makes is
    // surely a file; a zip's contents may be a folder.
    let file_out = format.is_some() || single_gzip(&name);
    let (doing, done, verb) = words(&name, format);
    let notices = wb.notice;
    let id = notices.start_archive(ArchiveTask {
        label: format!("{doing} {name}"),
        ..ArchiveTask::default()
    });
    let wire_id = format!("archive-{}-{id}", std::process::id());
    notices.update_archive(id, |t| t.wire_id = wire_id.clone());
    let task = Some(wire_id.clone());
    let call = match format {
        Some(format) => Call::CompressPath { path, format, task },
        None => Call::ExtractPath { path, task },
    };
    let answer = daemon.call::<FileWritten>(call);
    let ended = wb.clone();
    wb.task(async move {
        let answer = answer.await;
        let wb = ended;
        wb.notice.remove(id);
        match answer {
            Ok(written) => {
                let made = base_name(&written.path).to_string();
                wb.notice.notice(format!("{done} {name} to {made}"));
                if file_out && let Some(rel) = written.path.strip_prefix(&format!("{project}/")) {
                    wb.files.selected.set(Some((rel.to_string(), false)));
                }
                super::refresh(&wb);
            }
            Err(err) if format!("{err:#}").contains(CANCELLED_ERROR) => {
                wb.notice.notice(format!("Stopped {verb} {name}"));
            }
            Err(err) => {
                wb.notice
                    .problem(format!("Could not finish {verb} {name}: {err:#}"));
            }
        }
    });
    // Asks how far it is until it has finished; an older daemon that can't
    // say leaves the bar empty.
    wb.task(async move {
        loop {
            timer(POLL).await;
            if notices.archive(id).is_none() {
                break;
            }
            let Ok(Some(progress)) = daemon
                .call::<Option<ArchiveProgress>>(Call::ArchiveProgress {
                    task: wire_id.clone(),
                })
                .await
            else {
                continue;
            };
            notices.update_archive(id, |t| {
                t.done = progress.done;
                t.total = progress.total;
            });
        }
    });
}

/// Cancel: the daemon stops it and leaves nothing half made.
pub fn cancel(wb: &Workbench, id: u64) {
    let Some(daemon) = wb.daemon() else {
        return;
    };
    let Some(task) = wb.notice.archive(id).map(|t| t.wire_id) else {
        return;
    };
    wb.notice.update_archive(id, |t| t.cancelling = true);
    let cancelled = daemon.call::<bool>(Call::CancelArchive { task });
    wb.task(async move {
        let _ = cancelled.await;
    });
}

/// A task's card in the stack (`surface`, the stack's card): its name,
/// the percentage, Cancel, and a bar of the input read.
pub fn card(
    wb: &Workbench,
    surface: View,
    id: u64,
    task: impl Fn() -> ArchiveTask + Copy + 'static,
) -> View {
    let p = palette();
    let share = move || {
        let t = task();
        (t.total > 0).then(|| (t.done as f32 / t.total as f32).clamp(0.0, 1.0))
    };
    let wb = wb.clone();
    surface
        .gap(px(look::GAP_4))
        .test_id("archive-card")
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(crate::notices::mark("folder", p.faint, "archive-mark"))
                .child(
                    text(move || format!("{}…", task().label))
                        .flex_1()
                        .min_w(px(0.0))
                        .number_of_lines(1),
                )
                .child(when(
                    move || task().cancelling,
                    move || text("Stopping…").text_color(p.muted),
                ))
                .child(dynamic(move || {
                    share().map(|s| {
                        text(format!("{}%", (s * 100.0).floor() as u32)).text_color(p.muted)
                    })
                }))
                .child(when(
                    move || !task().cancelling,
                    move || {
                        let wb = wb.clone();
                        crate::notices::close("cancel-archive", "Cancel")
                            .on_press(move || cancel(&wb, id))
                    },
                )),
        )
        .child(
            view()
                .w_full()
                .h(px(look::GAP_4))
                .rounded_full()
                .bg(p.ink(12.0))
                .child(dynamic(move || {
                    share().map(|s| view().h_full().w(relative(s)).rounded_full().bg(p.accent))
                })),
        )
}

#[cfg(test)]
mod tests {
    use super::words;
    use sandhill_proto::ArchiveFormat;

    #[test]
    fn work_is_named_by_what_it_does() {
        assert_eq!(words("a.csv", Some(ArchiveFormat::Zip)).0, "Compressing");
        assert_eq!(words("reads.fastq.gz", None).0, "Decompressing");
        assert_eq!(words("x.bgz", None).0, "Decompressing");
        assert_eq!(words("run.tar.gz", None).0, "Extracting");
        assert_eq!(words("run.zip", None).0, "Extracting");
    }
}
