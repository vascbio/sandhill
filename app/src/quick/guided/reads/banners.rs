//! The macOS notification when counting reads ends, stops or fails
//! (`docs/design/fastq-bulk-plan.md`, answer 8; the full pipeline's screens,
//! section 10): a project window with a FASTQ analysis follows its device's
//! `reads_notices` and shows each new one with nsh's notifications. macOS
//! asks once whether Sandhill may, the first time Count is pressed.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};
use std::time::Duration;

use nsh_core::notifications::Notification;
use nsh_core::prelude::*;
use sandhill_proto::{Call, ReadsNotice, ReadsNoticeKind};

use crate::daemon::Daemon;

/// How often a device's notices are read.
const EVERY: Duration = Duration::from_secs(30);

thread_local! {
    /// The jobs whose notice was shown, so two windows show it once.
    static SHOWN: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    /// The device each follower reads, by its label.
    static FOLLOWED: RefCell<HashMap<String, Weak<Daemon>>> = RefCell::new(HashMap::new());
    /// When the app opened: earlier outcomes are Recent's, not banners.
    static OPENED_MS: i64 = chrono::Local::now().timestamp_millis();
}

/// The banner's title and words: the background program's, said as the
/// drawings say them; the full pipeline's with the device's name.
pub fn words(notice: &ReadsNotice, device: &str) -> (String, String) {
    let pipeline = notice.body.starts_with("The full pipeline")
        || notice.title.ends_with("full pipeline stopped");
    // Bulk ATAC-seq's run found peaks, not counts.
    let peaks = notice.body.contains("found the peaks");
    let name = notice
        .title
        .split_once(": ")
        .map_or(notice.title.as_str(), |(name, _)| name);
    let took = crate::units::duration(notice.elapsed_seconds as i64 * 1000);
    let curly = |s: &str| s.replace('\'', "’");
    // ChIP-seq, CUT&RUN and CUT&Tag name the antibody and the pipeline
    // (Q1251, drawn in `docs/design/ui/chip-cut/p5-recent-notify-*`).
    if let (Some(chip), ReadsNoticeKind::Ready) = (&notice.chip, notice.kind) {
        let peaks = if chip.antibody.is_empty() {
            "the peaks".to_owned()
        } else {
            format!("{}’s peaks", chip.antibody)
        };
        return (
            curly(&notice.title),
            format!(
                "Found {peaks} with {} on {device} in {took}.",
                chip.pipeline
            ),
        );
    }
    match (pipeline, notice.kind) {
        (true, ReadsNoticeKind::Ready) if peaks => (
            curly(&notice.title),
            format!("Found the peaks with the full pipeline on {device} in {took}."),
        ),
        (true, ReadsNoticeKind::Ready) => (
            curly(&notice.title),
            format!("Counted with the full pipeline on {device} in {took}."),
        ),
        (true, ReadsNoticeKind::Stopped | ReadsNoticeKind::Failed) => {
            let body = curly(&notice.body);
            let body = match body.strip_prefix("Stopped: ") {
                Some(rest) => super::pipeline::words::capital(rest),
                None => body,
            };
            (format!("{name}: the pipeline stopped"), body)
        }
        (false, ReadsNoticeKind::Ready) => (
            curly(&notice.title),
            format!("Counted on {device} in {took}."),
        ),
        _ => (curly(&notice.title), curly(&notice.body)),
    }
}

/// Follows `daemon`'s notices, once per device and connection.
pub fn follow(device: &str, daemon: &Rc<Daemon>) {
    let fresh = FOLLOWED.with(|f| {
        let mut f = f.borrow_mut();
        let same = f
            .get(device)
            .and_then(Weak::upgrade)
            .is_some_and(|d| Rc::ptr_eq(&d, daemon));
        if !same {
            f.insert(device.to_string(), Rc::downgrade(daemon));
        }
        !same
    });
    if !fresh {
        return;
    }
    let weak = Rc::downgrade(daemon);
    let device = device.to_string();
    crate::tasks::lasting(async move {
        let mut after = OPENED_MS.with(|ms| *ms);
        loop {
            timer(EVERY).await;
            let Some(daemon) = weak.upgrade() else {
                return;
            };
            let still = FOLLOWED.with(|f| {
                f.borrow()
                    .get(&device)
                    .is_some_and(|w| Weak::ptr_eq(w, &weak))
            });
            if !still {
                return;
            }
            let Ok(mut notices) = daemon
                .call::<Vec<ReadsNotice>>(Call::ReadsNotices {
                    after_ms: after.saturating_sub(1),
                })
                .await
            else {
                continue;
            };
            drop(daemon);
            notices.sort_by_key(|n| n.ended_ms);
            for notice in notices {
                after = after.max(notice.ended_ms);
                let new = SHOWN.with(|s| s.borrow_mut().insert(notice.terminal.clone()));
                if new {
                    let (title, body) = words(&notice, &device);
                    drop(show_notification(Notification::new(
                        notice.terminal.clone(),
                        title,
                        body,
                    )));
                }
            }
        }
    });
}

/// Asks macOS once whether Sandhill may show notifications; never while
/// the check aid drives the app.
pub fn ask_once() {
    if crate::checks::folder().is_some() {
        return;
    }
    drop(request_notification_permission());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(kind: ReadsNoticeKind, title: &str, body: &str) -> ReadsNotice {
        ReadsNotice {
            terminal: "job-1".into(),
            project: "/data/projects/KO vs WT".into(),
            ended_ms: 1,
            kind,
            title: title.into(),
            body: body.into(),
            completed_samples: 12,
            total_samples: 12,
            elapsed_seconds: 16 * 3600 + 42 * 60,
            chip: None,
        }
    }

    /// Q1251, as drawn in `docs/design/ui/chip-cut/p5-recent-notify-*`: the
    /// samples and the controls apart, the antibody and the pipeline.
    #[test]
    fn a_cut_and_run_banner_names_the_antibody_the_pipeline_and_the_controls() {
        let mut ready = notice(
            ReadsNoticeKind::Ready,
            "LNCaP AR CUT&RUN: peaks ready, 6 samples and 2 controls",
            "The full pipeline (nf-core/cutandrun 3.3.0dev) found AR’s peaks in 2h 56m.",
        );
        ready.elapsed_seconds = 2 * 3600 + 56 * 60;
        ready.chip = Some(sandhill_proto::ReadsNoticeChip {
            antibody: "AR".into(),
            pipeline: "nf-core/cutandrun".into(),
            completed_controls: 2,
            total_controls: 2,
        });
        assert_eq!(
            words(&ready, "lab-server"),
            (
                "LNCaP AR CUT&RUN: peaks ready, 6 samples and 2 controls".into(),
                "Found AR’s peaks with nf-core/cutandrun on lab-server in 2h 56m.".into()
            )
        );
        let mut stopped = notice(
            ReadsNoticeKind::Stopped,
            "LNCaP AR CUT&RUN: full pipeline stopped",
            "The disk holding the analysis is full. 3 of 6 samples and both controls are done.",
        );
        stopped.chip = ready.chip.clone();
        assert_eq!(
            words(&stopped, "lab-server"),
            (
                "LNCaP AR CUT&RUN: the pipeline stopped".into(),
                "The disk holding the analysis is full. 3 of 6 samples and both controls are done."
                    .into()
            )
        );
    }

    #[test]
    fn the_banners_read_as_drawn() {
        assert_eq!(
            words(
                &notice(
                    ReadsNoticeKind::Ready,
                    "KO vs WT: counts ready, 12 samples",
                    "The full pipeline (nf-core/rnaseq 3.28.0) finished in 16h 42m."
                ),
                "lab-server"
            ),
            (
                "KO vs WT: counts ready, 12 samples".into(),
                "Counted with the full pipeline on lab-server in 16h 42m.".into()
            )
        );
        assert_eq!(
            words(
                &notice(
                    ReadsNoticeKind::Stopped,
                    "KO vs WT: full pipeline stopped",
                    "Stopped: the disk with the work folder has 20 GB left. 7 of 12 samples are done."
                ),
                "lab-server"
            ),
            (
                "KO vs WT: the pipeline stopped".into(),
                "The disk with the work folder has 20 GB left. 7 of 12 samples are done.".into()
            )
        );
        assert_eq!(
            words(
                &notice(
                    ReadsNoticeKind::Ready,
                    "GM12878 vs K562: peaks ready, 4 samples",
                    "The full pipeline (nf-core/atacseq 2.2.0dev) found the peaks in 16h 42m."
                ),
                "lab-server"
            ),
            (
                "GM12878 vs K562: peaks ready, 4 samples".into(),
                "Found the peaks with the full pipeline on lab-server in 16h 42m.".into()
            )
        );
        assert_eq!(
            words(
                &notice(
                    ReadsNoticeKind::Stopped,
                    "GM12878 vs K562: full pipeline stopped",
                    "Stopped: the disk with the work folder has 20 GB left. 2 of 4 samples are done."
                ),
                "lab-server"
            ),
            (
                "GM12878 vs K562: the pipeline stopped".into(),
                "The disk with the work folder has 20 GB left. 2 of 4 samples are done.".into()
            )
        );
        let mut quick = notice(
            ReadsNoticeKind::Ready,
            "KO vs WT: counts ready, 12 samples",
            "Counted 12 samples.",
        );
        quick.elapsed_seconds = 2 * 3600 + 41 * 60;
        assert_eq!(
            words(&quick, "lab-server").1,
            "Counted on lab-server in 2h 41m."
        );
    }
}
