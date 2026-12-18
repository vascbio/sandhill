//! Two counts in one analysis (FASTQ phase 4b): Use These Counts, and the
//! comparison at the end of Read quality with its changed-genes job.

use super::*;
use crate::quick::reads::{compare, counts, experiments, pipeline, run};
use sandhill_proto::{ReadsRoute, TerminalInfo};

pub(super) fn compare_job(job: &TerminalInfo) -> bool {
    job.kind == TERMINAL_JOB && job.title == compare::TITLE && job.job.is_none()
}

impl Daemon {
    pub(super) async fn use_reads_counts(
        &self,
        project: String,
        route: ReadsRoute,
    ) -> Result<Value> {
        let project = self
            .counting_project(&project, "choose the analysis's counts")
            .await?;
        let _gate = self.reads_gate.lock().await;
        if self.reads_terminal(&project).is_some_and(|job| job.running)
            || self
                .pipeline_terminal(&project)
                .is_some_and(|job| job.running)
        {
            bail!("Wait for counting to finish before choosing the counts.");
        }
        if self
            .compare_terminal(&project)
            .is_some_and(|job| job.running)
        {
            bail!("Wait for the changed genes to be compared before choosing the counts.");
        }
        blocking(move || {
            // Neither way may start while the record changes.
            let _quick = run::try_project_lock(&project)?;
            let _pipeline = pipeline::has_work(&project)
                .then(|| pipeline::try_lock(&project))
                .transpose()?;
            let handed = match route {
                ReadsRoute::Quick => run::handed(&project)?,
                ReadsRoute::Pipeline => pipeline::handed(&project)?,
                ReadsRoute::SingleCell => bail!("A single-cell analysis has one way of counting."),
            }
            .context("These counts aren't ready yet.")?;
            // The quick count's measurements outlive Read quality's step.
            run::keep_quality(&project)?;
            let analysis = counts::use_counts(&project, &handed)?;
            // A run of several experiments: each added up again from the
            // counts now in use, and the analyses made from the quick
            // count's brought up to date when those are back in use.
            if analysis.splits_experiments() {
                let added = experiments::adding::add_up(&project, route, None)
                    .and_then(|()| experiments::analyses::refresh_made(&project));
                if let Err(error) = added {
                    eprintln!("Each experiment's counts couldn't be added up: {error:#}");
                }
                return Ok(serde_json::to_value(crate::quick::guided::read(&project)?)?);
            }
            Ok(serde_json::to_value(analysis)?)
        })
        .await
    }

    fn compare_terminal(&self, project: &Path) -> Option<TerminalInfo> {
        self.latest_job(project, compare_job)
    }

    pub(super) async fn reads_comparison(&self, project: String) -> Result<Value> {
        let project = self
            .reads_project(&project, "compare the two counts")
            .await?;
        let running = self
            .compare_terminal(&project)
            .filter(|job| job.running)
            .map(|job| u64::try_from(job.started_ms / 1000).ok());
        blocking(move || {
            Ok(serde_json::to_value(compare::comparison(
                &project, running,
            )?)?)
        })
        .await
    }

    pub(super) async fn start_reads_compare(&self, project: String) -> Result<Value> {
        let project = self
            .reads_project(&project, "compare the changed genes")
            .await?;
        let _gate = self.reads_gate.lock().await;
        if self.reads_terminal(&project).is_some_and(|job| job.running)
            || self
                .pipeline_terminal(&project)
                .is_some_and(|job| job.running)
        {
            bail!("Wait for counting to finish before comparing the changed genes.");
        }
        if !self
            .compare_terminal(&project)
            .is_some_and(|job| job.running)
        {
            let executable = self.options.executable.clone();
            let record = self.install_record();
            let launch = blocking({
                let project = project.clone();
                move || compare::launch(&executable, &project, &record)
            })
            .await?;
            self.terminals.start(launch).await?;
        }
        let running = self
            .compare_terminal(&project)
            .filter(|job| job.running)
            .map(|job| u64::try_from(job.started_ms / 1000).ok());
        blocking(move || {
            Ok(serde_json::to_value(compare::comparison(
                &project, running,
            )?)?)
        })
        .await
    }

    pub(super) async fn set_reads_compare_report(
        &self,
        project: String,
        on: bool,
    ) -> Result<Value> {
        let project = self.reads_project(&project, "change the report").await?;
        blocking(move || Ok(serde_json::to_value(compare::set_in_report(&project, on)?)?)).await
    }
}
