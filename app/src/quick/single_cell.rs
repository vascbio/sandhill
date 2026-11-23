//! Single-cell Guide steps. Each request reads the project's saved files.

use std::collections::HashMap;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use sandhill_proto::{
    GuidedAnalysis, GuidedCheck, GuidedInputRole, GuidedKind, GuidedOutcome, GuidedStatus,
    GuidedStep, GuidedStepId, Known, QuickCard, QuickFactor, QuickRequest, QuickResult,
    ScClusterName, ScClusterSettings, ScCutoffs, ScSample,
};
use serde::Deserialize;
use serde_json::Value;

use super::guided::{check, finished, groups_text, outdate_after, step, step_mut};
use super::{Quick, factors};
use crate::workbench::Workbench;

pub(crate) mod compare;
pub(crate) mod pathways;

const FILTERED: &str = "results/sc_filtered.rds";
const CLUSTERED: &str = "results/sc_clustered.rds";
const MARKERS: &str = "sc_markers";
const NAMED: &str = "results/sc_named.rds";
const COMPARED: &str = "results/sc_compared.rds";
const NAMES_CSV: &str = "results/sc_cluster_names.csv";
const REPLICATES: &str =
    "Clusters describe cell types; comparing conditions needs several samples per condition.";

#[derive(Default)]
pub(crate) struct ScGuide {
    pub sheet_loading: bool,
    pub sheet_error: Option<String>,
    pub form: Option<ScForm>,
    pub compare: Option<compare::CompareForm>,
    pub pathways: Option<pathways::PathwaysForm>,
    pub names: HashMap<String, NameField>,
    pub suggestions: HashMap<String, ScClusterName>,
}

pub(crate) struct ScForm {
    pub cutoffs: ScCutoffs,
    pub cutoff_fields: Option<CutoffFields>,
    pub dims: Entity<InputState>,
    pub resolution: Entity<InputState>,
    pub integrate: bool,
}

pub(crate) struct CutoffFields {
    pub lower_mads: Entity<InputState>,
    pub upper_mads: Entity<InputState>,
    pub min_genes: Entity<InputState>,
    pub min_counts: Entity<InputState>,
    pub max_mito: Entity<InputState>,
    pub doublets: bool,
    pub remove_hb: bool,
    pub max_hb: Entity<InputState>,
    pub max_ribo: Entity<InputState>,
}

pub(crate) struct NameField {
    pub input: Entity<InputState>,
    /// Keep marker evidence only if the label still matches the one used.
    evidence: Option<ScClusterName>,
}

#[derive(Deserialize)]
pub(crate) struct ReadSample {
    pub sample: String,
    pub cells: u64,
    pub genes: u64,
    raw: bool,
    mito_genes: u64,
}

#[derive(Deserialize)]
pub(crate) struct QualitySample {
    pub sample: String,
    pub cells: u64,
    pub kept: u64,
    pub low_genes: u64,
    pub low_counts: u64,
    pub high_mito: u64,
    pub high_genes: Option<u64>,
    pub high_counts: Option<u64>,
    pub doublets: Option<u64>,
    pub min_genes: Option<f64>,
    pub min_counts: Option<f64>,
    pub max_mito: Option<f64>,
    pub max_genes: Option<f64>,
    pub max_counts: Option<f64>,
    pub high_hb: Option<u64>,
    pub high_ribo: Option<u64>,
    pub max_hb: Option<f64>,
    pub max_ribo: Option<f64>,
    pub median_hb: Option<f64>,
    pub median_ribo: Option<f64>,
}

#[derive(Deserialize)]
struct ClusterSize {
    cluster: String,
    cells: u64,
}

#[derive(Deserialize)]
struct TopMarkers {
    cluster: String,
    genes: Vec<String>,
}

pub(crate) struct Cluster {
    pub cluster: String,
    pub cells: u64,
    pub genes: Vec<String>,
}

fn facts_list<T: serde::de::DeserializeOwned>(value: &Value) -> Vec<T> {
    Vec::deserialize(value).unwrap_or_default()
}

pub(crate) fn analysis(quick: &Quick) -> Option<&GuidedAnalysis> {
    quick
        .analysis
        .as_ref()
        .filter(|a| a.kind == GuidedKind::SingleCell)
}

pub(crate) fn input_names(quick: &Quick) -> impl Iterator<Item = &String> {
    analysis(quick)
        .into_iter()
        .flat_map(|a| &a.inputs)
        .filter(|i| i.role == GuidedInputRole::CellRanger)
        .filter_map(|i| i.sample.as_ref())
}

fn samples(analysis: &GuidedAnalysis, factors: &[QuickFactor]) -> Vec<ScSample> {
    let condition = compare::condition_factor(factors);
    analysis
        .inputs
        .iter()
        .filter_map(|input| {
            if input.role != GuidedInputRole::CellRanger {
                return None;
            }
            let name = input.sample.as_ref()?;
            let condition = condition.and_then(|f| {
                f.assignments.iter().find_map(|(sample, level)| {
                    (sample == name && !level.trim().is_empty()).then(|| level.clone())
                })
            });
            Some(ScSample {
                name: name.clone(),
                path: input.file.clone(),
                condition,
            })
        })
        .collect()
}

pub(super) fn sample_condition_factor(factors: &[QuickFactor]) -> Option<&QuickFactor> {
    compare::condition_factor(factors)
}

pub(crate) fn read_samples(step: &GuidedStep) -> Vec<ReadSample> {
    facts_list(&step.facts["samples"])
}

pub(crate) fn quality_samples(step: &GuidedStep) -> Vec<QualitySample> {
    facts_list(&step.facts["samples"])
}

/// The organism the single-cell steps use: the one the gene names show,
/// else the one recorded for the analysis (a GEO study's, or the user's).
pub(crate) fn sc_organism<'a>(
    step: Option<&'a GuidedStep>,
    card: &'a QuickCard,
) -> Option<&'a str> {
    step.and_then(|s| s.facts["organism"].as_str()).or_else(|| {
        card.organism
            .as_ref()
            .and_then(Known::usable)
            .map(String::as_str)
    })
}

pub(crate) fn organism(step: &GuidedStep, read: &[ReadSample], card: &QuickCard) -> String {
    match step.facts["organism"].as_str() {
        Some("human") => "Human, from MT- gene names".into(),
        Some("mouse") => "Mouse, from mt- gene names".into(),
        _ => match sc_organism(None, card) {
            Some(recorded) => format!("{}, as recorded for this analysis", capitalized(recorded)),
            None if read.iter().any(|sample| sample.mito_genes > 0) => {
                "Not known: both MT- and mt- gene names were found".into()
            }
            None => "Not known: no gene names start with MT- or mt-".into(),
        },
    }
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

fn sample_checks(read: &[ReadSample], samples: &[ScSample]) -> Vec<GuidedCheck> {
    if read.is_empty() {
        return Vec::new();
    }
    if read.iter().any(|s| !s.raw) {
        return vec![check(
            GuidedOutcome::Fail,
            "These look normalized. Cell Ranger's filtered_feature_bc_matrix has the raw counts.",
        )];
    }
    let mut checks = vec![check(GuidedOutcome::Pass, "Every sample has raw counts.")];
    if samples.len() == 1 {
        checks.push(check(GuidedOutcome::Pass,
            "One sample: clusters describe its cell types; comparing conditions needs several samples per condition."));
    } else {
        let mut sizes = HashMap::new();
        for condition in samples.iter().filter_map(|s| s.condition.as_deref()) {
            *sizes.entry(condition).or_insert(0) += 1;
        }
        if sizes.values().any(|&n| n == 1) {
            checks.push(check(
                GuidedOutcome::Warning,
                format!("A condition has only one sample. {REPLICATES}"),
            ));
        }
    }
    checks
}

pub(crate) fn ready_before(analysis: &GuidedAnalysis, id: GuidedStepId) -> bool {
    for current in &analysis.steps {
        if current.id == id {
            return true;
        }
        if !finished(current.status) {
            return false;
        }
    }
    false
}

pub(crate) fn clusters(analysis: &GuidedAnalysis) -> Vec<Cluster> {
    let Some(markers) = step(analysis, GuidedStepId::Markers).filter(|s| finished(s.status)) else {
        return Vec::new();
    };
    let Some(clustered) = step(analysis, GuidedStepId::Clusters).filter(|s| finished(s.status))
    else {
        return Vec::new();
    };
    let sizes: Vec<ClusterSize> = facts_list(&clustered.facts["clusters"]);
    let top: Vec<TopMarkers> = facts_list(&markers.facts["top"]);
    sizes
        .into_iter()
        .map(|size| {
            let genes = top
                .iter()
                .find(|row| row.cluster == size.cluster)
                .map(|row| row.genes.clone())
                .unwrap_or_default();
            Cluster {
                cluster: size.cluster,
                cells: size.cells,
                genes,
            }
        })
        .collect()
}

pub(crate) fn validate_suggestion(
    kind: Option<GuidedKind>,
    clusters: &[Cluster],
    name: &ScClusterName,
) -> Result<(), &'static str> {
    if kind != Some(GuidedKind::SingleCell) {
        return Err("Cluster names can only be suggested for a single-cell analysis.");
    }
    let cluster = clusters
        .iter()
        .find(|c| c.cluster == name.cluster)
        .ok_or("Use a cluster from quick_state.")?;
    if name
        .markers
        .first()
        .is_none_or(|first| name.markers.iter().all(|g| g == first))
    {
        return Err("Name at least two distinct top markers for this cluster.");
    }
    if !name.markers.iter().all(|g| cluster.genes.contains(g)) {
        return Err("Use only this cluster's top markers from quick_state.");
    }
    if name.name.trim().is_empty() {
        return Err("Give the cluster a name or say Unknown.");
    }
    Ok(())
}

fn names_request(
    clusters: &[Cluster],
    field: impl Fn(&str) -> (String, Vec<String>),
) -> QuickRequest {
    let names = clusters
        .iter()
        .map(|cluster| {
            let (label, markers) = field(&cluster.cluster);
            let label = label.trim();
            ScClusterName {
                cluster: cluster.cluster.clone(),
                name: if label.is_empty() { "Unknown" } else { label }.into(),
                markers,
            }
        })
        .collect();
    QuickRequest::ScNames {
        input: CLUSTERED.into(),
        names,
        output: NAMED.into(),
    }
}

fn last_cutoffs(analysis: &GuidedAnalysis) -> ScCutoffs {
    match step(analysis, GuidedStepId::Quality).and_then(|s| s.requests.last()) {
        Some(QuickRequest::ScQuality { cutoffs, .. }) => *cutoffs,
        _ => ScCutoffs::default(),
    }
}

fn last_cluster_settings(analysis: &GuidedAnalysis) -> ScClusterSettings {
    match step(analysis, GuidedStepId::Clusters).and_then(|s| s.requests.last()) {
        Some(QuickRequest::ScCluster { settings, .. }) => *settings,
        _ => ScClusterSettings::default(),
    }
}

fn outdate_run(analysis: &mut GuidedAnalysis, id: GuidedStepId) {
    if let Some(current) = step_mut(analysis, id).filter(|s| finished(s.status)) {
        current.status = GuidedStatus::OutOfDate;
        outdate_after(analysis, id);
    }
}

fn change_cutoffs(analysis: &mut GuidedAnalysis, cutoffs: ScCutoffs) {
    if last_cutoffs(analysis) != cutoffs {
        outdate_run(analysis, GuidedStepId::Quality);
    }
}

fn run_status(checks: &[GuidedCheck]) -> GuidedStatus {
    if checks.iter().any(|c| c.outcome == GuidedOutcome::Fail) {
        GuidedStatus::NotRun
    } else if checks.iter().any(|c| c.outcome == GuidedOutcome::Warning) {
        GuidedStatus::Warning
    } else {
        GuidedStatus::Done
    }
}

fn field(
    window: &mut Window,
    cx: &mut Context<Workbench>,
    placeholder: &str,
    text: String,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder.to_string())
            .default_value(text)
    })
}

fn nonnegative(value: &str, max: f64) -> Option<f64> {
    let value: f64 = value.trim().parse().ok()?;
    (value.is_finite() && (0.0..=max).contains(&value)).then_some(value)
}

struct CutoffValues<'a> {
    lower_mads: &'a str,
    upper_mads: &'a str,
    max_mito: &'a str,
    doublets: bool,
    min_genes: &'a str,
    min_counts: &'a str,
    remove_hb: bool,
    max_hb: &'a str,
    max_ribo: &'a str,
}

impl CutoffValues<'_> {
    fn parse(&self) -> Option<ScCutoffs> {
        let optional = |text: &str, max| {
            if text.trim().is_empty() {
                Some(None)
            } else {
                nonnegative(text, max).map(Some)
            }
        };
        Some(ScCutoffs {
            lower_mads: nonnegative(self.lower_mads, f64::INFINITY)?,
            upper_mads: nonnegative(self.upper_mads, f64::INFINITY)?,
            max_mito: nonnegative(self.max_mito, 100.0)?,
            doublets: self.doublets,
            min_genes: optional(self.min_genes, f64::INFINITY)?,
            min_counts: optional(self.min_counts, f64::INFINITY)?,
            remove_hb: self.remove_hb,
            max_hb: nonnegative(self.max_hb, 100.0)?,
            max_ribo: optional(self.max_ribo, 100.0)?,
        })
    }
}

impl CutoffFields {
    pub fn value(&self, cx: &App) -> Option<ScCutoffs> {
        CutoffValues {
            lower_mads: &self.lower_mads.read(cx).value(),
            upper_mads: &self.upper_mads.read(cx).value(),
            max_mito: &self.max_mito.read(cx).value(),
            doublets: self.doublets,
            min_genes: &self.min_genes.read(cx).value(),
            min_counts: &self.min_counts.read(cx).value(),
            remove_hb: self.remove_hb,
            max_hb: &self.max_hb.read(cx).value(),
            max_ribo: &self.max_ribo.read(cx).value(),
        }
        .parse()
    }
}

impl ScForm {
    pub fn cluster_settings(&self, cx: &App) -> Option<ScClusterSettings> {
        let dims = self.dims.read(cx).value().trim().parse().ok()?;
        Some(ScClusterSettings {
            dims: (dims > 0).then_some(dims)?,
            resolution: nonnegative(&self.resolution.read(cx).value(), f64::INFINITY)?,
            integrate: self.integrate,
        })
    }
}

impl NameField {
    pub fn label(&self, cx: &App) -> String {
        self.input.read(cx).value().trim().into()
    }

    fn value(&self, cx: &App) -> (String, Vec<String>) {
        let label = self.label(cx);
        let evidence = self
            .evidence
            .as_ref()
            .filter(|n| n.name == label)
            .map(|n| n.markers.clone())
            .unwrap_or_default();
        (label, evidence)
    }
}

impl Workbench {
    pub(super) fn sc_load_record(
        &mut self,
        read: anyhow::Result<GuidedAnalysis>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(quick) = self.quick_mut() else {
            return;
        };
        match read {
            Ok(mut analysis) => {
                analysis.add_missing_steps();
                pathways::outdate_legacy(&mut analysis);
                quick.de.each_by_default = true;
                if analysis.kind == GuidedKind::SingleCell {
                    let settings = last_cluster_settings(&analysis);
                    let dims = field(window, cx, "", settings.dims.to_string());
                    let resolution = field(window, cx, "", settings.resolution.to_string());
                    for input in [&dims, &resolution] {
                        cx.subscribe_in(input, window, |this, _, event: &InputEvent, _, cx| {
                            if matches!(event, InputEvent::Change) {
                                this.sc_cluster_settings_changed(cx);
                            }
                        })
                        .detach();
                    }
                    quick.sc.form = Some(ScForm {
                        cutoffs: last_cutoffs(&analysis),
                        cutoff_fields: None,
                        dims,
                        resolution,
                        integrate: settings.integrate,
                    });
                    quick.sc.compare = Some(compare::CompareForm::new(&analysis));
                    quick.sc.pathways = Some(pathways::PathwaysForm::new(&analysis, window, cx));
                }
                quick.analysis = Some(analysis);
                self.sc_fill_names(window, cx);
            }
            Err(err) => quick.error = Some(format!("The analysis can't be read: {err:#}")),
        }
    }

    pub(super) fn sc_maybe_read(&mut self, cx: &mut Context<Self>) {
        let Some(q) = &self.quick else { return };
        if q.loaded_in.is_none()
            || q.busy.is_some()
            || q.sc.sheet_loading
            || q.links.locating.is_some()
            || q.links.has_missing()
            || !q.links.reread_matrices
                && (q.step_open.is_some_and(|id| id != GuidedStepId::Samples)
                    || !analysis(q)
                        .and_then(|a| step(a, GuidedStepId::Samples))
                        .is_some_and(|s| s.facts.is_null()))
        {
            return;
        }
        self.sc_read(cx);
    }

    pub(crate) fn sc_read(&mut self, cx: &mut Context<Self>) {
        let Some(q) = &self.quick else { return };
        let Some(analysis) = analysis(q) else { return };
        let samples = samples(analysis, factors(&q.card));
        if samples.is_empty() {
            return self.guided_fail("The analysis has no Cell Ranger samples.", cx);
        }
        self.guided_run(
            None,
            "Reading the Cell Ranger matrices…",
            vec![QuickRequest::ScRead { samples }],
            |this, requests, mut results, _, cx| {
                let result = results.remove(0);
                let [QuickRequest::ScRead { samples }] = requests.as_slice() else {
                    unreachable!()
                };
                let checks = sample_checks(&facts_list(&result.facts["samples"]), samples);
                if let Some(q) = this.quick_mut() {
                    q.links.reread_matrices = false;
                }
                this.guided_update(
                    |a| {
                        if let Some(s) = step_mut(a, GuidedStepId::Samples) {
                            s.requests = requests;
                            s.facts = result.facts;
                            s.checks = checks;
                            s.sentence = result.sentence;
                        }
                    },
                    cx,
                );
                this.guided_sync_samples(false, cx);
            },
            cx,
        );
    }

    pub(crate) fn sc_sample_checks(&self) -> Vec<GuidedCheck> {
        let Some(q) = &self.quick else {
            return Vec::new();
        };
        let Some(a) = analysis(q) else {
            return Vec::new();
        };
        let Some(s) = step(a, GuidedStepId::Samples) else {
            return Vec::new();
        };
        sample_checks(&read_samples(s), &samples(a, factors(&q.card)))
    }

    pub(super) fn sc_conditions_changed(&mut self, cx: &mut Context<Self>) {
        let Some(q) = &self.quick else { return };
        let Some(a) = analysis(q) else { return };
        let Some(s) = step(a, GuidedStepId::Samples).filter(|s| finished(s.status)) else {
            return;
        };
        let factors = factors(&q.card);
        let current = samples(a, factors);
        let order = compare::condition_levels(&current, compare::condition_factor(factors));
        if let Some(QuickRequest::ScRead { samples: saved }) = s.requests.last()
            && (*saved != current
                || compare::recorded_condition_levels(s).is_some_and(|levels| levels != order))
        {
            self.guided_update(|a| outdate_run(a, GuidedStepId::Samples), cx);
        }
    }

    pub(crate) fn sc_continue_samples(&mut self, cx: &mut Context<Self>) {
        let checks = self.sc_sample_checks();
        let status = run_status(&checks);
        if checks.is_empty() || !finished(status) {
            return;
        }
        let Some(q) = &self.quick else { return };
        let Some(a) = analysis(q) else { return };
        let factors = factors(&q.card);
        let methods = groups_text(factors, &[]);
        let methods = (!methods.is_empty()).then_some(methods);
        let samples = samples(a, factors);
        let order = compare::condition_levels(&samples, compare::condition_factor(factors));
        let request = QuickRequest::ScRead { samples };
        self.guided_update(
            |a| {
                if let Some(s) = step_mut(a, GuidedStepId::Samples) {
                    let changed = s.requests.last() != Some(&request)
                        || s.methods != methods
                        || compare::recorded_condition_levels(s)
                            .is_some_and(|levels| levels != order);
                    s.status = status;
                    s.checks = checks;
                    s.requests = vec![request];
                    s.methods = methods;
                    s.facts["condition_levels"] = serde_json::json!(order);
                    if changed {
                        outdate_after(a, GuidedStepId::Samples);
                    }
                }
            },
            cx,
        );
        self.guided_open_next(GuidedStepId::Samples, cx);
    }

    pub(crate) fn sc_open_cutoffs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.quick_mut().and_then(|q| q.sc.form.as_mut()) else {
            return;
        };
        let cutoffs = form.cutoffs;
        let optional = |window: &mut Window, cx: &mut Context<Self>, n: Option<f64>| {
            field(
                window,
                cx,
                "not used",
                n.map(|n| n.to_string()).unwrap_or_default(),
            )
        };
        let fields = CutoffFields {
            lower_mads: field(window, cx, "", cutoffs.lower_mads.to_string()),
            upper_mads: field(window, cx, "", cutoffs.upper_mads.to_string()),
            min_genes: optional(window, cx, cutoffs.min_genes),
            min_counts: optional(window, cx, cutoffs.min_counts),
            max_mito: field(window, cx, "", cutoffs.max_mito.to_string()),
            doublets: cutoffs.doublets,
            remove_hb: cutoffs.remove_hb,
            max_hb: field(window, cx, "", cutoffs.max_hb.to_string()),
            max_ribo: field(
                window,
                cx,
                "50",
                cutoffs.max_ribo.map(|n| n.to_string()).unwrap_or_default(),
            ),
        };
        for input in [
            &fields.lower_mads,
            &fields.upper_mads,
            &fields.min_genes,
            &fields.min_counts,
            &fields.max_mito,
            &fields.max_hb,
            &fields.max_ribo,
        ] {
            cx.subscribe_in(input, window, |_, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
            .detach();
        }
        form.cutoff_fields = Some(fields);
        cx.notify();
    }

    pub(crate) fn sc_change_cutoff_switch(
        &mut self,
        change: impl FnOnce(&mut CutoffFields),
        cx: &mut Context<Self>,
    ) {
        if let Some(fields) = self
            .quick_mut()
            .and_then(|q| q.sc.form.as_mut())
            .and_then(|form| form.cutoff_fields.as_mut())
        {
            change(fields);
            cx.notify();
        }
    }

    pub(crate) fn sc_close_cutoffs(&mut self, apply: bool, cx: &mut Context<Self>) {
        let Some(form) = self.quick_mut().and_then(|q| q.sc.form.as_mut()) else {
            return;
        };
        if apply {
            let Some(value) = form.cutoff_fields.as_ref().and_then(|f| f.value(cx)) else {
                return;
            };
            let changed = form.cutoffs != value;
            form.cutoffs = value;
            form.cutoff_fields = None;
            if changed {
                self.guided_update(|a| change_cutoffs(a, value), cx);
            }
        } else {
            form.cutoff_fields = None;
        }
        cx.notify();
    }

    pub(crate) fn sc_run_quality(&mut self, cx: &mut Context<Self>) {
        let Some(q) = &self.quick else { return };
        let Some(a) = analysis(q).filter(|a| ready_before(a, GuidedStepId::Quality)) else {
            return;
        };
        let Some(QuickRequest::ScRead { samples }) =
            step(a, GuidedStepId::Samples).and_then(|s| s.requests.last())
        else {
            return;
        };
        let Some(form) = &q.sc.form else { return };
        self.sc_run_step(
            GuidedStepId::Quality,
            "Checking cell quality…",
            QuickRequest::ScQuality {
                samples: samples.clone(),
                cutoffs: form.cutoffs,
                output: FILTERED.into(),
            },
            cx,
        );
    }

    fn sc_cluster_settings_changed(&mut self, cx: &mut Context<Self>) {
        if let Some(q) = &self.quick
            && let Some(a) = analysis(q)
            && step(a, GuidedStepId::Clusters).is_some_and(|s| finished(s.status))
            && q.sc.form.as_ref().and_then(|f| f.cluster_settings(cx))
                != Some(last_cluster_settings(a))
        {
            self.guided_update(|a| outdate_run(a, GuidedStepId::Clusters), cx);
        }
        cx.notify();
    }

    pub(crate) fn sc_set_integration(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if let Some(form) = self.quick_mut().and_then(|q| q.sc.form.as_mut()) {
            form.integrate = enabled;
        }
        self.sc_cluster_settings_changed(cx);
    }

    pub(crate) fn sc_run_clusters(&mut self, cx: &mut Context<Self>) {
        let Some(q) = &self.quick else { return };
        if !analysis(q).is_some_and(|a| ready_before(a, GuidedStepId::Clusters)) {
            return;
        }
        let Some(settings) = q.sc.form.as_ref().and_then(|f| f.cluster_settings(cx)) else {
            return;
        };
        self.sc_run_step(
            GuidedStepId::Clusters,
            "Finding clusters…",
            QuickRequest::ScCluster {
                input: FILTERED.into(),
                settings,
                output: CLUSTERED.into(),
            },
            cx,
        );
    }

    pub(crate) fn sc_run_markers(&mut self, cx: &mut Context<Self>) {
        self.sc_run_step(
            GuidedStepId::Markers,
            "Finding marker genes…",
            QuickRequest::ScMarkers {
                input: CLUSTERED.into(),
                table: MARKERS.into(),
            },
            cx,
        );
    }

    fn sc_fill_names(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(q) = self.quick_mut() else { return };
        let Some(a) = analysis(q) else { return };
        let saved = step(a, GuidedStepId::Names)
            .filter(|s| finished(s.status))
            .and_then(|s| s.requests.last())
            .and_then(|r| match r {
                QuickRequest::ScNames { names, .. } => Some(names),
                _ => None,
            });
        let names = clusters(a)
            .into_iter()
            .map(|c| {
                let evidence = saved
                    .and_then(|names| names.iter().find(|n| n.cluster == c.cluster))
                    .cloned();
                let label = evidence
                    .as_ref()
                    .map(|n| n.name.clone())
                    .unwrap_or_default();
                (
                    c.cluster,
                    NameField {
                        input: field(window, cx, "Unknown", label),
                        evidence,
                    },
                )
            })
            .collect();
        q.sc.suggestions.clear();
        q.sc.names = names;
    }

    pub(crate) fn sc_use_suggestion(
        &mut self,
        cluster: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(q) = self.quick_mut() else { return };
        if let Some(field) = q.sc.names.get_mut(cluster)
            && let Some(suggestion) = q.sc.suggestions.remove(cluster)
        {
            field.input.update(cx, |input, cx| {
                input.set_value(suggestion.name.clone(), window, cx)
            });
            field.evidence = Some(suggestion);
            cx.notify();
        }
    }

    pub(crate) fn sc_run_names(&mut self, cx: &mut Context<Self>) {
        let Some(q) = &self.quick else { return };
        let Some(a) = analysis(q) else { return };
        let clusters = clusters(a);
        if clusters.is_empty() {
            return;
        }
        let request = names_request(&clusters, |id| {
            q.sc.names.get(id).map(|f| f.value(cx)).unwrap_or_default()
        });
        self.sc_run_step(GuidedStepId::Names, "Saving cluster names…", request, cx);
    }

    fn sc_run_step(
        &mut self,
        id: GuidedStepId,
        busy: &str,
        request: QuickRequest,
        cx: &mut Context<Self>,
    ) {
        if !self
            .quick
            .as_ref()
            .and_then(analysis)
            .is_some_and(|a| ready_before(a, id))
        {
            return;
        }
        self.guided_run(
            Some(id),
            busy,
            vec![request],
            move |this, requests, mut results, window, cx| {
                let QuickResult {
                    sentence,
                    facts,
                    table,
                    tables,
                    figures,
                    ..
                } = results.remove(0);
                let checks = facts_list(&facts["checks"]);
                let status = if id == GuidedStepId::Compare
                    && table.is_some()
                    && checks
                        .iter()
                        .any(|c: &GuidedCheck| c.outcome == GuidedOutcome::Fail)
                {
                    // A shares-only run still makes a figure and summary.
                    GuidedStatus::Warning
                } else {
                    run_status(&checks)
                };
                let outputs = if finished(status) {
                    match &requests[0] {
                        QuickRequest::ScQuality { output, .. }
                        | QuickRequest::ScCluster { output, .. } => vec![output.clone()],
                        QuickRequest::ScMarkers { .. } => {
                            table.iter().map(|t| t.file.clone()).collect()
                        }
                        QuickRequest::ScNames { output, .. } => {
                            vec![output.clone(), NAMES_CSV.into()]
                        }
                        QuickRequest::ScCompare { .. } | QuickRequest::ScPathways { .. } => {
                            facts_list(&facts["outputs"])
                        }
                        _ => unreachable!(),
                    }
                } else {
                    Vec::new()
                };
                this.guided_update(
                    |a| {
                        if let Some(s) = step_mut(a, id) {
                            s.status = status;
                            s.requests = requests;
                            s.outputs = outputs;
                            s.set_figures(figures);
                            s.checks = checks;
                            s.sentence = sentence;
                            s.methods = facts["methods"].as_str().map(str::to_owned);
                            s.facts = facts;
                        }
                        outdate_after(a, id);
                    },
                    cx,
                );
                if id == GuidedStepId::Markers {
                    this.sc_fill_names(window, cx);
                }
                if table.is_some() || !tables.is_empty() {
                    this.guided_add_tables(tables.into_iter().chain(table), cx);
                }
            },
            cx,
        );
    }

    pub(crate) fn sc_ask_for_names(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(agents) = self.agents.clone() {
            self.show_agents = true;
            window.defer(cx, move |window, cx| {
                agents.update(cx, |a, cx| a.ask_about_analysis(
                    "Suggest a name for each cluster of this single-cell analysis from its top marker genes (quick_state lists them). Use quick_suggest with cluster_names; each name needs at least two of that cluster's markers; say Unknown when the markers don't point to one cell type.".into(),
                    window, cx,
                ));
            });
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Cluster, CutoffValues, ReadSample, change_cutoffs, names_request, sample_checks, samples,
        validate_suggestion,
    };
    use sandhill_proto::{
        GuidedAnalysis, GuidedInput, GuidedInputRole, GuidedKind, GuidedOutcome, GuidedStatus,
        GuidedStep, GuidedStepId, QuickFactor, QuickRequest, ScClusterName, ScCutoffs, ScSample,
    };

    fn analysis() -> GuidedAnalysis {
        GuidedAnalysis {
            version: 1,
            kind: GuidedKind::SingleCell,
            name: "PBMC analysis".into(),
            inputs: vec![
                input(
                    GuidedInputRole::CellRanger,
                    "data/pbmc/filtered_feature_bc_matrix",
                    Some("pbmc"),
                ),
                input(GuidedInputRole::SampleSheet, "data/samples.csv", None),
                input(
                    GuidedInputRole::CellRanger,
                    "data/pbmc2/filtered_feature_bc_matrix.h5",
                    Some("pbmc2"),
                ),
            ],
            geo_symbol_package: None,
            steps: GuidedKind::SingleCell
                .steps()
                .iter()
                .copied()
                .map(GuidedStep::new)
                .collect(),
            report_file: None,
            report_sha256: None,
        }
    }

    fn input(role: GuidedInputRole, file: &str, sample: Option<&str>) -> GuidedInput {
        GuidedInput {
            role,
            file: file.into(),
            sample: sample.map(str::to_owned),
            source: "/original".into(),
            downloaded: None,
            sha256: String::new(),
        }
    }

    #[test]
    fn samples_use_analysis_paths_and_join_conditions_by_sample_name() {
        let a = analysis();
        let factors = [
            QuickFactor::from_pairs("batch".into(), vec![("pbmc".into(), "1".into())]),
            QuickFactor::from_pairs(
                "Condition".into(),
                vec![
                    ("pbmc2".into(), "treated".into()),
                    ("elsewhere".into(), "control".into()),
                ],
            ),
        ];
        assert_eq!(
            samples(&a, &factors),
            [
                ScSample {
                    name: "pbmc".into(),
                    path: "data/pbmc/filtered_feature_bc_matrix".into(),
                    condition: None
                },
                ScSample {
                    name: "pbmc2".into(),
                    path: "data/pbmc2/filtered_feature_bc_matrix.h5".into(),
                    condition: Some("treated".into())
                },
            ]
        );
    }

    #[test]
    fn sample_checks_distinguish_a_single_sample_from_a_condition_of_one() {
        let mut read = vec![ReadSample {
            sample: "pbmc".into(),
            cells: 100,
            genes: 400,
            raw: true,
            mito_genes: 4,
        }];
        let mut samples = samples(&analysis(), &[]);
        let checks = sample_checks(&read, &samples[..1]);
        assert!(
            checks
                .iter()
                .any(|c| c.outcome == GuidedOutcome::Pass && c.text.starts_with("One sample:"))
        );
        read.push(ReadSample {
            sample: "pbmc2".into(),
            cells: 100,
            genes: 400,
            raw: true,
            mito_genes: 4,
        });
        samples[0].condition = Some("control".into());
        samples[1].condition = Some("treated".into());
        assert!(
            sample_checks(&read, &samples)
                .iter()
                .any(|c| c.outcome == GuidedOutcome::Warning)
        );
        read[1].raw = false;
        assert_eq!(
            sample_checks(&read, &samples)[0].outcome,
            GuidedOutcome::Fail
        );
    }

    fn clusters() -> Vec<Cluster> {
        vec![
            Cluster {
                cluster: "1".into(),
                cells: 412,
                genes: vec!["LYZ".into(), "S100A9".into()],
            },
            Cluster {
                cluster: "3".into(),
                cells: 24,
                genes: vec![],
            },
        ]
    }

    #[test]
    fn suggestions_require_a_current_cluster_and_two_distinct_top_markers() {
        let clusters = clusters();
        let mut name = ScClusterName {
            cluster: "1".into(),
            name: "Monocytes".into(),
            markers: vec!["LYZ".into(), "S100A9".into()],
        };
        let single = Some(GuidedKind::SingleCell);
        assert!(validate_suggestion(single, &clusters, &name).is_ok());
        assert!(validate_suggestion(Some(GuidedKind::BulkRnaseq), &clusters, &name).is_err());
        name.cluster = "2".into();
        assert!(validate_suggestion(single, &clusters, &name).is_err());
        name.cluster = "1".into();
        name.markers.pop();
        assert!(validate_suggestion(single, &clusters, &name).is_err());
        name.markers.push("LYZ".into());
        assert!(validate_suggestion(single, &clusters, &name).is_err());
        name.markers[1] = "CD3D".into();
        assert!(validate_suggestion(single, &clusters, &name).is_err());
    }

    #[test]
    fn names_request_includes_every_cluster_even_without_markers_or_a_name() {
        let request = names_request(&clusters(), |id| match id {
            "1" => (" Monocytes ".into(), vec!["LYZ".into(), "S100A9".into()]),
            _ => (" ".into(), vec![]),
        });
        let QuickRequest::ScNames {
            names,
            input,
            output,
        } = request
        else {
            panic!("not ScNames")
        };
        assert_eq!(input, "results/sc_clustered.rds");
        assert_eq!(output, "results/sc_named.rds");
        assert_eq!(
            names,
            [
                ScClusterName {
                    cluster: "1".into(),
                    name: "Monocytes".into(),
                    markers: vec!["LYZ".into(), "S100A9".into()]
                },
                ScClusterName {
                    cluster: "3".into(),
                    name: "Unknown".into(),
                    markers: vec![]
                },
            ]
        );
    }

    #[test]
    fn scop_cutoffs_parse_optional_minima_and_ribosomal_cutoff() {
        let mut values = CutoffValues {
            lower_mads: "2.5",
            upper_mads: "5",
            max_mito: "20",
            doublets: true,
            min_genes: "",
            min_counts: " ",
            remove_hb: false,
            max_hb: "5",
            max_ribo: "",
        };
        assert_eq!(values.parse().unwrap(), ScCutoffs::default());

        values.remove_hb = true;
        values.max_hb = " 7.5 ";
        values.max_ribo = "50";
        values.min_counts = "123";
        values.doublets = false;
        assert_eq!(
            values.parse().unwrap(),
            ScCutoffs {
                doublets: false,
                min_counts: Some(123.0),
                remove_hb: true,
                max_hb: 7.5,
                max_ribo: Some(50.0),
                ..ScCutoffs::default()
            },
        );
        values.max_ribo = "101";
        assert!(values.parse().is_none());
        values.max_ribo = "";
        values.max_hb = "-1";
        assert!(values.parse().is_none());
    }

    #[test]
    fn old_quality_request_loads_with_scop_defaults_and_keeps_explicit_cutoffs() {
        let request: QuickRequest = serde_json::from_value(serde_json::json!({
            "action": "sc_quality", "samples": [], "output": "results/sc_filtered.rds",
            "cutoffs": { "mads": 3, "min_genes": 200, "max_mito": 18 },
        }))
        .unwrap();
        let QuickRequest::ScQuality { cutoffs, .. } = request else {
            panic!("not quality")
        };
        assert_eq!(
            cutoffs,
            ScCutoffs {
                min_genes: Some(200.0),
                max_mito: 18.0,
                ..ScCutoffs::default()
            }
        );
    }

    #[test]
    fn changing_a_cutoff_outdates_quality_and_its_dependents_only() {
        let mut a = analysis();
        for s in &mut a.steps {
            s.status = GuidedStatus::Done;
        }
        a.steps[1].requests.push(QuickRequest::ScQuality {
            samples: Vec::new(),
            cutoffs: ScCutoffs::default(),
            output: "results/sc_filtered.rds".into(),
        });
        change_cutoffs(&mut a, ScCutoffs::default());
        assert!(a.steps.iter().all(|s| s.status == GuidedStatus::Done));
        change_cutoffs(
            &mut a,
            ScCutoffs {
                min_genes: Some(100.0),
                ..ScCutoffs::default()
            },
        );
        assert_eq!(a.steps[0].id, GuidedStepId::Samples);
        assert_eq!(a.steps[0].status, GuidedStatus::Done);
        assert!(
            a.steps[1..]
                .iter()
                .all(|s| s.status == GuidedStatus::OutOfDate)
        );
    }
}
