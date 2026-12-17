//! A Bulk RNA-seq analysis for the AI and the Guide's tests
//! (`docs/design/ai-guide-plan.md`): its Quality check ran with a warning
//! and its Find changed genes ran on the groups only, with made-up human
//! results, the samples' day beside their group on the card. The selected
//! agent stand-in is installed, signed in or out as the test asks.

use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::Duration;

use sandhill_proto::{
    Call, GuidedAnalysis, GuidedCheck, GuidedFigure, GuidedKind, GuidedLanguage, GuidedOutcome,
    GuidedStatus, GuidedStepId, Known, QuickCard, QuickComparison, QuickCutoffs, QuickDeBatch,
    QuickDeContrast, QuickDeDesign, QuickDeMethod, QuickDeOutput, QuickDeSettings, QuickFactor,
    QuickPlot, QuickRequest, client,
};
use serde_json::{Value, json};

pub const SAMPLES: [&str; 6] = [
    "Vehicle_1",
    "Vehicle_2",
    "Vehicle_3",
    "R1881_1",
    "R1881_2",
    "R1881_3",
];
pub const WARNING: &str = "R1881_2 is more like the Vehicle samples than the other R1881 samples.";
pub const PCA: &str = "results/figures/quality-check-pca.png";
pub const VOLCANO: &str = "results/figures/find-changed-genes-volcano-R1881-vs-Vehicle.png";

/// A 1 × 1 PNG: a picture a step saved.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xFF, 0xFF, 0x3F,
    0x00, 0x05, 0xFE, 0x02, 0xFE, 0xA7, 0x35, 0x81, 0x84, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn factor(name: &str, level: impl Fn(usize) -> String) -> QuickFactor {
    QuickFactor::from_pairs(
        name.into(),
        SAMPLES
            .iter()
            .enumerate()
            .map(|(i, s)| ((*s).to_string(), level(i)))
            .collect(),
    )
}

fn group() -> QuickFactor {
    factor("group", |i| {
        if i < 3 { "Vehicle" } else { "R1881" }.to_string()
    })
}

/// Find changed genes as it ran: DESeq2, the groups only.
fn ran_with() -> QuickDeSettings {
    QuickDeSettings {
        method: QuickDeMethod::Deseq2,
        chip: false,
        fragments: false,
        design: QuickDeDesign {
            formula: "~ group".into(),
            factors: vec![group()],
            numeric: None,
            combined: None,
        },
        reduced: None,
        batch: QuickDeBatch::None,
        shrink: false,
        quality_weights: false,
        low_expression: None,
        gene: "gene".into(),
        label: None,
        samples: SAMPLES.iter().map(|s| (*s).to_string()).collect(),
        cutoffs: QuickCutoffs::default(),
        outputs: vec![QuickDeOutput {
            name: "counts_deseq2_R1881_vs_Vehicle".into(),
            comparison: QuickComparison {
                higher: "R1881".into(),
                lower: "Vehicle".into(),
            },
            contrast: QuickDeContrast::Levels {
                factor: "group".into(),
                higher: "R1881".into(),
                lower: "Vehicle".into(),
                at: Vec::new(),
            },
        }],
        normalized: "counts_deseq2_normalized".into(),
        directory: "results".into(),
        library_sizes: None,
        normalise: None,
        annotation_file: None,
    }
}

/// R's path, when it has the packages the Guide reads a table with.
fn r_with_packages(home: &Path) -> Option<PathBuf> {
    let check = "p <- c('IRkernel', 'jsonlite'); \
         ok <- vapply(p, function(x) nzchar(system.file(package = x)), TRUE); \
         if (all(ok)) cat(file.path(R.home('bin'), 'R'))";
    let output = super::interpreter_probe("Rscript", &["--vanilla", "-e", check], home)?;
    let r = PathBuf::from(String::from_utf8(output.stdout).ok()?.trim());
    r.is_absolute().then_some(r)
}

pub struct World {
    pub dir: crate::common::TempDir,
    pub home: PathBuf,
    pub state: PathBuf,
    pub socket: PathBuf,
    pub project: String,
    /// Where the Codex stand-in writes each message it is sent.
    pub messages: PathBuf,
    pub serve: Child,
    pub exe: PathBuf,
}

pub fn record(project: &str) -> GuidedAnalysis {
    serde_json::from_str(
        &std::fs::read_to_string(Path::new(project).join(".sandhill/analysis.json")).unwrap(),
    )
    .unwrap()
}

/// The step list's number of a step (`guided-step-N`), from 1.
pub fn step_index(analysis: &GuidedAnalysis, id: GuidedStepId) -> usize {
    analysis
        .step_order()
        .iter()
        .position(|s| *s == id)
        .expect("the step is in the analysis")
        + 1
}

/// One call to the test's daemon, its error kept.
pub fn try_call(socket: &Path, request: Call) -> Result<Value, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            tokio::time::timeout(Duration::from_secs(60), async {
                let client = client::Client::connect_unix(socket).await?;
                client.call::<Value>(request).await
            })
            .await
            .expect("the test daemon didn't answer within a minute")
        })
        .map_err(|err| format!("{err:#}"))
}

/// The daemon with a signed-in Codex stand-in, and the analysis.
pub fn world(signed_in: bool) -> Option<World> {
    world_with("codex", signed_in)
}

pub fn claude_world() -> Option<World> {
    world_with("claude", true)
}

fn world_with(agent: &str, signed_in: bool) -> Option<World> {
    let (Some(exe), Some(python)) = (super::sandhilld(), crate::common::python()) else {
        eprintln!("skipping: build sandhilld and install the test Python first");
        return None;
    };
    let dir = crate::common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (home, state, lab, bin) = (
        root.join("home"),
        root.join("state"),
        root.join("lab"),
        root.join("bin"),
    );
    for folder in [&home, &lab, &bin] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let Some(r) = r_with_packages(&home) else {
        eprintln!("skipping: no R with IRkernel and jsonlite");
        return None;
    };
    let kernel = home.join("jupyter/kernels/ir");
    std::fs::create_dir_all(&kernel).unwrap();
    std::fs::write(
        kernel.join("kernel.json"),
        json!({
            "argv": [r, "--slave", "-e", "IRkernel::main()", "--args", "{connection_file}"],
            "display_name": "Test IRkernel",
            "language": "R"
        })
        .to_string(),
    )
    .unwrap();
    if agent == "claude" {
        crate::common::write_python_script(
            &bin.join(agent),
            &python,
            include_str!("../fixtures/fake-claude-guide.py"),
        );
    } else {
        super::fake_codex(&bin.join(agent), &python);
    }
    let accounts = home.join(sandhill_proto::ACCOUNTS_PATH);
    std::fs::create_dir_all(&accounts).unwrap();
    // The stand-in is installed either way; signed in as Sandhill last saw
    // it, or never checked, which counts as signed out.
    if signed_in {
        std::fs::write(
            accounts.join("snapshots.json"),
            json!({(agent): {"signed_in": true}}).to_string(),
        )
        .unwrap();
    }
    let counts = lab.join("LNCaP_R1881_counts.csv");
    let mut table = format!("gene,{}\n", SAMPLES.join(","));
    for i in 0..200 {
        let counts = if agent == "claude" {
            [3, 5, 7, 11, 13, 17].map(|offset| 10 + (offset * i + i / offset) % 97)
        } else {
            [10, 12, 11, 30, 28, 31]
        };
        let [a, b, c, d, e, f] = counts;
        table.push_str(&format!("ENSG{:011},{a},{b},{c},{d},{e},{f}\n", i + 1));
    }
    std::fs::write(&counts, table).unwrap();

    let log = std::fs::File::create(root.join("daemon.log")).unwrap();
    let serve = super::start_daemon(
        super::daemon_command(&exe, &state)
            .env_clear()
            .env("HOME", &home)
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .env("CODEX_HOME", home.join("codex"))
            .env("CLAUDE_CONFIG_DIR", home.join("claude"))
            .env("JUPYTER_DATA_DIR", home.join("jupyter"))
            .env("JUPYTER_PATH", home.join("jupyter"))
            .envs(crate::common::daemon_env(&root, false))
            .stdin(Stdio::null())
            .stderr(log),
        &state.join("sandhilld.sock"),
    );
    let socket = state.join("sandhilld.sock");
    let project: String = super::recovery::call(
        &socket,
        Call::GuidedCreate {
            language: GuidedLanguage::R,
            kind: GuidedKind::BulkRnaseq,
            parent: lab.to_string_lossy().into_owned(),
            name: "LNCaP R1881".into(),
            inputs: vec![counts.to_string_lossy().into_owned()],
            sheet: None,
        },
    );
    let folder = PathBuf::from(&project);
    std::fs::create_dir_all(folder.join("results/figures")).unwrap();
    for figure in [PCA, VOLCANO] {
        std::fs::write(folder.join(figure), PNG).unwrap();
    }
    let results = "results/counts_deseq2_R1881_vs_Vehicle.csv";
    std::fs::write(
        folder.join(results),
        "gene,baseMean,log2FoldChange,padj\nENSG00000000001,100,2.5,0.0001\n",
    )
    .unwrap();
    // The samples' factors, as Your samples keeps them on the card: the
    // groups, and the day each sample was prepared.
    let mut card: QuickCard = super::recovery::call(
        &socket,
        Call::QuickCard {
            project: project.clone(),
        },
    );
    card.factors = Some(Known::told(vec![
        group(),
        factor("day", |i| format!("day{}", i % 3 + 1)),
    ]));
    let _: Value = super::recovery::call(
        &socket,
        Call::SaveQuickCard {
            project: project.clone(),
            card,
        },
    );
    let mut analysis = record(&project);
    for step in &mut analysis.steps {
        match step.id {
            GuidedStepId::Samples => {
                step.status = GuidedStatus::Done;
                step.sentence = Some("6 samples in 2 groups.".into());
            }
            GuidedStepId::Quality => {
                step.status = GuidedStatus::Warning;
                step.sentence = Some("6 libraries, 21.0 to 26.4 million reads.".into());
                step.checks = vec![
                    GuidedCheck {
                        outcome: GuidedOutcome::Warning,
                        text: WARNING.into(),
                    },
                    GuidedCheck {
                        outcome: GuidedOutcome::Pass,
                        text: "Every library is at least a third of the median library.".into(),
                    },
                ];
                step.requests = vec![QuickRequest::Plot {
                    plot: QuickPlot::Pca,
                    table: "counts".into(),
                    settings: Box::new(sandhill_proto::QuickSettings::default()),
                    output: None,
                }];
                step.outputs = Vec::new();
                step.set_figures(vec![GuidedFigure {
                    file: PCA.into(),
                    label: "PCA".into(),
                    plot: Some(QuickPlot::Pca),
                    table: Some("counts".into()),
                }]);
            }
            GuidedStepId::Changed => {
                step.status = GuidedStatus::Done;
                step.requests = vec![QuickRequest::Differential {
                    table: "counts".into(),
                    settings: Box::new(ran_with()),
                }];
                step.outputs = vec![results.into()];
                step.set_figures(vec![GuidedFigure {
                    file: VOLCANO.into(),
                    label: "Volcano".into(),
                    plot: Some(QuickPlot::Volcano),
                    table: Some("counts_deseq2_R1881_vs_Vehicle".into()),
                }]);
                step.sentence = Some("R1881 vs Vehicle: 742 higher and 542 lower.".into());
                step.last_run_ms = Some(48_000);
            }
            _ => {}
        }
    }
    let _: Value = super::recovery::call(
        &socket,
        Call::GuidedSave {
            project: project.clone(),
            analysis: Box::new(analysis),
        },
    );
    Some(World {
        messages: bin.join("messages.jsonl"),
        dir,
        home,
        state,
        socket,
        project,
        serve,
        exe,
    })
}
