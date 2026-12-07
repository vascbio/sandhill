//! A Guide figure's options (`docs/design/figure-options-plan.md`): its
//! preview and its copy at a paper's size, drawn quietly in the project's
//! R session and never recorded, and Keep.

use std::time::Duration;

use anyhow::ensure;
use sandhill_proto::{
    EVENT_RUN_FINISHED, FigureExport, GuidedFigure, GuidedLanguage, GuidedStepId, QuickRequest,
};
use tokio::sync::broadcast::error::RecvError;

use super::*;
use crate::quick::{figure_options, guided, run};

/// A figure takes seconds; a large heatmap or many labels longer.
const DRAW_TIMEOUT: Duration = Duration::from_secs(600);

impl Daemon {
    pub(super) async fn guided_figure_draw(
        &self,
        session: String,
        project: String,
        step: GuidedStepId,
        request: QuickRequest,
        export: Option<FigureExport>,
    ) -> Result<Value> {
        let root = PathBuf::from(projects::normalize(&project)?);
        self.trusted(vec![root.clone()], "explore tables").await?;
        let info = self.session_info(&session)?;
        ensure!(
            crate::cells::normalize_language(&info.language)
                .eq_ignore_ascii_case(GuidedLanguage::R.label()),
            "Figure options need the analysis's R session."
        );
        let (resolved, target) = {
            let (root, request, export) = (root.clone(), request.clone(), export.clone());
            blocking(move || {
                ensure!(
                    guided::read(&root)?.language == GuidedLanguage::R,
                    "Figure options are for the Guides in R."
                );
                let resolved = run::resolve(&root, &request)?;
                let target = figure_options::target(&root, step, &request, export.as_ref())?;
                Ok((resolved, target))
            })
            .await?
        };
        self.quietly_for(
            &session,
            "set up exploring tables",
            Duration::from_secs(60),
            |_| Some(run::define_code()),
        )
        .await?;
        let token = uuid::Uuid::new_v4().simple().to_string();
        let code = run::visible_code(&resolved, &token, &root, Some(&target))?;
        let handle = self.live(&session)?;
        let mut events = handle.subscribe();
        // Quiet: out of the Console's history, as a tool's look around is.
        let started = handle
            .execute(code, None, true, Some("Sandhill".into()), None)
            .await?;
        let finished = async {
            loop {
                match events.recv().await {
                    Ok(event) if event.run.as_deref() == Some(started.run.as_str()) => {
                        if event.msg_type == EVENT_RUN_FINISHED {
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
        // The figure is checked here: the preview's place isn't a saved
        // figure's.
        let mut reply = run::reply(&stdout, &token)?;
        let drawn = reply.as_object_mut().and_then(|o| o.remove("figures"));
        let mut result = run::result(&request, reply)?;
        if let Some(drawn) = drawn {
            let expected = figure_options::drawn_file(&target);
            let QuickRequest::Plot { plot, table, .. } = &request else {
                bail!("Only a Guide figure has options.");
            };
            for figure in serde_json::from_value::<Vec<GuidedFigure>>(drawn)? {
                ensure!(
                    figure.file == expected,
                    "The template returned an unexpected figure file."
                );
                result.figures.push(GuidedFigure {
                    plot: Some(*plot),
                    table: Some(table.clone()),
                    ..figure
                });
            }
        }
        if let Some(export) = export.filter(|_| result.problem.is_none()) {
            if result.figures.is_empty() {
                // Skipped: the result says why.
                return Ok(serde_json::to_value(result)?);
            }
            blocking(move || figure_options::copy_export(&root, step, &request, &export)).await?;
        }
        Ok(serde_json::to_value(result)?)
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
