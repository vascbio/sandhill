//! An agent's requests to run single-cell's steps, in R and in Python
//! (`docs/design/ai-guide-plan.md`, “Single-cell, in R and Python”):
//! what a step's page would stop, the run itself, and which choices a run
//! changed, for its line in History. The card, the states and the answer
//! are the Guides' shared ones (`guided::ai_work`).

use sandhill_proto::{GuideChangeRow, GuidedStepId, QuickRequest, ScPathwayLibrary};
use serde_json::Value;

use super::python::download::Reviewed;
use super::{compare, pathways, python, view};
use crate::quick::guided::view::Shown;
use crate::workbench::Workbench;

/// Why a step can't run with what its page shows now, if it can't: what
/// keeps its Run button off, and what its footer says in place of Run.
/// What only an earlier step's results can tell is left until that step
/// has run.
pub(crate) fn problem(s: &Shown, id: GuidedStepId) -> Option<String> {
    use GuidedStepId::{Clusters, Compare, Normalise, Pathways, Quality};
    let python = python::is_python(&s.analysis);
    let (form, py) = (s.sc.form.as_ref(), s.sc.py.as_ref());
    if python {
        let doublets = py.is_none_or(|form| form.cutoffs.doublets);
        if let Some(block) = python::block(&s.q.python, id, doublets) {
            return Some(block.text());
        }
    }
    let name = id.label_in(s.analysis.kind);
    let open = match id {
        Quality if python => py.is_some_and(|form| form.cutoff_fields.is_some()),
        Quality => form.is_some_and(|form| form.cutoff_fields.is_some()),
        Compare => {
            s.sc.compare
                .as_ref()
                .is_some_and(|form| form.editor.is_some())
        }
        _ => false,
    };
    if open {
        return Some(format!(
            "{name} has its choices open in the Guide. Apply or cancel them there first."
        ));
    }
    let unread = match id {
        Normalise => py.is_some_and(|form| form.normalisation().is_none()),
        Clusters if python => py.is_some_and(|form| form.clustering().is_none()),
        Clusters => form.is_some_and(|form| form.cluster_settings().is_none()),
        _ => false,
    };
    if unread {
        return Some(format!(
            "{name} has a number in the Guide that can’t be read. Correct it there first."
        ));
    }
    if !super::ready_before(&s.analysis, id) {
        return None;
    }
    match id {
        Compare => compare::design(&s.q)
            .and_then(|design| design.description().err())
            .map(Into::into),
        Pathways if python => python::pathways::problem(s).map(Into::into).or_else(|| {
            let plan = python::pathways::chosen(&s.sc).filter(|plan| !plan.ready())?;
            Some(format!(
                "Pathways needs {} first: review its download in the Guide, on Pathways.",
                plan.info.label
            ))
        }),
        Pathways => view::pathways_problem(s).map(Into::into),
        _ => None,
    }
}

/// Runs a step as its own Run button does. A Python Pathways whose gene
/// sets aren't here never gets this far ([`problem`]): the button would
/// open their download's review, which only the analyst answers.
pub(crate) fn run(wb: &Workbench, id: GuidedStepId) {
    use GuidedStepId::{Clusters, Compare, Markers, Normalise, Pathways, Quality};
    match (id, wb.guide_is_python()) {
        (Quality, true) => wb.py_run_quality(),
        (Normalise, true) => wb.py_run_normalise(),
        (Clusters, true) => wb.py_run_clusters(),
        (Markers, true) => wb.py_run_markers(),
        (Compare, true) => wb.py_run_compare(),
        (Pathways, true) => wb.py_run_pathways(),
        (Quality, false) => wb.sc_run_quality(),
        (Clusters, false) => wb.sc_run_clusters(),
        (Markers, false) => wb.sc_run_markers(),
        (Compare, false) => wb.sc_run_compare(),
        (Pathways, false) => wb.sc_run_pathways(),
        _ => (),
    }
}

/// The choices' names as the steps' pages have them, by their names in a
/// request's settings.
const CHOICES: [(&str, &str); 24] = [
    ("lower_mads", "Deviations below the median"),
    ("upper_mads", "Deviations above the median"),
    ("mode", "Cutoffs"),
    ("max_mito", "Most % mitochondrial"),
    ("doublets", "Remove doublets"),
    ("remove_hb", "Remove red blood cells"),
    ("max_hb", "Most % hemoglobin"),
    ("max_ribo", "Most % ribosomal"),
    ("min_genes", "Fewest genes"),
    ("min_counts", "Fewest counts"),
    ("variable_genes", "Variable genes"),
    ("dims", "PCA dimensions"),
    ("resolution", "Resolution"),
    ("integrate", "Correct for Sample Differences"),
    ("min_cells", "Fewest cells of a cell type in a sample"),
    ("method", "Method"),
    ("padj", "Adjusted p below"),
    ("lfc", "|log2 fold change| above"),
    ("db", "Gene sets"),
    ("library", "Gene sets"),
    ("term_padj", "Term adjusted p below"),
    ("min_size", "Smallest gene set"),
    ("max_size", "Largest gene set"),
    ("simplify", "Merge similar GO terms"),
];

/// A library's name as the Pathways page lists it.
fn library_name(library: ScPathwayLibrary) -> &'static str {
    match library {
        ScPathwayLibrary::GoBp2021 => "GO biological process 2021",
        ScPathwayLibrary::GoCc2021 => "GO cellular component 2021",
        ScPathwayLibrary::GoMf2021 => "GO molecular function 2021",
        ScPathwayLibrary::Reactome2022 => "Reactome 2022",
        ScPathwayLibrary::WikiPathwaysHuman2021 => "WikiPathways 2021 human",
        ScPathwayLibrary::WikiPathwaysMouse2019 => "WikiPathways 2019 mouse",
        ScPathwayLibrary::KeggHuman2021 => "KEGG 2021 human, from Enrichr",
    }
}

/// One choice as its page words it.
fn said(key: &str, value: &Value) -> String {
    let named = |text: &str| -> String {
        match (key, text) {
            ("method", "deseq2") => "DESeq2",
            ("method", "edger") => "edgeR",
            ("method", "limma") => "limma",
            ("method", "ora") => "Over-representation",
            ("method", "gsea") => "GSEA",
            ("mode", "fixed") => "Fixed cutoffs",
            ("mode", "mads") => "Deviations in each sample",
            ("db", _) => pathways::DATABASES
                .iter()
                .find(|(id, _)| *id == text)
                .map_or(text, |(_, name)| name),
            _ => text,
        }
        .into()
    };
    match value {
        Value::Null => "Not set".into(),
        Value::Bool(on) => if *on { "On" } else { "Off" }.into(),
        // "500", not "500.0".
        Value::Number(number) => number
            .as_f64()
            .map_or_else(|| number.to_string(), |number| number.to_string()),
        _ if key == "library" => serde_json::from_value(value.clone()).map_or_else(
            |_| value.to_string(),
            |library| library_name(library).into(),
        ),
        _ => value.as_str().map_or_else(|| value.to_string(), named),
    }
}

/// The choices a request holds, one by one, in the page's order.
fn choices(request: &QuickRequest) -> Vec<(String, Value)> {
    // Python's resolution is one choice: found automatically, or set.
    if let QuickRequest::ScClusterPython { settings, .. } = request {
        let set = serde_json::to_value(settings).unwrap_or_default();
        let value = match &set["resolution"] {
            Value::Null => Value::from("Chosen automatically"),
            number => number.clone(),
        };
        return vec![("resolution".into(), value)];
    }
    let held = serde_json::to_value(request).unwrap_or_default();
    let mut found = Vec::new();
    // Pathways' own cutoffs are Compare conditions', said there.
    let parts: &[&str] = match request {
        QuickRequest::ScPathways { .. } => &["settings"],
        _ => &["settings", "cutoffs"],
    };
    for part in parts {
        for (key, value) in held[*part].as_object().into_iter().flatten() {
            match value {
                Value::Object(inner) => found.extend(inner.clone()),
                _ => found.push((key.clone(), value.clone())),
            }
        }
    }
    found
}

/// What a run chose otherwise than the run of the step before it, for its
/// line in History (B2).
pub(crate) fn changed_choices(before: &QuickRequest, after: &QuickRequest) -> Vec<GuideChangeRow> {
    let (before, after) = (choices(before), choices(after));
    let value = |of: &[(String, Value)], key: &str| {
        of.iter()
            .find(|(name, _)| name == key)
            .map_or(Value::Null, |(_, value)| value.clone())
    };
    CHOICES
        .iter()
        .filter_map(|(key, label)| {
            let (from, to) = (value(&before, key), value(&after, key));
            (from != to).then(|| GuideChangeRow {
                label: (*label).into(),
                from: Some(said(key, &from)),
                to: said(key, &to),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sandhill_proto::{
        QuickCutoffs, QuickDeMethod, ScClusterSettings, ScCompareSettings, ScCutoffs,
        ScEnrichMethod, ScPathwaySpecies, ScPathwaysSettings, ScPythonClustering,
        ScPythonCompareSettings, ScPythonCutoffs, ScPythonNormalisation, ScPythonPathwaysSettings,
        ScPythonQualityMode,
    };

    use super::*;

    const LIBRARIES: [ScPathwayLibrary; 7] = [
        ScPathwayLibrary::GoBp2021,
        ScPathwayLibrary::GoCc2021,
        ScPathwayLibrary::GoMf2021,
        ScPathwayLibrary::Reactome2022,
        ScPathwayLibrary::WikiPathwaysHuman2021,
        ScPathwayLibrary::WikiPathwaysMouse2019,
        ScPathwayLibrary::KeggHuman2021,
    ];

    /// Few values, so that two draws are often the same.
    fn number() -> impl Strategy<Value = f64> {
        prop::sample::select(vec![0.05, 3.0, 500.0])
    }

    fn cutoffs() -> impl Strategy<Value = QuickCutoffs> {
        (number(), number()).prop_map(|(padj, lfc)| QuickCutoffs { padj, lfc })
    }

    fn enrich() -> impl Strategy<Value = ScEnrichMethod> {
        prop::sample::select(vec![ScEnrichMethod::Ora, ScEnrichMethod::Gsea])
    }

    /// The runs of one step, by its number: every choice its page has.
    fn run(step: usize) -> BoxedStrategy<QuickRequest> {
        let some = || prop::option::of(number());
        let count = || prop::sample::select(vec![10_u32, 30, 2000]);
        let on = any::<bool>;
        match step {
            0 => (
                (number(), number(), number(), on(), on()),
                (some(), some(), some(), number()),
            )
                .prop_map(
                    |((lower, upper, mito, doublets, hb), (genes, counts, ribo, max_hb))| {
                        QuickRequest::ScQuality {
                            samples: Vec::new(),
                            cutoffs: ScCutoffs {
                                lower_mads: lower,
                                upper_mads: upper,
                                max_mito: mito,
                                doublets,
                                min_genes: genes,
                                min_counts: counts,
                                remove_hb: hb,
                                max_hb,
                                max_ribo: ribo,
                            },
                            output: String::new(),
                        }
                    },
                )
                .boxed(),
            1 => (on(), number(), number(), number(), on())
                .prop_map(|(mads, min_counts, min_genes, max_mito, doublets)| {
                    QuickRequest::ScQualityPython {
                        samples: Vec::new(),
                        cutoffs: ScPythonCutoffs {
                            mode: if mads {
                                ScPythonQualityMode::Mads
                            } else {
                                ScPythonQualityMode::Fixed
                            },
                            min_counts,
                            min_genes,
                            max_mito,
                            doublets,
                        },
                        output: String::new(),
                    }
                })
                .boxed(),
            2 => (count(), number(), on())
                .prop_map(|(dims, resolution, integrate)| QuickRequest::ScCluster {
                    input: String::new(),
                    settings: ScClusterSettings {
                        dims,
                        resolution,
                        integrate,
                    },
                    output: String::new(),
                })
                .boxed(),
            3 => (count(), count(), on())
                .prop_map(
                    |(variable_genes, dims, integrate)| QuickRequest::ScNormalisePython {
                        input: String::new(),
                        settings: ScPythonNormalisation {
                            variable_genes,
                            dims,
                            integrate,
                        },
                        output: String::new(),
                    },
                )
                .boxed(),
            4 => some()
                .prop_map(|resolution| QuickRequest::ScClusterPython {
                    input: String::new(),
                    settings: resolution.map_or(ScPythonClustering::Automatic, |resolution| {
                        ScPythonClustering::Fixed { resolution }
                    }),
                    output: String::new(),
                })
                .boxed(),
            5 => (
                count(),
                prop::sample::select(vec![
                    QuickDeMethod::Deseq2,
                    QuickDeMethod::Edger,
                    QuickDeMethod::Limma,
                ]),
                cutoffs(),
            )
                .prop_map(|(min_cells, method, cutoffs)| QuickRequest::ScCompare {
                    input: String::new(),
                    samples: Vec::new(),
                    conditions: Vec::new(),
                    settings: ScCompareSettings {
                        min_cells,
                        method,
                        cutoffs,
                    },
                    output: String::new(),
                    directory: String::new(),
                })
                .boxed(),
            6 => (count(), cutoffs())
                .prop_map(|(min_cells, cutoffs)| QuickRequest::ScComparePython {
                    input: String::new(),
                    samples: Vec::new(),
                    conditions: Vec::new(),
                    settings: ScPythonCompareSettings { min_cells, cutoffs },
                    directory: String::new(),
                })
                .boxed(),
            7 => (
                enrich(),
                prop::sample::select(pathways::DATABASES.to_vec()),
                number(),
                (count(), count(), on()),
            )
                .prop_map(
                    |(method, (db, _), term_padj, (min_size, max_size, simplify))| {
                        QuickRequest::ScPathways {
                            input: String::new(),
                            organism: "human".into(),
                            cutoffs: QuickCutoffs::default(),
                            settings: ScPathwaysSettings {
                                method,
                                db: db.into(),
                                term_padj,
                                min_size,
                                max_size,
                                simplify,
                            },
                            directory: String::new(),
                        }
                    },
                )
                .boxed(),
            _ => (
                prop::sample::select(LIBRARIES.to_vec()),
                enrich(),
                number(),
                (count(), count()),
            )
                .prop_map(|(library, method, term_padj, (min_size, max_size))| {
                    QuickRequest::ScPathwaysPython {
                        organism: ScPathwaySpecies::Human,
                        settings: ScPythonPathwaysSettings {
                            library,
                            method,
                            term_padj,
                            min_size,
                            max_size,
                        },
                        directory: String::new(),
                    }
                })
                .boxed(),
        }
    }

    proptest! {
        /// History names a changed choice when, and only when, one
        /// changed, in the page's words and never by its name in the
        /// record.
        #[test]
        fn history_says_every_changed_choice(
            (before, after) in (0..9usize).prop_flat_map(|step| (run(step), run(step))),
        ) {
            let rows = changed_choices(&before, &after);
            prop_assert_eq!(rows.is_empty(), before == after);
            for row in rows {
                let from = row.from.unwrap();
                prop_assert_ne!(&from, &row.to);
                for words in [&row.label, &from, &row.to] {
                    prop_assert!(!words.is_empty() && !words.contains(['_', '"', '{']), "{}", words);
                }
            }
        }
    }

    #[test]
    fn a_changed_choice_reads_as_its_page_does() {
        let clusters = |settings| QuickRequest::ScClusterPython {
            input: String::new(),
            settings,
            output: String::new(),
        };
        let rows = changed_choices(
            &clusters(ScPythonClustering::Automatic),
            &clusters(ScPythonClustering::Fixed { resolution: 1.0 }),
        );
        assert_eq!(
            rows,
            [GuideChangeRow {
                label: "Resolution".into(),
                from: Some("Chosen automatically".into()),
                to: "1".into(),
            }]
        );
    }

    /// The names are the daemon's, which lists the libraries.
    #[test]
    fn a_library_is_called_what_the_page_lists() {
        let listed: Vec<Value> = serde_json::from_str(include_str!(
            "../../../../crates/daemon/assets/quick/pathway-libraries.json"
        ))
        .unwrap();
        for library in LIBRARIES {
            let id = serde_json::to_value(library).unwrap();
            let label = listed.iter().find(|row| row["library"] == id).unwrap();
            assert_eq!(label["label"], library_name(library));
        }
    }
}
