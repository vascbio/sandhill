//! Compressing and extracting from the Files menu, with their progress in
//! the window's notice stack. The daemon does the work
//! and reports how many input bytes it has read; the app asks four times a
//! second while it runs.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use gpui_kit::*;
use sandhill_proto::{ArchiveFormat, ArchiveProgress, CANCELLED_ERROR, Call, FileWritten};

use crate::panes::files::{base_name, join_path};
use crate::view::notices::ArchiveTask;
use crate::workbench::Workbench;

/// How often a running task is asked how far it is.
const POLL: Duration = Duration::from_millis(250);
impl Workbench {
    /// Packs `rel` into an archive beside it (`format`), or unpacks the
    /// archive it is (none), in the daemon, keeping the original.
    pub(crate) fn archive(
        &mut self,
        rel: String,
        format: Option<ArchiveFormat>,
        cx: &mut Context<Self>,
    ) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project.clone()) else {
            return;
        };
        let path = join_path(&project, &rel);
        let name = base_name(&path).to_string();
        // Only what a compression or a gzip file's decompression makes is
        // surely a file; a zip's contents may be a folder.
        let lower = name.to_ascii_lowercase();
        let single_gzip = [".gz", ".bgz"].iter().any(|e| lower.ends_with(e))
            && ![".tar.gz", ".tgz"].iter().any(|e| lower.ends_with(e));
        let file_out = format.is_some() || single_gzip;
        let (doing, done, verb) = match format {
            Some(_) => ("Compressing", "Compressed", "compressing"),
            None if single_gzip => ("Decompressing", "Decompressed", "decompressing"),
            None => ("Extracting", "Extracted", "extracting"),
        };
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let wire_id = format!(
            "archive-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let id = self.notices.start_archive(ArchiveTask {
            wire_id: wire_id.clone(),
            label: format!("{doing} {name}"),
            done: 0,
            total: 0,
            cancelling: false,
        });
        cx.notify();
        let task = Some(wire_id.clone());
        let call = match format {
            Some(format) => Call::CompressPath { path, format, task },
            None => Call::ExtractPath { path, task },
        };
        let answer = daemon.call::<FileWritten>(call);
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |this, cx| {
                this.notices.remove(id);
                match answer {
                    Ok(written) => {
                        let made = base_name(&written.path).to_string();
                        this.post_notice(format!("{done} {name} to {made}"), cx);
                        if file_out
                            && let Some(rel) = written.path.strip_prefix(&format!("{project}/"))
                        {
                            this.files_ui.selected = Some((rel.to_string(), false));
                        }
                        this.refresh_files(cx);
                    }
                    Err(err) if format!("{err:#}").contains(CANCELLED_ERROR) => {
                        this.post_notice(format!("Stopped {verb} {name}"), cx);
                    }
                    Err(err) => {
                        this.post_problem(format!("Could not finish {verb} {name}: {err:#}"), cx);
                    }
                }
            })
            .ok();
        })
        .detach();
        // Asks how far it is until it has finished; an older daemon that
        // can't say leaves the bar empty.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let running = this
                    .update(cx, |this, _| this.notices.archive(id).is_some())
                    .unwrap_or(false);
                if !running {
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
                let updated = this.update(cx, |this, cx| {
                    if let Some(task) = this.notices.archive(id) {
                        task.done = progress.done;
                        task.total = progress.total;
                        cx.notify();
                    }
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn cancel_archive(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let Some(task) = self.notices.archive(id) else {
            return;
        };
        task.cancelling = true;
        cx.notify();
        let cancelled = daemon.call::<bool>(Call::CancelArchive {
            task: task.wire_id.clone(),
        });
        cx.background_spawn(async move {
            let _ = cancelled.await;
        })
        .detach();
    }
}
