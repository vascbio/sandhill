//! The check aid's Explore commands (`quick ...`, `crate::checks`): a
//! made-up session to picture and drive the explored table's Guide on a
//! Mac without R, and a preview of the Guide body over the editor until
//! the Guide tab's host draws it.
//!
//! - `quick sample`: a session with a counts table, a results table and an
//!   enrichment table, as if R had read them (nothing runs);
//! - `quick guide on|off`: the Guide body shown over the editor;
//! - `quick pick NAME`: the table the card describes;
//! - `quick open ITEM`: a fact opened (kind, gene, fc, padj, values,
//!   groups, comparison, cutoffs, organism);
//! - `quick keep close|save|export`: the Keep card, as closing (or Save
//!   Session…, Export…) asks it; `quick keep cancel`: its Cancel;
//! - `quick archive`: the archive checklist with made-up members;
//! - `quick suggest`: an AI suggestion on the card;
//! - `quick de [off]`: Find Changed Genes' Set Up a Comparison…;
//! - `quick state`: what the session says now.

use nsh_core::prelude::*;
use sandhill_proto::{
    GeneIds, Known, QuickArchiveMember, QuickCard, QuickColumn, QuickColumnKind, QuickComparison,
    QuickFactor, QuickFrom, QuickRecognition, QuickTable, QuickTableKind, QuickValues,
};

use super::archive::{Archive, ArchivePicker};
use super::{GuideRecord, Item, KeepReason, Quick, merge};
use crate::workbench::Workbench;

thread_local! {
    /// The Guide body shows over the editor (check aid only).
    static PREVIEW: Signal<bool> = nsh_core::element::create_root(|| signal(false)).1;
}

fn preview() -> Signal<bool> {
    PREVIEW.with(|p| *p)
}

fn column(name: &str, kind: QuickColumnKind, examples: &[&str]) -> QuickColumn {
    QuickColumn {
        name: name.into(),
        kind,
        missing: 0,
        distinct: 100,
        whole: kind == QuickColumnKind::Number,
        min: None,
        max: None,
        examples: examples.iter().map(|s| s.to_string()).collect(),
        patterns: Default::default(),
    }
}

fn recognition(kind: QuickTableKind) -> QuickRecognition {
    QuickRecognition {
        kind,
        tool: None,
        gene: None,
        gene_ids: None,
        organism: None,
        fc: None,
        padj: None,
        pvalue: None,
        mean: None,
        mean_log: false,
        samples: vec![],
        values: None,
        groups: vec![],
        sample_column: None,
        term: None,
        count: None,
        ratio: None,
        dates: 0,
        question: None,
    }
}

const SAMPLES: [&str; 6] = [
    "ctrl_1", "ctrl_2", "ctrl_3", "treat_1", "treat_2", "treat_3",
];

/// A made-up session: counts, results and enrichment terms, as R would
/// have read them.
pub fn sample_session(record: GuideRecord) -> Quick {
    use QuickColumnKind::{Number, Text};
    let mut counts = QuickTable {
        name: "counts".into(),
        file: "counts.csv".into(),
        sheet: None,
        rows: 21_458,
        columns: std::iter::once(column(
            "gene_id",
            Text,
            &["ENSG00000141510", "ENSG00000012048"],
        ))
        .chain(
            SAMPLES
                .iter()
                .map(|s| column(s, Number, &["12", "0", "431"])),
        )
        .collect(),
        recognition: recognition(QuickTableKind::Counts),
    };
    counts.recognition.gene = Some("gene_id".into());
    counts.recognition.gene_ids = Some(GeneIds::Ensembl);
    counts.recognition.organism = Some("human".into());
    counts.recognition.samples = SAMPLES.iter().map(|s| s.to_string()).collect();
    counts.recognition.values = Some(QuickValues::Counts);
    let mut results = QuickTable {
        name: "de_results".into(),
        file: "de_results.csv".into(),
        sheet: None,
        rows: 18_902,
        columns: vec![
            column("gene", Text, &["TP53", "BRCA1"]),
            column("baseMean", Number, &["120.4"]),
            column("log2FoldChange", Number, &["1.92"]),
            column("pvalue", Number, &["1e-8"]),
            column("padj", Number, &["3e-6"]),
        ],
        recognition: recognition(QuickTableKind::Results),
    };
    results.recognition.gene = Some("gene".into());
    results.recognition.gene_ids = Some(GeneIds::Symbol);
    results.recognition.fc = Some("log2FoldChange".into());
    results.recognition.padj = Some("padj".into());
    results.recognition.mean = Some("baseMean".into());
    let mut terms = QuickTable {
        name: "go_terms".into(),
        file: "go_terms.tsv".into(),
        sheet: None,
        rows: 312,
        columns: vec![
            column("Description", Text, &["response to virus"]),
            column("p.adjust", Number, &["0.001"]),
            column("Count", Number, &["14"]),
            column("GeneRatio", Text, &["14/220"]),
        ],
        recognition: recognition(QuickTableKind::Enrichment),
    };
    terms.recognition.term = Some("Description".into());
    terms.recognition.padj = Some("p.adjust".into());
    terms.recognition.count = Some("Count".into());
    terms.recognition.ratio = Some("GeneRatio".into());
    let mut card = QuickCard::default();
    for table in [&counts, &results, &terms] {
        merge(&mut card, table);
    }
    card.factors = Some(Known::found(vec![QuickFactor::from_pairs(
        "condition".into(),
        SAMPLES
            .iter()
            .map(|s| {
                let level = if s.starts_with("ctrl") {
                    "control"
                } else {
                    "treated"
                };
                (s.to_string(), level.to_string())
            })
            .collect(),
    )]));
    card.scratch = true;
    card.sources = vec!["/Users/example/Downloads/counts.csv".into()];
    Quick {
        record,
        card,
        card_read: true,
        tables: vec![counts, results, terms],
        shown: Some("counts".into()),
        viewing: Some("counts".into()),
        loaded_in: Some("check-session".into()),
        inputs: Some(super::Inputs::new()),
        ..Quick::default()
    }
}

/// The Guide body over the editor while the check asks for it.
pub fn guide_preview(wb: &Workbench) -> AnyElement {
    let (wb, shown) = (wb.clone(), wb.quick);
    let p = crate::look::palette();
    when(
        move || preview().get() && shown.with(Option::is_some),
        move || {
            view()
                .absolute()
                .inset_0()
                .bg(p.bg)
                .child(super::view::explored_guide(&wb))
        },
    )
    .into_element()
}

pub fn run(wb: &Workbench, arg: &str) -> Result<String, String> {
    let (cmd, rest) = arg.split_once(' ').unwrap_or((arg, ""));
    let rest = rest.trim();
    match cmd {
        "sample" => {
            let quick = wb.in_window(|| sample_session(GuideRecord::Table));
            wb.quick.set(Some(quick));
            Ok(String::new())
        }
        "guide" => {
            preview().set(rest != "off");
            Ok(String::new())
        }
        "pick" => {
            let name = rest.to_string();
            wb.update_quick(|q| {
                q.shown = Some(name.clone());
                q.viewing = Some(name);
                q.open = None;
            });
            Ok(String::new())
        }
        "open" => {
            let item = match rest {
                "kind" => Item::Kind,
                "gene" => Item::Gene,
                "fc" => Item::Fc,
                "padj" => Item::Padj,
                "values" => Item::Values,
                "groups" => Item::Groups,
                "comparison" => Item::Comparison,
                "cutoffs" => Item::Cutoffs,
                "organism" => Item::Organism,
                other => return Err(format!("no fact {other}")),
            };
            wb.quick_toggle(item);
            Ok(String::new())
        }
        "keep" if rest == "cancel" => {
            wb.quick_cancel_keep();
            Ok(String::new())
        }
        "keep" => {
            let reason = match rest {
                "save" => KeepReason::Save,
                "export" => KeepReason::Export,
                _ => KeepReason::Close,
            };
            wb.quick_ask_keep(reason);
            Ok(String::new())
        }
        "archive" => {
            let member = |index: usize, name: &str| QuickArchiveMember {
                index,
                name: name.into(),
                sample_counts: true,
            };
            let picker = ArchivePicker {
                tables: Vec::new(),
                sample_sheet: false,
                archives: vec![Archive {
                    path: "/Users/example/Downloads/GSE000000_RAW.tar".into(),
                    members: vec![
                        member(0, "GSM1_ctrl_1.counts.txt.gz"),
                        member(1, "GSM2_ctrl_2.counts.txt.gz"),
                        member(2, "GSM3_treat_1.counts.txt.gz"),
                    ],
                    checked: vec![true, true, true],
                }],
            };
            wb.update_quick(|q| q.archive_picker = Some(picker));
            Ok(String::new())
        }
        "de" => {
            wb.update_quick(|q| q.show_differential = rest != "off");
            Ok(String::new())
        }
        "suggest" => {
            wb.update_quick(|q| {
                q.card.comparison = Some(Known {
                    value: QuickComparison {
                        higher: "treated".into(),
                        lower: "control".into(),
                    },
                    from: QuickFrom::Suggested,
                })
            });
            Ok(String::new())
        }
        "state" => wb
            .with_quick_untracked(|q| {
                format!(
                    " shown={:?} open={:?} busy={:?} error={:?} keeping={} archive={} tables={}",
                    q.shown,
                    q.open,
                    q.busy,
                    q.error,
                    q.keeping.is_some(),
                    q.archive_picker.is_some(),
                    q.card.tables.len()
                )
            })
            .ok_or_else(|| "no session".to_string()),
        other => Err(format!("no quick command {other}")),
    }
}
