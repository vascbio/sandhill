//! The first three screens of the Bulk ATAC-seq Guide.

pub(crate) mod chip_inputs;
pub(crate) mod chip_quality;
pub(crate) mod cut_quality;
mod figures;
pub(crate) mod inputs;
pub(crate) mod quality;
mod run;

use nsh_core::prelude::*;
use sandhill_proto::{
    AtacAssignment, AtacQuality, AtacReadGroups, ChipChoice, ChipControlKind, ChipSuggestion,
    ReadsSelection,
};

pub(crate) const LATER_STEPS: [&str; 7] = [
    "Your samples",
    "Quality check",
    "Nearby genes",
    "Find changed regions",
    "Motifs",
    "Pathways",
    "Report",
];
/// Your samples' factor made from Your reads' groups.
pub(crate) const ATAC_GROUP: &str = "Group";
pub(crate) const READS_PURPOSE: &str = "the FASTQ files of each sample";
pub(crate) const PEAKS_PURPOSE: &str = "where each sample’s DNA is open";
/// ChIP-seq's, CUT&RUN's and CUT&Tag's: their peaks are where the antibody
/// bound, not open DNA.
pub(crate) const CHIP_PEAKS_PURPOSE: &str = "where the antibody bound";
pub(crate) const QUALITY_PURPOSE: &str = "how good each sample’s library is";
pub(crate) const CONFIRM_FIRST: &str = "Confirm the groups to continue.";
pub(crate) const ONE_SAMPLE: &str = "With one sample there are no consensus regions, so no region counts or FRiP: the steps after Read quality need two or more samples with peaks. Start a new analysis with more samples to go on.";

/// The group named as the control (Vehicle, Control, DMSO, Mock…) first,
/// as the reference the others are compared with; else the order stays
/// (Juanjose, 2026-12-09, Q1171). The same names Compare Groups guesses
/// from; Levels… still changes it.
pub(crate) fn reference_first(levels: &mut Vec<String>) {
    if let Some((named, crate::quick::measure::guess::ControlWhy::Named)) =
        crate::quick::measure::guess::control(levels)
        && let Some(at) = levels.iter().position(|level| *level == named)
    {
        let level = levels.remove(at);
        levels.insert(0, level);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GroupField {
    pub sample: String,
    pub group: Signal<String>,
    pub replicate: Signal<String>,
    /// ChIP-seq: the sample's antibody and its control's name.
    pub antibody: Signal<String>,
    pub control: Signal<String>,
    /// ChIP-seq: set on a control's row.
    pub control_kind: Signal<Option<ChipControlKind>>,
}

impl GroupField {
    fn new(row: AtacAssignment) -> Self {
        Self {
            sample: row.sample,
            group: signal(row.group),
            replicate: signal(row.replicate.to_string()),
            antibody: signal(row.antibody.unwrap_or_default()),
            control: signal(row.control.unwrap_or_default()),
            control_kind: signal(row.control_kind),
        }
    }

    pub(crate) fn is_control(&self) -> bool {
        self.control_kind.get_untracked().is_some()
    }
}

/// ChIP-seq's choices in Your reads (`docs/design/chip-cut-plan.md`,
/// section 7), with the guesses' reasons for unticking samples.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ChipDraft {
    pub choice: ChipChoice,
    pub antibodies: Vec<String>,
    pub unticked: Vec<(String, String)>,
    pub read_lengths: Vec<(String, u32)>,
    pub nothing_guessed: bool,
    /// What the antibody is against is still the guess from its name.
    pub target_guessed: bool,
    /// Samples whose `_1` and `_2` files may be two samples (Q1109).
    pub ends_differ: Vec<(String, String)>,
}

impl ChipDraft {
    pub(crate) fn from_suggestion(suggestion: &ChipSuggestion, choice: Option<ChipChoice>) -> Self {
        Self {
            target_guessed: choice.is_none(),
            choice: choice.unwrap_or_else(|| suggestion.choice.clone()),
            antibodies: suggestion.antibodies.clone(),
            unticked: suggestion.unticked.clone(),
            read_lengths: suggestion.read_lengths.clone(),
            nothing_guessed: suggestion.nothing_guessed,
            ends_differ: suggestion.ends_differ.clone(),
        }
    }

    /// Why a sample is unticked, when the guesses unticked it.
    pub(crate) fn reason(&self, sample: &str) -> Option<&str> {
        self.unticked
            .iter()
            .find(|(name, _)| name == sample)
            .map(|(_, reason)| reason.as_str())
    }
}

/// Each sample named in `split` as two single-end samples, its `_1` file's
/// reads and its `_2` file's, named after it with `_1` and `_2` (Q1109).
pub(crate) fn read_as_two(selection: &ReadsSelection, split: &[String]) -> ReadsSelection {
    let mut taken: std::collections::HashSet<String> = selection
        .samples
        .iter()
        .map(|sample| sample.name.to_ascii_lowercase())
        .collect();
    let mut unique = |base: String| {
        let mut name = base.clone();
        let mut n = 2;
        while !taken.insert(name.to_ascii_lowercase()) {
            name = format!("{base}_{n}");
            n += 1;
        }
        name
    };
    let mut out = selection.clone();
    out.samples = Vec::new();
    for sample in &selection.samples {
        let paired = sample.lanes.iter().all(|lane| lane.read2.is_some());
        if !paired || !split.contains(&sample.name) {
            out.samples.push(sample.clone());
            continue;
        }
        for end in [1, 2] {
            let mut one = sample.clone();
            one.name = unique(format!("{}_{end}", sample.name));
            one.included = true;
            for lane in &mut one.lanes {
                let read2 = lane.read2.take();
                if end == 2
                    && let Some(read2) = read2
                {
                    lane.read1 = read2;
                }
            }
            out.samples.push(one);
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Draft {
    pub selection: ReadsSelection,
    pub groups: Vec<GroupField>,
    pub pending: bool,
    pub edited: bool,
    pub from_sheet: bool,
    /// ChIP-seq, CUT&RUN or CUT&Tag.
    pub chip: Option<ChipDraft>,
}

impl Draft {
    fn new(selection: ReadsSelection, groups: AtacReadGroups) -> Self {
        Self {
            selection,
            chip: groups.chip.clone().map(|choice| ChipDraft {
                choice,
                ..ChipDraft::default()
            }),
            groups: groups
                .assignments
                .into_iter()
                .map(GroupField::new)
                .collect(),
            pending: groups.needs_confirmation,
            edited: false,
            from_sheet: false,
        }
    }

    /// Adds the guesses' rows for samples the record has none for (the
    /// ones unticked), and their reasons.
    fn add_suggestion(&mut self, suggestion: &ChipSuggestion) {
        for row in &suggestion.assignments {
            if !self.groups.iter().any(|field| field.sample == row.sample) {
                self.groups.push(GroupField::new(row.clone()));
            }
        }
        let choice = self.chip.as_ref().map(|chip| chip.choice.clone());
        let guessed = self.pending && !self.edited;
        let mut chip = ChipDraft::from_suggestion(suggestion, choice);
        chip.target_guessed = guessed;
        self.chip = Some(chip);
    }

    fn assignments(&self) -> Result<Vec<AtacAssignment>, String> {
        self.selection
            .samples
            .iter()
            .filter(|sample| sample.included)
            .map(|sample| {
                let fields = self
                    .groups
                    .iter()
                    .find(|row| row.sample == sample.name)
                    .ok_or_else(|| format!("Confirm a group and replicate for {}.", sample.name))?;
                if let Some(kind) = fields.control_kind.get_untracked() {
                    return Ok(AtacAssignment {
                        sample: sample.name.clone(),
                        control_kind: Some(kind),
                        ..AtacAssignment::default()
                    });
                }
                let replicate = fields
                    .replicate
                    .get_untracked()
                    .trim()
                    .parse()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| {
                        format!(
                            "Give {} a positive whole number for its replicate.",
                            sample.name
                        )
                    })?;
                let text = |value: Signal<String>| {
                    let value = value.get_untracked().trim().to_owned();
                    (!value.is_empty()).then_some(value)
                };
                Ok(AtacAssignment {
                    sample: sample.name.clone(),
                    group: fields.group.get_untracked(),
                    replicate,
                    antibody: self.chip.as_ref().and_then(|_| text(fields.antibody)),
                    control: self.chip.as_ref().and_then(|_| text(fields.control)),
                    control_kind: None,
                })
            })
            .collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct AtacGuide {
    pub draft: Option<Draft>,
    pub quality: Option<AtacQuality>,
    pub quality_error: Option<String>,
}

#[cfg(test)]
mod tests;
