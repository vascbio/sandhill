//! A guided analysis made by Start an Analysis (Juanjose, 2026-11-21;
//! `docs/design/guided-analysis-plan.md`, section 3): a project folder with
//! `data/` (links to the inputs), `results/`, `report.qmd`, the Explore card
//! in `.sandhill/quick.json` and this record in `.sandhill/analysis.json`.
//! The app runs the steps through [`crate::QuickRequest`]s in the project's
//! R session and records them here; the daemon makes the folder and writes
//! the report from this record.

use serde::{Deserialize, Serialize};

use crate::{GeoMatchMethod, GuidedReads, QuickPlot, QuickRequest};

/// `.sandhill/analysis.json`, relative to the project.
pub const GUIDED_RECORD: &str = ".sandhill/analysis.json";

/// The Bulk Guides' Report writes the software and versions here, at the
/// project's top: a text file, but never a table to read.
pub const REPORT_METHODS: &str = "methods.txt";

/// What `.sandhill/analysis.json` holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuidedAnalysis {
    /// 1.
    pub version: u32,
    pub kind: GuidedKind,
    #[serde(default)]
    pub language: GuidedLanguage,
    /// The name the user gave it, which is also the folder's.
    pub name: String,
    /// The linked inputs in `data/` and the generated FASTQ count table.
    pub inputs: Vec<GuidedInput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reads: Option<GuidedReads>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imaging: Option<Box<crate::GuidedImaging>>,
    /// RT-qPCR: the plates, the person's changes, targets, samples and the
    /// checks of the wells (`docs/design/western-qpcr-plan.md`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qpcr: Option<Box<crate::GuidedQpcr>>,
    /// Western blot: the pictures, membranes, lanes and bands, with the
    /// person's changes (`docs/design/western-qpcr-plan.md`, phase 3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blots: Option<Box<crate::GuidedBlots>>,
    /// The Bioconductor package that supplied symbols for downloaded GEO
    /// counts, if used. A downloaded GEO annotation is recorded in `inputs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geo_symbol_package: Option<String>,
    /// Every step of the kind, in order.
    pub steps: Vec<GuidedStep>,
    /// The report Sandhill last wrote (`report.qmd`, else `report-N.qmd`)
    /// and its SHA-256, so a report the user changed is never written over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_sha256: Option<String>,
    /// Experiment design (`docs/design/done/experiment-design-plan.md`): set
    /// when the analysis is made, so it says whether the analysis has the
    /// step. Analyses made before it have none and never get the step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub design: Option<Box<crate::GuidedDesign>>,
    /// The project's colours for every figure with options
    /// (`docs/design/figure-options-plan.md`); none: Sandhill's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub figure_colours: Option<crate::QuickColours>,
}

/// Bulk RNA-seq from reads, Experiment design first; without the step,
/// the order from `[1..]`.
const BULK_READS_DESIGN: [GuidedStepId; 9] = [
    GuidedStepId::Design,
    GuidedStepId::Reads,
    GuidedStepId::CountReads,
    GuidedStepId::ReadQuality,
    GuidedStepId::Samples,
    GuidedStepId::Quality,
    GuidedStepId::Changed,
    GuidedStepId::Pathways,
    GuidedStepId::Report,
];

/// A run of several experiments from one reads folder: counted once, then
/// Experiments makes an analysis for each; no Experiment design of its own,
/// since a plan is about one experiment (Juanjose, 2026-12-17, Q1448–Q1455;
/// `docs/design/experiment-groups-plan.md`).
const BULK_READS_EXPERIMENTS: [GuidedStepId; 4] = [
    GuidedStepId::Reads,
    GuidedStepId::CountReads,
    GuidedStepId::ReadQuality,
    GuidedStepId::Experiments,
];

/// Bulk ATAC-seq, Experiment design first (Juanjose, 2026-12-07, question
/// 845); without the step, the order from `[1..]`.
const ATAC_DESIGN: [GuidedStepId; 11] = [
    GuidedStepId::Design,
    GuidedStepId::Reads,
    GuidedStepId::FindPeaks,
    GuidedStepId::ReadQuality,
    GuidedStepId::Samples,
    GuidedStepId::Quality,
    GuidedStepId::NearbyGenes,
    GuidedStepId::Changed,
    GuidedStepId::Motifs,
    GuidedStepId::Pathways,
    GuidedStepId::Report,
];

/// ChIP-seq, CUT&RUN or CUT&Tag against a histone mark: Bulk ATAC-seq's
/// steps without Motifs (Juanjose, 2026-12-08, Q981). Experiment design
/// first; without it, the order from `[1..]`.
const CHIP_MARK_DESIGN: [GuidedStepId; 10] = [
    GuidedStepId::Design,
    GuidedStepId::Reads,
    GuidedStepId::FindPeaks,
    GuidedStepId::ReadQuality,
    GuidedStepId::Samples,
    GuidedStepId::Quality,
    GuidedStepId::NearbyGenes,
    GuidedStepId::Changed,
    GuidedStepId::Pathways,
    GuidedStepId::Report,
];

/// RT-qPCR with Experiment design first (phase 5 of
/// `docs/design/western-qpcr-plan.md`).
const QPCR_DESIGN: [GuidedStepId; 8] = [
    GuidedStepId::Design,
    GuidedStepId::Plates,
    GuidedStepId::Targets,
    GuidedStepId::Samples,
    GuidedStepId::WellChecks,
    GuidedStepId::ReferenceGenes,
    GuidedStepId::CompareGroups,
    GuidedStepId::Report,
];

/// Western blot with Experiment design first.
const BLOTS_DESIGN: [GuidedStepId; 8] = [
    GuidedStepId::Design,
    GuidedStepId::Blots,
    GuidedStepId::Lanes,
    GuidedStepId::Samples,
    GuidedStepId::Bands,
    GuidedStepId::Normalise,
    GuidedStepId::CompareGroups,
    GuidedStepId::Report,
];

/// Bulk RNA-seq from a count table, Experiment design first.
const BULK_COUNTS_DESIGN: [GuidedStepId; 6] = [
    GuidedStepId::Design,
    GuidedStepId::Samples,
    GuidedStepId::Quality,
    GuidedStepId::Changed,
    GuidedStepId::Pathways,
    GuidedStepId::Report,
];

/// Fewer changed genes or regions than this, and Motifs tests only against
/// the genome while Pathways is passed over (Juanjose, 2026-12-10, Q1232).
pub const FEW_CHANGED: u64 = 10;

impl GuidedAnalysis {
    /// Whether the analysis has the Experiment design step: a run of
    /// several experiments has none.
    pub fn has_design(&self) -> bool {
        !self.splits_experiments()
            && matches!(
                self.kind,
                GuidedKind::BulkRnaseq
                    | GuidedKind::BulkAtacseq
                    | GuidedKind::ChipCut
                    | GuidedKind::WesternBlot
                    | GuidedKind::Rtqpcr
            )
            && self.design.is_some()
    }

    /// A Bulk RNA-seq run whose reads hold several experiments: it ends at
    /// Experiments (`docs/design/experiment-groups-plan.md`).
    pub fn splits_experiments(&self) -> bool {
        self.kind == GuidedKind::BulkRnaseq
            && self
                .reads
                .as_ref()
                .is_some_and(|reads| reads.selection.has_experiments())
    }

    /// Made from a plan and still waiting for the reads: no reads chosen
    /// and no count table. Its steps are the reads' steps.
    pub fn waits_for_reads(&self) -> bool {
        !self.kind.bench()
            && self
                .design
                .as_ref()
                .is_some_and(|design| design.start == crate::DesignStart::Planned)
            && self.reads.is_none()
            && !self.inputs.iter().any(|input| input.role.is_counts())
    }

    /// A Western blot or RT-qPCR plan still waiting for the imager's
    /// pictures or the PCR machine's export (phase 5).
    pub fn waits_for_bench_data(&self) -> bool {
        self.kind.bench()
            && self
                .design
                .as_ref()
                .is_some_and(|design| design.start == crate::DesignStart::Planned)
            && self.inputs.is_empty()
    }

    /// The analysis counts reads, or will once they come.
    pub fn from_reads(&self) -> bool {
        self.reads.is_some() || self.waits_for_reads()
    }

    pub fn step_order(&self) -> &'static [GuidedStepId] {
        use GuidedStepId::*;
        let design = usize::from(!self.has_design());
        match (self.kind, self.language, self.from_reads()) {
            (GuidedKind::SampleSize, _, _) => &[Quality],
            (GuidedKind::BulkRnaseq, _, true) if self.splits_experiments() => {
                &BULK_READS_EXPERIMENTS
            }
            (GuidedKind::BulkRnaseq, _, true) => &BULK_READS_DESIGN[design..],
            (GuidedKind::BulkRnaseq, _, false) => &BULK_COUNTS_DESIGN[design..],
            (GuidedKind::BulkAtacseq, _, _) => &ATAC_DESIGN[design..],
            (GuidedKind::ChipCut, _, _) if !self.chip_target().motifs() => {
                &CHIP_MARK_DESIGN[design..]
            }
            (GuidedKind::ChipCut, _, _) => &ATAC_DESIGN[design..],
            (GuidedKind::Rtqpcr, _, _) => &QPCR_DESIGN[design..],
            (GuidedKind::WesternBlot, _, _) => &BLOTS_DESIGN[design..],
            (GuidedKind::SingleCell, GuidedLanguage::R, true) => &[
                Reads,
                CountReads,
                ReadQuality,
                Samples,
                Quality,
                Clusters,
                Markers,
                Names,
                Compare,
                Pathways,
                Report,
            ],
            (GuidedKind::SingleCell, GuidedLanguage::Python, true) => &[
                Reads,
                CountReads,
                ReadQuality,
                Samples,
                Quality,
                Normalise,
                Clusters,
                Markers,
                Names,
                Compare,
                Pathways,
                Report,
            ],
            _ => self.kind.steps_in(self.language),
        }
    }

    /// The steps an agent may ask the analyst to run in this analysis: its
    /// Guide's ([`GuidedKind::agent_steps`]), without those it doesn't
    /// have, as a histone mark's has no Motifs (Q981) and single-cell in R
    /// no Normalise.
    pub fn agent_steps(&self) -> Vec<GuidedStepId> {
        let order = self.step_order();
        let steps = self.kind.agent_steps().iter().copied();
        steps.filter(|step| order.contains(step)).collect()
    }

    /// Whether `next` may share `step`'s Run card: only the step right
    /// after it. A step between them is one the analyst confirms, and a
    /// run for an agent never passes over it.
    pub fn follows(&self, step: GuidedStepId, next: GuidedStepId) -> bool {
        self.step_order()
            .windows(2)
            .any(|pair| pair == [step, next])
    }

    /// Every step before `id` has run: what single-cell's steps need, each
    /// reading the cells the one before it saved.
    pub fn earlier_ran(&self, id: GuidedStepId) -> bool {
        self.steps
            .iter()
            .position(|step| step.id == id)
            .is_some_and(|at| {
                self.steps[..at]
                    .iter()
                    .all(|step| matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning))
            })
    }

    /// The step that must have run before `id` can, with the footer's
    /// words for it: the peaks Guides label regions by their nearest gene,
    /// and look for motifs and pathways in the changed ones; the Guides
    /// for the bench and the microscope compare what the analyst confirmed.
    pub fn waits_for(&self, id: GuidedStepId) -> Option<(GuidedStepId, &'static str)> {
        use GuidedStepId::*;
        const REGIONS: &str =
            "Run Nearby genes first: Find changed regions labels regions by their nearest gene.";
        const CONFIRM: &str = "Confirm Your images, Channels and Your samples first.";
        let areas = if self.measures_vessels() {
            "Save the lines in Positive areas first: the areas and vessels come from them."
        } else {
            "Save the lines in Positive areas first: the areas come from them."
        };
        let first: &[(GuidedStepId, &'static str)] = match (self.kind, id) {
            (kind, Changed) if kind.peaks() => &[(NearbyGenes, REGIONS)],
            (kind, Motifs | Pathways) if kind.peaks() => {
                &[(Changed, "Find changed regions first.")]
            }
            (GuidedKind::Rtqpcr, CompareGroups) => &[(
                ReferenceGenes,
                "Confirm Reference genes first: every target is divided by them.",
            )],
            (GuidedKind::WesternBlot, CompareGroups) => &[(
                Normalise,
                "Confirm Normalise first: the groups are compared on its values.",
            )],
            (GuidedKind::Immunofluorescence, ImageQuality) => {
                &[(Images, CONFIRM), (Channels, CONFIRM), (Samples, CONFIRM)]
            }
            (GuidedKind::Immunofluorescence, FindCells) => {
                &[(ImageQuality, "Check the images first.")]
            }
            (GuidedKind::Immunofluorescence, CompareGroups) => &[
                (
                    PositiveCells,
                    "Save the lines in Positive cells first: the shares come from them.",
                ),
                (PositiveAreas, areas),
            ],
            _ => return None,
        };
        let ran = |id| {
            self.steps.iter().any(|step| {
                step.id == id && matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning)
            })
        };
        first.iter().copied().find(|(first, _)| match first {
            // Channels says what is counted and measured: a marker without
            // a line to save is waited for by nothing.
            PositiveCells => {
                let none_counted = self.image_choices("positive_cells") == Some(0);
                !(ran(PositiveCells) || self.counts_no_cells() || none_counted && ran(CheckCells))
            }
            PositiveAreas => {
                self.image_choices("area_markers").is_some_and(|n| n > 0) && !ran(PositiveAreas)
            }
            first => !ran(*first),
        })
    }

    /// How many markers Channels chose to count or measure under `key`;
    /// none before it was saved.
    fn image_choices(&self, key: &str) -> Option<usize> {
        let channels = self.steps.iter().find(|s| s.id == GuidedStepId::Channels)?;
        Some(channels.facts[key].as_array()?.len())
    }

    /// Channels chose to measure a marker's vessels.
    fn measures_vessels(&self) -> bool {
        self.steps
            .iter()
            .find(|s| s.id == GuidedStepId::Channels)
            .and_then(|channels| channels.facts["area_markers"].as_array())
            .is_some_and(|markers| markers.iter().any(|m| m["vessels"] == true))
    }

    /// Only areas, or areas and vessels, are measured: the cell steps of an
    /// immunofluorescence analysis are skipped.
    pub fn counts_no_cells(&self) -> bool {
        self.image_choices("positive_cells") == Some(0)
            && self.image_choices("area_markers").is_some_and(|n| n > 0)
    }

    /// Why an agent's request can't run `id` now: the step it waits for,
    /// or a run that would skip or drop what the analyst decided. Asked
    /// when the request comes and again at Run.
    pub fn agent_problem(&self, id: GuidedStepId) -> Option<&'static str> {
        if self.kind == GuidedKind::Immunofluorescence && id == GuidedStepId::FindCells {
            if self.counts_no_cells() {
                return Some(if self.measures_vessels() {
                    "Find the cells is skipped here: Channels says only areas and vessels are measured."
                } else {
                    "Find the cells is skipped here: Channels says only areas are measured."
                });
            }
            let check = self.steps.iter().find(|s| s.id == GuidedStepId::CheckCells);
            if check.is_some_and(|step| {
                step.facts["corrections"]
                    .as_object()
                    .is_some_and(|fixes| !fixes.is_empty())
            }) {
                return Some(
                    "Finding the cells again would drop the analyst’s own corrections in Check the cells. They can press Run Again in Find the cells themselves.",
                );
            }
        }
        self.waits_for(id).map(|(_, words)| words)
    }

    /// `step`'s checks as the agent reads them: Image quality keeps its
    /// own beside the images, not in the step.
    pub fn checks_of(&self, step: &GuidedStep) -> Vec<GuidedCheck> {
        let quality = self
            .imaging
            .as_ref()
            .filter(|_| step.id == GuidedStepId::ImageQuality)
            .and_then(|imaging| imaging.quality.as_ref());
        let Some(quality) = quality else {
            return step.checks.clone();
        };
        quality
            .checks
            .iter()
            .filter(|check| check.status != crate::ImageCheckStatus::Later)
            .map(|check| GuidedCheck {
                outcome: match check.status {
                    crate::ImageCheckStatus::Warning => GuidedOutcome::Warning,
                    _ => GuidedOutcome::Pass,
                },
                text: check.said(!self.counts_no_cells()),
            })
            .collect()
    }

    /// How many genes or regions Find changed genes or regions found, over
    /// its comparisons (each one's gained and lost, or its omnibus test's
    /// changed), once it has run.
    pub fn changed_count(&self) -> Option<u64> {
        let step = self.steps.iter().find(|s| s.id == GuidedStepId::Changed)?;
        if !matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning) {
            return None;
        }
        let number = |row: &serde_json::Value, key: &str| {
            row[key]
                .as_u64()
                .or_else(|| row[key].as_f64().map(|n| n.round() as u64))
        };
        step.facts["comparisons"]
            .as_array()?
            .iter()
            .map(|row| {
                let counts = &row["counts"];
                number(counts, "omnibus_changed").or_else(|| {
                    Some(number(counts, "up").unwrap_or(0) + number(counts, "down").unwrap_or(0))
                })
            })
            .sum()
    }

    /// Pathways passed over in a bulk Guide (Q1232): Find changed found
    /// fewer than [`FEW_CHANGED`], and Pathways hasn't run (or is out of
    /// date) and wasn't run as GSEA, which ranks every gene instead. Its
    /// rail line, "Skipped: no changed regions" when none changed.
    pub fn pathways_skipped(&self) -> Option<&'static str> {
        if !matches!(
            self.kind,
            GuidedKind::BulkRnaseq | GuidedKind::BulkAtacseq | GuidedKind::ChipCut
        ) {
            return None;
        }
        let changed = self.changed_count()?;
        let pathways = self.steps.iter().find(|s| s.id == GuidedStepId::Pathways)?;
        let gsea = pathways.requests.iter().any(|request| {
            matches!(request, crate::QuickRequest::Enrich { settings, .. } if settings.choices.method.is_gsea())
        });
        if changed >= FEW_CHANGED
            || gsea
            || matches!(pathways.status, GuidedStatus::Done | GuidedStatus::Warning)
        {
            return None;
        }
        Some(match (self.kind.peaks(), changed) {
            (true, 0) => "Skipped: no changed regions",
            (true, _) => "Skipped: fewer than 10 changed regions",
            (false, 0) => "Skipped: no changed genes",
            (false, _) => "Skipped: fewer than 10 changed genes",
        })
    }

    /// A ChIP-seq, CUT&RUN or CUT&Tag analysis's choices, once Your reads
    /// has them.
    pub fn chip(&self) -> Option<&crate::ChipChoice> {
        self.reads.as_ref()?.atac.as_ref()?.chip.as_ref()
    }

    /// What the antibody is against: Your reads' choice, else a plan's
    /// (phase 5: a histone mark's plan has no Motifs step before its reads
    /// come); a transcription factor until chosen.
    pub fn chip_target(&self) -> crate::ChipTarget {
        self.chip()
            .map(|chip| chip.target)
            .or_else(|| self.chip_plan().map(crate::ChipPlan::target))
            .unwrap_or_default()
    }

    /// A ChIP-seq, CUT&RUN or CUT&Tag plan's own answers.
    pub fn chip_plan(&self) -> Option<&crate::ChipPlan> {
        self.design.as_ref()?.answers.as_ref()?.chip.as_ref()
    }

    /// Adds, not run, the steps of its kind that a record made by an
    /// earlier Sandhill lacks (a single-cell analysis made before Compare
    /// conditions and Pathways, 2026-11-22), keeping the kind's order.
    pub fn add_missing_steps(&mut self) {
        let mut steps = Vec::with_capacity(self.step_order().len());
        for &id in self.step_order() {
            match self.steps.iter().position(|step| step.id == id) {
                Some(at) => steps.push(self.steps.swap_remove(at)),
                None => steps.push(GuidedStep::new(id)),
            }
        }
        steps.append(&mut self.steps);
        self.steps = steps;
    }

    /// The count table made from reads that the analysis uses, when it is
    /// recorded as the `counts` input: the quick count's table or the full
    /// pipeline's, as the record names.
    pub fn reads_counts(&self) -> Option<&str> {
        let file = self.reads.as_ref()?.counts_file();
        self.inputs
            .iter()
            .any(|input| input.role.is_counts() && input.file == file)
            .then_some(file)
    }

    /// The ready or author count table downloaded for a GEO project.
    pub fn downloaded_counts(&self) -> Option<(&GuidedInput, &GuidedDownload)> {
        self.inputs.iter().find_map(|input| {
            input
                .downloaded
                .as_ref()
                .filter(|_| input.role.is_counts())
                .map(|download| (input, download))
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GuidedKind {
    SampleSize,
    /// Bulk RNA-seq from counts or FASTQ files.
    #[default]
    BulkRnaseq,
    /// Bulk ATAC-seq from FASTQ on a connected server.
    BulkAtacseq,
    /// ChIP-seq, CUT&RUN or CUT&Tag from FASTQ on a connected server: one
    /// Guide, the method chosen up front (`docs/design/chip-cut-plan.md`,
    /// Juanjose, 2026-12-08, Q973). The method, the antibody and what it is
    /// against are in Your reads' groups.
    ChipCut,
    Brightfield,
    Immunofluorescence,
    /// Single-cell RNA-seq with Seurat from Cell Ranger output (phase 3,
    /// Juanjose, 2026-11-21; `docs/design/guided-analysis-plan.md`, section 4).
    SingleCell,
    /// RT-qPCR from a real-time PCR machine's exports, on the device that
    /// holds them (Juanjose, 2026-12-08, Q1016 to Q1034;
    /// `docs/design/western-qpcr-plan.md`).
    Rtqpcr,
    /// Western blot from an imager's own pictures (phase 3,
    /// `docs/design/western-qpcr-plan.md`).
    WesternBlot,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GuidedLanguage {
    #[default]
    R,
    Python,
}

impl GuidedLanguage {
    pub const fn label(self) -> &'static str {
        match self {
            Self::R => "R",
            Self::Python => "Python",
        }
    }

    /// The saved single-cell objects produced by this language.
    pub const fn object_extension(self) -> &'static str {
        match self {
            Self::R => "rds",
            Self::Python => "h5ad",
        }
    }
}

/// The Python Sandhill tested, and the Python selected for the Guide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedPythonReadiness {
    pub pinned: GuidedPythonPin,
    pub selected: Option<GuidedPythonKernel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedPythonPin {
    pub name: String,
    pub folder: Option<String>,
    pub kernel: Option<String>,
    pub state: GuidedPythonPinState,
    pub packages: Vec<crate::PlannedPackage>,
    pub measurements: Option<GuidedPythonMeasurements>,
    /// Only the environment Sandhill made can be reinstalled by the Guide.
    #[serde(default)]
    pub can_repair: bool,
    /// The optional composition test, offered separately from the base pin.
    #[serde(default)]
    pub sccoda: GuidedScCodaState,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<GuidedPythonPinProblem>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuidedScCodaState {
    #[default]
    Unavailable,
    NotInstalled,
    Ready,
    NeedsAttention,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedPythonPinProblem {
    pub package: String,
    pub expected: String,
    /// None means the package was not found.
    pub installed: Option<String>,
    /// The conda build or native library setup, when a version alone is insufficient.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_build: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed_build: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuidedPythonPinState {
    NotMade,
    Ready,
    NeedsAttention,
    UnsupportedPlatform,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedPythonMeasurements {
    pub download_bytes: u64,
    pub installed_bytes: Option<u64>,
    pub install_seconds: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedPythonKernel {
    pub kernel: String,
    pub display_name: String,
    pub environment: Option<String>,
    pub python_version: Option<String>,
    /// All package pins match Sandhill's environment for this platform.
    pub pinned: bool,
    pub omicverse_version: Option<String>,
    pub compatibility: GuidedOmicverseCompatibility,
    /// Packages used anywhere in the Guide, as reported by Python metadata.
    pub package_versions: std::collections::BTreeMap<String, String>,
    /// Empty when the interpreter could not be inspected.
    pub missing_packages: Vec<String>,
    pub omicverse_privacy: crate::OmicversePrivacy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuidedOmicverseCompatibility {
    Tested,
    Untested,
    TooOld,
    Missing,
    /// A wrapper or another launcher whose Python could not be inspected.
    Unchecked,
}

impl GuidedKind {
    pub fn imaging(self) -> bool {
        matches!(self, Self::Brightfield | Self::Immunofluorescence)
    }
    /// Peaks from FASTQ files on a connected server through the shared
    /// nf-core runner, the steps after them in R: Bulk ATAC-seq, and
    /// ChIP-seq, CUT&RUN or CUT&Tag, which shares its Guide
    /// (`docs/design/chip-cut-plan.md`, section 10).
    pub const fn peaks(self) -> bool {
        matches!(self, Self::BulkAtacseq | Self::ChipCut)
    }

    /// The steps an agent may ask the analyst to run, in the Guide's order;
    /// each request waits for Run on Sandhill's card. Empty where the Guide
    /// takes none yet: one Guide is opened at a time (Juanjose, 2026-12-13,
    /// Q1323, Q1329, and 2026-12-22 for the two peaks Guides, RT-qPCR,
    /// Western blot, Immunofluorescence and single-cell;
    /// `docs/design/ai-guide-plan.md`). It is the longest list the Guide
    /// can have: [`GuidedAnalysis::agent_steps`] leaves out what one
    /// analysis hasn't, and is the one to read where there is an analysis.
    pub const fn agent_steps(self) -> &'static [GuidedStepId] {
        use GuidedStepId::*;
        match self {
            Self::BulkRnaseq => &[Quality, Changed, Pathways],
            Self::BulkAtacseq | Self::ChipCut => &[Quality, NearbyGenes, Changed, Motifs, Pathways],
            // The steps between these are the analyst's to confirm: which
            // well, lane, band or cell is what, and what each cluster of
            // single-cell's is called (Juanjose, 2026-12-22).
            Self::Immunofluorescence => &[ImageQuality, FindCells, CompareGroups],
            Self::Brightfield | Self::SampleSize => &[],
            Self::Rtqpcr | Self::WesternBlot => &[CompareGroups],
            Self::SingleCell => &[Quality, Normalise, Clusters, Markers, Compare, Pathways],
        }
    }

    /// An agent can ask for runs and make notebooks in this Guide.
    pub const fn agent_works(self) -> bool {
        !self.agent_steps().is_empty()
    }

    /// The server pipeline's step whose cores an agent may suggest. Start
    /// stays the analyst's (Q1325).
    pub const fn agent_cores_step(self) -> Option<GuidedStepId> {
        match self {
            Self::BulkRnaseq | Self::SingleCell => Some(GuidedStepId::CountReads),
            Self::BulkAtacseq | Self::ChipCut => Some(GuidedStepId::FindPeaks),
            _ => None,
        }
    }

    /// The words for the regions and their changes: ATAC-seq's open
    /// regions that opened or closed, ChIP-seq's peaks gained or lost
    /// (`docs/design/chip-cut-plan.md`, section 10, question 10).
    pub const fn region_words(self) -> RegionWords {
        RegionWords {
            chip: matches!(self, Self::ChipCut),
        }
    }

    /// The steps of this kind, in order.
    pub fn steps(self) -> &'static [GuidedStepId] {
        self.steps_in(GuidedLanguage::R)
    }

    /// The steps for this kind of analysis in its recorded language.
    /// Western blot or RT-qPCR: run at the bench, on This Mac.
    pub fn bench(self) -> bool {
        matches!(self, Self::WesternBlot | Self::Rtqpcr)
    }

    pub fn steps_in(self, language: GuidedLanguage) -> &'static [GuidedStepId] {
        if self == Self::SingleCell && language == GuidedLanguage::Python {
            use GuidedStepId::*;
            return &[
                Samples, Quality, Normalise, Clusters, Markers, Names, Compare, Pathways, Report,
            ];
        }
        match self {
            Self::BulkRnaseq => &[
                GuidedStepId::Samples,
                GuidedStepId::Quality,
                GuidedStepId::Changed,
                GuidedStepId::Pathways,
                GuidedStepId::Report,
            ],
            Self::Brightfield | Self::Immunofluorescence => &[
                GuidedStepId::Images,
                GuidedStepId::Channels,
                GuidedStepId::Samples,
                GuidedStepId::ImageQuality,
                GuidedStepId::FindCells,
                GuidedStepId::CheckCells,
                GuidedStepId::PositiveCells,
                GuidedStepId::PositiveAreas,
                GuidedStepId::CompareGroups,
                GuidedStepId::Report,
            ],
            Self::BulkAtacseq | Self::ChipCut => &[
                GuidedStepId::Reads,
                GuidedStepId::FindPeaks,
                GuidedStepId::ReadQuality,
                GuidedStepId::Samples,
                GuidedStepId::Quality,
                GuidedStepId::NearbyGenes,
                GuidedStepId::Changed,
                GuidedStepId::Motifs,
                GuidedStepId::Pathways,
                GuidedStepId::Report,
            ],
            Self::SingleCell => &[
                GuidedStepId::Samples,
                GuidedStepId::Quality,
                GuidedStepId::Clusters,
                GuidedStepId::Markers,
                GuidedStepId::Names,
                GuidedStepId::Compare,
                GuidedStepId::Pathways,
                GuidedStepId::Report,
            ],
            // Phase 1 builds the first four; the last three show faint.
            Self::SampleSize => &[GuidedStepId::Quality],
            Self::Rtqpcr => &[
                GuidedStepId::Plates,
                GuidedStepId::Targets,
                GuidedStepId::Samples,
                GuidedStepId::WellChecks,
                GuidedStepId::ReferenceGenes,
                GuidedStepId::CompareGroups,
                GuidedStepId::Report,
            ],
            // Phase 3 builds the first four; the last three show faint.
            Self::WesternBlot => &[
                GuidedStepId::Blots,
                GuidedStepId::Lanes,
                GuidedStepId::Samples,
                GuidedStepId::Bands,
                GuidedStepId::Normalise,
                GuidedStepId::CompareGroups,
                GuidedStepId::Report,
            ],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::BulkRnaseq => "Bulk RNA-seq",
            Self::BulkAtacseq => "Bulk ATAC-seq",
            Self::ChipCut => "ChIP-seq, CUT&RUN or CUT&Tag",
            Self::Brightfield => "Brightfield tissue · DAB",
            Self::Immunofluorescence => "Immunofluorescence images",
            Self::SingleCell => "Single-cell RNA-seq",
            Self::SampleSize => "Plan sample size",
            Self::Rtqpcr => "RT-qPCR",
            Self::WesternBlot => "Western blot",
        }
    }
}

/// An input in `data/`: linked when supplied locally, or a regular file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedInput {
    pub role: GuidedInputRole,
    /// Relative to the project: `data/<file name>`; a Cell Ranger matrix
    /// is `data/<sample>/filtered_feature_bc_matrix.h5` or the folder
    /// `data/<sample>/filtered_feature_bc_matrix`.
    pub file: String,
    /// The SHA-256 of the input; of a folder, of its files' names and bytes
    /// in name order.
    pub sha256: String,
    /// The original source when the analysis was made.
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    /// GEO provenance, including checksums before any local filtering.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downloaded: Option<GuidedDownload>,
    /// [`GuidedInputRole::CellRanger`]: the sample's name, from the folder
    /// Cell Ranger wrote (the one holding `outs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedDownload {
    pub accession: String,
    pub genome: String,
    pub date: String,
    /// The original download's checksum (empty for a set of authors' files).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authors: Option<GuidedAuthorCounts>,
}

/// Provenance of the normalized count table Sandhill made from GEO supplements.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedAuthorCounts {
    pub files: Vec<GuidedAuthorFile>,
    pub matches: Vec<GuidedAuthorMatch>,
    /// The tool whose estimated counts were rounded before use, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rounded_from: Option<String>,
    /// Whether the authors' file supplied the normalized table's gene symbols.
    pub gene_symbols: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedAuthorFile {
    pub name: String,
    pub url: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedAuthorMatch {
    /// Original column name (before GEO sample names replaced it).
    pub column: String,
    pub gsm: String,
    pub method: GeoMatchMethod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GuidedInputRole {
    Counts,
    AuthorCounts,
    SampleSheet,
    SeriesMatrix,
    GeneAnnotation,
    Fastq,
    MicroscopeImage,
    /// One sample's filtered Cell Ranger matrix (never its BAM or raw
    /// matrix).
    CellRanger,
    /// A real-time PCR machine's export, or CFX's melt peaks beside it.
    PcrExport,
    /// An imager's picture of a blot.
    BlotPicture,
}

impl GuidedInputRole {
    /// Whether this is the bulk RNA-seq table used by the Guide.
    pub fn is_counts(self) -> bool {
        matches!(self, Self::Counts | Self::AuthorCounts)
    }
}

/// The project's input links, as seen on the analysis device.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GuidedInputsStatus {
    /// Whether any input in `data/` is a link.
    pub linked: bool,
    pub missing: Vec<GuidedMissingInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedMissingInput {
    /// The input's path relative to the project.
    pub file: String,
    pub role: GuidedInputRole,
    /// Where the link last pointed.
    pub source: String,
    pub sample: Option<String>,
    /// Locate asks for a folder, not a file.
    pub directory: bool,
}

impl GuidedMissingInput {
    pub fn message(&self) -> String {
        let source = &self.source;
        match self.role {
            GuidedInputRole::Counts | GuidedInputRole::AuthorCounts => {
                format!("The count table isn't at {source} any more.")
            }
            GuidedInputRole::SampleSheet => format!("The sample sheet isn't at {source} any more."),
            GuidedInputRole::SeriesMatrix => {
                format!("The series matrix isn't at {source} any more.")
            }
            GuidedInputRole::GeneAnnotation => {
                format!("The gene annotation isn't at {source} any more.")
            }
            GuidedInputRole::MicroscopeImage => {
                format!("The image file isn't at {source} any more.")
            }
            GuidedInputRole::Fastq => format!("The read file isn't at {source} any more."),
            GuidedInputRole::PcrExport => format!("The PCR export isn't at {source} any more."),
            GuidedInputRole::BlotPicture => format!("The blot picture isn't at {source} any more."),
            GuidedInputRole::CellRanger => match &self.sample {
                Some(sample) => format!("The matrix for {sample} isn't at {source} any more."),
                None => format!("The Cell Ranger matrix isn't at {source} any more."),
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GuidedStepId {
    /// Bulk RNA-seq: the samples, library and reads, planned before
    /// sequencing (`docs/design/done/experiment-design-plan.md`).
    Design,
    Reads,
    CountReads,
    FindPeaks,
    ReadQuality,
    Images,
    Channels,
    ImageQuality,
    FindCells,
    CheckCells,
    PositiveCells,
    PositiveAreas,
    CompareGroups,
    /// Which samples belong to which group, and batches.
    Samples,
    /// Bulk: library sizes, count distribution, PCA and sample correlation;
    /// single-cell: genes, counts and % mitochondrial per cell, and the cells kept.
    Quality,
    /// Find changed genes (Explore's Find Changed Genes); for ATAC-seq,
    /// Find changed regions on the consensus region counts.
    Changed,
    Normalise,
    /// Enriched gene sets of the changed genes (Explore's Find Enriched
    /// Pathways): over-representation or GSEA. Single-cell: for every
    /// compared cell type and comparison with changed genes.
    Pathways,
    /// Single-cell: normalising, PCA, clusters and the UMAP.
    Clusters,
    /// Single-cell: each cluster's marker genes.
    Markers,
    /// Single-cell: the user's names for the clusters.
    Names,
    /// Single-cell: the conditions compared in each cell type, each
    /// sample's cells of a cell type added up (pseudobulk; Juanjose,
    /// 2026-11-22; `docs/design/pseudobulk-plan.md`).
    Compare,
    /// ATAC-seq: each consensus region's nearest gene and where it falls,
    /// with ChIPseeker (Juanjose, 2026-12-06, `docs/design/atacseq-plan.md`).
    NearbyGenes,
    /// ATAC-seq: motifs enriched in bins of changed regions, with monaLisa
    /// and JASPAR 2024.
    Motifs,
    /// `report.qmd`, and `report.html` when rendered.
    Report,
    /// RT-qPCR: the machine's exports, each plate's wells and what they hold.
    Plates,
    /// RT-qPCR: genes of interest and reference genes, and each efficiency.
    Targets,
    /// RT-qPCR: whether each sample's wells agree, the blanks and the melt.
    WellChecks,
    /// RT-qPCR: whether the reference genes are steady across the groups.
    ReferenceGenes,
    /// Western blot: the imager's pictures and what each shows.
    Blots,
    /// Western blot: the lanes and what each holds.
    Lanes,
    /// Western blot: each band's number after its background.
    Bands,
    /// A run of several experiments: one analysis made for each
    /// (`docs/design/experiment-groups-plan.md`).
    Experiments,
}

impl GuidedStepId {
    pub fn label(self) -> &'static str {
        match self {
            Self::Design => "Experiment design",
            Self::Reads => "Your reads",
            Self::CountReads => "Count the reads",
            Self::FindPeaks => "Find the peaks",
            Self::ReadQuality => "Read quality",
            Self::Images => "Your images",
            Self::Channels => "Channels",
            Self::ImageQuality => "Image quality",
            Self::FindCells => "Find the cells",
            Self::CheckCells => "Check the cells",
            Self::PositiveCells => "Positive cells",
            Self::PositiveAreas => "Positive areas",
            Self::CompareGroups => "Compare groups",
            Self::Samples => "Your samples",
            Self::Quality => "Quality check",
            Self::Normalise => "Normalise",
            Self::Changed => "Find changed genes",
            Self::Pathways => "Pathways",
            Self::Clusters => "Clusters",
            Self::Markers => "Marker genes",
            Self::Names => "Name the clusters",
            Self::Compare => "Compare conditions",
            Self::NearbyGenes => "Nearby genes",
            Self::Motifs => "Motifs",
            Self::Report => "Report",
            Self::Plates => "Your plates",
            Self::Targets => "Targets",
            Self::WellChecks => "Replicates and blanks",
            Self::ReferenceGenes => "Reference genes",
            Self::Blots => "Your blots",
            Self::Lanes => "Lanes",
            Self::Bands => "Bands",
            Self::Experiments => "Experiments",
        }
    }

    /// The step's name in an analysis of `kind`: Find changed genes is Find
    /// changed regions for ATAC-seq.
    pub fn label_in(self, kind: GuidedKind) -> &'static str {
        match (self, kind) {
            (Self::Quality, GuidedKind::SampleSize) => "Sample size",
            (Self::Changed, kind) if kind.peaks() => "Find changed regions",
            _ => self.label(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GuidedStatus {
    #[default]
    NotRun,
    Done,
    /// Done, with a warning the user should look at.
    Warning,
    /// A step before it changed since it ran.
    OutOfDate,
}

/// A figure the Guide saved, with its project-relative file in the step's outputs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedFigure {
    pub file: String,
    pub label: String,
    /// The existing Guide action for a bulk plot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plot: Option<QuickPlot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<String>,
}

/// One step as last run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuidedStep {
    pub id: GuidedStepId,
    #[serde(default)]
    pub status: GuidedStatus,
    /// The template requests the step ran, in order: the report shows
    /// them as the step's code (the Python single-cell Guide's report runs
    /// them again to draw its figures).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requests: Vec<QuickRequest>,
    /// Files the step wrote, relative to the project.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub figures: Vec<GuidedFigure>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<GuidedCheck>,
    /// What the step found, in a plain sentence made from its numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sentence: Option<String>,
    /// How it was done, for the report's methods (method, design, versions).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub methods: Option<String>,
    /// Samples left out at this step, with the user's reason.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<GuidedLeftOut>,
    /// The numbers the step's run returned (its template's `facts`), kept
    /// so the Guide can show them after the project reopens: a single-cell
    /// step's samples, cells kept, clusters and top markers.
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub facts: serde_json::Value,
    /// How long its last finished run took, in milliseconds: the Guide's
    /// footer says "last time 1m 52s" while it runs again (Juanjose,
    /// 2026-12-07, Q925). None for a step never finished in the app since,
    /// and in analyses saved before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<crate::GuideHistory>,
    /// The background program's last write of a run it carried. None in
    /// analyses from before it carried any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written: Option<GuidedWritten>,
    /// Out of date only because of choices changed on the pages. None when
    /// anything else put it out of date, and in analyses from before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub untried: Option<GuidedUntried>,
    /// Its tables came without all of their figures, which can still be
    /// drawn from them. None once anything they were made from has changed,
    /// and in analyses from before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undrawn: Option<Box<GuidedUndrawn>>,
    /// Why it is out of date, in a sentence for its page, when what it was
    /// made from was read again and is another now (Juanjose, 2026-12-26).
    /// None once it has run again, and in analyses from before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// The run that made a step's tables and ended before all of their figures
/// were there (Juanjose, 2026-12-24): what tells whether they can be drawn
/// from these tables, and what History says of the run once they are.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuidedUndrawn {
    /// The tables, by what they held.
    pub tables: std::collections::BTreeMap<String, String>,
    /// The samples' groups then, by their digest.
    pub groups: String,
    /// The steps before it that were done then.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<GuidedStepId>,
    /// How long `steps.R` was with the lines of the tables.
    pub script: u64,
    /// How long the tables took.
    pub took_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<crate::GuideAuthor>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<crate::GuideChangeRow>,
}

/// Choices that no run has used yet, and what they put out of date
/// (Juanjose, 2026-12-24, Q1812): Stop gives the step back its older
/// results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedUntried {
    /// The steps whose choices they are: itself, or some before it.
    pub of: Vec<GuidedStepId>,
    /// What the step was: done, or done with a warning.
    pub was: GuidedStatus,
}

/// What tells a step the background program wrote from an older copy of it
/// (Juanjose, 2026-12-23, `docs/design/done/guide-background-plan.md`): a window
/// that saves the whole record without having read that write doesn't put
/// the older step back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedWritten {
    /// Goes up with every write to the analysis.
    pub number: u64,
    /// The run it wrote; none when a run only put the step out of date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
}

impl GuidedStep {
    pub fn new(id: GuidedStepId) -> Self {
        Self {
            id,
            status: GuidedStatus::NotRun,
            requests: Vec::new(),
            outputs: Vec::new(),
            figures: Vec::new(),
            checks: Vec::new(),
            sentence: None,
            methods: None,
            left_out: Vec::new(),
            facts: serde_json::Value::Null,
            last_run_ms: None,
            history: Vec::new(),
            written: None,
            untried: None,
            undrawn: None,
            why: None,
        }
    }

    /// Replaces the figures and their output files, without touching other outputs.
    pub fn set_figures(&mut self, figures: Vec<GuidedFigure>) {
        self.outputs
            .retain(|file| !self.figures.iter().any(|figure| figure.file == *file));
        self.outputs
            .extend(figures.iter().map(|figure| figure.file.clone()));
        self.figures = figures;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedLeftOut {
    pub sample: String,
    pub reason: String,
}

/// A check a step made: what it found, in plain words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedCheck {
    pub outcome: GuidedOutcome,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GuidedOutcome {
    Pass,
    Warning,
    Fail,
}

/// What [`crate::Call::GuidedReport`] wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidedReportWritten {
    /// Relative to the project: `report.qmd`, or `report-2.qmd` when the
    /// user had changed `report.qmd`.
    pub file: String,
    /// `report.html` (beside `file`) when rendered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rendered: Option<String>,
    /// Bulk RNA-seq and ATAC-seq: `report-slides.pptx` once made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slides: Option<String>,
    /// Bulk RNA-seq and ATAC-seq: the scripts' folder, `scripts`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scripts: Option<String>,
    /// What wasn't made and why: no Quarto, or the slides failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Settings of [`QuickRequest::Enrich`]: enrichment of a differential
/// expression results table with PubOmixR's `runEnrichment` (Juanjose,
/// 2026-11-21; `docs/design/pubomixr-plan.md`). Over-representation tests
/// the genes higher and lower apart against every gene tested; GSEA ranks
/// every tested gene by sign(log2 fold change) × -log10(p-value).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuickEnrichSettings {
    /// The gene ID column and what its IDs are; the template maps Ensembl
    /// and Entrez IDs to symbols, which PubOmixR needs.
    pub gene: String,
    pub ids: crate::GeneIds,
    /// `human` or `mouse`.
    pub organism: String,
    pub fc: String,
    pub padj: String,
    /// The raw p-values: GSEA ranks by them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pvalue: Option<String>,
    /// Which genes count as changed, for over-representation: adjusted p
    /// below `padj` and |log2 fold change| greater than `lfc`.
    #[serde(default)]
    pub cutoffs: crate::QuickCutoffs,
    #[serde(default)]
    pub choices: QuickEnrichChoices,
    /// What the results compare, for plot titles and sentences.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comparison: Option<crate::QuickComparison>,
    /// The R variable holding `runEnrichment`'s result, also saved as
    /// `results/<object>.rds`; the Enrichment and Gsea plots draw from it.
    pub object: String,
    /// R variables (and `results/<name>.csv`): over-representation's terms
    /// of the genes higher, then lower; GSEA's one table of gene sets.
    pub tables: Vec<String>,
    /// Relative to the project until resolved by the daemon: `results`.
    pub directory: String,
    /// ATAC-seq: the rows are regions; the gene lists are the genes nearest
    /// to opened and to closed regions, run apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regions: Option<QuickEnrichRegions>,
}

/// Pathways on regions: the column of each region's place, and whether
/// only regions at promoters give their genes (question 791).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickEnrichRegions {
    pub place: String,
    #[serde(default)]
    pub promoters_only: bool,
    /// ChIP-seq: the regions are peaks, said gained and lost
    /// (`RegionWords`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chip: bool,
}

/// How enrichment runs; Find Enriched Pathways' choices, kept on the card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuickEnrichChoices {
    #[serde(default)]
    pub method: QuickEnrichMethod,
    #[serde(default)]
    pub sets: QuickGeneSets,
    /// With [`QuickGeneSets::Gmt`]: the user's GMT file of gene symbols.
    /// A file outside the project is copied into `data/` when the request
    /// runs, and recorded by its path there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gmt: Option<String>,
    /// Terms or gene sets pass with an adjusted p below this.
    #[serde(default = "default_term_padj")]
    pub term_padj: f64,
    /// Gene sets of this many genes, inclusive.
    #[serde(default = "default_min_size")]
    pub min_size: u32,
    #[serde(default = "default_max_size")]
    pub max_size: u32,
    /// Merge similar GO terms (`clusterProfiler::simplify`); only
    /// over-representation with clusterProfiler on GO.
    #[serde(default)]
    pub simplify: bool,
    /// ATAC-seq: only regions at promoters give their genes (question
    /// 791: every changed region by default). Kept here so the choice
    /// stays with the project; a request carries it in its `regions`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub promoters_only: bool,
}

fn default_term_padj() -> f64 {
    0.05
}

fn default_min_size() -> u32 {
    10
}

fn default_max_size() -> u32 {
    500
}

impl Default for QuickEnrichChoices {
    fn default() -> Self {
        Self {
            method: QuickEnrichMethod::default(),
            sets: QuickGeneSets::default(),
            gmt: None,
            term_padj: default_term_padj(),
            min_size: default_min_size(),
            max_size: default_max_size(),
            simplify: false,
            promoters_only: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickEnrichMethod {
    /// Over-representation with clusterProfiler, offline for GO.
    #[default]
    ClusterProfiler,
    /// Over-representation with g:Profiler: the gene lists go to the
    /// g:Profiler website.
    GProfiler,
    /// Gene set enrichment analysis with fgsea, seeded.
    Fgsea,
}

impl QuickEnrichMethod {
    pub const fn is_gsea(self) -> bool {
        matches!(self, Self::Fgsea)
    }
}

/// The gene sets tested.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickGeneSets {
    /// GO biological process (Juanjose, 2026-11-21: the default).
    #[default]
    GoBp,
    GoCc,
    GoMf,
    /// KEGG pathways.
    Kegg,
    Reactome,
    WikiPathways,
    Transfac,
    /// [`QuickEnrichChoices::gmt`].
    Gmt,
}

impl QuickGeneSets {
    pub const ALL: [Self; 8] = [
        Self::GoBp,
        Self::GoCc,
        Self::GoMf,
        Self::Kegg,
        Self::Reactome,
        Self::WikiPathways,
        Self::Transfac,
        Self::Gmt,
    ];

    pub const fn is_go(self) -> bool {
        matches!(self, Self::GoBp | Self::GoCc | Self::GoMf)
    }
}

/// One sample of a single-cell analysis, as the Sc requests take it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScSample {
    pub name: String,
    /// Its Cell Ranger matrix, relative to the project: a `.h5` file or a
    /// folder of `matrix.mtx`, `barcodes.tsv` and `features.tsv` (or
    /// `genes.tsv`), gzipped or not.
    pub path: String,
    /// Its condition from the sample factors, when the user gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
}

/// Which cells the quality check keeps, with scop's `RunCellQC` in each
/// sample (Juanjose, 2026-11-22; `docs/design/scop-plan.md`): outliers by
/// scop's rules, `lower_mads` median absolute deviations below or
/// `upper_mads` above the sample's median log10 counts and genes (and its
/// genes-for-counts rule, `lower_mads` below); % mitochondrial above
/// `max_mito`; doublets found with scDblFinder when `doublets`; red blood
/// cells (% hemoglobin above `max_hb`) when `remove_hb`; % ribosomal above
/// `max_ribo` only when set; and, only when the user sets them, fewest
/// genes and counts. % hemoglobin and % ribosomal are always measured and
/// shown (Juanjose, 2026-11-22). scop's own fixed 3000 counts and 1000 genes
/// are never used.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScCutoffs {
    #[serde(default = "default_lower_mads")]
    pub lower_mads: f64,
    #[serde(default = "default_upper_mads")]
    pub upper_mads: f64,
    /// Percent, 0 to 100.
    #[serde(default = "default_max_mito")]
    pub max_mito: f64,
    #[serde(default = "default_true")]
    pub doublets: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_genes: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_counts: Option<f64>,
    /// "Remove red blood cells", off at first.
    #[serde(default)]
    pub remove_hb: bool,
    /// Percent, scop's 5.
    #[serde(default = "default_max_hb")]
    pub max_hb: f64,
    /// Percent; unset, ribosomal reads are shown, never used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_ribo: Option<f64>,
}

fn default_lower_mads() -> f64 {
    2.5
}

fn default_upper_mads() -> f64 {
    5.0
}

fn default_max_mito() -> f64 {
    20.0
}

fn default_max_hb() -> f64 {
    5.0
}

impl Default for ScCutoffs {
    fn default() -> Self {
        Self {
            lower_mads: default_lower_mads(),
            upper_mads: default_upper_mads(),
            max_mito: default_max_mito(),
            doublets: true,
            min_genes: None,
            min_counts: None,
            remove_hb: false,
            max_hb: default_max_hb(),
            max_ribo: None,
        }
    }
}

/// OmicVerse's two quality rules, as offered by Change Cutoffs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScPythonQualityMode {
    #[default]
    Fixed,
    Mads,
}

/// Cutoffs for the Python Quality check. In deviation mode the minimums
/// are OmicVerse's fallback lower bounds when the calculated bounds are
/// zero or negative. Hemoglobin and ribosomal shares are measured only.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScPythonCutoffs {
    #[serde(default)]
    pub mode: ScPythonQualityMode,
    #[serde(default = "python_min_counts")]
    pub min_counts: f64,
    #[serde(default = "python_min_genes")]
    pub min_genes: f64,
    /// Percent, 0 to 100.
    #[serde(default = "default_max_mito")]
    pub max_mito: f64,
    #[serde(default = "default_true")]
    pub doublets: bool,
}

fn python_min_counts() -> f64 {
    500.
}

fn python_min_genes() -> f64 {
    250.
}

impl Default for ScPythonCutoffs {
    fn default() -> Self {
        Self {
            mode: ScPythonQualityMode::Fixed,
            min_counts: python_min_counts(),
            min_genes: python_min_genes(),
            max_mito: default_max_mito(),
            doublets: true,
        }
    }
}

pub const SC_PYTHON_FILTERED: &str = "results/sc_filtered.h5ad";
pub const SC_PYTHON_NORMALISED: &str = "results/sc_normalised.h5ad";
pub const SC_PYTHON_CLUSTERED: &str = "results/sc_clustered.h5ad";
pub const SC_PYTHON_NAMED: &str = "results/sc_named.h5ad";
pub const SC_PYTHON_MARKERS: &str = "results/sc_markers.csv";
pub const SC_CLUSTER_NAMES: &str = "results/sc_cluster_names.csv";
pub const SCSA_DATABASE: &str = "results/genesets/scsa/pySCSA_2023_v2_plus.db";

/// Species for local SCSA name suggestions. An omitted choice uses the gene symbols.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScsaSpecies {
    Human,
    Mouse,
}

/// Whether the published SCSA reference is present and matches the shipped digest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScsaDatabaseState {
    Missing,
    Ready,
    Invalid,
}

/// Review shown before the Guide can fetch the local SCSA reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScsaDownloadPlan {
    pub state: ScsaDatabaseState,
    pub what: String,
    pub reason: String,
    /// The full destination file path. Its parent is the folder shown in the review.
    pub file: String,
    pub source: String,
    pub bytes: u64,
    pub sha256: String,
    pub free_mb: Option<u64>,
    pub refused: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScPathwaySpecies {
    Human,
    Mouse,
}

/// The exact releases of the Python Guide's local reference files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScPathwayLibrary {
    #[default]
    #[serde(rename = "go_bp_2021")]
    GoBp2021,
    #[serde(rename = "go_cc_2021")]
    GoCc2021,
    #[serde(rename = "go_mf_2021")]
    GoMf2021,
    #[serde(rename = "reactome_2022")]
    Reactome2022,
    #[serde(rename = "wikipathways_human_2021")]
    WikiPathwaysHuman2021,
    #[serde(rename = "wikipathways_mouse_2019")]
    WikiPathwaysMouse2019,
    #[serde(rename = "kegg_human_2021")]
    KeggHuman2021,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScGeneSetState {
    Missing,
    Ready,
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScGeneSetSource {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScGeneSetInfo {
    pub library: ScPathwayLibrary,
    pub label: String,
    pub year: u16,
    pub native_species: ScPathwaySpecies,
    pub sources: Vec<ScGeneSetSource>,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScGeneSetDownloadPlan {
    #[serde(flatten)]
    pub info: ScGeneSetInfo,
    pub state: ScGeneSetState,
    /// Absolute destination. The file's parent is the folder in the review.
    pub file: String,
    pub reason: String,
    pub free_mb: Option<u64>,
    pub refused: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScPathwayLibraries {
    pub libraries: Vec<ScGeneSetDownloadPlan>,
    pub mouse_note: Option<String>,
}

/// The Python Guide computes PCA once, before trying clustering settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScPythonNormalisation {
    pub variable_genes: u32,
    pub dims: u32,
    pub integrate: bool,
}

impl Default for ScPythonNormalisation {
    fn default() -> Self {
        Self {
            variable_genes: 2000,
            dims: 50,
            integrate: false,
        }
    }
}

/// How the Python Guide chooses the Leiden resolution.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum ScPythonClustering {
    #[default]
    Automatic,
    Fixed {
        resolution: f64,
    },
}

/// How the clusters are found: PCA dimensions used, the clustering
/// resolution, and whether samples are joined with Harmony first.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScClusterSettings {
    #[serde(default = "default_dims")]
    pub dims: u32,
    #[serde(default = "default_resolution")]
    pub resolution: f64,
    /// Correct for Sample Differences: scop's `RunIntegration` with Harmony.
    #[serde(default)]
    pub integrate: bool,
}

fn default_dims() -> u32 {
    30
}

fn default_resolution() -> f64 {
    0.5
}

impl Default for ScClusterSettings {
    fn default() -> Self {
        Self {
            dims: default_dims(),
            resolution: default_resolution(),
            integrate: false,
        }
    }
}

/// A name for a cluster, the user's or the AI's: an AI suggestion names
/// at least two of the cluster's top marker genes behind it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScClusterName {
    pub cluster: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<String>,
}

/// How Compare conditions runs (`docs/design/pseudobulk-plan.md`, with scop
/// since `docs/design/scop-plan.md`): a sample with fewer than `min_cells`
/// cells of a cell type is left out of it; a cell type is compared when
/// every condition keeps at least 2 samples. `method` and `cutoffs` are
/// scop's `RunDEtest` choices (it has no fold-change shrinking and no limma
/// quality weights).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScCompareSettings {
    /// 10, the default of `min_cells` in muscat's `pbDS` and of
    /// `min.cells.sample` in scop's `RunDEtest`.
    #[serde(default = "default_min_cells")]
    pub min_cells: u32,
    #[serde(default)]
    pub method: crate::QuickDeMethod,
    #[serde(default)]
    pub cutoffs: crate::QuickCutoffs,
}

fn default_min_cells() -> u32 {
    10
}

fn default_true() -> bool {
    true
}

impl Default for ScCompareSettings {
    fn default() -> Self {
        Self {
            min_cells: default_min_cells(),
            method: crate::QuickDeMethod::default(),
            cutoffs: crate::QuickCutoffs::default(),
        }
    }
}

/// The Python Guide always compares sample-level counts with PyDESeq2.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScPythonCompareSettings {
    pub min_cells: u32,
    pub cutoffs: crate::QuickCutoffs,
}

impl Default for ScPythonCompareSettings {
    fn default() -> Self {
        Self {
            min_cells: default_min_cells(),
            cutoffs: crate::QuickCutoffs::default(),
        }
    }
}

/// Pathways in Python uses the cutoffs from the saved Compare conditions step.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScPythonPathwaysSettings {
    pub library: ScPathwayLibrary,
    pub method: ScEnrichMethod,
    pub term_padj: f64,
    pub min_size: u32,
    pub max_size: u32,
}

impl Default for ScPythonPathwaysSettings {
    fn default() -> Self {
        Self {
            library: ScPathwayLibrary::default(),
            method: ScEnrichMethod::default(),
            term_padj: default_term_padj(),
            min_size: default_min_size(),
            max_size: default_max_size(),
        }
    }
}

/// How single-cell Pathways runs, with scop (`docs/design/scop-plan.md`):
/// over-representation (`RunEnrichment`) of the genes higher and lower
/// apart, or GSEA (`RunGSEA`), for every compared cell type and comparison.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScPathwaysSettings {
    #[serde(default)]
    pub method: ScEnrichMethod,
    /// scop's gene set name (`PrepareDB`'s `db`): `GO_BP` (the default),
    /// `GO_CC`, `GO_MF`, `KEGG`, `Reactome`, `WikiPathway` or `TRRUST`.
    #[serde(default = "default_sc_db")]
    pub db: String,
    /// Terms pass with an adjusted p below this.
    #[serde(default = "default_term_padj")]
    pub term_padj: f64,
    #[serde(default = "default_min_size")]
    pub min_size: u32,
    #[serde(default = "default_max_size")]
    pub max_size: u32,
    /// GO only: merge similar terms.
    #[serde(default)]
    pub simplify: bool,
}

fn default_sc_db() -> String {
    "GO_BP".into()
}

impl Default for ScPathwaysSettings {
    fn default() -> Self {
        Self {
            method: ScEnrichMethod::default(),
            db: default_sc_db(),
            term_padj: default_term_padj(),
            min_size: default_min_size(),
            max_size: default_max_size(),
            simplify: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScEnrichMethod {
    /// Over-representation, `RunEnrichment`.
    #[default]
    Ora,
    /// `RunGSEA`, every tested gene ranked.
    Gsea,
}

/// The words a peaks Guide says its regions and their changes in, in one
/// place for each kind so ATAC-seq keeps its own: the regions are "open
/// regions" for ATAC-seq and "peaks" for ChIP-seq, CUT&RUN and CUT&Tag; a
/// region with more in the second group "opened" or was "gained", with
/// less "closed" or was "lost" (DiffBind's words).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RegionWords {
    pub chip: bool,
}

impl RegionWords {
    /// "opened" or "gained".
    pub const fn up(self) -> &'static str {
        if self.chip { "gained" } else { "opened" }
    }

    /// "closed" or "lost".
    pub const fn down(self) -> &'static str {
        if self.chip { "lost" } else { "closed" }
    }

    /// "Opened" or "Gained".
    pub const fn up_title(self) -> &'static str {
        if self.chip { "Gained" } else { "Opened" }
    }

    /// "Closed" or "Lost".
    pub const fn down_title(self) -> &'static str {
        if self.chip { "Lost" } else { "Closed" }
    }

    /// "open regions" or "peaks".
    pub const fn regions(self) -> &'static str {
        if self.chip { "peaks" } else { "open regions" }
    }

    /// "Open regions" or "Peaks".
    pub const fn regions_title(self) -> &'static str {
        if self.chip { "Peaks" } else { "Open regions" }
    }

    /// "more open in" or "more signal in", before a group's name.
    pub const fn more_in(self) -> &'static str {
        if self.chip {
            "more signal in"
        } else {
            "more open in"
        }
    }
}
