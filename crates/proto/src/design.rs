//! Experiment design, the first step of the Bulk RNA-seq Guide (Juanjose,
//! 2026-12-07, `docs/design/experiment-design-plan.md`): a few questions
//! about the samples and what the person wants to find, and Sandhill's
//! suggestions for preparing and sequencing them, each with its reason and
//! source. The rules live in the daemon (`assets/quick/design-rules.json`);
//! the app only draws what the daemon returns.

use serde::{Deserialize, Serialize};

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
    /// Work It Out's choices, when its panel was used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work_it_out: Option<WorkItOutChoice>,
}

impl DesignAnswers {
    /// A new plan's answers: nothing picked, Control 3 and Treated 3.
    pub fn first() -> Self {
        Self {
            groups: vec![
                DesignGroup::new("Control", 3),
                DesignGroup::new("Treated", 3),
            ],
            ..Self::default()
        }
    }

    /// Whether `quality` is asked as DV200 (FFPE tissue) rather than RIN.
    pub fn asks_dv200(&self) -> bool {
        self.samples != Some(DesignSamples::WholeBlood) && self.kept == Some(DesignKept::Ffpe)
    }

    /// Every question the suggestions need is answered.
    pub fn complete(&self) -> bool {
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
            && self.find.is_some()
            && self.rna.is_some()
            && self.amount.is_some()
            && self.collected.is_some()
            && !self.groups.is_empty()
            && self.groups.iter().all(|g| g.samples > 0)
    }

    /// The smallest planned group.
    pub fn smallest_group(&self) -> u32 {
        self.groups.iter().map(|g| g.samples).min().unwrap_or(0)
    }

    pub fn total_samples(&self) -> u32 {
        self.groups.iter().map(|g| g.samples).sum()
    }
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
}

/// Read quality's notes on how the counted reads differ from the plan
/// (`docs/design/experiment-design-plan.md`, section 6): stranded as every
/// rule suggests, and the reads' median against the suggestion's lower
/// bound. Notes only: today's checks decide warnings.
pub fn design_quality_notes(design: &GuidedDesign, quality: &crate::ReadsQuality) -> Vec<String> {
    let mut notes = Vec::new();
    let suggested = |setting: &str| design.suggestions.iter().find(|s| s.setting == setting);
    if suggested("strand").is_some() {
        let typed: Vec<&str> = quality
            .samples
            .iter()
            .filter_map(|s| s.library_type.as_deref())
            .collect();
        // Salmon's library types end in U when the reads are unstranded.
        let unstranded = typed.iter().filter(|t| t.ends_with('U')).count();
        if unstranded > 0 && unstranded == typed.len() {
            notes.push(
                "Planned stranded; Salmon found these reads unstranded. Ask the facility which kit it used."
                    .into(),
            );
        } else if unstranded > 0 {
            notes.push(format!(
                "Planned stranded; Salmon found {unstranded} of {} samples unstranded. Ask the facility which kit it used.",
                typed.len()
            ));
        }
    }
    if let (Some(least), Some(median)) = (
        suggested("reads").and_then(|s| s.min_reads),
        quality.median_reads,
    ) && median < least as f64
    {
        let millions = |n: f64| {
            let m = n / 1e6;
            if m >= 10.0 {
                format!("{m:.0}")
            } else {
                format!("{m:.1}")
            }
        };
        notes.push(format!(
            "Planned at least {} million reads per sample; the median is {} million.",
            millions(least as f64),
            millions(median)
        ));
    }
    notes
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

/// A group's suggested names for the tubes: `P1_N` … when paired (the
/// person, then the group's shortest distinct initial), else `Control_1` ….
/// Only letters, digits and underscores.
pub fn design_sample_names(groups: &[DesignGroup], paired: bool) -> Vec<Vec<String>> {
    let clean = |name: &str| -> String {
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
    };
    let names: Vec<String> = groups.iter().map(|g| clean(&g.name)).collect();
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
    pub const ALL: [Self; 3] = [Self::Fresh, Self::Frozen, Self::Ffpe];

    pub fn label(self) -> &'static str {
        match self {
            Self::Fresh => "Fresh",
            Self::Frozen => "Frozen",
            Self::Ffpe => "FFPE (fixed in paraffin)",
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
    pub const ALL: [Self; 4] = [
        Self::Changed,
        Self::LowExpressed,
        Self::Splicing,
        Self::NewTranscripts,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Changed => "Changed genes",
            Self::LowExpressed => "Low-expressed genes too",
            Self::Splicing => "Splicing and isoforms",
            Self::NewTranscripts => "New transcripts",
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
}
