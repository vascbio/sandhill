//! Study metadata and progress for starting a bulk analysis from NCBI GEO.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::QuickFactor;

/// The column added by loading counts together with their GEO annotation.
pub const GEO_SYMBOL_COLUMN: &str = "gene_symbol";

/// The derived grouping choice, rather than a GEO characteristics column.
pub const GEO_TITLE_GROUP: &str = "Title (before the number)";

/// GEO's sample source name, also available on linked BioSample records.
pub const GEO_SOURCE_NAME: &str = "source name";

/// GEO's sample description, used when identifying the authors' columns.
pub const GEO_DESCRIPTION: &str = "description";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoStudy {
    pub accession: String,
    pub url: String,
    pub title: String,
    pub organism: String,
    pub summary: String,
    /// For a ready study, only the samples present in the GEO counts.
    pub samples: Vec<GeoSample>,
    pub labels: Vec<String>,
    pub suggested_group: Option<String>,
    /// Linked sample details could not be read; only GEO labels are shown.
    #[serde(default)]
    pub biosample_unavailable: bool,
    pub availability: GeoAvailability,
    /// Supplementary count candidates, with compressed sizes when published.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub author_files: Vec<GeoAuthorFile>,
    /// Full series metadata; GEO's own count table may cover only part of it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub author_samples: Vec<GeoSample>,
    /// Bulk or single-cell, as GEO labels the libraries; the user can switch.
    #[serde(default)]
    pub kind: GeoKind,
    /// Each sample's filtered 10x files, in sample order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tenx: Vec<GeoTenx>,
    /// Samples without usable 10x files, with the reason.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tenx_skipped: Vec<GeoSkipped>,
    /// Whole-study single-cell files (`.h5ad`, `.rds`, big tables), listed
    /// so the user knows why the guided analysis can't use them yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub whole_study_files: Vec<GeoAuthorFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoSample {
    pub gsm: String,
    pub title: String,
    pub characteristics: BTreeMap<String, String>,
}

impl GeoSample {
    /// The value for either a real characteristic or the derived title choice.
    pub fn group_value(&self, label: &str) -> Option<&str> {
        if label == GEO_TITLE_GROUP {
            let title = self.title.trim_end();
            let stem = title.trim_end_matches(|c: char| c.is_ascii_digit());
            let group =
                stem.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '_' | '-' | '.'));
            (group.len() < stem.len() && stem.len() < title.len() && !group.is_empty())
                .then_some(group)
        } else {
            self.characteristics.get(label).map(String::as_str)
        }
    }
}

/// Whether at least two distinct values are recorded for a label.
pub fn geo_group_values_vary<'a>(
    samples: impl IntoIterator<Item = &'a GeoSample>,
    label: &str,
) -> bool {
    let mut values = samples
        .into_iter()
        .filter_map(|sample| sample.group_value(label));
    values
        .next()
        .is_some_and(|first| values.any(|value| value != first))
}

/// The index of the first control-like level, or the first level if none is control-like.
pub fn geo_reference<'a>(levels: impl IntoIterator<Item = &'a str>) -> Option<usize> {
    let mut levels = levels.into_iter();
    if control_level(levels.next()?) {
        Some(0)
    } else {
        Some(levels.position(control_level).map_or(0, |index| index + 1))
    }
}

fn control_level(level: &str) -> bool {
    let mut previous = "";
    for word in level
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        if [
            "control",
            "ctrl",
            "normal",
            "healthy",
            "untreated",
            "vehicle",
            "mock",
            "wildtype",
            "wt",
            "baseline",
            "nontumor",
        ]
        .iter()
        .any(|control| word.eq_ignore_ascii_case(control))
            || previous.eq_ignore_ascii_case("wild") && word.eq_ignore_ascii_case("type")
            || previous.eq_ignore_ascii_case("non") && word.eq_ignore_ascii_case("tumor")
            || previous.eq_ignore_ascii_case("no") && word.eq_ignore_ascii_case("treatment")
        {
            return true;
        }
        previous = word;
    }
    false
}

/// Group choices for the samples still ticked. A suggestion covers them
/// all with at least two members in every group.
#[derive(Default)]
pub struct GeoGroups<'a> {
    pub choices: Vec<&'a str>,
    pub suggested: Option<&'a str>,
}

pub fn geo_groups<'a>(
    samples: impl IntoIterator<Item = &'a GeoSample, IntoIter: Clone>,
) -> GeoGroups<'a> {
    let samples = samples.into_iter();
    let mut counts: BTreeMap<&str, HashMap<&str, usize>> = BTreeMap::new();
    let mut selected = 0;
    for sample in samples.clone() {
        selected += 1;
        for (label, value) in &sample.characteristics {
            if label != GEO_TITLE_GROUP {
                *counts.entry(label).or_default().entry(value).or_default() += 1;
            }
        }
        if let Some(value) = sample.group_value(GEO_TITLE_GROUP) {
            *counts
                .entry(GEO_TITLE_GROUP)
                .or_default()
                .entry(value)
                .or_default() += 1;
        }
    }
    let mut groups = GeoGroups::default();
    let mut best = (false, 0, false);
    for (label, values) in counts {
        let known = values.values().sum::<usize>();
        if values.len() < 2 || values.len() == known {
            continue;
        }
        groups.choices.push(label);
        let min = values.values().copied().min().unwrap_or(0);
        // A source name can name an existing partition without replacing it.
        let score = (label != GEO_SOURCE_NAME, min, label == GEO_TITLE_GROUP);
        if known == selected && min >= 2 && score > best && !sample_attribute(label) {
            groups.suggested = Some(label);
            best = score;
        }
    }
    if let Some(base) = groups.suggested {
        groups.suggested = groups
            .choices
            .iter()
            .copied()
            .filter_map(|label| Some((description_priority(label)?, label)))
            .filter(|&(_, label)| label == base || same_partition(samples.clone(), base, label))
            .min()
            .map(|(_, label)| label)
            .or(Some(base));
    }
    groups
}

/// Prefer the most explicit, descriptive labels when they name the same groups.
fn description_priority(label: &str) -> Option<usize> {
    let words = || label.split([' ', '_', '-']).filter(|word| !word.is_empty());
    [
        GEO_SOURCE_NAME,
        "disease",
        "tissue",
        "tissue source",
        "cell type",
        "treatment",
        "genotype",
        "condition",
    ]
    .iter()
    .position(|kind| {
        let mut label = words();
        kind.split(' ').all(|word| {
            label
                .next()
                .is_some_and(|part| part.eq_ignore_ascii_case(word))
        }) && label.next().is_none()
    })
}

fn same_partition<'a>(
    mut samples: impl Iterator<Item = &'a GeoSample>,
    base: &str,
    label: &str,
) -> bool {
    let mut forward = HashMap::new();
    let mut reverse = HashMap::new();
    samples.all(|sample| {
        let (Some(a), Some(b)) = (sample.group_value(base), sample.group_value(label)) else {
            return false;
        };
        forward.insert(a, b).is_none_or(|value| value == b)
            && reverse.insert(b, a).is_none_or(|value| value == a)
    })
}

/// Maps descriptive values to shorter group names, without changing the recorded
/// labels. An absent entry means the value is already the group name.
pub fn geo_group_names<'a>(
    samples: impl IntoIterator<Item = &'a GeoSample>,
    label: &str,
) -> HashMap<&'a str, &'a str> {
    if description_priority(label).is_none() {
        return HashMap::new();
    }
    let values: HashSet<_> = samples
        .into_iter()
        .filter_map(|sample| sample.group_value(label))
        .collect();
    let Some(&first) = values.iter().next().filter(|_| values.len() > 1) else {
        return HashMap::new();
    };
    let mut prefix = usize::MAX;
    let mut suffix = usize::MAX;
    let mut shortest = usize::MAX;
    for value in &values {
        prefix = first
            .split_whitespace()
            .zip(value.split_whitespace())
            .take(prefix)
            .take_while(|(a, b)| a.eq_ignore_ascii_case(b))
            .count();
        suffix = first
            .split_whitespace()
            .rev()
            .zip(value.split_whitespace().rev())
            .take(suffix)
            .take_while(|(a, b)| a.eq_ignore_ascii_case(b))
            .count();
        shortest = shortest.min(value.split_whitespace().count());
    }
    let spare = shortest.saturating_sub(1);
    prefix = prefix.min(spare);
    suffix = suffix.min(spare - prefix);
    if prefix == 0 && suffix == 0 {
        return HashMap::new();
    }
    let mut seen = HashSet::new();
    let mut names = HashMap::with_capacity(values.len());
    for value in values {
        let mut name = value.trim();
        for _ in 0..prefix {
            name = name
                .trim_start_matches(|c: char| !c.is_whitespace())
                .trim_start();
        }
        for _ in 0..suffix {
            name = name
                .trim_end_matches(|c: char| !c.is_whitespace())
                .trim_end();
        }
        if !seen.insert(name) {
            return HashMap::new();
        }
        names.insert(value, name);
    }
    names
}

/// Makes a factor using the display names from [`geo_group_names`].
/// Samples are in count-column order, with their identifiers in that table.
pub fn geo_factor<'a>(
    label: &str,
    samples: impl IntoIterator<Item = (&'a GeoSample, &'a str)>,
    names: &HashMap<&str, &str>,
) -> QuickFactor {
    let mut factor = QuickFactor::from_pairs(
        label.to_owned(),
        samples
            .into_iter()
            .filter_map(|(sample, id)| {
                let value = sample.group_value(label)?;
                let name = names.get(value).copied().unwrap_or(value);
                Some((id.to_owned(), name.to_owned()))
            })
            .collect(),
    );
    if let Some(reference) = geo_reference(factor.levels.iter().map(String::as_str)) {
        factor.levels[..=reference].rotate_right(1);
    }
    factor
}

/// Demographics and identifiers can be chosen by hand, but shouldn't be
/// mistaken for experimental conditions.
fn sample_attribute(label: &str) -> bool {
    let label = label.to_ascii_lowercase();
    if label == GEO_DESCRIPTION {
        return true;
    }
    let words = || {
        label
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty())
    };
    let person = |word| {
        matches!(
            word,
            "donor" | "patient" | "individual" | "subject" | "participant"
        )
    };
    if words().any(|word| matches!(word, "sex" | "gender" | "age")) {
        return true;
    }
    let mut tokens = words();
    if tokens
        .next()
        .is_some_and(|word| person(word) || matches!(word, "id" | "identifier"))
        && tokens.next().is_none()
    {
        return true;
    }
    let id = |word| {
        matches!(
            word,
            "id" | "identifier" | "num" | "number" | "code" | "name"
        )
    };
    if words().any(id) && words().any(|word| person(word) || word == "sample") {
        return true;
    }
    words().any(|word| {
        ["id", "identifier", "number", "code", "name"]
            .into_iter()
            .any(|suffix| {
                word.strip_suffix(suffix)
                    .is_some_and(|prefix| person(prefix) || prefix == "sample")
            })
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum GeoAvailability {
    Ready { genome: String },
    NoCounts,
    SuperSeries { parts: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoAuthorFile {
    pub name: String,
    pub url: String,
    pub bytes: Option<u64>,
    /// Present when GEO explicitly attaches this file to a sample.
    pub gsm: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum GeoAuthorChoice {
    File {
        url: String,
    },
    PerSample,
    /// One explicitly chosen file per sample, when GEO lists alternatives.
    PerSampleFiles {
        urls: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoAuthorPreview {
    pub name: String,
    pub genes: usize,
    pub columns: Vec<GeoAuthorColumn>,
    pub verdict: GeoAuthorVerdict,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoAuthorColumn {
    pub name: String,
    pub gsm: Option<String>,
    pub method: Option<GeoMatchMethod>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GeoMatchMethod {
    Exact,
    Normalized,
    SampleFile,
    Guess,
    User,
    Ai,
}

impl GeoMatchMethod {
    pub fn automatic(self) -> bool {
        matches!(self, Self::Exact | Self::Normalized | Self::SampleFile)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum GeoAuthorVerdict {
    Raw,
    Estimated { tool: String },
    Refused { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoAuthorMatch {
    /// Zero-based position in the preview, not a possibly repeated header.
    pub column: usize,
    pub gsm: String,
    pub method: GeoMatchMethod,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum GeoCountSource {
    #[default]
    Ready,
    Authors {
        /// The task identifier supplied when reading the preview.
        preview: String,
        matches: Vec<GeoAuthorMatch>,
    },
    /// A single-cell analysis from each kept sample's 10x files
    /// ([`GeoStudy::tenx`]; `docs/design/geo-single-cell-plan.md`).
    Tenx,
}

/// What a study holds, from GEO's library label for its samples
/// ("transcriptomic single cell") and its files (Juanjose, 2026-11-23,
/// `docs/design/geo-single-cell-plan.md`). The user can switch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GeoKind {
    #[default]
    Bulk,
    SingleCell,
}

/// One sample's filtered 10x files on GEO: the three matrix files
/// (barcodes, features or genes, matrix) or one filtered `.h5`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoTenx {
    pub gsm: String,
    pub files: Vec<GeoAuthorFile>,
    /// The files' compressed total, when GEO lists every size.
    pub bytes: Option<u64>,
}

/// A sample that can't join a single-cell analysis, and why in plain
/// words: "Only a raw matrix, with empty droplets."
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoSkipped {
    pub gsm: String,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GeoStage {
    LookingUp,
    Counts,
    Matrix,
    Annotation,
    Reading,
    /// A single-cell sample's 10x files.
    Files,
    Creating,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoProgress {
    pub stage: GeoStage,
    pub done: u64,
    /// The size of the current download, when GEO supplies it.
    pub total: Option<u64>,
    /// Which file of how many, counted from 1, when several are downloaded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<[u32; 2]>,
}

#[cfg(test)]
mod tests {
    use super::geo_reference;

    #[test]
    fn detects_control_levels_and_keeps_the_first_when_none_is_found() {
        for control in [
            "CONTROL",
            "ctrl",
            "Normal tissue",
            "Healthy donor",
            "untreated",
            "Vehicle (PBS)",
            "mock",
            "wild-type",
            "Wildtype",
            "WT",
            "baseline",
            "Non-tumor",
            "nontumor",
            "BMDM treated with vehicle",
            "No treatment",
        ] {
            assert_eq!(
                geo_reference(["Mechanical strain", control, "Control"]),
                Some(1),
                "{control}"
            );
        }
        for other in [
            "uncontrolled",
            "abnormal",
            "wildlife",
            "highway",
            "mocking",
            "control2",
            "newt",
            "No response to treatment",
        ] {
            assert_eq!(geo_reference([other, "Control"]), Some(1), "{other}");
        }
        assert_eq!(geo_reference(["Control", "Mock"]), Some(0));
        assert_eq!(geo_reference(["Mechanical strain", "Heat shock"]), Some(0));
        assert_eq!(geo_reference([]), None);
    }
}
