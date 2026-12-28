//! The check aid's Explore commands (`quick ...`, `crate::checks`): a
//! made-up session to picture and drive the explored table's Guide on a
//! Mac without R.
//!
//! - `quick sample`: a session with a counts table, a results table and an
//!   enrichment table, as if R had read them (nothing runs);
//! - `quick guided-running`, `quick guided-counting`: a made-up human bulk
//!   RNA-seq Guide (lung fibroblasts, control and TGF-β) while Find
//!   changed genes runs again 1m 12s in, or while the quick count counts
//!   sample 5 of 8, to picture the running indicators (nothing runs;
//!   Juanjose, 2026-12-07, Q925–Q927); `quick guided-counting N`: with N
//!   samples counted (1 to 7), to see the thin bar move as one more is;
//! - `quick guided-send downloading|sending|ready`: the same analysis's
//!   Count the reads with Download on This Mac and Send under way, made up
//!   (nothing downloads; 2026-12-14, the Stop Download button's width);
//! - `quick guided-pipeline running|stopped|failed|continued|unplaced|nomap`: the
//!   same analysis while the full pipeline runs (nf-core/rnaseq on
//!   lab-server), with its metro map as the drawings `run`, `failed` and
//!   `resumed` show it (made up; `docs/design/metro-map-plan.md`, phase 1);
//! - `quick guided-pipeline-file PATH [atac|chip|cut]`: the same page with a state a
//!   real run's background program sent (its reply, as saved); with `atac`
//!   the made-up analysis is a Bulk ATAC-seq one;
//! - `quick guided-station-file PATH`: the metro map's station popups
//!   answered from PATH, a JSON object of station id to its samples
//!   (`PipelineStationDetail`), made by hand to match such a state; `quick
//!   guided-station ID [tab|quick]`: that station's popup opened on the
//!   page's map (or the tab's, or the quick count's small map); `quick guided-map open|close|in|out|fit`: the
//!   map's own tab and its zoom;
//! - `quick guide [off]`: the Guide tab picked (or the Guide closed);
//! - `quick install-packages`, `install-review`, `install-done`,
//!   `install-state`: Install beside a "Missing R packages" stop, the
//!   review's Install, Done, and where the install is (`missing_packages`);
//! - `quick pick NAME`: the table the card describes;
//! - `quick open ITEM`: a fact opened (kind, gene, fc, padj, values,
//!   groups, comparison, cutoffs, organism), or Pathways' cutoffs
//!   (pathway-cutoffs);
//! - `quick keep close|save|export`: the Keep card, as closing (or Save
//!   Session…, Export…) asks it; `quick keep cancel`: its Cancel;
//! - `quick one-file [save|cancel|NAME]`: Save as One File…'s card, its
//!   Save (the file written for real), its Cancel, or NAME typed in it;
//!   `quick again [fresh]`: the
//!   question for a file opened again answered Go to the Copy (or Open the
//!   File Again);
//! - `quick archive`: the archive checklist with made-up members;
//! - `quick suggest`: an AI suggestion on the card;
//! - `quick de [off]`: Find Changed Genes' Set Up a Comparison…;
//! - `quick state`: what the session says now; `quick tables`: its
//!   tables, factors, comparison and outputs.
//! - `quick new-table`: New Table… (statistics phase 1); `quick
//!   measure-paste TEXT`: TEXT pasted into its grid from the picked cell,
//!   as ⌘V pastes it (`\t` between cells, `\n` between rows).
//!   `quick measure-one-row sample|experiment|repeat`: what one row is,
//!   answered. `quick measure-state`: the picked cell, whether the
//!   grid has the keyboard, and what its text box holds. `quick
//!   measure-show ROW COL`: that cell scrolled to, not picked. `quick
//!   measure-panel choose|options|methods` (Options… is a dialog, Q1378,
//!   with `quick measure-option title|axis|kind VALUE` and `quick
//!   measure-options-preview|keep|cancel`), `quick measure-pairs` (Change…
//!   on chosen pairs, one ticked), `quick measure-rename NAME` and `quick
//!   measure-import PATH`: the rest of phase 1's screens. `quick
//!   measure-result-several`: the drawing's three cytokines and their result. `quick measure-result`:
//!   the drawings' PSA table pasted into a new table and its result shown
//!   as R returns it (made up: `quick::measure::made_up`; no figure).
//!   `quick measure-result-phase2 two-way|wells|gap`: phase 2's drawings;
//!   `quick measure-result-phase3 docetaxel|enza|hba1c|elisa|myc [PNG]`:
//!   phase 3's, answered as drawn, with the engine's own reply on them
//!   and, given, its figure drawn from the same table;
//!   `quick measure-result-phase4 remission|cetuximab|stages [PNG]`:
//!   phase 4's drawings answered, with the engine's reply on the app's own
//!   request; `quick measure-p4-table remission|cetuximab`: the table
//!   pasted and waiting for its one answer; `quick measure-p4-cells`:
//!   Ki67 counts of cells in three samples a group, Cells said; `quick
//!   measure-make-shares`: Make a Table of Shares.
//!   `quick measure-p5-table colonies|viability|pairs|remission`: phase
//!   5's tables pasted as drawn; `quick measure-result-phase5 pairs [PNG]`:
//!   Freireich's pairs answered, with the engine's reply; `quick
//!   measure-groups-layout`: Groups side by side picked; `quick figure-page
//!   [PNG]`: Figure 2 with four drawn tables and the engine's reply (and
//!   its picture); `quick figure-page-methods`: its Script and Methods….
//!   `quick measure-xy-table`: the docetaxel table pasted and waiting for
//!   what each repeat is; `quick measure-xy-choose`: Change… on the shown
//!   curve;
//!   `quick measure-from-guide`: the shown table as if a Guide's Explore
//!   This Table opened it.
//!
//! On a real session (Explore a Table opened on a real table), each doing
//! what its button does: `quick make PLOT` (`volcano`, `pca`…), `quick
//! group FACTOR SAMPLE LEVEL|-`, `quick comparison HIGHER LOWER`, `quick
//! reference FACTOR LEVEL` (Levels…' reference), `quick
//! organism human|mouse`, `quick de-method deseq2|edger|limma`, `quick
//! de-first FACTOR`, `quick de-second FACTOR|none` (Within each), `quick
//! de-design N` (the Nth ready-made design, from 1), `quick analyze` (Find
//! Changed Genes), `quick
//! enrich-method M`, `quick enrich-sets S`, `quick enrich` (Find Enriched
//! Pathways), `quick symbols TABLE` (Add Gene Symbols) and `quick keep-now` (the Keep card's Keep).

use sandhill_proto::{
    GeneIds, Known, QuickArchiveMember, QuickCard, QuickColumn, QuickColumnKind, QuickComparison,
    QuickDeMethod, QuickEnrichMethod, QuickFactor, QuickFrom, QuickGeneSets, QuickPlot,
    QuickRecognition, QuickTable, QuickTableKind, QuickValues,
};

use super::archive::{Archive, ArchivePicker};
use super::{Edit, GuideRecord, Item, KeepReason, Quick, merge};
use crate::workbench::Workbench;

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

pub fn run(wb: &Workbench, arg: &str) -> Result<String, String> {
    let (cmd, rest) = arg.split_once(' ').unwrap_or((arg, ""));
    let rest = rest.trim();
    match cmd {
        "sample" => {
            let quick = wb.in_window(|| sample_session(GuideRecord::Table));
            wb.quick.set(Some(quick));
            Ok(String::new())
        }
        "guided-running" => {
            let quick = wb.in_window(guided_running_session);
            wb.quick.set(Some(quick));
            Ok(String::new())
        }
        "guided-counting" => {
            let counted = rest.parse().ok().filter(|n| (1..8).contains(n));
            let (quick, reads) =
                wb.in_window(|| guided_counting_session_at(counted.unwrap_or(4)));
            wb.guide.reads.set(reads);
            wb.quick.set(Some(quick));
            Ok(String::new())
        }
        "guided-send" => {
            use crate::quick::guided::reads::reference_send::Transfer;
            let (quick, mut reads) = wb.in_window(guided_counting_session);
            reads.reference_transfer = Some(match rest.trim() {
                "sending" => Transfer::Sending {
                    received: 297_000_000,
                    bytes: 849_000_000,
                    stopping: false,
                },
                "ready" => Transfer::Ready,
                _ => Transfer::Downloading {
                    job: Some(Box::new(crate::welcome::install_job::Job {
                        id: "made-up".into(),
                        log: None,
                        title: "Download on This Mac and Send".into(),
                        output: "GRCh38.primary_assembly.genome.fa.gz: 297 MB of 849 MB downloaded\n"
                            .into(),
                        finished: None,
                        details: false,
                        change: None,
                        failure: None,
                        developer_tools: None,
                    })),
                    stopping: false,
                },
            });
            wb.guide.reads.set(reads);
            wb.quick.set(Some(quick));
            Ok(String::new())
        }
        "guided-pipeline-file" => {
            // A state a real run's daemon sent (its reply as saved), shown
            // on the made-up analysis's page; with `atac`, `chip` or `cut`
            // after it, the made-up analysis is a Bulk ATAC-seq, a ChIP-seq or
            // a CUT&Tag one (its Find the peaks page and step list).
            let rest = rest.trim();
            let cut = rest.ends_with(" cut");
            let (path, kind) = if let Some(path) = rest.strip_suffix(" atac") {
                (path, Some(sandhill_proto::GuidedKind::BulkAtacseq))
            } else if let Some(path) = rest
                .strip_suffix(" chip")
                .or_else(|| rest.strip_suffix(" cut"))
            {
                (path, Some(sandhill_proto::GuidedKind::ChipCut))
            } else {
                (rest, None)
            };
            let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            let reply: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            let state: sandhill_proto::PipelineRunState =
                serde_json::from_value(reply.get("result").cloned().unwrap_or(reply))
                    .map_err(|e| e.to_string())?;
            let continued = state.reused_steps > 0;
            let (mut quick, mut reads) = wb.in_window(|| guided_pipeline_session("running"));
            if let Some(kind) = kind
                && let Some(analysis) = quick.analysis.as_mut()
            {
                use sandhill_proto::{GuidedKind, GuidedStatus, GuidedStepId};
                analysis.kind = kind;
                analysis.name = if cut {
                    "H3K27me3 K562 CUT&Tag".into()
                } else if kind == GuidedKind::ChipCut {
                    "CTCF K562 and GM12878".into()
                } else {
                    "K562 and HepG2 ATAC".into()
                };
                if cut && let Some(reads) = analysis.reads.as_mut() {
                    reads.atac = Some(Box::new(sandhill_proto::AtacReadGroups {
                        assignments: Vec::new(),
                        needs_confirmation: false,
                        chip: Some(sandhill_proto::ChipChoice {
                            method: sandhill_proto::ChipMethod::CutTag,
                            antibody: "H3K27me3".into(),
                            target: sandhill_proto::ChipTarget::BroadMark,
                            spike_in: sandhill_proto::ChipSpikeIn::EColi,
                        }),
                    }));
                }
                analysis.steps.clear();
                analysis.add_missing_steps();
                for step in &mut analysis.steps {
                    if step.id == GuidedStepId::Reads {
                        step.status = GuidedStatus::Done;
                    }
                }
            }
            reads.pipeline.state = Some(state);
            reads.pipeline.continued = continued;
            wb.guide.reads.set(reads);
            wb.quick.set(Some(quick));
            Ok(String::new())
        }
        "guided-station-file" => {
            let text = std::fs::read_to_string(rest.trim()).map_err(|e| e.to_string())?;
            let made_up: std::collections::BTreeMap<String, sandhill_proto::PipelineStationDetail> =
                serde_json::from_str(&text).map_err(|e| e.to_string())?;
            STATIONS.with(|s| *s.borrow_mut() = made_up);
            Ok(String::new())
        }
        "guided-station" => {
            use crate::quick::guided::reads::metro::Where;
            let mut words = rest.split_whitespace();
            let id = words.next().unwrap_or_default().to_owned();
            let place = match words.next() {
                Some("tab") => Where::Tab,
                Some("quick") => Where::Quick,
                _ => Where::Page,
            };
            wb.pipeline_map.ui.popup.set(Some((place, id.clone())));
            if place == Where::Quick {
                wb.reads_station(id, true);
            } else {
                wb.pipeline_station(id, true);
            }
            Ok(String::new())
        }
        "guided-map" => {
            match rest.trim() {
                "open" => wb.show_pipeline_map(),
                "close" => wb.close_pipeline_map(),
                "in" => press_zoom(wb, 1.25),
                "out" => press_zoom(wb, 0.8),
                "fit" => {
                    wb.pipeline_map.zoom.set(1.0);
                    wb.pipeline_map.pan.set((0.0, 0.0));
                }
                other => return Err(format!("guided-map {other}?")),
            }
            Ok(String::new())
        }
        "guided-pipeline" => {
            let kind = rest.trim().to_owned();
            let (quick, reads) = wb.in_window(move || guided_pipeline_session(&kind));
            wb.guide.reads.set(reads);
            wb.quick.set(Some(quick));
            Ok(String::new())
        }
        "guide" => {
            if rest == "off" {
                if wb.guide_tab_visible_untracked() {
                    wb.toggle_guide_from_menu();
                }
            } else {
                if !wb.guide_tab_visible_untracked() {
                    wb.toggle_guide_from_menu();
                }
                wb.select_guide();
            }
            Ok(String::new())
        }
        // Statistics phase 1: New Table…, and text pasted into its grid
        // from the picked cell as ⌘V pastes it (`\t` and `\n` written so).
        "new-table" => {
            wb.quick_new_table();
            Ok(String::new())
        }
        "measure-result" => {
            // The drawings' PSA table pasted into a new table, told one
            // experiment per row, and its result as stats.R returns it.
            use crate::quick::measure::made_up::{PSA, psa_reply};
            let (_, ui) = wb.measure_ui().ok_or("no typed table is shown")?;
            ui.grid.update(|g| {
                g.paste(PSA);
            });
            wb.measure_changed();
            wb.measure_one_row(sandhill_proto::OneRowIs::Experiment);
            wb.measure_set_values("PSA in the medium".into(), "ng/mL".into());
            wb.measure_show_reply(&psa_reply())?;
            Ok(String::new())
        }
        // The rest of phase 1's screens, for pictures: a panel opened on
        // the shown result, chosen pairs with one ticked, a rename, and a
        // file added as a table of measurements.
        "measure-panel" | "measure-pairs" => {
            use crate::quick::measure::{ChooseDraft, OptionsDraft, Panel};
            let (_, ui) = wb.measure_ui().ok_or("no typed table is shown")?;
            let spec = ui
                .outcome
                .with_untracked(|o| o.as_ref().map(|o| o.spec.clone()))
                .ok_or("no result is shown")?;
            let choose = |compare, pairs| {
                Panel::Choose(ChooseDraft {
                    compare,
                    compare_as: spec.compare_as,
                    test: spec.test,
                    pairs,
                    correction: spec.correction.clone(),
                    inside: None,
                    xy: None,
                    survival: None,
                    counts: None,
                })
            };
            let panel = match (cmd, rest) {
                ("measure-pairs", _) => {
                    let g = &spec.groups;
                    let pair = [g.first().cloned().unwrap_or_default(), g.get(1).cloned().unwrap_or_default()];
                    choose(sandhill_proto::CompareWith::Pairs, vec![pair])
                }
                (_, "choose") => choose(spec.compare, spec.pairs.clone()),
                (_, "options") => {
                    // A dialog over the window (Q1378), as Options… opens it.
                    ui.names_made.update(|n| *n += 1);
                    ui.options.set(Some(OptionsDraft::new(spec.options.clone())));
                    let shown = wb.measure_ui().map(|(name, _)| name);
                    wb.guide.measure_options.set(shown);
                    return Ok(String::new());
                }
                (_, "methods") => Panel::Methods,
                _ => return Err("measure-panel choose|options|methods".into()),
            };
            ui.names_made.update(|n| *n += 1);
            ui.panel.set(panel);
            Ok(String::new())
        }
        "measure-rename" => {
            wb.measure_rename(rest.to_string());
            Ok(String::new())
        }
        "measure-import" => {
            wb.measure_add_files(vec![rest.to_string()]);
            Ok(String::new())
        }
        "measure-result-several" => {
            // The drawing's three cytokines pasted into a new table, told
            // one sample of an experiment, compared as ratios, and their
            // result as stats.R returns it (made up; no figure).
            use crate::quick::measure::made_up::{CYTOKINES, cytokines_reply};
            let (_, ui) = wb.measure_ui().ok_or("no typed table is shown")?;
            ui.grid.update(|g| {
                g.paste(CYTOKINES);
            });
            wb.measure_changed();
            wb.measure_one_row(sandhill_proto::OneRowIs::Experiment);
            wb.measure_set_values("In the medium".into(), "pg/mL".into());
            wb.measure_set_compare_as(sandhill_proto::CompareAs::Ratios);
            wb.measure_show_reply(&cytokines_reply())?;
            Ok(String::new())
        }
        // Phase 2's drawings, pasted into a new table (`rest`: the table's
        // name) and answered, with the engine's reply (made up; no figure).
        "measure-result-phase2" => {
            use crate::quick::measure::made_up::{
                CRP, LUCIFERASE, VIABLE, gap_reply, two_way_reply, wells_reply,
            };
            use sandhill_proto::{CompareAs, OneRowIs, RepeatIs};
            let (_, ui) = wb.measure_ui().ok_or("no typed table is shown")?;
            let (text, reply, values) = match rest {
                "two-way" => (VIABLE, two_way_reply(), ("Viable cells after 5 days", "thousands")),
                "wells" => (LUCIFERASE, wells_reply(), ("Luciferase", "thousand light units")),
                "gap" => (CRP, gap_reply(), ("CRP in the blood", "mg/L")),
                _ => return Err("two-way, wells or gap".into()),
            };
            ui.grid.update(|g| {
                g.paste(text);
            });
            wb.measure_changed();
            match rest {
                "two-way" => wb.measure_each_repeat(RepeatIs::Experiment),
                "wells" => wb.measure_one_row(OneRowIs::Well),
                _ => wb.measure_one_row(OneRowIs::Experiment),
            }
            wb.measure_set_values(values.0.into(), values.1.into());
            wb.measure_set_compare_as(CompareAs::Ratios);
            wb.measure_show_reply(&reply)?;
            Ok(String::new())
        }
        // Phase 3's drawings (X and Y), pasted into a new table, answered
        // as drawn, with the engine's own reply on them; `rest` may add
        // the path of the figure the engine drew from the same table.
        "measure-result-phase3" | "measure-xy-table" => {
            use crate::quick::measure::made_up as m;
            use sandhill_proto::{OneRowIs, XyRepeat};
            let (_, ui) = wb.measure_ui().ok_or("no typed table is shown")?;
            let (which, png) = rest.split_once(' ').unwrap_or((rest, ""));
            let which = if cmd == "measure-xy-table" { "docetaxel" } else { which };
            let (text, reply, values) = match which {
                "docetaxel" => (m::DOCETAXEL, m::docetaxel_reply(), ("Viability", "% of untreated")),
                "enza" => (m::ENZA_DOSE, m::enza_dose_reply(), ("Viability", "% of vehicle")),
                "hba1c" => (m::HBA1C, m::hba1c_reply(), ("HbA1c", "%")),
                "elisa" => (m::IL6_ELISA, m::il6_elisa_reply(), ("Absorbance at 450 nm", "")),
                "myc" => (m::MYC_ACTD, m::myc_actd_reply(), ("MYC mRNA", "% of time 0")),
                _ => return Err("docetaxel, enza, hba1c, elisa or myc".into()),
            };
            ui.grid.update(|g| {
                g.paste(text);
            });
            wb.measure_changed();
            wb.measure_set_values(values.0.into(), values.1.into());
            if cmd == "measure-xy-table" {
                return Ok(String::new());
            }
            match which {
                "hba1c" => {
                    // Two measures of the same rows: X and Y when picked.
                    wb.measure_xy_layout();
                    wb.measure_one_row(OneRowIs::Sample);
                }
                "elisa" => {
                    wb.measure_xy_repeat(XyRepeat::Wells);
                    wb.measure_xy_dilution(2.0);
                }
                _ => wb.measure_xy_repeat(XyRepeat::Experiment),
            }
            wb.measure_show_reply(&reply)?;
            if !png.is_empty() {
                use base64::Engine as _;
                let bytes = std::fs::read(png).map_err(|e| format!("{png}: {e}"))?;
                let url = format!(
                    "data:image/png;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(bytes)
                );
                ui.figure.set(Some(url));
            }
            Ok(String::new())
        }
        // Phase 4's drawings: the table waiting for its one answer, or
        // answered with the engine's reply on the app's own request (and
        // the engine's figure, when given).
        "measure-result-phase4" | "measure-p4-table" => {
            use crate::quick::measure::made_up as m;
            let (_, ui) = wb.measure_ui().ok_or("no typed table is shown")?;
            let (which, png) = rest.split_once(' ').unwrap_or((rest, ""));
            let (text, reply) = match which {
                "remission" => (m::REMISSION, m::remission_reply()),
                "cetuximab" => (m::CETUXIMAB, m::cetuximab_reply()),
                "stages" => (m::STAGES, m::stages_reply()),
                _ => return Err("remission, cetuximab or stages".into()),
            };
            // A table pasted already (its question pictured) is answered
            // as it is.
            if ui.grid.with_untracked(crate::quick::measure::grid::Grid::no_values) {
                ui.grid.update(|g| {
                    g.paste(text);
                });
                wb.measure_changed();
            }
            if which != "remission" {
                wb.measure_set_values("Organoid lines".into(), String::new());
            }
            if cmd == "measure-p4-table" {
                return Ok(String::new());
            }
            if which == "remission" {
                wb.measure_event_value("1".into());
            } else {
                // Counts, said (phase 5, Q1212), then what each count is.
                wb.measure_numbers(sandhill_proto::NumbersAre::Counts);
                wb.measure_each_count(sandhill_proto::CountIs::Person);
            }
            wb.measure_show_reply(&reply)?;
            if !png.is_empty() {
                use base64::Engine as _;
                let bytes = std::fs::read(png).map_err(|e| format!("{png}: {e}"))?;
                let url = format!(
                    "data:image/png;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(bytes)
                );
                ui.figure.set(Some(url));
            }
            Ok(String::new())
        }
        // Counts of cells from a few samples (Q1197): the table pasted,
        // Counts picked, Cells said; then Make a Table of Shares.
        "measure-p4-cells" => {
            let (_, ui) = wb.measure_ui().ok_or("no typed table is shown")?;
            ui.grid.update(|g| {
                g.paste("\tKi67+ cells\tKi67− cells\nCtrl 1\t120\t380\nCtrl 2\t90\t410\nCtrl 3\t105\t395\nsiKD 1\t40\t460\nsiKD 2\t55\t445\nsiKD 3\t48\t452\n");
            });
            wb.measure_changed();
            wb.measure_counts_layout();
            wb.measure_each_count(sandhill_proto::CountIs::Cells);
            Ok(String::new())
        }
        "measure-make-shares" => {
            wb.measure_make_shares();
            Ok(String::new())
        }
        // Phase 5's drawings: a table pasted as drawn (colonies waiting for
        // what its numbers are, viability read as X and Y, Freireich's
        // pairs), and the pairs' result with the engine's reply.
        "measure-p5-table" | "measure-result-phase5" => {
            use crate::quick::measure::made_up as m;
            let (_, ui) = wb.measure_ui().ok_or("no typed table is shown")?;
            let (which, png) = rest.split_once(' ').unwrap_or((rest, ""));
            let text = match which {
                "colonies" => m::COLONIES,
                "viability" => m::VIABILITY4,
                "pairs" => m::REMISSION_PAIRS,
                "remission" => m::REMISSION,
                _ => return Err("colonies, viability, pairs or remission".into()),
            };
            if ui.grid.with_untracked(crate::quick::measure::grid::Grid::no_values) {
                ui.grid.update(|g| {
                    g.paste(text);
                });
                wb.measure_changed();
            }
            if cmd == "measure-p5-table" {
                return Ok(String::new());
            }
            wb.measure_event_value("1".into());
            wb.measure_show_reply(&m::pairs_reply())?;
            if !png.is_empty() {
                use base64::Engine as _;
                let bytes = std::fs::read(png).map_err(|e| format!("{png}: {e}"))?;
                ui.figure.set(Some(format!(
                    "data:image/png;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(bytes)
                )));
            }
            Ok(String::new())
        }
        // Groups side by side picked on the shown table (Q1212).
        "measure-groups-layout" => {
            wb.measure_groups_layout();
            Ok(String::new())
        }
        // The figure page (`p5-figure-page`): four of the drawings' tables
        // answered and drawn, on Figure 2, with the engine's reply on the
        // app's own request and, given, the page it drew.
        "figure-page" => {
            use crate::quick::measure::made_up as m;
            let tables = m::page_tables();
            wb.update_quick(|q| {
                for t in &tables {
                    if !q.card.tables.iter().any(|x| x.name == t.name) {
                        q.card.tables.push(t.clone());
                    }
                }
                let mut page = sandhill_proto::FigurePage::new("Figure 2".into());
                page.panels = tables
                    .iter()
                    .map(|t| sandhill_proto::PageRef { table: t.name.clone(), wide: false })
                    .collect();
                q.card.pages.retain(|p| p.name != "Figure 2");
                q.card.pages.push(page);
                q.page = Some(("Figure 2".into(), crate::quick::measure::page::PageUi::new()));
                q.measure = None;
            });
            let png = if rest.is_empty() {
                None
            } else {
                use base64::Engine as _;
                let bytes = std::fs::read(rest).map_err(|e| format!("{rest}: {e}"))?;
                Some(format!(
                    "data:image/png;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(bytes)
                ))
            };
            wb.page_show_reply(&m::page_reply(), png)?;
            Ok(String::new())
        }
        "figure-page-methods" => {
            let (_, ui) = wb.page_shown().ok_or("no figure page is shown")?;
            ui.methods.set(true);
            Ok(String::new())
        }
        "measure-xy-choose" => {
            let (_, ui) = wb.measure_ui().ok_or("no typed table is shown")?;
            ui.names_made.update(|n| *n += 1);
            crate::quick::measure::view::open_choose(Vec::new(), ui);
            Ok(String::new())
        }
        // The shown table as if a Guide's Explore This Table opened it
        // (`p2-explore-from-guide`; made up, nothing runs).
        "measure-from-guide" => {
            let name = wb
                .with_quick_untracked(|q| q.shown.clone())
                .flatten()
                .ok_or("no table is shown")?;
            wb.update_quick(|q| {
                if let Some(m) = q
                    .card
                    .tables
                    .iter_mut()
                    .find(|t| t.name == name)
                    .and_then(|t| t.measure.as_mut())
                {
                    m.from_guide = Some(sandhill_proto::FromGuide {
                        guide: "RT-qPCR".into(),
                        project: "THP-1 LPS qPCR".into(),
                        folder: String::new(),
                        groups_from: "Your samples".into(),
                        measures_from: "Targets".into(),
                    });
                }
            });
            Ok(String::new())
        }
        "measure-show" => {
            let mut v = rest.split_whitespace().map(str::parse::<u32>);
            let (Some(Ok(row)), Some(Ok(col))) = (v.next(), v.next()) else {
                return Err("measure-show ROW COL".into());
            };
            let (_, ui) = wb.measure_ui().ok_or("no typed table is shown")?;
            let row = row.checked_sub(1);
            ui.kept
                .show((row, format!("g{}", col.saturating_sub(1))), 0.0);
            Ok(String::new())
        }
        "measure-state" => {
            let (_, ui) = wb.measure_ui().ok_or("no typed table is shown")?;
            let at = ui.grid.with_untracked(|g| g.active);
            Ok(format!(
                " picked={at:?} keyboard={} part={} typed={:?}",
                ui.keyboard.get_untracked(),
                ui.part.get_untracked(),
                ui.typed.get_untracked()
            ))
        }
        "measure-one-row" => {
            let answer = match rest {
                "sample" => sandhill_proto::OneRowIs::Sample,
                "experiment" => sandhill_proto::OneRowIs::Experiment,
                "repeat" => sandhill_proto::OneRowIs::Repeat,
                _ => return Err("measure-one-row sample|experiment|repeat".into()),
            };
            wb.measure_one_row(answer);
            Ok(String::new())
        }
        // Options…' dialog (Q1378): a box typed or a kind picked, as its
        // controls do, and its buttons.
        "measure-option" => {
            let (name, ui) = wb.measure_ui().ok_or("no typed table is shown")?;
            let (key, value) = rest.split_once(' ').unwrap_or((rest, ""));
            match key {
                "title" => ui.title.set(value.to_string()),
                "axis" => ui.axis_name.set(value.to_string()),
                "kind" => ui.options.update(|o| {
                    if let Some(o) = o.as_mut() {
                        o.options.kind = value.to_string();
                    }
                }),
                _ => return Err(format!("measure-option title|axis|kind VALUE, for {name}")),
            }
            Ok(String::new())
        }
        "measure-options-preview" | "measure-options-keep" | "measure-options-cancel" => {
            let (name, _) = wb.measure_ui().ok_or("no typed table is shown")?;
            let (_, a, ui) = wb
                .measure_options_parts(&name)
                .ok_or("the table's Options… isn't open")?;
            use crate::quick::measure::view::options;
            match cmd {
                "measure-options-preview" => options::preview(&a, ui),
                "measure-options-keep" => options::close(&a, ui, true),
                _ => options::close(&a, ui, false),
            }
            Ok(String::new())
        }
        "measure-paste" => {
            let (name, ui) = wb.measure_ui().ok_or("no typed table is shown")?;
            let facts = wb.measure_facts(&name).ok_or("the table isn't typed")?;
            let text = rest.replace("\\t", "\t").replace("\\n", "\n");
            let mut changed = false;
            ui.grid.update(|g| changed = super::measure::layouts::paste(&facts, g, &text));
            if changed {
                wb.measure_changed();
            }
            Ok(String::new())
        }
        "pick" => {
            let name = rest.to_string();
            wb.update_quick(|q| {
                q.page = None;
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
                "pathway-cutoffs" => Item::PathwayCutoffs,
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
        "keep-folder" => {
            wb.quick_keep_change_folder();
            Ok(String::new())
        }
        "one-file" => {
            match rest {
                "save" => wb.one_file_save(),
                "cancel" => wb.one_file_cancel(),
                "" => wb.one_file_ask(),
                // The name typed in the card.
                name => {
                    if let Some(Some(inputs)) = wb.with_quick_untracked(|q| q.inputs) {
                        inputs.one_file_name.set(name.to_string());
                    }
                }
            }
            Ok(String::new())
        }
        "again" => {
            match rest {
                "fresh" => wb.again_open_fresh(),
                _ => wb.again_go(),
            }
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
                    " shown={:?} open={:?} busy={:?} error={:?} keeping={} archive={} tables={} loaded={:?} made={} sentence={:?}",
                    q.shown,
                    q.open,
                    q.busy,
                    q.error,
                    q.keeping.is_some(),
                    q.archive_picker.is_some(),
                    q.card.tables.len(),
                    q.loaded_in,
                    q.made,
                    q.sentence
                )
            })
            .ok_or_else(|| "no session".to_string()),
        // The real session's buttons, by the method each calls.
        "tables" => wb
            .with_quick_untracked(|q| {
                let tables: Vec<String> = q
                    .card
                    .tables
                    .iter()
                    .map(|t| {
                        format!(
                            "{} ({:?}, gene {:?}, ids {:?}, {} samples)",
                            t.name,
                            t.kind.value,
                            t.gene.as_ref().map(|g| g.value.clone()),
                            t.gene_ids.as_ref().map(|g| g.value),
                            t.samples.as_ref().map_or(0, |s| s.value.len())
                        )
                    })
                    .collect();
                let factors: Vec<String> = super::factors(&q.card)
                    .iter()
                    .map(|f| format!("{}: {:?}", f.name, f.levels))
                    .collect();
                format!(
                    " {} | factors [{}] | comparison {:?} | organism {:?} | outputs {:?}",
                    tables.join(" | "),
                    factors.join("; "),
                    q.card.comparison.as_ref().map(|c| &c.value),
                    q.card.organism.as_ref().map(|o| &o.value),
                    q.outputs
                )
            })
            .ok_or_else(|| "no session".to_string()),
        "install-packages" | "install-review" | "install-done" | "install-state" => {
            crate::missing_packages::explore_check(wb, cmd)
        }
        "make" => {
            let plot: QuickPlot = serde_json::from_value(serde_json::Value::String(rest.into()))
                .map_err(|_| format!("no plot {rest:?}"))?;
            wb.quick_make(plot);
            Ok(String::new())
        }
        "group" => {
            // `group FACTOR SAMPLE LEVEL|-`
            let parts: Vec<&str> = rest.split_whitespace().collect();
            let [factor, sample, level] = parts[..] else {
                return Err("expected FACTOR SAMPLE LEVEL".into());
            };
            let level = (level != "-").then(|| level.to_string());
            wb.quick_edit(Edit::Group(factor.into(), sample.into(), level));
            Ok(String::new())
        }
        "comparison" => {
            let (higher, lower) = rest.split_once(' ').ok_or("expected HIGHER LOWER")?;
            wb.quick_edit(Edit::Comparison(higher.into(), lower.trim().into()));
            Ok(String::new())
        }
        "reference" => {
            // `reference FACTOR LEVEL`: Levels…' reference, the first level.
            let (factor, level) = rest.split_once(' ').ok_or("expected FACTOR LEVEL")?;
            let index = wb
                .with_quick_untracked(|q| {
                    super::factors(&q.card)
                        .iter()
                        .find(|f| f.name == factor)?
                        .levels
                        .iter()
                        .position(|l| l == level.trim())
                })
                .flatten()
                .ok_or_else(|| format!("no level {level} of {factor}"))?;
            wb.quick_edit(Edit::ReferenceLevel(factor.into(), index));
            Ok(String::new())
        }
        "organism" => {
            wb.quick_edit(Edit::Organism((!rest.is_empty()).then(|| rest.to_string())));
            Ok(String::new())
        }
        "de-method" => {
            let method = match rest {
                "deseq2" => QuickDeMethod::Deseq2,
                "edger" => QuickDeMethod::Edger,
                "limma" => QuickDeMethod::Limma,
                other => return Err(format!("no method {other:?}")),
            };
            wb.update_quick(|q| q.de.method = method);
            Ok(String::new())
        }
        "de-first" => {
            let name = rest.to_string();
            wb.update_quick(|q| {
                q.de.first = Some(name);
                q.de.reset_pairs();
                q.de.effect = None;
            });
            Ok(String::new())
        }
        // The factor under Within each ("none" for None), and a ready-made
        // design by its place in the list (from 1), as their presses do.
        "de-second" => {
            let name = (rest != "none" && !rest.is_empty()).then(|| rest.to_string());
            wb.update_quick(|q| {
                q.de.second = name;
                q.de.question = None;
                q.de.effect = None;
            });
            Ok(String::new())
        }
        "de-design" => {
            let n: usize = rest
                .parse()
                .map_err(|_| format!("de-design {rest:?}: give its place, from 1"))?;
            let question = wb
                .with_quick_untracked(|q| {
                    let table = crate::quick::guided::counts_table(q)?.clone();
                    let choices = q.de.choices(&q.card, &table);
                    let (first, second) = q.de.chosen(&choices);
                    let designs =
                        crate::quick::differential::ready_designs(first?, second, &q.card);
                    designs.get(n.checked_sub(1)?).map(|d| d.question)
                })
                .flatten()
                .ok_or(format!("no design {n}"))?;
            wb.update_quick(|q| {
                q.de.own = false;
                q.de.question = Some(question);
                q.de.effect = None;
            });
            Ok(String::new())
        }
        "analyze" => {
            wb.quick_analyze();
            Ok(String::new())
        }
        "enrich-method" | "enrich-sets" => {
            let value = serde_json::Value::String(rest.into());
            if cmd == "enrich-method" {
                let method: QuickEnrichMethod =
                    serde_json::from_value(value).map_err(|_| format!("no method {rest:?}"))?;
                wb.quick_set_enrichment(|c| c.method = method);
            } else {
                let sets: QuickGeneSets =
                    serde_json::from_value(value).map_err(|_| format!("no gene sets {rest:?}"))?;
                wb.quick_set_enrichment(|c| c.sets = sets);
            }
            Ok(String::new())
        }
        "enrich" => {
            wb.quick_enrich();
            Ok(String::new())
        }
        "symbols" => {
            wb.quick_add_symbols(rest.to_string());
            Ok(String::new())
        }
        "keep-now" => {
            wb.quick_keep();
            Ok(String::new())
        }
        other => Err(format!("no quick command {other}")),
    }
}

// ---- Running, made up (Juanjose, 2026-12-07, Q925–Q927) -------------------

/// The made-up human bulk RNA-seq analysis of the running drawings: lung
/// fibroblasts, control and TGF-β, four samples each.
const FIBROBLASTS: [&str; 8] = [
    "ctrl_1", "ctrl_2", "ctrl_3", "ctrl_4", "tgfb_1", "tgfb_2", "tgfb_3", "tgfb_4",
];

fn fibroblast_analysis(
    reads: Option<sandhill_proto::GuidedReads>,
) -> sandhill_proto::GuidedAnalysis {
    use sandhill_proto::{GuidedAnalysis, GuidedKind, GuidedLanguage};
    let mut analysis = GuidedAnalysis {
        figure_colours: None,
        reads,
        language: GuidedLanguage::R,
        version: 1,
        kind: GuidedKind::BulkRnaseq,
        name: "Lung fibroblasts, TGF-β".into(),
        inputs: Vec::new(),
        imaging: None,
        qpcr: None,
        blots: None,
        geo_symbol_package: None,
        steps: Vec::new(),
        report_file: None,
        report_sha256: None,
        design: None,
    };
    analysis.add_missing_steps();
    analysis
}

thread_local! {
    /// The station popups' made-up answers (`quick guided-station-file`).
    static STATIONS: std::cell::RefCell<
        std::collections::BTreeMap<String, sandhill_proto::PipelineStationDetail>,
    > = std::cell::RefCell::default();
}

/// A station's made-up samples, when the check aid gave some.
pub fn station_detail(id: &str) -> Option<sandhill_proto::PipelineStationDetail> {
    STATIONS.with(|s| s.borrow().get(id).cloned())
}

/// The tab's zoom, as − and + change it (about the middle).
fn press_zoom(wb: &Workbench, by: f64) {
    let zoom = wb.pipeline_map.zoom.get_untracked();
    wb.pipeline_map.zoom.set((zoom * by).clamp(0.5, 8.0));
}

/// `quick guided-running`: the analysis while Find changed genes runs
/// again, 1m 12s in, its last run 1m 52s; Pathways out of date (nothing
/// runs: the state is made up, to picture the Guide on a Mac without R).
pub fn guided_running_session() -> Quick {
    use sandhill_proto::{GuidedStatus, GuidedStepId};
    let mut analysis = fibroblast_analysis(None);
    for step in &mut analysis.steps {
        step.status = match step.id {
            GuidedStepId::Samples | GuidedStepId::Quality | GuidedStepId::Changed => {
                GuidedStatus::Done
            }
            GuidedStepId::Pathways => GuidedStatus::OutOfDate,
            _ => GuidedStatus::NotRun,
        };
        if step.id == GuidedStepId::Changed {
            step.last_run_ms = Some(112_000);
            step.sentence = Some("1,204 genes higher and 1,086 lower with TGF-β.".into());
        }
    }
    let session = "made-up-r".to_string();
    let words = "Finding changed genes…".to_string();
    Quick {
        analysis: Some(analysis),
        loaded_in: Some(session.clone()),
        busy: Some(words.clone()),
        running: Some((session.clone(), Some(GuidedStepId::Changed))),
        step_open: Some(GuidedStepId::Changed),
        work: Some(super::guided::running::Work {
            step: Some(GuidedStepId::Changed),
            started_ms: crate::workbench::now_ms() - 72_000,
            words,
            session: Some(session),
            kind: sandhill_proto::StepRunKind::Step,
            carried: false,
            first: false,
        }),
        ..Quick::default()
    }
}

/// `quick guided-counting`: the analysis from FASTQ files while the quick
/// count counts sample 5 of 8, with its thin bar (made up as above).
pub fn guided_counting_session() -> (Quick, crate::quick::guided::reads::ReadsGuide) {
    guided_counting_session_at(4)
}

/// The same with `counted` of the 8 samples counted and the next counting.
fn guided_counting_session_at(counted: usize) -> (Quick, crate::quick::guided::reads::ReadsGuide) {
    use sandhill_proto::{
        GuidedStatus, GuidedStepId, ReadsRunState, ReadsSampleProgress, ReadsSampleStage,
        ReadsStage,
    };
    let reads: sandhill_proto::GuidedReads = serde_json::from_value(serde_json::json!({
        "selection": {
            "organism": "human",
            "sample_sheet": "reads/samples.csv",
            "samples": FIBROBLASTS.iter().map(|name| serde_json::json!({
                "name": name,
                "included": true,
                "lanes": [{
                    "lane": "L001",
                    "read1": {"path": format!("reads/{name}_R1.fastq.gz"), "bytes": 2_400_000_000_u64},
                    "read2": {"path": format!("reads/{name}_R2.fastq.gz"), "bytes": 2_400_000_000_u64},
                }],
            })).collect::<Vec<_>>(),
        },
        "reference": null,
        "tools": [],
    }))
    .expect("a made-up reads record");
    let mut analysis = fibroblast_analysis(Some(reads));
    for step in &mut analysis.steps {
        if step.id == GuidedStepId::Reads {
            step.status = GuidedStatus::Done;
        }
    }
    let samples = FIBROBLASTS
        .iter()
        .enumerate()
        .map(|(ix, name)| {
            let stage = match ix {
                ix if ix < counted => ReadsSampleStage::Done,
                ix if ix == counted => ReadsSampleStage::Counting,
                _ => ReadsSampleStage::Waiting,
            };
            let done = stage == ReadsSampleStage::Done;
            ReadsSampleProgress {
                cells: None,
                name: (*name).into(),
                stage,
                reads: done.then_some(31_200_000),
                percent_counted: done.then_some(93.0),
                library_type: done.then(|| "ISR".into()),
                message: None,
            }
        })
        .collect();
    let state = ReadsRunState {
        stage: ReadsStage::CountingSamples,
        terminal: Some("made-up-count".into()),
        started_at: Some(1),
        elapsed_seconds: 72 * 60,
        estimated_remaining_seconds: Some(38 * 60 + 20),
        completed_samples: counted,
        samples,
        can_continue: false,
        ..Default::default()
    };
    let quick = Quick {
        analysis: Some(analysis),
        loaded_in: Some("made-up-r".into()),
        step_open: Some(GuidedStepId::CountReads),
        ..Quick::default()
    };
    let guide = crate::quick::guided::reads::ReadsGuide {
        state: Some(state),
        ..Default::default()
    };
    (quick, guide)
}

/// `quick guided-pipeline KIND`: the fibroblast analysis while the full
/// pipeline runs, its metro map as drawn (made up, nothing runs).
pub fn guided_pipeline_session(kind: &str) -> (Quick, crate::quick::guided::reads::ReadsGuide) {
    use sandhill_proto::{
        PipelineFailure, PipelineFailureKind, PipelineMap, PipelineRunState,
        PipelineSampleProgress, PipelineSampleStage as Stage, PipelineSetupLine, PipelineSetupStep,
        PipelineStage, PipelineStation, PipelineStationRoute as Route,
        PipelineStationState as State, PipelineStepState, PipelineStudyRow, PipelineStudyStep,
        PipelineUnplaced,
    };
    let (quick, mut guide) = guided_counting_session();
    let running = matches!(kind, "running" | "continued" | "unplaced" | "nomap" | "");
    // The route of a default run, as Sandhill's table has it.
    const ROUTE: &[(&str, bool)] = &[
        ("fastq_in", true),
        ("cat_fastq", false),
        ("fastqc_raw", true),
        ("umi_tools_extract", false),
        ("trimgalore", true),
        ("fastqc_trimmed", false),
        ("bbsplit", false),
        ("ribodetector", false),
        ("fastqc_filtered", false),
        ("infer_strandedness", true),
        ("star", true),
        ("umi_tools_dedup", false),
        ("salmon_quant", true),
        ("tximport_ga", true),
        ("summarized_exp_ga", true),
        ("picard", true),
        ("bedtools", true),
        ("bedgraph", true),
        ("stringtie", true),
        ("rseqc", true),
        ("preseq", false),
        ("qualimap", true),
        ("dupradar", true),
        ("featurecounts", true),
        ("deseq2_pca", true),
        ("kraken2", false),
        ("multiqc_final", true),
        ("report_final", true),
    ];
    // Each station's done and running samples, as the drawing `run`.
    let at = |id: &str| -> (u32, u32) {
        match id {
            "fastq_in" | "fastqc_raw" | "trimgalore" | "infer_strandedness" => (8, 0),
            "star" => (5, 2),
            "salmon_quant" => (4, 1),
            "picard" => (3, 1),
            "bedtools" | "stringtie" => (3, 0),
            "bedgraph" | "rseqc" => (2, 1),
            "qualimap" | "dupradar" | "featurecounts" => (2, 0),
            _ => (0, 0),
        }
    };
    let study = [
        "tximport_ga",
        "summarized_exp_ga",
        "deseq2_pca",
        "multiqc_final",
        "report_final",
    ];
    let stations = ROUTE
        .iter()
        .map(|(id, stop)| {
            let total = if study.contains(id) { 1 } else { 8 };
            let (mut done, mut busy) = at(id);
            if !running {
                busy = 0;
            }
            let mut failed = Vec::new();
            let mut reused = 0;
            if kind == "failed" && *id == "star" {
                failed.push("tgfb_3".to_owned());
                busy = 0;
            }
            if kind == "continued" && done == total {
                reused = done;
            }
            if kind == "continued" && *id == "star" {
                done = 5;
                reused = 4;
            }
            let state = if !*stop {
                State::NotInRun
            } else if !failed.is_empty() {
                State::Failed
            } else if busy > 0 {
                State::Running
            } else if done >= total && reused >= done {
                State::Reused
            } else if done >= total {
                State::Done
            } else if done > 0 {
                State::PartDone
            } else {
                State::Waiting
            };
            PipelineStation {
                id: (*id).into(),
                route: if *stop { Route::Stop } else { Route::Pass },
                state,
                done,
                total,
                running: busy,
                reused,
                failed,
                retrying: false,
            }
        })
        .collect();
    let map = PipelineMap {
        method: None,
        more_lines: Vec::new(),
        pipeline: "nf-core/rnaseq".into(),
        release: "3.28.0".into(),
        commit: crate::quick::guided::reads::metro::RNASEQ.commit.clone(),
        line: "star_salmon".into(),
        stations,
        unplaced: if kind == "unplaced" {
            vec![PipelineUnplaced {
                name: "SAMTOOLS_NEWSTEP".into(),
                state: PipelineStepState::Running,
            }]
        } else {
            Vec::new()
        },
    };
    let stages = [
        Stage::Done,
        Stage::Done,
        Stage::MeasuringQuality,
        Stage::Counting,
        Stage::MeasuringQuality,
        Stage::Aligning,
        if kind == "failed" {
            Stage::Failed
        } else {
            Stage::Aligning
        },
        Stage::Waiting,
    ];
    let samples = FIBROBLASTS
        .iter()
        .zip(stages)
        .map(|(name, stage)| PipelineSampleProgress {
            name: (*name).into(),
            stage,
            retrying: false,
            paired: true,
            reads: (stage == Stage::Done).then_some(31_200_000),
            percent_aligned: (stage == Stage::Done).then_some(91.4),
            reused_steps: 0,
            message: None,
            atac: None,
        })
        .collect();
    let done = PipelineStepState::Done;
    let state = PipelineRunState {
        stage: match kind {
            "stopped" => PipelineStage::Stopped,
            "failed" => PipelineStage::Failed,
            _ => PipelineStage::Running,
        },
        terminal: Some("made-up-pipeline".into()),
        terminal_running: running,
        started_at: Some(1),
        elapsed_seconds: 72 * 60,
        estimated_remaining_seconds: running.then_some(100 * 60),
        completed_samples: 2,
        samples,
        study: [
            PipelineStudyStep::AddingUpCounts,
            PipelineStudyStep::ComparingSamples,
            PipelineStudyStep::MakingReport,
        ]
        .into_iter()
        .map(|step| PipelineStudyRow {
            step,
            state: PipelineStepState::Waiting,
        })
        .collect(),
        setup: vec![
            PipelineSetupLine {
                step: PipelineSetupStep::InstallingNextflow,
                state: done,
                bytes: None,
                total_bytes: None,
            },
            PipelineSetupLine {
                step: PipelineSetupStep::PreparingReference,
                state: done,
                bytes: None,
                total_bytes: None,
            },
        ],
        failures: if kind == "failed" {
            vec![PipelineFailure {
                kind: PipelineFailureKind::Memory,
                sample: Some("tgfb_3".into()),
                step: Some("STAR_ALIGN".into()),
                tool: Some("STAR".into()),
                message: "STAR ran out of memory aligning tgfb_3.".into(),
                advice: String::new(),
                actions: Vec::new(),
                step_log: None,
                file: None,
                reason: None,
                image: None,
            }]
        } else {
            Vec::new()
        },
        can_continue: !running,
        reused_steps: if kind == "continued" { 78 } else { 0 },
        // `nomap`: the same page without its map, for what the map costs.
        map: (kind != "nomap").then_some(map),
        ..Default::default()
    };
    guide.state = None;
    guide.way = Some(crate::quick::guided::reads::pipeline::Way::Pipeline);
    guide.pipeline.state = Some(state);
    guide.pipeline.continued = kind == "continued";
    (quick, guide)
}
