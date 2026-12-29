//! Quick Tools: tables a user drops in, what Sandhill knows about them, and
//! the plots its fixed R templates make. See `docs/design/quick-tools-plan.md`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Run provenance for Explore plots that don't use a fixed template.
pub const QUICK_AI_CODE: &str = "Made by AI code";

/// What a Quick Tools R package is needed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickTool {
    /// Reading tables and Quick Plot.
    Plot,
    /// Quick Analysis: differential expression.
    Differential,
    /// Quick Analysis: enrichment with PubOmixR's default, over-
    /// representation with clusterProfiler (Juanjose, 2026-11-21).
    Enrichment,
    /// Gene symbols for Ensembl and Entrez IDs: the organism packages,
    /// installed only when needed (Juanjose, 2026-11-19).
    Symbols,
    /// The other enrichment choices (GSEA, g:Profiler, downloaded gene sets,
    /// GMT files), each package installed only when a choice needs it
    /// (Juanjose, 2026-11-21; `docs/design/pubomixr-plan.md`).
    MoreEnrichment,
    /// A single-cell analysis: Seurat (Juanjose, 2026-11-21).
    SingleCell,
    /// The single-cell choices' own packages, installed only when needed:
    /// hdf5r for `.h5` matrices, harmony to correct for sample
    /// differences.
    MoreSingleCell,
}

/// Where a Quick Tools R package installs from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "from")]
pub enum QuickPackageSource {
    Cran,
    /// Through BiocManager.
    Bioconductor,
    /// `remotes::install_github(repo)`, `repo` being `owner/name@commit`:
    /// a pinned commit.
    Github {
        repo: String,
    },
}

/// One R package Quick Tools uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickPackage {
    pub name: String,
    pub source: QuickPackageSource,
    pub tool: QuickTool,
    /// The installed version, if it is installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The library it is installed in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
    /// Sandhill installed this version there (its record says so).
    #[serde(default)]
    pub by_sandhill: bool,
}

/// Where an R came from, read from where it is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RSource {
    /// CRAN's installer: `/Library/Frameworks/R.framework`.
    Cran,
    Homebrew,
    Conda,
    /// rig, a system package or a build of its own.
    Other,
}

/// PubOmixR in the first visible library containing it, for this R.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PubOmixRStatus {
    Missing,
    Older { version: String },
    Ready { version: String },
}

/// The R that Quick Tools would use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickR {
    /// Absent when the libraries could not be checked or an older daemon answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pubomixr: Option<PubOmixRStatus>,
    /// The R program: `/Library/Frameworks/R.framework/Resources/bin/R`.
    pub path: String,
    /// Like `4.6.2`; empty when R didn't say.
    pub version: String,
    /// At least [`QUICK_R_MIN`].
    pub new_enough: bool,
    /// It installs CRAN's ready-built packages, as CRAN's own R does.
    /// Homebrew's and conda's R build every package from its source.
    #[serde(default)]
    pub binaries: bool,
    /// This computer can build packages from source: Apple's developer
    /// tools on a Mac, a C compiler elsewhere.
    #[serde(default)]
    pub can_build: bool,
    #[serde(default = "other_source")]
    pub source: RSource,
    /// Its package libraries (`.libPaths()`, as R reads them with the
    /// user's own `.Renviron` and `.Rprofile`), in R's order. Sandhill
    /// asks which one before installing and never creates one.
    #[serde(default)]
    pub libraries: Vec<crate::RLibrary>,
}

fn other_source() -> RSource {
    RSource::Other
}

/// Claude Code or Codex, for Getting Ready.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickAgent {
    /// `claude` or `codex`.
    pub kind: String,
    pub name: String,
    /// The program, when installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The agent's own install command, shown before it runs.
    pub install: String,
    /// It can be installed here: Codex needs Node's `npm`.
    pub installable: bool,
    /// Sandhill installed it.
    #[serde(default)]
    pub by_sandhill: bool,
}

/// One thing Sandhill installed, from its record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickInstalled {
    /// `r-package`, `python-package`, `conda-package`, `kernel`, `agent`,
    /// `python-env`, `conda-env`, `ipykernel`, `miniforge`, `brew`,
    /// `r-cran` or `uv-python`.
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    /// The library, environment, kernel folder, install method or
    /// Miniforge folder.
    pub place: String,
    /// Still as Sandhill left it, so removing it is Sandhill's to do. A
    /// package updated or reinstalled since is the user's now.
    pub ours: bool,
    /// The day it was installed, `2026-11-20`.
    #[serde(default)]
    pub date: String,
    /// What installed it: an [`InstallTool::id`](crate::InstallTool::id),
    /// `brew`, `npm`, `native` or `installer`; empty in older records.
    #[serde(default)]
    pub tool: String,
    /// Why, in plain words; empty in older records and for what came
    /// along with what was asked for.
    #[serde(default)]
    pub reason: String,
}

/// The conda or mamba Getting Ready uses for Python environments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickCondaTool {
    /// `~/miniforge3/bin/mamba`; mamba is preferred to conda.
    pub path: String,
    #[serde(default)]
    pub version: String,
    /// The installation it belongs to, whose `envs/` new environments go in.
    pub root: String,
}

/// A conda environment with Python but no ipykernel, so no kernel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickCondaEnv {
    pub name: String,
    pub prefix: String,
    /// Its Python's version, like `3.12.4`; empty when unknown.
    #[serde(default)]
    pub python: String,
    /// Its installation's mamba (else conda), which adds ipykernel to it.
    #[serde(default)]
    pub tool: String,
    /// The exact command Add ipykernel runs (with the chosen source), as
    /// the daemon will run it.
    #[serde(default)]
    pub command: String,
}

/// OmicVerse privacy for one kernel definition on this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OmicversePrivacy {
    Reviewed,
    NotReviewed,
    NotInstalled,
    ProtectionNotConfirmed,
}

/// Python for notebooks (Juanjose, 2026-11-19; `docs/design/python-ready-plan.md`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickPython {
    /// Keyed by kernel ID. Missing on older daemons.
    #[serde(default)]
    pub omicverse_privacy: std::collections::BTreeMap<String, OmicversePrivacy>,
    /// The Python kernels Sandhill finds, by their names ("Python 3.12
    /// (omicverse)").
    #[serde(default)]
    pub kernels: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<QuickCondaTool>,
    /// Environments that could get a kernel with ipykernel.
    #[serde(default)]
    pub bare: Vec<QuickCondaEnv>,
    /// The Python that installs go into by default: the environment of
    /// the first Python kernel found (as kernel pickers order them).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub found: Option<QuickPythonFound>,
}

/// A Python on this computer that has a kernel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickPythonFound {
    /// Its program, `sys.executable`.
    pub program: String,
    /// Its environment's folder, `sys.prefix`.
    pub prefix: String,
    /// `3.12.4`; empty when unknown.
    #[serde(default)]
    pub version: String,
    /// Where it comes from, in plain words: `conda, omicverse`, `uv`,
    /// `Homebrew`, `python.org`.
    #[serde(default)]
    pub description: String,
}

/// The package sets a new Python environment can have besides `python` and
/// `ipykernel`: `(id, label, conda-forge packages)`.
pub const PYTHON_SETS: &[(&str, &str, &[&str])] = &[
    (
        "analysis",
        "Data analysis",
        &["numpy", "pandas", "matplotlib", "seaborn", "scikit-learn"],
    ),
    (
        "singlecell",
        "Single-cell",
        &["scanpy", "anndata", "python-igraph", "leidenalg"],
    ),
];

/// The Python versions offered, the default first.
pub const PYTHON_VERSIONS: &[&str] = &["3.12", "3.11", "3.13"];

/// The name a new environment starts with.
pub const PYTHON_ENV_NAME: &str = "sandhill-python";

/// conda-forge's own installer for Miniforge, run in batch mode, which
/// leaves the shell's startup files alone.
pub const MINIFORGE_COMMAND: &str = "curl -fsSL -o /tmp/Miniforge3.sh \"https://github.com/conda-forge/miniforge/releases/latest/download/Miniforge3-$(uname)-$(uname -m).sh\" && bash /tmp/Miniforge3.sh -b -p \"$HOME/miniforge3\" && rm -f /tmp/Miniforge3.sh";

/// A name for a new environment: letters, digits, `-` and `_`.
pub fn python_env_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The command that creates a Python environment at `prefix` with `tool`,
/// from conda-forge only (`channel`: its full URL at the chosen source):
/// Python, ipykernel and the chosen [`PYTHON_SETS`]. Shown before it runs
/// and run as shown.
pub fn python_create_args(
    tool: &str,
    prefix: &str,
    python: &str,
    sets: &[String],
    channel: &str,
) -> Vec<String> {
    let mut args: Vec<String> = [tool, "create", "-y", "-p", prefix]
        .into_iter()
        .chain(["-c", channel, "--override-channels"])
        .map(str::to_string)
        .collect();
    args.push(format!("python={python}"));
    args.push("ipykernel".into());
    for (id, _, packages) in PYTHON_SETS {
        if sets.iter().any(|s| s == id) {
            args.extend(packages.iter().map(|p| p.to_string()));
        }
    }
    args
}

/// The command that adds ipykernel to the environment at `prefix`, from
/// conda-forge (`channel`: its full URL at the chosen source), changing
/// nothing already there.
pub fn ipykernel_args(tool: &str, prefix: &str, channel: &str) -> Vec<String> {
    [
        tool,
        "install",
        "-y",
        "-p",
        prefix,
        "-c",
        channel,
        "--override-channels",
        "--freeze-installed",
        "ipykernel",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

/// The oldest R Quick Tools uses.
pub const QUICK_R_MIN: (u32, u32) = (4, 4);

/// What Quick Tools needs on this computer, and what is there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickReadiness {
    /// The R an R kernel runs, else the newest R found; `None` without R.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r: Option<QuickR>,
    /// The R kernel Quick Tools sessions start: a kernelspec's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kernel: Option<String>,
    /// Every package Quick Tools uses, installed or not.
    pub packages: Vec<QuickPackage>,
    #[serde(default)]
    pub agents: Vec<QuickAgent>,
    /// What Sandhill's record says it installed.
    #[serde(default)]
    pub installed: Vec<QuickInstalled>,
    #[serde(default)]
    pub python: QuickPython,
    /// The install tools found on this computer besides each R's own
    /// installer and each Python's pip: mamba or conda, and uv.
    #[serde(default)]
    pub tools: Vec<crate::InstallToolInfo>,
    /// Homebrew's `brew`, when there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brew: Option<String>,
    /// Homebrew's version, like `4.6.3`; empty when unknown.
    #[serde(default)]
    pub brew_version: String,
    #[serde(default)]
    pub prefs: crate::InstallPrefs,
    /// Sandhill's own R and Python, when its folder exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own: Option<crate::OwnEnvironment>,
    /// Apple's developer tools (or a C compiler elsewhere) are there, so
    /// packages can be built on this computer.
    #[serde(default)]
    pub developer_tools: bool,
    /// Installs that stopped part way, to finish or undo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interrupted: Vec<crate::InterruptedInstall>,
}

/// A package install started: its job, and the file its output also goes
/// to, for the progress and details Quick Tools shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuickInstalling {
    pub job: crate::TerminalInfo,
    pub log: String,
}

/// Where a fact on the What we know card came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickFrom {
    /// Sandhill read it from the table.
    Found,
    /// The user said so.
    Told,
    /// The AI suggested it; nothing uses it until the user accepts it.
    Suggested,
}

/// A fact and where it came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Known<T> {
    pub value: T,
    pub from: QuickFrom,
}

impl<T> Known<T> {
    pub fn found(value: T) -> Self {
        Self {
            value,
            from: QuickFrom::Found,
        }
    }
    pub fn told(value: T) -> Self {
        Self {
            value,
            from: QuickFrom::Told,
        }
    }
    /// The value when something may use it: not while only suggested.
    pub fn usable(&self) -> Option<&T> {
        (self.from != QuickFrom::Suggested).then_some(&self.value)
    }
}

/// What a table is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickTableKind {
    /// Differential expression results: a fold change and p-values per gene.
    Results,
    /// Raw counts: whole numbers per gene and sample.
    Counts,
    /// Normalized expression per gene and sample (CPM, TPM, FPKM...).
    Normalized,
    /// One row per sample, with its group, batch and so on.
    SampleSheet,
    /// Enrichment results: one row per term (GO, KEGG, Reactome...).
    Enrichment,
    /// Measurements by group: one column for each group, one row for each
    /// sample or experiment, for Compare Groups (statistics and graphs,
    /// phase 1). Typed in New Table… or chosen for a table read in.
    Measurements,
    /// Not recognised.
    Unknown,
}

/// The kind of gene identifiers in a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GeneIds {
    Ensembl,
    Symbol,
    Entrez,
}

/// What the values of an expression table are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickValues {
    /// Raw counts: whole numbers.
    Counts,
    /// Normalized, not logged (CPM, TPM, FPKM).
    Normalized,
    /// Already on a log scale (log2 CPM, VST, rlog).
    Logged,
}

/// How many of a text column's values (missing ones left out) look like
/// each kind of identifier. Counted over every value, in R.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickPatterns {
    /// `ENSG00000141510` (optionally with a `.12` version).
    #[serde(default)]
    pub ensembl_human: u64,
    /// `ENSMUSG00000059552`.
    #[serde(default)]
    pub ensembl_mouse: u64,
    /// Other Ensembl gene IDs (`ENSRNOG`, `ENSDARG`...).
    #[serde(default)]
    pub ensembl_other: u64,
    /// Whole numbers only (Entrez IDs, when in a text column).
    #[serde(default)]
    pub entrez: u64,
    /// Gene-symbol-like: a letter, then letters, digits, `-`, `.` or `_`.
    #[serde(default)]
    pub symbol: u64,
    /// `GO:0006955`.
    #[serde(default)]
    pub go: u64,
    /// Pathway or term IDs from other databases: `hsa04110`, `R-HSA-109582`,
    /// `KEGG:04110`, `REAC:R-HSA-...`, `WP254`.
    #[serde(default)]
    pub pathway: u64,
    /// Looks like a gene name Excel turned into a date: `1-Mar`, `Sep-02`,
    /// `2-Sep`, or a 5-digit date serial number in an otherwise text column.
    #[serde(default)]
    pub datelike: u64,
    /// Several genes in one value, separated by `/`, `,` or `;` (an
    /// enrichment table's gene list).
    #[serde(default)]
    pub gene_lists: u64,
    /// `12/345`: a ratio written as text (clusterProfiler's GeneRatio).
    #[serde(default)]
    pub ratio: u64,
}

/// The type of a column, as R holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickColumnKind {
    Number,
    Text,
    Logical,
    Date,
}

/// One column of a loaded table, described by the load template.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuickColumn {
    pub name: String,
    pub kind: QuickColumnKind,
    /// Missing values (`NA`, empty cells).
    pub missing: u64,
    /// Distinct values, missing ones left out.
    pub distinct: u64,
    /// Numbers only: every finite value is a whole number.
    #[serde(default)]
    pub whole: bool,
    /// Numbers only: the smallest and largest finite values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// Up to 8 distinct values as text, in table order.
    #[serde(default)]
    pub examples: Vec<String>,
    /// Text columns only.
    #[serde(default)]
    pub patterns: QuickPatterns,
}

/// What Sandhill found a table to be, from its columns alone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuickRecognition {
    pub kind: QuickTableKind,
    /// The program that made it, when its column names say so: `DESeq2`,
    /// `edgeR`, `limma`, `featureCounts`, `clusterProfiler`, `g:Profiler`,
    /// `DAVID`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// The column holding gene IDs or names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gene: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gene_ids: Option<GeneIds>,
    /// `human` or `mouse`, from Ensembl prefixes only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organism: Option<String>,
    /// Results: the log2 fold change, adjusted p-value, p-value and average
    /// expression columns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padj: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pvalue: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mean: Option<String>,
    /// The average expression is already logged (`logCPM`, `AveExpr`),
    /// rather than a plain mean (`baseMean`).
    #[serde(default)]
    pub mean_log: bool,
    /// Counts, normalized values, or results with a value per sample: the
    /// sample columns, in table order.
    #[serde(default)]
    pub samples: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub values: Option<QuickValues>,
    /// Groups guessed from sample names (`ctrl_1`, `ctrl_2`, `trt_1`):
    /// `(sample, group)`, empty when the names don't say.
    #[serde(default)]
    pub groups: Vec<(String, String)>,
    /// Sample sheets: the column naming the samples.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_column: Option<String>,
    /// Enrichment: the term name, gene count and gene ratio columns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub term: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<String>,
    /// Values in the gene column that look like gene names Excel turned
    /// into dates.
    #[serde(default)]
    pub dates: u64,
    /// When Sandhill can't tell what the table is, the question to ask:
    /// "What are these numbers?".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
}

/// A table loaded into the session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuickTable {
    /// The R variable holding it: `de_results`.
    pub name: String,
    /// The file, relative to the session folder.
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    pub rows: u64,
    pub columns: Vec<QuickColumn>,
    pub recognition: QuickRecognition,
}

/// Facts about one table on the card: what was found, then what the user
/// changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuickCardTable {
    /// The R variable.
    pub name: String,
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    pub kind: Known<QuickTableKind>,
    /// A measurements table's facts (statistics and graphs, phase 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measure: Option<crate::MeasureFacts>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gene: Option<Known<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gene_ids: Option<Known<GeneIds>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fc: Option<Known<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padj: Option<Known<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mean: Option<Known<String>>,
    #[serde(default)]
    pub mean_log: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub samples: Option<Known<Vec<String>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub values: Option<Known<QuickValues>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub term: Option<Known<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<Known<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<Known<String>>,
    /// The column plots label genes by: gene symbols added for the gene
    /// column's IDs (`docs/design/gene-symbols-plan.md`). The gene column
    /// itself stays the IDs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labels: Option<Known<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub differential: Option<QuickDifferentialInfo>,
    /// Gene names that look like Excel dates (a warning on the table).
    #[serde(default)]
    pub dates: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
}

/// "Higher in `higher` than in `lower`": what a positive fold change means.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickComparison {
    pub higher: String,
    pub lower: String,
}

/// The cutoffs a gene must pass to count as changed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct QuickCutoffs {
    /// Adjusted p-value below this.
    pub padj: f64,
    /// |log2 fold change| greater than this (Juanjose, 2026-11-21).
    pub lfc: f64,
}

impl Default for QuickCutoffs {
    fn default() -> Self {
        Self {
            padj: 0.05,
            lfc: 1.,
        }
    }
}

/// A named sample annotation. The first level is the reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickFactor {
    pub name: String,
    pub levels: Vec<String>,
    pub assignments: Vec<(String, String)>,
}

impl QuickFactor {
    pub fn from_pairs(name: String, assignments: Vec<(String, String)>) -> Self {
        let mut levels = Vec::new();
        for (_, level) in &assignments {
            if !levels.contains(level) {
                levels.push(level.clone());
            }
        }
        Self {
            name,
            levels,
            assignments,
        }
    }

    /// Joins two or more factors into one whose groups are the value
    /// combinations the samples have, "Wildtype / Mechanical strain"
    /// (Juanjose, 2026-11-23, `docs/design/your-samples-plan.md`). The levels
    /// follow the parts' level orders, so the first is made of each part's
    /// reference. A sample missing from any part is left unassigned.
    pub fn combine(parts: &[&QuickFactor]) -> Option<QuickFactor> {
        let (first, _) = parts.split_first()?;
        if parts.len() < 2 {
            return None;
        }
        let level_of = |factor: &QuickFactor, sample: &str| {
            factor
                .assignments
                .iter()
                .find(|(name, _)| name == sample)
                .and_then(|(_, level)| {
                    let rank = factor.levels.iter().position(|l| l == level)?;
                    Some((rank, level.clone()))
                })
        };
        let mut ranked = Vec::new();
        let mut assignments = Vec::new();
        for (sample, _) in &first.assignments {
            let Some(values) = parts
                .iter()
                .map(|factor| level_of(factor, sample))
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let (ranks, names): (Vec<_>, Vec<_>) = values.into_iter().unzip();
            let level = names.join(" / ");
            if !ranked.iter().any(|(_, l)| *l == level) {
                ranked.push((ranks, level.clone()));
            }
            assignments.push((sample.clone(), level));
        }
        ranked.sort();
        Some(QuickFactor {
            name: parts
                .iter()
                .map(|factor| factor.name.as_str())
                .collect::<Vec<_>>()
                .join(" / "),
            levels: ranked.into_iter().map(|(_, level)| level).collect(),
            assignments,
        })
    }
}

fn read_factors<'de, D>(deserializer: D) -> Result<Option<Known<Vec<QuickFactor>>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Factors(Known<Vec<QuickFactor>>),
        Groups(Known<Vec<(String, String)>>),
    }
    Ok(
        Option::<Saved>::deserialize(deserializer)?.map(|saved| match saved {
            Saved::Factors(factors) => factors,
            Saved::Groups(groups) => Known {
                from: groups.from,
                value: vec![QuickFactor::from_pairs("group".into(), groups.value)],
            },
        }),
    )
}

/// The What we know card, kept in the session folder's
/// `.sandhill/quick.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct QuickCard {
    pub tables: Vec<QuickCardTable>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organism: Option<Known<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comparison: Option<Known<QuickComparison>>,
    #[serde(
        default,
        alias = "groups",
        deserialize_with = "read_factors",
        skip_serializing_if = "Option::is_none"
    )]
    pub factors: Option<Known<Vec<QuickFactor>>>,
    #[serde(default)]
    pub cutoffs: QuickCutoffs,
    /// Find Enriched Pathways' last choices in this project.
    #[serde(default)]
    pub enrichment: crate::QuickEnrichChoices,
    /// The tables' own paths, as opened, in order.
    #[serde(default)]
    pub sources: Vec<String>,
    /// The session lives in Sandhill's own storage, not yet kept.
    #[serde(default)]
    pub scratch: bool,
    /// Where the user kept it, which what it writes is copied to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<String>,
    /// The session's figure pages (statistics and graphs, phase 5).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<crate::FigurePage>,
    /// The one file this session was opened from (Q1217, Q1222): never
    /// packed into another.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opened_from: Option<OpenedFrom>,
    /// The background program's last write here of a run it carried
    /// (`GuidedWritten::number`): a window that hasn't read it can't take
    /// its tables off the card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written: Option<u64>,
}

/// The name ending of an Explore session packed into one file to send
/// (Q1220): a zip of the session's plain files under Sandhill's own name.
pub const SESSION_FILE_EXTENSION: &str = "sandhill-session";

/// Whether `path` names a session packed into one file.
pub fn is_session_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.len() > SESSION_FILE_EXTENSION.len() + 1
        && name.rsplit_once('.').is_some_and(|(stem, ext)| {
            !stem.is_empty() && ext.eq_ignore_ascii_case(SESSION_FILE_EXTENSION)
        })
}

/// Where a session opened from one file came from (Q1222-Q1224), on its
/// copy's card.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenedFrom {
    /// The file's path on this Mac, as opened.
    pub file: String,
    /// The file's own id, made when it was saved: the same file opened
    /// again finds this copy by it.
    pub id: String,
    /// The session's name: the file's, "PSA ELISA 2" for a second copy.
    pub name: String,
    /// The day the file was made (`YYYY-MM-DD`), and by which Sandhill.
    pub made_on: String,
    pub made_with: String,
    /// The day it was opened, and when in milliseconds since 1970.
    pub opened_on: String,
    #[serde(default)]
    pub opened_at: u64,
    /// Made by a newer Sandhill than this one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub newer: bool,
    /// What this Sandhill could not read, in plain words ("1 setting of
    /// Figure 1").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
    /// The copy's parts as opened (tables, answers, results, scripts),
    /// each a hash: what changed since is told by them.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub parts: std::collections::BTreeMap<String, String>,
}

/// What Save as One File… would put in a session's file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickPackSize {
    /// The file's size in bytes, packed.
    pub bytes: u64,
    pub tables: usize,
    /// Files in `results/` (comparisons and figures).
    pub results: usize,
    /// `steps.R` and the files in `scripts/`.
    pub scripts: usize,
}

/// A session opened from one file (`QuickUnpack`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickUnpacked {
    /// The session's folder: a fresh copy, or the one opened before.
    pub folder: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub again: Option<QuickAgain>,
}

/// The same file opened again (Q1223).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum QuickAgain {
    /// Its copy, unchanged since it was opened.
    Same,
    /// Its copy changed since it was opened on `opened_on`: `changed` says
    /// what ("the tables", "What we know", "the results", "the scripts"),
    /// and `fresh` the name a fresh copy beside it would take ("PSA ELISA
    /// 2").
    Changed {
        opened_on: String,
        changed: Vec<String>,
        fresh: String,
    },
}

/// The tools that reach the Explore window rather than the filesystem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickAgentTool {
    State,
    Suggest,
    Make,
}

impl QuickAgentTool {
    pub const fn method(self) -> &'static str {
        match self {
            Self::State => "quick_state",
            Self::Suggest => "quick_suggest",
            Self::Make => "quick_make",
        }
    }

    pub fn from_method(method: &str) -> Option<Self> {
        [Self::State, Self::Suggest, Self::Make]
            .into_iter()
            .find(|tool| tool.method() == method)
    }
}

/// Pending facts suggested for the session and, when named, one table.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct QuickSuggestion {
    pub table: Option<String>,
    pub organism: Option<String>,
    pub comparison: Option<QuickComparison>,
    pub factors: Option<Vec<QuickFactor>>,
    pub kind: Option<QuickTableKind>,
    pub gene: Option<String>,
    pub gene_ids: Option<GeneIds>,
    pub fc: Option<String>,
    pub padj: Option<String>,
    pub mean: Option<String>,
    pub mean_log: Option<bool>,
    pub samples: Option<Vec<String>>,
    pub values: Option<QuickValues>,
    pub term: Option<String>,
    pub count: Option<String>,
    pub ratio: Option<String>,
    /// A single-cell analysis: names for its clusters, each with at least
    /// two of the cluster's top marker genes behind it; they wait in the
    /// Guide's Name the clusters step for the user's click.
    pub cluster_names: Option<Vec<crate::ScClusterName>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuickMake {
    pub plot: QuickPlot,
    pub table: Option<String>,
    pub gene: Option<String>,
}

/// A plot (or table) a template makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickPlot {
    // From differential expression results.
    Volcano,
    Ma,
    UpDown,
    /// A table of the genes that pass the cutoffs, most significant first.
    TopGenes,
    /// Results with a value per sample: the most significant genes.
    ResultsHeatmap,
    // From counts or normalized values.
    LibrarySizes,
    CountDistribution,
    Pca,
    Correlation,
    VariableHeatmap,
    GeneByGroup,
    // From enrichment tables of any program, drawn by Sandhill.
    EnrichDot,
    EnrichBar,
    // From a `QuickRequest::Enrich` result, `table` being its `object`,
    // drawn by PubOmixR's `vizEnrichment` (Juanjose, 2026-11-21).
    /// Over-representation: dot plots of the terms of the genes higher and
    /// lower, side by side.
    EnrichmentDot,
    /// Over-representation: one divergent bar plot, higher to the right.
    EnrichmentBar,
    /// GSEA: NES against significance, the top gene sets labelled.
    GseaVolcano,
    /// GSEA: the leading-edge genes' fold changes per gene set.
    GseaRidge,
    /// GSEA: one divergent bar plot of NES.
    GseaBar,
    // The Signal's figures, kept with Find changed regions (phase 3 of
    // `docs/design/done/genome-browser-plan.md`, section 6), drawn from the
    // run's bigWig tracks with rtracklayer.
    /// Save as Figure in the Signal tab: the stretch on screen, "Signal at
    /// KLK3". A step keeps several, told apart by their names.
    SignalView,
    /// The step's own picture: the signal at the most changed regions.
    SignalTop,
    // RT-qPCR's figures (`docs/design/western-qpcr-plan.md`, section 15),
    // drawn by `assets/quick/qpcr.R` from the tables the daemon writes.
    /// Reference genes: each one's Cq in every sample, by group.
    QpcrReferenceCq,
    /// Reference genes: geNorm's M of each, with the 0.5 line.
    QpcrStability,
    /// Compare groups: each target by group, every sample a dot, the mean
    /// and its 95% interval, on a doubling scale (Q1031).
    QpcrByGroup,
    /// Compare groups: every fold change with its interval.
    QpcrFoldChanges,
    // Western blot's Normalise (section 6), drawn by
    // `assets/quick/blots.R` from `results/blots/loading.tsv`.
    /// The loading control in each lane, as a share of its membrane's
    /// average lane, by group.
    BlotLoading,
    /// The housekeeping protein against total protein, lane by lane.
    BlotHousekeeping,
    /// Each antibody against the amount loaded in the dilution series
    /// (phase 5, Q1162), from `results/blots/linear-range.tsv`.
    BlotLinear,
}

/// Everything a template reads. Column names refer to `table`; the app
/// fills this from the card's usable facts only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct QuickSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gene: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padj: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mean: Option<String>,
    #[serde(default)]
    pub mean_log: bool,
    #[serde(default)]
    pub samples: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub values: Option<QuickValues>,
    /// `(sample, group)`.
    #[serde(default)]
    pub groups: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub group_levels: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_name: Option<String>,
    /// The selected heatmap factors with their levels and sample assignments,
    /// saved with the request so scripts can draw it without the Guide.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub heatmap_annotations: Vec<QuickFactor>,
    /// `(sample, level)` of the factor the PCA's dots' shapes tell apart,
    /// its levels in order and its name (Q1363); empty: one shape.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shapes: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shape_levels: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape_name: Option<String>,
    /// The expression table and its optional correction for heatmaps/PCA.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expression_table: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plot_batch: Option<Box<QuickPlotBatch>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_note: Option<String>,
    #[serde(default)]
    pub omnibus: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comparison: Option<QuickComparison>,
    #[serde(default)]
    pub cutoffs: QuickCutoffs,
    /// The automatic gene labels also passed the fold-change cutoff.
    /// Absent from requests saved with the earlier volcano or unlabelled MA plot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_beyond_threshold: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub term: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<String>,
    /// [`QuickPlot::GeneByGroup`]: the gene to show, as written in the gene
    /// column or the label column.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_gene: Option<String>,
    /// The column genes are labelled by (symbols), else the gene column;
    /// a gene with no label keeps its ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// ATAC-seq: the hand-over's library sizes (`sample`,
    /// `usable_fragments`), relative to the project until resolved; the
    /// Quality check's library sizes and Find changed regions' normalising.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_sizes: Option<String>,
    /// ATAC-seq: the rows are regions, said as opened and closed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub regions: bool,
    /// ChIP-seq: the regions are peaks, said gained and lost
    /// (`RegionWords`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chip: bool,
    /// ChIP-seq from paired-end reads: the library sizes are usable
    /// fragments, as Read quality says them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fragments: bool,
    /// A Guide figure's options (`docs/design/figure-options-plan.md`);
    /// none: Sandhill's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub figure: Option<crate::QuickFigure>,
    /// The colours the figure is drawn with: the project's when it drew;
    /// none: Sandhill's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colours: Option<crate::QuickColours>,
    /// A Signal figure's tracks, stretch and genes
    /// ([`QuickPlot::SignalView`], [`QuickPlot::SignalTop`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signal: Option<Box<crate::QuickSignal>>,
    /// RT-qPCR's figures: the reference group and the tests' table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qpcr: Option<Box<crate::QpcrPlotSettings>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub efficiency_note: Option<String>,
}

/// How Find changed regions normalises: by each sample's usable fragments
/// (DiffBind's default) or by the counts in the regions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickNormalise {
    #[default]
    Library,
    Regions,
    /// Each sample's E. coli spike-in read pairs (CUT&RUN and CUT&Tag with
    /// E. coli DNA named; Juanjose, 2026-12-10, Q1218).
    Spike,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickDeMethod {
    #[default]
    Deseq2,
    Edger,
    Limma,
}

impl QuickDeMethod {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Deseq2 => "DESeq2",
            Self::Edger => "edgeR",
            Self::Limma => "limma-voom",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum QuickDeBatch {
    #[default]
    None,
    Model {
        factor: String,
    },
    Pairs {
        factor: String,
    },
    Sva,
    Ruv,
    CombatSeq {
        factor: String,
    },
    CombatRef {
        factor: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickDeCombined {
    pub name: String,
    pub first: String,
    pub second: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickDeDesign {
    pub formula: String,
    pub factors: Vec<QuickFactor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numeric: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combined: Option<QuickDeCombined>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QuickDeContrast {
    /// Compare levels at the reference levels of other factors unless `at` says otherwise.
    Levels {
        factor: String,
        higher: String,
        lower: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        at: Vec<(String, String)>,
    },
    Coefficient {
        name: String,
    },
    /// The difference of the second factor's effects in two levels of the first.
    Interaction {
        first: String,
        second: String,
        first_higher: String,
        second_higher: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickDeOutput {
    pub name: String,
    pub comparison: QuickComparison,
    pub contrast: QuickDeContrast,
}

/// Before the model is fitted, keep genes at or above this raw count in
/// at least this many included samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickLowExpression {
    pub min_count: u32,
    pub min_samples: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuickDeSettings {
    pub method: QuickDeMethod,
    /// ChIP-seq: the regions are peaks, said gained and lost
    /// (`RegionWords`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chip: bool,
    /// ChIP-seq from paired-end reads: normalised by usable fragments, as
    /// Read quality says them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fragments: bool,
    pub design: QuickDeDesign,
    /// A reduced formula selects an omnibus test instead of a single contrast test.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reduced: Option<String>,
    #[serde(default)]
    pub batch: QuickDeBatch,
    #[serde(default)]
    pub shrink: bool,
    #[serde(default)]
    pub quality_weights: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub low_expression: Option<QuickLowExpression>,
    pub gene: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub samples: Vec<String>,
    #[serde(default)]
    pub cutoffs: QuickCutoffs,
    pub outputs: Vec<QuickDeOutput>,
    pub normalized: String,
    /// Relative to the session until resolved by the daemon.
    pub directory: String,
    /// ATAC-seq: the hand-over's library sizes, as in [`QuickSettings`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_sizes: Option<String>,
    /// ATAC-seq: how the regions are normalised; usable fragments when
    /// library sizes are given and nothing is chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normalise: Option<QuickNormalise>,
    /// ATAC-seq: Nearby genes' table (`results/nearby/regions_nearby.csv`,
    /// relative until resolved); its other columns join the results by
    /// the region ID, when it exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation_file: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickPlotBatch {
    /// The biology to preserve (without the batch term).
    pub design: QuickDeDesign,
    pub factor: String,
}

/// Recorded per output so reopening the CSV keeps its plot labels and methods.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct QuickDifferentialInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comparison: Option<Known<QuickComparison>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expression_table: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub methods: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plot_batch: Option<Box<QuickPlotBatch>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_note: Option<String>,
    /// Whether an omnibus test selected the hits, with a separate fold change for display.
    #[serde(default)]
    pub omnibus: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuickDifferentialTable {
    pub table: QuickTable,
    pub gene: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub samples: Vec<String>,
    pub info: QuickDifferentialInfo,
}

/// File suffixes supported by Explore a Table. Gzip is an extra suffix
/// only for delimited tables.
pub const QUICK_TABLE_EXTENSIONS: &[&str] = &[
    "csv.gz", "tsv.gz", "txt.gz", "tab.gz", "csv", "tsv", "txt", "tab", "xlsx", "xls",
];

pub fn quick_table_stem(name: &str) -> Option<&str> {
    quick_stem(name, QUICK_TABLE_EXTENSIONS)
}

pub fn quick_archive_stem(name: &str) -> Option<&str> {
    quick_stem(name, &["tar.gz", "tgz", "tar", "zip"])
}

fn quick_stem<'a>(name: &'a str, extensions: &[&str]) -> Option<&'a str> {
    let name = name.rsplit('/').next()?;
    extensions.iter().find_map(|ext| {
        let dot = name.len().checked_sub(ext.len() + 1)?;
        (dot > 0
            && name.as_bytes()[dot] == b'.'
            && name.as_bytes()[dot + 1..].eq_ignore_ascii_case(ext.as_bytes()))
        .then(|| &name[..dot])
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickArchiveMember {
    pub index: usize,
    pub name: String,
    /// It looks like one gene column and one count column in a short preview.
    pub sample_counts: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickArchiveSelection {
    pub path: String,
    pub members: Vec<QuickArchiveMember>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickArchiveOpened {
    pub folder: String,
    pub files: Vec<String>,
    pub combine: Option<QuickArchiveCounts>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickArchiveCounts {
    pub files: Vec<String>,
    pub file: String,
}

/// What a Quick Tools run is asked to do. Passed to the runner as JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum QuickRequest {
    SampleSize {
        plan: Value,
    },
    /// The sheets of an Excel file, in order.
    Sheets {
        file: String,
    },
    /// Reads `file` (one `sheet` of a workbook) into the R variable `name`.
    Load {
        file: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sheet: Option<String>,
        name: String,
    },
    /// Loads NCBI Gene IDs and counts. Prefer the GEO annotation; on first
    /// open, an installed organism database can supply symbols instead.
    LoadGeoCounts {
        file: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        annotation: Option<String>,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fallback_organism: Option<String>,
    },
    /// Joins per-sample counts files on shared gene IDs and saves a CSV.
    CombineCounts {
        files: Vec<String>,
        file: String,
        name: String,
    },
    /// Draws `plot` from the table in `table`. [`QuickPlot::TopGenes`]
    /// makes a table instead, in the R variable `output`.
    Plot {
        plot: QuickPlot,
        table: String,
        settings: Box<QuickSettings>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output: Option<String>,
    },
    /// The `(key, value)` pairs of two columns of `table`, rows with
    /// either missing left out: a sample sheet's samples and their groups.
    Pairs {
        table: String,
        key: String,
        value: String,
    },
    /// Every annotation column other than the sample name column.
    Factors {
        table: String,
        key: String,
    },
    /// Validate the formula and return the names of its model matrix coefficients.
    DeCoefficients {
        samples: Vec<String>,
        design: Box<QuickDeDesign>,
        batch: QuickDeBatch,
    },
    Differential {
        table: String,
        settings: Box<QuickDeSettings>,
    },
    /// Writes an Excel workbook: a `Read_me` sheet of `(field, text)` rows,
    /// then one sheet per `(sheet name, R variable)`.
    Workbook {
        path: String,
        readme: Vec<(String, String)>,
        sheets: Vec<(String, String)>,
    },
    /// Adds the gene symbols of `column`'s Ensembl or Entrez `ids` for
    /// `organism` (`human` or `mouse`) to `table` as the column `output`,
    /// else the first free of `gene_symbol`, `gene_symbol_2`…, at the left.
    /// Version endings (`.17`) are dropped before matching.
    Symbols {
        table: String,
        column: String,
        ids: GeneIds,
        organism: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output: Option<String>,
    },
    /// The quality checks of a counts `table` over `settings.samples` and
    /// `settings.groups`: a library smaller than a third of the median, and
    /// a sample more like another group than its own (mean correlation of
    /// log2 counts per million over the 500 most variable genes). Returns
    /// `facts.checks`: `[{outcome, text}]` as [`crate::GuidedCheck`]s,
    /// `facts.libraries`: `[{sample, millions}]` and `facts.methods`, a
    /// methods sentence for the report. Writes nothing.
    Quality {
        table: String,
        settings: Box<QuickSettings>,
    },
    /// Enrichment of a differential expression results `table` with
    /// PubOmixR (see [`crate::QuickEnrichSettings`]). Writes each of
    /// `tables` as `results/<name>.csv` (over-representation: the terms of
    /// the genes higher, then lower; GSEA: its gene sets) and assigns them,
    /// returned in [`QuickResult::tables`]; assigns `object` and saves it as
    /// `results/<object>.rds`. Downloaded gene sets are saved once as
    /// `results/genesets/<source>-<organism>-<date>.gmt`. Returns
    /// `facts.up`, `facts.down` (terms, or gene sets with a positive and a
    /// negative NES), over-representation's `facts.tested`,
    /// `facts.up_genes` and `facts.down_genes`, GSEA's `facts.ranked`,
    /// `facts.no_symbol` (genes left out without a gene symbol),
    /// `facts.methods`, a methods paragraph for the report, and with a GMT
    /// file of the user's `facts.gmt`, its path in the folder as recorded.
    Enrich {
        table: String,
        settings: Box<crate::QuickEnrichSettings>,
    },
    /// ATAC-seq, Nearby genes: each consensus region's nearest gene (its
    /// symbol and ID), the distance from its start and its place, with
    /// ChIPseeker and the release's gene table, made first when it isn't
    /// kept yet. Adds `nearest_gene`, `nearest_gene_id`,
    /// `distance_to_start` and `place` to the region counts `table`,
    /// assigns `settings.output` and saves it in `results/nearby`. Returns
    /// the sentence, `facts.regions`, `facts.genes`, `facts.promoters` (%),
    /// `facts.places`, `facts.gene_table_built` and `facts.methods`.
    AtacNearby {
        table: String,
        settings: Box<crate::AtacNearbySettings>,
    },
    /// ATAC-seq, Motifs: monaLisa on a changed regions results `table`.
    /// Assigns and saves the enriched motifs as `settings.output`; returns
    /// the sentence (most opened, then most closed), `facts.bins`,
    /// `facts.changed`, `facts.used`, `facts.enriched`, `facts.opened`,
    /// `facts.closed` and `facts.methods`.
    AtacMotifs {
        table: String,
        settings: Box<crate::AtacMotifSettings>,
    },
    /// RT-qPCR, Compare groups: each target's relative expression in
    /// `table` (`results/qpcr/samples.tsv` read in) tested between the
    /// groups on the log2 scale, sample by sample (section 14). Assigns
    /// the fold changes as `settings.output` and writes them to
    /// `results/qpcr/fold-changes.tsv`. Returns the sentence,
    /// `facts.rows`, `facts.checks`, `facts.methods` and `facts.versions`.
    QpcrCompare {
        table: String,
        settings: Box<crate::QpcrCompareSettings>,
    },
    /// Compare Groups on a table of measurements (statistics and graphs,
    /// phase 1): `stats.R`'s `sandhill_compare$run` on `spec`, which reads
    /// the table's file, tests, draws the figure into `spec.figure` and
    /// writes `values.tsv` and `comparisons.tsv` into `spec.output`.
    /// Returns the sentence and the facts as [`crate::GroupResult`] reads
    /// them, with `facts.left_out_blocks` and `facts.groups`.
    CompareGroups {
        spec: Box<crate::CompareSpec>,
        /// Worked out again by itself while a number is typed (Q1071):
        /// run quietly and not added to `steps.R`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        live: bool,
        /// With `live`: added to `steps.R` all the same, as a typed
        /// table's first result is (Q1125).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        record: bool,
    },
    /// A figure page (statistics and graphs, phase 5): `stats.R`'s
    /// `sandhill_page$run` on `spec`, which draws each panel's request
    /// again at its place's size and puts them together into
    /// `spec.figure`. Returns the legend as the sentence and the facts as
    /// [`crate::PageResult`] reads them.
    FigurePage {
        spec: Box<crate::FigurePageSpec>,
    },
    /// Single-cell, "Your samples": reads each sample's matrix. Returns
    /// `facts.samples`: `[{sample, cells, genes, raw, mito_genes}]` (`raw`:
    /// every value a whole number of at least 0; `mito_genes`: how many
    /// names start `MT-` or `mt-`), and `facts.organism` (`human`,
    /// `mouse`, or absent when the names don't say). Writes nothing.
    ScRead {
        samples: Vec<crate::ScSample>,
    },
    /// Single-cell, "Quality check", with scop's `RunCellQC` in each sample
    /// (see [`crate::ScCutoffs`]): genes, counts, % mitochondrial, %
    /// hemoglobin and % ribosomal per cell as violin plots per sample with
    /// its cutoffs drawn, doublets, and the cells kept, saved as `output`
    /// (`results/sc_filtered.rds`). Hemoglobin genes are the named
    /// hemoglobin genes, never a prefix (`HB[^P]` would take HBEGF and
    /// HBS1L); ribosomal genes are the cytosolic RPS/RPL genes, never the
    /// mitochondrial MRPS/MRPL. Returns `facts.samples`: `[{sample, cells,
    /// kept, low_genes, low_counts, high_genes, high_counts, high_mito,
    /// high_hb, high_ribo, doublets, min_genes, min_counts, max_genes,
    /// max_counts, max_mito, max_hb, max_ribo, median_hb, median_ribo}]` (a
    /// cell may fail more than one; `high_hb` counts cells above `max_hb`
    /// whether or not they were removed; `max_ribo` and `high_ribo` only
    /// with a ribosomal cutoff), `facts.checks` as [`crate::GuidedCheck`]s
    /// (doublets not checked is a warning when `cutoffs.doublets` is off;
    /// with `remove_hb` off, a sample with at least 1% of its cells above
    /// `max_hb` is a warning suggesting Remove red blood cells) and
    /// `facts.methods`.
    ScQuality {
        samples: Vec<crate::ScSample>,
        #[serde(default)]
        cutoffs: crate::ScCutoffs,
        output: String,
    },
    /// Python's Quality check with OmicVerse. Returns the common per-sample
    /// QC facts and figures, actual doublet method, and the relative output
    /// path in `facts.outputs` when the filtered object was saved.
    ScQualityPython {
        samples: Vec<crate::ScSample>,
        #[serde(default)]
        cutoffs: crate::ScPythonCutoffs,
        #[serde(default = "default_sc_python_output")]
        output: String,
    },
    /// Shift-log normalisation, Pearson variable genes, PCA and optional Harmony.
    ScNormalisePython {
        #[serde(default = "default_sc_python_output")]
        input: String,
        #[serde(default)]
        settings: crate::ScPythonNormalisation,
        #[serde(default = "default_sc_python_normalised")]
        output: String,
    },
    /// Neighbours, UMAP, Leiden, the optional stability curve and cell-cycle scores.
    ScClusterPython {
        #[serde(default = "default_sc_python_normalised")]
        input: String,
        #[serde(default)]
        settings: crate::ScPythonClustering,
        #[serde(default = "default_sc_python_clustered")]
        output: String,
    },
    /// Single-cell, "Clusters": from `input` (`results/sc_filtered.rds`),
    /// scop's `RunStandardWorkflow` (or `RunIntegration` with Harmony):
    /// normalising, variable genes, PCA (an elbow plot), neighbours,
    /// clusters numbered from 1 and a UMAP (scop's `CellDimPlot`, by
    /// cluster; by sample and by condition when there are several), saved
    /// as `output` (`results/sc_clustered.rds`). Returns `facts.clusters`
    /// `[{cluster, cells, samples: {sample: n}}]`, `facts.checks` (a
    /// cluster of almost only one sample is a warning) and `facts.methods`
    /// with the seeds.
    ScCluster {
        input: String,
        #[serde(default)]
        settings: crate::ScClusterSettings,
        output: String,
    },
    /// Single-cell, "Marker genes": scop's `RunDEtest` (Wilcoxon) on
    /// `input` (`results/sc_clustered.rds`): positive markers in at least
    /// 25% of a cluster's cells, log2 fold change at least 0.25, written as
    /// `results/<table>.csv` and the R variable `table`, returned in
    /// [`QuickResult::table`]; a figure of the top markers. Returns
    /// `facts.top`: `[{cluster, genes}]` (five per cluster),
    /// `facts.checks` and `facts.methods`.
    ScMarkers {
        input: String,
        table: String,
    },
    /// OmicVerse's Wilcoxon markers on all kept log-normalised genes. Returns
    /// `table`, `figures`, and `facts.rows`, `top` (`[{cluster, genes}]`),
    /// `genes_tested`, `method`, `exploratory`, `outputs`, `checks` and `methods`.
    ScMarkersPython {
        #[serde(default = "default_sc_python_clustered")]
        input: String,
    },
    /// Local SCSA suggestions from the saved marker table. Returns
    /// `facts.suggestions` (`[{cluster, name, score, markers, source}]`),
    /// `species` and `database`. Writes no names and never downloads.
    ScSuggestScsa {
        #[serde(default = "default_sc_python_clustered")]
        input: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        species: Option<crate::ScsaSpecies>,
    },
    /// Single-cell, "Name the clusters": `names` (every cluster, "Unknown"
    /// allowed) on `input` (`results/sc_clustered.rds`), a UMAP labelled by
    /// name, saved as `output` (`results/sc_named.rds`) and
    /// `results/sc_cluster_names.csv`. Returns `facts.methods`.
    ScNames {
        input: String,
        names: Vec<crate::ScClusterName>,
        output: String,
    },
    /// Save the names the person chose, including Unknown. Returns `table`,
    /// `figures` and `facts.names` (`[{cluster, name, cells, markers}]`),
    /// `named`, `unknown`, `outputs`, `checks` and `methods`.
    ScNamesPython {
        #[serde(default = "default_sc_python_clustered")]
        input: String,
        names: Vec<crate::ScClusterName>,
        #[serde(default = "default_sc_python_named")]
        output: String,
    },
    /// Single-cell, "Compare conditions" (`docs/design/pseudobulk-plan.md`,
    /// with scop since `docs/design/scop-plan.md`): on `input`
    /// (`results/sc_named.rds`), scop's `RunDEtest` on each sample's summed
    /// counts per cell type (the names of Name the clusters; clusters of
    /// one name together, each "Unknown" cluster apart as "Unknown (cluster
    /// N)"), with `settings.method`. `conditions` are the levels in order,
    /// the first the reference; with three or more, each is compared with
    /// the reference. A cell type is compared where each condition keeps at
    /// least 2 samples of `settings.min_cells` cells. Saves the object with
    /// scop's results as `output` (`results/sc_compared.rds`), and in
    /// `directory` (`results/pseudobulk`) `<folder>/changed_<higher>_vs_
    /// <lower>.csv` per compared cell type and comparison, `summary.csv`
    /// (also the R variable `pb_summary` and [`QuickResult::table`]) and,
    /// when every condition has 2 samples, `shares.csv`: scop's
    /// `RunProportionTest` with propeller. Each changed genes table is an R
    /// variable in [`QuickResult::tables`]. Figures (scop's): genes higher
    /// and lower per cell type, a volcano per cell type and comparison, and
    /// each sample's share of each cell type with propeller's result. With
    /// a condition of one sample, only the shares figure, and a failed
    /// check saying why. Returns `facts.cell_types`: `[{cell_type, folder,
    /// compared, reason, cells, samples: {condition: n}, left_out: [sample],
    /// comparisons: [{higher, lower, table, file, tested, up, down}]}]`,
    /// `facts.shares`: `[{cell_type, higher, lower, log2_ratio, padj}]`,
    /// `facts.outputs` (every file written), `facts.checks` and
    /// `facts.methods`.
    ScCompare {
        input: String,
        samples: Vec<crate::ScSample>,
        conditions: Vec<String>,
        #[serde(default)]
        settings: crate::ScCompareSettings,
        /// Defaults for a request recorded before scop (2026-11-22).
        #[serde(default = "default_sc_compared")]
        output: String,
        directory: String,
    },
    /// OmicVerse pseudobulk and PyDESeq2. The first condition is the reference.
    /// Returns the shared comparison summary, changed-gene tables, and
    /// `facts.cell_types`. `facts.status` is `compared`, `shares_only`,
    /// `no_eligible_cell_types` or `skipped`. Shares are descriptive.
    ScComparePython {
        #[serde(default = "default_sc_python_named")]
        input: String,
        samples: Vec<crate::ScSample>,
        conditions: Vec<String>,
        #[serde(default)]
        settings: crate::ScPythonCompareSettings,
        #[serde(default = "default_sc_pseudobulk")]
        directory: String,
    },
    /// Single-cell, "Pathways", with scop (`docs/design/scop-plan.md`): on
    /// `input` (`results/sc_compared.rds`), for every compared cell type and
    /// comparison, over-representation of the genes higher and of those
    /// lower (adjusted p below `cutoffs.padj`, |log2 fold change| greater
    /// than `cutoffs.lfc`, Compare conditions' cutoffs) or GSEA, on
    /// `settings.db` for `organism` (`human` or `mouse`). The gene sets
    /// used are saved once as `results/genesets/<db>-<organism>-<version>.gmt`.
    /// Writes each terms table in `directory` (`results/pathways`) as
    /// `<folder>/<higher>_vs_<lower>_<up|down|gsea>.csv`, each an R variable
    /// in [`QuickResult::tables`]; scop's enrichment figure per cell type and
    /// comparison. Returns `facts.pathways`: `[{cell_type, folder, higher,
    /// lower, up, down, tables: [{direction, table, file}]}]` (`up` and
    /// `down`: terms passing), `facts.genesets` (files), `facts.outputs`,
    /// `facts.checks` and `facts.methods`.
    ScPathways {
        input: String,
        organism: String,
        #[serde(default)]
        cutoffs: QuickCutoffs,
        #[serde(default)]
        settings: crate::ScPathwaysSettings,
        directory: String,
    },
    /// Local OmicVerse enrichment of the published Python Compare conditions tables.
    ScPathwaysPython {
        organism: crate::ScPathwaySpecies,
        #[serde(default)]
        settings: crate::ScPythonPathwaysSettings,
        #[serde(default = "default_sc_pathways")]
        directory: String,
    },
}

fn default_sc_python_output() -> String {
    crate::SC_PYTHON_FILTERED.into()
}

fn default_sc_python_normalised() -> String {
    crate::SC_PYTHON_NORMALISED.into()
}

fn default_sc_python_clustered() -> String {
    crate::SC_PYTHON_CLUSTERED.into()
}

fn default_sc_python_named() -> String {
    crate::SC_PYTHON_NAMED.into()
}

fn default_sc_pseudobulk() -> String {
    "results/pseudobulk".into()
}

fn default_sc_pathways() -> String {
    "results/pathways".into()
}

fn default_sc_compared() -> String {
    "results/sc_compared.rds".into()
}

/// The organism package that has gene symbols for `organism`.
pub fn symbols_package(organism: &str) -> Option<&'static str> {
    match organism {
        "human" => Some("org.Hs.eg.db"),
        "mouse" => Some("org.Mm.eg.db"),
        _ => None,
    }
}

/// What a Quick Tools run returned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct QuickResult {
    /// Why the step stopped, with the package names when it needs packages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<QuickProblem>,
    /// What the plot shows, in a plain sentence made from its numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sentence: Option<String>,
    /// The numbers the template measured, as it returned them.
    #[serde(default)]
    pub facts: Value,
    /// A loaded or generated table, recognised.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<QuickTable>,
    /// [`QuickRequest::Sheets`].
    #[serde(default)]
    pub sheets: Vec<String>,
    /// [`QuickRequest::Pairs`].
    #[serde(default)]
    pub pairs: Vec<(String, String)>,
    /// A table the run made (top genes): its R variable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub factors: Vec<QuickFactor>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub coefficients: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub differential: Vec<QuickDifferentialTable>,
    /// Tables the run made, recognised: [`QuickRequest::Enrich`]'s.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<QuickTable>,
    /// PNGs saved by a guided run, in the order they were drawn.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub figures: Vec<crate::GuidedFigure>,
    /// The journal run whose plots correspond to these saved figures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plot_run: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickProblem {
    pub message: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_packages: Vec<String>,
    /// Set when the selected OmicVerse itself stops a Python step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub python_compatibility: Option<crate::GuidedOmicverseCompatibility>,
    /// Why OmicVerse selected Scrublet when a pinned Quality check stopped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doublet_fallback: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::QuickFactor;

    fn factor(name: &str, levels: &[&str], pairs: &[(&str, &str)]) -> QuickFactor {
        QuickFactor {
            name: name.into(),
            levels: levels.iter().map(|l| (*l).into()).collect(),
            assignments: pairs
                .iter()
                .map(|(s, l)| ((*s).into(), (*l).into()))
                .collect(),
        }
    }

    #[test]
    fn combined_groups_follow_each_part_and_start_from_the_references() {
        let genotype = factor(
            "genotype",
            &["Wildtype", "NOTCH1+/-"],
            &[
                ("a", "NOTCH1+/-"),
                ("b", "Wildtype"),
                ("c", "Wildtype"),
                ("d", "NOTCH1+/-"),
                ("e", "Wildtype"),
            ],
        );
        let treatment = factor(
            "treatment",
            &["No treatment", "Mechanical strain"],
            &[
                ("a", "Mechanical strain"),
                ("b", "Mechanical strain"),
                ("c", "No treatment"),
                ("d", "No treatment"),
            ],
        );
        let both = QuickFactor::combine(&[&genotype, &treatment]).unwrap();
        assert_eq!(both.name, "genotype / treatment");
        assert_eq!(
            both.levels,
            [
                "Wildtype / No treatment",
                "Wildtype / Mechanical strain",
                "NOTCH1+/- / No treatment",
                "NOTCH1+/- / Mechanical strain",
            ]
        );
        // Sample e has no treatment, so it isn't in any combined group.
        assert_eq!(
            both.assignments,
            [
                ("a".to_string(), "NOTCH1+/- / Mechanical strain".to_string()),
                ("b".into(), "Wildtype / Mechanical strain".into()),
                ("c".into(), "Wildtype / No treatment".into()),
                ("d".into(), "NOTCH1+/- / No treatment".into()),
            ]
        );
        assert!(QuickFactor::combine(&[&genotype]).is_none());
    }
}
