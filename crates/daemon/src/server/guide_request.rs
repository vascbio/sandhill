//! One request to a session's R or Python, in the parts that a request a
//! window waits for shares with a run the daemon carries
//! (`step_runs`): checked and set up, sent, its answer read, and what it
//! adds to `steps.R`.

use std::time::Duration;

use anyhow::ensure;
use sandhill_proto::{
    EVENT_RUN_FINISHED, GuideAuthor, GuidedLanguage, GuidedStepId, QuickRequest, QuickResult,
};
use tokio::sync::broadcast::error::RecvError;

use super::step_stop::{STOPPED, StepStop};
use super::*;
use crate::quick::answer::{Adds, Said, Whose, problem, proposes, read};
use crate::quick::reads::pipeline::atac_guide;
use crate::quick::staged::Stage;
use crate::quick::{folder, guide_workbook, guided, guided_python, python_run, run};

/// How long one template may run: loading a large table, a big heatmap. A
/// Guide step that the daemon carries has no limit.
const RUN_TIMEOUT: Duration = Duration::from_secs(600);

/// How long a Guide's step waits for what else runs in its session.
const SHORT_WORK: Duration = Duration::from_secs(5);

/// [`RUN_TIMEOUT`], or a test's own.
fn run_timeout() -> Duration {
    std::env::var("SANDHILL_TEST_REQUEST_LIMIT_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map_or(RUN_TIMEOUT, Duration::from_millis)
}

pub(super) enum Checked {
    /// Known without asking R or Python: what is in the way, mostly.
    Answered(Box<QuickResult>),
    Ready(Box<Ready>),
}

/// Checked, with the session set up for it.
pub(super) struct Ready {
    pub code: String,
    pub whose: Whose,
    /// The sheet of a workbook, as a file for Python to read.
    staged_sheet: Option<tempfile::NamedTempFile>,
    pub gene_table: Option<HeldGeneTable>,
}

/// Where a release keeps its gene table, and the lock on it.
pub(super) type HeldGeneTable = (atac_guide::GuidePaths, std::fs::File);

/// Another analysis can hold the lock for minutes, which `wait` waits for.
pub(super) fn hold_gene_table(project: &Path, wait: bool) -> Result<HeldGeneTable> {
    let paths = atac_guide::paths(project)?;
    let lock = if wait {
        atac_guide::gene_table_lock(&paths.gene_table)
    } else {
        atac_guide::gene_table_lock_now(&paths.gene_table)
    };
    let lock = lock.context("Could not lock the gene table in the reference folder.")?;
    Ok((paths, lock))
}

/// What a window's own request makes, which goes with it.
struct Staged(Stage);

impl Drop for Staged {
    fn drop(&mut self) {
        self.0.discard();
    }
}

fn answered(message: String) -> Result<Checked> {
    Ok(Checked::Answered(Box::new(problem(message))))
}

impl Daemon {
    /// The name of the folder that has what `id` makes until it is whole.
    pub(super) fn stage_name(&self, id: &str) -> String {
        Stage::name(self.state.root(), id)
    }

    /// Runs the request until it ends, is stopped or is given up.
    pub(super) async fn quick_run(
        &self,
        session: String,
        project: String,
        request: QuickRequest,
        guided_step: Option<GuidedStepId>,
        author: Option<sandhill_proto::GuideAuthor>,
        connection: u64,
    ) -> Result<Value> {
        let step = guided_step.is_some();
        let stop = self.step_stops.start(&session, connection, step);
        // One that its window sent just before it closed the project.
        let root = projects::normalize(&project)?;
        ensure!(!self.windows.has_closed(connection, &root), STOPPED);
        tokio::select! {
            result = self.quick_request(&stop, session, project, request, guided_step, author) => result,
            () = stop.given_up() => bail!(STOPPED),
        }
    }

    /// Defines the templates quietly, then runs the request as one visible
    /// line, shown as run by Sandhill: its plot shows in the Console, and
    /// the app opens a pressed button's plot in the plot window.
    async fn quick_request(
        &self,
        stop: &StepStop,
        session: String,
        project: String,
        request: QuickRequest,
        guided_step: Option<GuidedStepId>,
        author: Option<GuideAuthor>,
    ) -> Result<Value> {
        // Where this request's time goes, kept however it ends
        // (`crate::timings`; docs/design/performance-plan.md, phase 0).
        let mut stages = self.timings.start(run::timing_name(&request));
        // `stop` is heard from here to the end: between the parts of the
        // request, while it waits, and by its own code once that is sent.
        // The set-up's own runs end by themselves, so the kernel is free
        // again when this returns.
        let root = PathBuf::from(projects::normalize(&project)?);
        let token = uuid::Uuid::new_v4().simple().to_string();
        let staged = Staged(Stage::new(&root, &self.stage_name(&token)));
        let checked = self
            .check_request(
                stop,
                &mut stages,
                &session,
                &root,
                &request,
                guided_step,
                &token,
                None,
                Some(&staged.0),
            )
            .await?;
        let ready = match checked {
            Checked::Answered(result) => return Ok(serde_json::to_value(result)?),
            Checked::Ready(ready) => *ready,
        };
        let name = ready.whose.language();
        let handle = self.live(&session)?;
        let mut events = handle.subscribe();
        let started = send(&handle, &request, ready.code).await?;
        let finished = async {
            let mut stopping = false;
            loop {
                let event = tokio::select! {
                    event = events.recv() => event,
                    () = stop.asked(), if !stopping => {
                        stopping = true;
                        handle.stop_run(&started.run).await?;
                        continue;
                    }
                };
                match event {
                    Ok(event) if event.run.as_deref() == Some(started.run.as_str()) => {
                        if event.msg_type == EVENT_RUN_FINISHED {
                            return Ok(());
                        }
                    }
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => bail!("the {name} session ended"),
                }
            }
        };
        match tokio::time::timeout(run_timeout(), finished).await {
            Ok(result) => result?,
            Err(_) => bail!("This took too long; the {name} session may still be busy"),
        }
        // Also when the code ended just before the interrupt: the step says
        // that it was stopped, so `steps.R` doesn't have it either.
        stop.check()?;
        drop(ready.staged_sheet);
        stages.mark("ran");
        let said = staged.0.said(self.said(&started.run, &token, name)?);
        let read = read(&request, ready.whose, said).and_then(|result| {
            if result.problem.is_none() {
                staged.0.check(&request, &result)?;
            }
            Ok(result)
        });
        let mut result = match read {
            Err(err) => bail!(
                staged
                    .0
                    .full(&format!("{err:#}"))
                    .unwrap_or(format!("{err:#}"))
            ),
            Ok(result) => result,
        };
        if let Some(problem) = &mut result.problem {
            if problem.missing_packages.is_empty()
                && let Some(full) = staged.0.full(&problem.message)
            {
                problem.message = full;
            }
            if ready.whose.guide && !ready.whose.python_sheet {
                return Ok(serde_json::to_value(result)?);
            }
            bail!("{}", problem.message);
        }
        if !result.figures.is_empty() {
            result.plot_run = Some(started.run);
        }
        stages.mark("read back");
        keep_gene_table(&root, ready.gene_table, &result).await?;
        let recorded = blocking(move || {
            let now = crate::journal::now_ms();
            let adds = Adds::of(
                &root,
                &request,
                ready.whose,
                &mut result,
                author.as_ref(),
                now,
            )?;
            staged.0.publish_alone()?;
            if let Some(adds) = &adds {
                adds.write(&root)?;
            }
            Ok((adds.is_some(), result))
        });
        let (recorded, result) = recorded.await?;
        if recorded {
            stages.mark("recorded");
        }
        Ok(serde_json::to_value(result)?)
    }

    /// Everything before the request's own code: what is in its way, and
    /// the templates in the session. `answer` is the file that its answer
    /// is also written to, for a run that outlives this daemon; `stage`
    /// has what it makes until all of it is there.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn check_request(
        &self,
        stop: &StepStop,
        stages: &mut crate::timings::Stages,
        session: &str,
        root: &Path,
        request: &QuickRequest,
        guided_step: Option<GuidedStepId>,
        token: &str,
        answer: Option<&Path>,
        stage: Option<&Stage>,
    ) -> Result<Checked> {
        let waits = answer.is_some() || guided_step.is_some();
        let root = root.to_owned();
        self.trusted(vec![root.clone()], "explore tables").await?;
        if let Some(problem) = crate::quick::differential_design::request_problem(request) {
            return answered(problem);
        }
        let info = self.session_info(session)?;
        let session_language = crate::cells::normalize_language(&info.language);
        let sheet_request = matches!(
            request,
            QuickRequest::Sheets { .. }
                | QuickRequest::Load { .. }
                | QuickRequest::Pairs { .. }
                | QuickRequest::Factors { .. }
        );
        let python_step = match request {
            QuickRequest::ScQualityPython { .. } => Some(GuidedStepId::Quality),
            QuickRequest::ScNormalisePython { .. } => Some(GuidedStepId::Normalise),
            QuickRequest::ScClusterPython { .. } => Some(GuidedStepId::Clusters),
            QuickRequest::ScMarkersPython { .. } => Some(GuidedStepId::Markers),
            QuickRequest::ScNamesPython { .. } | QuickRequest::ScSuggestScsa { .. } => {
                Some(GuidedStepId::Names)
            }
            QuickRequest::ScComparePython { .. } => Some(GuidedStepId::Compare),
            QuickRequest::ScPathwaysPython { .. } => Some(GuidedStepId::Pathways),
            _ => None,
        };
        let single_cell = matches!(
            request,
            QuickRequest::ScRead { .. }
                | QuickRequest::ScQuality { .. }
                | QuickRequest::ScCluster { .. }
                | QuickRequest::ScMarkers { .. }
                | QuickRequest::ScNames { .. }
                | QuickRequest::ScCompare { .. }
                | QuickRequest::ScPathways { .. }
        ) || python_step.is_some();
        let guide = root.join(sandhill_proto::GUIDED_RECORD).is_file()
            && (guided_step.is_some()
                || single_cell
                || sheet_request && session_language == "python");
        let analysis = guide.then(|| guided::read(&root)).transpose()?;
        let language = analysis
            .as_ref()
            .map_or(GuidedLanguage::R, |analysis| analysis.language);
        if !session_language.eq_ignore_ascii_case(language.label()) {
            if guide {
                bail!(
                    "This analysis runs in {}, and this session is {}.",
                    language.label(),
                    info.language
                );
            }
            bail!(
                "Exploring tables runs in R, and this session is {}",
                info.language
            );
        }
        let python = language == GuidedLanguage::Python;
        let python_sheet = python && sheet_request;
        if python {
            ensure!(
                info.project.as_deref() == root.to_str(),
                "Start a Python session for this analysis first."
            );
        }
        let figure_step = if python_sheet {
            ensure!(
                guided_step.is_none(),
                "Read the sample sheet before running the step."
            );
            None
        } else if python {
            let step = match (python_step, &request) {
                (Some(step), _) => step,
                (_, QuickRequest::ScRead { .. }) => GuidedStepId::Samples,
                (_, QuickRequest::ScQuality { .. }) => {
                    return answered(
                        "Use the Python Quality check cutoffs for this analysis.".into(),
                    );
                }
                (_, QuickRequest::ScCluster { .. }) => {
                    return answered("Use the Python Clusters settings for this analysis.".into());
                }
                (_, QuickRequest::ScMarkers { .. }) => {
                    return answered(
                        "Use the Python Marker genes request for this analysis.".into(),
                    );
                }
                (_, QuickRequest::ScNames { .. }) => {
                    return answered(
                        "Use the Python Name the clusters request for this analysis.".into(),
                    );
                }
                (_, QuickRequest::ScCompare { .. }) => {
                    return answered(
                        "Use the Python Compare conditions settings for this analysis.".into(),
                    );
                }
                (_, QuickRequest::ScPathways { .. }) => {
                    return answered("Use the Python Pathways settings for this analysis.".into());
                }
                _ => {
                    let step = guided_step.map_or("This step", GuidedStepId::label);
                    return answered(format!("{step} is not available in Python yet."));
                }
            };
            ensure!(
                guided_step.is_none_or(|id| id == step),
                "This Python request belongs to {}.",
                step.label()
            );
            Some(step)
        } else {
            ensure!(python_step.is_none(), "This step needs a Python analysis.");
            guided_step
        };
        let preflight = analysis
            .as_ref()
            .zip(figure_step)
            .filter(|(analysis, _)| analysis.kind.peaks())
            .map(|(analysis, step)| {
                let enrichment = folder::card(&root)
                    .map(|card| card.enrichment)
                    .unwrap_or_default();
                (
                    step,
                    crate::quick::guide_r_packages::remaining(analysis, step, request, &enrichment),
                )
            });
        if let Some((step, packages)) = preflight.filter(|(_, packages)| !packages.is_empty()) {
            self.idle_soon(waits, session, stop).await?;
            let printed = self
                .quietly_for(
                    session,
                    "check the Guide's R packages",
                    Duration::from_secs(120),
                    |_| Some(crate::quick::guide_r_packages::check_code(&packages)),
                )
                .await?;
            stop.check()?;
            if let Some(problem) =
                crate::quick::guide_r_packages::problem(&printed.stdout, &packages, step)
            {
                return Ok(Checked::Answered(Box::new(QuickResult {
                    problem: Some(problem),
                    ..QuickResult::default()
                })));
            }
        }
        let mut resolved = match run::resolve(&root, request) {
            Err(error) if python && !python_sheet => return answered(format!("{error:#}")),
            result => result?,
        };
        let mut staged_sheet = None;
        if python_sheet {
            match &mut resolved {
                QuickRequest::Sheets { file } => {
                    ensure!(guide_workbook::is_excel(file), "Choose an Excel workbook.");
                    let file = file.clone();
                    let sheets = blocking(move || guide_workbook::sheets(&file)).await?;
                    return Ok(Checked::Answered(Box::new(QuickResult {
                        sheets,
                        ..QuickResult::default()
                    })));
                }
                QuickRequest::Load { file, sheet, .. } => {
                    ensure!(
                        sandhill_proto::quick_table_stem(file).is_some(),
                        "Choose a sample sheet."
                    );
                    if guide_workbook::is_excel(file) {
                        let (original, selected) = (file.clone(), sheet.clone());
                        let staged = blocking(move || {
                            guide_workbook::stage_sheet(&original, selected.as_deref())
                        })
                        .await?;
                        *file = staged.path().to_string_lossy().into_owned();
                        staged_sheet = Some(staged);
                    }
                }
                _ => {}
            }
        }
        let mut figures = run::figure_target(&root, figure_step, request)?;
        let stage = match stage {
            Some(stage) => match stage.redirect(&mut resolved, figures.as_mut()) {
                Ok(any) => any.then_some(stage),
                Err(err) => return answered(format!("{err:#}")),
            },
            None => None,
        };
        // Nearby genes makes the release's gene table when it isn't kept
        // yet (question 788): the run holds the table's build lock, so a
        // second analysis waits rather than making it twice.
        let gene_table = if matches!(request, QuickRequest::AtacNearby { .. }) {
            let project = root.clone();
            let locked = blocking(move || {
                let held = hold_gene_table(&project, true)?;
                atac_guide::clear_stale(&held.0)?;
                Ok(held)
            });
            // Once stopped, a lock that comes later is let go again at once.
            tokio::select! {
                locked = locked => Some(locked?),
                () = stop.asked() => None,
            }
        } else {
            None
        };
        stop.check()?;
        stages.mark("checked");
        let set_up = if python {
            "set up the Python Guide"
        } else {
            "set up exploring tables"
        };
        // The session is asked first whether it already has this version
        // of the templates: sending all 606 KB of them for R to read and
        // set aside cost 34 ms of every request, and Python's 150 KB cost
        // 98 ms (docs/design/performance-plan.md, section 4 and phase 3).
        self.idle_soon(waits, session, stop).await?;
        let defined = self
            .quietly_for(session, set_up, Duration::from_secs(60), |_| {
                Some(if python {
                    python_run::defined_code()
                } else {
                    run::defined_code()
                })
            })
            .await?
            .stdout
            .trim()
            == if python { "True" } else { "TRUE" };
        stop.check()?;
        if !defined {
            self.idle_soon(waits, session, stop).await?;
            self.quietly_for(session, set_up, Duration::from_secs(60), |_| {
                Some(if python {
                    python_run::define_code()
                } else {
                    run::define_code()
                })
            })
            .await?;
        }
        stages.mark("set up");
        let code = if python {
            let context = if python_sheet {
                None
            } else {
                let own = self.own_folder();
                let record = self.install_record();
                let project = root.clone();
                let kernel = info.kernel;
                Some(
                    blocking(move || {
                        Ok(guided_python::run_context(
                            &crate::kernelspecs::Search::from_env()
                                .in_project(Some(&project))
                                .in_own(own),
                            &record,
                            &kernel,
                        ))
                    })
                    .await?,
                )
            };
            let (context, figures) = (context.as_ref(), figures.as_ref());
            python_run::visible_code(&resolved, token, context, figures, answer, stage)?
        } else {
            run::visible_code(&resolved, token, &root, figures.as_ref(), answer, stage)?
        };
        stop.check()?;
        Ok(Checked::Ready(Box::new(Ready {
            code,
            whose: Whose {
                guide,
                python,
                python_sheet,
                proposed: proposes(analysis.as_ref()),
            },
            staged_sheet,
            gene_table,
        })))
    }

    /// What the ended `run` printed: its reply after `token`, or its error.
    pub(super) fn said(&self, run: &str, token: &str, name: &str) -> Result<Said> {
        let mut stdout = String::new();
        for (msg_type, content) in self.journal.run_events(run, i64::MAX)? {
            match msg_type.as_str() {
                "stream" if content["name"] == "stdout" => {
                    stdout.push_str(content["text"].as_str().unwrap_or(""))
                }
                "error" => {
                    let fallback = format!("{name} stopped");
                    let message = content["evalue"].as_str().unwrap_or(&fallback).trim();
                    return Ok(Said::Error(message.to_owned()));
                }
                _ => {}
            }
        }
        Ok(Said::Reply(run::reply(&stdout, token)?))
    }
}

impl Daemon {
    /// A Guide's step (`waits`) waits a moment for what else runs in the
    /// session: the sample table, which the window puts there once it has
    /// read the sample sheet, takes a few milliseconds and once cost a step
    /// its run. Longer work is refused as busy.
    async fn idle_soon(&self, waits: bool, session: &str, stop: &StepStop) -> Result<()> {
        if !waits {
            return Ok(());
        }
        let started = std::time::Instant::now();
        while self.session_info(session)?.pending_runs > 0 && started.elapsed() < SHORT_WORK {
            tokio::select! {
                () = tokio::time::sleep(Duration::from_millis(20)) => {}
                () = stop.asked() => break,
            }
        }
        stop.check()
    }
}

/// Sends a request's code, shown as run by Sandhill.
pub(super) async fn send(
    handle: &SessionHandle,
    request: &QuickRequest,
    code: String,
) -> Result<sandhill_proto::RunStarted> {
    // Compare Groups worked out again while a number is typed runs quietly
    // (Q1071), and so does a figure page drawn again.
    let quiet = matches!(
        request,
        QuickRequest::CompareGroups { live: true, .. } | QuickRequest::FigurePage { .. }
    );
    handle
        .execute(code, None, quiet, Some("Sandhill".into()), None)
        .await
}

/// Keeps the gene table that Nearby genes made, and lets the next analysis
/// have it.
pub(super) async fn keep_gene_table(
    root: &Path,
    held: Option<HeldGeneTable>,
    result: &QuickResult,
) -> Result<()> {
    let Some((paths, lock)) = held else {
        return Ok(());
    };
    if result.facts["gene_table_built"].as_bool() != Some(true) {
        return Ok(());
    }
    let project = root.to_owned();
    blocking(move || {
        atac_guide::keep_gene_table(&paths, &project)?;
        drop(lock);
        Ok(())
    })
    .await
}
