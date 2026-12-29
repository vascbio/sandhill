//! The RT-qPCR Guide (`docs/design/western-qpcr-plan.md`, sections 10 to
//! 12; phase 1 with phase 0's changes and the answers Q1043 to Q1056): the
//! machine's exports read into one list of wells, the person's changes kept
//! apart from what was read and applied on top of it, the targets, the
//! samples, and the checks of the wells before anything is worked out.

use serde::{Deserialize, Serialize};

use crate::{GuidedCheck, ImageComparison, ImageSamples};

/// Your plates' table of every well, as read and changed.
pub const QPCR_WELLS: &str = "results/qpcr/wells.tsv";
/// Calibrating between plates (Q1161): each gene's plates tied by the
/// samples run on both.
pub const QPCR_CALIBRATION: &str = "results/qpcr/calibration.tsv";
/// Samples on both plates that disagree about the plates' difference by
/// more than this many cycles are told (Q1161).
pub const QPCR_CALIBRATION_SPREAD: f64 = 0.5;
/// Your samples' table: each sample's factors.
pub const QPCR_SAMPLE_GROUPS: &str = "results/qpcr/sample-groups.tsv";
/// Replicates and blanks: every well listed, with why.
pub const QPCR_WELL_CHECKS: &str = "results/qpcr/well-checks.tsv";
/// One row for each sample and target: its wells' mean Cq and its
/// relative expression (section 14), which Compare groups tests.
pub const QPCR_SAMPLES: &str = "results/qpcr/samples.tsv";
/// Each reference gene's mean Cq in each sample, by group (section 13).
pub const QPCR_REFERENCE_CQ: &str = "results/qpcr/reference-genes.tsv";
/// Each reference gene's mean Cq, shifts, stability (M) and use.
pub const QPCR_STABILITY: &str = "results/qpcr/stability.tsv";
/// Each target's fold change against the reference group, with its
/// interval and p-values (section 14).
pub const QPCR_FOLD_CHANGES: &str = "results/qpcr/fold-changes.tsv";

/// How an export was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QpcrLayout {
    /// Bio-Rad CFX Maestro or CFX Manager: Quantification Cq Results.
    Cfx,
    /// Applied Biosystems' Design & Analysis 1.x layout, shared by the
    /// QuantStudio 1 to 5, 6 and 7 Flex, 7500, StepOne and ViiA 7.
    AppliedBiosystems,
    /// QuantStudio Design & Analysis 2.x (QuantStudio 6 and 7 Pro).
    QuantStudio2,
    /// Roche LightCycler 480: the Cp table saved as text.
    LightCycler,
    /// The open RDML format (a zipped XML).
    Rdml,
    /// A plain table, read with the person's columns.
    Table,
}

impl QpcrLayout {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cfx => "CFX, Cq Results",
            Self::AppliedBiosystems => "Applied Biosystems, Results",
            Self::QuantStudio2 => "QuantStudio 2.x, Results",
            Self::LightCycler => "LightCycler, Cp table",
            Self::Rdml => "RDML",
            Self::Table => "A table",
        }
    }
}

/// An export found in the folder, by its name and first bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QpcrCandidate {
    /// Absolute path on the device that holds it.
    pub source: String,
    /// Relative to the folder chosen.
    pub relative: String,
    pub bytes: u64,
    pub layout: QpcrLayout,
    /// CFX's Melt Curve Peak Results beside a Cq Results file, relative to
    /// the folder: the plate's melt peaks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub melt: Option<String>,
    /// CFX's Quantification Amplification Results beside it, relative to
    /// the folder: the plate's raw curves (phase 5, Q1163).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curves: Option<String>,
}

/// One plate's raw curves as written for RDES (Q1163), or why not.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QpcrRawCurves {
    pub plate: String,
    /// `results/qpcr/raw-curves.rdes.tsv`; none: the export had no curves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub wells: usize,
    pub cycles: usize,
    /// What the values are, in the methods' words.
    pub values: String,
}

/// A file found but not read, with why in plain words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QpcrAside {
    pub file: String,
    pub reason: String,
}

/// What [`crate::Call::FindQpcr`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QpcrFound {
    pub exports: Vec<QpcrCandidate>,
    pub aside: Vec<QpcrAside>,
}

/// What a well holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QpcrRole {
    #[default]
    Sample,
    /// No template: water in place of the sample.
    Ntc,
    /// RNA that was never copied into DNA.
    NoRt,
    /// A dilution step of a standard curve, with its amount.
    Standard,
    Positive,
    Negative,
    NotUsed,
}

impl QpcrRole {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sample => "Sample",
            Self::Ntc => "NTC",
            Self::NoRt => "No-RT",
            Self::Standard => "Standard",
            Self::Positive => "Positive control",
            Self::Negative => "Negative control",
            Self::NotUsed => "Not used",
        }
    }

    /// A blank: a well that should give no Cq.
    pub fn is_blank(self) -> bool {
        matches!(self, Self::Ntc | Self::NoRt)
    }
}

/// One well, as read and then as changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QpcrWell {
    /// `A1` on a plate (never `A01`); `line 12` in a table without wells,
    /// with the target after it in a table with a Cq column for each.
    pub well: String,
    pub sample: String,
    pub target: String,
    #[serde(default)]
    pub role: QpcrRole,
    /// A standard's amount.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantity: Option<f64>,
    /// The machine's Cq, exactly as the file holds it; none when the file
    /// has no number ("Undetermined", `N/A`, `NaN`, empty, `-1`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cq: Option<f64>,
    /// What the file wrote in place of a Cq.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub no_cq: String,
    /// CFX's replicate group in Content (`Unkn-3` is 3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<u32>,
    /// Omitted on the machine.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub omitted: bool,
    /// The machine's own flags that are set (`HIGHSD`, `MTP`, `AMPNC`…).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<String>,
    /// Melt peaks in °C, in the file's order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub melt: Vec<f64>,
    /// The dye: CFX's Fluor, Applied Biosystems' Reporter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dye: Option<String>,
    /// A wide table's column whose values are separate experiments
    /// (Q1055): the experiment each value is from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub experiment: Option<String>,
}

impl QpcrWell {
    pub fn new(well: impl Into<String>) -> Self {
        Self {
            well: well.into(),
            sample: String::new(),
            target: String::new(),
            role: QpcrRole::Sample,
            quantity: None,
            cq: None,
            no_cq: String::new(),
            group: None,
            omitted: false,
            flags: Vec::new(),
            melt: Vec::new(),
            dye: None,
            experiment: None,
        }
    }
}

/// Sample names typed into Target and the well's place in its group into
/// Sample (phase 0's Kerwin files; Q1044).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QpcrSwapSeen {
    /// The Target column's names, which look like samples.
    pub names: Vec<String>,
    /// The Sample column's values (`Sample 1`, `Sample 2`…).
    pub places: Vec<String>,
    /// The plate's target guessed from the file's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_guess: Option<String>,
    /// CFX numbered a replicate group in Content for each name.
    #[serde(default)]
    pub groups_agree: bool,
}

/// A column of a plain table, as found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QpcrTableColumn {
    pub name: String,
    /// The first values, as the file shows them.
    pub first: Vec<String>,
}

/// How a plain table is laid out (phase 0's change 3).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QpcrTableLayout {
    /// One row for each well.
    #[default]
    Long,
    /// One Cq column for each target.
    PerTarget,
    /// One Cq column for each replicate.
    PerReplicate,
}

/// What a plain table's column holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QpcrColumnRole {
    Sample,
    /// Rows with the same group are one sample when the Cq columns are
    /// one sample's wells, or are told apart by experiment. Several
    /// group columns are read together (a cell line and a condition).
    Group,
    /// Which experiment a row is from: with the group, it names the
    /// sample (Kerwin's table: the condition, then experiment 1 to 5).
    Experiment,
    Well,
    Target,
    /// A well's Cq; in a wide table, a target's or a replicate's.
    Cq,
    /// What the well holds (Task, Content).
    Role,
    Quantity,
    #[default]
    NotUsed,
}

/// One column's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QpcrColumn {
    pub name: String,
    pub role: QpcrColumnRole,
    /// A Cq column of a table with one for each target: its target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

/// What a table's replicate columns are (Q1055: always asked).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QpcrReplicates {
    /// One sample's wells, measured again.
    Wells,
    /// Separate experiments: each value is a sample of its own.
    Experiments,
}

/// A table's layout and columns: Sandhill's guess, or the person's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QpcrTableAnswer {
    pub plate: String,
    pub layout: QpcrTableLayout,
    pub columns: Vec<QpcrColumn>,
    /// Q1055's answer, for one Cq column per replicate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replicates: Option<QpcrReplicates>,
    /// Confirm the Columns pressed (Q1054: a guess is confirmed).
    #[serde(default)]
    pub confirmed: bool,
}

/// A plain table, as found: its columns and Sandhill's guess.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QpcrTable {
    pub columns: Vec<QpcrTableColumn>,
    /// Lines in the file, the heading's included.
    pub lines: u32,
    /// How the text was read: "comma-separated", "an old Mac's line ends
    /// (a lone CR)", "a byte-order mark", "a comma before the decimals".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    pub guess: QpcrTableAnswer,
}

/// One plate: an export, or one sheet of a workbook holding several.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QpcrPlate {
    /// The key the person's changes use: the file, and `#sheet` when the
    /// workbook holds several plates.
    pub id: String,
    /// Relative to the project: `data/…`.
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    pub layout: QpcrLayout,
    /// 96 or 384; none for a table without wells.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u32>,
    /// The machine as the file names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub software: Option<String>,
    /// Each target's threshold as the file gives it, in the file's order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub thresholds: Vec<(String, f64)>,
    /// CFX's Melt Curve Peak Results, relative to the project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub melt_file: Option<String>,
    /// The wells as read, then the person's changes.
    pub wells: Vec<QpcrWell>,
    /// Sample and Target the wrong way round, as read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swap: Option<QpcrSwapSeen>,
    /// The file has no target column (LightCycler): its target is typed
    /// once for the plate.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub needs_target: bool,
    /// The target the file's name gives, for a plate whose target is typed
    /// once; marked Guess until typed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_guess: Option<String>,
    /// A plain table: its columns and the guess.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<QpcrTable>,
    /// A line on how the file was read, when something was unusual.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// A plate's answers: the swap, and its one target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QpcrPlateAnswer {
    pub plate: String,
    /// Swap Sample and Target (true) or Keep Them as Read (false).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swap: Option<bool>,
    /// The plate's target, typed once: after the swap, or for a file
    /// without targets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

/// A change to some wells of one plate, keyed by their place: wells of
/// another target can carry the same names as their neighbours.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QpcrWellEdit {
    pub plate: String,
    pub wells: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<QpcrRole>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantity: Option<f64>,
    /// These Wells Are Another Target… (Q1044).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub another_target: bool,
}

/// The person's changes to the plates, applied in this order: each
/// plate's swap and target, the tables' columns, then the wells.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct QpcrEdits {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plates: Vec<QpcrPlateAnswer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<QpcrTableAnswer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wells: Vec<QpcrWellEdit>,
    /// Plates set aside by the person: a spreadsheet in the folder that
    /// isn't a plate (Not a Plate).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub set_aside: Vec<String>,
    /// Calibrating between plates switched off (Q1161: on by default).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_calibration: bool,
}

/// One gene's plate tied to the first plate holding it, by the samples
/// run on both (Juanjose, 2026-12-09, Q1161; Hellemans and others 2007,
/// qBase's calibrators): their mean difference is taken off this plate's
/// wells of the gene before anything is compared, unless switched off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QpcrCalibration {
    pub target: String,
    /// The plate moved, and the first plate holding the gene.
    pub plate: String,
    pub against: String,
    /// Each sample on both, with its mean Cq on each.
    pub shared: Vec<QpcrShared>,
    /// The samples' mean difference, `plate` less `against`, in cycles.
    pub offset: f64,
    /// The widest gap between two samples' differences.
    pub spread: f64,
}

/// A well where the export and the plate layout differ.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QpcrPlanDiffers {
    pub plate: String,
    pub well: String,
    pub text: String,
}

/// A sample on two plates: its mean Cq on the first plate holding the
/// gene, and on the plate tied to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QpcrShared {
    pub sample: String,
    pub against: f64,
    pub plate: f64,
}

/// Wells that may hold another target (Q1053): a sample with more wells
/// of a target than the others, whose extra wells melt more than 1 °C
/// from the target's median.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QpcrOtherTarget {
    pub plate: String,
    pub wells: Vec<String>,
    pub sample: String,
    pub target: String,
    /// The wells' median melt peak and the target's.
    pub melt: f64,
    pub target_melt: f64,
    /// Another plate's target that melts within 1 °C of these wells.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guess: Option<String>,
}

/// A gene of interest, a reference gene, or not used.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QpcrTargetKind {
    #[default]
    Interest,
    Reference,
    NotUsed,
}

/// Where a target's efficiency comes from (Q1027).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "kebab-case")]
pub enum QpcrEfficiency {
    /// 100%: nothing measured, with a warning that stays.
    #[default]
    Assumed,
    /// Standards failed review and the person has not chosen a replacement.
    NeedsChoice,
    /// Fitted to the plates' standards.
    Standards,
    /// Typed in, with where it came from.
    Typed { percent: f64, source: String },
}

/// The fit of a target's standards: Cq against log10 of the amount.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QpcrStandardFit {
    pub slope: f64,
    pub intercept: f64,
    pub r2: f64,
    /// 100 × (10^(−1/slope) − 1), with its 95% interval; an end is none
    /// when the slope's interval reaches zero or the fit has one degree of
    /// freedom too few.
    pub efficiency: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub low: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high: Option<f64>,
    /// Wells fitted, and dilution steps.
    pub wells: u32,
    pub steps: u32,
    /// The amounts' span in powers of ten.
    pub logs: f64,
}

impl QpcrStandardFit {
    pub fn usable(&self) -> bool {
        self.slope.is_finite()
            && self.slope < 0.0
            && (90.0..=110.0).contains(&self.efficiency)
            && (0.99..=1.0).contains(&self.r2)
    }

    pub fn cautions(&self) -> Vec<String> {
        let mut notes = Vec::new();
        if self.slope >= 0.0 || !self.slope.is_finite() {
            notes.push("the slope must be negative".into());
        } else if self.efficiency >= 1e6 || !self.efficiency.is_finite() {
            notes.push("the slope is too close to zero".into());
        } else if !(90.0..=110.0).contains(&self.efficiency) {
            notes.push(format!(
                "{}% is outside 90 to 110%",
                qpcr_half_up(self.efficiency, 1)
            ));
        }
        if self.r2 < 0.99 {
            notes.push(format!("R² {} is under 0.99", qpcr_half_up(self.r2, 3)));
        }
        if self.logs < 5.0 {
            notes.push(format!(
                "the standards span {} logs, fewer than 5",
                qpcr_half_up(self.logs, 1)
            ));
        }
        match (self.low, self.high) {
            (Some(l), Some(h)) if l.is_finite() && h.is_finite() => {
                if l < 90.0 || h > 110.0 {
                    notes.push("the 95% efficiency interval extends outside 90 to 110%".into());
                }
            }
            _ => notes.push("the 95% efficiency interval is incomplete".into()),
        }
        notes
    }
}

impl QpcrTarget {
    pub fn needs_efficiency(&self) -> bool {
        self.efficiency == QpcrEfficiency::NeedsChoice
            || (self.efficiency == QpcrEfficiency::Standards
                && !self.standards.as_ref().is_some_and(QpcrStandardFit::usable))
    }
}

impl GuidedQpcr {
    pub fn efficiency_block(&self) -> Option<String> {
        let targets = self
            .targets
            .iter()
            .filter(|t| t.kind != QpcrTargetKind::NotUsed && t.needs_efficiency())
            .map(|t| {
                let detail = t.standards.as_ref().map_or_else(
                    || "no curve".into(),
                    |f| {
                        if t.efficiency == QpcrEfficiency::NeedsChoice {
                            "curve failed".into()
                        } else {
                            format!(
                                "{}%, R² {}",
                                qpcr_half_up(f.efficiency, 1),
                                qpcr_half_up(f.r2, 3)
                            )
                        }
                    },
                );
                format!("{} ({detail})", t.target)
            })
            .collect::<Vec<_>>();
        (!targets.is_empty()).then(||format!("Check efficiency for {}. In Targets, type a verified efficiency and source, choose 100%, or repeat the dilution series. Then run the comparison again.", targets.join(", ")))
    }

    pub fn efficiency_notes(&self) -> Vec<String> {
        self.targets
            .iter()
            .filter(|t| t.kind != QpcrTargetKind::NotUsed)
            .filter_map(|t| {
                let fit = t.standards.as_ref()?;
                let mut notes = fit.cautions();
                if notes.is_empty() {
                    return None;
                }
                let used = match &t.efficiency {
                    QpcrEfficiency::Assumed => "100% assumed".into(),
                    QpcrEfficiency::Typed { percent, .. } => format!("{percent}% entered"),
                    QpcrEfficiency::Standards if fit.usable() => {
                        format!("{}% from standards", qpcr_half_up(fit.efficiency, 1))
                    }
                    _ => format!(
                        "check old result before use ({}%)",
                        qpcr_half_up(fit.efficiency, 1)
                    ),
                };
                notes.insert(0, used);
                Some(format!("{}: {}.", t.target, notes.join(", ")))
            })
            .collect()
    }

    pub fn efficiency_caption(&self) -> Option<String> {
        let mut notes = Vec::new();
        let mut assumed = Vec::new();
        let mut check = Vec::new();
        for t in self
            .targets
            .iter()
            .filter(|t| t.kind != QpcrTargetKind::NotUsed)
        {
            if t.needs_efficiency() {
                notes.push(format!("{}: review old efficiency before use.", t.target));
                continue;
            }
            match t.efficiency {
                QpcrEfficiency::Assumed => assumed.push(t.target.as_str()),
                QpcrEfficiency::Typed { percent, .. } => {
                    notes.push(format!("{}: {percent}% entered.", t.target))
                }
                _ => {}
            }
            if let Some(f) = &t.standards
                && !f.cautions().is_empty()
            {
                check.push(t.target.as_str());
            }
        }
        if !assumed.is_empty() {
            notes.push(format!("100% assumed for {}.", assumed.join(", ")));
        }
        if !check.is_empty() {
            notes.push(format!("Check standard curves for {}.", check.join(", ")));
        }
        (!notes.is_empty()).then(|| format!("Efficiency: {}", notes.join(" ")))
    }
}

/// A target, as Targets shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QpcrTarget {
    pub target: String,
    pub kind: QpcrTargetKind,
    /// Still Sandhill's guess from the name.
    #[serde(default)]
    pub guessed: bool,
    pub efficiency: QpcrEfficiency,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standards: Option<QpcrStandardFit>,
    /// Sample wells and samples measured.
    pub wells: u32,
    pub samples: u32,
}

/// A target's kind and efficiency, as Targets saves them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QpcrTargetChoice {
    pub target: String,
    pub kind: QpcrTargetKind,
    pub efficiency: QpcrEfficiency,
}

/// A target as the person last answered for it, with its wells: they tell
/// it when it has another name (Juanjose, 2026-12-26).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QpcrTargetSaid {
    pub target: String,
    pub kind: QpcrTargetKind,
    pub efficiency: QpcrEfficiency,
    /// A reference gene's tick, once Reference genes' were chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticked: Option<bool>,
    /// By plate.
    pub wells: std::collections::BTreeMap<String, std::collections::BTreeSet<String>>,
}

/// A well left out, with the person's reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QpcrLeftOut {
    pub plate: String,
    pub well: String,
    pub reason: String,
}

/// A reference gene, as Reference genes shows it (section 13).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QpcrReferenceGene {
    pub gene: String,
    /// The mean of its samples' mean Cq.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mean_cq: Option<f64>,
    pub samples: u32,
    /// How far it moves between each group and the reference group when
    /// measured against the other reference genes, in cycles.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shifts: Vec<(String, f64)>,
    /// geNorm's stability M among every reference gene measured, with
    /// three or more (with two, the spread of their difference).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub m: Option<f64>,
    pub used: bool,
    /// A shift above 0.5 cycles: it answers to the treatment.
    #[serde(default)]
    pub moves: bool,
}

/// Reference genes' numbers and the genes used (Q1028).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct QpcrReferences {
    pub genes: Vec<QpcrReferenceGene>,
    /// The group the shifts are measured from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_group: Option<String>,
    /// geNorm's V n/n+1 over the steadiest genes, n from 2.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variation: Vec<(u32, f64)>,
    /// The person's ticks; none: every reference gene that doesn't move.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chosen: Option<Vec<String>>,
    /// The checks in plain words, warnings first.
    pub checks: Vec<GuidedCheck>,
}

/// What a finding of Replicates and blanks is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QpcrFindingKind {
    /// A sample's wells spread more than the setting (0.3 cycles).
    Spread,
    /// One of three wells far from the middle one while the other two agree.
    OddOneOut,
    /// A well more than 3 cycles from every other well of its sample
    /// (Q1045), whatever the others do.
    FarFromAll,
    /// Two wells left, too far apart to tell which is right.
    TwoDisagree,
    /// A well later than cycle 35.
    Late,
    /// A sample well with no Cq: left out and counted.
    NoCq,
    /// No Cq in any well of a sample: not detected there.
    NotDetected,
    /// A blank within 5 cycles of the latest sample.
    BlankNear,
    /// A blank with a Cq, later than that.
    BlankLate,
    /// A second melt peak.
    MeltPeaks,
    /// A melt peak more than 1 °C from the target's median.
    MeltOff,
    /// One of the machine's own flags.
    MachineFlag,
}

/// One thing Replicates and blanks found.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QpcrFinding {
    pub kind: QpcrFindingKind,
    pub plate: String,
    /// The wells it is about; for a suggestion, the one to leave out first.
    pub wells: Vec<String>,
    pub sample: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cq: Option<f64>,
    /// The Cq of the wells beside it: its partners, or the latest sample.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beside: Vec<f64>,
    /// The number it is listed for: cycles apart, the spread, °C.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    /// Leaving the well out is suggested; the person ticks it (Q1029).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suggest: bool,
    pub warning: bool,
    /// The finding in plain words.
    pub text: String,
}

/// One sample's spread for one target, for the figure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QpcrSpread {
    pub target: String,
    pub sample: String,
    pub sd: f64,
    pub wells: u32,
}

/// What Replicates and blanks found.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct QpcrChecks {
    pub sample_wells: u32,
    pub blanks: u32,
    /// Blanks with a Cq.
    pub blanks_with_cq: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub median_spread: Option<f64>,
    pub findings: Vec<QpcrFinding>,
    pub spreads: Vec<QpcrSpread>,
    /// The checks in plain words, warnings first.
    pub checks: Vec<GuidedCheck>,
}

/// Compare groups' tests (section 14), as the image Guide's Compare
/// groups chooses them: Welch's t-test for two groups, ANOVA then each
/// group against the reference group (Dunnett's) or chosen pairs
/// (Tukey's), paired or blocked when the samples are matched, Holm's
/// adjustment across every comparison.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QpcrCompareSettings {
    /// The R name the fold changes are kept under.
    pub output: String,
    /// `results/qpcr/fold-changes.tsv`, made a full path when it runs.
    #[serde(default)]
    pub file: String,
    pub comparison: ImageComparison,
    /// The groups in Your samples' order, the reference group's first.
    #[serde(default)]
    pub group_levels: Vec<String>,
    /// A Western blot's samples (`results/blots/samples.tsv`): the same
    /// tests in a blot's words, written to `results/blots/compare.tsv`,
    /// with blocks that need every group on every blot and the fixed
    /// point (section 7).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub blots: bool,
}

/// What RT-qPCR's figures need beside their table.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct QpcrPlotSettings {
    /// The group every other is measured against.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// The fold changes' R name, for the p-values over each target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tests: Option<String>,
    /// A Western blot's measure, "Band ÷ total protein": the axis says
    /// it, and each blot is shown divided by its own average (section 7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measure: Option<String>,
    /// The fixed point: each blot divided by its control lanes, so the
    /// reference group is 1 with no spread.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fixed: bool,
}

/// The RT-qPCR record in `.sandhill/analysis.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GuidedQpcr {
    pub revision: u64,
    /// Original warning until Compare groups replaces the old results.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub efficiency_review: Option<String>,
    /// The exports linked in `data/`.
    pub sources: Vec<QpcrCandidate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aside: Vec<QpcrAside>,
    /// What was read, then the person's changes.
    pub plates: Vec<QpcrPlate>,
    #[serde(default)]
    pub edits: QpcrEdits,
    /// Your plates' checks in plain words, warnings first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plate_checks: Vec<GuidedCheck>,
    /// What Continue on Your plates still waits for, in plain words
    /// (Q1052, Q1054, Q1055): empty when it can go on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waiting: Vec<String>,
    /// Wells that may hold another target (Q1053).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_targets: Vec<QpcrOtherTarget>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<QpcrTarget>,
    #[serde(default)]
    pub samples: ImageSamples,
    /// Targets and Your samples as last saved, with the wells of each: what
    /// was said follows its wells when a name is corrected.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub saved_targets: Vec<QpcrTargetSaid>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub saved_samples: Vec<crate::bench_samples::BenchSample>,
    /// The groups' colours as picked, and of which samples.
    #[serde(
        default,
        skip_serializing_if = "crate::bench_samples::BenchColours::is_empty"
    )]
    pub coloured: crate::bench_samples::BenchColours,
    /// The samples Compare groups last compared: what its control and
    /// chosen pairs are groups of.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compared: Vec<crate::bench_samples::BenchSample>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<QpcrLeftOut>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checks: Option<QpcrChecks>,
    /// Reference genes (phase 2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub references: Option<QpcrReferences>,
    /// Each gene's plates tied together (Q1161), whether or not switched
    /// on (`edits.no_calibration`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub calibration: Vec<QpcrCalibration>,
    /// The plate layout Experiment design wrote (phase 5), read again with
    /// the exports: each unnamed well takes its sample and target from it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub planned: Vec<crate::PlannedWell>,
    /// The plates named from the layout, by id, with their planned number.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub from_plan: Vec<(String, u32)>,
    /// Wells where the export and the plan differ, marked on the plate.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plan_differs: Vec<QpcrPlanDiffers>,
    /// Each plate's raw curves as RDES tables (Q1163), when Your plates
    /// was last continued or saved.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub raw_curves: Vec<QpcrRawCurves>,
}

/// The warning that stays with one reference gene, in Reference genes,
/// Compare groups and the report (Q1028).
pub fn qpcr_one_reference(gene: &str) -> String {
    format!(
        "Only one reference gene, {gene}: nothing can check it against another. The MIQE guidelines ask for more than one, each shown to be steady; this warning stays in the results and the report."
    )
}

/// The warnings that stay in Compare groups and the report: an assumed
/// efficiency (Q1027) and one reference gene (Q1028).
pub fn qpcr_lasting_warnings(qpcr: &GuidedQpcr) -> Vec<String> {
    let mut out = qpcr.efficiency_notes();
    let used: Vec<&QpcrTarget> = qpcr
        .targets
        .iter()
        .filter(|t| t.kind != QpcrTargetKind::NotUsed)
        .collect();
    let assumed: Vec<&str> = used
        .iter()
        .filter(|t| match t.efficiency {
            QpcrEfficiency::Assumed => true,
            QpcrEfficiency::Standards => t.standards.is_none(),
            QpcrEfficiency::NeedsChoice | QpcrEfficiency::Typed { .. } => false,
        })
        .map(|t| t.target.as_str())
        .collect();
    if !assumed.is_empty() {
        let which = if assumed.len() == used.len() {
            "every target".to_string()
        } else {
            match assumed.as_slice() {
                [one] => one.to_string(),
                [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
                [] => unreachable!(),
            }
        };
        out.push(format!(
            "Efficiency is taken as 100% for {which}: each cycle doubles the DNA. If you measured your primers, say so in Targets: a target at 90% would change its fold changes."
        ));
    }
    if let Some(refs) = &qpcr.references {
        let used: Vec<&str> = refs
            .genes
            .iter()
            .filter(|g| g.used)
            .map(|g| g.gene.as_str())
            .collect();
        if let [one] = used.as_slice() {
            out.push(qpcr_one_reference(one));
        }
    }
    out
}

/// The reference genes in common use, guessed from a target's name:
/// the geNorm paper's ten and five more (section 11).
pub const QPCR_REFERENCE_GENES: [&str; 15] = [
    "ACTB", "B2M", "GAPDH", "HMBS", "HPRT1", "RPL13A", "SDHA", "TBP", "UBC", "YWHAZ", "18S",
    "PPIA", "GUSB", "RPLP0", "PGK1",
];

/// A target's name looks like a reference gene in common use (`β-actin`,
/// `beta-actin` and `36B4` included).
pub fn qpcr_reference_guess(target: &str) -> bool {
    let name: String = target
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_uppercase();
    QPCR_REFERENCE_GENES
        .iter()
        .any(|gene| name == gene.replace('-', ""))
        || matches!(
            name.as_str(),
            "ΒACTIN" | "BETAACTIN" | "BACTIN" | "ACTIN" | "36B4" | "RRN18S" | "18SRRNA" | "18SRNA"
        )
}

/// `x` with `places` decimals, rounded half away from zero on its
/// shortest decimal form, as papers print a Cq (phase 0's change 4):
/// 30.485 is 30.49 and −2.495 is −2.50, where `format!("{:.2}")` rounds the
/// binary value just under the half down. Tables written to files keep
/// every digit; only what is shown is rounded (Q1056).
pub fn qpcr_half_up(x: f64, places: usize) -> String {
    if !x.is_finite() {
        return x.to_string();
    }
    // Display is the shortest form that reads back to `x`, never with an
    // exponent.
    let text = format!("{}", x.abs());
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let mut digits: Vec<u8> = whole
        .bytes()
        .chain(fraction.bytes().chain(std::iter::repeat(b'0')).take(places))
        .map(|b| b - b'0')
        .collect();
    if fraction
        .as_bytes()
        .get(places)
        .is_some_and(|&next| next >= b'5')
    {
        let mut at = digits.len();
        loop {
            if at == 0 {
                digits.insert(0, 1);
                break;
            }
            at -= 1;
            if digits[at] == 9 {
                digits[at] = 0;
            } else {
                digits[at] += 1;
                break;
            }
        }
    }
    let whole_len = digits.len() - places;
    let mut out = String::with_capacity(digits.len() + 2);
    if x < 0.0 && digits.iter().any(|&d| d != 0) {
        out.push('-');
    }
    out.extend(digits[..whole_len].iter().map(|&d| char::from(b'0' + d)));
    if places > 0 {
        out.push('.');
        out.extend(digits[whole_len..].iter().map(|&d| char::from(b'0' + d)));
    }
    out
}

/// A word, a name or a number after its article, as it is said: "an
/// experiment", "a Bio-Rad CFX", "an RDML file", "an R session", "an 8th";
/// a name that has its own article keeps it.
pub fn with_article(name: &str) -> String {
    let lower = name.to_lowercase();
    if ["a ", "an ", "the "].iter().any(|a| lower.starts_with(a)) {
        return name.to_string();
    }
    let word = lower
        .split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or_default();
    let vowel = match word {
        // Read letter by letter.
        "rt" | "rna" | "rdml" => true,
        "f" | "h" | "l" | "m" | "n" | "r" | "s" | "x" => true,
        "u" => false,
        _ if word.starts_with(|c: char| c.is_ascii_digit()) => said_with_a_vowel(&lower),
        _ if word.starts_with("uni") => not_one(word),
        _ => word.starts_with(['a', 'e', 'i', 'o', 'u']),
    };
    format!("{} {name}", if vowel { "an" } else { "a" })
}

/// Whether a word in "uni" is one with "un" before it, "an uninfected
/// culture", and not one of the "unit", "unique", "universal" family.
fn not_one(word: &str) -> bool {
    let un = ["unid", "unim", "unin", "unir"];
    let one = ["unidir", "unidim", "unimod", "unimol", "uninuc"];
    un.iter().any(|w| word.starts_with(w)) && !one.iter().any(|w| word.starts_with(w))
}

/// Whether the number `text` starts with begins with a vowel when said:
/// eight, eleven, eighteen, the eighties, and their hundreds and thousands
/// (8, 11, 18, 80, 800, 8,000, 11,000; but not 110 or 1,100).
fn said_with_a_vowel(text: &str) -> bool {
    let whole: String = text
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == ',')
        .filter(char::is_ascii_digit)
        .collect();
    whole.starts_with('8')
        || (whole.len() % 3 == 2 && (whole.starts_with("11") || whole.starts_with("18")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn a_machine_reads_with_its_article() {
        assert_eq!(with_article("Bio-Rad CFX"), "a Bio-Rad CFX");
        assert_eq!(with_article("ViiA 7"), "a ViiA 7");
        assert_eq!(with_article("the machine"), "the machine");
        assert_eq!(
            with_article("an Applied Biosystems machine"),
            "an Applied Biosystems machine"
        );
        assert_eq!(
            with_article("Applied Biosystems 7500"),
            "an Applied Biosystems 7500"
        );
    }

    #[test]
    fn a_letter_or_a_number_has_the_article_it_is_said_with() {
        for name in [
            "R session",
            "r script",
            "RT-qPCR",
            "RDML file",
            "X",
            "8",
            "8th",
            "8.5",
            "11th",
            "18-fold",
            "80",
            "81st",
            "89th",
            "800",
            "8,000",
            "11,000",
            "18000",
            "81,300",
            "uninfected",
            "Uninduced control",
            "unimmunised",
            "unirradiated",
            "unidentified",
            "untreated",
        ] {
            assert_eq!(with_article(name), format!("an {name}"));
        }
        for name in [
            "Python session",
            "Rotor-Gene Q",
            "ROX dye",
            "t test",
            "U",
            "unit",
            "universal reference",
            "unidirectional",
            "unimodal",
            "0",
            "0.8",
            "1",
            "1.8",
            "7th",
            "10th",
            "12th",
            "28th",
            "78",
            "90th",
            "100",
            "110",
            "180",
            "1,100",
            "1800",
            "118,000",
        ] {
            assert_eq!(with_article(name), format!("a {name}"));
        }
    }

    #[test]
    fn exact_halves_round_up_as_papers_print_them() {
        // Livak and Schmittgen's Table 1 (phase 0): the computer's own
        // formatting shows 30.48.
        assert_eq!(format!("{:.2}", 30.485_f64), "30.48");
        assert_eq!(qpcr_half_up(30.485, 2), "30.49");
        assert_eq!(qpcr_half_up(23.625, 2), "23.63");
        assert_eq!(qpcr_half_up(27.025, 2), "27.03");
        assert_eq!(qpcr_half_up(4.365, 2), "4.37");
        assert_eq!(qpcr_half_up(-2.495, 2), "-2.50");
        assert_eq!(qpcr_half_up(9.995, 2), "10.00");
        assert_eq!(qpcr_half_up(0.004, 2), "0.00");
        assert_eq!(qpcr_half_up(-0.004, 2), "0.00");
        assert_eq!(qpcr_half_up(21.84121322631836, 2), "21.84");
        assert_eq!(qpcr_half_up(36.41, 1), "36.4");
        assert_eq!(qpcr_half_up(12.0, 0), "12");
    }

    /// The first word of `n` as it is said.
    fn first_word(mut n: u64) -> &'static str {
        while n >= 1000 {
            n /= 1000;
        }
        if n >= 100 {
            n /= 100;
        }
        if n >= 20 {
            return [
                "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
            ][n as usize / 10 - 2];
        }
        [
            "zero",
            "one",
            "two",
            "three",
            "four",
            "five",
            "six",
            "seven",
            "eight",
            "nine",
            "ten",
            "eleven",
            "twelve",
            "thirteen",
            "fourteen",
            "fifteen",
            "sixteen",
            "seventeen",
            "eighteen",
            "nineteen",
        ][n as usize]
    }

    fn with_commas(n: u64) -> String {
        if n < 1000 {
            return n.to_string();
        }
        format!("{},{:03}", with_commas(n / 1000), n % 1000)
    }

    proptest! {
        /// A number has the article of the word it begins with when said
        /// ("one" has the sound of a w), written with commas or without,
        /// alone, as a place in a row or before a word.
        #[test]
        fn a_number_has_the_article_of_its_first_word(
            n in prop_oneof![0u64..100, 0u64..20_000, any::<u64>()],
            after in prop_oneof![Just(""), Just("th"), Just("-fold"), Just(".5"), Just(" GiB")],
        ) {
            let article = if first_word(n).starts_with('e') { "an" } else { "a" };
            for written in [n.to_string(), with_commas(n)] {
                let name = format!("{written}{after}");
                prop_assert_eq!(with_article(&name), format!("{} {}", article, name));
            }
        }

        /// Whatever the value, the shown number is within half a unit of
        /// the last place, and a value already at that many places shows
        /// as itself.
        #[test]
        fn half_up_is_within_half_a_place(cents in -1_000_000i64..1_000_000, extra in 0u32..10) {
            let x = cents as f64 / 100.0 + f64::from(extra) / 1000.0;
            let shown: f64 = qpcr_half_up(x, 2).parse().unwrap();
            prop_assert!((shown - x).abs() <= 0.005 + 1e-9, "{x} shown {shown}");
            let exact = cents as f64 / 100.0;
            prop_assert_eq!(qpcr_half_up(exact, 2).parse::<f64>().unwrap(), exact);
        }
    }

    #[test]
    fn reference_genes_are_guessed_from_their_usual_names() {
        for name in [
            "GAPDH",
            "Gapdh",
            "ACTB",
            "β-actin",
            "beta-actin",
            "36B4",
            "18S",
            "RPLP0",
        ] {
            assert!(qpcr_reference_guess(name), "{name}");
        }
        for name in ["KLK3", "PTEN", "PTENP1", "FKBP5", "TMPRSS2", ""] {
            assert!(!qpcr_reference_guess(name), "{name}");
        }
    }
}
