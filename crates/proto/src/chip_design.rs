//! Experiment design for ChIP-seq, CUT&RUN and CUT&Tag (phase 5 of
//! `docs/design/chip-cut-plan.md`, approved as drawn on 2026-12-11,
//! Q1248 to Q1252; drawn in `docs/design/ui/chip-cut/p5-*`): the method or
//! Not decided yet, the antibody and what it is against, the control, the
//! cells, whether a change may cover the whole genome, and the libraries
//! the plan makes, each sample's control among them. The rules live in the
//! daemon (`assets/quick/design-rules.json`), as for the other kinds.

use serde::{Deserialize, Serialize};

use crate::{
    ChipControlKind, ChipMethod, ChipTarget, DesignAnswers, design_batches, design_sample_names,
    design_tube_name,
};

/// Experiment design's first question (Q1248): a method, or Not decided
/// yet, which shows the three side by side and keeps the sheet waiting
/// (Q1249).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChipPlanMethod {
    ChipSeq,
    CutRun,
    CutTag,
    NotDecided,
}

impl ChipPlanMethod {
    pub const ALL: [Self; 4] = [Self::ChipSeq, Self::CutRun, Self::CutTag, Self::NotDecided];

    pub const fn label(self) -> &'static str {
        match self {
            Self::ChipSeq => "ChIP-seq",
            Self::CutRun => "CUT&RUN",
            Self::CutTag => "CUT&Tag",
            Self::NotDecided => "Not decided yet",
        }
    }

    /// The method, once one is picked.
    pub const fn method(self) -> Option<ChipMethod> {
        match self {
            Self::ChipSeq => Some(ChipMethod::ChipSeq),
            Self::CutRun => Some(ChipMethod::CutRun),
            Self::CutTag => Some(ChipMethod::CutTag),
            Self::NotDecided => None,
        }
    }

    pub const fn of(method: ChipMethod) -> Self {
        match method {
            ChipMethod::ChipSeq => Self::ChipSeq,
            ChipMethod::CutRun => Self::CutRun,
            ChipMethod::CutTag => Self::CutTag,
        }
    }
}

/// How many cells each sample has: ChIP-seq's million and CUT&Tag's
/// hundreds apart, so not ATAC-seq's bands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChipCells {
    #[serde(rename = "1-million-or-more")]
    FromMillion,
    #[serde(rename = "100000-to-1-million")]
    From100000,
    #[serde(rename = "5000-to-100000")]
    From5000,
    #[serde(rename = "under-5000")]
    Under5000,
    #[serde(rename = "not-counted")]
    NotCounted,
}

impl ChipCells {
    pub const ALL: [Self; 5] = [
        Self::FromMillion,
        Self::From100000,
        Self::From5000,
        Self::Under5000,
        Self::NotCounted,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::FromMillion => "1 million or more",
            Self::From100000 => "100,000 to 1 million",
            Self::From5000 => "5,000 to 100,000",
            Self::Under5000 => "Under 5,000",
            Self::NotCounted => "Not counted yet",
        }
    }

    /// As a sentence says it: "5,000 to 100,000 cells".
    pub const fn words(self) -> &'static str {
        match self {
            Self::FromMillion => "1 million cells or more",
            Self::From100000 => "100,000 to 1 million cells",
            Self::From5000 => "5,000 to 100,000 cells",
            Self::Under5000 => "under 5,000 cells",
            Self::NotCounted => "cells not counted yet",
        }
    }
}

/// "Across the genome": could the treatment change how much the antibody's
/// target binds everywhere at once? Then a spike-in is suggested.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChipAcross {
    No,
    Yes,
}

impl ChipAcross {
    pub const ALL: [Self; 2] = [Self::No, Self::Yes];

    pub const fn label(self) -> &'static str {
        match self {
            Self::No => "No, or only at some places",
            Self::Yes => "Yes, or I don’t know",
        }
    }
}

/// ChIP-seq's, CUT&RUN's and CUT&Tag's own answers, beside the samples,
/// how they are kept, the organism, the groups and the batches.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChipPlan {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<ChipPlanMethod>,
    /// What the antibody recognises: `AR`, `H3K27me3`. One in an analysis
    /// (Q978).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub antibody: String,
    /// What it is against, when picked; else guessed from its name by Your
    /// reads' rules (ENCODE's lists).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<ChipTarget>,
    /// CUT&RUN's and CUT&Tag's control: IgG until Input DNA is picked
    /// (Q1250). ChIP-seq's is always Input DNA (Q984).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control: Option<ChipControlKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cells: Option<ChipCells>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub across: Option<ChipAcross>,
}

impl ChipPlan {
    /// The method, once one is picked (not Not decided yet).
    pub fn decided(&self) -> Option<ChipMethod> {
        self.method.and_then(ChipPlanMethod::method)
    }

    pub fn antibody(&self) -> &str {
        self.antibody.trim()
    }

    /// What the antibody is against: as picked, else as guessed.
    pub fn target(&self) -> ChipTarget {
        self.target
            .unwrap_or_else(|| ChipTarget::guess(self.antibody()))
    }

    /// The control's kind for the method picked; none while not decided.
    pub fn control_kind(&self) -> Option<ChipControlKind> {
        let method = self.decided()?;
        Some(if method.is_cut() {
            self.control.unwrap_or(ChipControlKind::Igg)
        } else {
            ChipControlKind::InputDna
        })
    }

    /// More than one antibody named ("AR and FOXA1"): one antibody in an
    /// analysis (Q978), so the plan says to plan each as its own.
    pub fn several_antibodies(&self) -> bool {
        let name = self.antibody();
        name.contains([',', ';', '/', '+', '&'])
            || name
                .split_whitespace()
                .any(|word| word.eq_ignore_ascii_case("and"))
    }
}

/// The three methods side by side while the method isn't decided (Q1249):
/// the ones that fit best, the heading naming them, and each row's cell
/// for ChIP-seq, CUT&RUN and CUT&Tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChipCompare {
    pub best: Vec<ChipMethod>,
    /// "CUT&RUN fits these answers best: 5,000 to 100,000 cells, and a
    /// transcription factor."
    pub heading: String,
    pub rows: Vec<ChipCompareRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChipCompareRow {
    /// "Cells", "This antibody", …
    pub label: String,
    /// One for each of [`ChipMethod::ALL`], in its order.
    pub cells: Vec<ChipCompareCell>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChipCompareCell {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<ChipCompareMark>,
}

/// A cell's mark: it suits these answers, or it is a reason against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChipCompareMark {
    Ok,
    Warn,
}

/// How many samples and controls a ChIP-seq, CUT&RUN or CUT&Tag run has
/// done, as the notification says it (Q1251): "3 of 6 samples and both
/// controls", "6 samples and 2 controls" when all are done and `all`.
pub fn chip_done_words(
    done: usize,
    samples: usize,
    controls_done: usize,
    controls: usize,
) -> String {
    let plural =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let samples_part = format!("{done} of {}", plural(samples, "sample", "samples"));
    if controls == 0 {
        return samples_part;
    }
    let controls_part = if controls_done == controls {
        match controls {
            1 => "the control".to_owned(),
            2 => "both controls".to_owned(),
            n => format!("all {n} controls"),
        }
    } else {
        format!(
            "{controls_done} of {}",
            plural(controls, "control", "controls")
        )
    };
    format!("{samples_part} and {controls_part}")
}

/// Read quality's line from a CUT&RUN plan that planned *E. coli* DNA
/// (phase 5: "Planned E. coli DNA; R1881_2 has 412 E. coli reads."): the
/// libraries under nf-core's 1,000 spike-in reads, beside Read quality's
/// own warning about them (Q1207), which says what to do. None when the
/// plan didn't plan it or every library has enough.
pub fn design_chip_quality_note(
    design: &crate::GuidedDesign,
    quality: &crate::AtacQuality,
) -> Option<String> {
    let answers = design.answers.as_ref().filter(|a| a.chip_cut())?;
    let chip = answers.chip.as_ref()?;
    if chip.decided() != Some(ChipMethod::CutRun) || chip.across != Some(crate::ChipAcross::Yes) {
        return None;
    }
    let thin: Vec<(&str, u64)> = quality
        .samples
        .iter()
        .filter_map(|s| s.spike_in_reads.map(|n| (s.sample.as_str(), n)))
        .filter(|(_, n)| *n < 1_000)
        .collect();
    let and = |items: Vec<String>| match items.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    match thin.as_slice() {
        [] => None,
        [(name, n)] => Some(format!(
            "Planned E. coli DNA; {name} has {n} E. coli reads."
        )),
        many => Some(format!(
            "Planned E. coli DNA; {} have {} E. coli reads.",
            and(many.iter().map(|(name, _)| (*name).to_owned()).collect()),
            and(many.iter().map(|(_, n)| n.to_string()).collect())
        )),
    }
}

/// One library of a ChIP-seq, CUT&RUN or CUT&Tag plan, as the sheet and
/// `design/samples.csv` list it: the samples, then the controls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChipLibrary {
    pub name: String,
    /// The sample's group and its number in it; none for a control.
    pub group: Option<String>,
    pub replicate: Option<u32>,
    /// The antibody's name, or `IgG` or `Input` on a control's row, which
    /// is how Your reads' own sheet tells a control.
    pub antibody: String,
    /// A sample's control, by its name.
    pub control: Option<String>,
    /// Set on a control's own row.
    pub control_kind: Option<ChipControlKind>,
    /// From 1, when the number of batches is set.
    pub batch: Option<u32>,
}

impl ChipLibrary {
    pub fn is_control(&self) -> bool {
        self.control_kind.is_some()
    }
}

/// The word a control's name and antibody cell carry.
pub const fn control_word(kind: ChipControlKind) -> &'static str {
    match kind {
        ChipControlKind::Igg => "IgG",
        ChipControlKind::InputDna => "Input",
    }
}

/// The libraries a ChIP-seq, CUT&RUN or CUT&Tag plan makes: each group's
/// samples, named as for the other kinds, then a control for each group
/// in each batch (`Vehicle_IgG`; `Normal_Input_b1` when the batches are
/// set), each sample's control the one of its group and batch. No control
/// while the method isn't decided.
pub fn design_chip_libraries(answers: &DesignAnswers) -> Vec<ChipLibrary> {
    let Some(chip) = answers.chip.as_ref() else {
        return Vec::new();
    };
    let kind = chip.control_kind();
    let batches = answers.batch_count();
    let dealt = batches.map(|n| design_batches(&answers.groups, false, n));
    let names = design_sample_names(&answers.groups, false);
    let control_name = |group: &str, batch: Option<u32>, kind: ChipControlKind| {
        let mut name = format!("{}_{}", design_tube_name(group), control_word(kind));
        if let (Some(batch), Some(n)) = (batch, batches)
            && n > 1
        {
            name.push_str(&format!("_b{batch}"));
        }
        name
    };
    let mut samples = Vec::new();
    let mut controls: Vec<ChipLibrary> = Vec::new();
    for (ix, (group, names)) in answers.groups.iter().zip(names).enumerate() {
        let group_batches = dealt.as_ref().map(|d| &d[ix]);
        for (n, name) in names.into_iter().enumerate() {
            let batch = group_batches.and_then(|b| b.get(n).copied());
            let control = kind.map(|kind| control_name(&group.name, batch, kind));
            samples.push(ChipLibrary {
                name,
                group: Some(group.name.trim().to_owned()),
                replicate: Some(n as u32 + 1),
                antibody: chip.antibody().to_owned(),
                control: control.clone(),
                control_kind: None,
                batch,
            });
            if let (Some(kind), Some(control)) = (kind, control)
                && !controls.iter().any(|c| c.name == control)
            {
                controls.push(ChipLibrary {
                    name: control,
                    group: None,
                    replicate: None,
                    antibody: control_word(kind).to_owned(),
                    control: None,
                    control_kind: Some(kind),
                    batch,
                });
            }
        }
    }
    // Each group's controls in batch order, as the groups come.
    controls.sort_by_key(|c| {
        let group = samples
            .iter()
            .position(|s| s.control.as_deref() == Some(c.name.as_str()))
            .and_then(|at| samples[at].group.clone())
            .and_then(|g| answers.groups.iter().position(|x| x.name.trim() == g));
        (group, c.batch)
    });
    samples.extend(controls);
    samples
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DesignCollected, DesignGroup, GuidedKind};

    fn plan(method: ChipPlanMethod, groups: &[(&str, u32)]) -> DesignAnswers {
        let mut answers = DesignAnswers::first_for(GuidedKind::ChipCut);
        answers.groups = groups
            .iter()
            .map(|(name, n)| DesignGroup::new(name, *n))
            .collect();
        let chip = answers.chip.get_or_insert_default();
        chip.method = Some(method);
        chip.antibody = "AR".into();
        answers
    }

    #[test]
    fn a_cut_and_run_plan_has_an_igg_for_each_group_after_its_samples() {
        let answers = plan(ChipPlanMethod::CutRun, &[("Vehicle", 3), ("R1881", 3)]);
        let libraries = design_chip_libraries(&answers);
        let names: Vec<&str> = libraries.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Vehicle_1",
                "Vehicle_2",
                "Vehicle_3",
                "R1881_1",
                "R1881_2",
                "R1881_3",
                "Vehicle_IgG",
                "R1881_IgG"
            ]
        );
        assert_eq!(libraries[4].control.as_deref(), Some("R1881_IgG"));
        assert_eq!(libraries[4].replicate, Some(2));
        assert_eq!(libraries[6].antibody, "IgG");
        assert_eq!(libraries[6].group, None);
        assert_eq!(libraries[6].control_kind, Some(ChipControlKind::Igg));
    }

    #[test]
    fn chip_seq_in_two_batches_has_an_input_for_each_group_in_each_batch() {
        let mut answers = plan(ChipPlanMethod::ChipSeq, &[("Normal", 3), ("Tumour", 3)]);
        answers.collected = Some(DesignCollected::InBatches);
        answers.batches = Some(2);
        let libraries = design_chip_libraries(&answers);
        let controls: Vec<(&str, Option<u32>)> = libraries
            .iter()
            .filter(|l| l.is_control())
            .map(|l| (l.name.as_str(), l.batch))
            .collect();
        assert_eq!(
            controls,
            [
                ("Normal_Input_b1", Some(1)),
                ("Normal_Input_b2", Some(2)),
                ("Tumour_Input_b1", Some(1)),
                ("Tumour_Input_b2", Some(2))
            ]
        );
        for sample in libraries.iter().filter(|l| !l.is_control()) {
            let control = sample.control.as_deref().unwrap();
            let group = sample.group.as_deref().unwrap();
            assert!(control.starts_with(group), "{sample:?}");
            assert!(control.ends_with(&format!("_b{}", sample.batch.unwrap())));
        }
    }

    #[test]
    fn the_notification_says_the_samples_and_the_controls_apart() {
        assert_eq!(
            chip_done_words(3, 6, 2, 2),
            "3 of 6 samples and both controls"
        );
        assert_eq!(chip_done_words(1, 1, 1, 1), "1 of 1 sample and the control");
        assert_eq!(
            chip_done_words(6, 6, 4, 4),
            "6 of 6 samples and all 4 controls"
        );
        assert_eq!(
            chip_done_words(2, 6, 1, 4),
            "2 of 6 samples and 1 of 4 controls"
        );
        assert_eq!(chip_done_words(2, 6, 0, 0), "2 of 6 samples");
    }

    #[test]
    fn read_quality_says_which_libraries_carry_too_little_of_the_planned_e_coli() {
        let mut answers = plan(ChipPlanMethod::CutRun, &[("Vehicle", 2), ("R1881", 2)]);
        answers.chip.as_mut().unwrap().across = Some(crate::ChipAcross::Yes);
        let design = crate::GuidedDesign {
            answers: Some(answers),
            ..crate::GuidedDesign::new(crate::DesignStart::Planned)
        };
        let row = |name: &str, n: u64| crate::AtacQualitySample {
            sample: name.into(),
            spike_in_reads: Some(n),
            ..Default::default()
        };
        let mut quality: crate::AtacQuality = serde_json::from_value(serde_json::json!({
            "sentence": "",
            "samples": [],
            "notes": [],
            "table": "",
            "multiqc_report": null,
            "ataqv_report": null
        }))
        .unwrap();
        quality.samples = vec![
            row("Vehicle_1", 31_600),
            row("R1881_2", 412),
            row("Vehicle_IgG", 113_100),
        ];
        assert_eq!(
            design_chip_quality_note(&design, &quality).as_deref(),
            Some("Planned E. coli DNA; R1881_2 has 412 E. coli reads.")
        );
        quality.samples.push(row("R1881_1", 640));
        assert_eq!(
            design_chip_quality_note(&design, &quality).as_deref(),
            Some("Planned E. coli DNA; R1881_2 and R1881_1 have 412 and 640 E. coli reads.")
        );
        // Not planned, or enough in every library: nothing to say.
        let mut unplanned = design.clone();
        unplanned
            .answers
            .as_mut()
            .unwrap()
            .chip
            .as_mut()
            .unwrap()
            .across = Some(crate::ChipAcross::No);
        assert_eq!(design_chip_quality_note(&unplanned, &quality), None);
        quality
            .samples
            .retain(|s| s.spike_in_reads.unwrap_or(0) >= 1_000);
        assert_eq!(design_chip_quality_note(&design, &quality), None);
    }

    #[test]
    fn not_decided_yet_plans_no_control() {
        let answers = plan(ChipPlanMethod::NotDecided, &[("Before", 3), ("On drug", 3)]);
        let libraries = design_chip_libraries(&answers);
        assert_eq!(libraries.len(), 6);
        assert!(libraries.iter().all(|l| l.control.is_none()));
    }

    #[test]
    fn the_target_is_guessed_until_picked_and_the_control_follows_the_method() {
        let mut chip = ChipPlan {
            method: Some(ChipPlanMethod::CutTag),
            antibody: " H3K27me3 ".into(),
            ..ChipPlan::default()
        };
        assert_eq!(chip.target(), ChipTarget::BroadMark);
        assert_eq!(chip.control_kind(), Some(ChipControlKind::Igg));
        chip.control = Some(ChipControlKind::InputDna);
        assert_eq!(chip.control_kind(), Some(ChipControlKind::InputDna));
        chip.method = Some(ChipPlanMethod::ChipSeq);
        chip.control = Some(ChipControlKind::Igg);
        assert_eq!(chip.control_kind(), Some(ChipControlKind::InputDna));
        chip.target = Some(ChipTarget::SharpMark);
        assert_eq!(chip.target(), ChipTarget::SharpMark);
        chip.antibody = "AR".into();
        chip.target = None;
        assert_eq!(chip.target(), ChipTarget::Factor);
        assert!(!chip.several_antibodies());
        chip.antibody = "AR and FOXA1".into();
        assert!(chip.several_antibodies());
    }
}
