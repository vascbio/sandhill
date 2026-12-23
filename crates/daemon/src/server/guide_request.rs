//! One request to a session's R or Python, in the parts that a request a
//! window waits for shares with a run the daemon carries
//! (`guide_runs`): checked and set up, sent, its answer read, and what it
//! adds to `steps.R`.

use std::time::Duration;

use anyhow::ensure;
use sandhill_proto::{
    EVENT_RUN_FINISHED, GuideAuthor, GuidedLanguage, GuidedStepId, QuickProblem, QuickRequest,
    QuickResult,
};
use tokio::sync::broadcast::error::RecvError;

use super::step_stop::{STOPPED, StepStop};
use super::*;
use crate::quick::reads::pipeline::atac_guide;
use crate::quick::{folder, guide_workbook, guided, guided_python, python_run, run};

/// How long one template may run: loading a large table, a big heatmap. A
/// Guide step that the daemon carries has no limit.
const RUN_TIMEOUT: Duration = Duration::from_secs(600);

/// Whose request it is, which decides how its answer is read and kept.
#[derive(Clone, Copy, Debug)]
pub(super) struct Whose {
    /// An analysis's, not an explored table's.
    guide: bool,
    python: bool,
    /// A sample sheet, which Python's Guide reads as R's does.
    python_sheet: bool,
    /// An agent proposes choices in this Guide; in others it asks for the
    /// run alone.
    proposed: bool,
}

impl Whose {
    fn language(self) -> &'static str {
        let python = GuidedLanguage::Python.label();
        if self.python {
            python
        } else {
            GuidedLanguage::R.label()
        }
    }
}

/// RT-qPCR, Western blot and single-cell ask for the run alone.
fn proposes(analysis: Option<&sandhill_proto::GuidedAnalysis>) -> bool {
    analysis.is_none_or(|analysis| analysis.agent_steps().contains(&GuidedStepId::Changed))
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
    gene_table: Option<(atac_guide::GuidePaths, std::fs::File)>,
}

/// What R or Python said at the end of a request.
pub(super) enum Said {
    Reply(Value),
    Error(String),
}

fn answered(message: String) -> Result<Checked> {
    Ok(Checked::Answered(Box::new(problem(message))))
}

fn problem(message: String) -> QuickResult {
    QuickResult {
        problem: Some(QuickProblem {
            message,
            missing_packages: Vec::new(),
            python_compatibility: None,
            doublet_fallback: None,
        }),
        ..QuickResult::default()
    }
}

impl Daemon {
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
        stop: &StepStop<'_>,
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
        match tokio::time::timeout(RUN_TIMEOUT, finished).await {
            Ok(result) => result?,
            Err(_) => bail!("This took too long; the {name} session may still be busy"),
        }
        // Also when the code ended just before the interrupt: the step says
        // that it was stopped, so `steps.R` doesn't have it either.
        stop.check()?;
        drop(ready.staged_sheet);
        stages.mark("ran");
        let said = self.said(&started.run, &token, name)?;
        let mut result = read(&request, ready.whose, said)?;
        if let Some(problem) = &result.problem {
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
    /// is also written to, for a run that outlives this daemon.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn check_request(
        &self,
        stop: &StepStop<'_>,
        stages: &mut crate::timings::Stages,
        session: &str,
        root: &Path,
        request: &QuickRequest,
        guided_step: Option<GuidedStepId>,
        token: &str,
        answer: Option<&Path>,
    ) -> Result<Checked> {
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
        let figures = run::figure_target(&root, figure_step, request)?;
        // Nearby genes makes the release's gene table when it isn't kept
        // yet (question 788): the run holds the table's build lock, so a
        // second analysis waits rather than making it twice.
        let gene_table = if matches!(request, QuickRequest::AtacNearby { .. }) {
            use crate::quick::reads::pipeline::atac_guide;
            let project = root.clone();
            let locked = blocking(move || {
                let paths = atac_guide::paths(&project)?;
                let lock = atac_guide::gene_table_lock(&paths.gene_table)
                    .context("Could not lock the gene table in the reference folder.")?;
                atac_guide::clear_stale(&paths)?;
                Ok((paths, lock))
            });
            // Another analysis can hold the lock for minutes. Once stopped,
            // a lock that comes later is let go again at once.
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
            python_run::visible_code(&resolved, token, context.as_ref(), figures.as_ref(), answer)?
        } else {
            run::visible_code(&resolved, token, &root, figures.as_ref(), answer)?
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

/// The result in what R or Python said. A Guide's step shows a problem in
/// its page, and Python's errors too.
pub(super) fn read(request: &QuickRequest, whose: Whose, said: Said) -> Result<QuickResult> {
    match said {
        Said::Reply(reply) => run::result(request, reply),
        Said::Error(message) if whose.python && !whose.python_sheet => Ok(problem(message)),
        Said::Error(message) => {
            bail!("{}", message.strip_prefix("Error: ").unwrap_or(&message))
        }
    }
}

/// Keeps the gene table that Nearby genes made, and lets the next analysis
/// have it.
async fn keep_gene_table(
    root: &Path,
    held: Option<(atac_guide::GuidePaths, std::fs::File)>,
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

/// What a finished request adds to the project beside its step: its lines
/// in `steps.R`, and the package that named a GEO table's genes.
pub(super) struct Adds {
    /// As asked, with names relative to the folder, so `steps.R` still
    /// runs after the folder moves; a GMT file from elsewhere by its copy
    /// in `data/`.
    step: QuickRequest,
    lines: Option<String>,
    symbol_package: Option<String>,
}

impl Adds {
    /// `None` when there is nothing to run again: Python's steps (the Guide
    /// saves their request and facts with the step), a Quality check that
    /// failed, and a comparison of one condition.
    pub(super) fn of(
        root: &Path,
        request: &QuickRequest,
        whose: Whose,
        result: &mut QuickResult,
        author: Option<&GuideAuthor>,
        now_ms: i64,
    ) -> Result<Option<Self>> {
        let failed = matches!(request, QuickRequest::ScQuality { .. })
            && result.facts["checks"]
                .as_array()
                .is_some_and(|checks| checks.iter().any(|check| check["outcome"] == "fail"));
        let one_condition =
            matches!(request, QuickRequest::ScCompare { .. }) && result.table.is_none();
        if whose.python || failed || one_condition {
            return Ok(None);
        }
        let step = run::recorded(root, request)?;
        if let QuickRequest::Enrich { settings, .. } = &step
            && settings.choices.sets == sandhill_proto::QuickGeneSets::Gmt
            && let Some(gmt) = &settings.choices.gmt
        {
            result.facts["gmt"] = Value::String(gmt.clone());
        }
        let symbol_package = match step {
            QuickRequest::LoadGeoCounts { .. } | QuickRequest::Symbols { .. } => {
                result.facts["package"].as_str().map(str::to_owned)
            }
            _ => None,
        };
        // A live Compare Groups is not a step: the one the person ran is,
        // and a typed table's first result (Q1125). A figure page is drawn
        // from its panels' steps; its own script is Script and Methods….
        let live = matches!(
            request,
            QuickRequest::CompareGroups {
                live: true,
                record: false,
                ..
            } | QuickRequest::FigurePage { .. }
        );
        let note = author
            .map(|author| note(author, whose, now_ms))
            .transpose()?;
        let lines = if live {
            None
        } else {
            run::step_lines(&step, note.as_deref())?
        };
        Ok(Some(Self {
            step,
            lines,
            symbol_package,
        }))
    }

    pub(super) fn write(&self, root: &Path) -> Result<()> {
        if let Some(lines) = &self.lines {
            run::record_lines(root, lines)?;
        }
        if let Some(package) = &self.symbol_package {
            guided::record_geo_symbol_package(root, &self.step, package)?;
        }
        folder::mirror(root)
    }
}

/// The line above a step in `steps.R` that an agent asked for.
fn note(author: &GuideAuthor, whose: Whose, now_ms: i64) -> Result<String> {
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let model = author.model.as_deref();
    let model = model.map_or_else(String::new, |model| format!(" ({})", words(model)));
    Ok(format!(
        "{} · {} by {}{model}, approved in Sandhill",
        chrono::DateTime::from_timestamp_millis(now_ms)
            .context("The system clock could not be read.")?
            .format("%Y-%m-%d %H:%M UTC"),
        if whose.proposed {
            "choices proposed"
        } else {
            "run asked for"
        },
        words(&author.agent)
    ))
}
