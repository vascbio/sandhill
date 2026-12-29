//! A Guide figure's options (`docs/design/figure-options-plan.md`): its
//! preview and its copy at a paper's size, drawn quietly in the project's
//! R session and never recorded, and Keep.

use std::time::Duration;

use anyhow::ensure;
use sandhill_proto::{
    CELLMAP_BUSY, EVENT_RUN_FINISHED, FigureExport, GuidedFigure, GuidedLanguage, GuidedStepId,
    QuickRequest, QuickResult,
};
use tokio::sync::broadcast::error::RecvError;

use super::*;
use crate::quick::figure_options::Export;
use crate::quick::{figure_options, guided, run};

/// A figure takes seconds; a large heatmap, many labels or Motifs' analysis
/// run again longer.
const DRAW_TIMEOUT: Duration = Duration::from_secs(1800);

/// A string as R writes one.
fn r_string(text: &str) -> String {
    serde_json::to_string(text).expect("a string always serializes")
}

impl Daemon {
    /// The project's R session, checked to be the analysis's.
    async fn figure_session(&self, session: &str, project: &str) -> Result<PathBuf> {
        let root = PathBuf::from(projects::normalize(project)?);
        self.trusted(vec![root.clone()], "explore tables").await?;
        let info = self.session_info(session)?;
        ensure!(
            crate::cells::normalize_language(&info.language)
                .eq_ignore_ascii_case(GuidedLanguage::R.label()),
            "Figure options need the analysis's R session."
        );
        Ok(root)
    }

    /// Runs `code` quietly in `session`, out of the Console's history, and
    /// returns what it printed.
    async fn run_quietly(&self, session: &str, code: String) -> Result<String> {
        let handle = self.live(session)?;
        let mut events = handle.subscribe();
        let started = handle
            .execute(code, None, true, Some("Sandhill".into()), None)
            .await?;
        let finished = async {
            loop {
                match events.recv().await {
                    Ok(event) if event.run.as_deref() == Some(started.run.as_str()) => {
                        if event.msg_type == EVENT_RUN_FINISHED {
                            ensure!(event.content["status"] != "aborted", CELLMAP_BUSY);
                            return Ok(());
                        }
                    }
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => bail!("the R session ended"),
                }
            }
        };
        match tokio::time::timeout(DRAW_TIMEOUT, finished).await {
            Ok(result) => result?,
            Err(_) => bail!("This took too long; the R session may still be busy"),
        }
        let mut stdout = String::new();
        for (msg_type, content) in self.journal.run_events(&started.run, i64::MAX)? {
            match msg_type.as_str() {
                "stream" if content["name"] == "stdout" => {
                    stdout.push_str(content["text"].as_str().unwrap_or(""))
                }
                "error" => {
                    let message = content["evalue"].as_str().unwrap_or("R stopped").trim();
                    bail!("{}", message.strip_prefix("Error: ").unwrap_or(message));
                }
                _ => {}
            }
        }
        Ok(stdout)
    }

    /// A template request run quietly with `target`: its result, the
    /// figure checked to be the one the daemon chose.
    async fn draw_quietly(
        &self,
        session: &str,
        root: &Path,
        request: &QuickRequest,
        resolved: &QuickRequest,
        target: &run::FigureTarget,
        expected: Option<String>,
    ) -> Result<QuickResult> {
        self.quietly_for(
            session,
            "set up exploring tables",
            Duration::from_secs(60),
            |_| Some(run::define_code()),
        )
        .await?;
        let token = uuid::Uuid::new_v4().simple().to_string();
        let code = run::visible_code(resolved, &token, root, Some(target), None, None)?;
        let stdout = self.run_quietly(session, code).await?;
        // The figure is checked here: the preview's place isn't a saved
        // figure's.
        let mut reply = run::reply(&stdout, &token)?;
        let drawn = reply.as_object_mut().and_then(|o| o.remove("figures"));
        let mut result = run::result(request, reply)?;
        if let Some(drawn) = drawn {
            for figure in serde_json::from_value::<Vec<GuidedFigure>>(drawn)? {
                if let Some(expected) = &expected {
                    ensure!(
                        &figure.file == expected,
                        "The template returned an unexpected figure file."
                    );
                }
                let (plot, table) = match request {
                    QuickRequest::Plot { plot, table, .. } => (Some(*plot), Some(table.clone())),
                    _ => (None, None),
                };
                result.figures.push(GuidedFigure {
                    plot,
                    table,
                    ..figure
                });
            }
        }
        Ok(result)
    }

    /// A figure's preview with `request`'s options, into
    /// `.sandhill/figure-preview/`.
    pub(super) async fn guided_figure_draw(
        &self,
        session: String,
        project: String,
        step: GuidedStepId,
        request: QuickRequest,
    ) -> Result<Value> {
        let root = self.figure_session(&session, &project).await?;
        let (resolved, target) = {
            let (root, request) = (root.clone(), request.clone());
            blocking(move || {
                ensure!(
                    guided::read(&root)?.language == GuidedLanguage::R,
                    "Figure options are for the Guides in R."
                );
                let resolved = run::resolve(&root, &request)?;
                let target = figure_options::target(&root, step, &request, None)?;
                Ok((resolved, target))
            })
            .await?
        };
        let expected = figure_options::drawn_file(&target);
        let result = self
            .draw_quietly(
                &session,
                &root,
                &request,
                &resolved,
                &target,
                Some(expected),
            )
            .await?;
        Ok(serde_json::to_value(result)?)
    }

    /// The plot window's Save on a Guide figure: drawn again in R at the
    /// export's size and format, from what its step saved, and written to
    /// the export's file.
    pub(super) async fn guided_figure_export(
        &self,
        session: String,
        project: String,
        step: GuidedStepId,
        figure: String,
        export: FigureExport,
    ) -> Result<Value> {
        let root = self.figure_session(&session, &project).await?;
        let plan = {
            let (root, export) = (root.clone(), export.clone());
            blocking(move || figure_options::export(&root, step, &figure, &export)).await?
        };
        let drawn = match plan {
            Export::Template {
                request,
                target,
                drawn,
            } => {
                let result = self
                    .draw_quietly(&session, &root, &request, &request, &target, None)
                    .await?;
                if !drawn.is_file() {
                    // Skipped: the result says why.
                    return Ok(serde_json::to_value(QuickResult {
                        figures: Vec::new(),
                        ..result
                    })?);
                }
                drawn
            }
            Export::File {
                source,
                name,
                args,
                drawn,
            } => {
                let script = drawn
                    .parent()
                    .context("no folder for the drawing")?
                    .join(name);
                {
                    let script = script.clone();
                    blocking(move || Ok(std::fs::write(script, source)?)).await?;
                }
                // A TIFF is drawn as a PNG (`crate::figure_tiff`).
                let device = format!(
                    "{} {} {} {}",
                    crate::figure_tiff::drawn_format(&export.format),
                    export.width,
                    export.height,
                    export.dpi
                );
                let args: Vec<String> = std::iter::once(script.to_string_lossy().into_owned())
                    .chain(args)
                    .map(|arg| r_string(&arg))
                    .collect();
                // The project's own R draws it, as its step did.
                let code = format!(
                    "local({{\n  Sys.setenv(SANDHILL_FIGURE_DEVICE = {})\n  on.exit(Sys.unsetenv(\"SANDHILL_FIGURE_DEVICE\"))\n  invisible(system2(file.path(R.home(\"bin\"), \"Rscript\"), c(\"--vanilla\", shQuote(c({}))), stdout = FALSE, stderr = FALSE))\n}})",
                    r_string(&device),
                    args.join(", ")
                );
                self.run_quietly(&session, code).await?;
                drawn
            }
        };
        let figure = {
            let export = export.clone();
            blocking(move || {
                figure_options::copy_drawn(&drawn, &export)?;
                Ok(export.file)
            })
            .await?
        };
        Ok(serde_json::to_value(QuickResult {
            figures: vec![GuidedFigure {
                file: figure,
                label: String::new(),
                plot: None,
                table: None,
            }],
            ..QuickResult::default()
        })?)
    }

    /// The plot window's Save on Explore's Compare Groups figure: its
    /// request drawn again quietly at the export's size and format into a
    /// folder of its own (`.sandhill/export/compare`), so the session's
    /// results and tables are left as they were, then written to the
    /// export's file (a TIFF from the PNG R draws).
    pub(super) async fn quick_figure_export(
        &self,
        session: String,
        project: String,
        request: QuickRequest,
        export: FigureExport,
    ) -> Result<Value> {
        let root = self.figure_session(&session, &project).await?;
        ensure!(
            matches!(export.format.as_str(), "png" | "svg" | "pdf" | "tiff"),
            "Save a figure as PNG, SVG, PDF or TIFF."
        );
        // A figure page (phase 5) keeps its own size: the page's width,
        // its height from its panels.
        let request = match request {
            QuickRequest::CompareGroups { spec, .. } => {
                let mut spec = *spec;
                spec.figure = None;
                spec.output = Some(".sandhill/export/compare/stats".into());
                QuickRequest::CompareGroups {
                    spec: Box::new(spec),
                    live: true,
                    record: false,
                }
            }
            QuickRequest::FigurePage { mut spec } => {
                spec.figure = None;
                QuickRequest::FigurePage { spec }
            }
            _ => bail!("Only Compare Groups' figures and figure pages are drawn again here."),
        };
        let drawn_format = if export.format == "tiff" {
            "png"
        } else {
            export.format.as_str()
        };
        let drawn = root.join(format!(".sandhill/export/compare/figure.{drawn_format}"));
        let mut resolved = run::resolve(&root, &request)?;
        let figure = sandhill_proto::CompareFigure {
            file: drawn.to_string_lossy().into_owned(),
            format: drawn_format.into(),
            width: export.width,
            height: export.height,
            grows: export.grows,
            dpi: export.dpi,
            label: String::new(),
            relative: String::new(),
        };
        match &mut resolved {
            QuickRequest::CompareGroups { spec, .. } => spec.figure = Some(figure),
            QuickRequest::FigurePage { spec } => spec.figure = Some(figure),
            _ => {}
        }
        {
            let (drawn, folder) = (drawn.clone(), root.join(".sandhill/export/compare"));
            blocking(move || {
                std::fs::create_dir_all(&folder)?;
                let _ = std::fs::remove_file(&drawn);
                Ok(())
            })
            .await?;
        }
        self.quietly_for(
            &session,
            "set up exploring tables",
            Duration::from_secs(60),
            |_| Some(run::define_code()),
        )
        .await?;
        let token = uuid::Uuid::new_v4().simple().to_string();
        let code = run::visible_code(&resolved, &token, &root, None, None, None)?;
        let stdout = self.run_quietly(&session, code).await?;
        let reply = run::reply(&stdout, &token)?;
        if let Some(problem) = reply["problem"]["message"].as_str() {
            bail!("{problem}");
        }
        if reply["facts"]["can_test"] == false || reply["facts"]["can_draw"] == false {
            bail!(
                "{}",
                reply["facts"]["why"]
                    .as_str()
                    .unwrap_or("There is nothing to draw.")
            );
        }
        let file = export.file.clone();
        blocking(move || figure_options::copy_drawn(&drawn, &export)).await?;
        Ok(serde_json::to_value(QuickResult {
            // That it has two rows of measures, and how high it is.
            sentence: reply["facts"]["drawn"]["rows"].as_str().map(Into::into),
            figures: vec![GuidedFigure {
                file,
                label: String::new(),
                plot: None,
                table: None,
            }],
            ..QuickResult::default()
        })?)
    }

    pub(super) async fn guided_figure_keep(
        &self,
        project: String,
        step: GuidedStepId,
        request: QuickRequest,
    ) -> Result<Value> {
        let root = PathBuf::from(projects::normalize(&project)?);
        self.trusted(vec![root.clone()], "explore tables").await?;
        let kept = blocking(move || figure_options::keep(&root, step, &request)).await?;
        Ok(Value::String(kept))
    }
}
