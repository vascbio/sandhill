//! The full pipeline's calls on this daemon's device (FASTQ phase 4a).

use super::*;
use crate::quick::reads::pipeline::{self, containers, outputs, plan, run, storage};
use sandhill_proto::{
    PipelineDeleteKind, PipelineOptions, PipelineRunState, PipelineStorageItem, ReadsToolsState,
    TerminalInfo,
};

const PIPELINE_TOOLS_JOB: &str = "Make or repair sandhill-nextflow";
const DELETE_JOB: &str = "Delete the pipeline's work folder";

impl Daemon {
    pub(super) async fn plan_pipeline(
        &self,
        project: String,
        options: PipelineOptions,
    ) -> Result<Value> {
        let project = self
            .reads_project(&project, "review the full pipeline")
            .await?;
        let _gate = self.reads_gate.lock().await;
        let record = self.install_record();
        let mut plan = blocking({
            let project = project.clone();
            move || {
                let found = containers::find();
                plan::prepare(
                    &project,
                    &crate::quick::guided::read(&project)?,
                    &record,
                    options,
                    &plan::Device::here()?,
                    found,
                )
            }
        })
        .await?;
        if plan.problems.is_empty() {
            plan.review = Some(uuid::Uuid::new_v4().simple().to_string());
            self.pipeline_reviews
                .lock()
                .unwrap()
                .insert(project, plan.clone());
        } else {
            self.pipeline_reviews.lock().unwrap().remove(&project);
        }
        Ok(serde_json::to_value(plan)?)
    }

    pub(super) async fn start_pipeline(
        &self,
        project: String,
        review: String,
        allow_scheduler_node: bool,
    ) -> Result<Value> {
        let project = self
            .reads_project(&project, "run the full pipeline")
            .await?;
        let _gate = self.reads_gate.lock().await;
        if self
            .pipeline_terminal(&project)
            .is_some_and(|job| job.running)
        {
            bail!("This analysis is already running the full pipeline.");
        }
        let approved = self
            .pipeline_reviews
            .lock()
            .unwrap()
            .get(&project)
            .cloned()
            .filter(|plan| plan.review.as_deref() == Some(review.as_str()))
            .context("Review the full pipeline before starting it.")?;
        let record = self.install_record();
        blocking({
            let project = project.clone();
            move || {
                let current = plan::prepare(
                    &project,
                    &crate::quick::guided::read(&project)?,
                    &record,
                    approved.options.clone(),
                    &plan::Device::here()?,
                    approved.containers.clone(),
                )?;
                if !current.problems.is_empty() {
                    bail!(
                        "{}",
                        current
                            .problems
                            .iter()
                            .map(|p| p.text.as_str())
                            .collect::<Vec<_>>()
                            .join("\n")
                    );
                }
                if current.scheduler.is_some() && !allow_scheduler_node {
                    bail!("Confirm that this node allows the full pipeline before starting.");
                }
                if current.files != approved.files
                    || current.tools.download_bytes > approved.tools.download_bytes
                    || current.download_bytes > approved.download_bytes
                {
                    bail!("The tools, reference or files have changed. Review the full pipeline again.");
                }
                let mut current = current;
                current.review = None;
                run::approve(&project, current)
            }
        })
        .await?;
        self.pipeline_reviews.lock().unwrap().remove(&project);
        self.launch_pipeline(project, false).await
    }

    pub(super) async fn continue_pipeline(&self, project: String) -> Result<Value> {
        let project = self
            .reads_project(&project, "continue the full pipeline")
            .await?;
        let _gate = self.reads_gate.lock().await;
        let state = self.pipeline_state_at(&project).await?;
        if !state.can_continue {
            bail!("There is no stopped full pipeline to continue.");
        }
        self.launch_pipeline(project, true).await
    }

    pub(super) async fn continue_pipeline_without_group_tracks(
        &self,
        project: String,
    ) -> Result<Value> {
        let project = self
            .reads_project(&project, "continue finding peaks without group tracks")
            .await?;
        let _gate = self.reads_gate.lock().await;
        let state = self.pipeline_state_at(&project).await?;
        if !state.can_continue {
            bail!("There is no stopped ATAC-seq run to continue.");
        }
        blocking({
            let project = project.clone();
            move || run::skip_group_tracks(&project)
        })
        .await?;
        self.launch_pipeline(project, true).await
    }

    async fn launch_pipeline(&self, project: PathBuf, resume: bool) -> Result<Value> {
        let executable = self.options.executable.clone();
        let record = self.install_record();
        let launch = blocking({
            let project = project.clone();
            move || run::launch(&executable, &project, &record, resume)
        })
        .await?;
        let started = self.terminals.start(launch).await?;
        self.keep_awake(&started.id);
        let deleting = false;
        Ok(serde_json::to_value(
            blocking(move || pipeline::run_state(&project, Some(&started), deleting)).await?,
        )?)
    }

    pub(super) async fn pipeline_state(&self, project: String) -> Result<Value> {
        let project = self
            .reads_project(&project, "read the full pipeline's progress")
            .await?;
        Ok(serde_json::to_value(
            self.pipeline_state_at(&project).await?,
        )?)
    }

    async fn pipeline_state_at(&self, project: &Path) -> Result<PipelineRunState> {
        let terminal = self.pipeline_terminal(project);
        let deleting = self.delete_job(project).is_some_and(|job| job.running);
        let project = project.to_path_buf();
        blocking(move || {
            if !deleting {
                outputs::clear_deleting(&project);
            }
            pipeline::run_state(&project, terminal.as_ref(), deleting)
        })
        .await
    }

    pub(super) fn pipeline_terminal(&self, project: &Path) -> Option<TerminalInfo> {
        let path = project.to_str()?;
        self.terminals
            .list()
            .into_iter()
            .filter(|job| pipeline_job(job) && job.project.as_deref() == Some(path))
            .max_by_key(|job| (job.running, job.started_ms))
    }

    fn delete_job(&self, project: &Path) -> Option<TerminalInfo> {
        let path = project.to_str()?;
        self.terminals
            .list()
            .into_iter()
            .filter(|job| {
                job.kind == TERMINAL_JOB
                    && job.title == DELETE_JOB
                    && job.job.is_none()
                    && job.project.as_deref() == Some(path)
            })
            .max_by_key(|job| (job.running, job.started_ms))
    }

    pub(super) async fn stop_pipeline(&self, project: String) -> Result<Value> {
        let project = self
            .reads_project(&project, "stop the full pipeline")
            .await?;
        let _gate = self.reads_gate.lock().await;
        if let Some(job) = self.pipeline_terminal(&project).filter(|job| job.running) {
            self.terminals.stop(&job.id).await?;
            // Nextflow ends its running steps first; the state says Stopped
            // once the worker has recorded it.
            let _ = tokio::time::timeout(std::time::Duration::from_secs(5), async {
                while self.terminals.info(&job.id).is_ok_and(|info| info.running) {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
            })
            .await;
        }
        Ok(serde_json::to_value(
            self.pipeline_state_at(&project).await?,
        )?)
    }

    pub(super) async fn leave_out_pipeline_sample(
        &self,
        project: String,
        sample: String,
    ) -> Result<Value> {
        let project = self
            .reads_project(&project, "leave a sample out of the full pipeline")
            .await?;
        let _gate = self.reads_gate.lock().await;
        if self
            .pipeline_terminal(&project)
            .is_some_and(|job| job.running)
        {
            bail!("Wait for the full pipeline to stop before leaving a sample out.");
        }
        blocking({
            let project = project.clone();
            move || run::leave_out(&project, &sample)
        })
        .await?;
        Ok(serde_json::to_value(
            self.pipeline_state_at(&project).await?,
        )?)
    }

    pub(super) async fn plan_pipeline_delete(
        &self,
        project: String,
        kind: PipelineDeleteKind,
    ) -> Result<Value> {
        let project = self
            .reads_project(&project, "review what the delete removes")
            .await?;
        let _gate = self.reads_gate.lock().await;
        if self
            .pipeline_terminal(&project)
            .is_some_and(|job| job.running)
        {
            bail!("Wait for the full pipeline to stop first.");
        }
        let state = self.pipeline_state_at(&project).await?;
        let counted = state.counts.is_some();
        let mut plan = blocking({
            let project = project.clone();
            move || {
                let work = pipeline::work(&project)?;
                outputs::delete_plan(&project, &work, kind, counted)
            }
        })
        .await?;
        plan.review = Some(uuid::Uuid::new_v4().simple().to_string());
        self.pipeline_deletes
            .lock()
            .unwrap()
            .insert(project, plan.clone());
        Ok(serde_json::to_value(plan)?)
    }

    pub(super) async fn delete_pipeline_files(
        &self,
        project: String,
        review: String,
    ) -> Result<Value> {
        let project = self
            .reads_project(&project, "delete the pipeline's files")
            .await?;
        let _gate = self.reads_gate.lock().await;
        if self
            .pipeline_terminal(&project)
            .is_some_and(|job| job.running)
        {
            bail!("Wait for the full pipeline to stop first.");
        }
        let plan = self
            .pipeline_deletes
            .lock()
            .unwrap()
            .remove(&project)
            .filter(|plan| plan.review.as_deref() == Some(review.as_str()))
            .context("Review what the delete removes first.")?;
        match plan.kind {
            PipelineDeleteKind::Alignments => {
                blocking({
                    let project = project.clone();
                    move || outputs::delete_alignments(&project, &plan)
                })
                .await?;
            }
            PipelineDeleteKind::WorkFolder => {
                let executable = self.options.executable.clone();
                let launch = blocking({
                    let project = project.clone();
                    move || outputs::delete_launch(&executable, &project, &plan, DELETE_JOB)
                })
                .await?;
                self.terminals.start(launch).await?;
            }
        }
        Ok(serde_json::to_value(
            self.pipeline_state_at(&project).await?,
        )?)
    }

    pub(super) async fn pipeline_quality(&self, project: String) -> Result<Value> {
        let project = self
            .reads_project(&project, "read the full pipeline's quality measurements")
            .await?;
        blocking(move || Ok(serde_json::to_value(pipeline::quality::saved(&project))?)).await
    }

    pub(super) async fn atac_quality(&self, project: String) -> Result<Value> {
        let project = self
            .reads_project(&project, "read the ATAC-seq quality measurements")
            .await?;
        blocking(move || {
            Ok(serde_json::to_value(pipeline::atac_quality::for_view(
                &project,
            ))?)
        })
        .await
    }

    pub(super) async fn pipeline_work_folder(&self) -> Result<Value> {
        let record = self.install_record();
        blocking(move || Ok(serde_json::to_value(outputs::work_folders(&record)?)?)).await
    }

    pub(super) async fn set_pipeline_work_folder(&self, folder: Option<String>) -> Result<Value> {
        let _gate = self.reads_gate.lock().await;
        let record = self.install_record();
        blocking(move || {
            Ok(serde_json::to_value(outputs::set_work_folder(
                &record,
                folder.as_deref(),
            )?)?)
        })
        .await
    }

    pub(super) async fn plan_pipeline_tools(&self) -> Result<Value> {
        let _gate = self.reads_gate.lock().await;
        let record = self.install_record();
        let mut state = blocking(move || pipeline::tools_review(&record)).await?;
        if !state.in_use
            && self
                .terminals
                .list()
                .iter()
                .any(|job| job.running && uses_pipeline_tools(job))
        {
            state.in_use = true;
            state.installed = None;
            if state.plan.state != ReadsToolsState::Ready {
                state
                    .problems
                    .push("A job is using or setting up Nextflow and Java.".into());
            }
        }
        let review = if state.problems.is_empty()
            && matches!(
                state.plan.state,
                ReadsToolsState::NotInstalled | ReadsToolsState::NeedsRepair
            ) {
            let review = uuid::Uuid::new_v4().simple().to_string();
            state.review = Some(review.clone());
            Some((review, state.plan.clone()))
        } else {
            None
        };
        *self.pipeline_tools_review.lock().unwrap() = review;
        Ok(serde_json::to_value(state)?)
    }

    pub(super) async fn run_pipeline_tools(&self, review: String) -> Result<Value> {
        let _gate = self.reads_gate.lock().await;
        if self
            .terminals
            .list()
            .iter()
            .any(|job| job.running && uses_pipeline_tools(job))
        {
            bail!("A job is already using or setting up Nextflow and Java.");
        }
        let (_, plan) = self
            .pipeline_tools_review
            .lock()
            .unwrap()
            .take()
            .filter(|(token, _)| token == &review)
            .context("Review Nextflow and Java before making changes.")?;
        let executable = self.options.executable.clone();
        let record = self.install_record();
        self.quick_job(move |log| {
            crate::quick::install::launch(
                &executable,
                &record,
                crate::quick::install::Job::ReadsTools(plan),
                log,
                PIPELINE_TOOLS_JOB,
            )
        })
        .await
    }

    fn pipeline_running(&self) -> bool {
        self.terminals
            .list()
            .iter()
            .any(|job| job.running && pipeline_job(job))
    }

    pub(super) async fn pipeline_storage(&self) -> Result<Value> {
        let record = self.install_record();
        let running = self.pipeline_running();
        let mut list = blocking(move || storage::list(&record, running)).await?;
        let journal = self.journal.clone();
        let active: std::collections::BTreeSet<PathBuf> = self
            .terminals
            .list()
            .into_iter()
            .filter(|job| job.running && pipeline_job(job))
            .filter_map(|job| job.project.map(PathBuf::from))
            .collect();
        list = blocking(move || {
            let mut projects = active.clone();
            projects.extend(
                journal
                    .recent_projects()?
                    .into_iter()
                    .map(|(path, _)| PathBuf::from(path)),
            );
            projects.extend(
                projects::trust::list(&journal)?
                    .into_iter()
                    .map(|folder| PathBuf::from(folder.path)),
            );
            for path in projects {
                let counting = active.contains(&path);
                storage::note_user(&mut list, &path, counting);
            }
            Ok(list)
        })
        .await?;
        Ok(serde_json::to_value(list)?)
    }

    pub(super) async fn remove_pipeline_storage(&self, item: PipelineStorageItem) -> Result<Value> {
        if let PipelineStorageItem::WorkFolder { folder } = &item {
            let record = self.install_record();
            let listed = blocking(move || outputs::outside_work_folders(&record)).await?;
            if let Some((folder, project)) = listed
                .into_iter()
                .find(|(listed, _)| listed == Path::new(folder))
                .filter(|(_, project)| project.join(".sandhill").is_dir())
            {
                // The analysis is there: the same delete job as from its page.
                let project = self
                    .reads_project(
                        &project.to_string_lossy(),
                        "delete the pipeline's work folder",
                    )
                    .await?;
                let _gate = self.reads_gate.lock().await;
                if self
                    .pipeline_terminal(&project)
                    .is_some_and(|job| job.running)
                {
                    bail!("A full pipeline run is using this work folder.");
                }
                let counted = self.pipeline_state_at(&project).await?.counts.is_some();
                let executable = self.options.executable.clone();
                let launch = blocking(move || {
                    let work = pipeline::work(&project)?;
                    anyhow::ensure!(
                        work.work_folder == folder,
                        "This work folder isn't the analysis's current one."
                    );
                    let plan = outputs::delete_plan(
                        &project,
                        &work,
                        PipelineDeleteKind::WorkFolder,
                        counted,
                    )?;
                    outputs::delete_launch(&executable, &project, &plan, DELETE_JOB)
                })
                .await?;
                self.terminals.start(launch).await?;
                drop(_gate);
                return self.pipeline_storage().await;
            }
        }
        let _gate = self.reads_gate.lock().await;
        let record = self.install_record();
        let running = self.pipeline_running();
        blocking({
            let record = record.clone();
            move || storage::remove(&record, &item, running)
        })
        .await?;
        self.pipeline_storage().await
    }
}

pub(super) fn pipeline_job(job: &TerminalInfo) -> bool {
    job.kind == TERMINAL_JOB
        && matches!(job.title.as_str(), pipeline::TITLE | pipeline::ATAC_TITLE)
        && job.job.is_none()
}

fn uses_pipeline_tools(job: &TerminalInfo) -> bool {
    pipeline_job(job) || job.kind == TERMINAL_JOB && job.title == PIPELINE_TOOLS_JOB
}
