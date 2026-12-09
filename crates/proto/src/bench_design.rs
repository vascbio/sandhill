//! Experiment design for the bench Guides, Western blot and RT-qPCR
//! (phase 5 of `docs/design/western-qpcr-plan.md`, Q1158–Q1164): the
//! questions only these two ask, and the gel's loading order and the
//! plates' layout the daemon makes from them. The sheet goes to the bench
//! and comes back: Lanes and Your plates read these files again.

use serde::{Deserialize, Serialize};

use crate::{GuidedCheck, QpcrRole};

/// Make the Loading Order's files.
pub const LOADING_ORDER: &str = "design/loading-order.tsv";
pub const LOADING_ORDER_PDF: &str = "design/loading-order.pdf";
/// Make the Plate Layout's files.
pub const PLATE_LAYOUT: &str = "design/plate-layout.tsv";
pub const PLATE_LAYOUT_PDF: &str = "design/plate-layout.pdf";
/// The samples, groups and experiments, for Your samples.
pub const BENCH_SAMPLES: &str = "design/samples.tsv";

/// `design/loading-order.tsv`'s columns, which Lanes reads back.
pub const LOADING_ORDER_COLUMNS: [&str; 7] = [
    "gel",
    "lane",
    "holds",
    "sample",
    "group",
    "experiment",
    "load_ug",
];
/// `design/plate-layout.tsv`'s columns, which Your plates reads back.
/// `holds` is the well's role as the qPCR record names it (`sample`,
/// `ntc`, `no-rt`, `standard`); `quantity` a standard's relative amount.
pub const PLATE_LAYOUT_COLUMNS: [&str; 6] =
    ["plate", "well", "holds", "sample", "target", "quantity"];
/// `design/samples.tsv`'s columns.
pub const BENCH_SAMPLES_COLUMNS: [&str; 3] = ["sample", "group", "experiment"];

/// The dilution series of one pooled lysate, in µg (Q1158; Butler and
/// colleagues' own steps).
pub const SERIES_UG: [f64; 5] = [40.0, 20.0, 10.0, 5.0, 2.5];
/// Each sample lane's load: the middle of the series.
pub const SAMPLE_LOAD_UG: f64 = 20.0;
/// The gel's lanes offered.
pub const GEL_LANES: [u32; 4] = [10, 12, 15, 17];
/// Wells for each sample and gene, and for each blank.
pub const WELLS_EACH: u32 = 3;
/// The efficiency plate's tenfold steps of a pooled cDNA.
pub const EFFICIENCY_STEPS: u32 = 5;

/// Western blot's own answers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BlotPlan {
    /// The protein measured, as the person names it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub protein: String,
    /// A modified form (phospho…), divided by the same protein's total.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub modified: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imager: Option<BlotImager>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control: Option<BlotControl>,
    /// Lanes on one gel, the marker's included.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lanes: Option<u32>,
    /// A dilution series on the first gel: ticked at first (Q1158).
    pub series: bool,
    /// Each sample from its own experiment (cells grown and treated on
    /// another day): sample 1 of every group is experiment 1, and so on.
    pub own_experiments: bool,
}

impl Default for BlotPlan {
    fn default() -> Self {
        Self {
            protein: String::new(),
            modified: false,
            imager: None,
            control: None,
            lanes: None,
            series: true,
            own_experiments: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BlotImager {
    Film,
    Camera,
    /// A LI-COR Odyssey or a Typhoon: two colours at once.
    Fluorescence,
}

impl BlotImager {
    pub const ALL: [Self; 3] = [Self::Film, Self::Camera, Self::Fluorescence];

    pub fn label(self) -> &'static str {
        match self {
            Self::Film => "Film",
            Self::Camera => "Camera",
            Self::Fluorescence => "Fluorescence",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BlotControl {
    TotalProtein,
    Housekeeping,
    NotDecided,
}

impl BlotControl {
    pub const ALL: [Self; 3] = [Self::TotalProtein, Self::Housekeeping, Self::NotDecided];

    pub fn label(self) -> &'static str {
        match self {
            Self::TotalProtein => "Total-protein stain",
            Self::Housekeeping => "A housekeeping protein",
            Self::NotDecided => "Not decided",
        }
    }
}

/// RT-qPCR's own answers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QpcrPlan {
    /// Genes of interest, in the order typed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub genes: Vec<String>,
    /// Reference genes, in the order typed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<String>,
    /// 96 or 384 wells.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plate: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chemistry: Option<QpcrChemistry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub efficiency: Option<QpcrPlanEfficiency>,
}

impl QpcrPlan {
    /// The genes as they go on the plates: the genes of interest, then the
    /// reference genes, each once.
    pub fn targets(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for gene in self.genes.iter().chain(&self.references) {
            let gene = gene.trim();
            if !gene.is_empty() && !out.iter().any(|g| g == gene) {
                out.push(gene.to_string());
            }
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QpcrChemistry {
    /// A dye such as SYBR Green.
    Dye,
    /// Probes such as TaqMan.
    Probes,
}

impl QpcrChemistry {
    pub const ALL: [Self; 2] = [Self::Dye, Self::Probes];

    pub fn label(self) -> &'static str {
        match self {
            Self::Dye => "A dye (SYBR Green)",
            Self::Probes => "Probes (TaqMan)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QpcrPlanEfficiency {
    /// An efficiency plate in this experiment.
    Measure,
    /// Measured before: typed into Targets.
    Measured,
    NotMeasured,
}

impl QpcrPlanEfficiency {
    pub const ALL: [Self; 3] = [Self::Measure, Self::Measured, Self::NotMeasured];

    pub fn label(self) -> &'static str {
        match self {
            Self::Measure => "Measure it",
            Self::Measured => "Measured before",
            Self::NotMeasured => "Not measured",
        }
    }
}

/// Gene names as typed: split at commas, semicolons and spaces.
pub fn gene_list(typed: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for gene in typed.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        let gene = gene.trim();
        if !gene.is_empty() && !out.iter().any(|g| g == gene) {
            out.push(gene.to_string());
        }
    }
    out
}

/// What a planned lane holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PlannedHolds {
    Marker,
    Sample,
    /// A step of the dilution series: never compared.
    Series,
    Empty,
}

impl PlannedHolds {
    pub fn label(self) -> &'static str {
        match self {
            Self::Marker => "Marker",
            Self::Sample => "Sample",
            Self::Series => "Series",
            Self::Empty => "Empty",
        }
    }
}

/// One lane of the loading order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlannedLane {
    /// Counted from 1, as the lanes.
    pub gel: u32,
    pub lane: u32,
    pub holds: PlannedHolds,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sample: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub experiment: Option<u32>,
    /// µg of protein; none for the marker and empty lanes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_ug: Option<f64>,
}

/// One well of the plate layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlannedWell {
    /// Counted from 1.
    pub plate: u32,
    /// A1, as the plate is read: row letter, column number.
    pub well: String,
    pub holds: QpcrRole,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sample: String,
    pub target: String,
    /// A standard's amount, the pooled cDNA's undiluted step being 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantity: Option<f64>,
}

/// One planned plate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlannedPlate {
    pub plate: u32,
    /// 96 or 384.
    pub size: u32,
    /// The genes on it, in their rows' order.
    pub targets: Vec<String>,
    /// The efficiency plate: each gene's tenfold steps.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub efficiency: bool,
}

impl PlannedPlate {
    /// Rows and columns.
    pub fn shape(&self) -> (u32, u32) {
        plate_shape(self.size)
    }
}

/// A plate's rows and columns: 8 of 12, or 16 of 24.
pub fn plate_shape(size: u32) -> (u32, u32) {
    if size == 384 { (16, 24) } else { (8, 12) }
}

/// The gel or the plates the answers make, and what Sandhill says about
/// them. Made by the daemon with the suggestions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BenchLayout {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<PlannedLane>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plates: Vec<PlannedPlate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wells: Vec<PlannedWell>,
    /// Warnings first.
    #[serde(default)]
    pub checks: Vec<GuidedCheck>,
    /// False when the plan can't be laid out (a gene's samples don't fit
    /// one plate): the sheet waits for a change.
    pub fits: bool,
}

impl BenchLayout {
    /// The gels used.
    pub fn gels(&self) -> u32 {
        self.lanes.iter().map(|l| l.gel).max().unwrap_or(0)
    }
}
