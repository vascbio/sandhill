//! FASTQ calls on this daemon's device.

use anyhow::ensure;

use super::*;
use crate::quick::reads::{self, plan, reference, reference::transfer, run};
use sandhill_proto::{
    AtacAssignment, ReadsCheckDecision, ReadsIndex, ReadsOptions, ReadsReferenceAnalysis,
    ReadsReferenceChunk, ReadsReferenceInput, ReadsReferenceUsed, ReadsReferences, ReadsSelection,
    ReadsToolsState, TerminalInfo,
};

const READS_TOOLS_JOB: &str = "Make or repair sandhill-rnaseq";

impl Daemon {
    pub(super) async fn find_reads(&self, folder: String, single_cell: bool) -> Result<Value> {
        let folder = files::resolve(&folder)?;
        blocking(move || {
            Ok(serde_json::to_value(reads::find::find(
                &folder,
                single_cell,
            )?)?)
        })
        .await
    }

    pub(super) async fn read_reads_sheet(&self, path: String, single_cell: bool) -> Result<Value> {
        blocking(move || {
            Ok(serde_json::to_value(reads::find::read_sheet(
                &path,
                single_cell,
            )?)?)
        })
        .await
    }

    pub(super) async fn create_reads(
        &self,
        parent: String,
        name: String,
        selection: ReadsSelection,
        language: Option<sandhill_proto::GuidedLanguage>,
    ) -> Result<Value> {
        let journal = self.journal.clone();
        blocking(move || {
            let project = reads::create(&parent, &name, selection, language)?;
            let path = project.to_string_lossy().into_owned();
            projects::trust::trust(&journal, &path)?;
            Ok(Value::String(path))
        })
        .await
    }

    /// The reads came for a plan (`docs/design/done/experiment-design-plan.md`).
    pub(super) async fn guided_plan_reads(
        &self,
        project: String,
        selection: ReadsSelection,
    ) -> Result<Value> {
        let root = PathBuf::from(projects::normalize(&project)?);
        self.trusted(vec![root.clone()], "use the reads for the plan")
            .await?;
        let analysis = blocking(move || reads::attach_plan(&root, selection)).await?;
        Ok(serde_json::to_value(analysis)?)
    }

    /// Continue on…: the reads are on this device, the plan on another. The
    /// analysis is made here as a copy of the plan, trusted, then given the
    /// reads; if they can't be used, the new folder goes again.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn guided_continue_plan(
        &self,
        kind: sandhill_proto::GuidedKind,
        parent: String,
        name: String,
        design: sandhill_proto::GuidedDesign,
        step: Option<sandhill_proto::GuidedStep>,
        files: Vec<sandhill_proto::DesignFile>,
        selection: ReadsSelection,
    ) -> Result<Value> {
        let journal = self.journal.clone();
        let made = blocking(move || {
            let made = crate::quick::guided::create_plan_with(
                kind,
                &parent,
                &name,
                Some((design, step)),
                &files,
            )?;
            projects::trust::trust(&journal, &made.to_string_lossy())?;
            Ok(made)
        })
        .await?;
        // The plan's samples list, copied with it, is the sample sheet.
        let mut selection = selection;
        let sheet = made.join(sandhill_proto::DESIGN_SAMPLES);
        if selection.sample_sheet.is_none() && sheet.is_file() {
            selection.sample_sheet = Some(sheet.to_string_lossy().into_owned());
        }
        let root = made.clone();
        if let Err(error) = blocking(move || reads::attach_plan(&root, selection)).await {
            let _ = std::fs::remove_dir_all(&made);
            return Err(error);
        }
        Ok(Value::String(made.to_string_lossy().into_owned()))
    }

    /// The plan's own project says where the analysis continued.
    pub(super) async fn guided_design_continued(
        &self,
        project: String,
        continued: sandhill_proto::DesignContinued,
    ) -> Result<Value> {
        let root = PathBuf::from(projects::normalize(&project)?);
        let analysis =
            blocking(move || crate::quick::guided::plan_continued(&root, continued)).await?;
        Ok(serde_json::to_value(analysis)?)
    }

    /// Use a Count Table Instead…, for a plan.
    pub(super) async fn guided_plan_counts(
        &self,
        project: String,
        counts: String,
    ) -> Result<Value> {
        let root = PathBuf::from(projects::normalize(&project)?);
        self.trusted(vec![root.clone()], "use the count table for the plan")
            .await?;
        let analysis = blocking(move || crate::quick::guided::plan_counts(&root, &counts)).await?;
        Ok(serde_json::to_value(analysis)?)
    }

    pub(super) async fn save_reads(
        &self,
        project: String,
        selection: ReadsSelection,
    ) -> Result<Value> {
        let project = self
            .counting_project(&project, "edit the read samples")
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

    pub(super) async fn create_atac_reads(
        &self,
        parent: String,
        name: String,
        selection: ReadsSelection,
        assignments: Vec<AtacAssignment>,
        needs_confirmation: bool,
        chip: Option<sandhill_proto::ChipChoice>,
    ) -> Result<Value> {
        let journal = self.journal.clone();
        blocking(move || {
            let project = reads::create_atac(
                &parent,
                &name,
                selection,
                assignments,
                needs_confirmation,
                chip,
            )?;
            let path = project.to_string_lossy().into_owned();
            projects::trust::trust(&journal, &path)?;
            Ok(Value::String(path))
        })
        .await
    }

    pub(super) async fn save_atac_reads(
        &self,
        project: String,
        selection: ReadsSelection,
        assignments: Vec<AtacAssignment>,
        chip: Option<sandhill_proto::ChipChoice>,
    ) -> Result<Value> {
        let project = self
            .reads_project(&project, "edit ATAC-seq groups and replicates")
            .await?;
        let _gate = self.reads_gate.lock().await;
        let saved = blocking({
            let project = project.clone();
            move || reads::save_atac_selection(&project, selection, assignments, chip)
        })
        .await?;
        self.pipeline_reviews.lock().unwrap().remove(&project);
        Ok(serde_json::to_value(saved)?)
    }

    pub(super) async fn plan_reads(
        &self,
        project: String,
        options: Option<ReadsOptions>,
        smaller: bool,
    ) -> Result<Value> {
        let project = self
            .counting_project(&project, "review the read count")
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
                    smaller,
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
        let project = self.counting_project(&project, "count reads").await?;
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
                    Some(approved.options.clone()),
                    approved.reference.reference.index == ReadsIndex::Small,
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
                    || current.barcode_lists.len() != approved.barcode_lists.len()
                    || current
                        .barcode_lists
                        .iter()
                        .zip(&approved.barcode_lists)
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
            .counting_project(&project, "continue counting reads")
            .await?;
        let _gate = self.reads_gate.lock().await;
        let state = self.reads_state_at(&project).await?;
        if !state.can_continue {
            bail!("There is no stopped read count to continue.");
        }
        self.launch_reads(project).await
    }

    pub(super) async fn resolve_reads_check(
        &self,
        project: String,
        sample: String,
        decision: ReadsCheckDecision,
    ) -> Result<Value> {
        let project = self
            .reads_project(&project, "answer the quick check")
            .await?;
        let _gate = self.reads_gate.lock().await;
        if self.reads_terminal(&project).is_some_and(|job| job.running) {
            bail!("Wait for the quick check to finish.");
        }
        let resume = blocking({
            let project = project.clone();
            move || run::resolve_check(&project, &sample, decision)
        })
        .await?;
        if resume {
            self.launch_reads(project).await
        } else {
            Ok(serde_json::to_value(self.reads_state_at(&project).await?)?)
        }
    }

    pub(super) async fn leave_out_failed_read(
        &self,
        project: String,
        sample: String,
    ) -> Result<Value> {
        let project = self
            .counting_project(&project, "leave out the failed sample")
            .await?;
        let _gate = self.reads_gate.lock().await;
        let running = self.reads_terminal(&project).is_some_and(|job| job.running);
        blocking({
            let project = project.clone();
            move || {
                if running {
                    run::leave_out_running(&project, &sample)
                } else {
                    run::leave_out_failed(&project, &sample)
                }
            }
        })
        .await?;
        Ok(serde_json::to_value(self.reads_state_at(&project).await?)?)
    }

    async fn launch_reads(&self, project: PathBuf) -> Result<Value> {
        self.reads_cleanup_reviews.lock().unwrap().remove(&project);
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

    /// One station of the quick count's small map, for its popup.
    pub(super) async fn reads_station(&self, project: String, station: String) -> Result<Value> {
        let project = self
            .reads_project(&project, "read a step of the count")
            .await?;
        let terminal = self.reads_terminal(&project);
        let detail = blocking(move || {
            run::stations::station_detail(
                &project,
                terminal.as_ref(),
                &station,
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs()),
            )
        })
        .await?;
        Ok(serde_json::to_value(detail)?)
    }

    async fn reads_state_at(&self, project: &Path) -> Result<sandhill_proto::ReadsRunState> {
        let terminal = self.reads_terminal(project);
        let project = project.to_path_buf();
        blocking(move || run::state(&project, terminal.as_ref())).await
    }

    pub(super) fn reads_terminal(&self, project: &Path) -> Option<TerminalInfo> {
        self.latest_job(project, reads_job)
    }

    /// `project`'s job that `kind` picks: the running one, else the
    /// latest.
    pub(super) fn latest_job(
        &self,
        project: &Path,
        kind: impl Fn(&TerminalInfo) -> bool,
    ) -> Option<TerminalInfo> {
        let path = project.to_str()?;
        self.terminals
            .list()
            .into_iter()
            .filter(|job| kind(job) && job.project.as_deref() == Some(path))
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

    pub(super) async fn plan_clean_reads(&self, project: String) -> Result<Value> {
        let project = self
            .counting_project(&project, "review unfinished read work")
            .await?;
        let _gate = self.reads_gate.lock().await;
        if self.reads_terminal(&project).is_some_and(|job| job.running) {
            bail!("Wait for the counting job to stop before cleaning up.");
        }
        let mut plan = blocking({
            let project = project.clone();
            move || run::plan_cleanup(&project)
        })
        .await?;
        plan.review = Some(uuid::Uuid::new_v4().simple().to_string());
        self.reads_cleanup_reviews
            .lock()
            .unwrap()
            .insert(project, plan.clone());
        Ok(serde_json::to_value(plan)?)
    }

    pub(super) async fn clean_reads(
        &self,
        project: String,
        review: Option<String>,
    ) -> Result<Value> {
        let project = self
            .counting_project(&project, "clean unfinished read work")
            .await?;
        let _gate = self.reads_gate.lock().await;
        let plan = {
            let mut reviews = self.reads_cleanup_reviews.lock().unwrap();
            let approved = review.as_ref().is_some_and(|token| {
                reviews.get(&project).and_then(|plan| plan.review.as_ref()) == Some(token)
            });
            anyhow::ensure!(approved, "Review what Clean Up will remove first.");
            let mut plan = reviews
                .remove(&project)
                .expect("the approved cleanup review");
            plan.review = None;
            plan
        };
        blocking({
            let project = project.clone();
            move || run::clean(&project, &plan)
        })
        .await?;
        Ok(serde_json::to_value(self.reads_state_at(&project).await?)?)
    }

    pub(super) async fn read_quality(&self, project: String) -> Result<Value> {
        let project = self
            .reads_project(&project, "read the quality measurements")
            .await?;
        blocking(move || {
            let quality = run::read_quality(&project)?;
            // A plan's design.md gets Read quality's rows beside the plan's;
            // the reads' measurements stand whether or not it can be written.
            if quality.is_some()
                && let Err(error) = crate::quick::design::note_quality(&project)
            {
                eprintln!("design.md's As sequenced wasn't updated: {error:#}");
            }
            Ok(serde_json::to_value(quality)?)
        })
        .await
    }

    pub(super) async fn reads_notices(&self, after_ms: i64) -> Result<Value> {
        let mut notices: Vec<_> = self
            .terminals
            .list()
            .iter()
            .filter(|job| reads_job(job) || super::pipeline_calls::pipeline_job(job))
            .filter_map(|job| self.terminals.reads_notice(job, after_ms))
            .collect();
        notices.sort_by(|a, b| (a.ended_ms, &a.terminal).cmp(&(b.ended_ms, &b.terminal)));
        Ok(serde_json::to_value(notices)?)
    }

    /// Whether a running job is one `uses` picks.
    pub(super) fn any_running(&self, uses: fn(&TerminalInfo) -> bool) -> bool {
        self.terminals
            .list()
            .iter()
            .any(|job| job.running && uses(job))
    }

    /// A tools review as the app shows it: in use while a job sets up or
    /// uses them (`busy` then joins its problems unless they are ready),
    /// and, when they need installing or repairing with nothing in the way,
    /// a review token. Returns the token and plan to keep for running it.
    pub(super) fn hold_tools_review(
        &self,
        state: &mut sandhill_proto::ReadsToolsReview,
        uses: fn(&TerminalInfo) -> bool,
        busy: &str,
    ) -> Option<(String, sandhill_proto::ReadsToolsPlan)> {
        if !state.in_use && self.any_running(uses) {
            state.in_use = true;
            state.installed = None;
            if state.plan.state != ReadsToolsState::Ready {
                state.problems.push(busy.into());
            }
        }
        let needed = matches!(
            state.plan.state,
            ReadsToolsState::NotInstalled | ReadsToolsState::NeedsRepair
        );
        (state.problems.is_empty() && needed).then(|| {
            let review = uuid::Uuid::new_v4().simple().to_string();
            state.review = Some(review.clone());
            (review, state.plan.clone())
        })
    }

    pub(super) async fn plan_reads_tools(&self, single_cell: bool) -> Result<Value> {
        let _gate = self.reads_gate.lock().await;
        let record = self.install_record();
        let mut state = blocking(move || reads::tools::review(&record, single_cell)).await?;
        let review = self.hold_tools_review(
            &mut state,
            uses_reads_tools,
            "A job is setting up or using the counting tools.",
        );
        self.reads_tools_review.lock().unwrap()[usize::from(single_cell)] = review;
        Ok(serde_json::to_value(state)?)
    }

    pub(super) async fn run_reads_tools(&self, review: String) -> Result<Value> {
        let _gate = self.reads_gate.lock().await;
        if self.any_running(uses_reads_tools) {
            bail!("A job is already using or setting up the counting tools.");
        }
        let (_, plan) = self
            .reads_tools_review
            .lock()
            .unwrap()
            .iter_mut()
            .find(|slot| slot.as_ref().is_some_and(|(token, _)| token == &review))
            .and_then(Option::take)
            .context("Review the counting tools before making changes.")?;
        let executable = self.options.executable.clone();
        let record = self.install_record();
        self.quick_job(move |log| {
            crate::quick::install::launch(
                &executable,
                &record,
                crate::quick::install::Job::ReadsTools(plan),
                log,
                READS_TOOLS_JOB,
            )
        })
        .await
    }

    pub(super) async fn list_reads_references(&self) -> Result<Value> {
        let record = self.install_record();
        let list = blocking(move || reference::list(&record)).await?;
        self.with_reads_usage(list).await
    }

    pub(super) async fn check_reads_reference(
        &self,
        reference: ReadsReferenceInput,
        single_cell: bool,
    ) -> Result<Value> {
        blocking(move || {
            Ok(serde_json::to_value(reference::inspect_files(
                &reference,
                single_cell,
            ))?)
        })
        .await
    }

    pub(super) async fn reads_reference_send(
        &self,
        project: String,
        pipeline: bool,
    ) -> Result<Value> {
        let project = self
            .reads_project(&project, "review the reference to send")
            .await?;
        let record = self.install_record();
        blocking(move || {
            Ok(serde_json::to_value(transfer::review(
                &record, &project, pipeline,
            )?)?)
        })
        .await
    }

    pub(super) async fn plan_reads_reference_fetch(
        &self,
        download: transfer::Download,
    ) -> Result<Value> {
        let record = self.install_record();
        blocking(move || {
            Ok(serde_json::to_value(transfer::plan_fetch(
                &record, &download,
            )?)?)
        })
        .await
    }

    pub(super) async fn fetch_reads_reference(
        &self,
        download: transfer::Download,
    ) -> Result<Value> {
        let executable = self.options.executable.clone();
        let record = self.install_record();
        self.quick_job(move |log| {
            let review = transfer::plan_fetch(&record, &download)?;
            ensure!(
                review.reference == download.reference,
                "The reference folder changed. Review the Mac download again."
            );
            ensure!(review.problems.is_empty(), "{}", review.problems.join(" "));
            crate::quick::install::launch(
                &executable,
                &record,
                crate::quick::install::Job::ReadsReference(download),
                log,
                "Download the read reference",
            )
        })
        .await
    }

    pub(super) async fn read_reads_reference_chunk(
        &self,
        reference: ReadsReferenceUsed,
        file: String,
        offset: u64,
    ) -> Result<Value> {
        let record = self.install_record();
        blocking(move || {
            Ok(serde_json::to_value(transfer::read(
                &record, &reference, &file, offset,
            )?)?)
        })
        .await
    }

    pub(super) async fn receive_reads_reference_chunk(
        &self,
        project: String,
        reference: ReadsReferenceUsed,
        file: String,
        chunk: ReadsReferenceChunk,
        pipeline: bool,
    ) -> Result<Value> {
        let project = self.reads_project(&project, "send the reference").await?;
        let record = self.install_record();
        blocking(move || {
            Ok(serde_json::to_value(transfer::receive(
                &record, &project, &reference, &file, chunk, pipeline,
            )?)?)
        })
        .await
    }

    pub(super) async fn set_reads_reference_folder(&self, folder: Option<String>) -> Result<Value> {
        let _gate = self.reads_gate.lock().await;
        let record = self.install_record();
        let list = blocking(move || reference::set_root(&record, folder.as_deref())).await?;
        self.with_reads_usage(list).await
    }

    pub(super) async fn remove_reads_reference(
        &self,
        reference: sandhill_proto::ReadsReferenceUsed,
    ) -> Result<Value> {
        let _gate = self.reads_gate.lock().await;
        let record = self.install_record();
        let active = self.active_projects(reads_job);
        let list = blocking(move || {
            if active
                .iter()
                .any(|path| run::approved_reference(path).as_ref() == Some(&reference))
            {
                bail!("A reads job is using this reference.");
            }
            reference::remove(&record, &reference)
        })
        .await?;
        self.with_reads_usage(list).await
    }

    /// The projects of the running jobs `kind` picks.
    pub(super) fn active_projects(
        &self,
        kind: fn(&TerminalInfo) -> bool,
    ) -> std::collections::BTreeSet<PathBuf> {
        self.terminals
            .list()
            .into_iter()
            .filter(|job| job.running && kind(job))
            .filter_map(|job| job.project.map(PathBuf::from))
            .collect()
    }

    pub(super) async fn with_reads_usage(&self, mut list: ReadsReferences) -> Result<Value> {
        if list.entries.is_empty() {
            return Ok(serde_json::to_value(list)?);
        }
        let active = self.active_projects(reads_job);
        let journal = self.journal.clone();
        blocking(move || {
            for path in known_projects(&journal, &active)? {
                let Ok(analysis) = crate::quick::guided::read(&path) else {
                    continue;
                };
                let counting = active.contains(&path);
                let current = counting.then(|| run::approved_reference(&path)).flatten();
                let stored = analysis.reads.and_then(|reads| reads.reference);
                let Some(reference) = current.or(stored) else {
                    continue;
                };
                if let Some(entry) = list
                    .entries
                    .iter_mut()
                    .find(|entry| entry.reference == reference)
                {
                    entry.in_use |= counting;
                    entry.analyses.push(ReadsReferenceAnalysis {
                        project: path.to_string_lossy().into_owned(),
                        name: analysis.name,
                        counting,
                    });
                }
            }
            Ok(serde_json::to_value(list)?)
        })
        .await
    }

    pub(super) async fn reads_project(
        &self,
        project: &str,
        action: &'static str,
    ) -> Result<PathBuf> {
        let path = PathBuf::from(projects::normalize(project)?);
        self.trusted(vec![path.clone()], action).await?;
        Ok(path)
    }

    /// A request that counts, cleans up or changes the counts: refused in
    /// an experiment's analysis made from a run of several, whose counting
    /// is the run's (`docs/design/experiment-groups-plan.md`, section 3.4).
    pub(super) async fn counting_project(
        &self,
        project: &str,
        action: &'static str,
    ) -> Result<PathBuf> {
        let path = self.reads_project(project, action).await?;
        let check = path.clone();
        blocking(move || reads::experiments::analyses::refuse_made(&check)).await?;
        Ok(path)
    }

    /// The run's Experiments step.
    pub(super) async fn reads_experiments(&self, project: String) -> Result<Value> {
        let project = self
            .reads_project(&project, "read the run's experiments")
            .await?;
        let state = blocking(move || reads::experiments::analyses::state(&project)).await?;
        Ok(serde_json::to_value(state)?)
    }

    pub(super) async fn reads_similarity(&self, project: String) -> Result<Value> {
        let project = self
            .reads_project(&project, "compare the run’s samples")
            .await?;
        let figure = blocking(move || reads::experiments::analyses::similarity(&project)).await?;
        Ok(serde_json::to_value(figure)?)
    }

    pub(super) async fn experiment_plans(&self) -> Result<Value> {
        let journal = self.journal.clone();
        blocking(move || {
            let projects = known_projects(&journal, &Default::default())?;
            let plans: Vec<_> = projects
                .iter()
                .filter_map(|path| reads::experiments::analyses::plan_choice(path))
                .collect();
            Ok(serde_json::to_value(plans)?)
        })
        .await
    }

    pub(super) async fn experiment_plan_samples(
        &self,
        project: String,
        samples: Vec<String>,
    ) -> Result<Value> {
        let project = self
            .reads_project(&project, "check the plan’s sample IDs")
            .await?;
        let review =
            blocking(move || reads::experiments::analyses::review_plan(&project, &samples)).await?;
        Ok(serde_json::to_value(review)?)
    }

    pub(super) async fn experiment_plan_copy(
        &self,
        project: String,
        host: String,
        sheet_sha256: String,
    ) -> Result<Value> {
        let project = self
            .reads_project(&project, "continue this plan on the counting device")
            .await?;
        let copy = blocking(move || {
            reads::experiments::analyses::copy_plan(&project, host, &sheet_sha256)
        })
        .await?;
        Ok(serde_json::to_value(copy)?)
    }

    pub(super) async fn use_experiment_counts_in_plan(
        &self,
        project: String,
        experiment: String,
        mut destination: sandhill_proto::ExperimentPlanDestination,
        sheet_sha256: String,
    ) -> Result<Value> {
        let project = self
            .reads_project(&project, "use the experiment’s counts in a plan")
            .await?;
        if let sandhill_proto::ExperimentPlanDestination::Here { project } = &mut destination {
            *project = self
                .reads_project(project, "use the counts in this plan")
                .await?
                .to_string_lossy()
                .into_owned();
        }
        let _gate = self.reads_gate.lock().await;
        let journal = self.journal.clone();
        blocking(move || {
            let path = reads::experiments::analyses::into_plan(
                &project,
                &experiment,
                destination,
                &sheet_sha256,
            )?;
            let path = path.to_string_lossy().into_owned();
            projects::trust::trust(&journal, &path)?;
            Ok(Value::String(path))
        })
        .await
    }

    /// Make the Analyses (and Make Again): each made analysis is trusted,
    /// as Start an Analysis trusts the one it makes.
    pub(super) async fn make_experiment_analyses(
        &self,
        project: String,
        experiments: Vec<String>,
    ) -> Result<Value> {
        let project = self
            .reads_project(&project, "make the experiments' analyses")
            .await?;
        let _gate = self.reads_gate.lock().await;
        let journal = self.journal.clone();
        let state = blocking(move || {
            for made in reads::experiments::analyses::make(&project, &experiments)? {
                projects::trust::trust(&journal, &made.to_string_lossy())?;
            }
            reads::experiments::analyses::state(&project)
        })
        .await?;
        Ok(serde_json::to_value(state)?)
    }

    /// Move to… in the Experiments step.
    pub(super) async fn move_experiment_sample(
        &self,
        project: String,
        sample: String,
        to: Option<String>,
    ) -> Result<Value> {
        let project = self
            .reads_project(&project, "move a sample to another experiment")
            .await?;
        let _gate = self.reads_gate.lock().await;
        let state = blocking(move || {
            reads::experiments::analyses::move_sample(&project, &sample, to)?;
            reads::experiments::analyses::state(&project)
        })
        .await?;
        Ok(serde_json::to_value(state)?)
    }

    /// Rename… in the Experiments step.
    pub(super) async fn rename_experiment(
        &self,
        project: String,
        from: String,
        to: String,
    ) -> Result<Value> {
        let project = self.reads_project(&project, "rename an experiment").await?;
        let _gate = self.reads_gate.lock().await;
        let state = blocking(move || {
            reads::experiments::analyses::rename(&project, &from, &to)?;
            reads::experiments::analyses::state(&project)
        })
        .await?;
        Ok(serde_json::to_value(state)?)
    }
}

fn reads_job(job: &TerminalInfo) -> bool {
    job.kind == TERMINAL_JOB && job.title == run::TITLE && job.job.is_none()
}

fn uses_reads_tools(job: &TerminalInfo) -> bool {
    reads_job(job) || job.kind == TERMINAL_JOB && job.title == READS_TOOLS_JOB
}

/// Every project this device knows: `active` (the running jobs'), those
/// opened lately, and the trusted folders.
pub(super) fn known_projects(
    journal: &Journal,
    active: &std::collections::BTreeSet<PathBuf>,
) -> Result<std::collections::BTreeSet<PathBuf>> {
    let mut projects = active.clone();
    projects.extend(
        journal
            .recent_projects()?
            .into_iter()
            .map(|(path, _)| PathBuf::from(path)),
    );
    projects.extend(
        projects::trust::list(journal)?
            .into_iter()
            .map(|folder| PathBuf::from(folder.path)),
    );
    Ok(projects)
}
