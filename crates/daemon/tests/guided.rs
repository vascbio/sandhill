//! A guided bulk RNA-seq analysis against a real R kernel: the folder made
//! beside the count table and trusted alone, the quality checks, changed
//! genes with PubOmixR's volcano plot, pathways with PubOmixR
//! (over-representation with clusterProfiler on GO biological process, and
//! GSEA with fgsea on a GMT file from outside the folder) and the report,
//! rendered when Quarto can. Nothing needs internet. Each part skips (and
//! says so) without IRkernel or the R packages it needs.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sandhill_daemon::{Daemon, StateDir};
use sandhill_proto::client::Client;
use sandhill_proto::{
    Call, GeneIds, GuidedAnalysis, GuidedCheck, GuidedKind, GuidedLeftOut, GuidedOutcome,
    GuidedReportWritten, GuidedStatus, GuidedStepId, QuickComparison, QuickCutoffs, QuickDeBatch,
    QuickDeContrast, QuickDeDesign, QuickDeMethod, QuickDeOutput, QuickDeSettings,
    QuickEnrichChoices, QuickEnrichMethod, QuickEnrichSettings, QuickFactor, QuickGeneSets,
    QuickPlot, QuickRequest, QuickResult, QuickSettings, QuickTableKind, QuickValues, SessionInfo,
    TrustedFolder,
};
use serde_json::Value;
use tokio::net::UnixListener;
use tokio::process::Command;

async fn start(state: &Path) -> (Arc<Daemon>, PathBuf) {
    let daemon = Daemon::open(StateDir::new(state)).await.unwrap();
    let socket = state.join("test.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    tokio::spawn({
        let daemon = daemon.clone();
        async move {
            let _ = daemon.serve(listener).await;
        }
    });
    (daemon, socket)
}

fn rscript() -> PathBuf {
    std::env::var_os("SANDHILL_TEST_RSCRIPT").map_or_else(
        || {
            if Path::new("/opt/homebrew/bin/Rscript").is_file() {
                PathBuf::from("/opt/homebrew/bin/Rscript")
            } else {
                PathBuf::from("Rscript")
            }
        },
        PathBuf::from,
    )
}

/// The packages of `wanted` that R lacks; `None` when Rscript can't run.
async fn missing(r: &Path, wanted: &[&str]) -> Option<Vec<String>> {
    let names: Vec<String> = wanted.iter().map(|p| format!("'{p}'")).collect();
    let script = format!(
        "cat(Filter(function(p) !requireNamespace(p, quietly = TRUE), c({})), sep = '\\n')",
        names.join(", ")
    );
    let output = Command::new(r).args(["-e", &script]).output().await.ok()?;
    if !output.status.success() {
        return None;
    }
    Some(
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect(),
    )
}

/// 12345 as "12,345", as the methods write counts.
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Six samples of 1,580 genes: 40 type I interferon genes 8 times higher
/// and 40 DNA replication genes 8 times lower in trt_1 and trt_2; trt_3 is
/// made like a control; ctrl_3 has a fifth of the reads. Real human
/// Ensembl IDs when org.Hs.eg.db is there, made-up ones otherwise; with
/// it, `sets.gmt` has three gene sets of symbols: the higher genes, the
/// lower ones and 40 unchanged ones.
const FIXTURE: &str = r#"
set.seed(1)
if (requireNamespace("org.Hs.eg.db", quietly = TRUE)) {
  db <- org.Hs.eg.db::org.Hs.eg.db
  go <- function(term) unique(stats::na.omit(suppressMessages(
    AnnotationDbi::select(db, keys = term, keytype = "GOALL", columns = "ENSEMBL"))$ENSEMBL))
  up <- utils::head(sort(go("GO:0060337")), 40L)
  down <- utils::head(sort(setdiff(go("GO:0006260"), up)), 40L)
  others <- sample(setdiff(sort(AnnotationDbi::keys(db, "ENSEMBL")), c(up, down)), 1500L)
} else {
  ids <- sprintf("ENSG%011d", seq_len(1580L))
  up <- ids[1:40]
  down <- ids[41:80]
  others <- ids[-(1:80)]
}
genes <- c(up, down, others)
base <- round(exp(stats::runif(length(genes), log(200), log(5000))))
samples <- c("ctrl_1", "ctrl_2", "ctrl_3", "trt_1", "trt_2", "trt_3")
treated <- c(FALSE, FALSE, FALSE, TRUE, TRUE, FALSE)
depth <- c(1, 1.1, 0.2, 0.95, 1.05, 1)
counts <- sapply(seq_along(samples), function(j) {
  mu <- base * depth[j]
  if (treated[j]) mu <- mu * ifelse(genes %in% up, 8, ifelse(genes %in% down, 1 / 8, 1))
  stats::rpois(length(genes), mu)
})
colnames(counts) <- samples
utils::write.csv(data.frame(gene = genes, counts, check.names = FALSE), "counts.csv", row.names = FALSE)
utils::write.csv(data.frame(sample = samples, group = rep(c("control", "treated"), each = 3L)),
                 "samples.csv", row.names = FALSE)
if (requireNamespace("org.Hs.eg.db", quietly = TRUE)) {
  symbols <- function(ids) unique(stats::na.omit(unname(suppressMessages(
    AnnotationDbi::mapIds(db, ids, "SYMBOL", "ENSEMBL")))))
  writeLines(c(paste(c("Interferon signalling (test)", "TEST:1", symbols(up)), collapse = "\t"),
               paste(c("DNA replication (test)", "TEST:2", symbols(down)), collapse = "\t"),
               paste(c("Unchanged genes (test)", "TEST:3", utils::head(symbols(others), 40L)), collapse = "\t")),
             "sets.gmt")
}
"#;

/// Quarto where the daemon looks first, when it answers.
async fn quarto_found() -> bool {
    let mut candidates: Vec<PathBuf> = std::env::var_os("QUARTO_PATH")
        .map(PathBuf::from)
        .into_iter()
        .collect();
    candidates.extend(
        [
            "quarto",
            "/opt/homebrew/bin/quarto",
            "/usr/local/bin/quarto",
            "/opt/quarto/bin/quarto",
            "/Applications/quarto/bin/quarto",
        ]
        .map(PathBuf::from),
    );
    for quarto in candidates {
        if Command::new(&quarto)
            .arg("--version")
            .output()
            .await
            .is_ok_and(|out| out.status.success())
        {
            return true;
        }
    }
    false
}

#[tokio::test]
async fn a_guided_analysis_checks_quality_finds_pathways_and_writes_its_report() {
    if sandhill_daemon::kernel::find_kernelspec("ir", None)
        .await
        .is_err()
    {
        eprintln!("skipping the guided analysis: Jupyter kernel \"ir\" is not installed");
        return;
    }
    let r = rscript();
    let Some(base) = missing(&r, &["jsonlite"]).await else {
        eprintln!("skipping the guided analysis: Rscript was not found");
        return;
    };
    if !base.is_empty() {
        eprintln!("skipping the guided analysis: R lacks {}", base.join(", "));
        return;
    }
    let lacks = |packages: &[&str]| {
        let r = r.clone();
        let packages: Vec<String> = packages.iter().map(|p| p.to_string()).collect();
        async move {
            let wanted: Vec<&str> = packages.iter().map(String::as_str).collect();
            missing(&r, &wanted).await.unwrap_or(packages.clone())
        }
    };
    let plot_packages = lacks(&["ggplot2", "ggrepel", "pheatmap", "ggsci", "PubOmixR"]).await;
    let de_packages = lacks(&["DESeq2"]).await;
    let pathway_packages = lacks(&[
        "PubOmixR",
        "clusterProfiler",
        "org.Hs.eg.db",
        "tibble",
        "patchwork",
        "fgsea",
        "ggridges",
    ])
    .await;
    let render_packages = lacks(&["knitr", "rmarkdown"]).await;
    let plots = plot_packages.is_empty();
    if !plots {
        eprintln!("skipping the figures: R lacks {}", plot_packages.join(", "));
    }

    let dir = common::tempdir().unwrap();
    let state = dir.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    let downloads = dir.path().join("Downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let fixture = dir.path().join("fixture.R");
    std::fs::write(&fixture, FIXTURE).unwrap();
    let made = Command::new(&r)
        .arg(&fixture)
        .current_dir(&downloads)
        .status()
        .await
        .unwrap();
    assert!(made.success(), "the fixture script failed");
    let (_daemon, socket) = start(&state).await;
    let client = Client::connect_unix(&socket).await.unwrap();

    // Made beside the count table, with copies of the inputs, and trusted
    // alone.
    let folder: String = client
        .call(Call::GuidedCreate {
            kind: GuidedKind::BulkRnaseq,
            parent: downloads.to_string_lossy().into_owned(),
            name: "Treated vs control".into(),
            counts: downloads.join("counts.csv").to_string_lossy().into_owned(),
            sheet: Some(downloads.join("samples.csv").to_string_lossy().into_owned()),
        })
        .await
        .unwrap();
    let canonical = |p: &Path| std::fs::canonicalize(p).unwrap();
    assert_eq!(
        Path::new(&folder),
        canonical(&downloads.join("Treated vs control"))
    );
    let project = Path::new(&folder);
    assert!(project.join("data/counts.csv").is_file());
    assert!(project.join("data/samples.csv").is_file());
    assert!(project.join("results").is_dir());
    let trusted: Vec<TrustedFolder> = client.call(Call::ListTrustedFolders).await.unwrap();
    assert!(
        trusted
            .iter()
            .any(|t| canonical(Path::new(&t.path)) == project)
    );
    assert!(
        !trusted
            .iter()
            .any(|t| canonical(Path::new(&t.path)) == canonical(&downloads))
    );
    let taken = client
        .call::<String>(Call::GuidedCreate {
            kind: GuidedKind::BulkRnaseq,
            parent: downloads.to_string_lossy().into_owned(),
            name: "Treated vs control".into(),
            counts: downloads.join("counts.csv").to_string_lossy().into_owned(),
            sheet: None,
        })
        .await
        .unwrap_err();
    assert!(format!("{taken:#}").contains("already there"), "{taken:#}");
    let mut analysis: GuidedAnalysis = client
        .call(Call::GuidedRead {
            project: folder.clone(),
        })
        .await
        .unwrap();
    assert_eq!(analysis.inputs.len(), 2);
    assert!(
        analysis
            .steps
            .iter()
            .all(|step| step.status == GuidedStatus::NotRun)
    );

    let session: SessionInfo = client
        .call(Call::StartSession {
            kernel: "ir".into(),
            cwd: Some(folder.clone()),
            project: Some(folder.clone()),
        })
        .await
        .unwrap();
    let run = |request: QuickRequest| {
        client.call::<QuickResult>(Call::QuickRun {
            session: session.id.clone(),
            project: folder.clone(),
            request,
        })
    };
    let step = |id: GuidedStepId| {
        GuidedKind::BulkRnaseq
            .steps()
            .iter()
            .position(|s| *s == id)
            .unwrap()
    };

    // Your samples.
    let load_counts = QuickRequest::Load {
        file: "data/counts.csv".into(),
        sheet: None,
        name: "counts".into(),
    };
    let loaded = run(load_counts.clone()).await.unwrap();
    assert_eq!(
        loaded.table.unwrap().recognition.kind,
        QuickTableKind::Counts
    );
    let samples: Vec<String> = ["ctrl_1", "ctrl_2", "ctrl_3", "trt_1", "trt_2", "trt_3"]
        .map(String::from)
        .to_vec();
    let groups: Vec<(String, String)> = samples
        .iter()
        .map(|s| {
            let group = if s.starts_with("ctrl") {
                "control"
            } else {
                "treated"
            };
            (s.clone(), group.to_string())
        })
        .collect();
    let samples_step = &mut analysis.steps[step(GuidedStepId::Samples)];
    samples_step.status = GuidedStatus::Done;
    samples_step.requests = vec![load_counts];
    samples_step.sentence = Some("6 samples: 3 control and 3 treated.".into());

    // Quality check: a small library and a sample like the other group,
    // and nothing written or recorded.
    let settings = QuickSettings {
        samples: samples.clone(),
        values: Some(QuickValues::Counts),
        groups: groups.clone(),
        group_levels: vec!["control".into(), "treated".into()],
        group_name: Some("group".into()),
        ..QuickSettings::default()
    };
    let mut quality_requests = Vec::new();
    if plots {
        for plot in [
            QuickPlot::LibrarySizes,
            QuickPlot::Pca,
            QuickPlot::Correlation,
        ] {
            let request = QuickRequest::Plot {
                plot,
                table: "counts".into(),
                settings: Box::new(settings.clone()),
                output: None,
            };
            run(request.clone()).await.unwrap();
            quality_requests.push(request);
        }
    }
    let quality = QuickRequest::Quality {
        table: "counts".into(),
        settings: Box::new(settings.clone()),
    };
    let checked = run(quality.clone()).await.unwrap();
    quality_requests.push(quality);
    let checks: Vec<GuidedCheck> = serde_json::from_value(checked.facts["checks"].clone()).unwrap();
    let warnings: Vec<&str> = checks
        .iter()
        .filter(|c| c.outcome == GuidedOutcome::Warning)
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!(warnings.len(), 2, "{checks:?}");
    assert!(
        warnings[0]
            .starts_with("ctrl_3's library is small: 0.5 million reads, against a median of 2."),
        "{warnings:?}"
    );
    assert_eq!(
        warnings[1],
        "trt_3 is more like the control samples than the other treated samples."
    );
    let sentence = checked.sentence.unwrap();
    assert!(
        sentence.starts_with("2 warnings: ctrl_3's library"),
        "{sentence}"
    );
    assert_eq!(checked.facts["libraries"].as_array().unwrap().len(), 6);
    let steps_r = std::fs::read_to_string(project.join("steps.R")).unwrap();
    assert!(!steps_r.contains(r#""action":"quality""#), "{steps_r}");
    let quality_step = &mut analysis.steps[step(GuidedStepId::Quality)];
    quality_step.status = GuidedStatus::Warning;
    quality_step.requests = quality_requests;
    quality_step.checks = checks;
    quality_step.sentence = Some(sentence);
    quality_step.methods = checked.facts["methods"].as_str().map(str::to_string);
    quality_step.left_out = vec![GuidedLeftOut {
        sample: "trt_3".into(),
        reason: "It looks like a control sample.".into(),
    }];

    // Find changed genes without trt_3, then Gene Ontology pathways.
    let mut changed = false;
    let mut pathways = false;
    if !de_packages.is_empty() {
        eprintln!(
            "skipping changed genes and pathways: R lacks {}",
            de_packages.join(", ")
        );
    } else {
        let kept: Vec<String> = samples.iter().filter(|s| *s != "trt_3").cloned().collect();
        let factor = QuickFactor::from_pairs(
            "group".into(),
            groups
                .iter()
                .filter(|(s, _)| s != "trt_3")
                .cloned()
                .collect(),
        );
        let differential = QuickRequest::Differential {
            table: "counts".into(),
            settings: Box::new(QuickDeSettings {
                method: QuickDeMethod::Deseq2,
                design: QuickDeDesign {
                    formula: "~ group".into(),
                    factors: vec![factor],
                    numeric: None,
                    combined: None,
                },
                reduced: None,
                batch: QuickDeBatch::None,
                shrink: false,
                quality_weights: false,
                gene: "gene".into(),
                label: None,
                samples: kept,
                cutoffs: QuickCutoffs::default(),
                outputs: vec![QuickDeOutput {
                    name: "treated_vs_control".into(),
                    comparison: QuickComparison {
                        higher: "treated".into(),
                        lower: "control".into(),
                    },
                    contrast: QuickDeContrast::Levels {
                        factor: "group".into(),
                        higher: "treated".into(),
                        lower: "control".into(),
                        at: vec![],
                    },
                }],
                normalized: "normalized".into(),
                directory: "results".into(),
            }),
        };
        let found = run(differential.clone()).await.unwrap();
        let methods = found.differential[0].info.methods.clone();
        let mut changed_requests = vec![differential];
        if plots {
            let volcano = QuickRequest::Plot {
                plot: QuickPlot::Volcano,
                table: "treated_vs_control".into(),
                settings: Box::new(QuickSettings {
                    gene: Some("gene".into()),
                    fc: Some("log2FoldChange".into()),
                    padj: Some("padj".into()),
                    mean: Some("baseMean".into()),
                    comparison: Some(QuickComparison {
                        higher: "treated".into(),
                        lower: "control".into(),
                    }),
                    ..QuickSettings::default()
                }),
                output: None,
            };
            run(volcano.clone()).await.unwrap();
            changed_requests.push(volcano);
        }
        let changed_step = &mut analysis.steps[step(GuidedStepId::Changed)];
        changed_step.status = GuidedStatus::Done;
        changed_step.requests = changed_requests;
        changed_step.sentence = found.sentence;
        changed_step.methods = methods;
        changed_step.outputs = vec![
            "results/treated_vs_control.csv".into(),
            "results/normalized.csv".into(),
        ];
        changed = true;

        if !pathway_packages.is_empty() {
            eprintln!("skipping pathways: R lacks {}", pathway_packages.join(", "));
        } else {
            let load_results = QuickRequest::Load {
                file: "results/treated_vs_control.csv".into(),
                sheet: None,
                name: "de".into(),
            };
            let results = run(load_results.clone()).await.unwrap().table.unwrap();
            assert_eq!(results.recognition.kind, QuickTableKind::Results);
            let comparison = QuickComparison {
                higher: "treated".into(),
                lower: "control".into(),
            };
            let enrich =
                |choices: QuickEnrichChoices, object: &str, tables: &[&str]| QuickRequest::Enrich {
                    table: "de".into(),
                    settings: Box::new(QuickEnrichSettings {
                        gene: "gene".into(),
                        ids: GeneIds::Ensembl,
                        organism: "human".into(),
                        fc: "log2FoldChange".into(),
                        padj: "padj".into(),
                        pvalue: Some("pvalue".into()),
                        cutoffs: QuickCutoffs::default(),
                        choices,
                        comparison: Some(comparison.clone()),
                        object: object.into(),
                        tables: tables.iter().map(|t| t.to_string()).collect(),
                        directory: "results".into(),
                    }),
                };
            let plot_of = |plot: QuickPlot, table: &str| QuickRequest::Plot {
                plot,
                table: table.into(),
                settings: Box::new(QuickSettings {
                    comparison: Some(comparison.clone()),
                    ..QuickSettings::default()
                }),
                output: None,
            };

            // Over-representation with clusterProfiler on GO biological
            // process (PubOmixR's default), offline.
            let ora = enrich(QuickEnrichChoices::default(), "go", &["go_up", "go_down"]);
            let enriched = run(ora.clone()).await.unwrap();
            for file in ["results/go_up.csv", "results/go_down.csv", "results/go.rds"] {
                assert!(project.join(file).is_file(), "{file}");
            }
            let [up, down] = enriched.tables.as_slice() else {
                panic!("two pathway tables: {:?}", enriched.tables);
            };
            assert_eq!((up.name.as_str(), down.name.as_str()), ("go_up", "go_down"));
            assert_eq!(up.file, "results/go_up.csv");
            for table in [up, down] {
                let found = &table.recognition;
                assert_eq!(found.kind, QuickTableKind::Enrichment, "{}", table.name);
                assert_eq!(found.tool.as_deref(), Some("clusterProfiler"));
                assert_eq!(found.term.as_deref(), Some("term_name"));
                assert_eq!(found.padj.as_deref(), Some("p.adjust"));
                assert_eq!(found.ratio.as_deref(), Some("GeneRatio"));
            }
            let facts = &enriched.facts;
            assert!(facts["up"].as_u64().unwrap() > 0, "{facts}");
            assert!(facts["down"].as_u64().unwrap() > 0, "{facts}");
            assert_eq!(facts["up_genes"], Value::from(40), "{facts}");
            assert_eq!(facts["down_genes"], Value::from(40), "{facts}");
            assert_eq!(up.rows, facts["up"].as_u64().unwrap());
            let tested = facts["tested"].as_u64().unwrap();
            assert!((1000..=1580).contains(&tested), "{facts}");
            // The background is the genes tested: no term counts more
            // genes behind it than were tested (GO knows some 18,000).
            let denominators = Command::new(&r)
                .args([
                    "-e",
                    "x <- rbind(read.csv('results/go_up.csv'), read.csv('results/go_down.csv')); cat(range(as.integer(sub('.*/', '', x$BgRatio))))",
                ])
                .current_dir(project)
                .output()
                .await
                .unwrap();
            let denominators: Vec<u64> = String::from_utf8_lossy(&denominators.stdout)
                .split_whitespace()
                .map(|n| n.parse().unwrap())
                .collect();
            assert!(
                denominators.len() == 2 && denominators[0] > 0 && denominators[1] <= tested,
                "{denominators:?} against {tested} tested"
            );
            let methods = facts["methods"].as_str().unwrap().to_string();
            for said in [
                "Over-representation analysis with clusterProfiler",
                "PubOmixR's runEnrichment",
                "|log2 fold change| above 1",
                &format!("against the {} genes tested", thousands(tested)),
                "Gene Ontology biological process terms from org.Hs.eg.db",
                "PubOmixR 0.1.0",
            ] {
                assert!(methods.contains(said), "{said}: {methods}");
            }
            let sentence = enriched.sentence.unwrap();
            assert!(sentence.contains("for the genes higher and "), "{sentence}");
            assert!(sentence.ends_with(" genes tested."), "{sentence}");
            let steps_r = std::fs::read_to_string(project.join("steps.R")).unwrap();
            assert!(steps_r.contains(r#""action":"enrich""#), "{steps_r}");

            let mut pathway_requests = vec![load_results, ora];
            if plots {
                let found = &up.recognition;
                let dot = QuickRequest::Plot {
                    plot: QuickPlot::EnrichDot,
                    table: "go_up".into(),
                    settings: Box::new(QuickSettings {
                        term: found.term.clone(),
                        padj: found.padj.clone(),
                        count: found.count.clone(),
                        ratio: found.ratio.clone(),
                        ..QuickSettings::default()
                    }),
                    output: None,
                };
                run(dot.clone()).await.unwrap();
                pathway_requests.push(dot);
                for plot in [QuickPlot::EnrichmentDot, QuickPlot::EnrichmentBar] {
                    let drawn = plot_of(plot, "go");
                    let result = run(drawn.clone()).await.unwrap();
                    assert_eq!(result.sentence, None);
                    pathway_requests.push(drawn);
                }
            }

            // GSEA with fgsea on a GMT file from outside the folder: copied
            // into data/ and recorded there; seeded, so a second run gives
            // the same table.
            let gmt = downloads.join("sets.gmt");
            let gsea = enrich(
                QuickEnrichChoices {
                    method: QuickEnrichMethod::Fgsea,
                    sets: QuickGeneSets::Gmt,
                    gmt: Some(gmt.to_string_lossy().into_owned()),
                    ..QuickEnrichChoices::default()
                },
                "gsea",
                &["gsea_sets"],
            );
            let ranked = run(gsea.clone()).await.unwrap();
            assert_eq!(
                std::fs::read(project.join("data/sets.gmt")).unwrap(),
                std::fs::read(&gmt).unwrap()
            );
            assert_eq!(ranked.facts["gmt"], "data/sets.gmt", "{}", ranked.facts);
            assert!(project.join("results/gsea.rds").is_file());
            let [sets] = ranked.tables.as_slice() else {
                panic!("one GSEA table: {:?}", ranked.tables);
            };
            assert_eq!(sets.file, "results/gsea_sets.csv");
            let found = &sets.recognition;
            assert_eq!(found.kind, QuickTableKind::Enrichment);
            assert_eq!(found.tool.as_deref(), Some("fgsea"));
            assert_eq!(found.term.as_deref(), Some("term_name"));
            assert_eq!(found.count.as_deref(), Some("size"));
            let facts = &ranked.facts;
            assert_eq!(facts["up"], Value::from(1), "{facts}");
            assert_eq!(facts["down"], Value::from(1), "{facts}");
            let gsea_sentence = ranked.sentence.unwrap();
            assert!(
                gsea_sentence
                    .starts_with("1 gene set higher in treated and 1 higher in control, from "),
                "{gsea_sentence}"
            );
            assert!(gsea_sentence.ends_with(" genes ranked."), "{gsea_sentence}");
            let gsea_methods = facts["methods"].as_str().unwrap().to_string();
            for said in [
                "Gene set enrichment analysis with fgsea",
                "the gene sets of the GMT file sets.gmt",
                "set.seed(1)",
            ] {
                assert!(gsea_methods.contains(said), "{said}: {gsea_methods}");
            }
            let first = std::fs::read(project.join("results/gsea_sets.csv")).unwrap();
            run(gsea.clone()).await.unwrap();
            assert_eq!(
                std::fs::read(project.join("results/gsea_sets.csv")).unwrap(),
                first,
                "the same data give the same GSEA table"
            );
            let steps_r = std::fs::read_to_string(project.join("steps.R")).unwrap();
            assert!(steps_r.contains(r#""gmt":"data/sets.gmt""#), "{steps_r}");
            assert!(
                !steps_r.contains(&*downloads.to_string_lossy()),
                "{steps_r}"
            );
            pathway_requests.push(gsea);
            if plots {
                for plot in [
                    QuickPlot::GseaVolcano,
                    QuickPlot::GseaRidge,
                    QuickPlot::GseaBar,
                ] {
                    let drawn = plot_of(plot, "gsea");
                    run(drawn.clone()).await.unwrap();
                    pathway_requests.push(drawn);
                }
                let wrong = run(plot_of(QuickPlot::EnrichmentDot, "gsea"))
                    .await
                    .unwrap_err();
                assert!(
                    format!("{wrong:#}").contains("This is a GSEA result; use the GSEA plots."),
                    "{wrong:#}"
                );
            }

            let pathways_step = &mut analysis.steps[step(GuidedStepId::Pathways)];
            pathways_step.status = GuidedStatus::Done;
            pathways_step.requests = pathway_requests;
            pathways_step.sentence = Some(format!("{sentence} {gsea_sentence}"));
            pathways_step.methods = Some(format!("{methods}\n\n{gsea_methods}"));
            pathways_step.outputs = vec![
                "results/go_up.csv".into(),
                "results/go_down.csv".into(),
                "results/go.rds".into(),
                "results/gsea_sets.csv".into(),
                "results/gsea.rds".into(),
            ];
            pathways = true;
        }
    }

    client
        .call::<Value>(Call::GuidedSave {
            project: folder.clone(),
            analysis: analysis.clone(),
        })
        .await
        .unwrap();
    let written: GuidedReportWritten = client
        .call(Call::GuidedReport {
            project: folder.clone(),
            render: false,
        })
        .await
        .unwrap();
    assert_eq!(written.file, "report.qmd");
    assert_eq!(written.rendered, None);
    let report = std::fs::read_to_string(project.join("report.qmd")).unwrap();
    assert!(report.contains("code-fold: true"), "{report}");
    assert!(report.contains("## Quality check"));
    assert!(report.contains("- **Warning:** trt_3 is more like the control samples"));
    assert!(report.contains("- trt_3: It looks like a control sample."));
    assert_eq!(report.contains("## Find changed genes"), changed);
    assert_eq!(report.contains("Genome Biology"), changed);
    assert_eq!(report.contains("## Pathways"), pathways);
    assert_eq!(report.contains("clusterProfiler 4.0"), pathways);
    if pathways {
        for cited in [
            "Fast gene set enrichment analysis",
            "https://github.com/vascbio/PubOmixR",
            "Gene ontology: tool for the unification of biology",
            "set.seed(1)",
            // Recorded by its copy in the folder, so the report runs
            // anywhere.
            r#""gmt":"data/sets.gmt""#,
        ] {
            assert!(report.contains(cited), "{cited}:\n{report}");
        }
        assert!(!report.contains(&*downloads.to_string_lossy()), "{report}");
        assert!(!report.contains("g:Profiler: interoperable"));
    }
    assert!(!report.contains('\u{2013}') && !report.contains('\u{2014}'));
    let saved: GuidedAnalysis = client
        .call(Call::GuidedRead {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let report_step = &saved.steps[step(GuidedStepId::Report)];
    assert_eq!(report_step.status, GuidedStatus::Done);
    assert_eq!(report_step.outputs, ["report.qmd"]);
    assert_eq!(saved.report_file.as_deref(), Some("report.qmd"));

    if !render_packages.is_empty() || !plots || !quarto_found().await {
        eprintln!(
            "skipping the rendered report: it needs Quarto, knitr, rmarkdown, ggplot2, ggrepel and pheatmap"
        );
        return;
    }
    let rendered: GuidedReportWritten = client
        .call(Call::GuidedReport {
            project: folder.clone(),
            render: true,
        })
        .await
        .unwrap();
    assert_eq!(rendered.file, "report.qmd");
    assert_eq!(rendered.rendered.as_deref(), Some("report.html"));
    let html = std::fs::read_to_string(project.join("report.html")).unwrap();
    assert!(html.contains("Quality check"));
    assert!(
        html.contains("data:image/png;base64"),
        "figures are embedded"
    );
    let saved: GuidedAnalysis = client
        .call(Call::GuidedRead {
            project: folder.clone(),
        })
        .await
        .unwrap();
    assert_eq!(
        saved.steps[step(GuidedStepId::Report)].outputs,
        ["report.qmd", "report.html"]
    );
}
