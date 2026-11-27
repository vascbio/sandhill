//! Python report sections and the disposable Quarto kernel specification.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use sandhill_proto::{
    GuidedPythonPinState, GuidedStep, GuidedStepId, QuickRequest, ScEnrichMethod,
};
use serde_json::Value;

use super::{guided, guided_python, python_run::literal};
use crate::kernelspecs::{self, Search};

pub(super) const HEADER: &str = "jupyter: python3\n";
pub(super) const SETUP: &str = "```{python}\n#| label: setup\nfrom runpy import run_path\n_guide = run_path('.sandhill/quick.py')\n```\n\n";

pub(super) fn step(out: &mut String, step: &GuidedStep) {
    for request in &step.requests {
        if !matches!(
            request,
            QuickRequest::ScRead { .. }
                | QuickRequest::ScQualityPython { .. }
                | QuickRequest::ScNormalisePython { .. }
                | QuickRequest::ScClusterPython { .. }
                | QuickRequest::ScMarkersPython { .. }
                | QuickRequest::ScNamesPython { .. }
                | QuickRequest::ScComparePython { .. }
                | QuickRequest::ScPathwaysPython { .. }
        ) {
            continue;
        }
        let request_json = serde_json::to_string(request).expect("a saved request serializes");
        let line = format!(
            "_pictures = _guide['replay_report']({})",
            literal(&request_json)
        );
        match step.id {
            GuidedStepId::Compare => {
                chunk(out, &line);
                compare(out, step);
            }
            GuidedStepId::Pathways => {
                chunk(out, &line);
                pathways(out, step, request);
            }
            _ => {
                chunk(out, &format!("{line}\n_guide['report_figures'](_pictures)"));
                match request {
                    QuickRequest::ScMarkersPython { .. } => {
                        table(out, sandhill_proto::SC_PYTHON_MARKERS, 6)
                    }
                    QuickRequest::ScNamesPython { .. } => {
                        table(out, sandhill_proto::SC_CLUSTER_NAMES, 12)
                    }
                    _ => (),
                }
            }
        }
    }
}

fn chunk(out: &mut String, code: &str) {
    write!(out, "```{{python}}\n{code}\n```\n\n").expect("writing to a string");
}

fn table(out: &mut String, file: &str, rows: u32) {
    chunk(
        out,
        &format!(
            "#| echo: false\n_guide['report_table']({}, {rows})",
            literal(file)
        ),
    );
}

fn pictures(out: &mut String, labels: &[&str]) {
    let labels = serde_json::to_string(labels).expect("labels always serialize");
    chunk(
        out,
        &format!("#| echo: false\n_guide['report_figures'](_pictures, {labels})"),
    );
}

fn rows(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

pub(super) fn methods(done: &[&GuidedStep]) -> Vec<String> {
    let mut runtimes = Vec::new();
    let mut paragraphs = Vec::new();
    let mut wrapper = false;
    for step in done {
        let python = &step.facts["python"];
        let runtime = python["methods"].as_str().or_else(|| {
            step.facts["methods"]
                .as_str()
                .or(step.methods.as_deref())
                .and_then(|text| legacy_runtime(text, python))
        });
        if let Some(runtime) = runtime
            && !runtimes.contains(&runtime)
        {
            runtimes.push(runtime);
        }
        let mut lines = Vec::new();
        for text in [step.methods.as_deref(), step.facts["methods"].as_str()]
            .into_iter()
            .flatten()
        {
            let text = step_method(text.trim(), runtime, step.id);
            if !text.is_empty() && !lines.contains(&text) {
                lines.push(text);
            }
        }
        if !lines.is_empty() {
            paragraphs.push(lines.join(" "));
        }
        wrapper |= python["omicverse_privacy"] == "protection_not_confirmed";
    }
    runtimes
        .into_iter()
        .chain(
            wrapper.then_some("Protection not confirmed for this kernel during the recorded run."),
        )
        .map(str::to_owned)
        .chain(paragraphs)
        .collect()
}

const LEGACY_READ: &str = "Read filtered 10x matrices with Scanpy in ";

/// Older records kept the setup and the step's description in one string.
fn legacy_runtime<'a>(text: &'a str, python: &Value) -> Option<&'a str> {
    let text = text.strip_prefix(LEGACY_READ).unwrap_or(text);
    let version = python["python_version"].as_str()?;
    let omicverse = python["omicverse_version"].as_str()?;
    let tail = text.strip_prefix(&format!(
        "Python {version}, CPU mode, with OmicVerse {omicverse}."
    ))?;
    let environment = if python["pinned"] == true {
        Some("Sandhill's pinned sandhill-omicverse")
    } else {
        python["environment"].as_str()
    };
    let tail = environment
        .and_then(|name| tail.strip_prefix(&format!(" Environment: {name}.")))
        .unwrap_or(tail);
    let privacy = tail.trim_start();
    let tail = if privacy.starts_with("Sandhill blocked OmicVerse’s location lookup")
        || privacy.starts_with("Sandhill blocked the known OmicVerse usage report")
        || privacy.starts_with("Sandhill could not confirm OmicVerse usage reporting")
    {
        privacy.find('.').map_or(tail, |end| &privacy[end + 1..])
    } else {
        tail
    };
    Some(&text[..text.len() - tail.len()])
}

fn step_method<'a>(text: &'a str, runtime: Option<&str>, id: GuidedStepId) -> &'a str {
    let Some(runtime) = runtime else { return text };
    if let Some(method) = text.strip_prefix(runtime) {
        return method.trim();
    }
    match text
        .strip_prefix(LEGACY_READ)
        .and_then(|m| m.strip_prefix(runtime))
    {
        Some(method) if method.trim().is_empty() && id == GuidedStepId::Samples => {
            "Scanpy read the filtered 10x matrices and counted cells and genes in each sample."
        }
        Some(method) => method.trim(),
        None => text,
    }
}

fn compare(out: &mut String, step: &GuidedStep) {
    pictures(
        out,
        &[
            "Genes higher and lower by cell type",
            "Each sample’s share of each cell type",
        ],
    );
    if matches!(
        step.facts["status"].as_str(),
        Some("compared" | "shares_only" | "no_eligible_cell_types")
    ) {
        table(out, "results/pseudobulk/summary.csv", 30);
        if let Some(note) = step.facts["shares_note"].as_str() {
            writeln!(out, "{note}\n").expect("writing to a string");
        }
    }
    if let Some(file) = step.facts["sccoda"]["file"].as_str() {
        out.push_str("### Changes in cell type shares\n\n");
        table(out, file, 30);
    }
    for cell_type in rows(&step.facts["cell_types"]) {
        let Some(name) = cell_type["cell_type"].as_str() else {
            continue;
        };
        let comparisons: Vec<&Value> = rows(&cell_type["comparisons"]).collect();
        if comparisons.is_empty() {
            continue;
        }
        writeln!(out, "### {}\n", guided::heading(name)).expect("writing to a string");
        for comparison in comparisons {
            if let (Some(higher), Some(lower), Some(file)) = (
                comparison["higher"].as_str(),
                comparison["lower"].as_str(),
                comparison["file"].as_str(),
            ) {
                writeln!(
                    out,
                    "#### {} vs {}\n",
                    guided::heading(higher),
                    guided::heading(lower)
                )
                .expect("writing to a string");
                pictures(out, &[&format!("Volcano: {name}: {higher} vs {lower}")]);
                table(out, file, 6);
            }
        }
    }
}

fn pathways(out: &mut String, step: &GuidedStep, request: &QuickRequest) {
    let gsea = matches!(request, QuickRequest::ScPathwaysPython { settings, .. } if settings.method == ScEnrichMethod::Gsea);
    let label = if gsea {
        "Gene set enrichment"
    } else {
        "Pathway enrichment"
    };
    for row in rows(&step.facts["pathways"]) {
        let (Some(cell_type), Some(higher), Some(lower)) = (
            row["cell_type"].as_str(),
            row["higher"].as_str(),
            row["lower"].as_str(),
        ) else {
            continue;
        };
        let tables: Vec<&Value> = rows(&row["tables"]).collect();
        if tables.is_empty() {
            continue;
        }
        writeln!(
            out,
            "### {}: {} vs {}\n",
            guided::heading(cell_type),
            guided::heading(higher),
            guided::heading(lower)
        )
        .expect("writing to a string");
        pictures(
            out,
            &[&format!("{label}: {cell_type}: {higher} vs {lower}")],
        );
        for result in tables {
            if let Some(file) = result["file"].as_str() {
                table(out, file, 6);
            }
        }
    }
}

pub(crate) struct RenderPython {
    // Keep the temporary kernelspec until Quarto and its kernel exit.
    pub temp: tempfile::TempDir,
    pub env: Vec<(String, String)>,
}

fn direct_kernel(search: &Search, name: &str) -> Option<PathBuf> {
    let found = kernelspecs::find(search, name)?;
    if crate::cells::normalize_language(&found.kernelspec.language) != "python" {
        return None;
    }
    crate::python_privacy::direct(&found.kernelspec.argv)?;
    kernelspecs::program(&found.kernelspec, search)
}

pub(crate) fn render_python(
    project: &Path,
    search: &Search,
    kernel: Option<String>,
    record: &Path,
) -> Result<RenderPython> {
    let selected = kernel.and_then(|name| Some((direct_kernel(search, &name)?, name)));
    let (python, kernel) = if let Some(selected) = selected {
        selected
    } else {
        let pin = guided_python::readiness(search, record, None).pinned;
        if pin.state == GuidedPythonPinState::NeedsAttention {
            bail!(
                "Use Check and Repair on R and Python for sandhill-omicverse before making the HTML."
            );
        }
        pin.kernel
            .and_then(|name| Some((direct_kernel(search, &name)?, name)))
            .context("Choose a direct Python kernel for the report, or make sandhill-omicverse on R and Python.")?
    };
    let context = guided_python::run_context(search, record, &kernel);
    if context.needs_openmp_repair {
        bail!(
            "Use Check and Repair on R and Python for sandhill-omicverse before making the HTML."
        );
    }
    let temp = tempfile::Builder::new()
        .prefix("sandhill-report-")
        .tempdir()?;
    let mut env = guided::render_env(project, None);
    let mut start = std::process::Command::new(&python);
    if let Some((_, path)) = env.iter().find(|(key, _)| key == "PYTHONPATH") {
        start.env("PYTHONPATH", path);
    }
    crate::python_privacy::environment(&mut start, temp.path())?;
    let startup: BTreeMap<String, String> = start
        .get_envs()
        .map(|(key, value)| {
            Ok((
                key.to_string_lossy().into_owned(),
                value
                    .and_then(std::ffi::OsStr::to_str)
                    .context("The Python startup path can’t be read.")?
                    .to_owned(),
            ))
        })
        .collect::<Result<_>>()?;
    let location = temp.path().join("kernels/python3");
    std::fs::create_dir_all(&location)?;
    // The driver removes the startup path after loading the block.
    // Give the new Jupyter process its own early startup hook too.
    let spec = serde_json::json!({
        "argv": [python, "-B", "-m", "ipykernel_launcher", "-f", "{connection_file}"],
        "display_name": "Sandhill report Python",
        "language": "python",
        "env": startup,
    });
    std::fs::write(location.join("kernel.json"), serde_json::to_vec(&spec)?)?;
    env.extend(startup);
    env.extend([
        (
            "QUARTO_PYTHON".into(),
            python
                .to_str()
                .context("The Python path can’t be read.")?
                .into(),
        ),
        (
            "JUPYTER_PATH".into(),
            temp.path()
                .to_str()
                .context("The report kernel path can’t be read.")?
                .into(),
        ),
        (
            "SANDHILL_REPORT_PYTHON".into(),
            serde_json::to_string(&context)?,
        ),
    ]);
    Ok(RenderPython { temp, env })
}
