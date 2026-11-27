//! The single-cell Guide in Python, with OmicVerse
//! (`docs/design/single-cell-python-plan.md`, drawn in
//! `docs/design/ui/single-cell-python/screens-page.html`): which Python
//! runs it, what its pages say (the Quality check's rules line, the
//! per-sample table, the rail's summaries, the states) and its Change…
//! forms. The background program (`crates/daemon/assets/quick/python_*.py`)
//! does the work; `run` asks for it and `view` draws the pages. R's
//! single-cell steps stay as they are in `single_cell`.

pub mod compare;
pub mod download;
pub mod names;
pub mod pathways;
pub mod run;
pub mod view;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedCheck, GuidedKind, GuidedLanguage, GuidedOmicverseCompatibility,
    GuidedOutcome, GuidedPythonKernel, GuidedPythonReadiness, GuidedStatus, GuidedStep,
    GuidedStepId, KernelspecInfo, QuickRequest, ScPythonClustering, ScPythonCutoffs,
    ScPythonNormalisation, ScPythonQualityMode,
};
use serde::Deserialize;

use crate::daemon::Daemon;
use crate::quick::guided::{count, finished, step};

/// What a step Python can't run yet says instead of Run.
pub const NOT_YET: &str = "This step isn't ready in Python yet: it comes with a later Sandhill.";
/// The busy line while the Guide finds and starts its Python.
pub const STARTING: &str = "Starting Python…";
/// The footer while the Python session isn't there yet.
pub const WAITING: &str = "Waiting for Python.";
/// No Python on this Mac can run the steps: Start an Analysis's line.
pub const NO_PYTHON: &str = "This Mac needs a few things before an analysis can run.";
/// Pythons, none with OmicVerse: the runner's own words for it.
pub const NO_OMICVERSE: &str = "Missing Python packages: omicverse.";
/// After the doublet finder fell back to Scrublet in sandhill-omicverse.
pub const REPAIR: &str = "Check and Repair sandhill-omicverse on R and Python, then run again.";

/// The runner's fixed rules (`python_quality.py`): the deviations either
/// way, the genes every cell keeps after the first checks, and the cells
/// a gene is seen in.
const DEVIATIONS: u32 = 5;
const FINAL_MIN_GENES: f64 = 200.0;
const MIN_CELLS: u32 = 3;

/// The packages each step reads that `GuidedPythonReadiness` checks, in
/// its order; the Quality check also needs the doublet finder.
const READ: &[&str] = &[
    "omicverse",
    "scanpy",
    "anndata",
    "numpy",
    "pandas",
    "scipy",
    "h5py",
];
const DOUBLETS: &str = "pyscdblfinder";
/// Compare conditions' test.
const PYDESEQ2: &str = "pydeseq2";

/// The Python a Python analysis runs in, as the Guide chose it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PythonUse {
    /// The kernel the steps run in.
    pub kernel: Option<String>,
    /// What `GuidedPythonReadiness` said of it: the pin and the selected
    /// Python.
    pub ready: Option<GuidedPythonReadiness>,
    /// Why no Python can run the steps, when none can: none found, none
    /// with OmicVerse, or only an OmicVerse older than 2.4 (not started).
    pub unusable: Option<Block>,
}

impl PythonUse {
    pub fn selected(&self) -> Option<&GuidedPythonKernel> {
        self.ready.as_ref()?.selected.as_ref()
    }

    /// The Guide runs in Sandhill's pinned sandhill-omicverse.
    pub fn is_pin(&self) -> bool {
        self.kernel.is_some()
            && self.ready.as_ref().and_then(|r| r.pinned.kernel.as_ref()) == self.kernel.as_ref()
    }
}

/// A single-cell analysis that runs in Python.
pub fn is_python(analysis: &GuidedAnalysis) -> bool {
    analysis.kind == GuidedKind::SingleCell && analysis.language == GuidedLanguage::Python
}

/// The steps the background program runs in Python today.
pub fn runs_in_python(id: GuidedStepId) -> bool {
    matches!(
        id,
        GuidedStepId::Samples
            | GuidedStepId::Quality
            | GuidedStepId::Normalise
            | GuidedStepId::Clusters
            | GuidedStepId::Markers
            | GuidedStepId::Names
            | GuidedStepId::Compare
            | GuidedStepId::Pathways
    )
}

/// The steps a Python analysis's Guide can run: those its kernel runs,
/// and the Report, which the background program writes from the record.
pub fn ready_in_python(id: GuidedStepId) -> bool {
    runs_in_python(id) || id == GuidedStepId::Report
}

/// Above the methods on the Report step (drawn).
pub const METHODS_TITLE: &str = "Methods, as the report writes them";

/// Under Marker genes' title, before and after it runs (the runner's own
/// words, `python_markers.py`).
pub const MARKERS_CAUTION: &str =
    "Markers describe clusters. They aren't evidence that a condition changed a gene.";

// ---- Which Python ----------------------------------------------------------

/// The Python kernels to ask about, those whose name or environment says
/// omicverse first, each group in the order Sandhill lists them.
pub fn probe_order(kernels: &[KernelspecInfo]) -> Vec<String> {
    let omicverse = |k: &KernelspecInfo| {
        [Some(&k.name), Some(&k.display_name), k.env.as_ref()]
            .into_iter()
            .flatten()
            .any(|s| s.to_lowercase().contains("omicverse"))
    };
    let python: Vec<&KernelspecInfo> = kernels
        .iter()
        .filter(|k| k.language.eq_ignore_ascii_case("python"))
        .collect();
    let (first, rest): (Vec<_>, Vec<_>) = python.into_iter().partition(|k| omicverse(k));
    first
        .into_iter()
        .chain(rest)
        .map(|k| k.name.clone())
        .collect()
}

/// How good a person's own Python is for the steps, best first: the
/// version Sandhill tested, another 2.4 release, a wrapper whose Python
/// can't be read before it starts, an OmicVerse older than 2.4 (never
/// started); none without OmicVerse.
fn rank(answer: &GuidedPythonReadiness) -> Option<u8> {
    use GuidedOmicverseCompatibility::*;
    match answer.selected.as_ref()?.compatibility {
        Tested => Some(0),
        Untested => Some(1),
        Unchecked => Some(2),
        TooOld => Some(3),
        Missing => None,
    }
}

/// No Python asked about later can do better than this one: the version
/// Sandhill tested.
pub fn settles(answer: &GuidedPythonReadiness) -> bool {
    rank(answer) == Some(0)
}

/// Which Python runs the analysis: the pin's kernel when there is one;
/// else the best of the person's own (the tested OmicVerse, then another
/// 2.4, then a wrapper), the first asked about among equals. Else why
/// none can (`pythons` is how many Python kernels there were to ask
/// about): an OmicVerse older than 2.4, refused and not started, or none.
pub fn choose(
    pin: Option<&GuidedPythonReadiness>,
    probed: &[(String, GuidedPythonReadiness)],
    pythons: usize,
) -> Result<(String, GuidedPythonReadiness), Block> {
    if let Some(pin) = pin
        && let Some(kernel) = &pin.pinned.kernel
    {
        return Ok((kernel.clone(), pin.clone()));
    }
    let best = probed
        .iter()
        .filter_map(|probe| Some((rank(&probe.1)?, probe)))
        .min_by_key(|(rank, _)| *rank);
    match best {
        Some((3, (_, answer))) => Err(Block::TooOld(
            answer
                .selected
                .as_ref()
                .and_then(|s| s.omicverse_version.clone()),
        )),
        Some((_, chosen)) => Ok(chosen.clone()),
        None if pythons == 0 => Err(Block::Unusable(NO_PYTHON)),
        None => Err(Block::Unusable(NO_OMICVERSE)),
    }
}

/// What Sandhill's pinned sandhill-omicverse is on the device, for the
/// analysis in `project` when there is one, without running a kernel.
pub async fn ask_pin(
    daemon: &Daemon,
    project: Option<String>,
) -> Result<GuidedPythonReadiness, String> {
    daemon
        .call::<GuidedPythonReadiness>(Call::GuidedPythonReadiness {
            kernel: None,
            project,
        })
        .await
        .map_err(|err| format!("{err:#}"))
}

/// Asks about each Python in `order` ([`probe_order`]) until the version
/// Sandhill tested turns up: nothing after it can do better. Returns the
/// answers, for [`choose`], and the last question that failed.
pub async fn probe_pythons(
    daemon: &Daemon,
    order: &[String],
    project: Option<String>,
) -> (Vec<(String, GuidedPythonReadiness)>, Option<String>) {
    let mut probed = Vec::new();
    let mut failed = None;
    for kernel in order {
        let asked = daemon.call::<GuidedPythonReadiness>(Call::GuidedPythonReadiness {
            kernel: Some(kernel.clone()),
            project: project.clone(),
        });
        match asked.await {
            Ok(answer) => {
                let best = settles(&answer);
                probed.push((kernel.clone(), answer));
                if best {
                    break;
                }
            }
            Err(err) => failed = Some(format!("{err:#}")),
        }
    }
    (probed, failed)
}

/// The packages the steps built so far need that `selected` lacks, in
/// readiness's order: what every step reads, and the doublet finder the
/// Quality check uses by default.
pub fn needed_missing(selected: &GuidedPythonKernel) -> Vec<String> {
    selected
        .missing_packages
        .iter()
        .filter(|name| READ.contains(&name.as_str()) || name.as_str() == DOUBLETS)
        .cloned()
        .collect()
}

/// Whether `selected` lacks a package every step reads.
pub fn lacks_reading(selected: &GuidedPythonKernel) -> bool {
    selected
        .missing_packages
        .iter()
        .any(|name| READ.contains(&name.as_str()))
}

/// Why a step can't run in the chosen Python, said before it starts.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    /// No Python can run the steps ([`NO_PYTHON`], [`NO_OMICVERSE`]).
    Unusable(&'static str),
    /// OmicVerse older than 2.4, with its version.
    TooOld(Option<String>),
    /// Packages the step needs, in the order readiness lists them.
    Missing(Vec<String>),
}

impl Block {
    /// The words for the page and the footer.
    pub fn text(&self) -> String {
        match self {
            Block::Unusable(reason) => (*reason).into(),
            Block::TooOld(version) => too_old(version.as_deref()),
            Block::Missing(packages) => {
                format!("Missing Python packages: {}.", packages.join(", "))
            }
        }
    }
}

/// Why a step can't run in the chosen Python: no usable Python, an
/// OmicVerse older than 2.4, or packages it needs missing (the Quality
/// check needs the doublet finder only with `doublets`). Steps Python
/// can't run yet say so instead ([`NOT_YET`]).
pub fn block(python: &PythonUse, id: GuidedStepId, doublets: bool) -> Option<Block> {
    if !runs_in_python(id) {
        return None;
    }
    if let Some(reason) = &python.unusable {
        return Some(reason.clone());
    }
    let selected = python.selected()?;
    if selected.compatibility == GuidedOmicverseCompatibility::TooOld {
        return Some(Block::TooOld(selected.omicverse_version.clone()));
    }
    let needed = |name: &&String| {
        READ.contains(&name.as_str())
            || (name.as_str() == DOUBLETS && id == GuidedStepId::Quality && doublets)
            || (name.as_str() == PYDESEQ2 && id == GuidedStepId::Compare)
    };
    let missing: Vec<String> = selected
        .missing_packages
        .iter()
        .filter(needed)
        .cloned()
        .collect();
    (!missing.is_empty()).then_some(Block::Missing(missing))
}

/// The runner's words for an OmicVerse older than the Guide needs.
pub fn too_old(version: Option<&str>) -> String {
    match version {
        Some(version) => {
            format!("OmicVerse {version} is older than the guided analysis needs (2.4 or newer).")
        }
        None => "OmicVerse is older than the guided analysis needs (2.4 or newer).".into(),
    }
}

/// Under a missing package, for the person's own environment (drawn):
/// Sandhill doesn't install into it without asking.
pub fn own_environment_note(python: &PythonUse, packages: usize) -> Option<String> {
    if python.is_pin() {
        return None;
    }
    let env = python.selected()?.environment.as_deref()?;
    let them = if packages == 1 { "it" } else { "them" };
    Some(format!(
        "Your environment {env} doesn't have {them}; Sandhill won't install into it without asking."
    ))
}

/// What the footer says of a stopped run: the doublet fallback's first
/// clause ("The doublet finder fell back to Scrublet, so the step
/// stopped."), else the whole reason.
pub fn footer_reason(error: &str, fallback: bool) -> String {
    match error.split_once(':') {
        Some((clause, _)) if fallback => format!("{}.", clause.trim_end_matches('.')),
        _ => error.to_owned(),
    }
}

/// The line a running Python step last printed ("Checking cell quality…
/// finding doublets in stim1", "Choosing a resolution: 6 of 14 tried…"),
/// from a piece of its stdout. Its JSON reply (escaped, so without "…")
/// and anything else are left out.
pub fn progress_line(text: &str) -> Option<String> {
    text.lines()
        .rev()
        .map(str::trim)
        .find(|line| {
            line.contains('…')
                && !line.starts_with("SANDHILL_QUICK_")
                && line.chars().count() <= 200
        })
        .map(str::to_owned)
}

// ---- The header and the rail -------------------------------------------------

/// The header's language: "Python, OmicVerse 2.4.3", with the selected
/// Python's version, else the last run's.
pub fn header_language(python: &PythonUse, analysis: &GuidedAnalysis) -> String {
    let ran = analysis
        .steps
        .iter()
        .rev()
        .find_map(|s| s.facts["python"]["omicverse_version"].as_str());
    match python
        .selected()
        .and_then(|s| s.omicverse_version.as_deref())
        .or(ran)
    {
        Some(version) => format!("Python, OmicVerse {version}"),
        None => "Python".into(),
    }
}

/// A Python step's line in the rail: R's (`guided::step_summary`), but a
/// warning reads as drawn ("1 warning: tested with OmicVerse 2.4.3; this
/// Python has 2.4.1"), Normalise says its genes and dimensions, Marker
/// genes the clusters with markers ("9 clusters with markers") and Name
/// the clusters how many are named ("9 of 9 named").
pub fn step_summary(step: &GuidedStep, samples: Option<String>, purpose: &str) -> String {
    if step.status == GuidedStatus::Warning
        && samples.is_none()
        && let Some(summary) = warning_summary(&step.checks)
    {
        return summary;
    }
    let plural =
        |n: u64, one: &str, many: &str| format!("{} {}", count(n), if n == 1 { one } else { many });
    let facts = &step.facts;
    if finished(step.status) {
        match step.id {
            GuidedStepId::Normalise => {
                if let (Some(genes), Some(dims)) =
                    (facts["variable_genes"].as_u64(), facts["dims"].as_u64())
                {
                    return format!(
                        "{} · {}",
                        plural(genes, "variable gene", "variable genes"),
                        plural(dims, "dimension", "dimensions")
                    );
                }
            }
            GuidedStepId::Markers => {
                if let Some(top) = facts["top"].as_array() {
                    let with = top
                        .iter()
                        .filter(|row| row["genes"].as_array().is_some_and(|g| !g.is_empty()))
                        .count() as u64;
                    return format!("{} with markers", plural(with, "cluster", "clusters"));
                }
            }
            GuidedStepId::Names => {
                if let (Some(names), Some(named)) =
                    (facts["names"].as_array(), facts["named"].as_u64())
                {
                    return format!("{} of {} named", count(named), count(names.len() as u64));
                }
            }
            _ => {}
        }
    }
    crate::quick::guided::step_summary(step, samples, purpose)
}

fn warning_summary(checks: &[GuidedCheck]) -> Option<String> {
    let warnings: Vec<&GuidedCheck> = checks
        .iter()
        .filter(|c| c.outcome != GuidedOutcome::Pass)
        .collect();
    match warnings.as_slice() {
        [] => None,
        [one] => Some(format!("1 warning: {}", first_clause(&one.text))),
        many => Some(format!("{} warnings", many.len())),
    }
}

/// A check's first clause, as the rail gives it: up to its first colon or
/// sentence end outside brackets, the first word lowercased unless it is
/// a name ("OmicVerse", "UMAP").
fn first_clause(text: &str) -> String {
    let mut depth = 0i32;
    let mut end = text.len();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (ix, &(at, c)) in chars.iter().enumerate() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ':' | '\n' if depth <= 0 => {
                end = at;
                break;
            }
            '.' if depth <= 0 && chars.get(ix + 1).is_none_or(|(_, next)| *next == ' ') => {
                end = at;
                break;
            }
            _ => {}
        }
    }
    let clause = text[..end].trim();
    let first_word: String = clause
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '-')
        .collect();
    let mut chars = clause.chars();
    match chars.next() {
        Some(first)
            if first.is_uppercase()
                && first_word
                    .chars()
                    .skip(1)
                    .all(|c| !c.is_alphabetic() || c.is_lowercase()) =>
        {
            first.to_lowercase().chain(chars).collect()
        }
        _ => clause.to_owned(),
    }
}

// ---- The pages' words ------------------------------------------------------------

/// What a Python step explains first, where it isn't R's.
pub fn explanation(id: GuidedStepId) -> Option<&'static str> {
    match id {
        // Without "A sample sheet can fill in the conditions.": sample
        // sheets are read with R's table tools, not in Python.
        GuidedStepId::Samples => Some("Check the cells and genes in each Cell Ranger sample."),
        GuidedStepId::Quality => Some(
            "OmicVerse removes cells with few counts or genes, cells with a high share of mitochondrial reads, and doublets: two cells caught in one droplet.",
        ),
        GuidedStepId::Normalise => Some(
            "OmicVerse makes cells comparable (each scaled to 500,000 counts, then log), finds the genes that vary most and the main directions in which cells differ. A new step in Python: Clusters can then be tried again without redoing it.",
        ),
        GuidedStepId::Clusters => Some(
            "OmicVerse groups cells with similar gene expression (Leiden) and draws a map of the groups. It marks each cell's cell-cycle phase on the map; no cells are removed for it.",
        ),
        GuidedStepId::Names => Some(
            "Use marker genes to name each cluster, or leave its name as Unknown. Suggestions take a click: SCSA matches each cluster's markers against a marker database on this Mac; the AI helper reads the same markers.",
        ),
        GuidedStepId::Report => Some(
            "One document with every step's figures, explanations and methods, to share or keep with the results. Its code is Python and folded away: a click shows it.",
        ),
        _ => None,
    }
}

/// What to look at once a Python step has run.
pub fn look_at(step: &GuidedStep) -> Option<&'static str> {
    match step.id {
        GuidedStepId::Quality => Some(
            "where the cutoff lines fall on each violin plot, and whether one sample loses many more cells than the others.",
        ),
        GuidedStepId::Normalise => {
            Some("where the PCA line flattens: dimensions past it add little.")
        }
        GuidedStepId::Clusters if step.facts["resolution_mode"] == "automatic" => Some(
            "whether the chosen resolution sits where the stability line is still high, and whether the same clusters mix samples on the map.",
        ),
        GuidedStepId::Clusters => Some("whether the same clusters mix samples on the map."),
        GuidedStepId::Markers => Some(
            "larger dots mean more cells express the gene; warmer colours show higher average expression, scaled for each gene.",
        ),
        GuidedStepId::Names => Some(
            "whether nearby groups on the UMAP map have the same name, and which groups are still Unknown.",
        ),
        GuidedStepId::Compare => compare::look_at(step),
        GuidedStepId::Pathways => Some(
            "which gene sets stand out in each cell type, and whether they are associated with the first condition or the reference.",
        ),
        _ => None,
    }
}

type Outputs = &'static [(&'static str, &'static str)];

const STABILITY: (&str, &str) = (
    "Resolution stability",
    "See how stable each resolution's clusters are, and which was chosen.",
);
const MAPS: [(&str, &str); 2] = [
    ("UMAP by cluster", "See how the cells group by expression."),
    (
        "UMAP by cell-cycle phase",
        "See whether a cluster is cells dividing.",
    ),
];

/// What the list of what a step makes depends on: Clusters' Choose
/// Automatically, a comparison that can only show the shares, Pathways'
/// GSEA.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Makes {
    pub automatic: bool,
    pub shares_only: bool,
    pub gsea: bool,
}

const SHARES_FIGURE: (&str, &str) = (
    "Each sample's share of each cell type",
    "Compare cell type proportions by sample.",
);

/// What a Python step makes, listed before it runs: plots, then tables.
/// The stability curve comes only with Choose Automatically.
pub fn outputs(id: GuidedStepId, makes: Makes) -> (Outputs, Outputs) {
    let automatic = makes.automatic;
    match id {
        GuidedStepId::Quality => (
            &[
                (
                    "Cell quality metrics",
                    "See where the cutoffs fall for each sample.",
                ),
                (
                    "Quality check outcomes",
                    "See how many cells are kept or removed.",
                ),
            ],
            &[],
        ),
        GuidedStepId::Normalise => (
            &[
                ("Variable genes", "See which genes vary most between cells."),
                (
                    "PCA elbow plot",
                    "See how much variation each dimension explains.",
                ),
            ],
            &[],
        ),
        GuidedStepId::Clusters if automatic => (&[STABILITY, MAPS[0], MAPS[1]], &[]),
        GuidedStepId::Clusters => (&MAPS, &[]),
        GuidedStepId::Markers => (
            &[(
                "Top cluster marker genes",
                "Compare the genes that stand out in each cluster.",
            )],
            &[("Marker genes", "Read the marker statistics by cluster.")],
        ),
        GuidedStepId::Names => (
            &[(
                "UMAP by named cluster",
                "See the assigned cell types on the map.",
            )],
            &[(
                "Cluster names",
                "Read the names and cell counts for each cluster.",
            )],
        ),
        GuidedStepId::Compare if makes.shares_only => (
            &[SHARES_FIGURE],
            &[(
                "Comparison summary",
                "See which cell types can be compared.",
            )],
        ),
        GuidedStepId::Compare => (
            &[
                (
                    "Genes higher and lower by cell type",
                    "See where each condition changes more genes.",
                ),
                SHARES_FIGURE,
                (
                    "Volcano",
                    "Read the size and evidence of changes within each cell type.",
                ),
            ],
            &[(
                "Changed genes",
                "Read the test's results for each cell type.",
            )],
        ),
        GuidedStepId::Pathways if makes.gsea => (
            &[(
                "Gene set enrichment",
                "See which gene sets lie toward either end of the ranking.",
            )],
            &[(
                "Gene set enrichment",
                "Read enrichment scores and adjusted p-values by cell type.",
            )],
        ),
        GuidedStepId::Pathways => (
            &[(
                "Pathway enrichment",
                "See which terms stand out in each comparison.",
            )],
            &[
                (
                    "Higher terms",
                    "Read the terms found among genes with higher expression.",
                ),
                (
                    "Lower terms",
                    "Read the terms found among genes with lower expression.",
                ),
            ],
        ),
        GuidedStepId::Report => (
            &[],
            &[
                (
                    "Quarto report",
                    "Keep the analysis, figures and methods in one editable document.",
                ),
                (
                    "HTML report",
                    "Render a version you can open in a browser or share.",
                ),
            ],
        ),
        _ => (&[], &[]),
    }
}

/// A number as the Guide writes it: thousands separated, at most two
/// decimals and none trailing ("500", "1,234.5", "0.01").
pub fn amount(n: f64) -> String {
    if !n.is_finite() {
        return n.to_string();
    }
    let rounded = format!("{:.2}", n.abs());
    let (whole, fraction) = rounded.split_once('.').unwrap_or((&rounded, ""));
    let fraction = fraction.trim_end_matches('0');
    let mut out = String::new();
    if n < 0.0 && rounded != "0.00" {
        out.push('-');
    }
    out.push_str(&count(whole.parse().unwrap_or(0)));
    if !fraction.is_empty() {
        out.push('.');
        out.push_str(fraction);
    }
    out
}

/// A resolution as typed and shown: "1.0", "0.6", "0.75".
pub fn resolution_text(resolution: f64) -> String {
    let text = format!("{resolution:.3}");
    let trimmed = text.trim_end_matches('0');
    if trimmed.ends_with('.') {
        format!("{trimmed}0")
    } else {
        trimmed.to_owned()
    }
}

/// The Quality check's rules, as OmicVerse applies them: a cell right on
/// a cutoff is removed, so the kept cells have more than the fewest
/// counts and genes and less than the most mitochondrial share.
pub fn rules(cutoffs: &ScPythonCutoffs) -> String {
    let counts = amount(cutoffs.min_counts);
    let genes = amount(cutoffs.min_genes);
    let mito = amount(cutoffs.max_mito);
    let mads = cutoffs.mode == ScPythonQualityMode::Mads;
    let mut parts = vec![if mads {
        format!(
            "OmicVerse keeps cells less than {DEVIATIONS} median absolute deviations from their sample's median counts and genes, either way, and below {mito}% mitochondrial; where a lower bound comes out zero or less, more than {counts} counts or more than {genes} genes instead"
        )
    } else {
        format!(
            "OmicVerse keeps cells with more than {counts} counts, more than {genes} genes and below {mito}% mitochondrial"
        )
    }];
    // Cells with more genes than the fewest allowed already have 200.
    if mads || cutoffs.min_genes < FINAL_MIN_GENES - 1.0 {
        parts.push(format!(
            "cells then need at least {} genes",
            amount(FINAL_MIN_GENES)
        ));
    }
    parts.push(format!("genes in at least {MIN_CELLS} cells are kept"));
    if cutoffs.doublets {
        parts.push("doublets found with OmicVerse's scDblFinder, after the other filters".into());
    }
    format!("{}.", parts.join("; "))
}

/// The line under Change…'s two rules.
pub fn modes_line() -> String {
    format!(
        "Fixed cutoffs are OmicVerse's own. Deviations in each sample: cells {DEVIATIONS} or more deviations from their sample's median counts or genes, either way."
    )
}

// ---- The per-sample table -------------------------------------------------------

/// One sample of the Python Quality check's `facts.samples`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct PySample {
    pub sample: String,
    pub cells: u64,
    pub kept: u64,
    pub low_counts: u64,
    pub low_genes: u64,
    pub high_counts: Option<u64>,
    pub high_genes: Option<u64>,
    pub high_mito: u64,
    pub below_final_min_genes: u64,
    pub doublets: Option<u64>,
    pub min_counts: Option<f64>,
    pub min_genes: Option<f64>,
    pub max_counts: Option<f64>,
    pub max_genes: Option<f64>,
    pub max_mito: Option<f64>,
    pub high_hb: u64,
    pub high_hb_kept: u64,
    pub max_hb: Option<f64>,
    pub median_hb: Option<f64>,
    pub median_ribo: Option<f64>,
}

pub fn samples(step: &GuidedStep) -> Vec<PySample> {
    Vec::deserialize(&step.facts["samples"]).unwrap_or_default()
}

/// A sample's table as drawn: its line, the reasons cells were removed
/// with their cutoffs, then the read shares.
#[derive(Debug, PartialEq)]
pub struct QualityTable {
    pub title: String,
    pub reasons: Vec<[String; 3]>,
    pub shares: Vec<[String; 3]>,
}

pub fn quality_table(row: &PySample, method: &str) -> QualityTable {
    let cutoff = |n: Option<f64>| n.map(amount).unwrap_or_default();
    let line = |label: &str, removed: String, cutoff: String| [label.to_owned(), removed, cutoff];
    let mut reasons = vec![
        line("Few counts", count(row.low_counts), cutoff(row.min_counts)),
        line("Few genes", count(row.low_genes), cutoff(row.min_genes)),
    ];
    if let Some(n) = row.high_counts {
        reasons.push(line("Too many counts", count(n), cutoff(row.max_counts)));
    }
    if let Some(n) = row.high_genes {
        reasons.push(line("Too many genes", count(n), cutoff(row.max_genes)));
    }
    reasons.push(line(
        "High % mito.",
        count(row.high_mito),
        row.max_mito
            .map(|n| format!("{}%", amount(n)))
            .unwrap_or_default(),
    ));
    if row.below_final_min_genes > 0 {
        reasons.push(line(
            &format!(
                "Fewer than {} genes after the first checks",
                amount(FINAL_MIN_GENES)
            ),
            count(row.below_final_min_genes),
            String::new(),
        ));
    }
    reasons.push(match row.doublets {
        Some(n) => line("Doublets", count(n), method.to_owned()),
        None => line("Doublets", "Not checked".into(), String::new()),
    });
    let shares = vec![
        line(
            "Read share",
            "Median".into(),
            format!("Cells above {}%", amount(row.max_hb.unwrap_or(5.0))),
        ),
        line(
            "% hemoglobin",
            share(row.median_hb),
            above(row.high_hb, row.high_hb_kept),
        ),
        line("% ribosomal", share(row.median_ribo), "Not filtered".into()),
    ];
    QualityTable {
        title: format!(
            "{} · {} of {} cells kept",
            row.sample,
            count(row.kept),
            count(row.cells)
        ),
        reasons,
        shares,
    }
}

/// A median read share in percent: "0.01", "31.2", "<0.01".
fn share(value: Option<f64>) -> String {
    match value {
        Some(n) if n > 0.0 && n < 0.01 => "<0.01".into(),
        Some(n) => amount(n),
        None => "Not measured".into(),
    }
}

/// The cells above the hemoglobin share shown, and whether the other
/// checks kept them: OmicVerse removes none for it.
fn above(cells: u64, kept: u64) -> String {
    match (cells, kept) {
        (0, _) => "0".into(),
        (n, k) if k >= n => format!("{}, kept", count(n)),
        (n, 0) => format!("{}, removed", count(n)),
        (n, k) => format!("{}: {} kept, {} removed", count(n), count(k), count(n - k)),
    }
}

// ---- Change… ---------------------------------------------------------------------------

/// A Python analysis's choices, per window (`Guide::sc`): the Quality
/// check's cutoffs as applied and, while Change… is open, as typed;
/// Normalise's and Clusters' as typed. Text fields are signals made under
/// the window's owner.
#[derive(Clone)]
pub struct PyForm {
    pub cutoffs: ScPythonCutoffs,
    pub cutoff_fields: Option<PyCutoffFields>,
    pub variable_genes: Signal<String>,
    pub dims: Signal<String>,
    pub integrate: bool,
    pub automatic: bool,
    pub resolution: Signal<String>,
}

#[derive(Clone)]
pub struct PyCutoffFields {
    pub mode: ScPythonQualityMode,
    pub min_counts: Signal<String>,
    pub min_genes: Signal<String>,
    pub max_mito: Signal<String>,
    pub doublets: bool,
}

impl PyForm {
    /// Filled with what last ran, under the current owner.
    pub fn new(analysis: &GuidedAnalysis) -> Self {
        let normalisation = last_normalisation(analysis);
        let (automatic, resolution) = match last_clustering(analysis) {
            ScPythonClustering::Automatic => (true, 1.0),
            ScPythonClustering::Fixed { resolution } => (false, resolution),
        };
        PyForm {
            cutoffs: last_cutoffs(analysis),
            cutoff_fields: None,
            variable_genes: signal(normalisation.variable_genes.to_string()),
            dims: signal(normalisation.dims.to_string()),
            integrate: normalisation.integrate,
            automatic,
            resolution: signal(resolution_text(resolution)),
        }
    }

    /// Normalise's choices as typed (tracked), or `None` while one doesn't
    /// read.
    pub fn normalisation(&self) -> Option<ScPythonNormalisation> {
        parse_normalisation(&self.variable_genes.get(), &self.dims.get(), self.integrate)
    }

    /// Clusters' choice as typed (tracked).
    pub fn clustering(&self) -> Option<ScPythonClustering> {
        parse_clustering(self.automatic, &self.resolution.get())
    }
}

impl PyCutoffFields {
    pub fn new(cutoffs: ScPythonCutoffs) -> Self {
        PyCutoffFields {
            mode: cutoffs.mode,
            min_counts: signal(amount_field(cutoffs.min_counts)),
            min_genes: signal(amount_field(cutoffs.min_genes)),
            max_mito: signal(amount_field(cutoffs.max_mito)),
            doublets: cutoffs.doublets,
        }
    }

    /// The cutoffs as typed (tracked), or `None` while one doesn't read.
    pub fn value(&self) -> Option<ScPythonCutoffs> {
        parse_cutoffs(
            self.mode,
            &self.min_counts.get(),
            &self.min_genes.get(),
            &self.max_mito.get(),
            self.doublets,
        )
    }
}

/// A number in a field: as it was typed, without a trailing ".0".
fn amount_field(n: f64) -> String {
    n.to_string()
}

fn number(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok().filter(|n| n.is_finite())
}

/// Fewest counts and genes take numbers from 0; the mitochondrial share
/// 0 to 100.
pub fn parse_cutoffs(
    mode: ScPythonQualityMode,
    min_counts: &str,
    min_genes: &str,
    max_mito: &str,
    doublets: bool,
) -> Option<ScPythonCutoffs> {
    Some(ScPythonCutoffs {
        mode,
        min_counts: number(min_counts).filter(|n| *n >= 0.0)?,
        min_genes: number(min_genes).filter(|n| *n >= 0.0)?,
        max_mito: number(max_mito).filter(|n| (0.0..=100.0).contains(n))?,
        doublets,
    })
}

/// Variable genes and PCA dimensions take whole numbers from 1.
pub fn parse_normalisation(
    variable_genes: &str,
    dims: &str,
    integrate: bool,
) -> Option<ScPythonNormalisation> {
    let whole = |text: &str| text.trim().parse::<u32>().ok().filter(|n| *n > 0);
    Some(ScPythonNormalisation {
        variable_genes: whole(variable_genes)?,
        dims: whole(dims)?,
        integrate,
    })
}

/// Choose Automatically, or Set It with a resolution above 0.
pub fn parse_clustering(automatic: bool, resolution: &str) -> Option<ScPythonClustering> {
    if automatic {
        return Some(ScPythonClustering::Automatic);
    }
    let resolution = number(resolution).filter(|n| *n > 0.0)?;
    Some(ScPythonClustering::Fixed { resolution })
}

/// The cutoffs the Quality check last ran with, else OmicVerse's.
pub fn last_cutoffs(analysis: &GuidedAnalysis) -> ScPythonCutoffs {
    match step(analysis, GuidedStepId::Quality).and_then(|s| s.requests.last()) {
        Some(QuickRequest::ScQualityPython { cutoffs, .. }) => *cutoffs,
        _ => ScPythonCutoffs::default(),
    }
}

pub fn last_normalisation(analysis: &GuidedAnalysis) -> ScPythonNormalisation {
    match step(analysis, GuidedStepId::Normalise).and_then(|s| s.requests.last()) {
        Some(QuickRequest::ScNormalisePython { settings, .. }) => *settings,
        _ => ScPythonNormalisation::default(),
    }
}

pub fn last_clustering(analysis: &GuidedAnalysis) -> ScPythonClustering {
    match step(analysis, GuidedStepId::Clusters).and_then(|s| s.requests.last()) {
        Some(QuickRequest::ScClusterPython { settings, .. }) => *settings,
        _ => ScPythonClustering::default(),
    }
}

#[cfg(test)]
mod tests;
