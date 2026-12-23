//! Explore a Table (`docs/design/quick-tools-plan.md`): a session is a
//! project in the main window, opened in the guided layout
//! (`docs/design/guided-analysis-plan.md`), with its R kernel, its tables
//! loaded into R and recognised, the What we know card, and the plots
//! Sandhill's R templates make. Ported from `app/src/quick.rs`; the Guide
//! tab that shows it is `crate::guide`, and the explored table's part of it
//! is `view`.
//!
//! Guided analyses (`guided`, `single_cell`) and Your samples (`samples`)
//! build on the same session.

use sandhill_proto::{
    DirEntry, EntryKind, GUIDED_RECORD, GeneIds, GuidedInputRole, Known, QuickArchiveCounts,
    QuickCard, QuickCardTable, QuickComparison, QuickCutoffs, QuickDifferentialTable, QuickFactor,
    QuickFrom, QuickPlot, QuickRequest, QuickSettings, QuickTable, QuickTableKind, QuickValues,
    quick_archive_stem, quick_table_stem,
};

use nsh_core::prelude::*;
use sandhill_daemon::quick::card;

pub mod archive;
pub mod checks;
pub mod differential;
pub mod guided;
pub mod measure;
pub mod name_fill;
pub mod one_file;
pub mod pathways;
pub mod samples;
mod session;
pub mod single_cell;
pub mod view;
pub mod welcome;

use archive::ArchivePicker;
use card::merge;

/// The project file that gives it a Guide, before its contents are read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GuideRecord {
    #[default]
    Table,
    Analysis,
}

impl GuideRecord {
    pub fn directory() -> &'static str {
        GUIDED_RECORD.rsplit_once('/').unwrap().0
    }

    fn detect(has_file: impl Fn(&str) -> bool) -> Option<Self> {
        let analysis = GUIDED_RECORD.rsplit_once('/').unwrap().1;
        if has_file(analysis) {
            Some(Self::Analysis)
        } else if has_file("quick.json") {
            Some(Self::Table)
        } else {
            None
        }
    }

    pub fn on_disk(project: &str) -> Option<Self> {
        let directory = std::path::Path::new(project).join(Self::directory());
        Self::detect(|name| directory.join(name).is_file())
    }

    pub fn listed(entries: &[DirEntry]) -> Option<Self> {
        Self::detect(|name| {
            entries
                .iter()
                .any(|entry| entry.name == name && entry.kind == EntryKind::File)
        })
    }
}

/// A fact on the card that can be opened to change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Kind,
    Gene,
    Fc,
    Padj,
    Mean,
    Values,
    Term,
    Count,
    Ratio,
    Organism,
    Groups,
    Comparison,
    Cutoffs,
    /// Find Enriched Pathways' cutoffs, open from their line's Change…
    /// (pathways-plan P1, option C).
    PathwayCutoffs,
    /// A table of measurements: what one row is, the control, what was
    /// measured and its unit, differences or ratios.
    OneRow,
    Control,
    Measured,
    CompareAs,
    /// Time to an event: the column that says the pair or block (Q1213).
    Matched,
}

/// A change to the card.
pub enum Edit {
    Kind(QuickTableKind),
    Column(Item, String),
    Values(QuickValues),
    Organism(Option<String>),
    /// `(factor, sample, level)`; no level takes the sample out.
    Group(String, String, Option<String>),
    /// Several samples' levels at once, in order: the rows picked
    /// (Q1360 A) or Fill from Names… (Q1360 B).
    SetLevels(String, Vec<(String, Option<String>)>),
    AddLevel(String, String),
    /// `(factor, index, name)`: a level renamed, its samples with it, the
    /// reference and the order kept (Q1361).
    RenameLevel(String, usize, String),
    AddFactor(QuickFactor),
    CombineFactors(Vec<samples::FactorChoice>),
    RenameFactor(String, String),
    RemoveFactor(String),
    /// `(from, to)`: a factor's column moved; the first is the grouping
    /// (Q1362).
    MoveFactor(usize, usize),
    ReferenceLevel(String, usize),
    MoveLevel(String, usize, usize),
    RemoveLevel(String, usize),
    Comparison(String, String),
    Cutoffs(f64, f64),
    /// The column genes are labelled by (gene symbols), or none: by ID.
    Labels(Option<String>),
}

/// The fields the card's forms type into.
/// The fields the card's forms type into.
#[derive(Clone, Copy)]
pub struct Inputs {
    pub higher: Signal<String>,
    pub lower: Signal<String>,
    pub factor: Signal<String>,
    pub formula: Signal<String>,
    pub reduced: Signal<String>,
    pub gene: Signal<String>,
    pub padj: Signal<String>,
    pub lfc: Signal<String>,
    pub filter_min_count: Signal<String>,
    pub filter_min_samples: Signal<String>,
    /// Find Enriched Pathways' numbers: terms' adjusted p, gene set sizes.
    pub term_padj: Signal<String>,
    pub min_size: Signal<String>,
    pub max_size: Signal<String>,
    /// The kept folder's name.
    pub keep_name: Signal<String>,
    /// The name of the one file a session is saved as (Q1220).
    pub one_file_name: Signal<String>,
    /// Why a sample is left out of a guided analysis.
    pub reason: Signal<String>,
    /// A Guide figure's options (`guided::figure_options`): the names
    /// also labelled, the axes' limits, the names above the volcano, its
    /// title, and a colour typed under Other Colour….
    pub figure_genes: Signal<String>,
    pub figure_fold: Signal<String>,
    pub figure_significance: Signal<String>,
    pub figure_padj_cutoff: Signal<String>,
    pub figure_lfc_cutoff: Signal<String>,
    pub figure_up: Signal<String>,
    pub figure_down: Signal<String>,
    pub figure_title: Signal<String>,
    pub figure_colour: Signal<String>,
    /// A Signal figure's scale, up to a number; empty is fitted.
    pub figure_scale: Signal<String>,
}

impl Inputs {
    /// Empty fields, owned by the current owner (the window's).
    pub fn new() -> Self {
        let field = || signal(String::new());
        Inputs {
            higher: field(),
            lower: field(),
            factor: field(),
            formula: field(),
            reduced: field(),
            gene: field(),
            padj: field(),
            lfc: field(),
            filter_min_count: signal("10".into()),
            filter_min_samples: signal("4".into()),
            term_padj: field(),
            min_size: field(),
            max_size: field(),
            keep_name: field(),
            one_file_name: field(),
            reason: field(),
            figure_genes: field(),
            figure_fold: field(),
            figure_significance: field(),
            figure_padj_cutoff: field(),
            figure_lfc_cutoff: field(),
            figure_up: field(),
            figure_down: field(),
            figure_title: field(),
            figure_colour: field(),
            figure_scale: field(),
        }
    }
}

impl Default for Inputs {
    fn default() -> Self {
        Self::new()
    }
}

/// The placeholders of the card's fields, as today's app gives them.
pub mod placeholder {
    pub const HIGHER: &str = "treated";
    pub const LOWER: &str = "control";
    pub const FACTOR: &str = "Name";
    pub const FORMULA: &str = "~ genotype * dose";
    pub const REDUCED: &str = "~ genotype";
    pub const GENE: &str = "Gene, like STAT1";
    pub const PADJ: &str = "0.05";
    pub const LFC: &str = "1";
    pub const TERM_PADJ: &str = "0.05";
    pub const MIN_SIZE: &str = "10";
    pub const MAX_SIZE: &str = "500";
    pub const KEEP_NAME: &str = "Folder name";
    pub const REASON: &str = "Why, for the report";
}

/// Why the user is asked to keep the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeepReason {
    /// Closing the project after making something.
    Close,
    /// Save Session….
    Save,
    /// Export… writes files, so they need a folder.
    Export,
}

/// The question "Keep the plots and steps?", showing.
#[derive(Clone)]
pub struct Keeping {
    pub reason: KeepReason,
    /// The folder the kept one goes in: the first table's at first.
    pub parent: String,
    pub busy: bool,
    pub error: Option<String>,
}

/// The session, as `app/src/quick.rs` keeps it. Its owners' fields that
/// need their modules (`links`, `sc`, `sample_edit`) are added by them.
#[derive(Clone, Default)]
pub struct Quick {
    pub record: GuideRecord,
    pub card: QuickCard,
    /// The card has been read from the session folder.
    pub card_read: bool,
    /// The tables loaded into the session, as described when loaded.
    pub tables: Vec<QuickTable>,
    /// Tables the templates made (top genes): `(R variable, made from)`.
    pub outputs: Vec<(String, String)>,
    /// The card table picked: what the card describes and plots use.
    pub shown: Option<String>,
    /// The R variable the Data Explorer shows: the picked table, or a
    /// table made from it.
    pub viewing: Option<String>,
    pub colour_by: Option<String>,
    pub de: differential::DeForm,
    pub show_differential: bool,
    /// The session the tables were loaded into.
    pub loaded_in: Option<String>,
    /// What is happening, in a few words.
    pub busy: Option<String>,
    /// The last thing that went wrong here, whatever it was of.
    pub error: Option<String>,
    /// What went wrong as the Guide's run kept its results, which `error`
    /// says too: only this makes the run a failed one (`run_failed`).
    pub run_error: Option<String>,
    pub missing_packages: Vec<String>,
    /// Why the last guided run stopped, as the daemon said it.
    pub problem: Option<sandhill_proto::QuickProblem>,
    /// What a running Python step last printed ("Checking cell quality…
    /// finding doublets in stim1"), shown in place of `busy`.
    pub progress: Option<String>,
    /// The session a guided run was sent to and its step, while it runs:
    /// that session ending means the step didn't finish
    /// (`guided::stopped`).
    pub running: Option<(String, Option<sandhill_proto::GuidedStepId>)>,
    /// The Guide's R or Python stopped; its Run starts it again
    /// (`guided::stopped`).
    pub stopped: Option<guided::stopped::Stopped>,
    /// The run waiting for the Guide's kernel to start again.
    pub rerun: Option<guided::stopped::Rerun>,
    /// The comparison last chosen in RT-qPCR's or a Western blot's Change…,
    /// until a run saves it (`guided::bench_runs`).
    pub tried: Option<sandhill_proto::ImageComparison>,
    /// What the Guide is working on now and since when (`guided::running`):
    /// the footer's time, the step list's running step and Stop.
    pub work: Option<guided::running::Work>,
    /// Stop, asked in the footer's row or sent.
    pub stop: guided::running::Stop,
    /// The step stopped with Stop, and after how long (`guided::stopped`).
    pub halted: Option<guided::stopped::Halted>,
    /// The runs that the background program carries (`guided::carried`).
    pub runs: guided::carried::Runs,
    /// How a step ended while the project was closed.
    pub back: Option<guided::carried::Back>,
    /// A counted phase of the running step, with its thin bar.
    pub phase: Option<guided::running::Phase>,
    /// The Python a Python analysis runs in (`single_cell::python`).
    pub python: single_cell::python::PythonUse,
    /// R or its kernel is missing: Welcome → R and Python sets it up.
    pub not_ready: bool,
    /// What the last plot shows.
    pub sentence: Option<String>,
    pub open: Option<Item>,
    pub inputs: Option<Inputs>,
    /// Where the last export went.
    pub exported: Option<String>,
    /// A plot or table was made, or something exported: closing asks
    /// whether to keep the session (Juanjose, 2026-11-19).
    pub made: bool,
    pub keeping: Option<Keeping>,
    /// The project is closing, or everything is being stopped: no step
    /// starts.
    pub closing: bool,
    /// The Guide's latest run, by number: one that was ended meanwhile
    /// (`guided_leave`) keeps nothing of what comes back.
    pub run_no: u64,
    /// The next table loaded was imported as a sample sheet.
    pub sheet_wanted: bool,
    /// The sample sheet, being read into the groups.
    pub sheet: SheetRead,
    /// A signed-in AI helper is ready for this session.
    pub ai_ready: bool,
    pub archive_picker: Option<ArchivePicker>,
    pub pending_counts: Option<QuickArchiveCounts>,
    /// A Guide's Explore This Table: the table's file name and the design
    /// the Guide filled in, applied once that table is read (Q1150).
    pub pending_guide: Option<(String, sandhill_proto::MeasureFacts)>,
    /// The project's guided analysis (`quick::guided`), when it has one.
    pub analysis: Option<sandhill_proto::GuidedAnalysis>,
    /// A completed step and any edits waiting for the daemon to save them.
    pub(super) guide_draft: Option<std::rc::Rc<std::cell::RefCell<sandhill_proto::GuidedAnalysis>>>,
    /// The step open in the Guide; else the first not done.
    pub step_open: Option<sandhill_proto::GuidedStepId>,
    /// The step whose additional choices are expanded in the Guide.
    pub guide_choices: Option<sandhill_proto::GuidedStepId>,
    /// Your samples' scroll view.
    pub sample_scroll: Option<ElementRef>,
    /// The report last written.
    pub report: Option<sandhill_proto::GuidedReportWritten>,
    /// A sample chosen to leave out, waiting for its reason.
    pub leaving_out: Option<String>,
    /// Explore's Find Enriched Pathways runs in this session, for their
    /// plots.
    pub enriched: Vec<QuickRequest>,
    /// The panel open below Your samples' table (`samples`).
    pub sample_edit: Option<samples::SampleEdit>,
    /// A figure saved from the Signal whose Remove is being asked in its
    /// row (`guided::signal_figures`).
    pub removing_figure: Option<String>,
    /// The typed table open in the Guide, with its grid and result
    /// (`measure`).
    pub measure: Option<(String, measure::MeasureUi)>,
    /// The figure page shown in place of a table, by name, with its
    /// picture and result (`measure::page`, phase 5).
    pub page: Option<(String, measure::page::PageUi)>,
    /// Save as One File…'s card, showing (`one_file`, Q1220, Q1221).
    pub one_file: Option<one_file::Saving>,
    /// The file the session was last saved as, said under its actions.
    pub saved_as: Option<String>,
    /// The same file opened again, its copy changed since (Q1223).
    pub again: Option<one_file::Again>,
}

#[derive(Clone)]
pub enum TableLoad {
    All,
    New,
    Relinked(String, GuidedInputRole),
}

/// Whether the groups are the sample sheet's yet. No step starts while it
/// is being read, by a Guide's Run or by an agent's card: until then they
/// are a guess from the samples' names, or what the sheet said last time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SheetRead {
    /// Counts the readings: only the last one says how it ended.
    turn: u64,
    reading: bool,
    failed: bool,
}

impl SheetRead {
    pub fn reading(&self) -> bool {
        self.reading
    }

    pub(crate) fn begins(&mut self) -> u64 {
        self.turn += 1;
        self.reading = true;
        self.turn
    }

    /// The reading of `turn` ended. `read`: whether it gave the groups;
    /// none when it had nothing to say of them.
    pub(crate) fn ends(&mut self, turn: u64, read: Option<bool>) {
        if self.turn == turn {
            self.reading = false;
            if let Some(read) = read {
                self.failed = !read;
            }
        }
    }

    /// R, Python or the connection is gone, and the reading with it.
    pub(crate) fn forget(&mut self) {
        self.turn += 1;
        self.reading = false;
    }
}

pub const SHEET_READING: &str = "Reading the sample sheet…";
/// The sample sheet can't be read, and the groups are from the names.
pub const GROUPS_GUESSED: &str = "The sample sheet can’t be read, and the groups are only a guess \
                                  from the sample names. Set them in Your samples.";

/// The table that the analysis was given as its sample sheet.
fn supplied_sheet(quick: &Quick) -> Option<&str> {
    let inputs = &quick.analysis.as_ref()?.inputs;
    let sheet = inputs
        .iter()
        .find(|i| i.role == GuidedInputRole::SampleSheet)?;
    Some(&sheet.file)
}

/// Why no comparison starts yet: the analysis has a sample sheet that
/// couldn't be read, and its groups are still the guess that the reading
/// of the counts made (`merge`). Groups that the analyst set are theirs.
pub fn groups_problem(quick: &Quick) -> Option<&'static str> {
    let known = quick.card.factors.as_ref()?;
    let guess = |table: &QuickTable| {
        let groups = &table.recognition.groups;
        !groups.is_empty()
            && known.value == [QuickFactor::from_pairs("group".into(), groups.clone())]
    };
    // With R stopped, Run starts it and reads the sheet again.
    (quick.sheet.failed
        && quick.loaded_in.is_some()
        && known.from == QuickFrom::Found
        && supplied_sheet(quick).is_some()
        && quick.tables.iter().any(guess))
    .then_some(GROUPS_GUESSED)
}

pub struct GeoSymbols {
    pub column: String,
    pub package: Option<String>,
}

/// An error in the words a person reads: what the daemon said, without the
/// client's "daemon error: " before it, so Explore a Table's stops read as
/// the Guide's do ("Missing R packages: pheatmap."). Other errors, and the
/// context added around one, are kept as `{err:#}` gives them.
pub fn plain_error(err: &anyhow::Error) -> String {
    err.chain()
        .map(
            |cause| match cause.downcast_ref::<sandhill_proto::client::ClientError>() {
                Some(sandhill_proto::client::ClientError::Remote(message)) => message.clone(),
                _ => cause.to_string(),
            },
        )
        .collect::<Vec<_>>()
        .join(": ")
}

pub fn is_table(name: &str) -> bool {
    quick_table_stem(name).is_some()
}

pub fn is_archive(name: &str) -> bool {
    quick_archive_stem(name).is_some()
}

pub fn is_excel(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("xlsx") || ext.eq_ignore_ascii_case("xls"))
}

/// An R variable for a table: its file's name (and sheet), made a plain R
/// name, numbered when taken: `de_results`, `samples_Sheet1`, `de_results_2`.
pub fn variable_name(file: &str, sheet: Option<&str>, taken: &[String]) -> String {
    variable_name_with_limit(file, sheet, taken, 48)
}

fn variable_name_with_limit(
    file: &str,
    sheet: Option<&str>,
    taken: &[String],
    limit: usize,
) -> String {
    let base = crate::panes::files::names::base_name(file);
    let stem = quick_table_stem(base)
        .unwrap_or_else(|| base.rsplit_once('.').map_or(base, |(stem, _)| stem));
    let raw = match sheet {
        Some(sheet) => format!("{stem}_{sheet}"),
        None => stem.to_string(),
    };
    let mut name: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    while name.contains("__") {
        name = name.replace("__", "_");
    }
    let mut name = name.trim_matches('_').to_string();
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        name.insert_str(0, "table_");
    }
    name.truncate(limit);
    let mut candidate = name.clone();
    let mut n = 2;
    while taken.contains(&candidate) {
        candidate = format!("{name}_{n}");
        n += 1;
    }
    candidate
}

pub fn add_differential_table(
    quick: &mut Quick,
    output: QuickDifferentialTable,
    gene_ids: Option<GeneIds>,
) {
    let mut card = card::card_table(&output.table);
    card.gene = Some(Known::found(output.gene));
    card.gene_ids = gene_ids.map(Known::found).or(card.gene_ids);
    card.labels = output.label.map(Known::found);
    card.samples = Some(Known::found(output.samples));
    card.values = Some(Known::found(QuickValues::Logged));
    card.differential = Some(output.info);
    card.question = None;
    quick.card.tables.push(card);
    quick.tables.push(output.table);
}

pub fn kind_label(kind: QuickTableKind) -> &'static str {
    match kind {
        QuickTableKind::Results => "Differential expression results",
        QuickTableKind::Counts => "Raw counts",
        QuickTableKind::Normalized => "Normalized expression",
        QuickTableKind::SampleSheet => "Sample sheet",
        QuickTableKind::Enrichment => "Enrichment results",
        QuickTableKind::Measurements => "Measurements by group",
        QuickTableKind::Unknown => "Not recognised",
    }
}

pub fn values_label(values: QuickValues) -> &'static str {
    match values {
        QuickValues::Counts => "Raw counts",
        QuickValues::Normalized => "Normalized (CPM, TPM, FPKM)",
        QuickValues::Logged => "Already on a log scale",
    }
}

pub fn ids_label(ids: GeneIds) -> &'static str {
    match ids {
        GeneIds::Ensembl => "Ensembl IDs",
        GeneIds::Symbol => "gene symbols",
        GeneIds::Entrez => "Entrez IDs",
    }
}

pub fn plot_label(plot: QuickPlot) -> &'static str {
    match plot {
        QuickPlot::Volcano => "Volcano plot",
        QuickPlot::Ma => "MA plot",
        QuickPlot::UpDown => "Genes up and down",
        QuickPlot::TopGenes => "Top genes table",
        QuickPlot::ResultsHeatmap => "Heatmap of top genes",
        QuickPlot::LibrarySizes => "Library sizes",
        QuickPlot::CountDistribution => "Count distribution",
        QuickPlot::Pca => "PCA of samples",
        QuickPlot::Correlation => "Sample correlation",
        QuickPlot::VariableHeatmap => "Heatmap of variable genes",
        QuickPlot::GeneByGroup => "One gene by group",
        QuickPlot::EnrichDot => "Dot plot of terms",
        QuickPlot::EnrichBar => "Bar plot of terms",
        QuickPlot::EnrichmentDot => "Dot plots of terms, higher and lower",
        QuickPlot::EnrichmentBar => "Bar plot of terms, higher and lower",
        QuickPlot::GseaVolcano => "GSEA volcano plot",
        QuickPlot::GseaRidge => "GSEA ridge plot",
        QuickPlot::GseaBar => "GSEA bar plot",
        QuickPlot::SignalView => "Signal",
        QuickPlot::SignalTop => "Signal at the most changed regions",
        QuickPlot::QpcrReferenceCq => "Each reference gene, by group",
        QuickPlot::QpcrStability => "How steady each reference gene is",
        QuickPlot::QpcrByGroup => "Each target, by group",
        QuickPlot::QpcrFoldChanges => "Every fold change with its interval",
        QuickPlot::BlotLoading => "The loading control in each lane",
        QuickPlot::BlotHousekeeping => "The housekeeping protein against total protein",
        QuickPlot::BlotLinear => "Each antibody against the amount loaded",
    }
}

/// What can be made from a kind of table.
pub fn plots_for(kind: QuickTableKind) -> &'static [QuickPlot] {
    match kind {
        QuickTableKind::Results => &[
            QuickPlot::Volcano,
            QuickPlot::Ma,
            QuickPlot::UpDown,
            QuickPlot::TopGenes,
            QuickPlot::ResultsHeatmap,
        ],
        QuickTableKind::Counts => &[
            QuickPlot::LibrarySizes,
            QuickPlot::Pca,
            QuickPlot::Correlation,
            QuickPlot::VariableHeatmap,
            QuickPlot::GeneByGroup,
        ],
        QuickTableKind::Normalized => &[
            QuickPlot::Pca,
            QuickPlot::Correlation,
            QuickPlot::VariableHeatmap,
            QuickPlot::GeneByGroup,
        ],
        QuickTableKind::Enrichment => &[QuickPlot::EnrichDot, QuickPlot::EnrichBar],
        // Measurements are compared, not plotted from here (Compare Groups).
        QuickTableKind::SampleSheet | QuickTableKind::Measurements | QuickTableKind::Unknown => &[],
    }
}

fn usable<T: Clone>(known: &Option<Known<T>>) -> Option<T> {
    known.as_ref().and_then(|k| k.usable().cloned())
}

pub fn factors(card: &QuickCard) -> &[QuickFactor] {
    card.factors
        .as_ref()
        .and_then(Known::usable)
        .map_or(&[], Vec::as_slice)
}

pub fn comparison<'a>(
    card: &'a QuickCard,
    table: &'a QuickCardTable,
) -> Option<&'a Known<QuickComparison>> {
    match &table.differential {
        Some(info) => info.comparison.as_ref(),
        None => card.comparison.as_ref(),
    }
}

pub fn colour_factor<'a>(
    card: &'a QuickCard,
    table: &QuickCardTable,
    chosen: Option<&str>,
) -> Option<&'a QuickFactor> {
    let samples = table.samples.as_ref()?.usable()?;
    let choices = || {
        factors(card).iter().filter(|f| {
            f.assignments
                .iter()
                .any(|(sample, _)| samples.contains(sample))
        })
    };
    choices()
        .find(|f| Some(f.name.as_str()) == chosen)
        .or_else(|| choices().next())
}

fn apply_colour(settings: &mut QuickSettings, factor: Option<&QuickFactor>) {
    if let Some(factor) = factor {
        settings.groups = factor
            .assignments
            .iter()
            .filter(|(sample, _)| settings.samples.contains(sample))
            .cloned()
            .collect();
        settings.group_levels.clone_from(&factor.levels);
        settings.group_name = Some(factor.name.clone());
    }
}

/// What a plot still needs, in plain words; empty when it can be made.
pub fn missing(table: &QuickCardTable, plot: QuickPlot, show_gene: &str) -> Vec<&'static str> {
    let mut needs = Vec::new();
    let mut need = |ok: bool, what: &'static str| {
        if !ok {
            needs.push(what);
        }
    };
    let samples = usable(&table.samples).map_or(0, |s| s.len());
    match plot {
        QuickPlot::Volcano | QuickPlot::UpDown | QuickPlot::TopGenes => {
            need(usable(&table.fc).is_some(), "the fold change column");
            need(usable(&table.padj).is_some(), "the adjusted p-value column");
        }
        QuickPlot::Ma => {
            need(usable(&table.fc).is_some(), "the fold change column");
            need(usable(&table.padj).is_some(), "the adjusted p-value column");
            need(
                usable(&table.mean).is_some(),
                "the average expression column",
            );
        }
        QuickPlot::ResultsHeatmap => {
            need(usable(&table.fc).is_some(), "the fold change column");
            need(usable(&table.padj).is_some(), "the adjusted p-value column");
            need(samples >= 2, "a value for each sample");
            need(
                usable(&table.values).is_some(),
                "what the sample values are",
            );
        }
        QuickPlot::LibrarySizes | QuickPlot::CountDistribution => {
            need(samples >= 2, "the sample columns");
            need(
                usable(&table.values) == Some(QuickValues::Counts),
                "raw counts",
            );
        }
        QuickPlot::Pca | QuickPlot::Correlation | QuickPlot::VariableHeatmap => {
            need(samples >= 2, "the sample columns");
            need(usable(&table.values).is_some(), "what the values are");
        }
        QuickPlot::GeneByGroup => {
            need(samples >= 2, "the sample columns");
            need(usable(&table.values).is_some(), "what the values are");
            need(usable(&table.gene).is_some(), "the gene column");
            need(!show_gene.trim().is_empty(), "a gene to show");
        }
        QuickPlot::EnrichDot => {
            need(usable(&table.term).is_some(), "the term column");
            need(usable(&table.padj).is_some(), "the adjusted p-value column");
            need(
                usable(&table.count).is_some() || usable(&table.ratio).is_some(),
                "the gene count or ratio column",
            );
        }
        QuickPlot::EnrichBar => {
            need(usable(&table.term).is_some(), "the term column");
            need(usable(&table.padj).is_some(), "the adjusted p-value column");
        }
        // Drawn from a Find Enriched Pathways result, not a table.
        QuickPlot::EnrichmentDot
        | QuickPlot::EnrichmentBar
        | QuickPlot::GseaVolcano
        | QuickPlot::GseaRidge
        | QuickPlot::GseaBar => need(false, "a Find Enriched Pathways result"),
        // Drawn from an ATAC-seq run's tracks, only in its Guide.
        QuickPlot::SignalView | QuickPlot::SignalTop => {
            need(false, "a Bulk ATAC-seq run's signal tracks")
        }
        // Drawn from an RT-qPCR analysis's own tables, only in its Guide.
        QuickPlot::QpcrReferenceCq
        | QuickPlot::QpcrStability
        | QuickPlot::QpcrByGroup
        | QuickPlot::QpcrFoldChanges => need(false, "an RT-qPCR analysis's tables"),
        // Drawn from a Western blot analysis's own tables, only in its Guide.
        QuickPlot::BlotLoading | QuickPlot::BlotHousekeeping | QuickPlot::BlotLinear => {
            need(false, "a Western blot analysis's tables")
        }
    }
    needs
}

/// What a template is told: the card's usable facts only.
pub fn settings(card: &QuickCard, table: &QuickCardTable, show_gene: &str) -> QuickSettings {
    let info = table.differential.as_ref();
    let expression = info
        .and_then(|i| i.expression_table.as_ref())
        .and_then(|name| card.tables.iter().find(|t| &t.name == name));
    let plotted = expression.unwrap_or(table).differential.as_ref();
    let mut settings = QuickSettings {
        gene: usable(&table.gene),
        fc: usable(&table.fc),
        padj: usable(&table.padj),
        mean: usable(&table.mean),
        mean_log: table.mean.as_ref().and_then(Known::usable).is_some() && table.mean_log,
        samples: usable(&table.samples).unwrap_or_default(),
        values: usable(&table.values),
        comparison: comparison(card, table).and_then(Known::usable).cloned(),
        expression_table: expression.map(|t| t.name.clone()),
        plot_batch: plotted.and_then(|i| i.plot_batch.clone()),
        batch_note: plotted.and_then(|i| i.batch_note.clone()),
        omnibus: info.is_some_and(|i| i.omnibus),
        cutoffs: card.cutoffs,
        term: usable(&table.term),
        count: usable(&table.count),
        ratio: usable(&table.ratio),
        show_gene: (!show_gene.trim().is_empty()).then(|| show_gene.trim().to_string()),
        label: usable(&table.labels),
        ..QuickSettings::default()
    };
    apply_colour(&mut settings, colour_factor(card, table, None));
    settings
}

/// Applies a change to the card; table facts change on `table`.
pub fn apply(card: &mut QuickCard, table: Option<&str>, edit: Edit) {
    let at = table.and_then(|name| card.tables.iter().position(|t| t.name == name));
    match edit {
        Edit::Kind(kind) => {
            if let Some(ix) = at {
                card.tables[ix].kind = Known::told(kind);
                card.tables[ix].question = None;
                // A table read in, told it is measurements by group: its
                // facts follow its cells once read (statistics phase 1).
                if kind == QuickTableKind::Measurements && card.tables[ix].measure.is_none() {
                    card.tables[ix].measure =
                        Some(sandhill_proto::MeasureFacts::new(Vec::new(), true, false));
                }
            }
        }
        Edit::Column(item, column) => {
            if let Some(ix) = at {
                let t = &mut card.tables[ix];
                let slot = match item {
                    Item::Gene => &mut t.gene,
                    Item::Fc => &mut t.fc,
                    Item::Padj => &mut t.padj,
                    Item::Mean => &mut t.mean,
                    Item::Term => &mut t.term,
                    Item::Count => &mut t.count,
                    Item::Ratio => &mut t.ratio,
                    _ => return,
                };
                if item == Item::Mean
                    && slot
                        .as_ref()
                        .is_some_and(|k| k.from == QuickFrom::Suggested)
                {
                    t.mean_log = false;
                }
                *slot = Some(Known::told(column));
            }
        }
        Edit::Values(values) => {
            if let Some(ix) = at {
                card.tables[ix].values = Some(Known::told(values));
                card.tables[ix].question = None;
            }
        }
        Edit::Organism(organism) => card.organism = organism.map(Known::told),
        Edit::Group(name, sample, group) => change_factor(card, &name, |factor| {
            factor.assignments.retain(|(s, _)| *s != sample);
            if let Some(group) = group {
                if !factor.levels.contains(&group) {
                    factor.levels.push(group.clone());
                }
                factor.assignments.push((sample, group));
            }
        }),
        Edit::SetLevels(name, levels) => change_factor(card, &name, |factor| {
            for (sample, level) in levels {
                factor.assignments.retain(|(s, _)| *s != sample);
                if let Some(level) = level {
                    if !factor.levels.contains(&level) {
                        factor.levels.push(level.clone());
                    }
                    factor.assignments.push((sample, level));
                }
            }
        }),
        Edit::AddFactor(factor) => add_factor(card, factor),
        Edit::CombineFactors(choices) => {
            if let Some(factor) = samples::combined_factor(card, &choices) {
                add_factor(card, factor);
            }
        }
        Edit::RenameFactor(old, new) => {
            if samples::available_factor_name(card, &new)
                && let Some(known) = card.factors.as_mut().filter(|k| k.usable().is_some())
                && let Some(factor) = known.value.iter_mut().find(|f| f.name == old)
            {
                factor.name = new;
                known.from = QuickFrom::Told;
            }
        }
        Edit::MoveFactor(from, to) => {
            if let Some(known) = card.factors.as_mut().filter(|k| k.usable().is_some())
                && from < known.value.len()
                && to < known.value.len()
                && from != to
            {
                let factor = known.value.remove(from);
                known.value.insert(to, factor);
                known.from = QuickFrom::Told;
            }
        }
        Edit::RemoveFactor(name) => {
            if let Some(known) = card.factors.as_mut().filter(|k| k.usable().is_some())
                && let Some(ix) = known.value.iter().position(|f| f.name == name)
            {
                known.value.remove(ix);
                known.from = QuickFrom::Told;
            }
        }
        Edit::RenameLevel(name, index, new) => {
            let mut renamed = None;
            change_factor(card, &name, |factor| {
                if let samples::LevelName::New(new) = samples::level_name(factor, index, &new)
                    && let Some(old) = factor.levels.get(index).cloned()
                {
                    factor.levels[index] = new.clone();
                    for (_, level) in &mut factor.assignments {
                        if *level == old {
                            *level = new.clone();
                        }
                    }
                    renamed = Some((old, new));
                }
            });
            // The comparison the card records follows the grouping's level.
            let grouping = factors(card).first().is_some_and(|f| f.name == name);
            if let Some((old, new)) = renamed.filter(|_| grouping)
                && let Some(known) = card.comparison.as_mut()
            {
                for level in [&mut known.value.higher, &mut known.value.lower] {
                    if *level == old {
                        *level = new.clone();
                    }
                }
            }
        }
        Edit::AddLevel(name, level) => change_factor(card, &name, |factor| {
            if !factor.levels.contains(&level) {
                factor.levels.push(level);
            }
        }),
        Edit::ReferenceLevel(name, index) => change_factor(card, &name, |factor| {
            if index < factor.levels.len() {
                factor.levels[..=index].rotate_right(1);
            }
        }),
        Edit::MoveLevel(name, from, to) => change_factor(card, &name, |factor| {
            if from < factor.levels.len() && to < factor.levels.len() {
                factor.levels.swap(from, to);
            }
        }),
        Edit::RemoveLevel(name, index) => change_factor(card, &name, |factor| {
            if let Some(level) = factor.levels.get(index)
                && !factor.assignments.iter().any(|(_, value)| value == level)
            {
                factor.levels.remove(index);
            }
        }),
        Edit::Comparison(higher, lower) => {
            let (higher, lower) = (higher.trim().to_string(), lower.trim().to_string());
            let comparison = (!higher.is_empty() && !lower.is_empty())
                .then(|| Known::told(QuickComparison { higher, lower }));
            if let Some(info) = at.and_then(|ix| card.tables[ix].differential.as_mut()) {
                info.comparison = comparison;
            } else {
                card.comparison = comparison;
            }
        }
        Edit::Cutoffs(padj, lfc) => card.cutoffs = QuickCutoffs { padj, lfc },
        Edit::Labels(column) => {
            if let Some(ix) = at {
                card.tables[ix].labels = column.map(Known::told);
            }
        }
    }
}

fn add_factor(card: &mut QuickCard, factor: QuickFactor) {
    if samples::available_factor_name(card, &factor.name) {
        let mut known = card
            .factors
            .take()
            .filter(|known| known.usable().is_some())
            .unwrap_or_else(|| Known::told(Vec::new()));
        known.value.push(factor);
        known.from = QuickFrom::Told;
        card.factors = Some(known);
    }
}

/// The run that adds gene symbols for `table`'s gene IDs (Juanjose, 2026-11-19;
/// `docs/design/gene-symbols-plan.md`): only for an Ensembl or Entrez gene
/// column and an organism with symbols. `output` is the column to write,
/// for a session reopened later.
pub fn symbols_request(
    table: &QuickCardTable,
    organism: Option<&str>,
    output: Option<String>,
) -> Option<QuickRequest> {
    let ids =
        usable(&table.gene_ids).filter(|ids| matches!(ids, GeneIds::Ensembl | GeneIds::Entrez))?;
    let organism = organism.filter(|o| sandhill_proto::symbols_package(o).is_some())?;
    Some(QuickRequest::Symbols {
        table: table.name.clone(),
        column: usable(&table.gene)?,
        ids,
        organism: organism.to_string(),
        output,
    })
}

/// Rebuilds a saved label unless the input already supplies that column.
pub fn replay_symbols_request(
    table: &QuickCardTable,
    organism: Option<&str>,
    package: Option<&str>,
    has_column: impl FnOnce(&str) -> bool,
) -> Option<QuickRequest> {
    let label = table.labels.as_ref().and_then(Known::usable)?;
    if has_column(label) {
        return None;
    }
    let organism = match package {
        Some(package) => ["human", "mouse"]
            .into_iter()
            .find(|o| sandhill_proto::symbols_package(o) == Some(package)),
        None => organism,
    };
    symbols_request(table, organism, Some(label.clone()))
}

fn change_factor(card: &mut QuickCard, name: &str, change: impl FnOnce(&mut QuickFactor)) {
    if name.is_empty() || name == "." {
        return;
    }
    let mut factors = card
        .factors
        .take()
        .filter(|k| k.usable().is_some())
        .map(|k| k.value)
        .unwrap_or_default();
    let index = factors
        .iter()
        .position(|f| f.name == name)
        .unwrap_or_else(|| {
            factors.push(QuickFactor::from_pairs(name.into(), Vec::new()));
            factors.len() - 1
        });
    change(&mut factors[index]);
    card.factors = Some(Known::told(factors));
}

/// The workbook's Read_me rows: what each table is and what the numbers
/// mean.
pub fn readme(card: &QuickCard, session: &str) -> Vec<(String, String)> {
    let mut rows = vec![(
        "Made with".to_string(),
        format!(
            "Sandhill, Explore a Table session “{session}”. steps.R in the session folder repeats it."
        ),
    )];
    match usable(&card.comparison) {
        Some(c) => rows.push((
            "Comparison".into(),
            format!(
                "{} vs {}: a positive log2 fold change means higher in {}.",
                c.higher, c.lower, c.higher
            ),
        )),
        None => rows.push((
            "Comparison".into(),
            "Not recorded: the table doesn't say which group a positive fold change is higher in."
                .into(),
        )),
    }
    rows.push((
        "Cutoffs".into(),
        format!(
            "Changed genes have an adjusted p-value below {} and a log2 fold change above {} either way.",
            card.cutoffs.padj, card.cutoffs.lfc
        ),
    ));
    for table in &card.tables {
        let from = match &table.sheet {
            Some(sheet) => format!("{} (sheet {sheet})", table.file),
            None => table.file.clone(),
        };
        let comparison = comparison(card, table)
            .and_then(Known::usable)
            .map_or_else(String::new, |c| {
                format!(" Fold change: {} vs {}.", c.higher, c.lower)
            });
        rows.push((
            table.name.clone(),
            format!("{}, from {from}.{comparison}", kind_label(table.kind.value)),
        ));
    }
    rows
}

/// The methods paragraph written beside the workbook.
pub fn methods(card: &QuickCard) -> String {
    let mut text = String::from(
        "Methods\n\nTables were read and plotted in R with Sandhill's fixed templates (ggplot2, ggrepel, pheatmap, readxl, writexl; volcano plots with PubOmixR).",
    );
    text.push_str(&format!(
        " For a single comparison, genes were counted as changed when their adjusted p-value was below {} and their absolute log2 fold change was above {}. Omnibus tests use only the adjusted p-value cutoff.",
        card.cutoffs.padj, card.cutoffs.lfc
    ));
    if let Some(c) = usable(&card.comparison) {
        text.push_str(&format!(
            " Positive log2 fold changes mean higher expression in {} than in {}.",
            c.higher, c.lower
        ));
    }
    for table in &card.tables {
        if let Some(methods) = table
            .differential
            .as_ref()
            .and_then(|info| info.methods.as_deref())
        {
            text.push_str(&format!("\n\n{}: {methods}", table.name));
            if let Some(c) = comparison(card, table).and_then(Known::usable) {
                text.push_str(&format!(
                    " The fold change shows {} vs {}.",
                    c.higher, c.lower
                ));
            }
        }
    }
    if card.tables.iter().any(|t| usable(&t.labels).is_some())
        && let Some(package) = usable(&card.organism)
            .as_deref()
            .and_then(sandhill_proto::symbols_package)
    {
        text.push_str(&format!(
            " Gene symbols were added for Ensembl or Entrez IDs with AnnotationDbi::mapIds and {package} (the first symbol when an ID has several); genes without one keep their ID."
        ));
    }
    text.push_str(
        "\n\nSample-level plots use log2(counts per million + 1) for raw counts and log2(value + 1) for unlogged normalized values; analysis tables use the method's variance-stabilized or logged values directly. Where marked, PCA and heatmaps remove the recorded batch from plotted values only. Heatmaps scale each gene to its own mean.\n\nThe exact steps are in steps.R in the session folder.\n",
    );
    text
}

/// Pickable sample sheets and their sample-name columns.
pub fn sheet_columns(quick: &Quick) -> Vec<(&QuickTable, String)> {
    let supplied = supplied_sheet(quick);
    quick
        .card
        .tables
        .iter()
        .filter(|t| {
            t.kind.usable() == Some(&QuickTableKind::SampleSheet)
                || supplied == Some(t.file.as_str())
        })
        .filter_map(|t| {
            let loaded = quick.tables.iter().find(|l| l.name == t.name)?;
            Some((loaded, sheet_key(loaded, quick)?))
        })
        .collect()
}

fn sheet_key(table: &QuickTable, quick: &Quick) -> Option<String> {
    if table.columns.len() < 2 {
        return None;
    }
    let samples: std::collections::HashSet<_> = quick
        .card
        .tables
        .iter()
        .filter_map(|t| t.samples.as_ref().and_then(Known::usable))
        .flatten()
        .chain(single_cell::input_names(quick))
        .map(String::as_str)
        .collect();
    let matched = table
        .columns
        .iter()
        .filter_map(|column| {
            let n = column
                .examples
                .iter()
                .filter(|s| samples.contains(s.as_str()))
                .count();
            (n > 0).then_some((n, &column.name))
        })
        .max_by_key(|&(n, _)| n)
        .map(|(_, name)| name.clone());
    matched
        .or_else(|| table.recognition.sample_column.clone())
        .or_else(|| Some(table.columns[0].name.clone()))
}

/// Mark an explicitly imported sheet and choose its sample-name column.
pub fn take_imported_sheet(quick: &mut Quick, new_names: &[String]) -> Option<(String, String)> {
    for name in new_names {
        let Some(loaded) = quick.tables.iter().find(|t| &t.name == name) else {
            continue;
        };
        let Some(key) = sheet_key(loaded, quick) else {
            continue;
        };
        if let Some(entry) = quick.card.tables.iter_mut().find(|t| &t.name == name) {
            entry.kind = Known::told(QuickTableKind::SampleSheet);
            entry.question = None;
        }
        return Some((name.clone(), key));
    }
    None
}

/// The R kernel a session starts: IRkernel before Ark, the newest R first.
pub fn quick_kernel(kernels: &[sandhill_proto::KernelspecInfo]) -> Option<String> {
    let key = |v: &Option<String>| -> Vec<u32> {
        v.as_deref()
            .unwrap_or("")
            .split('.')
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    };
    kernels
        .iter()
        .filter(|k| k.language.eq_ignore_ascii_case("r"))
        .max_by(|a, b| {
            let irkernel =
                |k: &sandhill_proto::KernelspecInfo| k.engine.as_deref() == Some("IRkernel");
            irkernel(a)
                .cmp(&irkernel(b))
                .then_with(|| key(&a.version).cmp(&key(&b.version)))
        })
        .map(|k| k.name.clone())
}

/// "de_results (Sandhill) 2" → "de_results".
pub fn session_name(folder: &str) -> String {
    let base = crate::panes::files::names::base_name(folder);
    match base.rfind(" (Sandhill)") {
        Some(at) => base[..at].to_string(),
        None => base.to_string(),
    }
}

fn file_safe(name: &str) -> String {
    name.chars()
        .map(|c| if c == '/' || c == ':' { '_' } else { c })
        .collect()
}

/// A fact's origin, as the card says it.
pub fn from_label(from: QuickFrom) -> &'static str {
    match from {
        QuickFrom::Found => "found in the table",
        QuickFrom::Told => "you said",
        QuickFrom::Suggested => "suggested",
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Edit, GeneIds, Item, Known, QuickCard, QuickComparison, QuickFrom, QuickPlot, QuickTable,
        QuickTableKind, apply, factors, is_archive, is_excel, is_table, merge, missing, samples,
        session_name, settings, symbols_request, variable_name,
    };
    use sandhill_proto::{
        QuickColumn, QuickColumnKind, QuickFactor, QuickRecognition, QuickRequest,
    };

    fn recognition(kind: QuickTableKind) -> QuickRecognition {
        QuickRecognition {
            kind,
            tool: None,
            gene: Some("id".into()),
            gene_ids: Some(GeneIds::Ensembl),
            organism: Some("human".into()),
            fc: Some("log2FoldChange".into()),
            padj: Some("padj".into()),
            pvalue: None,
            mean: None,
            mean_log: false,
            samples: vec![],
            values: None,
            groups: vec![],
            sample_column: None,
            term: None,
            count: None,
            ratio: None,
            dates: 0,
            question: None,
        }
    }

    fn table(name: &str, kind: QuickTableKind) -> QuickTable {
        QuickTable {
            name: name.into(),
            file: format!("{name}.csv"),
            sheet: None,
            rows: 10,
            columns: vec![QuickColumn {
                name: "id".into(),
                kind: QuickColumnKind::Text,
                missing: 0,
                distinct: 10,
                whole: false,
                min: None,
                max: None,
                examples: vec![],
                patterns: Default::default(),
            }],
            recognition: recognition(kind),
        }
    }

    #[test]
    fn variable_names_are_plain_and_unique() {
        assert_eq!(variable_name("de results.csv", None, &[]), "de_results");
        assert_eq!(
            variable_name("2024 counts.xlsx", Some("Sheet 1"), &[]),
            "table_2024_counts_Sheet_1"
        );
        assert_eq!(
            variable_name("de.csv", None, &["de".into(), "de_2".into()]),
            "de_3"
        );
    }

    #[test]
    fn a_volcano_waits_only_for_what_it_needs() {
        let mut card = QuickCard::default();
        merge(&mut card, &table("de", QuickTableKind::Results));
        let t = card.tables[0].clone();
        assert!(missing(&t, QuickPlot::Volcano, "").is_empty());
        assert_eq!(
            missing(&t, QuickPlot::Ma, ""),
            vec!["the average expression column"]
        );
        // Without a comparison, the plot is made with neutral wording.
        assert!(settings(&card, &t, "").comparison.is_none());
    }

    #[test]
    fn gene_symbols_need_ids_and_human_or_mouse_then_label_plots() {
        let mut card = QuickCard::default();
        merge(&mut card, &table("de", QuickTableKind::Results));
        let t = card.tables[0].clone();
        let Some(QuickRequest::Symbols {
            column,
            ids,
            organism,
            output,
            ..
        }) = symbols_request(&t, Some("human"), None)
        else {
            panic!("Ensembl IDs of a human table get symbols");
        };
        assert_eq!(
            (column.as_str(), ids, organism.as_str(), output),
            ("id", GeneIds::Ensembl, "human", None)
        );
        assert!(symbols_request(&t, Some("zebrafish"), None).is_none());
        assert!(symbols_request(&t, None, None).is_none());
        let mut named = t.clone();
        named.gene_ids = Some(Known::found(GeneIds::Symbol));
        assert!(symbols_request(&named, Some("human"), None).is_none());

        // Once added, plots label by the symbols and still match by ID;
        // Use IDs Instead goes back.
        apply(&mut card, Some("de"), Edit::Labels(Some("symbol".into())));
        let s = settings(&card, &card.tables[0], "");
        assert_eq!(
            (s.label.as_deref(), s.gene.as_deref()),
            (Some("symbol"), Some("id"))
        );
        apply(&mut card, Some("de"), Edit::Labels(None));
        assert!(settings(&card, &card.tables[0], "").label.is_none());
    }

    #[test]
    fn suggestions_reach_no_plot_until_accepted() {
        let mut card = QuickCard::default();
        merge(&mut card, &table("de", QuickTableKind::Results));
        card.comparison = Some(Known {
            value: QuickComparison {
                higher: "treated".into(),
                lower: "control".into(),
            },
            from: QuickFrom::Suggested,
        });
        card.tables[0].fc = Some(Known {
            value: "log2FoldChange".into(),
            from: QuickFrom::Suggested,
        });
        let t = card.tables[0].clone();
        assert_eq!(
            missing(&t, QuickPlot::Volcano, ""),
            vec!["the fold change column"]
        );
        assert!(settings(&card, &t, "").comparison.is_none());
    }

    #[test]
    fn what_the_user_says_survives_reloading() {
        let mut card = QuickCard::default();
        merge(&mut card, &table("de", QuickTableKind::Results));
        apply(&mut card, Some("de"), Edit::Column(Item::Fc, "lfc".into()));
        merge(&mut card, &table("de", QuickTableKind::Results));
        assert_eq!(card.tables.len(), 1);
        assert_eq!(card.tables[0].fc, Some(Known::told("lfc".to_string())));
        assert_eq!(card.organism, Some(Known::found("human".to_string())));
    }

    /// Q1360 A: several samples' levels at once, the new level added.
    #[test]
    fn several_samples_take_a_level_at_once() {
        let mut card = QuickCard::default();
        apply(
            &mut card,
            None,
            Edit::Group("condition".into(), "S1".into(), Some("control".into())),
        );
        apply(
            &mut card,
            None,
            Edit::SetLevels(
                "condition".into(),
                vec![
                    ("S1".into(), Some("treated".into())),
                    ("S2".into(), Some("treated".into())),
                    ("S3".into(), None),
                ],
            ),
        );
        let condition = &factors(&card)[0];
        assert_eq!(condition.levels, ["control", "treated"]);
        assert_eq!(
            condition.assignments,
            [
                ("S1".to_string(), "treated".to_string()),
                ("S2".into(), "treated".into())
            ]
        );
    }

    /// Q1362: a factor's column moved, the others in their order; the
    /// order is the card's, kept as it is saved and read again.
    #[test]
    fn a_moved_factor_keeps_the_others_order() {
        let mut card = QuickCard::default();
        for name in ["group", "treatment", "batch"] {
            apply(
                &mut card,
                None,
                Edit::Group(name.into(), "S1".into(), Some("a".into())),
            );
        }
        let names = |card: &QuickCard| -> Vec<String> {
            factors(card).iter().map(|f| f.name.clone()).collect()
        };
        apply(&mut card, None, Edit::MoveFactor(1, 0));
        assert_eq!(names(&card), ["treatment", "group", "batch"]);
        apply(&mut card, None, Edit::MoveFactor(0, 2));
        assert_eq!(names(&card), ["group", "batch", "treatment"]);
        // Out of range, or nowhere: nothing moves.
        apply(&mut card, None, Edit::MoveFactor(0, 3));
        apply(&mut card, None, Edit::MoveFactor(1, 1));
        assert_eq!(names(&card), ["group", "batch", "treatment"]);
        let saved = serde_json::to_string(&card).unwrap();
        let read: QuickCard = serde_json::from_str(&saved).unwrap();
        assert_eq!(names(&read), ["group", "batch", "treatment"]);
    }

    /// Q1361: a level renamed takes its samples with it; the reference,
    /// the order and the other levels' samples stay; an empty name, or
    /// another level's, changes nothing.
    #[test]
    fn a_renamed_level_keeps_its_samples_the_reference_and_the_order() {
        let mut card = QuickCard::default();
        for (sample, level) in [("S1", "ctrl"), ("S2", "dex"), ("S3", "dex"), ("S4", "high")] {
            apply(
                &mut card,
                None,
                Edit::Group("condition".into(), sample.into(), Some(level.into())),
            );
        }
        apply(
            &mut card,
            None,
            Edit::RenameLevel("condition".into(), 1, " dexamethasone ".into()),
        );
        let condition = &factors(&card)[0];
        assert_eq!(condition.levels, ["ctrl", "dexamethasone", "high"]);
        assert_eq!(
            condition.assignments,
            [
                ("S1".to_string(), "ctrl".to_string()),
                ("S2".into(), "dexamethasone".into()),
                ("S3".into(), "dexamethasone".into()),
                ("S4".into(), "high".into()),
            ]
        );
        let before = card.clone();
        apply(
            &mut card,
            None,
            Edit::RenameLevel("condition".into(), 0, "high".into()),
        );
        apply(
            &mut card,
            None,
            Edit::RenameLevel("condition".into(), 0, "  ".into()),
        );
        assert_eq!(card, before);
        let factor = &factors(&card)[0];
        assert_eq!(
            samples::level_name(factor, 0, ""),
            samples::LevelName::Refused("A level needs a name.".into())
        );
        assert_eq!(
            samples::level_name(factor, 0, "high"),
            samples::LevelName::Refused("condition already has a level called high.".into())
        );
        assert_eq!(
            samples::level_name(factor, 0, "ctrl"),
            samples::LevelName::Same
        );
        assert_eq!(
            samples::level_name(factor, 0, "control"),
            samples::LevelName::New("control".into())
        );
    }

    #[test]
    fn groups_change_one_sample_at_a_time() {
        let mut card = QuickCard::default();
        apply(
            &mut card,
            None,
            Edit::Group("condition".into(), "S1".into(), Some("control".into())),
        );
        apply(
            &mut card,
            None,
            Edit::Group("condition".into(), "S2".into(), Some("treated".into())),
        );
        apply(
            &mut card,
            None,
            Edit::Group("condition".into(), "S1".into(), Some("treated".into())),
        );
        apply(
            &mut card,
            None,
            Edit::Group("condition".into(), "S2".into(), None),
        );
        apply(&mut card, None, Edit::MoveLevel("condition".into(), 1, 0));
        let condition = &factors(&card)[0];
        assert_eq!(condition.levels, ["treated", "control"]);
        assert_eq!(condition.assignments, [("S1".into(), "treated".into())]);
    }

    #[test]
    fn renaming_and_removing_factors_preserve_other_assignments() {
        let mut card = QuickCard::default();
        apply(
            &mut card,
            None,
            Edit::Group("condition".into(), "S1".into(), Some("control".into())),
        );
        apply(
            &mut card,
            None,
            Edit::AddFactor(QuickFactor::from_pairs("batch".into(), Vec::new())),
        );
        apply(
            &mut card,
            None,
            Edit::RenameFactor("condition".into(), "batch".into()),
        );
        assert_eq!(factors(&card)[0].name, "condition");
        apply(
            &mut card,
            None,
            Edit::RenameFactor("condition".into(), "treatment".into()),
        );
        apply(&mut card, None, Edit::RemoveFactor("batch".into()));
        let [factor] = factors(&card) else {
            panic!("expected one factor")
        };
        assert_eq!(factor.name, "treatment");
        assert_eq!(factor.levels, ["control"]);
        assert_eq!(factor.assignments, [("S1".into(), "control".into())]);
        apply(&mut card, None, Edit::RemoveFactor("treatment".into()));
        assert!(factors(&card).is_empty());
        assert_eq!(card.factors.unwrap().from, QuickFrom::Told);
    }

    #[test]
    fn an_old_card_reads_groups_as_a_factor() {
        let card: QuickCard = serde_json::from_value(serde_json::json!({
            "tables": [],
            "groups": {"from": "told", "value": [["S1", "control"], ["S2", "treated"], ["S3", "control"]]}
        })).unwrap();
        assert_eq!(factors(&card)[0].name, "group");
        assert_eq!(factors(&card)[0].levels, ["control", "treated"]);
        let saved = serde_json::to_value(card).unwrap();
        assert!(saved.get("groups").is_none());
        assert_eq!(saved["factors"]["value"][0]["assignments"][1][0], "S2");
    }

    #[test]
    fn ready_designs_cover_one_factor_and_two_factor_questions() {
        use super::differential::{EffectChoice, Question, ready_designs};
        fn f(name: &str, levels: &[&str]) -> sandhill_proto::QuickFactor {
            sandhill_proto::QuickFactor {
                name: name.into(),
                levels: levels.iter().map(|s| (*s).into()).collect(),
                assignments: vec![],
            }
        }
        let empty = QuickCard::default();
        let condition = f("condition", &["control", "GBM", "metastasis"]);
        let one = ready_designs(&condition, None, &empty);
        assert_eq!(one.len(), 3);
        assert_eq!(one[0].title, "Compare chosen pairs");
        assert_eq!(one[1].title, "Each condition against control");
        assert_eq!(one[2].title, "Any difference among the condition levels");
        assert_eq!(one[0].effect_choice, EffectChoice::Pairs);
        assert_eq!(one[0].effects[0].label(), "GBM vs control");
        assert_eq!(one[1].effects.len(), 2);
        assert_eq!(one[2].reduced.as_deref(), Some("~ 1"));
        assert_eq!(one[2].effect_choice, EffectChoice::One);

        let genotype = f("genotype", &["WT", "KO"]);
        let dose = f("dose", &["0", "1", "10"]);
        let two = ready_designs(&genotype, Some(&dose), &empty);
        assert_eq!(two.len(), 6);
        // First and chosen by default: what "Compare genotype within each
        // dose" says (Juanjose, 2026-12-15, part 3).
        assert_eq!(two[0].formula, "~ group");
        assert!(two[0].question == Question::GenotypePerDose);
        assert_eq!(two[0].title, "KO vs WT within each dose");
        assert!(two[0].note.starts_with("Recommended start"));
        assert_eq!(two[0].effects[2].label(), "KO_10 vs WT_10");
        assert_eq!(two[1].title, "each dose against 0 within each genotype");
        assert_eq!(two[1].effects[2].label(), "KO_1 vs KO_0");
        assert_eq!(two[2].title, "KO vs WT, the same in every dose");
        assert_eq!(two[3].title, "Does KO act differently by dose?");
        assert_eq!(
            two[4].title,
            "Genes that differ by dose, in either genotype group"
        );
        assert_eq!(two[5].title, "Genes that rise or fall with dose");
        assert_eq!(two[2].formula, "~ dose + genotype");
        assert_eq!(two[3].formula, "~ genotype + dose + genotype:dose");
        assert_eq!(two[3].reduced.as_deref(), Some("~ genotype + dose"));
        assert_eq!(two[3].effect_choice, EffectChoice::One);
        assert_eq!(two[4].reduced.as_deref(), Some("~ genotype"));
        assert_eq!(two[4].effects[3].label(), "KO_10 vs KO_0");
        assert_eq!(two[5].numeric.as_deref(), Some("dose"));
        assert_eq!(two[5].formula, "~ genotype + dose");
        let binary = f("dose", &["vehicle", "drug"]);
        let two_levels = ready_designs(&genotype, Some(&binary), &empty);
        assert_eq!(two_levels.len(), 5);
        assert!(
            two_levels
                .iter()
                .find(|d| d.question == Question::Interaction)
                .unwrap()
                .reduced
                .is_none()
        );
    }

    fn pair_card(levels: &[&str]) -> QuickCard {
        let assignments: Vec<_> = levels
            .iter()
            .enumerate()
            .flat_map(|(i, level)| {
                (1..=2).map(move |rep| (format!("S{i}_{rep}"), (*level).to_string()))
            })
            .collect();
        let samples = assignments
            .iter()
            .map(|(sample, _)| sample.clone())
            .collect();
        let mut card = QuickCard {
            factors: Some(Known::told(vec![QuickFactor::from_pairs(
                "condition".into(),
                assignments,
            )])),
            ..QuickCard::default()
        };
        merge(&mut card, &table("counts", QuickTableKind::Counts));
        card.tables[0].samples = Some(Known::found(samples));
        card
    }

    #[test]
    fn two_groups_tick_only_the_pair_against_the_reference_by_default() {
        use super::differential::{DeForm, Question, ready_designs};

        let card = pair_card(&["control", "treated"]);
        let form = DeForm {
            each_by_default: true,
            ..DeForm::default()
        };
        let designs = ready_designs(&factors(&card)[0], None, &card);
        let chosen = form.ready(&designs).expect("a ready design");
        assert!(chosen.question == Question::ChosenPairs);
        assert_eq!(chosen.effects.len(), 2);
        assert_eq!(chosen.effects[0].label(), "treated vs control");
        assert_eq!(chosen.effects[1].label(), "control vs treated");
        assert!(form.pair_checked(&chosen.effects[0], 0));
        assert!(!form.pair_checked(&chosen.effects[1], 1));
        form.request(&card, &card.tables[0], "", "", &mut Vec::new())
            .expect("the default pair is ready to run");
    }

    #[test]
    fn chosen_pairs_give_one_contrast_and_results_table_per_tick() {
        use super::differential::{DeForm, Question, all_pairs};

        let card = pair_card(&["control", "GBM", "metastasis", "drug"]);
        let pairs = all_pairs(&factors(&card)[0]);
        assert_eq!(pairs.len(), 12);
        assert_eq!(pairs[0].label(), "GBM vs control");
        assert_eq!(pairs[1].label(), "metastasis vs control");
        assert_eq!(pairs[2].label(), "drug vs control");
        let other = pairs
            .iter()
            .find(|pair| pair.label() == "drug vs GBM")
            .unwrap();
        let mut form = DeForm {
            question: Some(Question::ChosenPairs),
            each_by_default: true,
            ..DeForm::default()
        };
        form.set_pair(&card, &other.contrast, true);
        assert!(form.pair_checked(&pairs[0], 0));
        form.set_pair(&card, &pairs[0].contrast, false);
        form.set_pair(&card, &pairs[1].contrast, true);

        let table = &card.tables[0];
        let mut taken = Vec::new();
        let request = form
            .request(&card, table, "", "", &mut taken)
            .expect("two pairs are ready to run");
        let QuickRequest::Differential { settings, .. } = request else {
            panic!("expected a differential request");
        };
        assert_eq!(settings.design.formula, "~ condition");
        assert_eq!(settings.outputs.len(), 2);
        assert_eq!(settings.outputs[0].contrast, pairs[1].contrast);
        assert_eq!(settings.outputs[1].contrast, other.contrast);
        assert_eq!(
            settings.outputs[0].name,
            "counts_deseq2_metastasis_vs_control"
        );
        assert_eq!(settings.outputs[1].name, "counts_deseq2_drug_vs_GBM");

        form.set_pair(&card, &pairs[1].contrast, false);
        form.set_pair(&card, &other.contrast, false);
        assert!(form.request(&card, table, "", "", &mut taken).is_none());
    }

    /// Q1361: a level renamed after its pair was chosen: the next run
    /// compares the new name, and the card's comparison follows it.
    #[test]
    fn a_renamed_level_is_what_the_next_run_compares() {
        use super::differential::{DeForm, Question, all_pairs};

        let mut card = pair_card(&["control", "GBM", "drug"]);
        card.comparison = Some(Known::told(QuickComparison {
            higher: "drug".into(),
            lower: "control".into(),
        }));
        let pairs = all_pairs(&factors(&card)[0]);
        let chosen = pairs
            .iter()
            .find(|p| p.label() == "drug vs control")
            .unwrap();
        let mut form = DeForm {
            question: Some(Question::ChosenPairs),
            each_by_default: true,
            ..DeForm::default()
        };
        form.set_pair(&card, &pairs[0].contrast, false);
        form.set_pair(&card, &chosen.contrast, true);
        apply(
            &mut card,
            None,
            Edit::RenameLevel("condition".into(), 2, "temozolomide".into()),
        );
        form.rename_level("condition", "drug", "temozolomide");
        assert_eq!(
            card.comparison
                .as_ref()
                .map(|c| (c.value.higher.as_str(), c.value.lower.as_str())),
            Some(("temozolomide", "control"))
        );
        let QuickRequest::Differential { settings, .. } = form
            .request(&card, &card.tables[0], "", "", &mut Vec::new())
            .expect("the renamed pair is ready to run")
        else {
            panic!("expected a differential request");
        };
        assert_eq!(settings.outputs.len(), 1);
        assert_eq!(settings.outputs[0].comparison.higher, "temozolomide");
        assert_eq!(settings.outputs[0].comparison.lower, "control");
    }

    /// Q1362: a guided analysis compares its first factor, not one guessed
    /// by its name; Explore a Table keeps the guess; a choice made stays,
    /// until the grouping changes.
    #[test]
    fn a_guided_analysis_compares_its_first_factor() {
        use super::differential::DeForm;

        let mut card = pair_card(&["a", "b"]);
        apply(
            &mut card,
            None,
            Edit::AddFactor(QuickFactor::from_pairs(
                "treatment".into(),
                vec![("S0_1".into(), "x".into()), ("S1_1".into(), "y".into())],
            )),
        );
        apply(
            &mut card,
            None,
            Edit::RenameFactor("condition".into(), "cell_line".into()),
        );
        let choices: Vec<&QuickFactor> = factors(&card).iter().collect();
        let first = |form: &DeForm| form.chosen(&choices).0.map(|f| f.name.clone());
        let mut form = DeForm::default();
        assert_eq!(
            first(&form).as_deref(),
            Some("treatment"),
            "Explore guesses by name"
        );
        form.by_order = true;
        assert_eq!(first(&form).as_deref(), Some("cell_line"));
        form.first = Some("treatment".into());
        assert_eq!(first(&form).as_deref(), Some("treatment"));
        form.regrouped();
        assert_eq!(first(&form).as_deref(), Some("cell_line"));
    }

    #[test]
    fn choices_and_generated_comparisons_survive_the_request_and_card() {
        use super::differential::{BatchChoice, DeForm, Question};
        use super::{Quick, add_differential_table, comparison};
        use sandhill_proto::{
            QuickDeBatch, QuickDeMethod, QuickDifferentialInfo, QuickDifferentialTable, QuickFactor,
        };

        let mut q = Quick::default();
        merge(&mut q.card, &table("counts", QuickTableKind::Counts));
        let samples: Vec<String> = ["S1", "S2", "S3", "S4"]
            .into_iter()
            .map(str::to_string)
            .collect();
        q.card.tables[0].samples = Some(Known::found(samples.clone()));
        q.card.tables[0].labels = Some(Known::told("symbol".into()));
        let f = |name: &str, values: [&str; 4]| {
            QuickFactor::from_pairs(
                name.into(),
                samples
                    .iter()
                    .cloned()
                    .zip(values.map(str::to_string))
                    .collect(),
            )
        };
        q.card.factors = Some(Known::told(vec![
            f("condition", ["control", "control", "GBM", "GBM"]),
            f("batch", ["one", "two", "one", "two"]),
        ]));
        let form = DeForm {
            method: QuickDeMethod::Limma,
            question: Some(Question::EachReference),
            batch: BatchChoice::Model,
            quality_weights: true,
            shrink: true,
            ..Default::default()
        };
        let Some(QuickRequest::Differential { settings: opts, .. }) = form.request(
            &q.card,
            &q.card.tables[0],
            "",
            "",
            &mut vec!["counts".into()],
        ) else {
            panic!("a ready design builds a request")
        };
        assert_eq!(opts.design.formula, "~ condition");
        assert_eq!(
            opts.batch,
            QuickDeBatch::Model {
                factor: "batch".into()
            }
        );
        assert!(opts.quality_weights && !opts.shrink);
        assert_eq!(opts.label.as_deref(), Some("symbol"));
        assert_eq!(opts.outputs[0].name, "counts_limma_GBM_vs_control");

        let mut result = table(&opts.outputs[0].name, QuickTableKind::Results);
        result.file = format!("results/{}.csv", result.name);
        add_differential_table(
            &mut q,
            QuickDifferentialTable {
                table: result.clone(),
                gene: "id".into(),
                label: Some("symbol".into()),
                samples,
                info: QuickDifferentialInfo {
                    comparison: Some(Known::found(opts.outputs[0].comparison.clone())),
                    expression_table: Some(opts.normalized.clone()),
                    ..Default::default()
                },
            },
            Some(GeneIds::Ensembl),
        );
        merge(&mut q.card, &result);
        let entry = q.card.tables.last().unwrap();
        assert_eq!(comparison(&q.card, entry).unwrap().value.higher, "GBM");
        assert_eq!(
            settings(&q.card, entry, "").label.as_deref(),
            Some("symbol")
        );
        assert!(missing(entry, QuickPlot::ResultsHeatmap, "").is_empty());
    }

    #[test]
    fn session_names_drop_the_folder_suffix() {
        assert_eq!(session_name("/a/de_results (Sandhill) 2"), "de_results");
        assert_eq!(session_name("/a/other"), "other");
    }

    #[test]
    fn only_tables_are_read() {
        assert!(is_table("de.CSV"));
        assert!(is_table("book.xlsx"));
        for name in [
            "sample.csv.gz",
            "sample.TSV.GZ",
            "sample.txt.gz",
            "sample.tab.gz",
        ] {
            assert!(is_table(name), "{name}");
            assert!(!is_excel(name), "{name}");
            assert_eq!(variable_name(name, None, &[]), "sample");
        }
        assert_eq!(
            variable_name("/data/my sample.CSV.GZ", None, &["my_sample".into()]),
            "my_sample_2"
        );
        assert!(!is_table("book.xlsx.gz"));
        assert!(!is_table("samples.tar.gz"));
        assert!(is_archive("samples.tar.gz"));
        assert!(!is_table("steps.R"));
        assert!(!is_table(".csv"));
    }

    /// Explore a Table's stop reads as the Guide's: the daemon's own words,
    /// with no "daemon error: " (Juanjose, 2026-12-16), and what Sandhill
    /// says around them kept.
    #[test]
    fn a_stop_says_what_the_daemon_said_without_its_prefix() {
        use anyhow::Context as _;
        use sandhill_proto::client::ClientError;
        let refused = || -> anyhow::Result<()> {
            Err(ClientError::Remote("Missing R packages: pheatmap.".into()))?
        };
        let err = refused().unwrap_err();
        assert_eq!(
            format!("{err:#}"),
            "daemon error: Missing R packages: pheatmap."
        );
        assert_eq!(super::plain_error(&err), "Missing R packages: pheatmap.");
        assert_eq!(
            crate::missing_packages::named_missing(&super::plain_error(&err)),
            ["pheatmap"]
        );
        let saving = refused().context("Saving didn't work").unwrap_err();
        assert_eq!(
            super::plain_error(&saving),
            "Saving didn't work: Missing R packages: pheatmap."
        );
        // Not the daemon's: as `{err:#}` says it.
        let closed = anyhow::Error::from(ClientError::Disconnected).context("Saving didn't work");
        assert_eq!(super::plain_error(&closed), format!("{closed:#}"));
    }

    /// Groups that the counts' reading guessed stop a comparison only when
    /// the analysis's own sheet couldn't be read: not the analyst's, not
    /// the sheet's, and not with R stopped, whose next Run reads it again.
    #[test]
    fn guessed_groups_stop_a_comparison_only_after_a_failed_sheet() {
        let mut counts = table("counts", QuickTableKind::Counts);
        let pairs = |levels: [&str; 2]| {
            let samples = ["Vehicle_1", "R1881_1"].into_iter().zip(levels);
            samples
                .map(|(sample, level)| (sample.to_string(), level.to_string()))
                .collect::<Vec<_>>()
        };
        counts.recognition.groups = pairs(["Vehicle", "R1881"]);
        let mut q = super::Quick::default();
        merge(&mut q.card, &counts);
        q.tables = vec![counts];
        q.loaded_in = Some("r".into());
        q.analysis = serde_json::from_value(serde_json::json!({
            "version": 1, "kind": "bulk-rnaseq", "language": "r", "name": "LNCaP",
            "inputs": [{"role": "sample-sheet", "file": "data/samples.csv", "sha256": "",
                        "source": "samples.csv"}],
            "steps": [],
        }))
        .unwrap();
        let problem = super::groups_problem;
        assert_eq!(problem(&q), None);
        let turn = q.sheet.begins();
        assert!(q.sheet.reading());
        q.sheet.ends(turn, Some(false));
        assert!(!q.sheet.reading());
        assert_eq!(problem(&q), Some(super::GROUPS_GUESSED));

        q.loaded_in = None;
        assert_eq!(problem(&q), None, "Run starts R and reads the sheet again");
        q.loaded_in = Some("r".into());
        let guess = q.card.factors.clone();
        q.card.factors = guess.clone().map(|known| Known::told(known.value));
        assert_eq!(problem(&q), None, "the analyst set them");
        let sheets = QuickFactor::from_pairs("treatment".into(), pairs(["none", "androgen"]));
        q.card.factors = Some(Known::found(vec![sheets]));
        assert_eq!(problem(&q), None, "the sheet's, from an earlier reading");
        q.card.factors = guess;
        let inputs = std::mem::take(&mut q.analysis.as_mut().unwrap().inputs);
        assert_eq!(problem(&q), None, "it has no sheet");
        q.analysis.as_mut().unwrap().inputs = inputs;

        // Of two readings only the later one says how it ended, and one
        // with nothing to say of the sheet leaves what was known.
        let first = q.sheet.begins();
        let second = q.sheet.begins();
        q.sheet.ends(first, Some(true));
        assert!(q.sheet.reading());
        q.sheet.ends(second, None);
        assert!(!q.sheet.reading() && problem(&q).is_some());
        let turn = q.sheet.begins();
        q.sheet.ends(turn, Some(true));
        assert_eq!(problem(&q), None);
    }
}
