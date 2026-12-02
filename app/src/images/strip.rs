//! The analysis's fields for the strip under the picture (`v-tab`,
//! `v-flagged`): grouped by sample, each sample's group, which Image
//! quality flagged and which were left out, the filter and the keys'
//! steps. Read from the analysis record (`GuidedAnalysis.imaging`).

use sandhill_proto::{GuidedImaging, ImageCheck, ImageCheckStatus};

/// Image quality's checks about one field's own pixels. The others
/// (`settings`, `balance`, `channel_order`, `display_copies`) are about
/// the experiment and name every field of a group, so they flag none.
pub const PER_FIELD_CHECKS: [&str; 6] = [
    "saturation",
    "focus",
    "uneven_light",
    "background",
    "dim",
    "autofluorescence",
];

/// Whether `check` flags the fields it names: a warning about a field's
/// own pixels.
pub fn flags(check: &ImageCheck) -> bool {
    check.status == ImageCheckStatus::Warning && PER_FIELD_CHECKS.contains(&check.id.as_str())
}

/// One field in the strip.
#[derive(Clone, Debug, PartialEq)]
pub struct StripField {
    pub id: String,
    pub sample: String,
    pub group: Option<String>,
    /// Named by one of Image quality's warnings about its own pixels
    /// ([`flags`]).
    pub flagged: bool,
    /// Left out, with a reason (`exclusion`).
    pub left_out: bool,
    /// Its first plane's file in the project (`data/P01_T_field03.czi`),
    /// which names its tab.
    pub file: String,
    /// Its name and folder when the name repeats between folders
    /// ("mcf-z-stacks-03212011_a01_s1 · z_00"), so the bar says which.
    pub named: Option<String>,
}

/// What the strip shows.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Flagged,
    LeftOut,
    Sample(String),
    Group(String),
}

impl Filter {
    /// The dropdown's words.
    pub fn label(&self) -> String {
        match self {
            Filter::All => "All fields".into(),
            Filter::Flagged => "Flagged fields".into(),
            Filter::LeftOut => "Left out".into(),
            Filter::Sample(s) | Filter::Group(s) => s.clone(),
        }
    }
}

/// The analysis's fields in the record's order, with its samples and
/// groups in order.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Strip {
    pub fields: Vec<StripField>,
    pub samples: Vec<String>,
    pub groups: Vec<String>,
}

impl Strip {
    pub fn from_imaging(imaging: &GuidedImaging) -> Strip {
        Strip::corrected(imaging, &[])
    }

    /// As [`Strip::from_imaging`], without the checks a correction has
    /// dealt with: uneven light once every field is flat-field corrected.
    pub fn corrected(imaging: &GuidedImaging, done: &[&str]) -> Strip {
        let flagged: Vec<&str> = imaging
            .quality
            .iter()
            .flat_map(|q| &q.checks)
            .filter(|c| flags(c) && !done.contains(&c.id.as_str()))
            .flat_map(|c| {
                c.fields
                    .iter()
                    .map(String::as_str)
                    .chain(c.findings.iter().map(|f| f.field.as_str()))
            })
            .collect();
        let group_of = |sample: &str| -> Option<String> {
            let factor = imaging.samples.group_factor.as_ref()?;
            imaging
                .samples
                .rows
                .iter()
                .find(|r| r.sample == sample)?
                .factors
                .get(factor)
                .filter(|g| !g.is_empty())
                .cloned()
        };
        let mut named = crate::quick::guided::images::words::names_in_folders(imaging);
        let fields: Vec<StripField> = imaging
            .fields
            .iter()
            .filter(|f| !f.thumbnail)
            .map(|f| {
                let sample = if f.sample.is_empty() {
                    f.name.clone()
                } else {
                    f.sample.clone()
                };
                StripField {
                    id: f.id.clone(),
                    group: group_of(&sample),
                    sample,
                    flagged: flagged.contains(&f.id.as_str()),
                    left_out: f.exclusion.is_some(),
                    file: f.planes.first().map(|p| p.file.clone()).unwrap_or_default(),
                    named: named.remove(&f.id),
                }
            })
            .collect();
        // Samples in the sample table's order, then any others (controls)
        // as their fields come.
        let mut samples: Vec<String> = imaging
            .samples
            .rows
            .iter()
            .map(|r| r.sample.clone())
            .filter(|s| fields.iter().any(|f| f.sample == *s))
            .collect();
        for f in &fields {
            if !samples.contains(&f.sample) {
                samples.push(f.sample.clone());
            }
        }
        let mut groups = Vec::new();
        for s in &samples {
            if let Some(g) = fields
                .iter()
                .find(|f| f.sample == *s)
                .and_then(|f| f.group.clone())
                && !groups.contains(&g)
            {
                groups.push(g);
            }
        }
        Strip {
            fields,
            samples,
            groups,
        }
    }

    pub fn field(&self, id: &str) -> Option<&StripField> {
        self.fields.iter().find(|f| f.id == id)
    }

    fn passes(&self, field: &StripField, filter: &Filter) -> bool {
        match filter {
            Filter::All => true,
            Filter::Flagged => field.flagged,
            Filter::LeftOut => field.left_out,
            Filter::Sample(s) => field.sample == *s,
            Filter::Group(g) => field.group.as_deref() == Some(g.as_str()),
        }
    }

    /// The strip's groups under `filter`: each sample with its fields'
    /// indices, samples without a field shown left out.
    pub fn shown(&self, filter: &Filter) -> Vec<(String, Vec<usize>)> {
        self.samples
            .iter()
            .filter_map(|s| {
                let ix: Vec<usize> = self
                    .fields
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.sample == *s && self.passes(f, filter))
                    .map(|(i, _)| i)
                    .collect();
                (!ix.is_empty()).then(|| (s.clone(), ix))
            })
            .collect()
    }

    /// The fields shown, in the strip's order.
    fn order(&self, filter: &Filter) -> Vec<usize> {
        self.shown(filter)
            .into_iter()
            .flat_map(|(_, ix)| ix)
            .collect()
    }

    /// Where the strip puts `id` among all fields (its sample's order).
    fn position(&self, id: &str) -> Option<usize> {
        self.order(&Filter::All)
            .iter()
            .position(|&i| self.fields[i].id == id)
    }

    /// The field `delta` places from `current` among those shown (← and
    /// →), stopping at the ends; from a field not shown, the first shown
    /// after (or before) it.
    pub fn step(&self, filter: &Filter, current: &str, delta: i32) -> Option<String> {
        let order = self.order(filter);
        if order.is_empty() {
            return None;
        }
        if let Some(at) = order.iter().position(|&i| self.fields[i].id == current) {
            let to = at as i64 + i64::from(delta);
            if to < 0 || to >= order.len() as i64 {
                return None;
            }
            return Some(self.fields[order[to as usize]].id.clone());
        }
        let here = self.position(current)?;
        let all = self.order(&Filter::All);
        let place = |i: usize| all.iter().position(|&j| j == i).unwrap_or(0);
        let found = if delta >= 0 {
            order.iter().find(|&&i| place(i) > here)
        } else {
            order.iter().rev().find(|&&i| place(i) < here)
        };
        found.map(|&i| self.fields[i].id.clone())
    }

    /// The next or previous sample's field (↑ and ↓) at the same place in
    /// its sample where it has one, else its last.
    pub fn step_sample(&self, filter: &Filter, current: &str, delta: i32) -> Option<String> {
        let groups = self.shown(filter);
        let field = self.field(current)?;
        let at = groups
            .iter()
            .position(|(s, _)| *s == field.sample)
            .map(|g| g as i64)
            .unwrap_or_else(|| {
                // A sample not shown: the next shown after it.
                let here = self
                    .samples
                    .iter()
                    .position(|s| *s == field.sample)
                    .unwrap_or(0);
                let after = groups
                    .iter()
                    .position(|(s, _)| self.samples.iter().position(|x| x == s) > Some(here));
                // Stepping forward lands on it; back, on the one before.
                after
                    .map(|g| g as i64 - i64::from(delta > 0))
                    .unwrap_or(groups.len() as i64)
            });
        let to = at + i64::from(delta);
        if to < 0 || to >= groups.len() as i64 {
            return None;
        }
        let index = groups
            .iter()
            .find(|(s, _)| *s == field.sample)
            .and_then(|(_, ix)| ix.iter().position(|&i| self.fields[i].id == current))
            .unwrap_or(0);
        let (_, ix) = &groups[to as usize];
        let pick = ix[index.min(ix.len() - 1)];
        Some(self.fields[pick].id.clone())
    }

    /// The next flagged field after `current` in the strip's order,
    /// going round to the first.
    pub fn next_flagged(&self, current: &str) -> Option<String> {
        let order = self.order(&Filter::All);
        let here = self.position(current).unwrap_or(0);
        let n = order.len();
        (1..=n)
            .map(|k| order[(here + k) % n])
            .find(|&i| self.fields[i].flagged && self.fields[i].id != current)
            .map(|i| self.fields[i].id.clone())
    }

    /// `id`'s place in its sample and how many fields the sample has
    /// ("field 3 of 6").
    pub fn in_sample(&self, id: &str) -> Option<(usize, usize)> {
        let field = self.field(id)?;
        let same: Vec<&StripField> = self
            .fields
            .iter()
            .filter(|f| f.sample == field.sample)
            .collect();
        Some((same.iter().position(|f| f.id == id)?, same.len()))
    }

    /// The filter's choices: All, Flagged, Left out, each sample, each
    /// group (an empty name between parts is a line).
    pub fn filters(&self) -> Vec<Option<Filter>> {
        let mut out = vec![
            Some(Filter::All),
            Some(Filter::Flagged),
            Some(Filter::LeftOut),
        ];
        if !self.samples.is_empty() {
            out.push(None);
            out.extend(self.samples.iter().map(|s| Some(Filter::Sample(s.clone()))));
        }
        if !self.groups.is_empty() {
            out.push(None);
            out.extend(self.groups.iter().map(|g| Some(Filter::Group(g.clone()))));
        }
        out
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::images::words::tests::field;
    use sandhill_proto::{ImageCheck, ImageFinding, ImageQuality, ImageSample, ImageSamples};
    use std::collections::BTreeMap;

    /// Four samples, two per group, 3 fields each; P02_T's first flagged
    /// for saturation, P01_N's second left out.
    pub(crate) fn imaging() -> GuidedImaging {
        let mut fields = Vec::new();
        for sample in ["P01_N", "P01_T", "P02_N", "P02_T"] {
            for i in 1..=3 {
                let mut f = field(&format!("{sample}-{i}"), sample);
                f.planes[0].file = format!("data/{sample}_field0{i}.czi");
                fields.push(f);
            }
        }
        fields[1].exclusion = Some("Folded tissue".into());
        let rows = ["P01_N", "P01_T", "P02_N", "P02_T"]
            .iter()
            .map(|s| ImageSample {
                sample: s.to_string(),
                fields: 3,
                usable_fields: 3,
                keep: true,
                factors: BTreeMap::from([(
                    "tissue".to_string(),
                    if s.ends_with('T') { "Tumour" } else { "Normal" }.to_string(),
                )]),
            })
            .collect();
        // The settings differ by group: a warning about the experiment
        // that names every tumour field, and flags none of them.
        let tumour: Vec<String> = fields
            .iter()
            .filter(|f| f.sample.ends_with('T'))
            .map(|f| f.id.clone())
            .collect();
        GuidedImaging {
            fields,
            samples: ImageSamples {
                group_factor: Some("tissue".into()),
                rows,
                ..Default::default()
            },
            quality: Some(ImageQuality {
                fields_checked: 12,
                checks: vec![
                    ImageCheck {
                        id: "settings".into(),
                        status: ImageCheckStatus::Warning,
                        text: String::new(),
                        fields: tumour,
                        findings: vec![],
                    },
                    ImageCheck {
                        id: "saturation".into(),
                        status: ImageCheckStatus::Warning,
                        text: String::new(),
                        fields: vec![],
                        findings: vec![ImageFinding {
                            field: "P02_T-1".into(),
                            channel: Some(1),
                            value: None,
                            limit: None,
                            example_field: None,
                            points: vec![],
                        }],
                    },
                    // A note flags nothing.
                    ImageCheck {
                        id: "dim".into(),
                        status: ImageCheckStatus::Note,
                        text: String::new(),
                        fields: vec!["P01_N-1".into()],
                        findings: vec![],
                    },
                ],
                settings_by_group: vec![],
                needs_settings_confirmation: false,
                suggest_exclude_autofluorescence: false,
            }),
            ..Default::default()
        }
    }

    #[test]
    fn fields_group_by_sample_with_their_group_flags_and_exclusions() {
        let strip = Strip::from_imaging(&imaging());
        assert_eq!(strip.samples, vec!["P01_N", "P01_T", "P02_N", "P02_T"]);
        assert_eq!(strip.groups, vec!["Normal", "Tumour"]);
        let shown = strip.shown(&Filter::All);
        assert_eq!(shown.len(), 4);
        assert_eq!(shown[1], ("P01_T".to_string(), vec![3, 4, 5]));
        assert!(strip.field("P02_T-1").unwrap().flagged);
        // A warning a correction dealt with flags nothing.
        let corrected = Strip::corrected(&imaging(), &["saturation"]);
        assert!(!corrected.field("P02_T-1").unwrap().flagged);
        assert!(strip.field("P01_N-2").unwrap().left_out);
        assert_eq!(
            strip.field("P01_T-1").unwrap().group.as_deref(),
            Some("Tumour")
        );
        assert_eq!(
            strip.field("P01_T-3").unwrap().file,
            "data/P01_T_field03.czi"
        );
        assert_eq!(strip.in_sample("P01_T-3"), Some((2, 3)));
    }

    #[test]
    fn the_filter_shows_flagged_left_out_a_sample_or_a_group() {
        let strip = Strip::from_imaging(&imaging());
        let ids = |filter: Filter| -> Vec<String> {
            strip
                .shown(&filter)
                .into_iter()
                .flat_map(|(_, ix)| ix)
                .map(|i| strip.fields[i].id.clone())
                .collect()
        };
        assert_eq!(ids(Filter::Flagged), vec!["P02_T-1"]);
        assert_eq!(ids(Filter::LeftOut), vec!["P01_N-2"]);
        assert_eq!(ids(Filter::Sample("P02_N".into())).len(), 3);
        assert_eq!(ids(Filter::Group("Tumour".into())).len(), 6);
        assert_eq!(Filter::Flagged.label(), "Flagged fields");
        let choices = strip.filters();
        assert_eq!(choices.len(), 3 + 1 + 4 + 1 + 2);
    }

    #[test]
    fn the_keys_step_through_fields_and_samples() {
        let strip = Strip::from_imaging(&imaging());
        let all = Filter::All;
        assert_eq!(strip.step(&all, "P01_N-3", 1).as_deref(), Some("P01_T-1"));
        assert_eq!(strip.step(&all, "P01_T-1", -1).as_deref(), Some("P01_N-3"));
        assert_eq!(strip.step(&all, "P01_N-1", -1), None);
        assert_eq!(strip.step(&all, "P02_T-3", 1), None);
        // ↓ keeps the place in the sample.
        assert_eq!(
            strip.step_sample(&all, "P01_N-2", 1).as_deref(),
            Some("P01_T-2")
        );
        assert_eq!(
            strip.step_sample(&all, "P01_T-3", -1).as_deref(),
            Some("P01_N-3")
        );
        assert_eq!(strip.step_sample(&all, "P02_T-1", 1), None);
        // Within a filter: from a field it doesn't show, the next it does.
        let tumour = Filter::Group("Tumour".into());
        assert_eq!(
            strip.step(&tumour, "P01_N-1", 1).as_deref(),
            Some("P01_T-1")
        );
        assert_eq!(
            strip.step(&tumour, "P01_T-3", 1).as_deref(),
            Some("P02_T-1")
        );
        assert_eq!(
            strip.step_sample(&tumour, "P01_T-2", 1).as_deref(),
            Some("P02_T-2")
        );
        // Next Flagged goes round.
        assert_eq!(strip.next_flagged("P01_N-1").as_deref(), Some("P02_T-1"));
        assert_eq!(strip.next_flagged("P02_T-1"), None);
    }
}
