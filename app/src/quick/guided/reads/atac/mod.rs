//! The first three screens of the Bulk ATAC-seq Guide.

mod figures;
pub(crate) mod inputs;
pub(crate) mod quality;
mod run;

use nsh_core::prelude::*;
use sandhill_proto::{AtacAssignment, AtacQuality, AtacReadGroups, ReadsSelection};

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
pub(crate) const QUALITY_PURPOSE: &str = "how good each sample’s library is";
pub(crate) const CONFIRM_FIRST: &str = "Confirm the groups to continue.";
pub(crate) const ONE_SAMPLE: &str = "With one sample there are no consensus regions, so no region counts or FRiP: the steps after Read quality need two or more samples with peaks. Start a new analysis with more samples to go on.";

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GroupField {
    pub sample: String,
    pub group: Signal<String>,
    pub replicate: Signal<String>,
}

impl GroupField {
    fn new(row: AtacAssignment) -> Self {
        Self {
            sample: row.sample,
            group: signal(row.group),
            replicate: signal(row.replicate.to_string()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Draft {
    pub selection: ReadsSelection,
    pub groups: Vec<GroupField>,
    pub pending: bool,
    pub edited: bool,
    pub from_sheet: bool,
}

impl Draft {
    fn new(selection: ReadsSelection, groups: AtacReadGroups) -> Self {
        Self {
            selection,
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
                Ok(AtacAssignment {
                    sample: sample.name.clone(),
                    group: fields.group.get_untracked(),
                    replicate,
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
