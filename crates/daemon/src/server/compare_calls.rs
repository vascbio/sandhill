//! Two counts in one analysis (FASTQ phase 4b): Use These Counts.

use super::*;
use crate::quick::reads::{counts, pipeline, run};
use sandhill_proto::ReadsRoute;

impl Daemon {
    pub(super) async fn use_reads_counts(
        &self,
        project: String,
        route: ReadsRoute,
    ) -> Result<Value> {
        let project = self
            .reads_project(&project, "choose the analysis's counts")
            .await?;
        let _gate = self.reads_gate.lock().await;
        if self.reads_terminal(&project).is_some_and(|job| job.running)
            || self
                .pipeline_terminal(&project)
                .is_some_and(|job| job.running)
        {
            bail!("Wait for counting to finish before choosing the counts.");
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
            Ok(serde_json::to_value(counts::use_counts(
                &project, &handed,
            )?)?)
        })
        .await
    }
}
