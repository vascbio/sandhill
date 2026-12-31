//! A reference file a Python analysis downloads once, into its own
//! `results/genesets/`, after a review that says what, why, how big and
//! from where (Name the clusters' SCSA database, Pathways' gene sets;
//! `docs/design/single-cell-python-plan.md`, phases 3 and 5). Nothing is
//! fetched before the click; the background program checks the file's
//! size and SHA-256, and the steps read it offline afterwards.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, QuickInstalling, ScGeneSetDownloadPlan, ScGeneSetState, ScsaDatabaseState,
    ScsaDownloadPlan,
};

use crate::look;
use crate::quick::guided::view::{GUIDE_CARD_WIDTH, t};
use crate::quick::single_cell::ScGuide;
use crate::quick::view::{gp, line, small_button};
use crate::welcome::install_job::{self, Job};
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

/// Where one download stands, kept per window in `Guide::sc`.
#[derive(Clone, Debug, PartialEq)]
pub struct Download<P> {
    /// What the background program last said of the file, or why it
    /// couldn't say.
    pub plan: Option<Result<P, String>>,
    /// The review is open.
    pub reviewing: bool,
    /// The download started from the review: while and after it runs.
    pub job: Option<Job>,
    /// Why the download didn't start.
    pub error: Option<String>,
}

impl<P> Default for Download<P> {
    fn default() -> Self {
        Download {
            plan: None,
            reviewing: false,
            job: None,
            error: None,
        }
    }
}

impl<P: Reviewed> Download<P> {
    /// The file is in the analysis and matches Sandhill's copy.
    pub fn ready(&self) -> bool {
        matches!(&self.plan, Some(Ok(plan)) if plan.ready())
    }

    /// The download runs now.
    pub fn running(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.finished.is_none())
    }
}

/// What the Guide needs of a download's review.
pub trait Reviewed {
    fn ready(&self) -> bool;
    fn refused(&self) -> Option<&str>;
    /// The absolute destination; its folder is shown relative to the project.
    fn file(&self) -> &str;
    fn bytes(&self) -> u64;
    fn free_mb(&self) -> Option<u64>;
}

impl Reviewed for ScsaDownloadPlan {
    fn ready(&self) -> bool {
        self.state == ScsaDatabaseState::Ready
    }
    fn refused(&self) -> Option<&str> {
        self.refused.as_deref()
    }
    fn file(&self) -> &str {
        &self.file
    }
    fn bytes(&self) -> u64 {
        self.bytes
    }
    fn free_mb(&self) -> Option<u64> {
        self.free_mb
    }
}

impl Reviewed for ScGeneSetDownloadPlan {
    fn ready(&self) -> bool {
        self.state == ScGeneSetState::Ready
    }
    fn refused(&self) -> Option<&str> {
        self.refused.as_deref()
    }
    fn file(&self) -> &str {
        &self.file
    }
    fn bytes(&self) -> u64 {
        self.info.bytes
    }
    fn free_mb(&self) -> Option<u64> {
        self.free_mb
    }
}

/// Which of `Guide::sc`'s downloads.
pub type Lens<P> = fn(&mut ScGuide) -> &mut Download<P>;

/// The folder a destination is in, relative to the project ("results/
/// genesets/scsa"), so no home folder shows; `fallback` when the file is
/// elsewhere.
pub fn folder(file: &str, project: Option<&str>, fallback: &str) -> String {
    let relative = project
        .and_then(|project| file.strip_prefix(project.trim_end_matches('/')))
        .and_then(|rest| rest.strip_prefix('/'));
    match relative.and_then(|rest| rest.rsplit_once('/')) {
        Some((folder, _)) if !folder.is_empty() => folder.to_owned(),
        _ => fallback.to_owned(),
    }
}

/// A download's size as the background program says it, in thousands
/// ("14.8 MB" for SCSA's 14,772,644 bytes, "63.9 KB", "210 KB").
pub fn decimal_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 999.95 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if value < 99.95 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}

/// "14.8 MB to download · 41.2 GB free".
pub fn size_line(bytes: u64, free_mb: Option<u64>) -> String {
    let mut line = format!("{} to download", decimal_size(bytes));
    if let Some(free) = free_mb {
        line.push_str(&format!(
            " · {} free",
            decimal_size(free.saturating_mul(1_000_000))
        ));
    }
    line
}

impl Workbench {
    /// Starts the reviewed download (`call` returns the job) and follows it
    /// under its line; `done` runs once it worked.
    pub(crate) fn py_start_download<P: Clone + 'static>(
        &self,
        at: Lens<P>,
        call: Call,
        title: String,
        done: impl Fn(&Workbench) + 'static,
    ) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        self.guide.sc.update(|sc| {
            let d = at(sc);
            d.reviewing = false;
            d.error = None;
            d.job = None;
        });
        let started = daemon.call::<QuickInstalling>(call);
        let wb = self.clone();
        self.task(async move {
            let started = match started.await {
                Ok(started) => started,
                Err(err) => {
                    wb.guide
                        .sc
                        .update(|sc| at(sc).error = Some(format!("{err:#}")));
                    return;
                }
            };
            let job = Job::new(started.job, Some(started.log), title);
            let id = job.id.clone();
            wb.guide.sc.update(|sc| at(sc).job = Some(job.clone()));
            let follow = wb.clone();
            install_job::watch(daemon, &job, move |status| {
                let (mut found, mut worked) = (false, false);
                follow.guide.sc.update(|sc| {
                    if let Some(job) = at(sc).job.as_mut().filter(|job| job.id == id) {
                        found = true;
                        job.update(status);
                        worked = job.finished == Some(true);
                    }
                });
                if worked {
                    done(&follow);
                }
                found
            })
            .await;
        });
    }
}

/// A review's box: its lines, why it can't run when refused, then Cancel
/// and the verb.
pub fn review_box(
    lines: Vec<View>,
    refused: Option<&str>,
    verb: &str,
    id: &str,
    cancel: impl Fn() + 'static,
    run: impl Fn() + 'static,
) -> View {
    let p = gp();
    let mut b = view()
        .min_w(px(0.0))
        .max_w(px(GUIDE_CARD_WIDTH))
        .gap(px(look::GAP_6))
        .px(px(look::GAP_12))
        .py(px(look::GAP_8))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .rounded(px(look::CONTROL_RADIUS))
        .bg(look::liquid::washed(p.chrome))
        .test_id(id);
    for l in lines {
        b = b.child(l);
    }
    if let Some(why) = refused {
        b = b.child(line(why.to_owned(), p.err));
    }
    let mut buttons =
        view().flex_row().justify_end().gap(px(look::GAP_8)).child(
            small_button("Cancel", Kind::Plain, true, cancel).test_id(&format!("{id}-cancel")),
        );
    if refused.is_none() {
        buttons = buttons
            .child(small_button(verb, Kind::Primary, true, run).test_id(&format!("{id}-run")));
    }
    b.child(buttons)
}

/// The review's first line, a little heavier.
pub fn what_line(text: String) -> View {
    view().child(
        t(text)
            .font_weight(FontWeight::MEDIUM)
            .max_w(|| px(look::reading_measure())),
    )
}

/// A quiet line of a review.
pub fn quiet(text: impl Into<String>) -> View {
    view().child(line(text.into(), gp().muted).max_w(|| px(look::reading_measure())))
}

/// The download's progress, Show Details, and why it stopped.
pub fn job_rows<P: Clone + 'static>(wb: &Workbench, d: &Download<P>, at: Lens<P>) -> Option<View> {
    let p = gp();
    if let Some(error) = &d.error {
        return Some(
            view().child(line(error.clone(), p.err).max_w(|| px(look::reading_measure()))),
        );
    }
    let job = d.job.as_ref()?;
    let wb = wb.clone();
    let toggle: Rc<dyn Fn()> = Rc::new(move || {
        wb.guide.sc.update(|sc| {
            if let Some(job) = at(sc).job.as_mut() {
                job.details = !job.details;
            }
        })
    });
    Some(
        view()
            .max_w(px(GUIDE_CARD_WIDTH))
            .child(install_job::job_view(job, toggle, None))
            .test_id("py-download-job"),
    )
}

#[cfg(test)]
mod tests {
    use super::{decimal_size, folder, size_line};

    #[test]
    fn the_review_shows_the_folder_inside_the_analysis_and_the_size() {
        let project = "/Users/someone/lab/PBMC3k";
        assert_eq!(
            folder(
                "/Users/someone/lab/PBMC3k/results/genesets/scsa/pySCSA_2023_v2_plus.db",
                Some(project),
                "results/genesets/scsa"
            ),
            "results/genesets/scsa"
        );
        assert_eq!(
            folder(
                "/Users/someone/lab/PBMC3k/results/genesets/GO_Biological_Process_2021.txt",
                Some("/Users/someone/lab/PBMC3k/"),
                "results/genesets"
            ),
            "results/genesets"
        );
        // Never the absolute path: elsewhere, the folder Sandhill keeps it in.
        assert_eq!(
            folder("/elsewhere/file.db", Some(project), "results/genesets/scsa"),
            "results/genesets/scsa"
        );
        assert_eq!(
            folder(
                "/Users/someone/lab/PBMC3k/file.db",
                None,
                "results/genesets"
            ),
            "results/genesets"
        );
        // SCSA's real size, as the plan and the download say it.
        assert_eq!(
            size_line(14_772_644, Some(41_234)),
            "14.8 MB to download · 41.2 GB free"
        );
        assert_eq!(size_line(1_537_117, None), "1.5 MB to download");
        assert_eq!(decimal_size(63_863), "63.9 KB");
        assert_eq!(decimal_size(209_631), "210 KB");
        assert_eq!(decimal_size(999_960), "1.0 MB");
        assert_eq!(decimal_size(512), "512 B");
    }
}
