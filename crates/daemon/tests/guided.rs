//! Guided bulk and single-cell RNA-seq against real R kernels, with
//! locally generated inputs, one optional read-only PBMC3k input, and
//! reports rendered when Quarto is available. Nothing needs internet.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use sandhill_proto::client::{Client, ClientError};
use sandhill_proto::{
    BLOB_KEY, Call, GeneIds, GuidedAnalysis, GuidedCheck, GuidedInputRole, GuidedKind,
    GuidedLeftOut, GuidedOutcome, GuidedReportWritten, GuidedStatus, GuidedStepId, QuickComparison,
    QuickCutoffs, QuickDeBatch, QuickDeContrast, QuickDeDesign, QuickDeMethod, QuickDeOutput,
    QuickDeSettings, QuickEnrichChoices, QuickEnrichMethod, QuickEnrichSettings, QuickFactor,
    QuickGeneSets, QuickPlot, QuickRequest, QuickResult, QuickSettings, QuickTableKind,
    QuickValues, ScClusterName, ScClusterSettings, ScCutoffs, ScSample, SessionInfo, TrustedFolder,
};
use serde_json::Value;
use tokio::process::Command;

/// All R, kernel and Quarto processes in a test share an isolated home.
/// Installed user libraries can be read without giving any of these
/// processes the real home for profiles, caches or state.
struct TestR {
    home: PathBuf,
    rscript: PathBuf,
    r: PathBuf,
    user_libs: std::ffi::OsString,
    quarto: Option<PathBuf>,
}

impl TestR {
    async fn find(root: &Path, test: &str) -> Option<Self> {
        let home = root.join("home");
        fs::create_dir(&home).unwrap();
        let rscript = rscript();
        let found = isolated_command(&rscript, &home)
            .args([
                "--vanilla",
                "-e",
                "writeLines(c(file.path(R.home('bin'), 'R'), Sys.getenv('R_LIBS_USER')))",
            ])
            .output()
            .await;
        let found = match found {
            Ok(output) if output.status.success() => output.stdout,
            Ok(output) => {
                eprintln!(
                    "skipping {test}: {} failed to start R: {}",
                    rscript.display(),
                    String::from_utf8_lossy(&output.stderr).trim()
                );
                return None;
            }
            Err(error) => {
                eprintln!("skipping {test}: cannot run {}: {error}", rscript.display());
                return None;
            }
        };
        let found = String::from_utf8(found).unwrap();
        let mut lines = found.lines();
        let r = PathBuf::from(lines.next().unwrap());
        assert!(r.is_file(), "R reported an invalid path: {}", r.display());

        // If R expanded its default library against the test home, use
        // the corresponding installed library. No test installs packages.
        let real_home = std::env::var_os("HOME").map(PathBuf::from);
        let libs = lines.next().unwrap_or("");
        let user_libs = std::env::join_paths(std::env::split_paths(libs).map(|path| {
            if let (Some(real), Ok(relative)) = (&real_home, path.strip_prefix(&home)) {
                real.join(relative)
            } else {
                path
            }
        }))
        .unwrap();
        Some(Self {
            home,
            rscript,
            r,
            user_libs,
            quarto: sandhill_daemon::preview::find_quarto(
                &sandhill_daemon::kernelspecs::Search::from_env(),
            ),
        })
    }

    fn command(&self, program: &Path) -> Command {
        let mut command = isolated_command(program, &self.home);
        command.env("R_LIBS_USER", &self.user_libs);
        if let Some(quarto) = &self.quarto {
            command.env("QUARTO_PATH", quarto);
        }
        command
    }

    fn script(&self) -> Command {
        let mut command = self.command(&self.rscript);
        command.arg("--vanilla");
        command
    }

    async fn missing(&self, packages: &[&str]) -> Vec<String> {
        let names: Vec<String> = packages.iter().map(|p| format!("'{p}'")).collect();
        let script = format!(
            "cat(Filter(function(p) !requireNamespace(p, quietly = TRUE), c({})), sep = '\\n')",
            names.join(", ")
        );
        let output = self.script().args(["-e", &script]).output().await.unwrap();
        assert!(
            output.status.success(),
            "R package probe failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect()
    }

    async fn start(&self, root: &Path) -> (tokio::process::Child, Client) {
        let jupyter = self.home.join("jupyter");
        let spec = jupyter.join("kernels/ir");
        fs::create_dir_all(&spec).unwrap();
        fs::write(
            spec.join("kernel.json"),
            serde_json::json!({
                "argv": [self.r, "--vanilla", "--slave", "-e", "IRkernel::main()",
                         "--args", "{connection_file}"],
                "display_name": "R",
                "language": "R",
            })
            .to_string(),
        )
        .unwrap();
        let state = root.join("s");
        let mut daemon = self
            .command(Path::new(env!("CARGO_BIN_EXE_sandhilld")))
            .arg("--state-dir")
            .arg(&state)
            .arg("serve")
            .env("JUPYTER_DATA_DIR", &jupyter)
            .env("JUPYTER_PATH", &jupyter)
            .env("JUPYTER_CONFIG_DIR", self.home.join("jupyter-config"))
            .env("JUPYTER_RUNTIME_DIR", self.home.join("jupyter-runtime"))
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let socket = state.join("sandhilld.sock");
        for _ in 0..100 {
            if let Ok(client) = Client::connect_unix(&socket).await {
                return (daemon, client);
            }
            assert!(daemon.try_wait().unwrap().is_none(), "sandhilld exited");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("sandhilld did not start at {}", socket.display());
    }
}

fn isolated_command(program: &Path, home: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .current_dir(home)
        .env("HOME", home)
        .env("R_USER", home)
        .env("R_PROFILE_USER", "/dev/null")
        .env("R_ENVIRON_USER", "/dev/null")
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_STATE_HOME", home.join("state"));
    command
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

async fn can_render(r: &TestR, test: &str) -> bool {
    let missing = r.missing(&["knitr", "rmarkdown"]).await;
    if !missing.is_empty() {
        eprintln!("skipping {test} rendering: R lacks {}", missing.join(", "));
        return false;
    }
    let found = quarto_found(r).await;
    if !found {
        eprintln!("skipping {test} rendering: Quarto is not available");
    }
    found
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
async fn quarto_found(r: &TestR) -> bool {
    let Some(quarto) = &r.quarto else {
        return false;
    };
    r.command(quarto)
        .arg("--version")
        .output()
        .await
        .is_ok_and(|out| out.status.success())
}

#[tokio::test]
async fn a_guided_analysis_checks_quality_finds_pathways_and_writes_its_report() {
    let dir = common::tempdir().unwrap();
    let Some(r) = TestR::find(dir.path(), "the guided bulk analysis").await else {
        return;
    };
    let base = r.missing(&["IRkernel", "jsonlite"]).await;
    if !base.is_empty() {
        eprintln!("skipping the guided analysis: R lacks {}", base.join(", "));
        return;
    }
    let plot_packages = r
        .missing(&["ggplot2", "ggrepel", "pheatmap", "ggsci", "PubOmixR"])
        .await;
    let de_packages = r.missing(&["DESeq2"]).await;
    let pathway_packages = r
        .missing(&[
            "PubOmixR",
            "clusterProfiler",
            "org.Hs.eg.db",
            "tibble",
            "patchwork",
            "fgsea",
            "ggridges",
        ])
        .await;
    let plots = plot_packages.is_empty();
    if !plots {
        eprintln!("skipping the figures: R lacks {}", plot_packages.join(", "));
    }

    let downloads = dir.path().join("Downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let fixture = dir.path().join("fixture.R");
    std::fs::write(&fixture, FIXTURE).unwrap();
    let made = r
        .script()
        .arg(&fixture)
        .current_dir(&downloads)
        .status()
        .await
        .unwrap();
    assert!(made.success(), "the fixture script failed");
    let (_daemon, client) = r.start(dir.path()).await;

    // Made beside the count table, with copies of the inputs, and trusted
    // alone.
    let folder: String = client
        .call(Call::GuidedCreate {
            kind: GuidedKind::BulkRnaseq,
            parent: downloads.to_string_lossy().into_owned(),
            name: "Treated vs control".into(),
            inputs: vec![downloads.join("counts.csv").to_string_lossy().into_owned()],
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
            inputs: vec![downloads.join("counts.csv").to_string_lossy().into_owned()],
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
            let denominators = r
                .script()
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

    if !plots || !can_render(&r, "the bulk report").await {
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

const SC_PACKAGES: &[&str] = &[
    "IRkernel",
    "jsonlite",
    "Matrix",
    "Seurat",
    "SeuratObject",
    "ggplot2",
    "patchwork",
    "ggsci",
];
const SC_FILTERED: &str = "results/sc_filtered.rds";
const SC_CLUSTERED: &str = "results/sc_clustered.rds";
const SC_INTEGRATED: &str = "results/sc_integrated.rds";
const SC_MARKERS: &str = "sc_markers";
const SC_MARKERS_CSV: &str = "results/sc_markers.csv";
const SC_NAMED: &str = "results/sc_named.rds";
const SC_NAMES_CSV: &str = "results/sc_cluster_names.csv";
const SC_MTX: &str = "filtered_feature_bc_matrix";

// Each sample has three populations expressing 24 otherwise silent
// genes each, plus 12 cells that fail QC singly or in combination.
const SC_FIXTURE: &str = r#"
set.seed(42)
markers <- unlist(lapply(LETTERS[1:3], function(a) sprintf('Signal%s%02d', a, 1:24)))
genes <- c(markers, sprintf('Background%03d', 1:163), sprintf('MT-FIXTURE%02d', 1:5))
ids <- sprintf('ENSG%011d', seq_along(genes))
mt <- which(startsWith(genes, 'MT-'))
background <- which(startsWith(genes, 'Background'))
barcodes <- sprintf('ACCT%04d-1', 1:300)

counts <- function() {
  x <- matrix(0L, length(genes), length(barcodes), dimnames = list(genes, barcodes))
  populations <- rep(1:3, each = 96L)
  for (j in seq_along(populations)) {
    group <- (populations[j] - 1L) * 24L + seq_len(24L)
    x[group, j] <- 30L + rpois(24, 4)
    x[sample(background, 90), j] <- sample(1:5, 90, replace = TRUE)
    x[mt, j] <- sample(1:3, length(mt), replace = TRUE)
  }
  x[background[1:10], 289:291] <- 15L  # low genes only
  x[background[1:70], 292:294] <- 1L   # low counts only
  x[background[1:90], 295:297] <- 2L
  x[mt, 295:297] <- 100L               # high mito only
  x[background[1:5], 298:300] <- 1L
  x[mt, 298:300] <- 5L                 # all three
  Matrix::Matrix(x, sparse = TRUE)
}

write_mtx <- function(x, path) {
  dir.create(path, recursive = TRUE)
  mtx <- file.path(path, 'matrix.mtx')
  Matrix::writeMM(x, mtx)
  from <- file(mtx, 'rb')
  to <- gzfile(paste0(mtx, '.gz'), 'wb')
  writeBin(readBin(from, 'raw', n = file.info(mtx)$size), to)
  close(from)
  close(to)
  unlink(mtx)
  gz_lines <- function(lines, name) {
    con <- gzfile(file.path(path, name), 'wt')
    writeLines(lines, con)
    close(con)
  }
  gz_lines(paste(ids, genes, 'Gene Expression', sep = '\t'), 'features.tsv.gz')
  gz_lines(colnames(x), 'barcodes.tsv.gz')
}

write_h5 <- function(x, path) {
  # An extra modality must not come through as genes.
  x <- rbind(x, Matrix::Matrix(matrix(1L, 2L, ncol(x)), sparse = TRUE))
  h5 <- hdf5r::H5File$new(path, mode = 'w')
  on.exit(h5$close_all())
  g <- h5$create_group('matrix')
  g[['barcodes']] <- barcodes
  g[['data']] <- as.integer(x@x)
  g[['indices']] <- x@i
  g[['indptr']] <- x@p
  g[['shape']] <- as.integer(dim(x))
  features <- g$create_group('features')
  features[['id']] <- c(ids, 'PROT_01', 'PROT_02')
  features[['name']] <- c(genes, 'Protein01', 'Protein02')
  features[['feature_type']] <- c(rep('Gene Expression', length(genes)), rep('Antibody Capture', 2))
  features[['genome']] <- c(rep('GRCh38', length(genes)), '', '')
  features[['_all_tag_keys']] <- 'genome'
}

write_mtx(counts(), 'batch_a/filtered_feature_bc_matrix')
writeLines('synthetic sample A', 'batch_a/notes.txt')
x <- counts()
write_mtx(x, 'batch_b/outs/filtered_feature_bc_matrix')
if (commandArgs(trailingOnly = TRUE)[1L] == 'h5')
  write_h5(x, 'batch_b/outs/filtered_feature_bc_matrix.h5')
writeLines('not part of the matrix', 'batch_b/outs/possorted_genome_bam.bam')
writeLines(c('sample,condition', 'batch_a,baseline', 'batch_b,stimulated'), 'samples.csv')
"#;

// Reopen the RDS files and CSVs in an R process that wasn't running the
// steps. Verify cell identity and raw counts, not only the returned facts.
const SC_VERIFY: &str = r#"
suppressPackageStartupMessages(library(Seurat))
filtered <- readRDS('results/sc_filtered.rds')
counts <- LayerData(JoinLayers(filtered), layer = 'counts')
stopifnot(ncol(counts) == 576L, nrow(counts) == 240L, !anyDuplicated(colnames(counts)))
for (sample in c('batch_a', 'batch_b')) {
  path <- file.path('data', sample, 'filtered_feature_bc_matrix')
  h5 <- paste0(path, '.h5')
  raw <- if (file.exists(h5)) Read10X_h5(h5) else Read10X(path)
  if (is.list(raw)) raw <- raw[['Gene Expression']]
  barcodes <- colnames(raw)[1:288]
  kept <- paste(sample, barcodes, sep = '_')
  expected <- raw[rownames(counts), barcodes]
  meta <- filtered[[]][kept, ]
  condition <- if (sample == 'batch_a') 'baseline' else 'stimulated'
  stopifnot(
    setequal(colnames(filtered)[filtered$sample == sample], kept),
    all(counts[, kept] == expected),
    all(meta$sample == sample), all(meta$condition == condition),
    all(meta$nCount_RNA == Matrix::colSums(expected)),
    all(meta$nFeature_RNA == Matrix::colSums(expected > 0)),
    isTRUE(all.equal(unname(meta$percent.mt), unname(
      100 * Matrix::colSums(expected[startsWith(rownames(expected), 'MT-'), ]) /
        Matrix::colSums(expected))))
  )
}
clustered <- readRDS('results/sc_clustered.rds')
stopifnot(
  identical(colnames(clustered), colnames(filtered)),
  identical(rownames(Embeddings(clustered, 'umap')), colnames(clustered)),
  ncol(Embeddings(clustered, 'umap')) == 2L,
  all(is.finite(Embeddings(clustered, 'umap'))),
  all(is.finite(Embeddings(clustered, 'pca')))
)
if (file.exists('results/sc_integrated.rds')) {
  integrated <- readRDS('results/sc_integrated.rds')
  stopifnot(
    identical(rownames(Embeddings(integrated, 'harmony')), colnames(integrated)),
    all(is.finite(Embeddings(integrated, 'harmony')))
  )
}
markers <- read.csv('results/sc_markers.csv', check.names = FALSE)
stopifnot(
  identical(names(markers), c('cluster', 'gene', 'avg_log2FC', 'pct.1', 'pct.2',
                              'p_val', 'p_val_adj')),
  setequal(markers$cluster, clustered$cluster),
  all(markers$gene %in% rownames(clustered)),
  all(markers$pct.1 >= 0.25), all(markers$avg_log2FC >= 0.25),
  isTRUE(all.equal(markers$p_val_adj, pmin(1, markers$p_val * nrow(clustered))))
)
named <- readRDS('results/sc_named.rds')
labels <- read.csv('results/sc_cluster_names.csv', check.names = FALSE)
stopifnot(
  identical(colnames(named), colnames(clustered)),
  setequal(labels$cluster, named$cluster),
  !anyDuplicated(labels$cluster),
  sum(labels$cells) == ncol(named), 'Unknown' %in% labels$name
)
for (i in seq_len(nrow(labels))) {
  cells <- named$cluster == labels$cluster[i]
  stopifnot(sum(cells) == labels$cells[i], all(named$cell_type[cells] == labels$name[i]))
}
"#;

async fn single_cell_r(root: &Path, test: &str) -> Option<TestR> {
    let r = TestR::find(root, test).await?;
    let missing = r.missing(SC_PACKAGES).await;
    if !missing.is_empty() {
        eprintln!("skipping {test}: R lacks {}", missing.join(", "));
        return None;
    }
    let version = r
        .script()
        .args([
            "-e",
            "if (packageVersion('Seurat') < '5.0.0') cat(as.character(packageVersion('Seurat')))",
        ])
        .output()
        .await
        .unwrap();
    assert!(
        version.status.success(),
        "could not read the Seurat version"
    );
    let installed = String::from_utf8(version.stdout).unwrap();
    if !installed.is_empty() {
        eprintln!("skipping {test}: Seurat 5 or newer is needed (found {installed})");
        return None;
    }
    Some(r)
}

struct ScProject<'a> {
    client: &'a Client,
    folder: String,
    session: String,
}

impl<'a> ScProject<'a> {
    async fn create(
        client: &'a Client,
        parent: &Path,
        name: &str,
        inputs: &[PathBuf],
        sheet: Option<&Path>,
    ) -> Self {
        let folder: String = client
            .call(Call::GuidedCreate {
                kind: GuidedKind::SingleCell,
                parent: parent.to_string_lossy().into_owned(),
                name: name.into(),
                inputs: inputs
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect(),
                sheet: sheet.map(|p| p.to_string_lossy().into_owned()),
            })
            .await
            .unwrap();
        let session: SessionInfo = client
            .call(Call::StartSession {
                kernel: "ir".into(),
                cwd: Some(folder.clone()),
                project: Some(folder.clone()),
            })
            .await
            .unwrap();
        Self {
            client,
            folder,
            session: session.id,
        }
    }

    fn path(&self) -> &Path {
        Path::new(&self.folder)
    }

    async fn read(&self) -> GuidedAnalysis {
        self.client
            .call(Call::GuidedRead {
                project: self.folder.clone(),
            })
            .await
            .unwrap()
    }

    async fn quick(&self, request: QuickRequest) -> Result<QuickResult, ClientError> {
        self.client
            .call(Call::QuickRun {
                session: self.session.clone(),
                project: self.folder.clone(),
                request,
            })
            .await
    }

    async fn plots(&self) -> usize {
        let plots = self
            .client
            .session_plots(&self.session, None)
            .await
            .unwrap()
            .plots;
        assert!(
            plots
                .iter()
                .all(|p| p.data["image/png"][BLOB_KEY].is_string()),
            "{plots:#?}"
        );
        plots.len()
    }

    async fn report(&self, render: bool) -> GuidedReportWritten {
        self.client
            .call(Call::GuidedReport {
                project: self.folder.clone(),
                render,
            })
            .await
            .unwrap()
    }
}

fn record_sc_step(
    analysis: &mut GuidedAnalysis,
    id: GuidedStepId,
    request: QuickRequest,
    result: &QuickResult,
    outputs: &[&str],
) {
    let step = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == id)
        .unwrap();
    step.checks = result
        .facts
        .get("checks")
        .map(|checks| serde_json::from_value(checks.clone()).unwrap())
        .unwrap_or_default();
    step.status = if step
        .checks
        .iter()
        .any(|c| c.outcome == GuidedOutcome::Warning)
    {
        GuidedStatus::Warning
    } else {
        GuidedStatus::Done
    };
    step.requests = vec![request];
    step.sentence.clone_from(&result.sentence);
    step.methods = result.facts["methods"].as_str().map(str::to_string);
    step.outputs = outputs.iter().map(|s| (*s).into()).collect();
}

fn cluster_id(cluster: &Value) -> u64 {
    let id = &cluster["cluster"];
    id.as_u64()
        .or_else(|| id.as_str()?.parse().ok())
        .filter(|n| *n > 0)
        .unwrap_or_else(|| panic!("cluster is not 1-based: {cluster}"))
}

fn sample_facts<'a>(result: &'a QuickResult, name: &str) -> &'a Value {
    result.facts["samples"]
        .as_array()
        .unwrap()
        .iter()
        .find(|facts| facts["sample"] == name)
        .unwrap_or_else(|| panic!("no facts for {name}: {}", result.facts))
}

fn assert_cluster_facts(result: &QuickResult, samples: &[ScSample], total: u64) -> Vec<u64> {
    let facts = &result.facts;
    let clusters = facts["clusters"].as_array().unwrap();
    assert!(!clusters.is_empty(), "{facts}");
    assert!(facts["checks"].is_array(), "{facts}");
    assert!(facts["methods"].as_str().unwrap().contains("42"), "{facts}");
    let mut ids = Vec::with_capacity(clusters.len());
    let mut cells = 0;
    for cluster in clusters {
        ids.push(cluster_id(cluster));
        let size = cluster["cells"].as_u64().unwrap();
        assert!(size > 0, "{cluster}");
        cells += size;
        let by_sample = cluster["samples"].as_object().unwrap();
        assert!(
            by_sample
                .keys()
                .all(|name| samples.iter().any(|s| s.name == *name)),
            "{cluster}"
        );
        assert_eq!(
            by_sample.values().map(|n| n.as_u64().unwrap()).sum::<u64>(),
            size,
            "{cluster}"
        );
    }
    ids.sort_unstable();
    assert!(ids.iter().copied().eq(1..=ids.len() as u64), "{facts}");
    assert_eq!(cells, total, "{facts}");
    ids
}

#[tokio::test]
async fn guided_single_cell_runs_qc_clustering_markers_naming_and_report() {
    let dir = common::tempdir().unwrap();
    let Some(r) = single_cell_r(dir.path(), "the synthetic single-cell analysis").await else {
        return;
    };
    let optional = r.missing(&["hdf5r", "harmony"]).await;
    let h5 = !optional.iter().any(|p| p == "hdf5r");
    if !h5 {
        eprintln!("skipping 10x H5: R lacks hdf5r; using a second gzipped matrix");
    }
    let inputs = dir.path().join("inputs");
    fs::create_dir(&inputs).unwrap();
    let fixture = dir.path().join("make-10x.R");
    fs::write(&fixture, SC_FIXTURE).unwrap();
    let made = r
        .script()
        .arg(fixture)
        .arg(if h5 { "h5" } else { "mtx" })
        .current_dir(&inputs)
        .output()
        .await
        .unwrap();
    assert!(
        made.status.success(),
        "10x fixture: {}",
        String::from_utf8_lossy(&made.stderr)
    );
    let (_daemon, client) = r.start(dir.path()).await;
    let project = ScProject::create(
        &client,
        dir.path(),
        "Three cell populations",
        &[
            inputs.join("batch_a").join(SC_MTX),
            inputs.join("batch_b/outs"),
        ],
        Some(&inputs.join("samples.csv")),
    )
    .await;
    let mut analysis = project.read().await;
    assert_eq!(analysis.kind, GuidedKind::SingleCell);
    assert_eq!(analysis.inputs.len(), 3);
    assert_eq!(
        fs::read(project.path().join("data/samples.csv")).unwrap(),
        fs::read(inputs.join("samples.csv")).unwrap()
    );
    let samples: Vec<ScSample> = analysis
        .inputs
        .iter()
        .filter(|input| input.role == GuidedInputRole::CellRanger)
        .map(|input| {
            let name = input.sample.clone().unwrap();
            let (condition, is_h5) = match name.as_str() {
                "batch_a" => ("baseline", false),
                "batch_b" => ("stimulated", h5),
                _ => panic!("unexpected sample name {name}"),
            };
            let suffix = if is_h5 { ".h5" } else { "" };
            assert_eq!(input.file, format!("data/{name}/{SC_MTX}{suffix}"));
            let sample_dir = project.path().join("data").join(&name);
            assert_eq!(fs::read_dir(&sample_dir).unwrap().count(), 1);
            if !is_h5 {
                let matrix = project.path().join(&input.file);
                assert_eq!(fs::read_dir(&matrix).unwrap().count(), 3);
                for file in ["matrix.mtx.gz", "features.tsv.gz", "barcodes.tsv.gz"] {
                    assert!(matrix.join(file).is_file(), "{file}");
                }
            }
            ScSample {
                name,
                path: input.file.clone(),
                condition: Some(condition.into()),
            }
        })
        .collect();
    assert_eq!(samples.len(), 2);

    let read = QuickRequest::ScRead {
        samples: samples.clone(),
    };
    let result = project.quick(read.clone()).await.unwrap();
    assert_eq!(result.facts["organism"], "human");
    assert_eq!(result.facts["samples"].as_array().unwrap().len(), 2);
    for sample in &samples {
        assert_eq!(
            *sample_facts(&result, &sample.name),
            serde_json::json!({
                "sample": sample.name, "cells": 300, "genes": 240, "raw": true, "mito_genes": 5,
            })
        );
    }
    record_sc_step(&mut analysis, GuidedStepId::Samples, read, &result, &[]);
    assert_eq!(project.plots().await, 0);

    // Absolute sample paths work in live calls; replay files must use
    // portable paths. Use explicit QC cutoffs to pin every failure count.
    let quality = QuickRequest::ScQuality {
        samples: samples
            .iter()
            .map(|sample| ScSample {
                path: project
                    .path()
                    .join(&sample.path)
                    .to_string_lossy()
                    .into_owned(),
                ..sample.clone()
            })
            .collect(),
        cutoffs: ScCutoffs {
            min_genes: Some(60.0),
            min_counts: Some(100.0),
            max_mito: Some(15.0),
            ..ScCutoffs::default()
        },
        output: SC_FILTERED.into(),
    };
    let qc = project.quick(quality.clone()).await.unwrap();
    for sample in &samples {
        let facts = sample_facts(&qc, &sample.name);
        for (key, expected) in [
            ("cells", 300.0),
            ("kept", 288.0),
            ("low_genes", 6.0),
            ("low_counts", 6.0),
            ("high_mito", 6.0),
            ("min_genes", 60.0),
            ("min_counts", 100.0),
            ("max_mito", 15.0),
        ] {
            assert_eq!(facts[key].as_f64(), Some(expected), "{facts}");
        }
    }
    assert!(qc.sentence.as_deref().unwrap().contains("288 of 300"));
    record_sc_step(
        &mut analysis,
        GuidedStepId::Quality,
        quality,
        &qc,
        &[SC_FILTERED],
    );
    let qc_checks: Vec<GuidedCheck> = serde_json::from_value(qc.facts["checks"].clone()).unwrap();
    assert!(qc_checks.iter().any(|check| {
        check.outcome == GuidedOutcome::Warning && check.text.contains("Doublets weren't checked")
    }));
    assert!(project.path().join(SC_FILTERED).is_file());
    let after_qc = project.plots().await;
    assert!(after_qc > 0, "missing QC violins");

    // Three planted groups have two separating axes. The third component
    // describes within-group noise and splits the small synthetic groups.
    let settings = ScClusterSettings {
        dims: 2,
        resolution: 0.15,
        integrate: false,
    };
    let cluster = QuickRequest::ScCluster {
        input: SC_FILTERED.into(),
        settings,
        output: SC_CLUSTERED.into(),
    };
    let result = project.quick(cluster.clone()).await.unwrap();
    let ids = assert_cluster_facts(&result, &samples, 576);
    assert!((3..=4).contains(&ids.len()), "{}", result.facts);
    assert!(
        result
            .sentence
            .as_deref()
            .unwrap()
            .contains("2 PCA dimensions")
    );
    assert!(project.path().join(SC_CLUSTERED).is_file());
    assert_eq!(project.plots().await - after_qc, 4, "elbow and three UMAPs");
    record_sc_step(
        &mut analysis,
        GuidedStepId::Clusters,
        cluster,
        &result,
        &[SC_CLUSTERED],
    );
    if optional.iter().any(|p| p == "harmony") {
        eprintln!("skipping Harmony integration: R lacks harmony");
    } else {
        let before = project.plots().await;
        let integrated = project
            .quick(QuickRequest::ScCluster {
                input: SC_FILTERED.into(),
                settings: ScClusterSettings {
                    integrate: true,
                    ..settings
                },
                output: SC_INTEGRATED.into(),
            })
            .await
            .unwrap();
        assert_cluster_facts(&integrated, &samples, 576);
        assert!(
            integrated.facts["methods"]
                .as_str()
                .unwrap()
                .contains("Harmony"),
            "{}",
            integrated.facts
        );
        assert!(project.path().join(SC_INTEGRATED).is_file());
        assert_eq!(project.plots().await - before, 4);
    }

    let before = project.plots().await;
    let markers = QuickRequest::ScMarkers {
        input: SC_CLUSTERED.into(),
        table: SC_MARKERS.into(),
    };
    let marked = project.quick(markers.clone()).await.unwrap();
    let table = marked
        .table
        .as_ref()
        .expect("marker table for the Data Explorer");
    assert_eq!(table.name, SC_MARKERS);
    assert_eq!(table.file, SC_MARKERS_CSV);
    assert!(table.rows > 0);
    assert_eq!(project.plots().await - before, 1, "marker dot plot");
    let methods = marked.facts["methods"].as_str().unwrap();
    assert!(methods.contains("Bonferroni"), "{methods}");
    assert!(
        methods.contains("not evidence of differences between conditions"),
        "{methods}"
    );
    assert!(
        marked
            .sentence
            .as_deref()
            .unwrap()
            .contains("exploratory markers")
    );
    assert!(marked.facts["checks"].is_array());

    let top = marked.facts["top"].as_array().unwrap();
    assert_eq!(top.len(), ids.len(), "{top:?}");
    let mut populations = [false; 3];
    let mut names = Vec::with_capacity(top.len());
    for cluster in top {
        let cluster_id = cluster_id(cluster);
        let genes = cluster["genes"].as_array().unwrap();
        assert_eq!(genes.len(), 5, "{cluster}");
        let population = ["SignalA", "SignalB", "SignalC"]
            .iter()
            .position(|prefix| {
                genes
                    .iter()
                    .filter(|g| g.as_str().unwrap().starts_with(*prefix))
                    .count()
                    >= 2
            })
            .unwrap_or_else(|| panic!("no planted markers among {cluster}"));
        populations[population] = true;
        names.push(ScClusterName {
            cluster: cluster_id.to_string(),
            name: format!("Population {}", ["A", "B", "C"][population]),
            markers: genes.iter().map(|g| g.as_str().unwrap().into()).collect(),
        });
    }
    assert_eq!(populations, [true; 3], "{top:?}");
    names.sort_unstable_by_key(|name| name.cluster.parse::<u64>().unwrap());
    assert!(
        names
            .iter()
            .map(|n| n.cluster.parse::<u64>().unwrap())
            .eq(ids)
    );
    record_sc_step(
        &mut analysis,
        GuidedStepId::Markers,
        markers,
        &marked,
        &[SC_MARKERS_CSV],
    );

    let name_clusters = |names| QuickRequest::ScNames {
        input: SC_CLUSTERED.into(),
        names,
        output: SC_NAMED.into(),
    };
    let missing = names.pop().unwrap();
    let error = project
        .quick(name_clusters(names.clone()))
        .await
        .unwrap_err()
        .to_string();
    assert!(
        error.contains(&format!("Missing cluster: {}.", missing.cluster)),
        "{error}"
    );
    assert!(!project.path().join(SC_NAMED).exists());
    names.push(ScClusterName {
        name: String::new(), // Must persist as Unknown.
        ..missing
    });
    let before = project.plots().await;
    let name_clusters = name_clusters(names);
    let named = project.quick(name_clusters.clone()).await.unwrap();
    assert_eq!(project.plots().await - before, 1, "named UMAP");
    assert!(
        named.facts["methods"]
            .as_str()
            .unwrap()
            .contains("by the user")
    );
    let names_csv = fs::read_to_string(project.path().join(SC_NAMES_CSV)).unwrap();
    assert!(
        names_csv.contains("Unknown") && names_csv.contains("Signal"),
        "{names_csv}"
    );
    record_sc_step(
        &mut analysis,
        GuidedStepId::Names,
        name_clusters,
        &named,
        &[SC_NAMES_CSV, SC_NAMED],
    );

    let checked = r
        .script()
        .args(["-e", SC_VERIFY])
        .current_dir(project.path())
        .output()
        .await
        .unwrap();
    assert!(
        checked.status.success(),
        "single-cell result verification: {}",
        String::from_utf8_lossy(&checked.stderr)
    );
    let steps = fs::read_to_string(project.path().join("steps.R")).unwrap();
    for action in ["sc_quality", "sc_cluster", "sc_markers", "sc_names"] {
        assert!(
            steps.contains(&format!(r#""action":"{action}""#)),
            "{steps}"
        );
    }
    assert!(!steps.contains(r#""action":"sc_read""#), "{steps}");
    assert!(!steps.contains(project.folder.as_str()), "{steps}");
    assert!(steps.contains(r#""path":"data/batch_a/filtered_feature_bc_matrix""#));
    client
        .call::<Value>(Call::GuidedSave {
            project: project.folder.clone(),
            analysis,
        })
        .await
        .unwrap();

    let written = project.report(false).await;
    assert_eq!(written.file, "report.qmd");
    assert_eq!(written.rendered, None);
    let qmd = fs::read_to_string(project.path().join(&written.file)).unwrap();
    for text in [
        "code-fold: true",
        "## Your samples",
        "## Quality check",
        "## Clusters",
        "## Marker genes",
        "## Name the clusters",
        "## Methods",
        "## References",
        "**Warning:** Doublets weren't checked",
        r#""action":"sc_read""#,
        r#""action":"sc_quality""#,
        r#""action":"sc_cluster""#,
        r#""action":"sc_markers""#,
        r#""action":"sc_names""#,
        r#""path":"data/batch_a/filtered_feature_bc_matrix""#,
        "Bonferroni",
    ] {
        assert!(qmd.contains(text), "missing {text}:\n{qmd}");
    }
    let (_, references) = qmd.split_once("## References").unwrap();
    assert!(references.contains("Hao"), "{references}");
    assert!(
        !references.contains("CRAN.package.harmony"),
        "trial run not recorded: {references}"
    );
    assert_eq!(
        references.to_lowercase().contains("presto"),
        methods.to_lowercase().contains("presto"),
        "{references}"
    );
    assert!(!qmd.contains(project.folder.as_str()), "{qmd}");
    assert!(!qmd.contains('\u{2013}') && !qmd.contains('\u{2014}'));

    if !can_render(&r, "the single-cell report").await {
        return;
    }
    // Replay from copied matrices, not the outputs of the live session.
    let outputs = [
        SC_FILTERED,
        SC_CLUSTERED,
        SC_MARKERS_CSV,
        SC_NAMES_CSV,
        SC_NAMED,
    ];
    for file in outputs {
        fs::remove_file(project.path().join(file)).unwrap();
    }
    let rendered = project.report(true).await;
    assert_eq!(rendered.file, "report.qmd");
    assert_eq!(rendered.rendered.as_deref(), Some("report.html"));
    let html = fs::read_to_string(project.path().join("report.html")).unwrap();
    for text in [
        "Quality check",
        "Clusters",
        "Marker genes",
        "Name the clusters",
        "References",
    ] {
        assert!(html.contains(text), "missing rendered section {text}");
    }
    assert!(
        html.contains("data:image/png;base64"),
        "figures should be embedded"
    );
    assert!(
        html.contains("avg_log2FC</th>"),
        "the marker table was not rendered"
    );
    assert!(
        html.contains("markers</th>"),
        "the cluster names table was not rendered"
    );
    for file in outputs {
        assert!(
            project.path().join(file).is_file(),
            "report didn't replay {file}"
        );
    }
    let saved = project.read().await;
    let report = saved
        .steps
        .iter()
        .find(|step| step.id == GuidedStepId::Report)
        .unwrap();
    assert_eq!(report.status, GuidedStatus::Done);
    assert_eq!(report.outputs, ["report.qmd", "report.html"]);
}

#[tokio::test]
async fn guided_single_cell_reads_and_clusters_pbmc3k_without_touching_the_source() {
    let source = Path::new(concat!(
        "/Users/me/Documents/projects/sandhill-sample-real/data/pbmc3k/",
        "filtered_gene_bc_matrices/hg19",
    ));
    if !source.is_dir() {
        eprintln!("skipping PBMC3k: no 10x v2 matrix at {}", source.display());
        return;
    }
    let dir = common::tempdir().unwrap();
    let Some(r) = single_cell_r(dir.path(), "the PBMC3k analysis").await else {
        return;
    };
    let files = ["matrix.mtx", "genes.tsv", "barcodes.tsv"];
    let source_metadata = || {
        files.map(|file| {
            let meta = fs::metadata(source.join(file)).unwrap();
            (meta.len(), meta.modified().unwrap())
        })
    };
    let before = source_metadata();
    let (_daemon, client) = r.start(dir.path()).await;
    let project =
        ScProject::create(&client, dir.path(), "PBMC3k", &[source.to_path_buf()], None).await;
    let analysis = project.read().await;
    let [input] = analysis.inputs.as_slice() else {
        panic!("expected one input, got {:?}", analysis.inputs);
    };
    assert_eq!(input.role, GuidedInputRole::CellRanger);
    assert_eq!(input.sample.as_deref(), Some("pbmc3k"));
    assert_eq!(input.file, "data/pbmc3k/filtered_feature_bc_matrix");
    let copy = project.path().join(&input.file);
    assert_eq!(fs::read_dir(&copy).unwrap().count(), files.len());
    for (file, (len, _)) in files.into_iter().zip(before) {
        assert_eq!(fs::metadata(copy.join(file)).unwrap().len(), len, "{file}");
    }
    let samples = vec![ScSample {
        name: "pbmc3k".into(),
        path: input.file.clone(),
        condition: None,
    }];
    let read = project
        .quick(QuickRequest::ScRead {
            samples: samples.clone(),
        })
        .await
        .unwrap();
    let facts = sample_facts(&read, "pbmc3k");
    assert_eq!(read.facts["organism"], "human");
    assert_eq!(facts["raw"], true);
    assert_eq!(facts["cells"], 2700);
    let genes_tsv = fs::read_to_string(copy.join("genes.tsv")).unwrap();
    assert_eq!(facts["genes"], genes_tsv.lines().count());
    let mito_genes = genes_tsv
        .lines()
        .filter(|line| line.split_once('\t').unwrap().1.starts_with("MT-"))
        .count();
    assert!(mito_genes > 0);
    assert_eq!(facts["mito_genes"], mito_genes);

    let quality = project
        .quick(QuickRequest::ScQuality {
            samples: samples.clone(),
            cutoffs: ScCutoffs::default(),
            output: SC_FILTERED.into(),
        })
        .await
        .unwrap();
    let qc = sample_facts(&quality, "pbmc3k");
    let kept = qc["kept"].as_u64().unwrap();
    assert!((1350..2700).contains(&kept), "{qc}");
    assert_eq!(qc["cells"], 2700);
    for cutoff in ["min_genes", "min_counts", "max_mito"] {
        assert!(qc[cutoff].as_f64().unwrap() > 0.0, "{qc}");
    }
    let failed = ["low_genes", "low_counts", "high_mito"].map(|key| qc[key].as_u64().unwrap());
    assert!(failed.iter().all(|n| *n <= 2700 - kept), "{qc}");
    assert!(failed.iter().sum::<u64>() >= 2700 - kept, "{qc}");
    assert!(project.path().join(SC_FILTERED).is_file());

    let before_cluster = project.plots().await;
    let clustered = project
        .quick(QuickRequest::ScCluster {
            input: SC_FILTERED.into(),
            settings: ScClusterSettings {
                dims: 15,
                ..ScClusterSettings::default()
            },
            output: SC_CLUSTERED.into(),
        })
        .await
        .unwrap();
    assert!(assert_cluster_facts(&clustered, &samples, kept).len() > 1);
    assert_eq!(
        project.plots().await - before_cluster,
        2,
        "elbow and cluster UMAP"
    );
    assert!(project.path().join(SC_CLUSTERED).is_file());
    assert_eq!(source_metadata(), before, "the 10x source was modified");
}
