//! The analyses for the AI and the Guide's tests: one whose peaks were
//! found, of Bulk ATAC-seq (`atac_world`) or of ChIP-seq, CUT&RUN or
//! CUT&Tag (`chip_world`), one of single-cell RNA-seq (`cells_world`), and
//! a Bulk RNA-seq analysis
//! (`docs/design/ai-guide-plan.md`): its Quality check ran with a warning
//! and its Find changed genes ran on the groups only, with made-up human
//! results, the samples' day beside their group on the card. The selected
//! agent stand-in is installed, signed in or out as the test asks.

use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::Duration;

use sandhill_proto::{
    Call, ChipChoice, ChipMethod, ChipSpikeIn, GuideHistory, GuidedAnalysis, GuidedCheck,
    GuidedFigure, GuidedKind, GuidedLanguage, GuidedOutcome, GuidedStatus, GuidedStepId, Known,
    QuickCard, QuickComparison, QuickCutoffs, QuickDeBatch, QuickDeContrast, QuickDeDesign,
    QuickDeMethod, QuickDeOutput, QuickDeSettings, QuickFactor, QuickPlot, QuickRequest,
    ReadsFound, ReadsOrganism, ReadsSelection, client,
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

/// The markers' table single-cell's Markers saves.
pub const CELL_MARKERS: &str = "results/sc_markers.csv";

/// The packages the Guide reads a table with.
const TABLE_PACKAGES: &str = "'IRkernel', 'jsonlite'";
/// Those single-cell's steps up to the markers use.
const CELL_PACKAGES: &str = "'IRkernel', 'jsonlite', 'Matrix', 'Seurat', 'SeuratObject', 'scop', \
     'scDblFinder', 'ggplot2', 'geomtextpath', 'patchwork', 'proxyC', 'ggsci', 'PubOmixR'";

/// R's path, when it has the packages.
fn r_with_packages(home: &Path, packages: &str) -> Option<PathBuf> {
    let check = format!(
        "p <- c({packages}); \
         ok <- vapply(p, function(x) nzchar(system.file(package = x)), TRUE); \
         if (all(ok)) cat(file.path(R.home('bin'), 'R'))"
    );
    let output = super::interpreter_probe("Rscript", &["--vanilla", "-e", &check], home)?;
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
    world_with("codex", signed_in, &Study::BulkRnaseq { changes: false })
}

pub fn claude_world() -> Option<World> {
    world_with("claude", true, &Study::BulkRnaseq { changes: false })
}

/// The same with 60 of its 200 genes higher or lower in one group, so that
/// Find changed genes has a heatmap to draw as well.
pub fn changed_world() -> Option<World> {
    world_with("claude", true, &Study::BulkRnaseq { changes: true })
}

/// A Bulk ATAC-seq analysis of 200 made-up human regions, its peaks found
/// and its samples confirmed, with none of the steps after them run.
pub fn atac_world(agent: &str) -> Option<World> {
    world_with(agent, true, &Study::Peaks(None))
}

/// The same regions as a ChIP-seq, CUT&RUN or CUT&Tag analysis: ChIP-seq
/// with an Input DNA for each sample, CUT&RUN and CUT&Tag with no control.
pub fn chip_world(agent: &str, chip: ChipChoice) -> Option<World> {
    world_with(agent, true, &Study::Peaks(Some(chip)))
}

/// Single-cell RNA-seq of 600 of PBMC3k's cells (the local copy, read
/// only), nothing run yet. In Python there is no OmicVerse to run a step
/// with, only a plain Python kernel for notebooks: its record says that the
/// steps up to the markers ran, with a small markers' table.
pub fn cells_world(agent: &str, language: GuidedLanguage) -> Option<World> {
    let Some(matrix) = super::recovery::pbmc3k() else {
        eprintln!("skipping: no local PBMC3k 10x matrix (SANDHILL_PBMC3K_MATRIX)");
        return None;
    };
    world_with(agent, true, &Study::Cells(matrix, language, None))
}

/// The same 600 cells in Python with a real OmicVerse, nothing run yet: the
/// pinned environment `SANDHILL_TEST_OMICVERSE_ENV` names, only read.
pub fn omicverse_world(agent: &str) -> Option<World> {
    let python = crate::common::pinned_python("SANDHILL_TEST_OMICVERSE_ENV")?;
    let Some(matrix) = super::recovery::pbmc3k() else {
        eprintln!("skipping: no local PBMC3k 10x matrix (SANDHILL_PBMC3K_MATRIX)");
        return None;
    };
    let study = Study::Cells(matrix, GuidedLanguage::Python, Some(python));
    world_with(agent, true, &study)
}

/// Single-cell RNA-seq in Python from FASTQ files, two small libraries of
/// `tests/fixtures`, nothing counted yet.
pub fn cell_reads_world(agent: &str) -> Option<World> {
    world_with(agent, true, &Study::CellReads)
}

/// Which analysis a world holds.
pub enum Study {
    /// Whether any gene differs between its groups.
    BulkRnaseq {
        changes: bool,
    },
    CellReads,
    /// PBMC3k's matrix, the Guide's language, and OmicVerse's Python.
    Cells(PathBuf, GuidedLanguage, Option<PathBuf>),
    /// Bulk ATAC-seq, or what Your reads chose in the other peaks Guide.
    Peaks(Option<ChipChoice>),
    /// One made by `guide_bench.rs` with the daemon's socket, in a folder,
    /// with R on the daemon's PATH and a stand-in reader of pictures.
    Bench(fn(&Path, &Path) -> String),
}

/// A library holding an empty ChIPseeker, for a Mac whose R has none: the
/// peaks Guides look for every package of their remaining steps before the
/// first one runs, and the steps the tests run never call it. `None` when R lacks another of them.
fn peaks_library(r: &Path, root: &Path, home: &Path) -> Option<PathBuf> {
    let check = "p <- c('ggplot2', 'ggsci', 'ggrepel', 'pheatmap', 'txdbmaker', 'rtracklayer', \
         'DESeq2', 'PubOmixR', 'monaLisa', 'TFBSTools', 'RSQLite', 'clusterProfiler', \
         'org.Hs.eg.db', 'tibble', 'patchwork'); \
         has <- function(x) requireNamespace(x, quietly = TRUE); \
         missing <- p[!vapply(p, has, TRUE)]; \
         if (length(missing)) stop(paste(missing, collapse = ', ')); \
         cat(if (has('ChIPseeker')) 'whole' else 'stand-in')";
    let library = root.join("r-library");
    std::fs::create_dir_all(&library).unwrap();
    let found = super::interpreter_probe("Rscript", &["--vanilla", "-e", check], home)?;
    if !found.status.success() {
        let said = String::from_utf8_lossy(&found.stderr);
        eprintln!("skipping: R lacks packages of the steps after the peaks: {said}");
        return None;
    }
    if found.stdout == b"stand-in" {
        let source = root.join("ChIPseeker");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(
            source.join("DESCRIPTION"),
            "Package: ChIPseeker\nVersion: 0.0.1\nTitle: Stand-In for a Screen Test\n\
             Description: Empty.\nLicense: GPL-3\n",
        )
        .unwrap();
        std::fs::write(source.join("NAMESPACE"), "").unwrap();
        // Only `-l` takes the folder as its own word: R reads `--library`
        // and a folder as two packages, and installs into the analyst's own
        // library. R_LIBS puts the test's folder first as well, so nothing
        // can go anywhere else.
        let made = std::process::Command::new(r)
            .args(["CMD", "INSTALL", "--no-docs", "--no-test-load", "-l"])
            .args([&library, &source])
            .env("HOME", home)
            .env("R_LIBS", &library)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(made.success(), "the stand-in package was not made");
        assert!(library.join("ChIPseeker/DESCRIPTION").is_file());
    }
    Some(library)
}

pub fn world_with(agent: &str, signed_in: bool, study: &Study) -> Option<World> {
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
    let omicverse = match study {
        Study::CellReads | Study::Cells(_, GuidedLanguage::Python, None) => {
            notebook_python(&home)?;
            None
        }
        Study::Cells(_, _, omicverse) => omicverse.as_deref(),
        _ => None,
    };
    if let Some(python) = omicverse {
        // Found by name, as the daemon's own tests find it.
        let prefix = python.parent().unwrap().parent().unwrap();
        std::fs::create_dir_all(home.join(".conda")).unwrap();
        std::fs::write(
            home.join(".conda/environments.txt"),
            format!("{}\n", prefix.display()),
        )
        .unwrap();
    }
    let packages = match study {
        Study::Cells(_, GuidedLanguage::R, _) => CELL_PACKAGES,
        _ => TABLE_PACKAGES,
    };
    let Some(r) = r_with_packages(&home, packages) else {
        eprintln!("skipping: no R with {packages}");
        return None;
    };
    let isolated_r = std::env::var_os("SANDHILL_TEST_R_LIBS");
    let library = match study {
        Study::Peaks(_) => Some(peaks_library(&r, &root, &home)?),
        Study::BulkRnaseq { .. } | Study::CellReads | Study::Bench(_) | Study::Cells(..) => None,
    };
    let reader = matches!(study, Study::Bench(_)).then(|| {
        // The immunofluorescence comparison runs R beside the kernels.
        let script = bin.join("Rscript");
        std::os::unix::fs::symlink(r.with_file_name("Rscript"), script).unwrap();
        let reader = root.join("picture-python");
        crate::common::write_python_script(
            &reader,
            &python,
            include_str!("../fixtures/fake-image-reader.py"),
        );
        ("SANDHILL_TEST_PYTHON", reader)
    });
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
            .env("IPYTHONDIR", home.join("ipython"))
            .env("MPLCONFIGDIR", home.join("matplotlib"))
            .env("NUMBA_CACHE_DIR", home.join("numba"))
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .env("PYTHONNOUSERSITE", "1")
            .envs(omicverse.map(crate::common::pin_env))
            .envs(crate::common::daemon_env(&root, false))
            // What a test puts into its R stays also with those of its own.
            .envs(
                isolated_r
                    .as_ref()
                    .map(|_| ("R_PROFILE_USER", home.join(".Rprofile"))),
            )
            .envs(library.map(|library| {
                let all = [Some(library.into_os_string()), isolated_r];
                let all = std::env::join_paths(all.into_iter().flatten()).unwrap();
                ("R_LIBS", all)
            }))
            .envs(reader)
            .stdin(Stdio::null())
            .stderr(log),
        &state.join("sandhilld.sock"),
    );
    let socket = state.join("sandhilld.sock");
    let project = match study {
        Study::Peaks(chip) => peaks_analysis(&socket, &lab, chip.as_ref()),
        Study::BulkRnaseq { changes } => rna_analysis(agent, *changes, &socket, &lab),
        Study::Bench(make) => make(&socket, &lab),
        Study::CellReads => cell_reads(&socket, &lab),
        Study::Cells(matrix, language, omicverse) => {
            let made_up = *language == GuidedLanguage::Python && omicverse.is_none();
            cells_analysis(&socket, &lab, matrix, *language, made_up)
        }
    };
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

/// A `python3` kernel for a Python Guide's notebooks. The test Python has no
/// pandas, so the kernel gets a small one of its own that reads a CSV's rows.
fn notebook_python(home: &Path) -> Option<()> {
    if super::python_kernel(home).is_none() {
        eprintln!("skipping: the test Python has no ipykernel");
        return None;
    }
    let modules = home.join("modules");
    std::fs::create_dir_all(&modules).unwrap();
    std::fs::write(
        modules.join("pandas.py"),
        "import csv\n\n\ndef read_csv(path, sep=\",\"):\n    with open(path, newline=\"\") as rows:\n        \
         return list(csv.DictReader(rows, delimiter=sep))\n",
    )
    .unwrap();
    let spec = home.join("jupyter/kernels/python3/kernel.json");
    let mut kernel: Value = serde_json::from_slice(&std::fs::read(&spec).unwrap()).unwrap();
    kernel["env"] = json!({"PYTHONPATH": modules, "PYTHONDONTWRITEBYTECODE": "1"});
    std::fs::write(&spec, kernel.to_string()).unwrap();
    Some(())
}

fn cell_reads(socket: &Path, lab: &Path) -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/cells/fastq/Run1");
    let found: ReadsFound = super::recovery::call(
        socket,
        Call::FindReads {
            folder: folder.to_string_lossy().into_owned(),
            single_cell: true,
        },
    );
    super::recovery::call(
        socket,
        Call::CreateReads {
            parent: lab.to_string_lossy().into_owned(),
            name: "PBMC reads".into(),
            language: Some(GuidedLanguage::Python),
            selection: ReadsSelection {
                organism: ReadsOrganism::Human,
                reference: None,
                samples: found.samples,
                sample_sheet: None,
            },
        },
    )
}

/// A new analysis of the matrix's first 600 cells, one sample; `made_up`
/// says in its record that the steps up to the markers ran, by hand.
fn cells_analysis(
    socket: &Path,
    lab: &Path,
    matrix: &Path,
    language: GuidedLanguage,
    made_up: bool,
) -> String {
    const CELLS: usize = 600;
    let sample = lab.join("pbmc");
    std::fs::create_dir_all(&sample).unwrap();
    std::fs::copy(matrix.join("genes.tsv"), sample.join("genes.tsv")).unwrap();
    let read = |name: &str| std::fs::read_to_string(matrix.join(name)).unwrap();
    let barcodes: Vec<String> = read("barcodes.tsv").lines().map(str::to_owned).collect();
    std::fs::write(
        sample.join("barcodes.tsv"),
        barcodes[..CELLS].join("\n") + "\n",
    )
    .unwrap();
    // "gene cell count", cell by cell, under the sizes.
    let whole = read("matrix.mtx");
    let mut lines = whole.lines().filter(|line| !line.starts_with('%'));
    let genes = lines.next().unwrap().split(' ').next().unwrap();
    let kept: Vec<&str> = lines
        .filter(|line| {
            let cell = line.split(' ').nth(1).unwrap();
            cell.parse::<usize>().unwrap() <= CELLS
        })
        .collect();
    std::fs::write(
        sample.join("matrix.mtx"),
        format!(
            "%%MatrixMarket matrix coordinate integer general\n{genes} {CELLS} {}\n{}\n",
            kept.len(),
            kept.join("\n")
        ),
    )
    .unwrap();
    let project: String = super::recovery::call(
        socket,
        Call::GuidedCreate {
            language,
            kind: GuidedKind::SingleCell,
            parent: lab.to_string_lossy().into_owned(),
            name: "PBMC cells".into(),
            inputs: vec![sample.to_string_lossy().into_owned()],
            sheet: None,
        },
    );
    if made_up {
        std::fs::write(
            Path::new(&project).join(CELL_MARKERS),
            "cluster,gene,padj\n1,LYZ,0.0001\n2,MS4A1,0.0002\n",
        )
        .unwrap();
        let mut analysis = record(&project);
        let order = analysis.step_order();
        let last = order.iter().position(|id| *id == GuidedStepId::Markers);
        for step in &mut analysis.steps {
            if order.iter().position(|id| *id == step.id) <= last {
                step.status = GuidedStatus::Done;
            }
            if step.id == GuidedStepId::Markers {
                step.outputs = vec![CELL_MARKERS.into()];
                step.history = vec![GuideHistory {
                    at_ms: 1_790_000_000_000,
                    author: None,
                    elapsed_ms: Some(4700),
                    changes: Vec::new(),
                    made_from: None,
                    stopped_ms: None,
                    unsaved: None,
                }];
            }
        }
        let _: Value = super::recovery::call(
            socket,
            Call::GuidedSave {
                project: project.clone(),
                analysis: Box::new(analysis),
            },
        );
    }
    project
}

/// The samples' factors, as Your samples keeps them on the card: the
/// groups, and the day each sample was prepared.
fn save_factors(socket: &Path, project: &str) {
    let mut card: QuickCard = super::recovery::call(
        socket,
        Call::QuickCard {
            project: project.into(),
        },
    );
    card.factors = Some(Known::told(vec![
        group(),
        factor("day", |i| format!("day{}", i % 3 + 1)),
    ]));
    let _: Value = super::recovery::call(
        socket,
        Call::SaveQuickCard {
            project: project.into(),
            card,
        },
    );
}

fn peaks_analysis(socket: &Path, lab: &Path, chip: Option<&ChipChoice>) -> String {
    let (kind, name) = chip.map_or(("bulk-atacseq", "LNCaP ATAC"), |_| {
        ("chip-cut", "LNCaP peaks")
    });
    let folder = lab.join(name);
    for inside in [".sandhill", "results/peaks", "results/figures"] {
        std::fs::create_dir_all(folder.join(inside)).unwrap();
    }
    let mut table = format!("region_id\t{}\n", SAMPLES.join("\t"));
    for i in 0..200 {
        let counts = [3, 5, 7, 11, 13, 17].map(|offset| 10 + (offset * i + i / offset) % 97);
        let row = counts.map(|n| n.to_string()).join("\t");
        let start = 1000 * (i + 1);
        table.push_str(&format!("chr1:{start}-{}\t{row}\n", start + 300));
    }
    std::fs::write(folder.join(sandhill_proto::ATAC_COUNTS), table).unwrap();
    // With E. coli DNA named, its read pairs too, not in step with the
    // library sizes.
    let spiked = chip.is_some_and(|chip| chip.spike_in == ChipSpikeIn::EColi);
    let sizes: String = SAMPLES
        .iter()
        .zip([5200, 4100, 6000, 4700, 5600, 5000])
        .enumerate()
        .map(|(i, (sample, spike))| {
            let spike = if spiked {
                format!("\t{spike}")
            } else {
                String::new()
            };
            format!("{sample}\t{}{spike}\n", 2_000_000 + 100_000 * i)
        })
        .collect();
    let spike = if spiked { "\tspike_in_reads" } else { "" };
    std::fs::write(
        folder.join(sandhill_proto::ATAC_LIBRARY_SIZES),
        format!("sample\tusable_fragments{spike}\n{sizes}"),
    )
    .unwrap();
    let counts = sandhill_proto::ATAC_COUNTS;
    let inputs = chip.is_some_and(|chip| chip.method == ChipMethod::ChipSeq);
    let mut assignments = Vec::new();
    let mut selection = Vec::new();
    for (i, sample) in SAMPLES.iter().enumerate() {
        let mut row =
            json!({"sample": sample, "group": sample.split('_').next(), "replicate": i % 3 + 1});
        if let Some(chip) = chip {
            row["antibody"] = json!(chip.antibody);
        }
        if inputs {
            let input = format!("Input_{sample}");
            row["control"] = json!(input);
            assignments.push(json!({"sample": input, "group": "", "replicate": 0,
                                    "control_kind": "input-dna"}));
            selection.push(json!({"name": input, "included": true, "lanes": []}));
        }
        assignments.push(row);
        selection.push(json!({"name": sample, "included": true, "lanes": []}));
    }
    let analysis = json!({
        "version": 1, "kind": kind, "language": "r", "name": name,
        "inputs": [{"role": "counts", "file": counts, "sha256": "", "source": counts, "bytes": 0}],
        "reads": {
            "selection": {"organism": "human", "sample_sheet": null, "samples": selection},
            "reference": null, "tools": [], "counts": counts,
            "atac": {"assignments": assignments, "needs_confirmation": false, "chip": chip}
        },
        "steps": [
            {"id": "reads", "status": "done"},
            {"id": "find-peaks", "status": "done", "outputs": [counts]},
            {"id": "read-quality", "status": "done"},
            {"id": "samples", "status": "done", "sentence": "6 samples in 2 groups."}
        ]
    });
    std::fs::write(
        folder.join(sandhill_proto::GUIDED_RECORD),
        analysis.to_string(),
    )
    .unwrap();
    let project = folder.to_string_lossy().into_owned();
    let _: Value = super::recovery::call(
        socket,
        Call::TrustFolder {
            path: project.clone(),
        },
    );
    save_factors(socket, &project);
    // With the steps after Your samples, as opening it adds them.
    let analysis: GuidedAnalysis = super::recovery::call(
        socket,
        Call::GuidedRead {
            project: project.clone(),
        },
    );
    let _: Value = super::recovery::call(
        socket,
        Call::GuidedSave {
            project: project.clone(),
            analysis: Box::new(analysis),
        },
    );
    project
}

fn rna_analysis(agent: &str, changes: bool, socket: &Path, lab: &Path) -> String {
    let counts = lab.join("LNCaP_R1881_counts.csv");
    let mut table = format!("gene,{}\n", SAMPLES.join(","));
    for i in 0..200 {
        let counts = if agent == "claude" {
            [3, 5, 7, 11, 13, 17].map(|offset| 10 + (offset * i + i / offset) % 97)
        } else {
            [10, 12, 11, 30, 28, 31]
        };
        let [mut a, mut b, mut c, mut d, mut e, mut f] = counts;
        if changes {
            // As real counts do, some genes vary more within a group than
            // others; the changed ones are eight times higher in one group.
            [a, b, c, d, e, f] = [0, 1, 2, 3, 4, 5].map(|at| {
                let (mean, spread) = (60 + 37 * (i % 23), 2 + 4 * (i % 11));
                let apart = (i * 7919 + at * 104_729) % 101;
                mean * (5000 + spread * (apart - 50)) / 5000
            });
            match i {
                0..30 => [d, e, f] = [d, e, f].map(|n| 8 * n),
                30..60 => [a, b, c] = [a, b, c].map(|n| 8 * n),
                _ => {}
            }
        }
        table.push_str(&format!("ENSG{:011},{a},{b},{c},{d},{e},{f}\n", i + 1));
    }
    std::fs::write(&counts, table).unwrap();

    let project: String = super::recovery::call(
        socket,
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
    save_factors(socket, &project);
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
        socket,
        Call::GuidedSave {
            project: project.clone(),
            analysis: Box::new(analysis),
        },
    );
    project
}
