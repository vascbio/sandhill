//! Single-cell Guide steps (scop, `docs/design/scop-plan.md`; pseudobulk,
//! `pseudobulk-plan.md`). Each request reads the project's saved files.
//! Ported from `app/src/quick/single_cell.rs`.

use std::collections::HashMap;

use nsh_core::prelude::*;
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

pub mod compare;
pub mod pathways;
pub mod python;
mod run;
#[cfg(test)]
mod state_tests;
pub mod view;

const FILTERED: &str = "results/sc_filtered.rds";
const CLUSTERED: &str = "results/sc_clustered.rds";
const MARKERS: &str = "sc_markers";
const NAMED: &str = "results/sc_named.rds";
const COMPARED: &str = "results/sc_compared.rds";
const NAMES_CSV: &str = "results/sc_cluster_names.csv";
const REPLICATES: &str =
    "Clusters describe cell types; comparing conditions needs several samples per condition.";

/// The single-cell Guide's forms and what is being read, kept per window
/// (`Guide::sc`). Text fields are signals made under the window's owner.
#[derive(Clone, Default)]
pub struct ScGuide {
    pub sheet_loading: bool,
    pub sheet_error: Option<String>,
    pub form: Option<ScForm>,
    /// A Python analysis's choices (`python::PyForm`).
    pub py: Option<python::PyForm>,
    pub compare: Option<compare::CompareForm>,
    pub pathways: Option<pathways::PathwaysForm>,
    pub names: HashMap<String, NameField>,
    pub suggestions: HashMap<String, ScClusterName>,
    /// SCSA's suggestions in a Python analysis, by cluster, until Use.
    pub scsa: HashMap<String, python::names::ScsaSuggestion>,
    /// What SCSA's last suggestions found to warn about.
    pub scsa_checks: Vec<GuidedCheck>,
    /// SCSA's marker database in a Python analysis.
    pub database: python::download::Download<sandhill_proto::ScsaDownloadPlan>,
    /// A Python analysis's Pathways choices.
    pub py_pathways: Option<python::pathways::PyPathwaysForm>,
    /// The gene set libraries Python's Pathways can use, as last listed.
    pub libraries: Option<Result<sandhill_proto::ScPathwayLibraries, String>>,
    /// The chosen library's download.
    pub gene_sets: python::download::Download<sandhill_proto::ScGeneSetDownloadPlan>,
}

impl PartialEq for ScGuide {
    fn eq(&self, _: &Self) -> bool {
        false
    }
}

#[derive(Clone)]
pub struct ScForm {
    pub cutoffs: ScCutoffs,
    pub cutoff_fields: Option<CutoffFields>,
    pub dims: Signal<String>,
    pub resolution: Signal<String>,
    pub integrate: bool,
}

#[derive(Clone)]
pub struct CutoffFields {
    pub lower_mads: Signal<String>,
    pub upper_mads: Signal<String>,
    pub min_genes: Signal<String>,
    pub min_counts: Signal<String>,
    pub max_mito: Signal<String>,
    pub doublets: bool,
    pub remove_hb: bool,
    pub max_hb: Signal<String>,
    pub max_ribo: Signal<String>,
}

#[derive(Clone)]
pub struct NameField {
    pub input: Signal<String>,
    /// Keep marker evidence only if the label still matches the one used.
    evidence: Option<ScClusterName>,
}

#[derive(Deserialize)]
pub struct ReadSample {
    pub sample: String,
    pub cells: u64,
    pub genes: u64,
    raw: bool,
    mito_genes: u64,
}

#[derive(Deserialize)]
pub struct QualitySample {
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

pub struct Cluster {
    pub cluster: String,
    pub cells: u64,
    pub genes: Vec<String>,
}

fn facts_list<T: serde::de::DeserializeOwned>(value: &Value) -> Vec<T> {
    Vec::deserialize(value).unwrap_or_default()
}

pub fn analysis(quick: &Quick) -> Option<&GuidedAnalysis> {
    quick
        .analysis
        .as_ref()
        .filter(|a| a.kind == GuidedKind::SingleCell)
}

pub fn input_names(quick: &Quick) -> impl Iterator<Item = &String> {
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

pub fn sample_condition_factor(factors: &[QuickFactor]) -> Option<&QuickFactor> {
    compare::condition_factor(factors)
}

pub fn read_samples(step: &GuidedStep) -> Vec<ReadSample> {
    facts_list(&step.facts["samples"])
}

pub fn quality_samples(step: &GuidedStep) -> Vec<QualitySample> {
    facts_list(&step.facts["samples"])
}

/// The organism the single-cell steps use: the one the gene names show,
/// else the one recorded for the analysis (a GEO study's, or the user's).
pub fn sc_organism<'a>(step: Option<&'a GuidedStep>, card: &'a QuickCard) -> Option<&'a str> {
    step.and_then(|s| s.facts["organism"].as_str()).or_else(|| {
        card.organism
            .as_ref()
            .and_then(Known::usable)
            .map(String::as_str)
    })
}

pub fn organism(step: &GuidedStep, read: &[ReadSample], card: &QuickCard) -> String {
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

pub fn ready_before(analysis: &GuidedAnalysis, id: GuidedStepId) -> bool {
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

pub fn clusters(analysis: &GuidedAnalysis) -> Vec<Cluster> {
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

pub fn validate_suggestion(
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
    QuickRequest::ScNames {
        input: CLUSTERED.into(),
        names: cluster_names(clusters, field),
        output: NAMED.into(),
    }
}

/// Every cluster's name as typed (blank is "Unknown"), with the markers of
/// the suggestion it came from while it still reads as suggested.
fn cluster_names(
    clusters: &[Cluster],
    field: impl Fn(&str) -> (String, Vec<String>),
) -> Vec<ScClusterName> {
    clusters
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
        .collect()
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

/// A text field's value, made under the current owner.
fn field(text: String) -> Signal<String> {
    signal(text)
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
    /// The cutoffs as typed (tracked), or `None` while one doesn't read.
    pub fn value(&self) -> Option<ScCutoffs> {
        CutoffValues {
            lower_mads: &self.lower_mads.get(),
            upper_mads: &self.upper_mads.get(),
            max_mito: &self.max_mito.get(),
            doublets: self.doublets,
            min_genes: &self.min_genes.get(),
            min_counts: &self.min_counts.get(),
            remove_hb: self.remove_hb,
            max_hb: &self.max_hb.get(),
            max_ribo: &self.max_ribo.get(),
        }
        .parse()
    }
}

impl ScForm {
    /// The cluster settings as typed (tracked).
    pub fn cluster_settings(&self) -> Option<ScClusterSettings> {
        let dims = self.dims.get().trim().parse().ok()?;
        Some(ScClusterSettings {
            dims: (dims > 0).then_some(dims)?,
            resolution: nonnegative(&self.resolution.get(), f64::INFINITY)?,
            integrate: self.integrate,
        })
    }
}

impl NameField {
    pub fn label(&self) -> String {
        self.input.get_untracked().trim().into()
    }

    fn value(&self) -> (String, Vec<String>) {
        let label = self.label();
        let evidence = self
            .evidence
            .as_ref()
            .filter(|n| n.name == label)
            .map(|n| n.markers.clone())
            .unwrap_or_default();
        (label, evidence)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Cluster, CutoffValues, ReadSample, change_cutoffs, names_request, sample_checks,
        sample_condition_factor, samples, validate_suggestion,
    };
    use sandhill_proto::{
        GuidedAnalysis, GuidedInput, GuidedInputRole, GuidedKind, GuidedLanguage, GuidedOutcome,
        GuidedStatus, GuidedStep, GuidedStepId, QuickFactor, QuickRequest, ScClusterName,
        ScCutoffs, ScSample,
    };

    fn analysis() -> GuidedAnalysis {
        GuidedAnalysis {
            figure_colours: None,
            reads: None,
            language: Default::default(),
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
            imaging: None,
            qpcr: None,
            blots: None,
            geo_symbol_package: None,
            steps: GuidedKind::SingleCell
                .steps()
                .iter()
                .copied()
                .map(GuidedStep::new)
                .collect(),
            report_file: None,
            report_sha256: None,
            design: None,
        }
    }

    fn input(role: GuidedInputRole, file: &str, sample: Option<&str>) -> GuidedInput {
        GuidedInput {
            bytes: None,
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
            QuickFactor::from_pairs(
                "Condition".into(),
                vec![
                    ("pbmc2".into(), "treated".into()),
                    ("elsewhere".into(), "control".into()),
                ],
            ),
            QuickFactor::from_pairs("batch".into(), vec![("pbmc".into(), "1".into())]),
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

    /// Q1364: the factor in Your samples' first column is the condition
    /// compared, in R and in Python alike (their samples are read the same
    /// way), not a factor named condition further along; moving another
    /// factor first changes it.
    #[test]
    fn the_first_column_is_the_condition_in_r_and_in_python() {
        let factors = |first_donor: bool| {
            let donor = QuickFactor::from_pairs(
                "donor".into(),
                vec![("pbmc".into(), "A".into()), ("pbmc2".into(), "B".into())],
            );
            let condition = QuickFactor::from_pairs(
                "condition".into(),
                vec![
                    ("pbmc".into(), "control".into()),
                    ("pbmc2".into(), "treated".into()),
                ],
            );
            if first_donor {
                vec![donor, condition]
            } else {
                vec![condition, donor]
            }
        };
        for language in [GuidedLanguage::R, GuidedLanguage::Python] {
            let mut a = analysis();
            a.language = language;
            let by = |first_donor: bool| -> Vec<Option<String>> {
                samples(&a, &factors(first_donor))
                    .into_iter()
                    .map(|s| s.condition)
                    .collect()
            };
            assert_eq!(
                by(true),
                [Some("A".into()), Some("B".into())],
                "{language:?}"
            );
            assert_eq!(
                by(false),
                [Some("control".into()), Some("treated".into())],
                "{language:?}"
            );
            assert_eq!(
                sample_condition_factor(&factors(true)).map(|f| f.name.as_str()),
                Some("donor")
            );
        }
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
