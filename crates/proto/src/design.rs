//! Experiment design, the first step of the Bulk RNA-seq and Bulk
//! ATAC-seq Guides (Juanjose, 2026-12-07,
//! `docs/design/done/experiment-design-plan.md`): a few questions about the
//! samples and what the person wants to find, and Sandhill's suggestions
//! for preparing and sequencing them, each with its reason and source. The
//! rules live in the daemon (`assets/quick/design-rules.json`); the app
//! only draws what the daemon returns.

use serde::{Deserialize, Serialize};

use crate::{BenchLayout, BlotPlan, ChipPlan, GuidedKind, QpcrPlan};

/// `design/` in the analysis: Make the Sheet's files.
pub const DESIGN_FOLDER: &str = "design";
pub const DESIGN_SAMPLES: &str = "design/samples.csv";
pub const DESIGN_SUMMARY: &str = "design/design.md";
pub const DESIGN_SHEET_TEXT: &str = "design/sequencing-request.txt";
pub const DESIGN_SHEET_PDF: &str = "design/sequencing-request.pdf";

/// What the record keeps of the step (`GuidedAnalysis::design`). An
/// analysis without it was made before the step existed, and never gets it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuidedDesign {
    pub start: DesignStart,
    /// The answers, once the step is filled in. An analysis made from data
    /// has none: its step is skipped until Fill In.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers: Option<DesignAnswers>,
    /// The suggestions as last shown, so the step shows what was suggested
    /// even after the rules change.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggestions: Vec<DesignSuggestion>,
    /// The rules' version and the day they were checked, when shown.
    #[serde(default)]
    pub rules_version: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub rules_checked: String,
    /// What Make the Sheet last wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<DesignSheet>,
    /// Once the reads came: one plain line for each way they differ from
    /// the plan. The reads win; these are notes, never warnings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compared: Vec<String>,
    /// Once the reads came: what they are, for design.md's As sequenced
    /// column and the report's sentence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequenced: Option<DesignSequenced>,
    /// The analysis continued on another device, where the reads are
    /// (Continue on…): this plan's project says where, with Open It.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continued: Option<DesignContinued>,
}

impl GuidedDesign {
    pub fn new(start: DesignStart) -> Self {
        Self {
            start,
            answers: match start {
                DesignStart::Planned => Some(DesignAnswers::first()),
                DesignStart::FromData => None,
            },
            suggestions: Vec::new(),
            rules_version: 0,
            rules_checked: String::new(),
            sheet: None,
            compared: Vec::new(),
            sequenced: None,
            continued: None,
        }
    }

    /// A plan for `kind`: its first answers, nothing picked yet.
    pub fn planned(kind: GuidedKind) -> Self {
        Self {
            answers: Some(DesignAnswers::first_for(kind)),
            ..Self::new(DesignStart::Planned)
        }
    }

    /// Skipped: made from data and not filled in.
    pub fn skipped(&self) -> bool {
        self.start == DesignStart::FromData && self.answers.is_none()
    }
}

/// How the analysis began.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DesignStart {
    /// Start an Analysis's "An experiment I'm planning": no data yet.
    Planned,
    /// FASTQ files or a count table: the step is skipped, and can be
    /// filled in later.
    FromData,
}

/// The answers, each unanswered at first. Pills that don't apply are
/// hidden and their answers ignored (`kept` for whole blood, say).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesignAnswers {
    /// The Guide the plan is for: Bulk RNA-seq unless it says Bulk
    /// ATAC-seq. The daemon keeps it as the analysis's own kind.
    #[serde(skip_serializing_if = "is_bulk_rnaseq")]
    pub kind: GuidedKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub samples: Option<DesignSamples>,
    /// Cells and tissue: how they are kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept: Option<DesignKept>,
    /// Tissue: spleen, bone marrow, placenta and the like.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rich_in_blood: bool,
    /// Whole blood: what it is drawn into.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collected_in: Option<DesignTubes>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub organism: Option<DesignOrganism>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub find: Option<DesignFind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rna: Option<DesignRna>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<DesignAmount>,
    /// RIN, or DV200 for FFPE.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<DesignQuality>,
    /// Control 3 and Treated 3 at first.
    pub groups: Vec<DesignGroup>,
    /// The same person or animal in each group.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub paired: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collected: Option<DesignCollected>,
    /// In batches: how many, when set; the sheet's Batch column is then
    /// filled in (question 860). Not asked for the suggestions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batches: Option<u32>,
    /// Work It Out's choices, when its panel was used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work_it_out: Option<WorkItOutChoice>,
    /// ATAC-seq: how many cells or nuclei each sample has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cells: Option<DesignCells>,
    /// ATAC-seq tissue: heart, muscle and other tissue rich in
    /// mitochondria.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mito_rich: bool,
    /// Western blot's own answers (phase 5 of
    /// `docs/design/western-qpcr-plan.md`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blot: Option<BlotPlan>,
    /// RT-qPCR's own answers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qpcr: Option<QpcrPlan>,
    /// ChIP-seq's, CUT&RUN's and CUT&Tag's own answers (phase 5 of
    /// `docs/design/chip-cut-plan.md`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chip: Option<ChipPlan>,
}

fn is_bulk_rnaseq(kind: &GuidedKind) -> bool {
    *kind == GuidedKind::BulkRnaseq
}

impl DesignAnswers {
    /// A new Bulk RNA-seq plan's answers: nothing picked, Control 3 and
    /// Treated 3.
    pub fn first() -> Self {
        Self::first_for(GuidedKind::BulkRnaseq)
    }

    /// A new plan's answers for `kind`. ChIP-seq's groups aren't called
    /// Control: Your reads takes a library named so for a control.
    pub fn first_for(kind: GuidedKind) -> Self {
        let first = if kind == GuidedKind::ChipCut {
            "Untreated"
        } else {
            "Control"
        };
        Self {
            kind,
            groups: vec![DesignGroup::new(first, 3), DesignGroup::new("Treated", 3)],
            ..Self::default()
        }
        .for_kind(kind)
    }

    /// A ChIP-seq, CUT&RUN or CUT&Tag plan.
    pub fn chip_cut(&self) -> bool {
        self.kind == GuidedKind::ChipCut
    }

    /// Every question is answered and, for ChIP-seq, CUT&RUN or CUT&Tag, a
    /// method picked: Make the Sheet can run (Q1249).
    pub fn sheet_ready(&self) -> bool {
        self.complete()
            && (!self.chip_cut() || self.chip.as_ref().and_then(ChipPlan::decided).is_some())
    }

    /// A Western blot or RT-qPCR plan: the bench's questions, not
    /// sequencing's.
    pub fn bench(&self) -> bool {
        matches!(self.kind, GuidedKind::WesternBlot | GuidedKind::Rtqpcr)
    }

    /// A Bulk ATAC-seq plan.
    pub fn atac(&self) -> bool {
        self.kind == GuidedKind::BulkAtacseq
    }

    /// The answers kept for the analysis's `kind`: an ATAC-seq plan has no
    /// pairs, no RNA and no whole blood; an RNA-seq plan no cell count.
    pub fn for_kind(mut self, kind: GuidedKind) -> Self {
        self.kind = kind;
        if self.bench() {
            // The bench asks only the samples, the organism and the
            // groups; the rest is its own.
            let groups = std::mem::take(&mut self.groups);
            let organism = self.organism;
            let samples = self
                .samples
                .filter(|s| *s != DesignSamples::WholeBlood && kind == GuidedKind::WesternBlot);
            let (blot, qpcr) = (self.blot.take(), self.qpcr.take());
            self = Self {
                kind,
                samples,
                organism,
                groups,
                ..Self::default()
            };
            match kind {
                GuidedKind::WesternBlot => self.blot = Some(blot.unwrap_or_default()),
                _ => self.qpcr = Some(qpcr.unwrap_or_default()),
            }
            return self;
        }
        self.blot = None;
        self.qpcr = None;
        if self.chip_cut() {
            // Cells or tissue, fresh, frozen or fixed (cross-linked), the
            // organism, the groups and the batches, and its own answers.
            let chip = self.chip.take().unwrap_or_default();
            let samples = self
                .samples
                .filter(|s| matches!(s, DesignSamples::Cells | DesignSamples::Tissue));
            let kept = self.kept.filter(|k| *k != DesignKept::Ffpe);
            return Self {
                kind,
                samples,
                kept,
                organism: self.organism,
                groups: std::mem::take(&mut self.groups),
                collected: self.collected,
                batches: self.batches,
                chip: Some(chip),
                ..Self::default()
            };
        }
        self.chip = None;
        if self.kept == Some(DesignKept::Fixed) {
            self.kept = None;
        }
        if self.atac() {
            self.paired = false;
            self.rich_in_blood = false;
            self.collected_in = None;
            self.rna = None;
            self.amount = None;
            self.quality = None;
            if self.samples == Some(DesignSamples::WholeBlood) {
                self.samples = None;
            }
            if self.kept == Some(DesignKept::Ffpe) {
                self.kept = None;
            }
            if self.find.is_some_and(|f| !f.is_atac()) {
                self.find = None;
            }
        } else {
            self.cells = None;
            self.mito_rich = false;
            if self.find.is_some_and(DesignFind::is_atac) {
                self.find = None;
            }
        }
        self
    }

    /// Whether `quality` is asked as DV200 (FFPE tissue) rather than RIN.
    pub fn asks_dv200(&self) -> bool {
        self.samples != Some(DesignSamples::WholeBlood) && self.kept == Some(DesignKept::Ffpe)
    }

    /// Every question the suggestions need is answered.
    pub fn complete(&self) -> bool {
        let groups = !self.groups.is_empty() && self.groups.iter().all(|g| g.samples > 0);
        match self.kind {
            GuidedKind::WesternBlot => {
                return groups
                    && self.organism.is_some()
                    && matches!(
                        self.samples,
                        Some(DesignSamples::Cells | DesignSamples::Tissue)
                    )
                    && self.blot.as_ref().is_some_and(|b| {
                        !b.protein.trim().is_empty()
                            && b.imager.is_some()
                            && b.control.is_some()
                            && b.lanes.is_some_and(|n| n >= 3)
                    });
            }
            GuidedKind::Rtqpcr => {
                return groups
                    && self.organism.is_some()
                    && self.qpcr.as_ref().is_some_and(|q| {
                        q.genes.iter().any(|g| !g.trim().is_empty())
                            && q.plate.is_some()
                            && q.chemistry.is_some()
                            && q.efficiency.is_some()
                    });
            }
            GuidedKind::ChipCut => {
                return groups
                    && self.organism.is_some()
                    && matches!(
                        self.samples,
                        Some(DesignSamples::Cells | DesignSamples::Tissue)
                    )
                    && self.kept.is_some_and(|k| k != DesignKept::Ffpe)
                    && self.collected.is_some()
                    && self.chip.as_ref().is_some_and(|c| {
                        c.method.is_some()
                            && !c.antibody().is_empty()
                            && c.cells.is_some()
                            && c.across.is_some()
                    });
            }
            _ => {}
        }
        if self.atac() {
            // Native chromatin only: no FFPE, no whole blood (section 2).
            return matches!(
                self.samples,
                Some(DesignSamples::Cells | DesignSamples::Tissue)
            ) && self.kept.is_some_and(|k| k != DesignKept::Ffpe)
                && self.cells.is_some()
                && self.organism.is_some()
                && self.find.is_some_and(DesignFind::is_atac)
                && self.collected.is_some()
                && groups;
        }
        let kept = match self.samples {
            Some(DesignSamples::WholeBlood) => self.collected_in.is_some(),
            Some(DesignSamples::Cells) => self.kept.is_some_and(|k| k != DesignKept::Ffpe),
            Some(DesignSamples::Tissue) => self.kept.is_some(),
            None => false,
        };
        let quality = self
            .quality
            .is_some_and(|q| q == DesignQuality::NotMeasured || q.is_dv200() == self.asks_dv200());
        kept && quality
            && self.organism.is_some()
            && self.find.is_some_and(|f| !f.is_atac())
            && self.rna.is_some()
            && self.amount.is_some()
            && self.collected.is_some()
            && groups
    }

    /// The smallest planned group.
    pub fn smallest_group(&self) -> u32 {
        self.groups.iter().map(|g| g.samples).min().unwrap_or(0)
    }

    pub fn total_samples(&self) -> u32 {
        self.groups.iter().map(|g| g.samples).sum()
    }

    /// What goes into a batch whole: the people when paired (a person's
    /// samples stay together), else the samples.
    pub fn batch_units(&self) -> u32 {
        if self.paired {
            self.groups.iter().map(|g| g.samples).max().unwrap_or(0)
        } else {
            self.total_samples()
        }
    }

    /// Each group's name as a sentence says it: "Group 2", as the page
    /// first calls it, for one without.
    pub fn group_names(&self) -> Vec<String> {
        self.groups
            .iter()
            .enumerate()
            .map(|(ix, group)| match group.name.trim() {
                "" => format!("Group {}", ix + 1),
                name => name.to_owned(),
            })
            .collect()
    }

    /// The groups with their samples: "Control 3", "Treated 3".
    pub fn groups_counted(&self) -> Vec<String> {
        self.group_names()
            .iter()
            .zip(&self.groups)
            .map(|(name, group)| format!("{name} {}", group.samples))
            .collect()
    }

    /// What a blot's dilution series is made from: "equal parts of the 6
    /// samples".
    pub fn pooled_from(&self) -> String {
        match self.total_samples() {
            1 => "the one sample".into(),
            n => format!("equal parts of the {n} samples"),
        }
    }

    /// How many batches the samples are spread over: set, and collected
    /// in batches; never more than there are people or samples to spread.
    pub fn batch_count(&self) -> Option<u32> {
        if self.collected != Some(DesignCollected::InBatches) {
            return None;
        }
        self.batches.map(|n| n.clamp(1, self.batch_units().max(1)))
    }
}

/// Each planned sample's batch, from 1, in the shape of
/// [`design_sample_names`] (question 860). Samples are dealt to the
/// batches in turn, carrying on from one group to the next, so every
/// group is spread over the batches as evenly as it can be and the
/// batches hold as many samples as each other, give or take one. When
/// paired, the people are dealt instead: a person's samples share a batch.
pub fn design_batches(groups: &[DesignGroup], paired: bool, batches: u32) -> Vec<Vec<u32>> {
    let batches = batches.max(1);
    let mut next = 0u32;
    groups
        .iter()
        .map(|group| {
            (0..group.samples)
                .map(|ix| {
                    let unit = if paired {
                        ix
                    } else {
                        let unit = next;
                        next += 1;
                        unit
                    };
                    unit % batches + 1
                })
                .collect()
        })
        .collect()
}

/// One plain line under the Samples suggestion when Work It Out's number
/// is above the planned group size (question 860): `n` per group for a
/// `fold` change.
pub fn design_work_it_out_line(answers: &DesignAnswers, n: u32, fold: f64) -> Option<String> {
    let smallest = answers.groups.iter().min_by_key(|g| g.samples)?;
    if n <= smallest.samples {
        return None;
    }
    let fold = if fold.fract() == 0.0 {
        format!("{fold:.0}-fold")
    } else {
        format!("{fold}-fold")
    };
    let same = answers.groups.iter().all(|g| g.samples == smallest.samples);
    let name = smallest.name.trim();
    let plan = if same {
        format!("Your plan has {} per group", smallest.samples)
    } else if name.is_empty() {
        format!("Your smallest group has {}", smallest.samples)
    } else {
        format!("Your smallest group, {name}, has {}", smallest.samples)
    };
    let pairs = if answers.paired {
        ", though pairs need fewer"
    } else {
        ""
    };
    Some(format!(
        "{plan}; Work It Out gives about {n} for a {fold} change{pairs}."
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DesignSamples {
    Cells,
    Tissue,
    WholeBlood,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DesignKept {
    Fresh,
    Frozen,
    /// Fixed in paraffin; tissue only.
    Ffpe,
    /// Fixed with formaldehyde (cross-linked): ChIP-seq, CUT&RUN and
    /// CUT&Tag only.
    Fixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DesignTubes {
    /// PAXgene or Tempus.
    RnaTubes,
    Ordinary,
    NotYet,
}

/// Your reads' list: Human, Mouse, and Other… with Zebrafish, Rat and
/// Your Own Files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DesignOrganism {
    Human,
    Mouse,
    Zebrafish,
    Rat,
    Own,
}

impl DesignOrganism {
    pub const ALL: [Self; 5] = [
        Self::Human,
        Self::Mouse,
        Self::Zebrafish,
        Self::Rat,
        Self::Own,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Human => "Human",
            Self::Mouse => "Mouse",
            Self::Zebrafish => "Zebrafish",
            Self::Rat => "Rat",
            Self::Own => "Your own files",
        }
    }

    /// The name on the facility's sheet.
    pub fn sheet_name(self) -> &'static str {
        match self {
            Self::Human => "Human (Homo sapiens)",
            Self::Mouse => "Mouse (Mus musculus)",
            Self::Zebrafish => "Zebrafish (Danio rerio)",
            Self::Rat => "Rat (Rattus norvegicus)",
            Self::Own => "Another organism",
        }
    }

    /// Your reads' pill and published species (`reads-ensembl.json` ids).
    pub fn reads(self) -> (crate::ReadsOrganism, Option<&'static str>) {
        match self {
            Self::Human => (crate::ReadsOrganism::Human, None),
            Self::Mouse => (crate::ReadsOrganism::Mouse, None),
            Self::Zebrafish => (crate::ReadsOrganism::Other, Some("danio_rerio")),
            Self::Rat => (crate::ReadsOrganism::Other, Some("rattus_norvegicus")),
            Self::Own => (crate::ReadsOrganism::Other, None),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DesignFind {
    Changed,
    LowExpressed,
    Splicing,
    NewTranscripts,
    /// ATAC-seq: open regions and how they change, the Guide's own.
    OpenRegions,
    /// ATAC-seq: advice only, not analysed in Sandhill yet.
    Footprints,
    Nucleosomes,
}

/// ATAC-seq: how many cells or nuclei each sample has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DesignCells {
    #[serde(rename = "50000-or-more")]
    From50000,
    #[serde(rename = "5000-to-50000")]
    From5000To50000,
    #[serde(rename = "under-5000")]
    Under5000,
    #[serde(rename = "not-counted")]
    NotCounted,
}

impl DesignCells {
    pub const ALL: [Self; 4] = [
        Self::From50000,
        Self::From5000To50000,
        Self::Under5000,
        Self::NotCounted,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::From50000 => "50,000 or more",
            Self::From5000To50000 => "5,000 to 50,000",
            Self::Under5000 => "Under 5,000",
            Self::NotCounted => "Not counted yet",
        }
    }
}

/// The reads as they came, measured from the files (`ReadsLayout` and each
/// lane's first read): design.md's As sequenced and the report's sentence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignSequenced {
    /// The samples that arrived, included.
    pub samples: u32,
    /// How many of them are paired in every lane.
    pub paired: u32,
    /// The shortest first read of any lane, when one could be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u32>,
    /// How many samples the plan has, the planned ones that didn't come
    /// and the ones that weren't planned (none when no name is the plan's).
    pub planned: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<String>,
}

impl DesignSequenced {
    /// Some sample is named as the plan names it; otherwise Your reads
    /// matched the samples by the sheet, and none is missing or new.
    pub fn named(&self) -> bool {
        self.samples as usize > self.extra.len()
    }

    /// "paired-end 2×100", "single-end 75", "single-end and paired-end".
    pub fn layout(&self) -> String {
        let length = |paired: bool| match self.length {
            Some(n) if paired => format!(" 2×{n}"),
            Some(n) => format!(" {n}"),
            None => String::new(),
        };
        if self.samples > 0 && self.paired == self.samples {
            format!("paired-end{}", length(true))
        } else if self.paired == 0 {
            format!("single-end{}", length(false))
        } else {
            "single-end and paired-end".into()
        }
    }
}

/// Where the analysis continued, on another device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignContinued {
    /// The device, as the app names it (`local` or a server's name).
    pub host: String,
    /// The analysis's folder there.
    pub path: String,
}

/// A file of the plan's `design/` folder, copied to the analysis made on
/// another device: its path in the project and its bytes in base64.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignFile {
    pub path: String,
    pub base64: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DesignRna {
    Mrna,
    /// All RNA, with lncRNA.
    All,
    /// microRNA and small RNA: advice only, not analysed in Sandhill yet.
    Small,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DesignAmount {
    #[serde(rename = "over-100")]
    Over100,
    #[serde(rename = "10-to-100")]
    From10To100,
    #[serde(rename = "under-10")]
    Under10,
    NotMeasured,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DesignQuality {
    #[serde(rename = "rin-over-7")]
    RinOver7,
    #[serde(rename = "rin-5-to-7")]
    Rin5To7,
    #[serde(rename = "rin-under-5")]
    RinUnder5,
    /// FFPE: the bands Illumina's FFPE notes use (over 55% for its
    /// Ribo-Zero Plus kit, under 30% not recommended for capture kits).
    #[serde(rename = "dv200-over-55")]
    Dv200Over55,
    #[serde(rename = "dv200-30-to-55")]
    Dv200From30To55,
    #[serde(rename = "dv200-under-30")]
    Dv200Under30,
    NotMeasured,
}

impl DesignQuality {
    pub fn is_dv200(self) -> bool {
        matches!(
            self,
            Self::Dv200Over55 | Self::Dv200From30To55 | Self::Dv200Under30
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DesignCollected {
    AtOnce,
    InBatches,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignGroup {
    pub name: String,
    pub samples: u32,
}

impl DesignGroup {
    pub fn new(name: &str, samples: u32) -> Self {
        Self {
            name: name.into(),
            samples,
        }
    }
}

/// Work It Out's two choices.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WorkItOutChoice {
    /// 1.5, 2 or 3.
    pub fold: f64,
    pub variation: DesignVariation,
}

/// How much the samples vary: "The samples are".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DesignVariation {
    /// Cell lines or inbred animals: 0.1.
    Inbred,
    /// People or outbred animals: 0.4.
    People,
    /// Worked out as people, the cautious choice.
    NotSure,
}

/// One suggestion as shown: the setting, the suggestion, why, its
/// sources, and whether its number is Sandhill's reading of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignSuggestion {
    /// The rule that made it (`design-rules.json`).
    pub rule: String,
    /// The setting's id: `library`, `reads`, …
    pub setting: String,
    /// What the page calls the setting: Library, Reads, …
    pub label: String,
    /// `suggest`, `prepare` (Before sequencing) or `note`.
    pub group: String,
    pub suggest: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<DesignSource>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rule_of_thumb: bool,
    pub checked: String,
    /// Reads per sample: the suggestion's lower bound, which Read quality
    /// compares with the median.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_reads: Option<u64>,
    /// Read length: paired reads asked for (true), single-end (false) or
    /// either (none), and the shortest read suggested, which Your reads
    /// compares with the reads that came.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paired: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_from: Option<u32>,
}

/// Read quality's notes on how the counted reads differ from the plan
/// (`docs/design/done/experiment-design-plan.md`, section 6): stranded as every
/// rule suggests, and the reads' median against the suggestion's lower
/// bound. Notes only: today's checks decide warnings.
pub fn design_quality_notes(design: &GuidedDesign, quality: &crate::ReadsQuality) -> Vec<String> {
    let found = quality_against_plan(design, quality);
    let mut notes = Vec::new();
    if found.unstranded > 0 && found.unstranded == found.typed {
        notes.push(
            "Planned stranded; Salmon found these reads unstranded. Ask the facility which kit it used."
                .into(),
        );
    } else if found.unstranded > 0 {
        notes.push(format!(
            "Planned stranded; Salmon found {} of {} samples unstranded. Ask the facility which kit it used.",
            found.unstranded, found.typed
        ));
    }
    if let Some((least, median)) = found.short {
        notes.push(format!(
            "Planned at least {} million reads per sample; the median is {} million.",
            millions(least as f64),
            millions(median)
        ));
    }
    notes
}

/// Read quality against the plan: how many samples Salmon typed and found
/// unstranded, and the reads' median against the plan's lower bound.
struct QualityAgainstPlan {
    typed: usize,
    unstranded: usize,
    short: Option<(u64, f64)>,
}

fn quality_against_plan(
    design: &GuidedDesign,
    quality: &crate::ReadsQuality,
) -> QualityAgainstPlan {
    let suggested = |setting: &str| design.suggestions.iter().find(|s| s.setting == setting);
    let (typed, unstranded) = if suggested("strand").is_some() {
        let typed: Vec<&str> = quality
            .samples
            .iter()
            .filter_map(|s| s.library_type.as_deref())
            .collect();
        // Salmon's library types end in U when the reads are unstranded.
        (
            typed.len(),
            typed.iter().filter(|t| t.ends_with('U')).count(),
        )
    } else {
        (0, 0)
    };
    let short = match (
        suggested("reads").and_then(|s| s.min_reads),
        quality.median_reads,
    ) {
        (Some(least), Some(median)) if median < least as f64 => Some((least, median)),
        _ => None,
    };
    QualityAgainstPlan {
        typed,
        unstranded,
        short,
    }
}

/// "12", "2.5": millions of reads as the lines say them.
fn millions(n: f64) -> String {
    let m = n / 1e6;
    if m >= 10.0 {
        format!("{m:.0}")
    } else {
        format!("{m:.1}")
    }
}

/// The report's sentences on what Read quality found against the plan,
/// after the plan's paragraph: the same facts as [`design_quality_notes`],
/// said as methods.
pub fn design_quality_report(design: &GuidedDesign, quality: &crate::ReadsQuality) -> Vec<String> {
    let found = quality_against_plan(design, quality);
    let mut out = Vec::new();
    if found.unstranded > 0 && found.unstranded == found.typed {
        out.push(
            "Salmon found the reads unstranded, though stranded libraries were planned.".into(),
        );
    } else if found.unstranded > 0 {
        out.push(format!(
            "Salmon found {} of {} samples unstranded, though stranded libraries were planned.",
            found.unstranded, found.typed
        ));
    }
    if let Some((least, median)) = found.short {
        out.push(format!(
            "The median was {} million reads per sample, against at least {} million planned.",
            millions(median),
            millions(least as f64)
        ));
    }
    out
}

/// A source as the page names it, with its address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignSource {
    pub id: String,
    /// "Conesa et al. 2016".
    pub short: String,
    pub url: String,
}

/// What the daemon works out from the answers ([`crate::Call::GuidedDesignAdvice`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesignAdvice {
    /// Every question needed is answered: otherwise no suggestions yet.
    pub complete: bool,
    /// "Poly(A), stranded · 20 to 30 million reads per sample · …".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub summary: String,
    /// The rail's short form: "Poly(A) · SE 50–75 · 20–30M · 6 per group".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub rail: String,
    /// In the rules' order: the suggestions, then Before sequencing,
    /// then the notes.
    #[serde(default)]
    pub suggestions: Vec<DesignSuggestion>,
    /// Work It Out, for 1.5, 2 and 3-fold changes, and its sources.
    #[serde(default)]
    pub work_it_out: Vec<WorkItOutRow>,
    #[serde(default)]
    pub work_it_out_sources: Vec<DesignSource>,
    pub rules_version: u32,
    pub rules_checked: String,
    /// Western blot and RT-qPCR: the gel's loading order or the plates'
    /// layout the answers make, with its checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<BenchLayout>,
    /// ChIP-seq, CUT&RUN or CUT&Tag not decided yet: the three side by
    /// side for these answers (Q1249).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compare: Option<crate::ChipCompare>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WorkItOutRow {
    pub fold: f64,
    /// People or outbred animals (and Not sure).
    pub people: u32,
    /// Cell lines or inbred animals.
    pub inbred: u32,
}

impl WorkItOutRow {
    pub fn samples(&self, variation: DesignVariation) -> u32 {
        match variation {
            DesignVariation::Inbred => self.inbred,
            DesignVariation::People | DesignVariation::NotSure => self.people,
        }
    }
}

/// What Make the Sheet wrote, project-relative.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignSheet {
    pub files: Vec<String>,
    /// `design/sequencing-request.pdf`, when Quarto made it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf: Option<String>,
    /// Why there is no PDF.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The day it was made, `2026-12-07`.
    pub date: String,
}

/// A group's name as tube names carry it: only letters, digits and
/// underscores ("IL-6 treated" → `IL_6_treated`), `Group` when none is left.
pub fn design_tube_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    let out = out.trim_end_matches('_').to_string();
    if out.is_empty() { "Group".into() } else { out }
}

/// A group's suggested names for the tubes: `P1_N` … when paired (the
/// person, then the group's shortest distinct initial), else `Control_1` ….
/// Only letters, digits and underscores.
pub fn design_sample_names(groups: &[DesignGroup], paired: bool) -> Vec<Vec<String>> {
    let names: Vec<String> = groups.iter().map(|g| design_tube_name(&g.name)).collect();
    let tags: Vec<String> = if paired {
        (0..names.len())
            .map(|ix| {
                let upper = names[ix].to_ascii_uppercase();
                (1..=upper.len())
                    .map(|n| upper[..n].to_string())
                    .find(|prefix| {
                        names.iter().enumerate().all(|(other, name)| {
                            other == ix || !name.to_ascii_uppercase().starts_with(prefix.as_str())
                        })
                    })
                    .unwrap_or_else(|| format!("{upper}{}", ix + 1))
            })
            .collect()
    } else {
        names.clone()
    };
    groups
        .iter()
        .zip(&tags)
        .map(|(group, tag)| {
            (1..=group.samples)
                .map(|i| {
                    if paired {
                        format!("P{i}_{tag}")
                    } else {
                        format!("{tag}_{i}")
                    }
                })
                .collect()
        })
        .collect()
}

impl DesignSamples {
    pub const ALL: [Self; 3] = [Self::Cells, Self::Tissue, Self::WholeBlood];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cells => "Cells",
            Self::Tissue => "Tissue",
            Self::WholeBlood => "Whole blood",
        }
    }
}

impl DesignKept {
    /// Bulk RNA-seq's.
    pub const ALL: [Self; 3] = [Self::Fresh, Self::Frozen, Self::Ffpe];
    /// ChIP-seq's, CUT&RUN's and CUT&Tag's.
    pub const CHIP: [Self; 3] = [Self::Fresh, Self::Frozen, Self::Fixed];

    pub fn label(self) -> &'static str {
        match self {
            Self::Fresh => "Fresh",
            Self::Frozen => "Frozen",
            Self::Ffpe => "FFPE (fixed in paraffin)",
            Self::Fixed => "Fixed",
        }
    }
}

impl DesignTubes {
    pub const ALL: [Self; 3] = [Self::RnaTubes, Self::Ordinary, Self::NotYet];

    pub fn label(self) -> &'static str {
        match self {
            Self::RnaTubes => "RNA tubes (PAXgene, Tempus)",
            Self::Ordinary => "Ordinary tubes",
            Self::NotYet => "Not collected yet",
        }
    }
}

impl DesignFind {
    /// Bulk RNA-seq's choices.
    pub const ALL: [Self; 4] = [
        Self::Changed,
        Self::LowExpressed,
        Self::Splicing,
        Self::NewTranscripts,
    ];
    /// Bulk ATAC-seq's choices.
    pub const ATAC: [Self; 3] = [Self::OpenRegions, Self::Footprints, Self::Nucleosomes];

    pub fn is_atac(self) -> bool {
        Self::ATAC.contains(&self)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Changed => "Changed genes",
            Self::LowExpressed => "Low-expressed genes too",
            Self::Splicing => "Splicing and isoforms",
            Self::NewTranscripts => "New transcripts",
            Self::OpenRegions => "Open regions and how they change",
            Self::Footprints => "Transcription factor footprints",
            Self::Nucleosomes => "Nucleosome positions",
        }
    }
}

impl DesignRna {
    pub const ALL: [Self; 3] = [Self::Mrna, Self::All, Self::Small];

    pub fn label(self) -> &'static str {
        match self {
            Self::Mrna => "mRNA",
            Self::All => "All RNA, with lncRNA",
            Self::Small => "microRNA and small RNA",
        }
    }
}

impl DesignAmount {
    pub const ALL: [Self; 4] = [
        Self::Over100,
        Self::From10To100,
        Self::Under10,
        Self::NotMeasured,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Over100 => "Over 100 ng",
            Self::From10To100 => "10 to 100 ng",
            Self::Under10 => "Under 10 ng",
            Self::NotMeasured => "Not measured yet",
        }
    }
}

impl DesignQuality {
    /// The RIN pills, and FFPE's DV200 pills.
    pub const RIN: [Self; 4] = [
        Self::RinOver7,
        Self::Rin5To7,
        Self::RinUnder5,
        Self::NotMeasured,
    ];
    pub const DV200: [Self; 4] = [
        Self::Dv200Over55,
        Self::Dv200From30To55,
        Self::Dv200Under30,
        Self::NotMeasured,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::RinOver7 => "RIN over 7",
            Self::Rin5To7 => "RIN 5 to 7",
            Self::RinUnder5 => "Under 5",
            Self::Dv200Over55 => "DV200 over 55%",
            Self::Dv200From30To55 => "30 to 55%",
            Self::Dv200Under30 => "Under 30%",
            Self::NotMeasured => "Not measured yet",
        }
    }
}

impl DesignCollected {
    pub const ALL: [Self; 2] = [Self::AtOnce, Self::InBatches];

    pub fn label(self) -> &'static str {
        match self {
            Self::AtOnce => "All at once",
            Self::InBatches => "In batches",
        }
    }
}

impl DesignVariation {
    pub const ALL: [Self; 3] = [Self::Inbred, Self::People, Self::NotSure];

    pub fn label(self) -> &'static str {
        match self {
            Self::Inbred => "Cell lines or inbred animals",
            Self::People => "People or outbred animals",
            Self::NotSure => "Not sure",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paired_names_use_the_person_and_a_distinct_initial() {
        let groups = [DesignGroup::new("Normal", 2), DesignGroup::new("Tumour", 2)];
        assert_eq!(
            design_sample_names(&groups, true),
            [["P1_N", "P2_N"], ["P1_T", "P2_T"]]
        );
        let groups = [
            DesignGroup::new("Treated", 1),
            DesignGroup::new("Tumour", 1),
        ];
        assert_eq!(design_sample_names(&groups, true), [["P1_TR"], ["P1_TU"]]);
    }

    #[test]
    fn unpaired_names_keep_letters_digits_and_underscores() {
        let groups = [DesignGroup::new("IL-6 treated", 2)];
        assert_eq!(
            design_sample_names(&groups, false),
            [["IL_6_treated_1", "IL_6_treated_2"]]
        );
        let groups = [DesignGroup::new("  ", 1)];
        assert_eq!(design_sample_names(&groups, false), [["Group_1"]]);
    }

    #[test]
    fn read_quality_notes_say_where_human_reads_differ_from_the_plan() {
        let suggestion = |setting: &str, min_reads: Option<u64>| DesignSuggestion {
            rule: setting.into(),
            setting: setting.into(),
            label: setting.into(),
            group: "suggest".into(),
            suggest: String::new(),
            why: String::new(),
            sources: Vec::new(),
            rule_of_thumb: false,
            checked: "2026-12-06".into(),
            min_reads,
            paired: None,
            length_from: None,
        };
        let mut design = GuidedDesign::new(DesignStart::Planned);
        design.suggestions = vec![
            suggestion("strand", None),
            suggestion("reads", Some(20_000_000)),
        ];
        let sample = |name: &str, library: &str| crate::ReadsQualitySample {
            sample: name.into(),
            library_type: Some(library.into()),
            ..Default::default()
        };
        let mut quality = crate::ReadsQuality {
            route: Default::default(),
            summary: String::new(),
            samples: vec![sample("P1_N", "ISR"), sample("P1_T", "ISR")],
            median_reads: Some(25_000_000.0),
            median_percent_counted: None,
            warning_count: 0,
            checks: Vec::new(),
            table: String::new(),
            figures: Vec::new(),
            figure_notes: Vec::new(),
            multiqc_report: None,
        };
        assert!(design_quality_notes(&design, &quality).is_empty());
        quality.samples[1].library_type = Some("IU".into());
        quality.median_reads = Some(12_400_000.0);
        assert_eq!(
            design_quality_notes(&design, &quality),
            [
                "Planned stranded; Salmon found 1 of 2 samples unstranded. Ask the facility which kit it used.",
                "Planned at least 20 million reads per sample; the median is 12 million."
            ]
        );
        quality.samples[0].library_type = Some("IU".into());
        assert!(
            design_quality_notes(&design, &quality)[0].contains("found these reads unstranded")
        );
    }

    #[test]
    fn a_new_plan_starts_with_two_groups_of_three_and_nothing_picked() {
        let first = DesignAnswers::first();
        assert_eq!(first.total_samples(), 6);
        assert!(!first.complete());
    }

    #[test]
    fn batches_carry_on_from_one_group_to_the_next() {
        let groups = [
            DesignGroup::new("Control", 3),
            DesignGroup::new("Treated", 3),
        ];
        assert_eq!(design_batches(&groups, false, 2), [[1, 2, 1], [2, 1, 2]]);
        assert_eq!(design_batches(&groups, false, 3), [[1, 2, 3], [1, 2, 3]]);
        // A person's samples share a batch.
        let groups = [DesignGroup::new("Normal", 4), DesignGroup::new("Tumour", 4)];
        assert_eq!(
            design_batches(&groups, true, 2),
            [[1, 2, 1, 2], [1, 2, 1, 2]]
        );
    }

    #[test]
    fn the_batch_count_needs_in_batches_and_stays_within_what_can_be_spread() {
        let mut answers = DesignAnswers::first();
        answers.batches = Some(2);
        assert_eq!(answers.batch_count(), None);
        answers.collected = Some(DesignCollected::InBatches);
        assert_eq!(answers.batch_count(), Some(2));
        answers.batches = Some(9);
        assert_eq!(answers.batch_count(), Some(6));
        answers.paired = true;
        assert_eq!(answers.batch_count(), Some(3));
        answers.batches = None;
        assert_eq!(answers.batch_count(), None);
        // Read back from a record saved before the question.
        let old: DesignAnswers =
            serde_json::from_str(r#"{"groups":[],"collected":"in-batches"}"#).unwrap();
        assert_eq!(old.batches, None);
    }

    #[test]
    fn work_it_out_says_so_only_when_its_number_is_above_the_plan() {
        let mut answers = DesignAnswers::first();
        assert_eq!(
            design_work_it_out_line(&answers, 11, 2.0).as_deref(),
            Some("Your plan has 3 per group; Work It Out gives about 11 for a 2-fold change.")
        );
        assert_eq!(design_work_it_out_line(&answers, 3, 2.0), None);
        answers.groups[1].samples = 12;
        answers.paired = true;
        assert_eq!(
            design_work_it_out_line(&answers, 30, 1.5).as_deref(),
            Some(
                "Your smallest group, Control, has 3; Work It Out gives about 30 for a 1.5-fold change, though pairs need fewer."
            )
        );
        answers.groups[0].samples = 12;
        assert_eq!(design_work_it_out_line(&answers, 11, 2.0), None);
        answers.groups.clear();
        assert_eq!(design_work_it_out_line(&answers, 11, 2.0), None);
    }

    use proptest::prelude::*;

    fn plan() -> impl Strategy<Value = (Vec<DesignGroup>, bool, u32)> {
        (
            prop::collection::vec(0u32..30, 1..9),
            any::<bool>(),
            1u32..14,
        )
            .prop_map(|(sizes, paired, batches)| {
                let groups = sizes
                    .iter()
                    .enumerate()
                    .map(|(ix, n)| DesignGroup::new(&format!("Group {ix}"), *n))
                    .collect();
                (groups, paired, batches)
            })
    }

    /// How many of `numbers` fall in each of the batches 1..=`batches`.
    fn per_batch<'a>(numbers: impl IntoIterator<Item = &'a u32>, batches: u32) -> Vec<u32> {
        let mut counts = vec![0; batches as usize];
        for &number in numbers {
            counts[number as usize - 1] += 1;
        }
        counts
    }

    fn spread(counts: &[u32]) -> u32 {
        counts.iter().max().unwrap() - counts.iter().min().unwrap()
    }

    proptest! {
        /// Every sample gets a batch from 1 to the number of batches, and
        /// each group's samples are spread over them as evenly as they can
        /// be: no batch holds two more of a group than another does, so
        /// every batch has every group whenever the group is big enough.
        #[test]
        fn every_group_is_spread_over_the_batches_as_evenly_as_it_can_be(
            (groups, paired, batches) in plan(),
        ) {
            let numbers = design_batches(&groups, paired, batches);
            let names = design_sample_names(&groups, paired);
            prop_assert_eq!(numbers.len(), groups.len());
            for ((group, numbers), names) in groups.iter().zip(&numbers).zip(&names) {
                prop_assert_eq!(numbers.len(), names.len());
                prop_assert!(numbers.iter().all(|&n| (1..=batches).contains(&n)));
                let counts = per_batch(numbers, batches);
                prop_assert!(spread(&counts) <= 1, "{} over {}: {:?}", group.name, batches, counts);
                if group.samples >= batches {
                    prop_assert!(counts.iter().all(|&c| c > 0));
                }
            }
        }

        /// The batches hold as many as each other, give or take one: the
        /// samples, or when paired the people, each person's samples in
        /// one batch.
        #[test]
        fn the_batches_hold_as_many_as_each_other_give_or_take_one(
            (groups, paired, batches) in plan(),
        ) {
            let numbers = design_batches(&groups, paired, batches);
            if paired {
                let people = groups.iter().map(|g| g.samples).max().unwrap_or(0) as usize;
                let mut person_batch: Vec<Option<u32>> = vec![None; people];
                for numbers in &numbers {
                    for (person, &n) in numbers.iter().enumerate() {
                        let first = *person_batch[person].get_or_insert(n);
                        prop_assert_eq!(first, n, "person {} split over batches", person + 1);
                    }
                }
                let counts = per_batch(person_batch.iter().flatten(), batches);
                prop_assert!(spread(&counts) <= 1, "people over {}: {:?}", batches, counts);
            } else {
                let counts = per_batch(numbers.iter().flatten(), batches);
                prop_assert!(spread(&counts) <= 1, "samples over {}: {:?}", batches, counts);
            }
        }
    }
}
