//! What comes back from a request to R or Python: its answer read as a
//! result, and what a finished one adds to the project beside its step.
//! The same for a request a window waits for and for a step that the daemon
//! carries (`step_run`).

use std::path::Path;

use anyhow::{Context, Result, bail};
use sandhill_proto::{
    GuideAuthor, GuidedAnalysis, GuidedLanguage, GuidedStepId, QuickProblem, QuickRequest,
    QuickResult,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::readings::Readings;
use super::{folder, guided, run};

/// Whose request it is, which decides how its answer is read and kept.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Whose {
    /// An analysis's, not an explored table's.
    pub(crate) guide: bool,
    pub(crate) python: bool,
    /// A sample sheet, which Python's Guide reads as R's does.
    pub(crate) python_sheet: bool,
    /// An agent proposes choices in this Guide; in others it asks for the
    /// run alone.
    pub(crate) proposed: bool,
}

impl Whose {
    /// A step of `analysis`, or its samples' reading.
    pub(crate) fn step_of(analysis: &GuidedAnalysis) -> Self {
        Whose {
            guide: true,
            python: analysis.language == GuidedLanguage::Python,
            python_sheet: false,
            proposed: proposes(Some(analysis)),
        }
    }

    pub(crate) fn language(self) -> &'static str {
        let python = GuidedLanguage::Python.label();
        if self.python {
            python
        } else {
            GuidedLanguage::R.label()
        }
    }
}

/// RT-qPCR, Western blot and single-cell ask for the run alone.
pub(crate) fn proposes(analysis: Option<&GuidedAnalysis>) -> bool {
    analysis.is_none_or(|analysis| analysis.agent_steps().contains(&GuidedStepId::Changed))
}

/// What R or Python said at the end of a request.
pub(crate) enum Said {
    Reply(Value),
    Error(String),
}

pub(crate) fn in_words(message: String) -> QuickProblem {
    QuickProblem {
        message,
        missing_packages: Vec::new(),
        python_compatibility: None,
        doublet_fallback: None,
    }
}

pub(crate) fn problem(message: String) -> QuickResult {
    QuickResult {
        problem: Some(in_words(message)),
        ..QuickResult::default()
    }
}

/// The result in what R or Python said. A Guide's step shows a problem in
/// its page, and Python's errors too.
pub(crate) fn read(request: &QuickRequest, whose: Whose, said: Said) -> Result<QuickResult> {
    match said {
        Said::Reply(reply) => run::result(request, reply),
        Said::Error(message) if whose.python && !whose.python_sheet => Ok(problem(message)),
        Said::Error(message) => {
            bail!("{}", message.strip_prefix("Error: ").unwrap_or(&message))
        }
    }
}

/// What a finished request adds to the project beside its step: its lines
/// in `steps.R`, and the package that named a GEO table's genes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Adds {
    /// As asked, with names relative to the folder, so `steps.R` still
    /// runs after the folder moves; a GMT file from elsewhere by its copy
    /// in `data/`.
    step: QuickRequest,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lines: Option<String>,
    /// How long `steps.R` was before them.
    after: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    symbol_package: Option<String>,
    /// The tables that `steps.R` has read once they are there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    readings: Option<Readings>,
}

impl Adds {
    /// `None` when there is nothing to run again: Python's steps (the Guide
    /// saves their request and facts with the step), a Quality check that
    /// failed, and a comparison of one condition.
    pub(crate) fn of(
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
        let mut readings = Readings::of(root);
        let lines = if live {
            None
        } else {
            let own = run::step_lines(&step, note.as_deref())?;
            readings.lines(root, &step, result, own, note.as_deref())?
        };
        Ok(Some(Self {
            step,
            lines,
            after: run::steps_length(root),
            symbol_package,
            readings: (!live).then_some(readings),
        }))
    }

    /// For a figure of tables that `steps.R` makes itself, whose lines end
    /// `since` bytes in: its own line, unless the run that made them put it
    /// there before it ended. The script is then as that run would have
    /// left it.
    pub(crate) fn of_tables(mut self, root: &Path, since: u64) -> Result<Self> {
        let script = std::fs::read(root.join("steps.R")).unwrap_or_default();
        // Shorter by now: somebody has changed it.
        if let Some(after) = script.get(since as usize..) {
            let own = run::step_lines(&self.step, None)?;
            let after = String::from_utf8_lossy(after);
            self.lines = own.filter(|own| !after.contains(&**own));
        }
        Ok(self)
    }

    /// Written once, however often it is asked for.
    pub(crate) fn write(&self, root: &Path) -> Result<()> {
        if let Some(lines) = &self.lines {
            run::record_lines(root, lines, self.after)?;
        }
        if let Some(readings) = &self.readings {
            readings.save(root);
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
