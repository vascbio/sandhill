//! The Report step's Methods are the report's own, every paragraph in its
//! order, word for word, with what an AI did in them and nothing about one
//! when none took part (Juanjose, 2026-12-23). A test for each Guide whose
//! Report step has them, on nsh's headless driver with the Codex stand-in,
//! after an AI's step and with its notebook's figure; ATAC-seq's has the
//! three states before and after that as well.
//! RT-qPCR's and Western blot's Report step keeps them in the record, where
//! an agent reads them, and shows no card.
//!
//! No step runs: the record says they ran. Needs what `guide_ai_atac.rs`
//! and `guide_ai_images.rs` need, Python's single-cell Guide the local copy
//! of PBMC3k too, and skips with a message as they do.

use std::path::Path;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{
    ChipChoice, ChipMethod, ChipSpikeIn, ChipTarget, GUIDED_RECORD, GuidedLanguage, GuidedStatus,
    GuidedStepId, PIPELINE_COUNTS, READS_COUNTS,
};
use serde_json::{Value, json};

use crate::support;

use support::bench_errors::{close, open, open_with, press_once_on};
use support::guide_bench::{areas_world, blots_world, qpcr_world};
use support::guide_peaks::{open_step, report, step, texts, wait_for, wait_record};
use support::guide_world::{World, atac_world, cells_world, chip_world, record, world};

const REPORT: GuidedStepId = GuidedStepId::Report;
const HEADING: &str = "Methods, as the report writes them";
const IMAGES_CARD: &str = "id:report-methods";
/// What Immunofluorescence's page says beside Open the Methods.
const IN_FILE: &str = "How the pictures for the paper were made, with each channel’s brightness limits, is in the Methods file, not in the report.";
/// Where the daemon keeps the figures chosen for the report.
const FIGURES: &str = ".sandhill/further-analysis.json";
const ASSISTED: &str = "AI assistance contributed to the choices or run requests for";
const BY_CLAUDE: &str = "AI assistance contributed to the choices or run requests for Quality check by Claude Code, with the analyst’s approval";
const NOTEBOOKS: &str =
    "Further analyses are in notebooks/ and were prepared with an AI assistant.";

/// `step` ran as the record says, for `agent` when one is named.
fn ran(w: &World, id: &str, agent: Option<&str>) {
    edit(w, |record| {
        let steps = record["steps"].as_array_mut().unwrap();
        let step = steps.iter_mut().find(|step| step["id"] == id).unwrap();
        step["status"] = json!("done");
        if step["methods"].is_null() {
            step["methods"] = json!("Everything measured in this step was compared.");
        }
        let author = agent.map(|agent| json!({"agent": agent, "conversation": "one"}));
        step["history"] = json!([{"at_ms": 1, "elapsed_ms": 2, "author": author}]);
    });
}

fn edit(w: &World, change: impl FnOnce(&mut Value)) {
    let file = Path::new(&w.project).join(GUIDED_RECORD);
    let mut record: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    change(&mut record);
    std::fs::write(&file, serde_json::to_vec(&record).unwrap()).unwrap();
}

/// The Methods of `report.qmd`: its paragraphs up to the next heading.
fn methods_of(report: &str) -> Vec<String> {
    let (_, rest) = report.split_once("\n## Methods\n\n").unwrap();
    let end = rest.find("\n## ").unwrap_or(rest.len());
    let paragraphs = rest[..end].split("\n\n").map(str::trim);
    paragraphs
        .filter(|p| !p.is_empty())
        .map(Into::into)
        .collect()
}

/// What the Report step's page says under its heading, in the card `card`.
fn shown(app: &mut Headless, w: &World, card: &str) -> String {
    open_step(
        app,
        &w.project,
        REPORT,
        &format!("{card} >> text:{HEADING}"),
    );
    let screen = app.screen();
    let within = screen.count(&format!("{card} >> text:/./")).unwrap();
    let texts = screen.texts();
    let at = texts.iter().position(|text| *text == HEADING).unwrap();
    let said = texts[at + 1..at + within].iter();
    let said = said.filter(|text| !text.starts_with("With the citations "));
    said.copied().collect::<Vec<_>>().join("\n\n")
}

/// Every step before the report ran but those skipped, each with a paragraph
/// of its own.
fn every_step_ran(w: &World, skipped: &[&str]) {
    edit(w, |record| {
        for step in record["steps"].as_array_mut().unwrap() {
            let id = step["id"].as_str().unwrap().to_owned();
            if id == "report" || skipped.contains(&id.as_str()) {
                continue;
            }
            step["status"] = json!("done");
            if step["methods"].is_null() {
                step["methods"] = json!(format!("What the step “{id}” did."));
            }
        }
    });
}

/// The sentences about an AI that `text` has.
fn about_ai(text: &str) -> Vec<bool> {
    let all = [ASSISTED, NOTEBOOKS];
    for sentence in all {
        assert!(text.matches(sentence).count() < 2, "{text}");
    }
    all.map(|sentence| text.contains(sentence)).into()
}

/// A figure from a notebook made with the AI, added to the report: as
/// `guide_report.rs` checks it is kept.
fn add_figure(w: &World) {
    let file = "results/figures/extra-more-1.png";
    let folder = Path::new(&w.project);
    std::fs::create_dir_all(folder.join("results/figures")).unwrap();
    std::fs::write(folder.join(file), "").unwrap();
    std::fs::create_dir_all(folder.join("notebooks")).unwrap();
    std::fs::write(folder.join("notebooks/more.qmd"), "# More\n").unwrap();
    let figures = json!([{
        "file": file, "caption": "Every sample’s value", "code": "hist(1:3)",
        "notebook": {"file": "notebooks/more.qmd", "inputs": [],
                     "author": {"agent": "Codex", "conversation": "one"}},
    }]);
    std::fs::write(folder.join(FIGURES), figures.to_string()).unwrap();
}

const READS_CARD: &str = "id:reads-report-methods";

/// What the page says, which is what the report says, every paragraph of it.
fn said(w: &World, daemon: &Path, card: &str) -> String {
    let written = methods_of(&report(w));
    let mut app = open_with(w, daemon);
    let shown = shown(&mut app, w, card);
    drop(app);
    assert!(written.len() > 3, "{written:?}");
    assert_eq!(shown, written.join("\n\n"));
    shown
}

/// After an AI's step, and with its notebook's figure.
fn says_what_the_report_says(mut w: World, card: &str) -> String {
    every_step_ran(&w, &[]);
    ran(&w, "quality", Some("Claude Code"));
    add_figure(&w);
    let methods = said(&w, &w.dir.app_daemon(&w.exe).unwrap(), card);
    assert!(methods.contains(BY_CLAUDE), "{methods}");
    assert_eq!(about_ai(&methods), [true, true]);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
    methods
}

/// Without an AI, with one, with its notebook's figure too, and with that
/// step run again by hand.
#[test]
fn atac_seqs_report_step() {
    let Some(mut w) = atac_world("codex") else {
        return;
    };
    every_step_ran(&w, &[]);
    let daemon = w.dir.app_daemon(&w.exe).unwrap();
    let said = |w: &World| said(w, &daemon, READS_CARD);
    ran(&w, "quality", None);
    assert_eq!(about_ai(&said(&w)), [false, false]);
    ran(&w, "quality", Some("Claude Code"));
    let methods = said(&w);
    assert!(methods.contains(BY_CLAUDE), "{methods}");
    assert_eq!(about_ai(&methods), [true, false]);
    add_figure(&w);
    assert_eq!(about_ai(&said(&w)), [true, true]);
    // Written again after a run by hand, nothing older stays.
    ran(&w, "quality", None);
    assert_eq!(about_ai(&said(&w)), [false, true]);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

fn chip(method: ChipMethod) {
    let choice = ChipChoice {
        method,
        antibody: "H3K27ac".into(),
        target: ChipTarget::SharpMark,
        spike_in: ChipSpikeIn::None,
    };
    let Some(w) = chip_world("codex", choice) else {
        return;
    };
    says_what_the_report_says(w, READS_CARD);
}

#[test]
fn chip_seqs_report_step() {
    chip(ChipMethod::ChipSeq);
}

#[test]
fn cut_and_runs_report_step() {
    chip(ChipMethod::CutRun);
}

#[test]
fn cut_and_tags_report_step() {
    chip(ChipMethod::CutTag);
}

/// Python's single-cell Guide, whose steps up to the markers the record says
/// ran.
#[test]
fn python_single_cells_report_step() {
    let Some(w) = cells_world("codex", GuidedLanguage::Python) else {
        return;
    };
    says_what_the_report_says(w, "id:py-report-methods");
}

/// Bulk RNA-seq with its own analysis steps' paragraphs, from the count table
/// it was made with or, with `counts`, from reads counted into that table:
/// the reads steps ran, by the quick count and, for its table, by the full
/// pipeline.
fn bulk(counts: Option<&str>) -> Option<World> {
    let w = world(true)?;
    edit(&w, |record| {
        if let Some(file) = counts {
            counted(&w, record, file);
        }
        let steps = record["steps"].as_array_mut().unwrap();
        let mut say = |id: &str, words: &str| {
            let step = steps.iter_mut().find(|step| step["id"] == id).unwrap();
            step["methods"] = json!(words);
        };
        say("changed", "Changed genes were found with DESeq2 1.50.2.");
        say(
            "pathways",
            "GO terms were tested with clusterProfiler 4.18.1.",
        );
    });
    Some(w)
}

/// The record says the reads were counted into `file`.
fn counted(w: &World, record: &mut Value, file: &str) {
    let table = Path::new(&w.project).join(file);
    std::fs::create_dir_all(table.parent().unwrap()).unwrap();
    let input = record["inputs"][0].clone();
    let input = Path::new(&w.project).join(input["file"].as_str().unwrap());
    std::fs::copy(input, table).unwrap();
    record["inputs"][0] =
        json!({"role": "counts", "file": file, "sha256": "", "source": file, "bytes": 0});
    let reference = json!({"organism": "human", "release": "50", "genome": "GRCh38.p14",
                           "index": "small", "folder": "", "salmon_version": "2.12.0"});
    let pipeline = file == PIPELINE_COUNTS;
    let pipeline_record = pipeline.then(|| {
        json!({
            "name": "nf-core/rnaseq", "release": "3.28.0",
            "commit": "1c2d3e4f5a6b7c8d", "nextflow_version": "25.10.2",
            "java_version": "17.0.15",
            "container": {"kind": "docker", "version": "28.5.1", "path": "", "usable": true, "note": null},
            "reference": reference, "gencode": true, "star_index": null,
            "star_built_here": false, "counts": file, "samples": ["Vehicle_1"],
        })
    });
    record["reads"] = json!({
        "selection": {"organism": "human", "sample_sheet": null, "samples": []},
        "reference": reference,
        "tools": [{"name": "fastp", "version": "1.0.1"}, {"name": "Salmon", "version": "2.12.0"},
                  {"name": "tximport", "version": "1.38.0"}],
        "counts": file, "pipeline": pipeline_record,
    });
    let quality = sandhill_proto::ReadsQuality {
        samples: vec![sandhill_proto::ReadsQualitySample {
            sample: "Vehicle_1".into(),
            ..Default::default()
        }],
        ..serde_json::from_value(json!({
            "route": if pipeline { "pipeline" } else { "quick" },
            "summary": "", "samples": [], "median_reads": null,
            "median_percent_counted": null, "warning_count": 0, "checks": [],
            "table": "results/read_quality.csv", "figures": [], "figure_notes": [],
            "multiqc_report": null
        }))
        .unwrap()
    };
    let steps = record["steps"].as_array_mut().unwrap();
    for (at, id) in ["reads", "count-reads", "read-quality"].iter().enumerate() {
        let facts = (*id == "read-quality").then_some(&quality);
        steps.insert(at, json!({"id": id, "status": "done", "facts": facts}));
    }
}

/// `first` names what counted, then every later step's paragraph stands in
/// order; the packages they cite are `cited`, as the page lists them.
fn bulk_says(methods: &str, first: &str, cited: &[&str]) {
    let at = |words: &str| {
        let found = methods.find(words);
        found.unwrap_or_else(|| panic!("{words}: {methods}"))
    };
    assert!(at(first) <= at("Changed genes were found with DESeq2 1.50.2."));
    assert!(at("DESeq2 1.50.2") < at("clusterProfiler 4.18.1"));
    assert_eq!(sandhill_daemon::quick::guided::cited(methods), cited);
}

/// After its quick count: the counting's own paragraph, then every later
/// step's.
#[test]
fn bulk_rna_seqs_report_step_after_a_quick_count() {
    let Some(w) = bulk(Some(READS_COUNTS)) else {
        return;
    };
    let cites = [
        "fastp",
        "Salmon",
        "tximport",
        "DESeq2",
        "clusterProfiler",
        "Gene Ontology",
    ];
    bulk_says(
        &says_what_the_report_says(w, READS_CARD),
        "Salmon 2.12.0",
        &cites,
    );
}

/// From a count table, whose report has no counting (Juanjose, 2026-12-23,
/// with the full pipeline's).
#[test]
fn bulk_rna_seqs_report_step_from_a_count_table() {
    let Some(w) = bulk(None) else {
        return;
    };
    let methods = says_what_the_report_says(w, READS_CARD);
    bulk_says(
        &methods,
        "What the step “quality” did.",
        &["DESeq2", "clusterProfiler", "Gene Ontology"],
    );
    assert!(!methods.contains("Reads were"), "{methods}");
}

/// After the full pipeline: its own paragraph, with nf-core's version.
#[test]
fn bulk_rna_seqs_report_step_after_the_full_pipeline() {
    let Some(w) = bulk(Some(PIPELINE_COUNTS)) else {
        return;
    };
    let cites = [
        "Salmon",
        "tximport",
        "DESeq2",
        "clusterProfiler",
        "Gene Ontology",
    ];
    bulk_says(
        &says_what_the_report_says(w, READS_CARD),
        "Reads were processed with nf-core/rnaseq 3.28.0 (commit 1c2d3e4)",
        &cites,
    );
}

/// The record keeps them, and the page shows no card.
fn keeps_what_the_report_says(w: World) {
    let kept = |w: &World| {
        let written = methods_of(&report(w)).join("\n\n");
        let kept = step(&record(&w.project), REPORT).methods.clone().unwrap();
        assert_eq!(kept, written);
        kept
    };
    ran(&w, "compare-groups", None);
    assert_eq!(about_ai(&kept(&w)), [false, false]);
    ran(&w, "compare-groups", Some("Codex"));
    assert!(kept(&w).contains(&format!("{ASSISTED} Compare groups by Codex")));
    add_figure(&w);
    assert_eq!(about_ai(&kept(&w)), [true, true]);
    let mut app = open(&w);
    open_step(&mut app, &w.project, REPORT, "id:guide-report-figures");
    assert!(!app.screen().shows(HEADING), "{}", texts(&app));
    close(app, w);
}

#[test]
fn rt_qpcrs_report_step() {
    let Some(w) = qpcr_world("codex") else {
        return;
    };
    keeps_what_the_report_says(w);
}

#[test]
fn western_blots_report_step() {
    let Some(w) = blots_world("codex") else {
        return;
    };
    keeps_what_the_report_says(w);
}

/// Immunofluorescence writes its report in a job of its own, and puts the
/// card together from the steps. How the pictures for the paper were made is
/// in its Methods file, which the page says; and once a step has run after
/// the report, there is no card till it is written again. So its first
/// report, before any AI, has to be there too. Each names the sample that is
/// left out.
#[test]
fn immunofluorescences_report_step() {
    let Some(w) = areas_world("codex") else {
        return;
    };
    edit(&w, |record| {
        let steps = record["steps"].as_array_mut().unwrap();
        let compare = steps.iter_mut().find(|step| step["id"] == "compare-groups");
        compare.unwrap()["facts"] = json!({
            "tests": [{"label": "PSMA-positive area share", "test": "Welch's t-test",
                       "comparison": "R1881 - Vehicle", "p_value": 0.01, "p_holm": 0.01,
                       "sentence": "PSMA-positive area share: higher.", "measure": "area_fraction_1"}],
            "selected_measures": ["area_fraction_1"]
        });
        let row = &mut record["imaging"]["samples"]["rows"][2];
        assert_eq!(row["sample"], "Vehicle_3");
        row["keep"] = json!(false);
    });
    every_step_ran(&w, &["find-cells", "check-cells", "positive-cells"]);
    ran(&w, "compare-groups", None);
    let daemon = w.dir.app_daemon(&w.exe).unwrap();
    let mut app = open_with(&w, &daemon);
    let write = |app: &mut Headless| {
        open_step(app, &w.project, REPORT, "id:report-write");
        let before = record(&w.project).imaging.unwrap().revision;
        press_once_on(app, "id:report-write");
        wait_record(app, &w, "the report", |now| {
            now.imaging.as_ref().unwrap().revision > before
                && step(now, REPORT).status == GuidedStatus::Done
        });
        wait_for(app, "id:report-open");
        app.wait_until("its Methods", Duration::from_secs(60), |screen| {
            screen.enabled("id:report-write").unwrap_or(false) && screen.shows(IN_FILE)
        })
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
        let now = record(&w.project);
        let read = |file: &str| std::fs::read_to_string(Path::new(&w.project).join(file)).unwrap();
        let written = methods_of(&read(now.report_file.as_ref().unwrap()));
        assert!(written.len() > 3, "{written:?}");
        let shown = shown(app, &w, IMAGES_CARD);
        assert_eq!(shown, written.join("\n\n"));
        let left_out = "Vehicle_3 (Vehicle) was left out of the comparison.";
        let paper = "Paper panels were made from";
        assert!(!shown.contains(paper), "{shown}");
        let file = step(&now, REPORT).facts["methods_file"].as_str().unwrap();
        assert!(read(file).contains(paper));
        for said in [&shown, &read(file)] {
            assert_eq!(said.matches(left_out).count(), 1, "{said}");
        }
        shown
    };
    assert_eq!(about_ai(&write(&mut app)), [false, false]);
    drop(app);
    ran(&w, "compare-groups", Some("Claude Code"));
    edit(&w, |record| {
        let steps = record["steps"].as_array_mut().unwrap();
        let of = |id: &str| steps.iter().position(|step| step["id"] == id).unwrap();
        let (compare, report) = (of("compare-groups"), of("report"));
        steps[compare]["methods"] = json!("Compared again, with another test.");
        steps[report]["status"] = json!(GuidedStatus::OutOfDate);
    });
    add_figure(&w);
    let mut app = open_with(&w, &daemon);
    open_step(&mut app, &w.project, REPORT, "id:report-open");
    assert!(!app.screen().shows(HEADING), "{}", texts(&app));
    let said = write(&mut app);
    assert!(said.contains(&format!("{ASSISTED} Compare groups by Claude Code")));
    assert_eq!(about_ai(&said), [true, true]);
    close(app, w);
}
