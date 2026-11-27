//! FASTQ calls on this daemon's device.

use super::*;
use crate::quick::reads::{self, plan, reference, run};
use sandhill_proto::{ReadsOptions, ReadsSelection, TerminalInfo};

impl Daemon {
    pub(super) async fn find_reads(&self, folder: String) -> Result<Value> {
        let folder = files::resolve(&folder)?;
        blocking(move || Ok(serde_json::to_value(reads::find::find(&folder)?)?)).await
    }

    pub(super) async fn read_reads_sheet(&self, path: String) -> Result<Value> {
        blocking(move || Ok(serde_json::to_value(reads::find::read_sheet(&path)?)?)).await
    }

    pub(super) async fn create_reads(
        &self,
        parent: String,
        name: String,
        selection: ReadsSelection,
    ) -> Result<Value> {
        let journal = self.journal.clone();
        blocking(move || {
            let project = reads::create(&parent, &name, selection)?;
            let path = project.to_string_lossy().into_owned();
            projects::trust::trust(&journal, &path)?;
            Ok(Value::String(path))
        })
        .await
    }

    pub(super) async fn save_reads(
        &self,
        project: String,
        selection: ReadsSelection,
    ) -> Result<Value> {
        let project = self
            .reads_project(&project, "edit the read samples")
            .await?;
        let _gate = self.reads_gate.lock().await;
        let result = blocking({
            let project = project.clone();
            move || reads::save_selection(&project, selection)
        })
        .await?;
        self.reads_reviews.lock().unwrap().remove(&project);
        Ok(serde_json::to_value(result)?)
    }

    pub(super) async fn plan_reads(&self, project: String, options: ReadsOptions) -> Result<Value> {
        let project = self
            .reads_project(&project, "review the read count")
            .await?;
        let _gate = self.reads_gate.lock().await;
        let record = self.install_record();
        let mut plan = blocking({
            let project = project.clone();
            move || {
                plan::prepare(
                    &project,
                    &crate::quick::guided::read(&project)?,
                    &record,
                    options,
                )
            }
        })
        .await?;
        if plan.problems.is_empty() {
            plan.review = Some(uuid::Uuid::new_v4().simple().to_string());
            self.reads_reviews
                .lock()
                .unwrap()
                .insert(project, plan.clone());
        } else {
            self.reads_reviews.lock().unwrap().remove(&project);
        }
        Ok(serde_json::to_value(plan)?)
    }

    pub(super) async fn start_reads(
        &self,
        project: String,
        review: String,
        allow_scheduler_node: bool,
    ) -> Result<Value> {
        let project = self.reads_project(&project, "count reads").await?;
        let _gate = self.reads_gate.lock().await;
        if self.reads_terminal(&project).is_some_and(|job| job.running) {
            bail!("This analysis is already counting reads.");
        }
        if run::has_work(&project)
            && self.reads_state_at(&project).await?.stage == sandhill_proto::ReadsStage::Done
        {
            bail!("This analysis already has its counts.");
        }
        let approved = self
            .reads_reviews
            .lock()
            .unwrap()
            .get(&project)
            .cloned()
            .filter(|plan| plan.review.as_deref() == Some(review.as_str()))
            .context("Review the count before starting it.")?;
        let record = self.install_record();
        blocking({
            let project = project.clone();
            move || {
                let current = plan::prepare(
                    &project,
                    &crate::quick::guided::read(&project)?,
                    &record,
                    approved.options.clone(),
                )?;
                if !current.problems.is_empty() {
                    bail!("{}", current.problems.join("\n"));
                }
                if current.scheduler.is_some() && !allow_scheduler_node {
                    bail!("Confirm that this node allows read counting before starting.");
                }
                if current.script != approved.script
                    || current.tools.download_bytes > approved.tools.download_bytes
                    || current
                        .reference
                        .files
                        .iter()
                        .zip(&approved.reference.files)
                        .any(|(now, seen)| !now.ready && seen.ready)
                    || (!current.reference.ready && approved.reference.ready)
                {
                    bail!("The tools or reference have changed. Review the count again.");
                }
                run::approve(&project, current)
            }
        })
        .await?;
        self.reads_reviews.lock().unwrap().remove(&project);
        self.launch_reads(project).await
    }

    pub(super) async fn continue_reads(&self, project: String) -> Result<Value> {
        let project = self
            .reads_project(&project, "continue counting reads")
            .await?;
        let _gate = self.reads_gate.lock().await;
        let state = self.reads_state_at(&project).await?;
        if !state.can_continue {
            bail!("There is no stopped read count to continue.");
        }
        self.launch_reads(project).await
    }

    async fn launch_reads(&self, project: PathBuf) -> Result<Value> {
        let executable = self.options.executable.clone();
        let record = self.install_record();
        let launch = blocking({
            let project = project.clone();
            move || run::launch(&executable, &project, &record)
        })
        .await?;
        let started = self.terminals.start(launch).await?;
        self.keep_awake(&started.id);
        Ok(serde_json::to_value(
            blocking(move || run::state(&project, Some(&started))).await?,
        )?)
    }

    pub(super) async fn reads_state(&self, project: String) -> Result<Value> {
        let project = self
            .reads_project(&project, "read the count's progress")
            .await?;
        Ok(serde_json::to_value(self.reads_state_at(&project).await?)?)
    }

    async fn reads_state_at(&self, project: &Path) -> Result<sandhill_proto::ReadsRunState> {
        let terminal = self.reads_terminal(project);
        let project = project.to_path_buf();
        blocking(move || run::state(&project, terminal.as_ref())).await
    }

    fn reads_terminal(&self, project: &Path) -> Option<TerminalInfo> {
        let path = project.to_str()?;
        self.terminals
            .list()
            .into_iter()
            .filter(|job| {
                job.kind == TERMINAL_JOB
                    && job.project.as_deref() == Some(path)
                    && job.title == run::TITLE
                    && job.job.is_none()
            })
            .max_by_key(|job| (job.running, job.started_ms))
    }

    pub(super) async fn stop_reads(&self, project: String) -> Result<Value> {
        let project = self.reads_project(&project, "stop counting reads").await?;
        let _gate = self.reads_gate.lock().await;
        if let Some(job) = self.reads_terminal(&project).filter(|job| job.running) {
            self.terminals.stop(&job.id).await?;
            // Usually the worker has time to record the stop immediately.
            // If it is between HTTP reads, the next state request can see it.
            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), async {
                while self.terminals.info(&job.id).is_ok_and(|info| info.running) {
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
            })
            .await;
        }
        Ok(serde_json::to_value(self.reads_state_at(&project).await?)?)
    }

    pub(super) async fn clean_reads(&self, project: String) -> Result<Value> {
        let project = self
            .reads_project(&project, "clean unfinished read work")
            .await?;
        let _gate = self.reads_gate.lock().await;
        blocking({
            let project = project.clone();
            move || run::clean(&project)
        })
        .await?;
        Ok(serde_json::to_value(self.reads_state_at(&project).await?)?)
    }

    pub(super) async fn list_reads_references(&self) -> Result<Value> {
        let record = self.install_record();
        blocking(move || Ok(serde_json::to_value(reference::list(&record)?)?)).await
    }

    pub(super) async fn set_reads_reference_folder(&self, folder: Option<String>) -> Result<Value> {
        let _gate = self.reads_gate.lock().await;
        let record = self.install_record();
        blocking(move || {
            Ok(serde_json::to_value(reference::set_root(
                &record,
                folder.as_deref(),
            )?)?)
        })
        .await
    }

    pub(super) async fn remove_reads_reference(
        &self,
        reference: sandhill_proto::ReadsReferenceUsed,
    ) -> Result<Value> {
        let _gate = self.reads_gate.lock().await;
        let record = self.install_record();
        blocking(move || {
            Ok(serde_json::to_value(reference::remove(
                &record, &reference,
            )?)?)
        })
        .await
    }

    async fn reads_project(&self, project: &str, action: &'static str) -> Result<PathBuf> {
        let path = PathBuf::from(projects::normalize(project)?);
        self.trusted(vec![path.clone()], action).await?;
        Ok(path)
    }
}
