//! What phase 2's steps keep in the record (`steps[…].facts`) and what its
//! calls answer, read into plain values (`docs/protocol.md`, Cells and
//! markers). Every part is optional: a record from before a step ran, or
//! from an older daemon, reads as empty rather than failing.

use std::collections::BTreeMap;

use sandhill_proto::{
    CellMarkerUse, CellPatch, CellThresholdMethod, DoublePositive, DoublePositiveDenominator,
    FindCellSettings, GuidedAnalysis, GuidedStep, GuidedStepId, ImageComparison,
    ImageMeasureAdjustment, ImageRole,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;

/// A step's facts read as `T`, or `T::default()`. A fact written as null
/// (`vessel_squares` before any square is placed) reads as missing. A fact
/// the app can't read is left out on its own, named once in the log, so
/// the others are still read: one change in the daemon's record never
/// empties a whole step.
pub fn of<T: DeserializeOwned + Default>(step: Option<&GuidedStep>) -> T {
    use serde_json::{Map, Value};
    let map = match step.map(|s| &s.facts) {
        None | Some(Value::Null) => return T::default(),
        Some(Value::Object(map)) => map,
        Some(other) => return serde_json::from_value(other.clone()).unwrap_or_default(),
    };
    let mut kept: Map<String, Value> = map
        .iter()
        .filter(|(_, v)| !v.is_null())
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if let Ok(read) = serde_json::from_value(Value::Object(kept.clone())) {
        return read;
    }
    kept.retain(|key, value| {
        let alone = Value::Object(Map::from_iter([(key.clone(), value.clone())]));
        let read = serde_json::from_value::<T>(alone).is_ok();
        if !read {
            unread(key);
        }
        read
    });
    serde_json::from_value(Value::Object(kept)).unwrap_or_default()
}

/// A fact left out, named in the log the first time.
fn unread(key: &str) {
    thread_local! {
        static NAMED: std::cell::RefCell<std::collections::BTreeSet<String>> =
            const { std::cell::RefCell::new(std::collections::BTreeSet::new()) };
    }
    let first = NAMED.with(|n| n.borrow_mut().insert(key.to_string()));
    if first {
        tracing::warn!("the step fact {key:?} couldn't be read; it is left out");
    }
}

pub fn step_of(analysis: &GuidedAnalysis, id: GuidedStepId) -> Option<&GuidedStep> {
    analysis.steps.iter().find(|s| s.id == id)
}

// ---- Channels ------------------------------------------------------------------

/// Channels' facts: the guesses (question 502) and what each marker is
/// measured as, once saved.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ChannelsFacts {
    pub suggested_compartments: Vec<CellMarkerUse>,
    pub positive_cells: Option<Vec<CellMarkerUse>>,
}

// ---- Find the cells --------------------------------------------------------------

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct FoundField {
    pub field: String,
    pub folder: String,
    pub cells: u32,
    pub autofluorescence: u32,
    pub diameter_um: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ModelUsed {
    pub name: String,
    pub version: String,
    pub sha256: String,
}

/// One run of a finder: the whole experiment or the trial's few fields.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct CellRun {
    pub settings: FindCellSettings,
    /// "mps" or "cpu".
    pub device: String,
    pub model: Option<ModelUsed>,
    pub version: String,
    pub runtime_version: String,
    pub fields: Vec<FoundField>,
}

impl CellRun {
    pub fn diameter(&self) -> Option<f64> {
        self.settings
            .nucleus_diameter_um
            .or_else(|| self.fields.iter().find_map(|f| f.diameter_um))
    }

    pub fn on_chip(&self) -> bool {
        self.device == "mps"
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TrialAgreement {
    pub matched: u64,
    pub reference: u64,
    pub share: f64,
    pub suggest_classical: bool,
}

/// Find the cells' facts.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct FindFacts {
    pub full: Option<CellRun>,
    pub trial: Option<CellRun>,
    pub classical_trial: Option<CellRun>,
    pub trial_agreement: Option<TrialAgreement>,
    /// Try Other Fields has fields the trial didn't use.
    pub can_try_other_fields: bool,
}

/// `image_cell_progress`: the find job's rows.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct CellProgress {
    /// `running`, `done`, `failed` or `stopped`.
    pub state: String,
    pub device: String,
    pub revision: u64,
    pub trial: bool,
    pub elapsed_seconds: u64,
    pub fields: Vec<ProgressField>,
    pub failure: Option<Failure>,
    pub warning: Option<Failure>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProgressField {
    pub field: String,
    pub sample: String,
    pub role: ImageRole,
    /// `waiting`, `running`, `done`, `empty` or `skipped`.
    pub state: String,
    pub cells: Option<u64>,
}

/// A failure's kind, its message and (graphics chip) the devices offered.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Failure {
    pub kind: String,
    pub message: String,
    pub devices: Vec<String>,
}

/// `image_tools_progress`: the add-on job.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ToolsProgress {
    /// `readers`, `instanseg` or `cellpose`.
    pub layer: String,
    pub state: String,
    pub failure: Option<Failure>,
}

/// One sample's row while cells are found.
#[derive(Clone, Debug, PartialEq)]
pub struct SampleRun {
    pub sample: String,
    pub role: ImageRole,
    /// `waiting`, `running`, `done`, `failed`.
    pub state: &'static str,
    pub fields: usize,
    pub fields_done: usize,
    pub cells: u64,
}

impl CellProgress {
    /// The rows per sample, samples first then controls, in the job's order.
    pub fn samples(&self) -> Vec<SampleRun> {
        let mut rows: Vec<SampleRun> = Vec::new();
        for f in &self.fields {
            let i = match rows
                .iter()
                .position(|r| r.sample == f.sample && r.role == f.role)
            {
                Some(i) => i,
                None => {
                    rows.push(SampleRun {
                        sample: f.sample.clone(),
                        role: f.role,
                        state: "waiting",
                        fields: 0,
                        fields_done: 0,
                        cells: 0,
                    });
                    rows.len() - 1
                }
            };
            let r = &mut rows[i];
            r.fields += 1;
            if matches!(f.state.as_str(), "done" | "empty" | "skipped") {
                r.fields_done += 1;
            }
            r.cells += f.cells.unwrap_or(0);
            if f.state == "running" {
                r.state = "running";
            }
        }
        let failed = matches!(self.state.as_str(), "failed" | "stopped");
        for r in &mut rows {
            if r.fields_done == r.fields {
                r.state = "done";
            } else if r.state == "running" && failed {
                r.state = "failed";
            } else if r.fields_done > 0 && r.state != "running" {
                r.state = if failed { "failed" } else { "running" };
            }
        }
        rows
    }

    pub fn running(&self) -> bool {
        self.state == "running"
    }
}

// ---- Check the cells -------------------------------------------------------------

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Bleed {
    pub channels: Vec<u32>,
    /// The two markers' names.
    pub markers: Vec<String>,
    /// The results this pair touches (Compare groups' measure IDs).
    pub measures: Vec<String>,
    pub correlation: f64,
    pub by_sample: BTreeMap<String, f64>,
    pub fields: Vec<String>,
    pub note: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct AutoFacts {
    pub exclude: bool,
    pub excluded_cells: u64,
    pub candidates: u64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct HandScore {
    pub hand_marked: u64,
    pub found: u64,
    pub matched: u64,
    pub missed: u64,
    pub extra: u64,
    pub merged: u64,
    pub recall: Option<f64>,
    pub precision: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Region {
    pub outline: Vec<[f64; 2]>,
    pub at_ms: i64,
}

/// Check the cells' facts.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct CheckFacts {
    pub patches: Vec<CellPatch>,
    pub manual_patches: Vec<CellPatch>,
    pub bleed_through: Vec<Bleed>,
    pub used_single_stained: bool,
    pub autofluorescence: AutoFacts,
    /// Each field's fixes (`{kind, cell, at_ms}`), by field ID.
    #[serde(deserialize_with = "by_field")]
    pub corrections: BTreeMap<String, Vec<serde_json::Value>>,
    #[serde(deserialize_with = "by_field")]
    pub excluded_regions: BTreeMap<String, Vec<Region>>,
    pub dropped_fixes: Vec<serde_json::Value>,
    pub undone_fixes: Vec<serde_json::Value>,
    pub blind_samples: BTreeMap<String, String>,
    pub hand_score: Option<HandScore>,
}

/// Lists by field ID, with a field left as `null` (once its last fix is
/// undone) read as none, so the rest of the step still reads.
fn by_field<'de, D, T>(d: D) -> Result<BTreeMap<String, Vec<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    let lists: Option<BTreeMap<String, Option<Vec<T>>>> = Deserialize::deserialize(d)?;
    Ok(lists
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(field, list)| Some((field, list?)))
        .collect())
}

impl CheckFacts {
    pub fn fixes(&self) -> usize {
        self.corrections.values().map(Vec::len).sum()
    }

    pub fn regions(&self) -> usize {
        self.excluded_regions.values().map(Vec::len).sum()
    }
}

// ---- Positive cells --------------------------------------------------------------

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Histogram {
    /// In signed log units, `sign(x) * log1p(|x|)`.
    pub edges: Vec<f64>,
    pub counts: Vec<u64>,
    pub positive: u64,
    pub cells: u64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Example {
    pub field: String,
    pub sample: String,
    pub cell: u32,
    pub x: f64,
    pub y: f64,
    pub above: bool,
    pub value: f64,
}

/// One marker's line as `image_thresholds` suggests it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct MarkerLine {
    pub channel: u32,
    pub label: String,
    pub suggestion: Option<f64>,
    pub method: CellThresholdMethod,
    pub weak: bool,
    pub control_cells: u64,
    pub control_fields: BTreeMap<String, u64>,
    pub control_level: Option<f64>,
    pub control_histogram: Histogram,
    pub histogram: Histogram,
    pub groups: BTreeMap<String, Histogram>,
    pub examples: Vec<Example>,
}

/// A saved line, as Positive cells' facts keep it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct SavedLine {
    pub channel: u32,
    pub value: f64,
    pub method: CellThresholdMethod,
    pub marker: String,
    pub control_cells: Option<u64>,
    pub control_level: Option<f64>,
    pub groups_hidden: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Shares {
    pub all: Option<f64>,
    pub first: Option<f64>,
    pub second: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct FieldCount {
    pub field: String,
    pub cells: u64,
    pub sample: String,
}

/// Positive cells' facts.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct PositiveFacts {
    pub thresholds: Vec<SavedLine>,
    pub groups_hidden: bool,
    pub double_positive: Option<DoublePositive>,
    /// Neither, first only, second only, both.
    pub quadrants: Option<[u64; 4]>,
    pub scatter: Option<Vec<[f64; 2]>>,
    pub double_shares: Option<Shares>,
    pub cells_table: Option<String>,
    pub fields_table: Option<String>,
    pub fields: Vec<FieldCount>,
    pub bleed_through: Vec<Bleed>,
    /// Each sample's share per measure, its kept fields pooled.
    pub sample_shares: Vec<SampleShare>,
}

/// One sample's share for one measure (`positive_<channel>` or
/// `double_positive`): `numerator` of `denominator` cells, `share` from 0
/// to 1 (none when the denominator is 0).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct SampleShare {
    pub sample: String,
    pub measure: String,
    pub numerator: u64,
    pub denominator: u64,
    pub share: Option<f64>,
}

impl PositiveFacts {
    /// The double-positive share out of what was chosen.
    pub fn double_share(&self) -> Option<f64> {
        let shares = self.double_shares.as_ref()?;
        match self.double_positive.as_ref()?.denominator {
            DoublePositiveDenominator::First => shares.first,
            DoublePositiveDenominator::Second => shares.second,
            DoublePositiveDenominator::All => shares.all,
        }
    }
}

// ---- Compare groups and the report -----------------------------------------------

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct MeasureOption {
    pub id: String,
    pub label: String,
    pub selected: bool,
    pub requires_confirmation: bool,
    pub reason: Option<String>,
    /// The marker's gain or exposure followed the groups: its result
    /// carries this caution (question 548).
    pub acquisition_warning: Option<String>,
}

impl MeasureOption {
    /// An area or vessel measure, listed under Areas and vessels.
    pub fn is_area(&self) -> bool {
        is_area_measure(&self.id)
    }
}

/// Area and vessel measures' ids, from Positive areas.
pub fn is_area_measure(id: &str) -> bool {
    id == "tissue_area"
        || [
            "area_fraction_",
            "positive_area_",
            "vessel_",
            "vessels_covered_",
            "ring_coverage_",
        ]
        .iter()
        .any(|p| id.starts_with(p))
}

/// `plan_image_comparison`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ComparisonPlan {
    pub measures: Vec<MeasureOption>,
    pub defaults: ComparisonDefaults,
    pub r_packages: Vec<String>,
    pub mixed_model_packages: Vec<String>,
    /// Those this analysis's R lacks (phase 5): none, or `None` when R
    /// could not be asked.
    #[serde(default)]
    pub mixed_model_missing: Option<Vec<String>>,
    /// Each named region: the groups with it, and their samples (question
    /// 541).
    pub region_groups: BTreeMap<String, BTreeMap<String, Vec<String>>>,
}

/// Two named regions compared within the samples that have both.
#[derive(Clone, Debug, PartialEq)]
pub struct RegionPair {
    pub a: String,
    pub b: String,
    pub samples: usize,
}

/// What Compare groups can do with the regions (question 541).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RegionOptions {
    /// Each pair of named regions some samples share.
    pub pairs: Vec<RegionPair>,
    /// Regions every group has: the groups compared inside them too.
    pub within: Vec<String>,
    /// Groups with no region at all: they stay on the whole tissue.
    pub without: Vec<String>,
}

/// The groups of the samples kept, by Your samples' group column.
pub fn group_names(imaging: &sandhill_proto::GuidedImaging) -> Vec<String> {
    let s = &imaging.samples;
    let mut names: Vec<String> = s
        .group_factor
        .as_ref()
        .map(|g| {
            s.rows
                .iter()
                .filter(|r| r.keep)
                .filter_map(|r| r.factors.get(g).cloned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names.dedup();
    names
}

/// The regions' pairs and the regions every group has, in the order the
/// regions were named.
pub fn region_options(
    order: &[String],
    groups: &[String],
    region_groups: &BTreeMap<String, BTreeMap<String, Vec<String>>>,
) -> RegionOptions {
    // Each field lists its regions, so names repeat: keep the first of each.
    let mut names: Vec<&String> = Vec::new();
    for n in order.iter().filter(|n| region_groups.contains_key(*n)) {
        if !names.contains(&n) {
            names.push(n);
        }
    }
    for n in region_groups.keys() {
        if !names.contains(&n) {
            names.push(n);
        }
    }
    let samples = |r: &str| -> std::collections::BTreeSet<&String> {
        region_groups
            .get(r)
            .map(|g| g.values().flatten().collect())
            .unwrap_or_default()
    };
    let mut out = RegionOptions::default();
    for (i, a) in names.iter().enumerate() {
        for b in &names[i + 1..] {
            let both = samples(a).intersection(&samples(b)).count();
            if both > 0 {
                out.pairs.push(RegionPair {
                    a: (*a).clone(),
                    b: (*b).clone(),
                    samples: both,
                });
            }
        }
        if groups.len() >= 2
            && groups
                .iter()
                .all(|g| region_groups[*a].get(g).is_some_and(|s| !s.is_empty()))
        {
            out.within.push((*a).clone());
        }
    }
    if !names.is_empty() {
        out.without = groups
            .iter()
            .filter(|g| !region_groups.values().any(|by| by.contains_key(*g)))
            .cloned()
            .collect();
    }
    out
}

/// The region pairs and regions a comparison sends: those ticked, or
/// every pair when none were chosen yet, kept to what is offered.
pub fn region_choice(
    options: &RegionOptions,
    pairs: Option<&[[String; 2]]>,
    within: &[String],
) -> (Vec<[String; 2]>, Vec<String>) {
    let offered = |p: &[String; 2]| options.pairs.iter().any(|o| o.a == p[0] && o.b == p[1]);
    let pairs = match pairs {
        Some(p) => p.iter().filter(|p| offered(p)).cloned().collect(),
        None => options
            .pairs
            .iter()
            .map(|o| [o.a.clone(), o.b.clone()])
            .collect(),
    };
    let within = within
        .iter()
        .filter(|r| options.within.contains(r))
        .cloned()
        .collect();
    (pairs, within)
}

/// The plan's defaults: Holm's adjustment, and what a sample needs before
/// it is warned about.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(default)]
pub struct ComparisonDefaults {
    pub adjustment: ImageMeasureAdjustment,
    pub min_fields: u32,
    pub min_cells: u32,
}

impl Default for ComparisonDefaults {
    fn default() -> Self {
        let d = ImageComparison::default();
        ComparisonDefaults {
            adjustment: d.adjustment,
            min_fields: d.min_fields,
            min_cells: d.min_cells,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TestRow {
    pub label: String,
    pub test: String,
    pub comparison: String,
    pub p_value: Option<f64>,
    pub p_holm: Option<f64>,
    pub sentence: String,
    /// The measure's ID, and the bleed-through pairs carried beside it
    /// (question 510).
    pub measure: String,
    pub bleed_through: Vec<Bleed>,
    /// The measure a region's test came from, and the gain or exposure
    /// caution it carries (questions 541 and 548); empty when none.
    pub source_measure: Option<String>,
    pub acquisition_warning: Option<String>,
    /// The overall test in words ("F(2, 9) = 28.0, p = 0.0001"), on its
    /// row; a comparison's estimate and 95% interval (phase 2).
    pub overall: String,
    pub difference: Option<f64>,
    pub ci_low: Option<f64>,
    pub ci_high: Option<f64>,
}

impl TestRow {
    /// The gain or exposure caution, if any.
    pub fn caution(&self) -> Option<&str> {
        self.acquisition_warning
            .as_deref()
            .map(str::trim)
            .filter(|w| !w.is_empty())
    }
}

/// Compare groups' facts.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct CompareFacts {
    pub tests: Vec<TestRow>,
    pub samples_table: Option<String>,
    pub comparisons_table: Option<String>,
    /// The samples as a table of several measures, for Explore This Table
    /// (phase 2, Q1150).
    pub explore_table: Option<String>,
    /// The groups' colours in this Guide's figures, carried into Explore.
    pub explore_colours: BTreeMap<String, String>,
    pub selected_measures: Vec<String>,
    pub versions: BTreeMap<String, serde_json::Value>,
    pub bleed_through: Vec<Bleed>,
    /// The settings the comparison ran with.
    pub comparison: Option<ImageComparison>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct PanelChannel {
    pub marker: String,
    pub range: Option<sandhill_proto::ImageRange>,
    /// The field's own channel the marker is in.
    pub source: Option<u32>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Panel {
    pub field: String,
    pub name: String,
    pub channels: Vec<PanelChannel>,
    pub scale_um: Option<f64>,
    /// The vessel marker whose outlines are drawn on the pictures
    /// (`report_image_paper`), or none.
    pub vessel_channel: Option<u32>,
}

/// The report's facts.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ReportFacts {
    pub panels: Vec<Panel>,
    /// `group_median` or `by_eye`.
    pub selection: Option<String>,
    pub representative_measure: Option<String>,
    pub methods_file: Option<String>,
    pub bleed_through: Vec<Bleed>,
    /// As the report just written has them; an older one has none here.
    pub ai_methods: sandhill_proto::AiMethods,
}

/// The analysis's facts for each phase 2 step.
pub fn channels(a: &GuidedAnalysis) -> ChannelsFacts {
    of(step_of(a, GuidedStepId::Channels))
}

pub fn find(a: &GuidedAnalysis) -> FindFacts {
    of(step_of(a, GuidedStepId::FindCells))
}

pub fn check(a: &GuidedAnalysis) -> CheckFacts {
    of(step_of(a, GuidedStepId::CheckCells))
}

pub fn positive(a: &GuidedAnalysis) -> PositiveFacts {
    of(step_of(a, GuidedStepId::PositiveCells))
}

/// Out of date, only what was asked for: its numbers are of a run before
/// the last, or of what an earlier step measured before (Q1334, and Juanjose,
/// 2026-12-23).
pub fn compare(a: &GuidedAnalysis) -> CompareFacts {
    let step = step_of(a, GuidedStepId::CompareGroups);
    let facts: CompareFacts = of(step);
    if step.is_some_and(|step| crate::quick::guided::finished(step.status)) {
        return facts;
    }
    CompareFacts {
        comparison: facts.comparison,
        ..CompareFacts::default()
    }
}

pub fn report(a: &GuidedAnalysis) -> ReportFacts {
    of(step_of(a, GuidedStepId::Report))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::collections::BTreeSet;

    const REGIONS: [&str; 4] = ["Tumour", "Stroma", "Necrosis", "Invasive margin"];

    proptest! {
        /// Compare groups lists each region once in its pairs (af7f2a0e:
        /// each field lists its regions, so two fields with Tumour and
        /// Stroma gave Tumour against Tumour): never a region against
        /// itself, each pair once, each region within the groups once.
        #[test]
        fn compare_groups_lists_each_region_once(
            order in prop::collection::vec(prop::sample::select(REGIONS.to_vec()), 0..12),
            region_groups in prop::collection::btree_map(
                prop::sample::select(REGIONS.to_vec()).prop_map(String::from),
                prop::collection::btree_map(
                    prop::sample::select(vec!["Control", "Treated"]).prop_map(String::from),
                    prop::collection::vec(prop::sample::select(vec!["P01", "P02", "P03"]).prop_map(String::from), 0..3),
                    0..3,
                ),
                0..5,
            ),
            groups in prop::collection::btree_set(prop::sample::select(vec!["Control", "Treated"]).prop_map(String::from), 0..3),
        ) {
            let order: Vec<String> = order.into_iter().map(String::from).collect();
            let groups: Vec<String> = groups.into_iter().collect();
            let options = region_options(&order, &groups, &region_groups);
            let mut pairs = BTreeSet::new();
            for pair in &options.pairs {
                prop_assert_ne!(&pair.a, &pair.b);
                prop_assert!(region_groups.contains_key(&pair.a) && region_groups.contains_key(&pair.b));
                let key = if pair.a < pair.b { (&pair.a, &pair.b) } else { (&pair.b, &pair.a) };
                prop_assert!(pairs.insert(key), "{} and {} listed twice", pair.a, pair.b);
                prop_assert!(pair.samples > 0);
            }
            let within: BTreeSet<&String> = options.within.iter().collect();
            prop_assert_eq!(within.len(), options.within.len(), "{:?}", options.within);
        }
    }
}
